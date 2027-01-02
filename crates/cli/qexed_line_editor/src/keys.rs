//! 按键解析：UTF-8 字符、控制键与跨平台 ANSI/VT 转义序列。

use crate::term::TermReader;

/// 从 [`TermReader`] 解析出的逻辑按键。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    /// 可打印字符（含空格）。
    Char(char),
    /// 退格（Backspace / Ctrl+H / DEL）。
    Backspace,
    /// 删除光标处字符。
    Delete,
    /// Tab 补全。
    Tab,
    /// 回车提交。
    Enter,
    /// Esc（单独按下）。
    Esc,
    /// Ctrl + 字母（如 `Ctrl('a')`）。
    Ctrl(char),
    /// 方向键与编辑键。
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    /// 无法识别或暂不支持的序列。
    Unknown,
}

const ESC_TIMEOUT_MS: u64 = 30;

/// 从输入源读取并解析一个按键；EOF 返回 `None`。
pub fn parse_key<R: TermReader + ?Sized>(reader: &mut R) -> Option<Key> {
    let first = reader.read_byte()?;
    match first {
        0x00 => Some(Key::Unknown),
        0x01..=0x1a => Some(match first {
            0x08 => Key::Backspace,
            0x09 => Key::Tab,
            0x0a | 0x0d => Key::Enter,
            ctrl => Key::Ctrl((b'a' - 1 + ctrl) as char),
        }),
        0x1b => Some(parse_escape(reader)),
        0x7f => Some(Key::Backspace),
        0x20..=0x7e => Some(Key::Char(first as char)),
        0x80..=0xff => Some(parse_utf8(reader, first)),
        _ => Some(Key::Unknown),
    }
}

fn parse_utf8<R: TermReader + ?Sized>(reader: &mut R, first: u8) -> Key {
    let len = if first & 0xe0 == 0xc0 {
        2
    } else if first & 0xf0 == 0xe0 {
        3
    } else if first & 0xf8 == 0xf0 {
        4
    } else {
        return Key::Unknown;
    };
    let mut bytes = vec![first];
    for _ in 1..len {
        match reader.read_byte_timeout(ESC_TIMEOUT_MS) {
            Some(byte) => bytes.push(byte),
            None => return Key::Unknown,
        }
    }
    match std::str::from_utf8(&bytes) {
        Ok(s) => s.chars().next().map_or(Key::Unknown, Key::Char),
        Err(_) => Key::Unknown,
    }
}

fn parse_escape<R: TermReader + ?Sized>(reader: &mut R) -> Key {
    let Some(next) = reader.read_byte_timeout(ESC_TIMEOUT_MS) else {
        return Key::Esc;
    };
    match next {
        b'[' => parse_csi(reader),
        b'O' => match reader.read_byte_timeout(ESC_TIMEOUT_MS) {
            Some(b'A') => Key::Up,
            Some(b'B') => Key::Down,
            Some(b'C') => Key::Right,
            Some(b'D') => Key::Left,
            Some(b'H') => Key::Home,
            Some(b'F') => Key::End,
            _ => Key::Unknown,
        },
        _ => Key::Unknown,
    }
}

fn parse_csi<R: TermReader + ?Sized>(reader: &mut R) -> Key {
    let mut params = String::new();
    loop {
        let Some(byte) = reader.read_byte_timeout(ESC_TIMEOUT_MS) else {
            return if params.is_empty() { Key::Esc } else { Key::Unknown };
        };
        match byte {
            b'0'..=b';' => params.push(byte as char),
            b'A'..=b'Z' | b'a'..=b'z' => return map_csi_terminator(byte, &params),
            b'~' => return map_csi_tilde(&params),
            _ => return Key::Unknown,
        }
    }
}

fn map_csi_terminator(terminator: u8, _params: &str) -> Key {
    // 带修饰键的序列（如 `\x1b[1;5C`）忽略修饰键，仅按方向键处理。
    match terminator {
        b'A' => Key::Up,
        b'B' => Key::Down,
        b'C' => Key::Right,
        b'D' => Key::Left,
        b'H' => Key::Home,
        b'F' => Key::End,
        b'Z' => Key::Tab, // Shift+Tab
        _ => Key::Unknown,
    }
}

fn map_csi_tilde(params: &str) -> Key {
    match params {
        "1" | "7" => Key::Home,
        "3" => Key::Delete,
        "4" | "8" => Key::End,
        "5" => Key::PageUp,
        "6" => Key::PageDown,
        // 括号粘贴标记 `\x1b[200~` / `\x1b[201~`：忽略标记本身。
        "200" | "201" => Key::Unknown,
        _ => Key::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::term::MemoryReader;

    fn keys(text: &str) -> Vec<Key> {
        let mut reader = MemoryReader::from_text(text);
        let mut out = Vec::new();
        while let Some(key) = reader.read_key() {
            out.push(key);
        }
        out
    }

    #[test]
    fn parses_control_and_printable_keys() {
        assert_eq!(
            keys("ab\x01\x05\x0b\x15\x0c\x03\x04\x7f\r"),
            vec![
                Key::Char('a'),
                Key::Char('b'),
                Key::Ctrl('a'),
                Key::Ctrl('e'),
                Key::Ctrl('k'),
                Key::Ctrl('u'),
                Key::Ctrl('l'),
                Key::Ctrl('c'),
                Key::Ctrl('d'),
                Key::Backspace,
                Key::Enter,
            ]
        );
    }

    #[test]
    fn parses_ansi_arrows_and_utf8() {
        assert_eq!(
            keys("\x1b[A\x1b[B\x1b[C\x1b[D\x1b[H\x1b[F\x1b[3~\x1b[1~\x1b[4~你好"),
            vec![
                Key::Up,
                Key::Down,
                Key::Right,
                Key::Left,
                Key::Home,
                Key::End,
                Key::Delete,
                Key::Home,
                Key::End,
                Key::Char('你'),
                Key::Char('好'),
            ]
        );
    }

    #[test]
    fn lone_escape_is_not_swallowed() {
        assert_eq!(keys("\x1b"), vec![Key::Esc]);
    }
}
