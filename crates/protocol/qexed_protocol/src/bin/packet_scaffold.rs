//! 脚手架生成器：按包名在 `src/packets/` 下创建**缺失**的包声明文件。
//!
//! 硬性约束：**绝不覆盖已有文件**。手写内容原样保留。
//!
//! 用法：
//! - `cargo run -p qexed_protocol --bin packet_scaffold`            创建缺失文件；
//! - `cargo run -p qexed_protocol --bin packet_scaffold -- --check` 只报告漂移，不写文件。
//!
//! 漂移三类：
//! 1. JSON 有但文件缺 —— 可自动创建；
//! 2. JSON 新增了组合但已有文件里没有对应 struct —— 只报；
//! 3. 文件在 JSON 并集里已不存在 —— 只报，不删。

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;

use qexed_protocol::verify::{data_dir, scan_json_union};

fn packets_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src").join("packets")
}

fn module_of(name: &str) -> String {
    let base = name.split_once(':').map(|(_, r)| r).unwrap_or(name);
    base.replace('/', "_")
}

fn pascal_of(module: &str) -> String {
    let mut out = String::new();
    for part in module.split('_') {
        let mut cs = part.chars();
        if let Some(c) = cs.next() {
            out.extend(c.to_uppercase());
            out.push_str(cs.as_str());
        }
    }
    out
}

fn stage_pascal(stage: &str) -> &'static str {
    match stage {
        "handshake" => "Handshake",
        "status" => "Status",
        "login" => "Login",
        "configuration" => "Configuration",
        _ => "Play",
    }
}

fn direction_pascal(direction: &str) -> &'static str {
    match direction {
        "clientbound" => "Clientbound",
        _ => "Serverbound",
    }
}

/// 新文件的模板内容：按该包名下的全部组合各生成一个空 struct。
fn template(name: &str, module: &str, combos: &BTreeSet<(String, String)>) -> String {
    let pascal = pascal_of(module);
    let mut out = String::new();
    out.push_str(&format!("//! `{}`。\n\n", name));
    out.push_str("use qexed_packet_macros::versioned;\n\n");
    out.push_str("versioned! {\n");
    for (stage, direction) in combos {
        let struct_name = format!(
            "{}{}{}",
            pascal,
            stage_pascal(stage),
            direction_pascal(direction)
        );
        out.push_str(&format!(
            "    #[packet(name = {:?}, stage = {}, direction = {})]\n    pub struct {} {{\n        // TODO: 声明字段\n    }}\n\n",
            name,
            stage_pascal(stage),
            direction_pascal(direction),
            struct_name
        ));
    }
    out.push_str("}\n");
    out
}

/// 提取 `stage = ...` / `direction = ...` 的全部取值（单值或 `[A, B]` 数组）。
fn extract_values(header: &str, key: &str) -> Vec<String> {
    let mut out = Vec::new();
    let Some(pos) = header.find(&format!("{} =", key)) else {
        return out;
    };
    let after = &header[pos + key.len() + 2..];
    let (segment, is_array) = match after.trim_start().starts_with('[') {
        true => {
            let start = after.find('[').expect("bracket");
            let end = after.find(']').expect("closing bracket");
            (&after[start + 1..end], true)
        }
        false => {
            let end = after.find(',').unwrap_or(after.len());
            (&after[..end], false)
        }
    };
    let _ = is_array;
    for part in segment.split(',') {
        // 去掉属性结尾的 `)` / `]` 等非标识符字符。
        let token: String = part
            .trim()
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        if token.is_empty() {
            continue;
        }
        out.push(token);
    }
    out
}

fn lower_stage(s: &str) -> &'static str {
    match s {
        "Handshake" => "handshake",
        "Status" => "status",
        "Login" => "login",
        "Configuration" => "configuration",
        _ => "play",
    }
}

fn lower_direction(d: &str) -> &'static str {
    match d {
        "Clientbound" => "clientbound",
        _ => "serverbound",
    }
}

