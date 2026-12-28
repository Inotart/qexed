//! `autolink`：`register_doc_config!` 自动链接锚点生成器（内部模块）。
//!
//! 不依赖任何业务 crate（不认识 `a` / `d`），只依赖 `cargo_metadata`。
//! 用 `cargo metadata` 扫描工作区，找出「依赖 `qexed_doc` 且源码里写了
//! `register_doc_config!(Type, ...)`」的 crate，为其中每个注册类型生成一段锚点源码：
//!
//! ```ignore
//! extern "C" fn __qexed_doc_init_anchor_0() {
//!     let _: Option<fn() -> ::qexed_doc::DocSchema> =
//!         Some(<::a::AConfig as ::qexed_doc::DocSchemaOf>::schema);
//! }
//! #[used]
//! #[cfg_attr(windows, unsafe(link_section = ".CRT$XCU"))]
//! static __QEXED_DOC_INIT_ANCHOR_0: extern "C" fn() = __qexed_doc_init_anchor_0;
//! ```
//!
//! 这与 `inventory` 使用同一套静态初始化段机制：只要锚点所在的编译单元被链接，
//! 链接器就会把 `a` / `d` 等配置 crate 的目标文件拉进最终二进制，使
//! `qexed_doc::export_items()` 能拿到全部注册项。
//!
//! 因为本模块看不到 `::a::AConfig`，锚点不能在本 crate 内部 `include!`，
//! 必须由能解析这些类型的消费方（如文档生成器二进制）编译进去。
//! `qexed_doc::force_link!()` 展开时调用本模块生成锚点源码。

use std::fs;
use std::path::{Path, PathBuf};

use cargo_metadata::MetadataCommand;

/// 由任意包的 `Cargo.toml` 通过 `cargo metadata --no-deps` 找其所属 workspace 根，
/// 正确处理嵌套/排除目录，比单纯向上找 `[workspace]` 更准确。
pub fn workspace_root_of(manifest_path: &Path) -> Option<PathBuf> {
    let meta = MetadataCommand::new()
        .manifest_path(manifest_path)
        .no_deps()
        .exec()
        .ok()?;
    Some(PathBuf::from(meta.workspace_root.as_str()))
}

/// 读取工作区元数据，返回所有「声明了 `register_doc_config!` 且依赖 `qexed_doc`」的
/// crate 的锚点信息：`(逻辑 crate 名, 注册类型名)`。
///
/// 「逻辑 crate 名」是 `cargo metadata` 里依赖方引用该包时使用的 `rename`（若存在）或
/// lib target 名/包名做 `-`→`_` 规范化后的名字；与源码里 `::<crate>::<Type>` 写法一致。
pub fn registered_types(workspace_root: &Path) -> Vec<(String, String)> {
    let Ok(meta) = MetadataCommand::new()
        .manifest_path(workspace_root.join("Cargo.toml"))
        .exec()
    else {
        return Vec::new();
    };

    let mut registered_packages: Vec<&cargo_metadata::Package> = Vec::new();
    for id in &meta.workspace_members {
        let Some(pkg) = meta.packages.iter().find(|p| &p.id == id) else {
            continue;
        };
        let deps_qexed_doc = pkg
            .dependencies
            .iter()
            .any(|d| d.name == "qexed_doc" || d.rename.as_deref() == Some("qexed_doc"));
        if !deps_qexed_doc || !package_registers_doc_config(pkg) {
            continue;
        }
        registered_packages.push(pkg);
    }

    let mut out: Vec<(String, String)> = Vec::new();
    for pkg in registered_packages {
        let logical = logical_crate_name(&meta, pkg);
        for ty in registered_type_names(pkg) {
            out.push((logical.clone(), ty));
        }
    }
    out.sort();
    out.dedup();
    out
}

/// 生成锚点源码字符串（供消费方 `build.rs` 写进 `$OUT_DIR/force_link.rs`）。
pub fn generate_force_link(workspace_root: &Path) -> String {
    let types = registered_types(workspace_root);
    let mut s = String::new();
    s.push_str("// 由 qexed_doc_autolink::generate_force_link 自动生成，请勿手动编辑。\n");
    s.push_str("// 目的：让 `inventory` 的静态注册项所在目标文件被链接器加载。\n\n");
    if types.is_empty() {
        s.push_str("// 工作区中没有找到 `register_doc_config!`，无锚点。\n");
        return s;
    }
    for (i, (crate_name, type_name)) in types.iter().enumerate() {
        s.push_str(&format!(
            "extern \"C\" fn __qexed_doc_init_anchor_{i}() {{\n    let _: ::std::option::Option<fn() -> ::qexed_doc::DocSchema> =\n        ::std::option::Option::Some(<::{crate_name}::{type_name} as ::qexed_doc::DocSchemaOf>::schema);\n}}\n\n#[used]\n#[cfg_attr(target_os = \"linux\", unsafe(link_section = \".init_array\"))]\n#[cfg_attr(target_os = \"macos\", unsafe(link_section = \"__DATA,__mod_init_func\"))]\n#[cfg_attr(target_os = \"ios\", unsafe(link_section = \"__DATA,__mod_init_func\"))]\n#[cfg_attr(windows, unsafe(link_section = \".CRT$XCU\"))]\nstatic __QEXED_DOC_INIT_ANCHOR_{i}: extern \"C\" fn() = __qexed_doc_init_anchor_{i};\n\n",
            crate_name = crate_name,
            type_name = type_name,
            i = i,
        ));
    }
    s
}

