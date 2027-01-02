//! 插件配置依赖门禁：禁止插件直接使用 `toml` / `toml_edit` / `qexed_toml`。
//!
//! 冻结`qexed_config` 1.0.0 的公开 API 不变；插件配置由核心侧
//! `qexed_kernel::config_host::PluginConfigHost` 独占文件 I/O 与 TOML 解析，
//! 通过 `PluginConfigRead` / `PluginConfigSave` 事件交换规范化 JSON，
//! 插件仅用 `qexed_config` 1.0.0 现有路径 API 或 `serde_json`，避免多个
//! TOML 版本与实现混入插件依赖闭包。本测试随 `cargo test --workspace` 强制执行。

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

const FORBIDDEN_TOML_CRATES: &[&str] = &["toml", "toml_edit", "qexed_toml"];
const DEP_SECTIONS: &[&str] = &["dependencies", "dev-dependencies", "build-dependencies"];

/// 允许直接使用 `toml` / `toml_edit` 的核心库白名单（相对仓库根的路径或路径前缀，附理由）。
///
/// - `crates/config/qexed_config`：冻结的 1.0.0 配置框架自身（文件级封装与路径校验）；
/// - `crates/config/qexed_toml`：TOML 文档封装库自身，包装 `toml_edit`；
/// - `crates/kernel/qexed_kernel`：`PluginManifest::parse_toml` 与 `PluginConfigHost` 核心侧解析；
/// - `crates/status/qexed_play_world/src/menus.rs`：既有菜单配置解析。
///
/// `crates/plugin/**` 与 `plugins/**` 永远不得进入白名单；由
/// `whitelist_never_includes_plugins` 强制断言。
const ALLOWED_CORE_TOML_PATHS: &[(&str, &str)] = &[
    (
        "crates/config/qexed_config",
        "冻结的 1.0.0 配置框架自身，提供文件级封装与路径校验",
    ),
    (
        "crates/config/qexed_toml",
        "TOML 文档封装库自身，包装 toml_edit",
    ),
    (
        "crates/kernel/qexed_kernel",
        "PluginManifest::parse_toml 与 PluginConfigHost 核心侧解析插件配置",
    ),
    (
        "crates/status/qexed_play_world/src/menus.rs",
        "既有菜单配置解析",
    ),
];

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("..")
}

fn rel_path(path: &Path) -> String {
    path.strip_prefix(repo_root())
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

fn walk_files(root: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        if name == "target" || name == ".git" {
            continue;
        }
        if path.is_dir() {
            walk_files(&path, out);
        } else if path.is_file() {
            out.push(path);
        }
    }
}

fn files_under(root: &Path, ext: &str) -> Vec<PathBuf> {
    let mut files = Vec::new();
    walk_files(root, &mut files);
    files.retain(|path| path.extension().and_then(|s| s.to_str()) == Some(ext));
    files.sort();
    files
}

fn plugin_manifests() -> Vec<PathBuf> {
    let root = repo_root();
    let mut manifests = Vec::new();
    for base in ["crates/plugin", "plugins"] {
        let dir = root.join(base);
        if !dir.is_dir() {
            continue;
        }
        manifests.extend(files_under(&dir, "toml").into_iter().filter(|path| {
            path.file_name().and_then(|s| s.to_str()) == Some("Cargo.toml")
        }));
    }
    manifests.sort();
    manifests
}

fn strip_line_comment(line: &str) -> &str {
    let mut in_string = false;
    let mut escaped = false;
    for (idx, ch) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' && in_string {
            escaped = true;
            continue;
        }
        if ch == '"' {
            in_string = !in_string;
            continue;
        }
        if ch == '#' && !in_string {
            return &line[..idx];
        }
    }
    line
}

/// 解析 Cargo.toml 中依赖段声明的包名（包含重命名依赖的 `package = "..."`）。
fn dependency_names(manifest: &Path) -> BTreeSet<String> {
    let Ok(text) = fs::read_to_string(manifest) else {
        return BTreeSet::new();
    };
    let mut names = BTreeSet::new();
    let mut in_dep_section = false;
    for raw in text.lines() {
        let line = strip_line_comment(raw).trim();
        if line.is_empty() {
            continue;
        }
        if let Some(header) = line.strip_prefix('[') {
            let header = header.trim_start_matches('[').trim_end_matches(']').trim();
            let last = header.rsplit('.').next().unwrap_or(header);
            let last = last.trim().trim_matches('"').trim_matches('\'');
            in_dep_section = DEP_SECTIONS.contains(&last);
            continue;
        }
        if !in_dep_section {
            continue;
        }
        let Some((lhs, rhs)) = line.split_once('=') else {
            continue;
        };
        let key = lhs.trim().trim_matches('"').trim_matches('\'');
        if key.is_empty() {
            continue;
        }
        if FORBIDDEN_TOML_CRATES.contains(&key) {
            names.insert(key.to_string());
        }
        if rhs.trim_start().starts_with('{')
            && let Some(package) = renamed_package(rhs)
        {
            names.insert(package);
        }
    }
    names
}