/// 已存在文件里声明过的组合：解析 `#[packet(name = ..., stage = ..., direction = ...)]`，
/// stage / direction 支持单值与数组，取其笛卡尔积。
fn declared_in_file(text: &str, name: &str) -> BTreeSet<(String, String)> {
    let mut out = BTreeSet::new();
    let needle = format!("name = {:?}", name);
    let mut rest = text;
    while let Some(pos) = rest.find(&needle) {
        let after = &rest[pos..];
        // 属性头一直延伸到 `pub struct` 之前（属性可能跨多行）。
        let end = after.find("pub struct").unwrap_or(after.len());
        let header = &after[..end];
        let stages = extract_values(header, "stage");
        let directions = extract_values(header, "direction");
        for s in &stages {
            for d in &directions {
                out.insert((lower_stage(s).to_string(), lower_direction(d).to_string()));
            }
        }
        rest = &after[needle.len()..];
    }
    out
}

fn main() {
    let check_only = std::env::args().any(|a| a == "--check");
    let dir = packets_dir();
    let union = scan_json_union();

    // 模块 -> (包名, 组合集合)
    let mut by_module: BTreeMap<String, (String, BTreeSet<(String, String)>)> = BTreeMap::new();
    for ((name, stage, direction), _) in &union {
        let entry = by_module
            .entry(module_of(name))
            .or_insert_with(|| (name.clone(), BTreeSet::new()));
        entry.1.insert((stage.clone(), direction.clone()));
    }

    let mut missing_files: Vec<String> = Vec::new();
    let mut missing_structs: Vec<String> = Vec::new();
    let mut stale_files: Vec<String> = Vec::new();
    let mut created: Vec<String> = Vec::new();

    for (module, (name, combos)) in &by_module {
        let path = dir.join(format!("{}.rs", module));
        if !path.exists() {
            missing_files.push(format!("{} ({})", module, name));
            if !check_only {
                fs::create_dir_all(&dir).expect("cannot create src/packets");
                // 绝不覆盖：create_new 保证已存在则失败。
                use std::io::Write;
                let mut f = fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&path)
                    .unwrap_or_else(|e| panic!("cannot create {}: {}", path.display(), e));
                f.write_all(template(name, module, combos).as_bytes())
                    .expect("cannot write template");
                created.push(path.display().to_string());
            }
            continue;
        }
        let text = fs::read_to_string(&path).expect("cannot read existing packet file");
        let declared = declared_in_file(&text, name);
        for combo in combos.difference(&declared) {
            missing_structs.push(format!(
                "{} ({}/{}) in {}",
                name, combo.0, combo.1, module
            ));
        }
    }

    // 第三类漂移：文件在 JSON 并集里已不存在（只报，不删）。
    if dir.is_dir() {
        for entry in fs::read_dir(&dir).expect("cannot read src/packets") {
            let path = entry.expect("bad dir entry").path();
            if !path.extension().is_some_and(|x| x == "rs") {
                continue;
            }
            let stem = path.file_stem().expect("stem").to_string_lossy().to_string();
            if stem == "mod" {
                continue;
            }
            if !by_module.contains_key(&stem) {
                stale_files.push(path.display().to_string());
            }
        }
    }

    let _ = data_dir();

    qexed_log::stdout_line(&format!("=== packet scaffold {} ===", if check_only { "check" } else { "run" }));
    qexed_log::stdout_line(&format!("JSON union combinations: {}", union.len()));
    qexed_log::stdout_line(&format!("packet modules: {}", by_module.len()));
    if !missing_files.is_empty() {
        qexed_log::stdout_line(&format!("\n[1] JSON 有但文件缺（可自动创建）：{}", missing_files.len()));
        for m in &missing_files {
            qexed_log::stdout_line(&format!("    - {}", m));
        }
    }
    if !missing_structs.is_empty() {
        qexed_log::stdout_line(&format!("\n[2] JSON 新增了组合但已有文件里没有对应 struct（只报）：{}", missing_structs.len()));
        for m in &missing_structs {
            qexed_log::stdout_line(&format!("    - {}", m));
        }
    }
    if !stale_files.is_empty() {
        qexed_log::stdout_line(&format!("\n[3] 文件在 JSON 并集里已不存在（只报，不删）：{}", stale_files.len()));
        for m in &stale_files {
            qexed_log::stdout_line(&format!("    - {}", m));
        }
    }
    if !created.is_empty() {
        qexed_log::stdout_line(&format!("\n已创建 {} 个缺失文件（未覆盖任何已有文件）：", created.len()));
        for c in &created {
            qexed_log::stdout_line(&format!("    + {}", c));
        }
    }
    if missing_files.is_empty() && missing_structs.is_empty() && stale_files.is_empty() {
        qexed_log::stdout_line("\n无漂移。");
    }
}
