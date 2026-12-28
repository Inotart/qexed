//! 粘合层：`packet_glue!` 为全量 (name, stage, direction) 并集生成类型存在性保证。
//!
//! 展开三件事：
//! 1. `packets_generated::<模块>`：为每个组合生成**真实的**类型别名（`pub type Probe_...`），
//!    已声明组合指向 `versioned!` 生成的版本别名，未声明组合指向占位类型。
//!    因为这些别名必须通过编译，所以 `PACKET_COMBOS.type_path` 一定是可解析的 Rust 类型。
//! 2. 占位类型：空 struct + `pub const FIELDS_DECLARED: bool = false;` + 版本别名。
//! 3. ID：键 = (protocol, stage, direction, name)，与 struct 无关；每协议×每组合一个常量，
//!    外加 `<模块>_id(protocol, stage, direction) -> Option<i32>` 查表函数。

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::Ident;

use crate::parse::{Decl, VersionedInput};
use crate::tables;

/// 一个已声明的组合（由粘合层扫描源码得到，不依赖宏展开顺序）。
#[derive(Clone, Debug)]
struct Declared {
    module: String,
    struct_name: String,
    class_at: BTreeMap<String, usize>,
}

/// 扫描 `src/packets/*.rs`，提取全部 `#[packet(...)]` 声明。
///
/// 粘合层不依赖 `versioned!` 的展开顺序：它直接解析源码，确定性地得到
/// 每个已声明组合的 struct 名与模块名。
fn scan_declarations() -> (BTreeMap<(String, String, String), Declared>, Vec<String>) {
    let manifest = PathBuf::from(
        std::env::var("CARGO_MANIFEST_DIR").unwrap_or_else(|_| ".".to_string()),
    );
    let dir = manifest.join("src").join("packets");
    let mut out: BTreeMap<(String, String, String), Declared> = BTreeMap::new();
    let mut errors: Vec<String> = Vec::new();

    let Ok(entries) = std::fs::read_dir(&dir) else {
        return (out, errors);
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "rs"))
        .collect();
    paths.sort();

    for path in paths {
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(file) = syn::parse_file(&text) else {
            continue;
        };
        for item in &file.items {
            let syn::Item::Macro(m) = item else { continue };
            if !m.mac.path.is_ident("versioned") {
                continue;
            }
            let Ok(input) = syn::parse2::<VersionedInput>(m.mac.tokens.clone()) else {
                continue;
            };
            for decl in input.items {
                let Decl::Packet(p) = decl else { continue };
                let module = tables::module_of(&p.packet_name);
                let struct_name = p.name.to_string();
                for stage in &p.stages {
                    let Some(st) = normalize_stage(stage) else { continue };
                    for direction in &p.directions {
                        let Some(dir) = normalize_direction(direction) else { continue };
                        let mut class_at = BTreeMap::new();
                        for v in tables::combo_versions(&p.packet_name, &st, &dir) {
                            class_at.insert(v.to_string(), 0usize);
                        }
                        let key = (p.packet_name.clone(), st.clone(), dir.clone());
                        if let Some(prev) = out.get(&key) {
                            if prev.struct_name != struct_name {
                                errors.push(format!(
                                    "packet combination `{}` ({}/{}) is already covered by struct `{}`; \
                                     two structs must not cover the same combination",
                                    p.packet_name, st, dir, prev.struct_name
                                ));
                            }
                            continue;
                        }
                        out.insert(
                            key,
                            Declared {
                                module: module.clone(),
                                struct_name: struct_name.clone(),
                                class_at,
                            },
                        );
                    }
                }
            }
        }
    }
    (out, errors)
}

fn normalize_stage(ident: &Ident) -> Option<String> {
    match ident.to_string().as_str() {
        "Handshake" => Some("handshake".to_string()),
        "Status" => Some("status".to_string()),
        "Login" => Some("login".to_string()),
        "Configuration" => Some("configuration".to_string()),
        "Play" => Some("play".to_string()),
        _ => None,
    }
}

