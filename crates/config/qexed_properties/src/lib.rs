//! Java `.properties` 解析器（兼容 Paper / Minecraft `server.properties`）。
//!
//! 支持：
//! - `#` / `!` 注释与空行；
//! - `=`、`:` 或空白作为键值分隔符；
//! - 行尾反斜杠续行；
//! - `\n` `\t` `\r` `\f` `\uXXXX` 与任意 `\x` 转义（如 `minecraft\:flat` → `minecraft:flat`）；
//! - 键保持插入顺序无关的 `BTreeMap` 存储，重复键后者覆盖前者（与 `java.util.Properties` 一致）。

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;

/// 解析/读取错误。
#[derive(Debug, thiserror::Error)]
pub enum PropertiesError {
    /// 文件读取失败。
    #[error("failed to read properties file {path}: {source}")]
    Io {
        /// 文件路径。
        path: String,
        /// 底层 IO 错误。
        #[source]
        source: io::Error,
    },
    /// `\uXXXX` 转义非法。
    #[error("invalid unicode escape in properties key/value")]
    InvalidUnicodeEscape,
}

/// 解析后的属性集合。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Properties {
    entries: BTreeMap<String, String>,
}

impl Properties {
    /// 空属性集合。
    pub fn new() -> Self {
        Self::default()
    }

    /// 解析属性文本（`java.util.Properties.load` 语义子集）。
    pub fn parse(input: &str) -> Result<Self, PropertiesError> {
        let mut entries = BTreeMap::new();
        for line in logical_lines(input) {
            let trimmed = line.trim_start_matches([' ', '\t', '\x0c']);
            if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('!') {
                continue;
            }
            let (raw_key, raw_value) = split_key_value(trimmed);
            let key = unescape(raw_key)?;
            let value = unescape(raw_value)?;
            entries.insert(key, value);
        }
        Ok(Self { entries })
    }

    /// 从文件读取；文件不存在返回 [`io::ErrorKind::NotFound`]。
    pub fn load(path: &Path) -> Result<Self, PropertiesError> {
        let text = fs::read_to_string(path).map_err(|source| PropertiesError::Io {
            path: path.display().to_string(),
            source,
        })?;
        Self::parse(&text)
    }

    /// 文件存在时读取，不存在返回 `Ok(None)`。
    pub fn load_if_exists(path: &Path) -> Result<Option<Self>, PropertiesError> {
        match fs::read_to_string(path) {
            Ok(text) => Self::parse(&text).map(Some),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(source) => Err(PropertiesError::Io {
                path: path.display().to_string(),
                source,
            }),
        }
    }

    /// 读取原始值（保留有意的首尾空白以外的解析结果）。
    pub fn get(&self, key: &str) -> Option<&str> {
        self.entries.get(key).map(String::as_str)
    }

    /// 读取去除首尾空白的值；空字符串视为 `None`（Paper 中大量可选值默认为空）。
    pub fn get_non_empty(&self, key: &str) -> Option<&str> {
        self.get(key).map(str::trim).filter(|v| !v.is_empty())
    }

    /// 读取布尔值（`true/1/yes/on` 为真，`false/0/no/off` 为假，大小写不敏感）。
    pub fn get_bool(&self, key: &str) -> Option<bool> {
        match self.get(key)?.trim().to_ascii_lowercase().as_str() {
            "true" | "1" | "yes" | "on" => Some(true),
            "false" | "0" | "no" | "off" => Some(false),
            _ => None,
        }
    }

    /// 读取 `i32`（去空白）。
    pub fn get_i32(&self, key: &str) -> Option<i32> {
        self.get(key)?.trim().parse::<i32>().ok()
    }

    /// 读取 `u16`（去空白）。
    pub fn get_u16(&self, key: &str) -> Option<u16> {
        self.get(key)?.trim().parse::<u16>().ok()
    }

    /// 读取 `u32`（去空白）。
    pub fn get_u32(&self, key: &str) -> Option<u32> {
        self.get(key)?.trim().parse::<u32>().ok()
    }

    /// 是否包含键。
    pub fn contains_key(&self, key: &str) -> bool {
        self.entries.contains_key(key)
    }

    /// 条目数量。
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// 是否为空。
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// 按键排序的迭代器。
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.entries.iter().map(|(k, v)| (k.as_str(), v.as_str()))
    }
}