/// 返回工作区内所有 `Cargo.toml` 与 `.rs` 源文件路径。
///
/// 供 `qexed_doc::force_link!()` 过程宏生成 `include_str!` 依赖，让 rustc 的
/// dep-info 跟踪这些文件：任一源码变化都会触发重新展开宏、重新生成锚点。
pub fn watch_files(workspace_root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let root_manifest = workspace_root.join("Cargo.toml");
    if root_manifest.is_file() {
        out.push(root_manifest);
    }
    for pkg in workspace_members(workspace_root) {
        let manifest = pkg.join("Cargo.toml");
        if manifest.is_file() {
            out.push(manifest);
        }
        let src = pkg.join("src");
        if src.is_dir() {
            collect_rs_files(&src, &mut out);
        }
    }
    out.sort();
    out.dedup();
    out
}

fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            collect_rs_files(&p, out);
        } else if p.extension().and_then(|s| s.to_str()) == Some("rs") {
            out.push(p);
        }
    }
}

fn workspace_members(workspace_root: &Path) -> Vec<PathBuf> {
    let Ok(meta) = MetadataCommand::new()
        .manifest_path(workspace_root.join("Cargo.toml"))
        .exec()
    else {
        return Vec::new();
    };
    meta.packages
        .iter()
        .filter(|p| meta.workspace_members.contains(&p.id))
        .filter_map(|p| p.manifest_path.parent().map(|p| PathBuf::from(p.as_str())))
        .collect()
}

fn package_registers_doc_config(pkg: &cargo_metadata::Package) -> bool {
    let src = pkg
        .manifest_path
        .parent()
        .map(|p| p.join("src"))
        .unwrap_or_default();
    scan_rs_for_marker(src.as_std_path(), "register_doc_config!")
}

fn logical_crate_name(meta: &cargo_metadata::Metadata, pkg: &cargo_metadata::Package) -> String {
    let target_names: Vec<&str> = {
        let mut v = vec![pkg.name.as_str()];
        for t in pkg.targets.iter().filter(|t| {
            t.kind.iter().any(|k| {
                matches!(
                    k,
                    cargo_metadata::TargetKind::Lib
                        | cargo_metadata::TargetKind::RLib
                        | cargo_metadata::TargetKind::DyLib
                )
            })
        }) {
            v.push(t.name.as_str());
        }
        v
    };

    for other in meta.packages.iter() {
        if other.id == pkg.id {
            continue;
        }
        for d in &other.dependencies {
            if matches!(
                d.kind,
                cargo_metadata::DependencyKind::Build | cargo_metadata::DependencyKind::Development
            ) {
                continue;
            }
            if (d.name == *pkg.name || target_names.iter().any(|n| d.name == *n))
                && let Some(rename) = &d.rename
            {
                return rename.replace('-', "_");
            }
        }
    }

    pkg.targets
        .iter()
        .find(|t| {
            t.kind
                .iter()
                .any(|k| matches!(k, cargo_metadata::TargetKind::Lib | cargo_metadata::TargetKind::RLib))
        })
        .map(|t| t.name.clone())
        .unwrap_or_else(|| pkg.name.replace('-', "_"))
}

fn registered_type_names(pkg: &cargo_metadata::Package) -> Vec<String> {
    let src = pkg
        .manifest_path
        .parent()
        .map(|p| p.join("src"))
        .unwrap_or_default();
    let mut out = Vec::new();
    collect_registered_types(src.as_std_path(), &mut out);
    out.sort();
    out.dedup();
    out
}

fn collect_registered_types(dir: &Path, out: &mut Vec<String>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            collect_registered_types(&p, out);
        } else if p.extension().and_then(|s| s.to_str()) == Some("rs")
            && let Ok(text) = fs::read_to_string(&p)
        {
            for ty in extract_register_arg(&text) {
                out.push(ty);
            }
        }
    }
}

fn extract_register_arg(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let marker = "register_doc_config!";
    let mut rest = text;
    while let Some(pos) = rest.find(marker) {
        rest = &rest[pos + marker.len()..];
        let rest = rest.trim_start();
        let Some(rest) = rest.strip_prefix('(') else { continue };
        let mut depth = 0i32;
        let mut end = rest.len();
        for (i, c) in rest.char_indices() {
            match c {
                '(' | '[' | '{' | '<' => depth += 1,
                ')' | ']' | '}' | '>' => {
                    if depth == 0 && c == ')' {
                        end = i;
                        break;
                    }
                    depth -= 1;
                }
                ',' if depth == 0 => {
                    end = i;
                    break;
                }
                _ => {}
            }
        }
        let raw = rest[..end].trim();
        let ty = raw.rsplit("::").next().unwrap_or(raw).trim().to_string();
        if !ty.is_empty() {
            out.push(ty);
        }
    }
    out
}

fn scan_rs_for_marker(dir: &Path, marker: &str) -> bool {
    let Ok(rd) = fs::read_dir(dir) else { return false };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            if scan_rs_for_marker(&p, marker) {
                return true;
            }
        } else if p.extension().and_then(|s| s.to_str()) == Some("rs")
            && let Ok(text) = fs::read_to_string(&p)
            && text.contains(marker)
        {
            return true;
        }
    }
    false
}