fn normalize_direction(ident: &Ident) -> Option<String> {
    match ident.to_string().as_str() {
        "Clientbound" | "Client" => Some("clientbound".to_string()),
        "Serverbound" | "Server" => Some("serverbound".to_string()),
        _ => None,
    }
}

fn version_suffix(v: &str) -> String {
    v.split('.').collect::<Vec<_>>().join("_")
}

/// 探针别名名：`<模块大写>_<STAGE>_<DIRECTION>_<版本下划线>`，由组合确定性推导，
/// 独立校验 bin 用同一规则从 JSON 反推并断言其存在。
fn probe_name(module: &str, stage: &str, direction: &str, version: &str) -> String {
    format!(
        "PROBE_{}_{}_{}_{}",
        module.to_ascii_uppercase(),
        stage.to_ascii_uppercase(),
        direction.to_ascii_uppercase(),
        version_suffix(version)
    )
}

/// 未声明组合的占位类型 + 版本别名。
fn placeholder(name: &str, module: &str, stage: &str, direction: &str) -> TokenStream {
    let pascal = tables::pascal_of(module);
    let struct_name = Ident::new(
        &format!(
            "{}{}{}",
            pascal,
            tables::stage_pascal(stage),
            tables::direction_pascal(direction)
        ),
        Span::call_site(),
    );
    let mut out = quote! {
        /// 该组合在 JSON 并集里存在，但 Rust 侧尚未声明字段；由粘合层生成占位类型。
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub struct #struct_name;
        impl #struct_name {
            /// 占位类型：字段尚未声明。
            pub const FIELDS_DECLARED: bool = false;
        }
    };
    for version in tables::combo_versions(name, stage, direction) {
        let alias = Ident::new(
            &format!(
                "{}{}{}{}",
                pascal,
                version_suffix(version),
                tables::stage_pascal(stage),
                tables::direction_pascal(direction)
            ),
            Span::call_site(),
        );
        let probe = Ident::new(&probe_name(module, stage, direction, version), Span::call_site());
        out.extend(quote! {
            pub type #alias = #struct_name;
            pub type #probe = #struct_name;
        });
    }
    out
}

/// 已声明组合：探针别名指向 `versioned!` 生成的版本别名。
fn declared_probes(decl: &Declared, stage: &str, direction: &str) -> TokenStream {
    let module_ident = Ident::new(&decl.module, Span::call_site());
    let mut out = TokenStream::new();
    for (version, _class_idx) in &decl.class_at {
        let target = Ident::new(
            &format!(
                "{}{}{}{}",
                decl.struct_name,
                version_suffix(version),
                tables::stage_pascal(stage),
                tables::direction_pascal(direction)
            ),
            Span::call_site(),
        );
        let probe = Ident::new(
            &probe_name(&decl.module, stage, direction, version),
            Span::call_site(),
        );
        out.extend(quote! {
            pub type #probe = crate::packets::#module_ident::#target;
        });
    }
    out
}

/// ID 常量与查表函数；键 = (protocol, stage, direction, name)，与 struct 无关。
fn id_items(name: &str, module: &str, combos: &BTreeSet<(String, String)>) -> TokenStream {
    let screaming = tables::screaming_of(module);
    let fn_name = Ident::new(&format!("{}_id", module), Span::call_site());

    let mut consts = TokenStream::new();
    let mut arms = TokenStream::new();
    for (stage, direction) in combos {
        for (protocol, id) in tables::combo_protocol_ids(name, stage, direction) {
            let const_name = Ident::new(
                &format!(
                    "{}_ID_{}_{}_{}",
                    screaming,
                    protocol,
                    stage.to_ascii_uppercase(),
                    direction.to_ascii_uppercase()
                ),
                Span::call_site(),
            );
            consts.extend(quote! {
                /// 包 ID；键 = (protocol, stage, direction, name)。
                pub const #const_name: i32 = #id;
            });
            let s = proc_macro2::Literal::string(stage);
            let d = proc_macro2::Literal::string(direction);
            arms.extend(quote! {
                (#protocol, #s, #d) => Some(#id),
            });
        }
    }
    quote! {
        #consts
        /// 按 (protocol, stage, direction) 查包 ID；与具体 struct 无关。
        pub fn #fn_name(protocol: u32, stage: &str, direction: &str) -> Option<i32> {
            match (protocol, stage, direction) {
                #arms
                _ => None,
            }
        }
    }
}

