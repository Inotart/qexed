//! 从 `qexed_protocol` 生成的 `packet_docs.json` 渲染协议数据包文档。
//!
//! 用法：
//! - `qexed_doc_protocol --input packet_docs.json --format markdown --out docs/protocol.md`
//! - `qexed_doc_protocol --input packet_docs.json --out-dir docs/protocol`
//! - `qexed_doc_protocol --input - --format json`

use std::fs;
use std::io::{Read as _, Write as _};
use std::path::Path;
use std::process::ExitCode;

use qexed_doc::protocol::ProtocolCatalog;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Format {
    Markdown,
    Json,
}

fn usage() -> String {
    [
        "用法: qexed_doc_protocol --input <packet_docs.json|-> [--format markdown|json]",
        "                          [--out <file>] [--out-dir <dir>]",
        "",
        "选项:",
        "  --input <path>   qexed_protocol 生成的 packet_docs.json；`-` 表示 stdin",
        "  --format <fmt>   markdown（默认）或 json",
        "  --out <file>     写入单个文件（默认 stdout）",
        "  --out-dir <dir>  仅 markdown：写入 index.md + packets/*.md",
        "  -h, --help       显示本帮助",
    ]
    .join("\n")
}

fn parse_args() -> Result<(String, Format, Option<String>, Option<String>, bool), String> {
    let mut input: Option<String> = None;
    let mut format = Format::Markdown;
    let mut out: Option<String> = None;
    let mut out_dir: Option<String> = None;
    let mut help = false;

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => help = true,
            "--input" => {
                input = Some(
                    args.next()
                        .ok_or_else(|| "--input 缺少路径参数".to_string())?,
                );
            }
            "--format" => {
                let value = args
                    .next()
                    .ok_or_else(|| "--format 缺少取值（markdown|json）".to_string())?;
                format = match value.as_str() {
                    "markdown" | "md" => Format::Markdown,
                    "json" => Format::Json,
                    other => return Err(format!("未知 --format 取值：{other}")),
                };
            }
            "--out" => {
                out = Some(
                    args.next()
                        .ok_or_else(|| "--out 缺少路径参数".to_string())?,
                );
            }
            "--out-dir" => {
                out_dir = Some(
                    args.next()
                        .ok_or_else(|| "--out-dir 缺少目录参数".to_string())?,
                );
            }
            other if other.starts_with('-') => {
                return Err(format!("未知参数：{other}"));
            }
            other => {
                if input.is_some() {
                    return Err(format!("多余的输入路径：{other}"));
                }
                input = Some(other.to_string());
            }
        }
    }

    if help {
        return Ok((String::new(), format, out, out_dir, true));
    }
    let input = input.ok_or_else(|| "缺少 --input <packet_docs.json|->".to_string())?;
    if out_dir.is_some() && format != Format::Markdown {
        return Err("--out-dir 仅支持 markdown 输出".to_string());
    }
    Ok((input, format, out, out_dir, false))
}

fn main() -> ExitCode {
    let (input, format, out, out_dir, help) = match parse_args() {
        Ok(parsed) => parsed,
        Err(err) => {
            let _ = writeln!(std::io::stderr(), "error: {err}\n\n{}", usage());
            return ExitCode::from(2);
        }
    };
    if help {
        let _ = writeln!(std::io::stdout(), "{}", usage());
        return ExitCode::SUCCESS;
    }

    let json = if input == "-" {
        let mut text = String::new();
        match std::io::stdin().read_to_string(&mut text) {
            Ok(_) => text,
            Err(err) => {
                let _ = writeln!(std::io::stderr(), "error: 读取 stdin 失败：{err}");
                return ExitCode::FAILURE;
            }
        }
    } else {
        match fs::read_to_string(&input) {
            Ok(text) => text,
            Err(err) => {
                let _ = writeln!(std::io::stderr(), "error: 读取 {input} 失败：{err}");
                return ExitCode::FAILURE;
            }
        }
    };

    let catalog = match ProtocolCatalog::from_json_str(&json) {
        Ok(catalog) => catalog,
        Err(err) => {
            let _ = writeln!(std::io::stderr(), "error: 解析协议文档 JSON 失败：{err}");
            return ExitCode::FAILURE;
        }
    };
    if let Err(err) = catalog.validate() {
        let _ = writeln!(std::io::stderr(), "error: 协议文档数据无效：{err}");
        return ExitCode::FAILURE;
    }

    if let Some(dir) = out_dir {
        let dir_path = Path::new(&dir);
        if let Err(err) = fs::create_dir_all(dir_path.join("packets")) {
            let _ = writeln!(std::io::stderr(), "error: 创建目录 {dir} 失败：{err}");
            return ExitCode::FAILURE;
        }
        for (relative, content) in catalog.render_markdown_pages() {
            let path = dir_path.join(relative);
            if let Some(parent) = path.parent() {
                match fs::create_dir_all(parent) {
                    Ok(()) => {}
                    Err(err) => {
                        let _ = writeln!(
                            std::io::stderr(),
                            "error: 创建目录 {} 失败：{err}",
                            parent.display()
                        );
                        return ExitCode::FAILURE;
                    }
                }
            }
            if let Err(err) = fs::write(&path, content) {
                let _ = writeln!(
                    std::io::stderr(),
                    "error: 写入 {} 失败：{err}",
                    path.display()
                );
                return ExitCode::FAILURE;
            }
        }
        let _ = writeln!(
            std::io::stdout(),
            "generated {} Markdown pages from {} packets",
            catalog.packets.len() + 1,
            catalog.packets.len()
        );
        return ExitCode::SUCCESS;
    }

    let rendered = match format {
        Format::Markdown => catalog.render_markdown(),
        Format::Json => catalog.to_json_pretty(),
    };
    if let Some(path) = out {
        if let Err(err) = fs::write(&path, &rendered) {
            let _ = writeln!(std::io::stderr(), "error: 写入 {path} 失败：{err}");
            return ExitCode::FAILURE;
        }
        let _ = writeln!(
            std::io::stdout(),
            "generated protocol docs: {} ({} bytes)",
            path,
            rendered.len()
        );
    } else {
        let mut stdout = std::io::stdout().lock();
        if let Err(err) = stdout.write_all(rendered.as_bytes()) {
            let _ = writeln!(std::io::stderr(), "error: 写入 stdout 失败：{err}");
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}
