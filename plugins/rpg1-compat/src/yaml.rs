//! rpg1 `config.yml` 的最小 YAML 子集解析器（无新增依赖）。
//!
//! 仅覆盖 rpg1 五个插件配置中实际出现的语法：缩进映射、短横线列表、
//! 行内 `{}` / `[]`、单/双引号标量、行尾与整行 `#` 注释、列表内映射项。
//! 复杂 YAML（锚点、多行块标量、流式映射）不在支持范围内，回退到内嵌默认配置。

use std::collections::BTreeMap;

#[derive(Debug, Clone, Default, PartialEq)]
pub enum Yaml {
    #[default]
    Null,
    Scalar(String),
    Seq(Vec<Yaml>),
    Map(BTreeMap<String, Yaml>),
}

impl Yaml {
    /// 解析 YAML 文本；语法错误返回描述。
    pub fn parse(text: &str) -> Result<Self, String> {
        let lines: Vec<(usize, String)> = text
            .lines()
            .map(strip_comment)
            .map(|line| (indent_of(line), line.trim().to_string()))
            .filter(|(_, line)| !line.is_empty())
            .collect();
        if lines.is_empty() {
            return Ok(Self::Map(BTreeMap::new()));
        }
        let indent = lines[0].0;
        let (value, next) = parse_block(&lines, 0, indent)?;
        if next != lines.len() {
            return Err(format!("unexpected indentation at line {}", next + 1));
        }
        Ok(value)
    }

    /// 以点分路径取值，如 `mob.scale.max-health.per-level`。
    pub fn get(&self, path: &str) -> Option<&Yaml> {
        let mut current = self;
        for segment in path.split('.') {
            let Yaml::Map(map) = current else {
                return None;
            };
            current = map.get(segment)?;
        }
        Some(current)
    }