/// 把物理行合并为逻辑行（处理行尾反斜杠续行）。
fn logical_lines(input: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();
    let mut continuing = false;
    for raw in input.split('\n') {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if continuing {
            current.push_str(line.trim_start_matches([' ', '\t', '\x0c']));
        } else {
            current.clear();
            current.push_str(line);
        }
        // 统计行尾连续反斜杠数量：奇数表示续行。
        let trailing = current.chars().rev().take_while(|&c| c == '\\').count();
        if trailing % 2 == 1 {
            current.pop();
            continuing = true;
        } else {
            continuing = false;
            lines.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() || continuing {
        lines.push(current);
    }
    lines
}

/// 在首个未转义的 `=`、`:` 或空白处拆分键和值。
fn split_key_value(line: &str) -> (&str, &str) {
    let chars: Vec<(usize, char)> = line.char_indices().collect();
    let mut escaped = false;
    let mut key_end = line.len();
    let mut sep_end = line.len();
    for (idx, &(byte_idx, ch)) in chars.iter().enumerate() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
            continue;
        }
        if ch == '=' || ch == ':' || ch == ' ' || ch == '\t' || ch == '\x0c' {
            key_end = byte_idx;
            let mut next = idx + 1;
            // 跳过空白，然后最多吸收一个 `=` 或 `:`，再跳过后续空白。
            while next < chars.len() && matches!(chars[next].1, ' ' | '\t' | '\x0c') {
                next += 1;
            }
            if next < chars.len() && matches!(chars[next].1, '=' | ':') {
                next += 1;
                while next < chars.len() && matches!(chars[next].1, ' ' | '\t' | '\x0c') {
                    next += 1;
                }
            }
            sep_end = chars.get(next).map(|&(i, _)| i).unwrap_or(line.len());
            break;
        }
    }
    let key = &line[..key_end];
    let value = if sep_end <= line.len() {
        &line[sep_end..]
    } else {
        ""
    };
    (key, value)
}

/// 处理 Java properties 转义序列。
fn unescape(raw: &str) -> Result<String, PropertiesError> {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        let Some(next) = chars.next() else {
            // 行尾孤立的反斜杠：忽略。
            break;
        };
        match next {
            't' => out.push('\t'),
            'n' => out.push('\n'),
            'r' => out.push('\r'),
            'f' => out.push('\x0c'),
            'u' => {
                let mut hex = String::with_capacity(4);
                for _ in 0..4 {
                    let Some(h) = chars.next() else {
                        return Err(PropertiesError::InvalidUnicodeEscape);
                    };
                    if !h.is_ascii_hexdigit() {
                        return Err(PropertiesError::InvalidUnicodeEscape);
                    }
                    hex.push(h);
                }
                let code = u32::from_str_radix(&hex, 16)
                    .map_err(|_| PropertiesError::InvalidUnicodeEscape)?;
                let decoded =
                    char::from_u32(code).ok_or(PropertiesError::InvalidUnicodeEscape)?;
                out.push(decoded);
            }
            // `\x`（含 `\=` `\:` `\\` `\ `）按字面量处理。
            other => out.push(other),
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_paper_server_properties_sample() {
        let text = r#"
#Minecraft server properties
#Sat Nov 28 17:53:55 CST 2026
allow-nether=false
enable-rcon=true
level-type=minecraft\:flat
generator-settings={"layers"\:[{"block"\:"minecraft\:air","height"\:1}],"biome"\:"minecraft\:the_void"}
motd=Qexed Lobby
rcon.password=i92f6YOXIUu5
rcon.port=25575
server-ip=
server-port=20000
view-distance=4
"#;
        let props = Properties::parse(text).unwrap();
        assert_eq!(props.get("allow-nether"), Some("false"));
        assert_eq!(props.get_bool("enable-rcon"), Some(true));
        assert_eq!(props.get("level-type"), Some("minecraft:flat"));
        assert_eq!(
            props.get("generator-settings"),
            Some(r#"{"layers":[{"block":"minecraft:air","height":1}],"biome":"minecraft:the_void"}"#)
        );
        assert_eq!(props.get("motd"), Some("Qexed Lobby"));
        assert_eq!(props.get("server-ip"), Some(""));
        assert_eq!(props.get_non_empty("server-ip"), None);
        assert_eq!(props.get_u16("rcon.port"), Some(25575));
        assert_eq!(props.get_u16("server-port"), Some(20000));
        assert_eq!(props.get_i32("view-distance"), Some(4));
        assert_eq!(props.len(), 10);
    }

    #[test]
    fn supports_colon_separator_comments_and_whitespace() {
        let props = Properties::parse(
            "! bang comment\n  # indented comment\nkey:value\nname = spaced value \nflag\nempty=\n",
        )
        .unwrap();
        assert_eq!(props.get("key"), Some("value"));
        assert_eq!(props.get("name"), Some("spaced value "));
        assert_eq!(props.get("flag"), Some(""));
        assert_eq!(props.get("empty"), Some(""));
    }

    #[test]
    fn supports_line_continuation_and_escapes() {
        let props =
            Properties::parse("multi=one\\\n    two\\\n three\nunicode=\\u4e2d\\u6587\ntab=a\\tb\n")
                .unwrap();
        assert_eq!(props.get("multi"), Some("onetwothree"));
        assert_eq!(props.get("unicode"), Some("中文"));
        assert_eq!(props.get("tab"), Some("a\tb"));
    }

    #[test]
    fn rejects_invalid_unicode_escape() {
        assert!(matches!(
            Properties::parse("bad=\\uZZZZ"),
            Err(PropertiesError::InvalidUnicodeEscape)
        ));
    }

    #[test]
    fn load_if_exists_handles_missing_file() {
        let path = std::env::temp_dir().join(format!(
            "qexed_properties_missing_{}.properties",
            std::process::id()
        ));
        let _ = fs::remove_file(&path);
        assert_eq!(Properties::load_if_exists(&path).unwrap(), None);
    }
}
