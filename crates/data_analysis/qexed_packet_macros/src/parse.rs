//! versioned! 输入的自定义语法解析。
//!
//! 支持四种声明：
//! - 普通 struct：原样透传（`pub struct LegacyMode(pub u8);`）；顶层 `#[codec]`
//!   使其额外获得 derive 与 `PacketCodec` 实现。
//! - 传统版本化类型：`pub A { #[version(start/end)] f: T }`；顶层 `#[codec]`
//!   使其每个具体布局 struct 获得 derive 与 `PacketCodec` 实现（不实现 `Packet`）。
//! - 传统包声明：`pub packet Ping<Clientbound, Configuration> { ... }`（包名由类型名推导）。
//! - 新式包声明：`#[packet(name = "minecraft:x", stage = ..., direction = ...)] pub struct X { ... }`，
//!   字段级 `#[packet(<stage>?, <direction>?, version(start/end)?)]` 做三维收窄。

use proc_macro2::Span;
use syn::parse::{Parse, ParseStream};
use syn::punctuated::Punctuated;
use syn::{
    braced, bracketed, parenthesized, Attribute, Ident, ItemStruct, LitStr, Result, Token, Type,
    Visibility,
};

pub struct VersionedInput {
    pub items: Vec<Decl>,
}

pub enum Decl {
    /// 原样透传的普通 struct。
    Plain(ItemStruct),
    /// 带顶层 `#[codec]` 的普通 struct：额外生成 derive + `PacketCodec`（不实现 `Packet`）。
    CodecPlain(ItemStruct),
    /// 传统版本化类型（无 struct 关键字）。
    Versioned(TypeDecl),
    /// 传统包声明（包名由类型名 snake() 推导）。
    LegacyPacket(PacketDecl),
    /// 新式包声明（包名显式）。
    Packet(NewPacketDecl),
}

pub struct TypeDecl {
    pub vis: Visibility,
    pub name: Ident,
    pub fields: Vec<FieldDecl>,
    /// 顶层 `#[codec]`：为每个具体布局 struct 生成 derive + `PacketCodec`（不实现 `Packet`）。
    pub codec: bool,
}

pub struct PacketDecl {
    pub vis: Visibility,
    pub name: Ident,
    pub direction: Ident,
    pub stage: Ident,
    pub fields: Vec<FieldDecl>,
}

/// 新式包声明：包名显式，stage / direction 可为单值或数组。
pub struct NewPacketDecl {
    pub vis: Visibility,
    pub name: Ident,
    pub packet_name: String,
    pub packet_name_span: Span,
    pub stages: Vec<Ident>,
    pub directions: Vec<Ident>,
    pub fields: Vec<FieldDecl>,
}

#[derive(Clone)]
pub struct FieldDecl {
    #[allow(dead_code)]
    pub vis: Visibility,
    pub name: Ident,
    pub ty: Type,
    /// 声明序号（同名多声明时用于诊断）。
    pub index: usize,
    pub start: Option<String>,
    pub end: Option<String>,
    /// 字段级阶段收窄；None = 继承 struct 全集。
    pub stages: Option<Vec<Ident>>,
    /// 字段级方向收窄；None = 继承 struct 全集。
    pub directions: Option<Vec<Ident>>,
}

impl Parse for VersionedInput {
    fn parse(input: ParseStream) -> Result<Self> {
        let mut items = Vec::new();
        while !input.is_empty() {
            let fork = input.fork();
            let attrs: Vec<Attribute> = fork.call(Attribute::parse_outer)?;
            let has_packet_attr = attrs.iter().any(|a| a.path().is_ident("packet"));
            let has_codec_attr = attrs.iter().any(|a| a.path().is_ident("codec"));
            let _: Visibility = fork.parse()?;

            if fork.peek(Token![struct]) {
                if has_packet_attr {
                    items.push(Decl::Packet(parse_new_packet(input)?));
                } else if has_codec_attr {
                    let item: ItemStruct = input.parse()?;
                    items.push(Decl::CodecPlain(strip_codec_attr(item)));
                } else {
                    items.push(Decl::Plain(input.parse()?));
                }
                continue;
            }

            // 非 struct 声明（传统版本化类型 / 传统包）：只允许顶层 `#[codec]`，
            // 文档注释与字段文档一样不参与布局生成，直接忽略。
            let attrs: Vec<Attribute> = input.call(Attribute::parse_outer)?;
            let mut codec = false;
            for attr in &attrs {
                if attr.path().is_ident("codec") {
                    codec = true;
                } else if attr.path().is_ident("doc") {
                    continue;
                } else {
                    return Err(syn::Error::new_spanned(
                        attr,
                        "unsupported attribute here; only `#[codec]` is supported on versioned types",
                    ));
                }
            }

            let vis: Visibility = input.parse()?;
            let first: Ident = input.parse()?;
            if first == "packet" {
                if codec {
                    return Err(syn::Error::new(
                        first.span(),
                        "`#[codec]` is only for non-packet versioned types; packet declarations always generate codec",
                    ));
                }
                let name: Ident = input.parse()?;
                let _: Token![<] = input.parse()?;
                let direction: Ident = input.parse()?;
                let _: Token![,] = input.parse()?;
                let stage: Ident = input.parse()?;
                let _: Token![>] = input.parse()?;
                let content;
                braced!(content in input);
                let fields = parse_fields(&content)?;
                if input.peek(Token![;]) {
                    let _: Token![;] = input.parse()?;
                }
                items.push(Decl::LegacyPacket(PacketDecl {
                    vis,
                    name,
                    direction,
                    stage,
                    fields,
                }));
            } else {
                let content;
                braced!(content in input);
                let fields = parse_fields(&content)?;
                if input.peek(Token![;]) {
                    let _: Token![;] = input.parse()?;
                }
                items.push(Decl::Versioned(TypeDecl {
                    vis,
                    name: first,
                    fields,
                    codec,
                }));
            }
        }
        Ok(VersionedInput { items })
    }
}

