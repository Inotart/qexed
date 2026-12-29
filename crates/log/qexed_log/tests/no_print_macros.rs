//! 项目级禁令守卫：禁止使用 `println!` / `print!` / `eprintln!` / `eprint!`。
//!
//! - 运行日志走 `log::{trace,debug,info,warn,error}!`（由 `qexed_log::init` 注册）；
//! - CLI 结构化 stdout 走 `qexed_log::stdout_line` / `qexed_log::stdout_write`；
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
        "禁止使用 println!/print!/eprintln!/eprint!（请用 log::* 或 qexed_log::stdout_line/stdout_write/stderr_line/stderr_write）：\n{}",
        violations.join("\n")
    );
}
