//! qexed_packet_macros：版本化布局与编译期包 ID 宏。
//!
//! - `versioned!`：块级统一展开，按真实版本裁剪字段、按字段集合求布局等价类，
//!   并生成具体布局 struct、判别 enum、版本别名与 ID 常量。
//! - `packet_id!`：函数式宏，展开为编译期 `i32` 字面量。

extern crate proc_macro;

mod expand;
mod glue;
mod parse;
mod tables;

use proc_macro::TokenStream;
use proc_macro2::TokenTree;
use quote::quote;
use syn::parse::{Parse, ParseStream};
use syn::{Ident, LitStr, Result, Token};

/// 版本化类型与数据包的统一展开入口。
///
/// 反序区间报错：
///
/// ```compile_fail
/// use qexed_packet_macros::versioned;
/// versioned! { pub Bad { #[version(start = "1.21.5", end = "1.21.0")] a: u8 } }
/// ```
///
/// 混粒度区间报错：
///
/// ```compile_fail
/// use qexed_packet_macros::versioned;
/// versioned! { pub Bad { #[version(start = "1.21", end = "1.21.5")] a: u8 } }
/// ```
///
/// 二段粒度反序报错：
///
/// ```compile_fail
/// use qexed_packet_macros::versioned;
/// versioned! { pub Bad { #[version(start = "26.4", end = "26.1")] a: u8 } }
/// ```
///
/// 越界（无任何真实版本）报错：
///
/// ```compile_fail
/// use qexed_packet_macros::versioned;
/// versioned! { pub Bad { #[version(start = "99.0.0")] a: u8 } }
/// ```
///
/// 同名槽位多命中报错：
///
/// ```compile_fail
/// use qexed_packet_macros::versioned;
/// versioned! {
///     pub Bad {
///         #[version(start = "1.21.0", end = "1.21.5")] a: u8,
///         #[version(start = "1.21.3", end = "1.21.8")] a: u16,
///     }
/// }
/// ```
///
/// 循环引用报错：
///
/// ```compile_fail
/// use qexed_packet_macros::versioned;
/// versioned! {
///     pub X { y: Y }
///     pub Y { x: X }
/// }
/// ```
///
/// 非数据包版本化类型默认不生成 codec（不实现 `PacketCodec`）：
///
/// ```compile_fail
/// use qexed_packet_macros::versioned;
/// versioned! { pub Plain { a: u8 } }
/// fn assert_codec<T: qexed_packet::PacketCodec>() {}
/// fn main() { assert_codec::<Plain1_21_5>(); }
/// ```
///
/// 普通透传 struct 默认不生成 codec：
///
/// ```compile_fail
/// use qexed_packet_macros::versioned;
/// versioned! { pub struct Raw(pub u8); }
/// fn assert_codec<T: qexed_packet::PacketCodec>() {}
/// fn main() { assert_codec::<Raw>(); }
/// ```
///
/// `#[codec]` 只生成 `PacketCodec`，不实现 `Packet`（`Packet` 仅数据包布局享有）：
///
/// ```compile_fail
/// use qexed_packet_macros::versioned;
/// versioned! {
///     #[codec]
///     pub Only { a: u8 }
/// }
/// fn assert_packet<T: qexed_packet::Packet>() {}
/// fn main() { assert_packet::<Only1_21_5>(); }
/// ```
#[proc_macro]
pub fn versioned(input: TokenStream) -> TokenStream {
    let input = match syn::parse::<parse::VersionedInput>(input) {
        Ok(v) => v,
        Err(e) => return e.to_compile_error().into(),
    };
    expand::expand(input).into()
}

/// 粘合层：为全量 (name, stage, direction) 并集生成类型存在性保证。
///
/// 必须在同一编译单元内**所有** `versioned!` 之后调用（宏按源码顺序展开，
/// 登记表在 `versioned!` 展开时填充）。展开内容：
/// - `packets_generated::<模块>`：占位类型（未声明组合）+ 探针别名 + ID 常量与查表函数；
/// - `PACKET_COMBOS`：全量组合在 Rust 侧的落点表，供独立校验使用。
#[proc_macro]
pub fn packet_glue(_input: TokenStream) -> TokenStream {
    glue::expand_glue().into()
}

