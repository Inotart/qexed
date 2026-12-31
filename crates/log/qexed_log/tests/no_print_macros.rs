//! 项目级禁令守卫：禁止使用 `println!` / `print!` / `eprintln!` / `eprint!`，
//! 并禁止 `qexed_server` 运行时依赖闭包调用 `qexed_log::stdout_line` /
//! `stdout_write` / `stderr_line` / `stderr_write` 或直接写 stdout/stderr。
//!
//! - 运行日志走 `log::{trace,debug,info,warn,error}!`（由 `qexed_log::init` 注册）；
//!   调试信息使用 `log::debug!` / `tklog::debug!`；
//! - 仅独立 CLI 二进制/示例/测试可把 `qexed_log::stdout_line` / `stdout_write` 用于
//!   机器可解析的结构化输出；
//! - `build.rs` 的 Cargo 指令（`cargo:rerun-if-changed=...`）用 `writeln!(stdout)` 输出。
//!
//! 本测试挂在 `qexed_log` 下，随 `cargo test --workspace` 自动执行。

use std::path::{Path, PathBuf};

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .and_then(Path::parent)
        .expect("qexed_log lives at <root>/crates/log/qexed_log")
        .to_path_buf()
}

/// 去掉行内 `//` 注释（粗略跳过字符串字面量内的 `//`）。
fn strip_line_comment(line: &str) -> &str {
    let mut in_string = false;
    let mut escaped = false;
    let bytes = line.as_bytes();
    for (i, b) in bytes.iter().enumerate() {
        if escaped {
            escaped = false;
            continue;
        }
        match *b {
            b'\\' if in_string => escaped = true,
            b'"' => in_string = !in_string,
            b'/' if !in_string && bytes.get(i + 1) == Some(&b'/') => {
                return &line[..i];
            }
            _ => {}
        }
    }
    line
}

fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n == "target" || n == ".git") {
                continue;
            }
            collect_rs_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn no_println_or_print_macros_in_workspace() {
    let root = workspace_root();
    let crates_dir = root.join("crates");
    assert!(crates_dir.is_dir(), "missing crates directory");
    let mut files = Vec::new();
    collect_rs_files(&crates_dir, &mut files);
    assert!(files.len() > 100, "unexpectedly few Rust sources");

    let mut violations = Vec::new();
    for path in &files {
        let Ok(content) = std::fs::read_to_string(path) else {
            continue;
        };
        for (idx, line) in content.lines().enumerate() {
            let code = strip_line_comment(line);
            for macro_name in ["println!", "print!", "eprintln!", "eprint!"] {
                if let Some(pos) = code.find(macro_name) {
                    let before = code[..pos].chars().next_back();
                    let is_ident = before.is_some_and(|c| c.is_alphanumeric() || c == '_');
                    let after = code[pos + macro_name.len()..]
                        .trim_start()
                        .chars()
                        .next();
                    if !is_ident && after == Some('(') {
                        violations.push(format!(
                            "{}:{}: {}",
                            path.strip_prefix(&root).unwrap_or(path).display(),
                            idx + 1,
                            line.trim()
                        ));
                    }
                }
            }
        }
    }
    assert!(
        violations.is_empty(),
        "禁止使用 println!/print!/eprintln!/eprint!（运行日志请用 log::*，调试信息用 log::debug!/tklog::debug!；仅独立 CLI 工具可用 qexed_log::stdout_line/stdout_write/stderr_line/stderr_write）：\n{}",
        violations.join("\n")
    );
}

fn extract_package_override(value: &str) -> Option<String> {
    let idx = value.find("package")?;
    let rest = value[idx + "package".len()..].trim_start();
    let rest = rest.strip_prefix('=')?.trim_start();
    let rest = rest.strip_prefix('"')?;
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

fn parse_manifest(manifest: &str) -> (Option<String>, Vec<String>) {
    let mut section = String::new();
    let mut package_name = None;
    let mut dependencies = Vec::new();
    for raw in manifest.lines() {
        let line = strip_line_comment(raw).trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line.trim_matches(['[', ']']).trim().to_string();
            if let Some(rest) = section
                .strip_prefix("dependencies.")
                .or_else(|| section.strip_prefix("build-dependencies."))
            {
                dependencies.push(rest.split('.').next().unwrap_or(rest).to_string());
            }
            continue;
        }
        let Some((lhs, rhs)) = line.split_once('=') else {
            continue;
        };
        let lhs = lhs.trim();
        let rhs = rhs.trim();
        if section == "package" && lhs == "name" {
            package_name = Some(rhs.trim_matches('"').to_string());
            continue;
        }
        if section == "dependencies"
            || section == "build-dependencies"
            || (section.starts_with("target.")
                && (section.ends_with(".dependencies")
                    || section.ends_with(".build-dependencies")))
        {
            let key = lhs.split('.').next().unwrap_or(lhs).trim().trim_matches('"');
            if !key.is_empty() {
                if let Some(package) = extract_package_override(rhs) {
                    dependencies.push(package);
                }
                dependencies.push(key.to_string());
            }
        } else if (section.starts_with("dependencies.")
            || section.starts_with("build-dependencies."))
            && lhs == "package"
        {
            dependencies.push(rhs.trim_matches('"').to_string());
        }
    }
    (package_name, dependencies)
}