fn renamed_package(value: &str) -> Option<String> {
    let marker = value.find("package")?;
    let rest = value[marker + "package".len()..].trim_start();
    let rest = rest.strip_prefix('=')?.trim_start();
    let rest = rest.strip_prefix('"')?;
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

/// 将行注释、块注释与字符串字面量替换为空格，保留纯代码用于路径检测。
fn code_only(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut in_block_comment = false;
    for line in source.lines() {
        let chars: Vec<char> = line.chars().collect();
        let mut idx = 0;
        while idx < chars.len() {
            if in_block_comment {
                out.push(' ');
                if chars[idx] == '*' && idx + 1 < chars.len() && chars[idx + 1] == '/' {
                    out.push(' ');
                    idx += 2;
                    in_block_comment = false;
                } else {
                    idx += 1;
                }
                continue;
            }
            if chars[idx] == '/' && idx + 1 < chars.len() && chars[idx + 1] == '/' {
                out.push_str(&" ".repeat(chars.len() - idx));
                break;
            }
            if chars[idx] == '/' && idx + 1 < chars.len() && chars[idx + 1] == '*' {
                out.push_str("  ");
                idx += 2;
                in_block_comment = true;
                continue;
            }
            if chars[idx] == '"' {
                out.push(' ');
                idx += 1;
                while idx < chars.len() {
                    let ch = chars[idx];
                    out.push(' ');
                    idx += 1;
                    if ch == '\\' && idx < chars.len() {
                        out.push(' ');
                        idx += 1;
                    } else if ch == '"' {
                        break;
                    }
                }
                continue;
            }
            out.push(chars[idx]);
            idx += 1;
        }
        out.push('\n');
    }
    out
}

#[derive(Clone, PartialEq, Eq)]
enum Token {
    Ident(String),
    Colon,
}

fn tokenize(code: &str) -> Vec<Token> {
    let chars: Vec<char> = code.chars().collect();
    let mut tokens = Vec::new();
    let mut idx = 0;
    while idx < chars.len() {
        let ch = chars[idx];
        if ch.is_ascii_alphabetic() || ch == '_' {
            let start = idx;
            idx += 1;
            while idx < chars.len() && (chars[idx].is_ascii_alphanumeric() || chars[idx] == '_') {
                idx += 1;
            }
            tokens.push(Token::Ident(chars[start..idx].iter().collect()));
        } else if ch == ':' {
            tokens.push(Token::Colon);
            idx += 1;
        } else {
            idx += 1;
        }
    }
    tokens
}

/// 检测 `toml::` / `toml_edit::` / `qexed_toml::` 以及 `use toml[...]` 形态。
fn forbidden_path_uses(source: &str) -> BTreeSet<String> {
    let tokens = tokenize(&code_only(source));
    let mut hits = BTreeSet::new();
    for (idx, token) in tokens.iter().enumerate() {
        let Token::Ident(name) = token else {
            continue;
        };
        if !FORBIDDEN_TOML_CRATES.contains(&name.as_str()) {
            continue;
        }
        let qualified = matches!(
            tokens.get(idx + 1..idx + 3),
            Some([Token::Colon, Token::Colon])
        );
        let after_use = idx > 0 && matches!(&tokens[idx - 1], Token::Ident(word) if word == "use");
        if qualified || after_use {
            hits.insert(name.clone());
        }
    }
    hits
}

fn covered_by_whitelist(rel: &str) -> bool {
    ALLOWED_CORE_TOML_PATHS
        .iter()
        .any(|(prefix, _)| rel == *prefix || rel.starts_with(&format!("{prefix}/")))
}

#[test]
fn qexed_config_stays_frozen_at_version_1_0_0() {
    let manifest = repo_root().join("crates/config/qexed_config/Cargo.toml");
    let text = fs::read_to_string(&manifest).expect("qexed_config Cargo.toml");
    assert!(
        text.lines().any(|line| line.trim() == "version = \"1.0.0\""),
        "qexed_config 冻结基准为 version = \"1.0.0\"，不得改动"
    );

    let lib = fs::read_to_string(repo_root().join("crates/config/qexed_config/src/lib.rs"))
        .expect("qexed_config/src/lib.rs");
    for expected in [
        "pub use config::Config;",
        "pub use qexed_config_macros::app_config;",
        "pub use config_path::{",
        "    config_doc_path, plugin_config_file_at, plugin_data_dir_at, plugin_root_at,",
    ] {
        assert!(
            lib.contains(expected),
            "qexed_config 冻结的公开导出缺失: {expected}"
        );
    }
    assert!(
        !lib.contains("from_toml_str") && !lib.contains("toml_str"),
        "qexed_config 1.0.0 冻结：不得为插件配置需求扩展公开 API"
    );

    let mut src_entries: Vec<String> = fs::read_dir(repo_root().join("crates/config/qexed_config/src"))
        .expect("qexed_config/src")
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    src_entries.sort();
    assert_eq!(
        src_entries,
        vec!["config.rs", "config_path.rs", "error", "lib.rs"],
        "qexed_config 1.0.0 冻结：src/ 不得新增模块"
    );
}

#[test]
fn whitelist_never_includes_plugins() {
    let plugin_dirs: Vec<String> = plugin_manifests()
        .iter()
        .map(|manifest| rel_path(manifest.parent().unwrap_or(manifest)))
        .collect();
    assert!(!plugin_dirs.is_empty(), "未发现任何插件 Cargo.toml");

    for (path, reason) in ALLOWED_CORE_TOML_PATHS {
        assert!(!reason.trim().is_empty(), "白名单条目必须注明理由: {path}");
        assert!(
            !path.starts_with("crates/plugin/") && !path.starts_with("plugins/"),
            "白名单禁止包含插件路径: {path}"
        );
        assert!(
            repo_root().join(path).exists(),
            "白名单路径不存在: {path}"
        );
        for dir in &plugin_dirs {
            assert!(
                !dir.starts_with(path) && !path.starts_with(dir),
                "白名单与插件 crate 相交: {path} vs {dir}"
            );
        }
    }
    for dir in &plugin_dirs {
        assert!(
            !covered_by_whitelist(dir),
            "插件 crate 不得进入白名单: {dir}"
        );
    }
}

#[test]
fn plugin_manifests_do_not_depend_on_toml_crates() {
    let mut violations = Vec::new();
    for manifest in plugin_manifests() {
        let deps = dependency_names(&manifest);
        let forbidden: Vec<&str> = FORBIDDEN_TOML_CRATES
            .iter()
            .copied()
            .filter(|name| deps.contains(*name))
            .collect();
        if !forbidden.is_empty() {
            violations.push(format!("{}: {:?}", rel_path(&manifest), forbidden));
        }
    }
    assert!(
        violations.is_empty(),
        "插件禁止直接依赖 toml/toml_edit/qexed_toml，请改用 qexed_config：\n{}",
        violations.join("\n")
    );
}

#[test]
fn plugin_sources_do_not_use_toml_crates() {
    let mut violations = Vec::new();
    for manifest in plugin_manifests() {
        let crate_dir = manifest.parent().unwrap_or(&manifest);
        for source in files_under(crate_dir, "rs") {
            let Ok(text) = fs::read_to_string(&source) else {
                continue;
            };
            let hits = forbidden_path_uses(&text);
            if !hits.is_empty() {
                violations.push(format!("{}: {:?}", rel_path(&source), hits));
            }
        }
    }
    assert!(
        violations.is_empty(),
        "插件源码禁止直接调用 toml::/toml_edit::/qexed_toml::，请由核心 PluginConfigHost 经 PluginConfigRead 提供结构化配置：\n{}",
        violations.join("\n")
    );
}

#[test]
fn core_toml_usage_stays_within_whitelist() {
    let crates_dir = repo_root().join("crates");
    let mut violations = Vec::new();
    for source in files_under(&crates_dir, "rs") {
        let Ok(text) = fs::read_to_string(&source) else {
            continue;
        };
        let hits = forbidden_path_uses(&text);
        if !hits.is_empty() {
            let rel = rel_path(&source);
            if !covered_by_whitelist(&rel) {
                violations.push(format!("{rel}: {:?}", hits));
            }
        }
    }
    assert!(
        violations.is_empty(),
        "白名单之外的核心库不得直接使用 toml/toml_edit/qexed_toml：\n{}",
        violations.join("\n")
    );
}
