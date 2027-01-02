//! Minecraft 颜色/格式码 → ANSI SGR 转换与可见显示宽度计算。
//!
//! - [`minecraft_to_ansi`] 将 `§0..§f` / `&0..&f`（大小写不敏感）与
//!   `§k/o/l/m/n/r` 映射到 ANSI SGR；非格式码保持原样，与
//!   `qexed_code_of_conduct::strip_formatting_codes` 的规则一致；
//! - [`visible_width`] 剔除所有 ANSI SGR 与 Minecraft 格式码后按 Unicode
//!   显示宽度计算（中文/全角 = 2 列），供列宽排版与光标定位使用。

/// ANSI 全复位序列。
pub const ANSI_RESET: &str = "\x1b[0m";

/// 按 no-color.org 约定，`NO_COLOR` 环境变量存在时禁用彩色输出。
pub fn color_disabled_by_env() -> bool {
    std::env::var_os("NO_COLOR").is_some()
}

/// 将 Minecraft `§`/`&` 颜色与格式码转换为 ANSI SGR 序列。
///
/// - `0-9`：ANSI 30-37；`a-f`：ANSI 90-97（亮色）；`r`：`\x1b[0m` 复位；
/// - `k`（混淆/隐藏 8）、`o`（斜体 3）、`l`（粗体 1）、`m`（删除线 9）、
///   `n`（下划线 4）逐项输出 SGR，可叠加，由 `r` 统一复位；
/// - `§z`、`& `、尾随单独 `§`/`&` 等非格式码保持原样。
pub fn minecraft_to_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if (ch == '§' || ch == '&') && chars.peek().is_some_and(|next| is_formatting_code(*next)) {
            let code = chars
                .next()
                .unwrap_or_default()
                .to_ascii_lowercase();
            if let Some(sgr) = sgr_for_code(code) {
                out.push_str("\x1b[");
                out.push_str(sgr);
                out.push('m');
            }
            continue;
        }
        out.push(ch);
    }
    out
}

/// 剔除 Minecraft `§`/`&` 格式码；非格式码与其他文本保持原样。
pub fn strip_formatting_codes(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if (ch == '§' || ch == '&') && chars.peek().is_some_and(|next| is_formatting_code(*next)) {
            chars.next();
            continue;
        }
        out.push(ch);
    }
    out
}

/// 终端可见显示宽度：先剔除 Minecraft 格式码，再剔除 ANSI 转义与控制字符，
/// 并按 Unicode 显示宽度（中文/全角 = 2 列，组合字符 = 0 列）计算。
pub fn visible_width(text: &str) -> usize {
    crate::term::display_width(&strip_formatting_codes(text))
}

fn is_formatting_code(ch: char) -> bool {
    matches!(ch, '0'..='9' | 'a'..='f' | 'k'..='o' | 'r' | 'A'..='F' | 'K'..='O' | 'R')
}

fn sgr_for_code(code: char) -> Option<&'static str> {
    match code {
        '0' => Some("30"),
        '1' => Some("34"),
        '2' => Some("32"),
        '3' => Some("36"),
        '4' => Some("31"),
        '5' => Some("35"),
        '6' => Some("33"),
        '7' => Some("37"),
        '8' => Some("90"),
        '9' => Some("94"),
        'a' => Some("92"),
        'b' => Some("96"),
        'c' => Some("91"),
        'd' => Some("95"),
        'e' => Some("93"),
        'f' => Some("97"),
        'k' => Some("8"),
        'l' => Some("1"),
        'm' => Some("9"),
        'n' => Some("4"),
        'o' => Some("3"),
        'r' => Some("0"),
        _ => None,
    }
}