/// 组合覆盖冲突报错：两个 struct 不得覆盖同一个 (name, stage, direction)。
///
/// ```compile_fail
/// use qexed_packet_macros::versioned;
/// versioned! {
///     #[packet(name = "minecraft:keep_alive", stage = Play, direction = Clientbound)]
///     pub struct A { a: u8 }
///     #[packet(name = "minecraft:keep_alive", stage = Play, direction = Clientbound)]
///     pub struct B { b: u8 }
/// }
/// ```
///
/// JSON 并集里查不到的包名报错（防拼错包名生成永远 None 的死包）：
///
/// ```compile_fail
/// use qexed_packet_macros::versioned;
/// versioned! {
///     #[packet(name = "minecraft:no_such_packet", stage = Play, direction = Clientbound)]
///     pub struct Ghost { a: u8 }
/// }
/// ```
///
/// JSON 并集里查不到的阶段 / 方向组合报错：
///
/// ```compile_fail
/// use qexed_packet_macros::versioned;
/// versioned! {
///     #[packet(name = "minecraft:keep_alive", stage = Login, direction = Clientbound)]
///     pub struct WrongStage { a: u8 }
/// }
/// ```
///
/// 同名字段槽位多命中报错（两个声明在同一组合同一版本同时活跃）：
///
/// ```compile_fail
/// use qexed_packet_macros::versioned;
/// versioned! {
///     #[packet(name = "minecraft:keep_alive", stage = Play, direction = Clientbound)]
///     pub struct Clash {
///         #[packet(Clientbound)] id: u8,
///         #[packet(Clientbound)] id: u16,
///     }
/// }
/// ```
///
/// 同名字段槽位零命中报错（多声明但在某组合某版本没有任何声明活跃）：
///
/// ```compile_fail
/// use qexed_packet_macros::versioned;
/// versioned! {
///     #[packet(name = "minecraft:keep_alive", stage = Play, direction = [Clientbound, Serverbound])]
///     pub struct Gap {
///         #[packet(Clientbound)] id: u8,
///         #[packet(Serverbound, version(start = "1.21.0"))] id: u16,
///     }
/// }
/// ```
///
/// 包名必须显式且带命名空间：
///
/// ```compile_fail
/// use qexed_packet_macros::versioned;
/// versioned! {
///     #[packet(name = "keep_alive", stage = Play, direction = Clientbound)]
///     pub struct NoNamespace { a: u8 }
/// }
/// ```
///
/// `#[packet]` 必须给出 `name`：
///
/// ```compile_fail
/// use qexed_packet_macros::versioned;
/// versioned! {
///     #[packet(stage = Play, direction = Clientbound)]
///     pub struct NoName { a: u8 }
/// }
/// ```
///
/// 编译期包 ID：`packet_id!("minecraft:ping", Clientbound, Configuration, 1.21.5)`。
///
/// 无冒号的名称自动补 `minecraft:`；版本支持 `v` 前缀与缺段补零。
///
/// 缺失的包 ID 会在展开期报错：
///
/// ```compile_fail
/// use qexed_packet_macros::packet_id;
/// const ID: i32 = packet_id!("minecraft:no_such_packet", Clientbound, Status, 1.21.5);
/// ```
#[proc_macro]
pub fn packet_id(input: TokenStream) -> TokenStream {
    let input = match syn::parse::<PacketIdInput>(input) {
        Ok(v) => v,
        Err(e) => return e.to_compile_error().into(),
    };
    let name = tables::full_name(&input.name.value());
    let dir = match input.direction.to_string().as_str() {
        "Clientbound" | "Client" => "clientbound",
        "Serverbound" | "Server" => "serverbound",
        other => {
            return syn::Error::new(
                input.direction.span(),
                format!("invalid direction `{}`", other),
            )
            .to_compile_error()
            .into()
        }
    };
    let stage = match input.stage.to_string().as_str() {
        "Handshake" => "handshake",
        "Status" => "status",
        "Login" => "login",
        "Configuration" => "configuration",
        "Play" => "play",
        other => {
            return syn::Error::new(input.stage.span(), format!("invalid stage `{}`", other))
                .to_compile_error()
                .into()
        }
    };
    let version = match tables::normalize_version(&input.version) {
        Some(v) => v,
        None => {
            return syn::Error::new(
                input.version_span,
                format!("invalid version `{}`", input.version),
            )
            .to_compile_error()
            .into()
        }
    };
    match tables::packet_id(&version, stage, dir, &name) {
        Ok(id) => quote!(#id).into(),
        Err(e) => syn::Error::new(input.name.span(), e).to_compile_error().into(),
    }
}

struct PacketIdInput {
    name: LitStr,
    direction: Ident,
    stage: Ident,
    version: String,
    version_span: proc_macro2::Span,
}

impl Parse for PacketIdInput {
    fn parse(input: ParseStream) -> Result<Self> {
        let name: LitStr = input.parse()?;
        let _: Token![,] = input.parse()?;
        let direction: Ident = input.parse()?;
        let _: Token![,] = input.parse()?;
        let stage: Ident = input.parse()?;
        let _: Token![,] = input.parse()?;
        let version_span = input.span();
        let mut version = String::new();
        while !input.is_empty() {
            let tt: TokenTree = input.parse()?;
            version.push_str(&tt.to_string());
        }
        if version.starts_with('"') && version.ends_with('"') && version.len() >= 2 {
            version = version[1..version.len() - 1].to_string();
        }
        Ok(PacketIdInput {
            name,
            direction,
            stage,
            version,
            version_span,
        })
    }
}