/// 去掉已被声明消费的顶层 `#[codec]`，避免透传到输出后成为未知属性。
fn strip_codec_attr(mut item: ItemStruct) -> ItemStruct {
    item.attrs.retain(|a| !a.path().is_ident("codec"));
    item
}

fn parse_new_packet(input: ParseStream) -> Result<NewPacketDecl> {
    let attrs: Vec<Attribute> = input.call(Attribute::parse_outer)?;
    let vis: Visibility = input.parse()?;
    let _: Token![struct] = input.parse()?;
    let name: Ident = input.parse()?;
    if input.peek(syn::token::Paren) {
        return Err(syn::Error::new(
            name.span(),
            "`#[packet]` structs must use named fields, not tuple fields",
        ));
    }
    let content;
    braced!(content in input);
    let fields = parse_fields(&content)?;
    if input.peek(Token![;]) {
        let _: Token![;] = input.parse()?;
    }

    let mut packet_name: Option<LitStr> = None;
    let mut stages: Vec<Ident> = Vec::new();
    let mut directions: Vec<Ident> = Vec::new();
    let mut seen_stage = false;
    let mut seen_direction = false;
    for attr in &attrs {
        if !attr.path().is_ident("packet") {
            continue;
        }
        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("name") {
                let v: LitStr = meta.value()?.parse()?;
                packet_name = Some(v);
            } else if meta.path.is_ident("stage") {
                if seen_stage {
                    return Err(meta.error("duplicate `stage` in `#[packet]`"));
                }
                seen_stage = true;
                stages = parse_ident_list(&meta)?;
            } else if meta.path.is_ident("direction") {
                if seen_direction {
                    return Err(meta.error("duplicate `direction` in `#[packet]`"));
                }
                seen_direction = true;
                directions = parse_ident_list(&meta)?;
            } else {
                return Err(meta.error("expected `name`, `stage` or `direction`"));
            }
            Ok(())
        })?;
    }

    let Some(lit) = packet_name else {
        return Err(syn::Error::new(
            name.span(),
            "`#[packet]` requires `name = \"minecraft:xxx\"`",
        ));
    };
    let packet_name_span = lit.span();
    let packet_name = lit.value();
    if !packet_name.contains(':') {
        return Err(syn::Error::new(
            packet_name_span,
            format!(
                "packet name `{}` must be fully qualified, e.g. `minecraft:{}`",
                packet_name, packet_name
            ),
        ));
    }
    if stages.is_empty() {
        return Err(syn::Error::new(
            name.span(),
            "`#[packet]` requires `stage = ...`",
        ));
    }
    if directions.is_empty() {
        return Err(syn::Error::new(
            name.span(),
            "`#[packet]` requires `direction = ...`",
        ));
    }

    Ok(NewPacketDecl {
        vis,
        name,
        packet_name,
        packet_name_span,
        stages,
        directions,
        fields,
    })
}

/// 解析 `stage = Play` 或 `stage = [Play, Configuration]`。
fn parse_ident_list(meta: &syn::meta::ParseNestedMeta<'_>) -> Result<Vec<Ident>> {
    let value = meta.value()?;
    if value.peek(syn::token::Bracket) {
        let content;
        bracketed!(content in value);
        let idents = content.parse_terminated(Ident::parse, Token![,])?;
        if idents.is_empty() {
            return Err(meta.error("expected at least one identifier"));
        }
        Ok(idents.into_iter().collect())
    } else {
        let id: Ident = value.parse()?;
        Ok(vec![id])
    }
}