    pub fn scalar(&self, path: &str) -> Option<&str> {
        match self.get(path) {
            Some(Yaml::Scalar(s)) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn string(&self, path: &str, default: &str) -> String {
        self.scalar(path).unwrap_or(default).to_string()
    }

    pub fn int(&self, path: &str, default: i64) -> i64 {
        self.scalar(path)
            .and_then(|s| s.trim().parse::<i64>().ok())
            .unwrap_or(default)
    }

    pub fn f64(&self, path: &str, default: f64) -> f64 {
        self.scalar(path)
            .and_then(|s| s.trim().parse::<f64>().ok())
            .filter(|v| v.is_finite())
            .unwrap_or(default)
    }

    pub fn bool(&self, path: &str, default: bool) -> bool {
        match self.scalar(path) {
            Some(s) if s.eq_ignore_ascii_case("true") || s == "1" || s.eq_ignore_ascii_case("yes") => {
                true
            }
            Some(s) if s.eq_ignore_ascii_case("false") || s == "0" || s.eq_ignore_ascii_case("no") => {
                false
            }
            _ => default,
        }
    }

    pub fn string_list(&self, path: &str) -> Vec<String> {
        match self.get(path) {
            Some(Yaml::Seq(items)) => items
                .iter()
                .filter_map(|item| match item {
                    Yaml::Scalar(s) => Some(unquote(s)),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    pub fn map_entries(&self, path: &str) -> Vec<(String, Yaml)> {
        match self.get(path) {
            Some(Yaml::Map(map)) => map.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
            _ => Vec::new(),
        }
    }

    pub fn seq_items(&self, path: &str) -> Vec<Yaml> {
        match self.get(path) {
            Some(Yaml::Seq(items)) => items.clone(),
            _ => Vec::new(),
        }
    }
}

fn indent_of(line: &str) -> usize {
    line.chars().take_while(|c| *c == ' ').count()
}

fn strip_comment(line: &str) -> &str {
    let mut quote: Option<char> = None;
    for (idx, c) in line.char_indices() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if c == '\'' || c == '"' => quote = Some(c),
            None if c == '#' && (idx == 0 || line[..idx].ends_with(' ') || line[..idx].ends_with('\t')) => {
                return &line[..idx];
            }
            _ => {}
        }
    }
    line
}

fn unquote(s: &str) -> String {
    let s = s.trim();
    if s.len() >= 2
        && ((s.starts_with('\'') && s.ends_with('\'')) || (s.starts_with('"') && s.ends_with('"')))
    {
        s[1..s.len() - 1].to_string()
    } else {
        s.to_string()
    }
}

fn split_key_value(line: &str) -> Option<(String, String)> {
    let mut quote: Option<char> = None;
    for (idx, c) in line.char_indices() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if c == '\'' || c == '"' => quote = Some(c),
            None if c == ':' => {
                let after = &line[idx + 1..];
                if after.is_empty() || after.starts_with(' ') || after.starts_with('\t') {
                    return Some((unquote(&line[..idx]), after.trim().to_string()));
                }
            }
            _ => {}
        }
    }
    None
}

fn parse_scalar(text: &str) -> Yaml {
    let trimmed = text.trim();
    if trimmed == "{}" {
        Yaml::Map(BTreeMap::new())
    } else if trimmed == "[]" {
        Yaml::Seq(Vec::new())
    } else if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("null") || trimmed == "~" {
        Yaml::Null
    } else {
        Yaml::Scalar(unquote(trimmed))
    }
}

fn parse_block(lines: &[(usize, String)], mut idx: usize, indent: usize) -> Result<(Yaml, usize), String> {
    if idx >= lines.len() {
        return Ok((Yaml::Null, idx));
    }
    if lines[idx].1.starts_with("- ") || lines[idx].1 == "-" {
        return parse_seq(lines, idx, indent);
    }
    let mut map = BTreeMap::new();
    while idx < lines.len() && lines[idx].0 == indent && !lines[idx].1.starts_with("- ") {
        let (key, rest) = split_key_value(&lines[idx].1)
            .ok_or_else(|| format!("expected `key: value` at line {}", idx + 1))?;
        idx += 1;
        let value = if !rest.is_empty() {
            parse_scalar(&rest)
        } else if idx < lines.len()
            && (lines[idx].0 > indent
                || (lines[idx].0 == indent && (lines[idx].1.starts_with("- ") || lines[idx].1 == "-")))
        {
            let child_indent = lines[idx].0;
            let (child, next) = parse_block(lines, idx, child_indent)?;
            idx = next;
            child
        } else {
            Yaml::Null
        };
        map.insert(key, value);
    }
    Ok((Yaml::Map(map), idx))
}

fn parse_seq(lines: &[(usize, String)], mut idx: usize, indent: usize) -> Result<(Yaml, usize), String> {
    let mut items = Vec::new();
    while idx < lines.len() && lines[idx].0 == indent {
        let line = lines[idx].1.as_str();
        if let Some(content) = line.strip_prefix("- ") {
            let content = content.trim();
            idx += 1;
            if let Some((key, rest)) = split_key_value(content) {
                // 列表中的映射项：`- key: value` 后续同级子键缩进为 indent + 2。
                let mut map = BTreeMap::new();
                let first = if !rest.is_empty() {
                    parse_scalar(&rest)
                } else if idx < lines.len() && lines[idx].0 > indent {
                    let child_indent = lines[idx].0;
                    let (child, next) = parse_block(lines, idx, child_indent)?;
                    idx = next;
                    child
                } else {
                    Yaml::Null
                };
                map.insert(key, first);
                if idx < lines.len() && lines[idx].0 > indent {
                    let child_indent = lines[idx].0;
                    let (child, next) = parse_block(lines, idx, child_indent)?;
                    idx = next;
                    if let Yaml::Map(extra) = child {
                        map.extend(extra);
                    }
                }
                items.push(Yaml::Map(map));
            } else {
                items.push(parse_scalar(content));
            }
        } else if line == "-" {
            idx += 1;
            items.push(Yaml::Null);
        } else {
            break;
        }
    }
    Ok((Yaml::Seq(items), idx))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_rpg1_nested_config_and_quotes() {
        let text = r#"
# comment
position:
  visible: true
gameplay:
  visible: true
  text: §a[阶段1] §f悬浮乐岛 # inline comment
refresh-seconds: 5
mob:
  ignore-types:
    - ARMOR_STAND
    - ITEM_FRAME
  custom:
    profiles:
      holy_guard:
        health: 500.0
        damage: 14.0
loot:
  enabled: false
  tables: []
"#;
        let doc = Yaml::parse(text).unwrap();
        assert!(doc.bool("position.visible", false));
        assert_eq!(doc.string("gameplay.text", ""), "§a[阶段1] §f悬浮乐岛");
        assert_eq!(doc.int("refresh-seconds", 0), 5);
        assert_eq!(doc.string_list("mob.ignore-types"), vec!["ARMOR_STAND", "ITEM_FRAME"]);
        assert_eq!(doc.f64("mob.custom.profiles.holy_guard.health", 0.0), 500.0);
        assert!(!doc.bool("loot.enabled", true));
        assert!(doc.seq_items("loot.tables").is_empty());
    }

    #[test]
    fn parses_list_of_maps() {
        let text = r#"
loot:
  enabled: true
  tables:
    - min-level: 1
      max-level: 30
      drops:
        - item: DIAMOND
          min: 1
          max: 2
          chance: 0.5
"#;
        let doc = Yaml::parse(text).unwrap();
        let tables = doc.seq_items("loot.tables");
        assert_eq!(tables.len(), 1);
        assert_eq!(tables[0].int("min-level", 0), 1);
        assert_eq!(tables[0].int("max-level", 0), 30);
        let drops = tables[0].seq_items("drops");
        assert_eq!(drops.len(), 1);
        assert_eq!(drops[0].string("item", ""), "DIAMOND");
        assert_eq!(drops[0].f64("chance", 0.0), 0.5);
    }
}