fn collect_runtime_rs_files(dir: &Path, include_bins: bool, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if matches!(name, "target" | ".git" | "tests" | "examples" | "benches") {
                continue;
            }
            if !include_bins && path.file_name().is_some_and(|n| n == "bin") {
                continue;
            }
            collect_runtime_rs_files(&path, include_bins, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// 启动 `bin qexed_server` 会加载其普通/构建依赖闭包中的 lib 与主二进制代码；
/// 这些运行时源码不得调用 `qexed_log::stdout_line/stdout_write/stderr_line/stderr_write`
/// 或直接写 stdout/stderr（调试信息应使用 `log::debug!()` / `tklog::debug!()`）。
#[test]
fn no_direct_stdio_in_qexed_server_runtime_closure() {
    let root = workspace_root();
    let mut manifests = Vec::new();
    for base in ["crates", "plugins"] {
        let dir = root.join(base);
        if !dir.is_dir() {
            continue;
        }
        let mut stack = vec![dir];
        while let Some(current) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&current) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
                    if !matches!(name, "target" | ".git" | "node_modules") {
                        stack.push(path);
                    }
                } else if path.file_name().is_some_and(|n| n == "Cargo.toml") {
                    manifests.push(path);
                }
            }
        }
    }
    let mut packages: std::collections::HashMap<String, (PathBuf, Vec<String>)> =
        std::collections::HashMap::new();
    for manifest in manifests {
        let Ok(content) = std::fs::read_to_string(&manifest) else {
            continue;
        };
        let (name, deps) = parse_manifest(&content);
        let Some(name) = name else { continue };
        let dir = manifest.parent().unwrap_or(&root).to_path_buf();
        packages.insert(name, (dir, deps));
    }
    let mut closure = std::collections::HashSet::new();
    let mut pending = vec!["qexed_server".to_string()];
    while let Some(name) = pending.pop() {
        if !closure.insert(name.clone()) {
            continue;
        }
        if let Some((_, deps)) = packages.get(&name) {
            for dep in deps {
                if packages.contains_key(dep) && !closure.contains(dep) {
                    pending.push(dep.clone());
                }
            }
        }
    }
    assert!(
        closure.contains("qexed_server") && closure.len() > 5,
        "failed to resolve qexed_server dependency closure"
    );
    let forbidden = [
        "stdout_line",
        "stdout_write",
        "stderr_line",
        "stderr_write",
        "std::io::stdout",
        "std::io::stderr",
    ];
    let mut violations = Vec::new();
    for name in &closure {
        if name == "qexed_log" {
            continue;
        }
        let Some((dir, _)) = packages.get(name) else {
            continue;
        };
        let mut files = Vec::new();
        collect_runtime_rs_files(&dir.join("src"), name == "qexed_server", &mut files);
        for path in files {
            let Ok(content) = std::fs::read_to_string(&path) else {
                continue;
            };
            for (idx, line) in content.lines().enumerate() {
                let code = strip_line_comment(line);
                for token in forbidden {
                    if code.contains(token) {
                        violations.push(format!(
                            "{}:{}: {}",
                            path.strip_prefix(&root).unwrap_or(&path).display(),
                            idx + 1,
                            line.trim()
                        ));
                        break;
                    }
                }
            }
        }
    }
    assert!(
        violations.is_empty(),
        "qexed_server 运行时依赖闭包禁止使用 qexed_log::stdout_line/stdout_write/stderr_line/stderr_write 或直接写 stdout/stderr（调试信息请用 log::debug! / tklog::debug!）：\n{}",
        violations.join("\n")
    );
}