/// `packet_glue!` 展开入口。必须在同一编译单元内所有 `versioned!` 之后调用。
pub fn expand_glue() -> TokenStream {
    let (declared, errors) = scan_declarations();
    if !errors.is_empty() {
        let msgs = errors
            .iter()
            .map(|m| proc_macro2::Literal::string(m))
            .collect::<Vec<_>>();
        return quote! {
            #(compile_error!(#msgs);)*
        };
    }

    // 按模块分组：(模块名 -> [(包名, stage, direction)])。
    let mut by_module: BTreeMap<String, Vec<(String, String, String)>> = BTreeMap::new();
    for (name, stage, direction) in tables::union_combos() {
        by_module
            .entry(tables::module_of(name))
            .or_default()
            .push(((*name).to_string(), (*stage).to_string(), (*direction).to_string()));
    }

    let mut generated = TokenStream::new();
    let mut combos_table = TokenStream::new();

    for (module, combos) in &by_module {
        let module_ident = Ident::new(module, Span::call_site());
        let mut declared_items = TokenStream::new();
        let mut placeholder_items = TokenStream::new();
        let mut id_ts = TokenStream::new();

        // 每个包名在该模块下的全部组合（ID 键含包名，必须按包名而非模块聚合）。
        let mut combos_of_name: BTreeMap<String, BTreeSet<(String, String)>> = BTreeMap::new();
        for (name, stage, direction) in combos {
            combos_of_name
                .entry(name.clone())
                .or_default()
                .insert((stage.clone(), direction.clone()));
        }
        for (name, set) in &combos_of_name {
            id_ts.extend(id_items(name, module, set));
        }

        for (name, stage, direction) in combos {
            let key = (name.clone(), stage.clone(), direction.clone());
            let declared_flag = declared.contains_key(&key);
            let type_path = match declared.get(&key) {
                Some(decl) => {
                    declared_items.extend(declared_probes(decl, stage, direction));
                    format!("crate::packets_generated::{}", module)
                }
                None => {
                    placeholder_items.extend(placeholder(name, module, stage, direction));
                    format!("crate::packets_generated::{}", module)
                }
            };

            let n = proc_macro2::Literal::string(name);
            let s = proc_macro2::Literal::string(stage);
            let d = proc_macro2::Literal::string(direction);
            let m = proc_macro2::Literal::string(module);
            let t = proc_macro2::Literal::string(&type_path);
            combos_table.extend(quote! {
                PacketCombo {
                    name: #n,
                    stage: #s,
                    direction: #d,
                    module: #m,
                    type_path: #t,
                    fields_declared: #declared_flag,
                },
            });
        }

        generated.extend(quote! {
            /// 粘合层：占位类型、探针别名与 ID 表。
            pub mod #module_ident {
                #declared_items
                #placeholder_items
                #id_ts
            }
        });
    }

    quote! {
        /// 粘合层生成的全部类型（未声明组合的占位类型 + 全部组合的探针别名 + ID 表）。
        pub mod packets_generated {
            #generated
        }

        /// 一个 (name, stage, direction) 组合在 Rust 侧的落点。
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub struct PacketCombo {
            pub name: &'static str,
            pub stage: &'static str,
            pub direction: &'static str,
            /// 所在模块名（包名去掉 `minecraft:` 前缀，`/` 归一为 `_`）。
            pub module: &'static str,
            /// 该组合对应的 Rust 类型所在模块路径。
            pub type_path: &'static str,
            /// true = 字段已在 `src/packets` 中声明；false = 粘合层占位类型。
            pub fields_declared: bool,
        }

        /// 全量 (name, stage, direction) 并集在 Rust 侧的落点表。
        pub static PACKET_COMBOS: &[PacketCombo] = &[
            #combos_table
        ];
    }
}