fn parse_fields(input: ParseStream) -> Result<Vec<FieldDecl>> {
    let mut fields = Vec::new();
    let punctuated: Punctuated<RawField, Token![,]> = Punctuated::parse_terminated(input)?;
    for (index, raw) in punctuated.into_iter().enumerate() {
        let mut start = None;
        let mut end = None;
        let mut stages: Option<Vec<Ident>> = None;
        let mut directions: Option<Vec<Ident>> = None;
        for attr in &raw.attrs {
            if attr.path().is_ident("version") {
                attr.parse_nested_meta(|meta| {
                    if meta.path.is_ident("start") {
                        let value: LitStr = meta.value()?.parse()?;
                        start = Some(value.value());
                    } else if meta.path.is_ident("end") {
                        let value: LitStr = meta.value()?.parse()?;
                        end = Some(value.value());
                    } else {
                        return Err(meta.error("expected `start` or `end`"));
                    }
                    Ok(())
                })?;
            } else if attr.path().is_ident("packet") {
                let args = attr
                    .parse_args_with(Punctuated::<FieldPacketArg, Token![,]>::parse_terminated)?;
                for arg in args {
                    match arg {
                        FieldPacketArg::Version { start: s, end: e, .. } => {
                            if s.is_some() {
                                start = s;
                            }
                            if e.is_some() {
                                end = e;
                            }
                        }
                        FieldPacketArg::Word(id) => {
                            let text = id.to_string();
                            // 字段级 stage / direction 同时接受 PascalCase 与小写。
                            match text.to_ascii_lowercase().as_str() {
                                "handshake" | "status" | "login" | "configuration" | "play" => {
                                    stages.get_or_insert_with(Vec::new).push(id);
                                }
                                "clientbound" | "serverbound" | "client" | "server" => {
                                    directions.get_or_insert_with(Vec::new).push(id);
                                }
                                _ => {
                                    return Err(syn::Error::new(
                                        id.span(),
                                        format!(
                                            "expected a stage (Handshake/Status/Login/Configuration/Play) \
                                             or a direction (Clientbound/Serverbound), found `{}`",
                                            text
                                        ),
                                    ));
                                }
                            }
                        }
                    }
                }
            }
        }
        fields.push(FieldDecl {
            vis: raw.vis,
            name: raw.name,
            ty: raw.ty,
            index,
            start,
            end,
            stages,
            directions,
        });
    }
    Ok(fields)
}

enum VersionArg {
    Start(LitStr),
    End(LitStr),
}

impl Parse for VersionArg {
    fn parse(input: ParseStream) -> Result<Self> {
        let id: Ident = input.parse()?;
        let _: Token![=] = input.parse()?;
        let value: LitStr = input.parse()?;
        match id.to_string().as_str() {
            "start" => Ok(VersionArg::Start(value)),
            "end" => Ok(VersionArg::End(value)),
            other => Err(syn::Error::new(
                id.span(),
                format!("expected `start` or `end`, found `{}`", other),
            )),
        }
    }
}

enum FieldPacketArg {
    Version {
        start: Option<String>,
        end: Option<String>,
        #[allow(dead_code)]
        span: Span,
    },
    Word(Ident),
}

impl Parse for FieldPacketArg {
    fn parse(input: ParseStream) -> Result<Self> {
        let id: Ident = input.parse()?;
        if id == "version" {
            let content;
            parenthesized!(content in input);
            let mut start = None;
            let mut end = None;
            let nested = content.parse_terminated(VersionArg::parse, Token![,])?;
            for arg in nested {
                match arg {
                    VersionArg::Start(v) => start = Some(v.value()),
                    VersionArg::End(v) => end = Some(v.value()),
                }
            }
            Ok(FieldPacketArg::Version {
                start,
                end,
                span: id.span(),
            })
        } else {
            Ok(FieldPacketArg::Word(id))
        }
    }
}

struct RawField {
    attrs: Vec<Attribute>,
    vis: Visibility,
    name: Ident,
    ty: Type,
}

impl Parse for RawField {
    fn parse(input: ParseStream) -> Result<Self> {
        let attrs = input.call(Attribute::parse_outer)?;
        let vis: Visibility = input.parse()?;
        let name: Ident = input.parse()?;
        let _: Token![:] = input.parse()?;
        let ty: Type = input.parse()?;
        Ok(RawField {
            attrs,
            vis,
            name,
            ty,
        })
    }
}
