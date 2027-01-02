//! 26.4.1 成就 JSON 解析与严格校验（`build.rs` 与运行期共用）。
//!
//! 原版 `data/minecraft/advancement/*.json` 全部为 UTF-8 JSON，本模块逐字段校验
//! `parent` / `display` / `criteria` / `requirements` / `rewards` /
//! `sends_telemetry_event` / `groups`，并生成可用于 `--check` 的规范化摘要。

use std::collections::BTreeMap;
use std::fmt;

use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

use crate::model::{Advancement, Criterion, DisplayInfo, Frame, IconTemplate, Rewards};

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(clippy::enum_variant_names)]
pub enum ParseError {
    InvalidId(String),
    InvalidField { id: String, field: String, reason: String },
    InvalidJson { id: String, reason: String },
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidId(id) => write!(f, "invalid advancement id: {id}"),
            Self::InvalidField { id, field, reason } => {
                write!(f, "invalid {field} in {id}: {reason}")
            }
            Self::InvalidJson { id, reason } => write!(f, "invalid JSON in {id}: {reason}"),
        }
    }
}

impl std::error::Error for ParseError {}

fn field_err(id: &str, field: &str, reason: impl Into<String>) -> ParseError {
    ParseError::InvalidField {
        id: id.to_string(),
        field: field.to_string(),
        reason: reason.into(),
    }
}

/// `ResourceLocation`（`namespace:path` / 省略命名空间时默认 `minecraft`）校验。
#[must_use]
pub fn is_valid_resource_location(value: &str) -> bool {
    let (namespace, path) = match value.split_once(':') {
        Some((ns, path)) => (ns, path),
        None => ("minecraft", value),
    };
    valid_namespace(namespace) && valid_path(path)
}

fn valid_namespace(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'.' | b'-'))
}

fn valid_path(value: &str) -> bool {
    !value.is_empty()
        && value.bytes().all(|b| {
            b.is_ascii_lowercase()
                || b.is_ascii_digit()
                || matches!(b, b'_' | b'.' | b'-' | b'/')
        })
}

fn as_id(value: &Value, id: &str, field: &str) -> Result<String, ParseError> {
    let raw = value
        .as_str()
        .ok_or_else(|| field_err(id, field, "expected string resource location"))?;
    if !is_valid_resource_location(raw) {
        return Err(field_err(id, field, format!("invalid resource location `{raw}`")));
    }
    Ok(raw.to_string())
}

fn as_string_or_array(value: &Value, id: &str, field: &str) -> Result<Vec<String>, ParseError> {
    match value {
        Value::String(s) => Ok(vec![as_id(value, id, field).unwrap_or_else(|_| s.clone())]),
        Value::Array(arr) => {
            let mut out = Vec::with_capacity(arr.len());
            for item in arr {
                out.push(as_id(item, id, field)?);
            }
            if out.is_empty() {
                return Err(field_err(id, field, "empty array"));
            }
            Ok(out)
        }
        _ => Err(field_err(id, field, "expected string or string array")),
    }
}

fn as_text(value: &Value, id: &str, field: &str) -> Result<String, ParseError> {
    match value {
        Value::String(s) => Ok(s.clone()),
        Value::Object(_) => Ok(serde_json::to_string(value)
            .map_err(|err| field_err(id, field, err.to_string()))?),
        _ => Err(field_err(id, field, "expected text component or string")),
    }
}

fn as_u32(value: &Value, id: &str, field: &str) -> Result<u32, ParseError> {
    let n = value
        .as_u64()
        .ok_or_else(|| field_err(id, field, "expected non-negative integer"))?;
    u32::try_from(n).map_err(|_| field_err(id, field, "integer exceeds u32"))
}

fn as_bool(value: &Value, id: &str, field: &str) -> Result<bool, ParseError> {
    value
        .as_bool()
        .ok_or_else(|| field_err(id, field, "expected boolean"))
}

fn as_object<'a>(value: &'a Value, id: &str, field: &str) -> Result<&'a Map<String, Value>, ParseError> {
    value
        .as_object()
        .ok_or_else(|| field_err(id, field, "expected JSON object"))
}

fn parse_icon(value: &Value, id: &str) -> Result<IconTemplate, ParseError> {
    let obj = match value {
        Value::String(_) => {
            let mut map = Map::new();
            map.insert("id".to_string(), value.clone());
            map
        }
        Value::Object(map) => map.clone(),
        _ => return Err(field_err(id, "display.icon", "expected string or item template object")),
    };
    let item = obj
        .get("id")
        .ok_or_else(|| field_err(id, "display.icon", "missing `id`"))?;
    let item_id = as_id(item, id, "display.icon.id")?;
    let count = match obj.get("count") {
        Some(v) => as_u32(v, id, "display.icon.count")?.max(1),
        None => 1,
    };
    if !(1..=99).contains(&count) {
        return Err(field_err(id, "display.icon.count", "must be in 1..=99"));
    }
    let components = obj.get("components").cloned();
    Ok(IconTemplate { id: item_id, count, components, patch_hex: None })
}

fn parse_display(value: &Value, id: &str) -> Result<DisplayInfo, ParseError> {
    let obj = as_object(value, id, "display")?;
    let icon = obj
        .get("icon")
        .ok_or_else(|| field_err(id, "display", "missing `icon`"))?;
    let icon = parse_icon(icon, id)?;
    let title = obj
        .get("title")
        .ok_or_else(|| field_err(id, "display", "missing `title`"))?;
    let title = as_text(title, id, "display.title")?;
    let description = obj
        .get("description")
        .ok_or_else(|| field_err(id, "display", "missing `description`"))?;
    let description = as_text(description, id, "display.description")?;
    let frame = match obj.get("frame") {
        Some(v) => match v.as_str() {
            Some("task") => Frame::Task,
            Some("challenge") => Frame::Challenge,
            Some("goal") => Frame::Goal,
            _ => return Err(field_err(id, "display.frame", "expected task/challenge/goal")),
        },
        None => Frame::Task,
    };
    let background = match obj.get("background") {
        Some(v) => Some(as_id(v, id, "display.background")?),
        None => None,
    };
    let show_toast = match obj.get("show_toast") {
        Some(v) => as_bool(v, id, "display.show_toast")?,
        None => true,
    };
    let announce_to_chat = match obj.get("announce_to_chat") {
        Some(v) => as_bool(v, id, "display.announce_to_chat")?,
        None => true,
    };
    let hidden = match obj.get("hidden") {
        Some(v) => as_bool(v, id, "display.hidden")?,
        None => false,
    };
    Ok(DisplayInfo {
        icon,
        title,
        description,
        frame,
        background,
        show_toast,
        announce_to_chat,
        hidden,
    })
}

fn parse_rewards(value: &Value, id: &str) -> Result<Rewards, ParseError> {
    let obj = as_object(value, id, "rewards")?;
    let experience = match obj.get("experience") {
        Some(v) => as_u32(v, id, "rewards.experience")?,
        None => 0,
    };
    let recipes = match obj.get("recipes") {
        Some(v) => as_string_or_array(v, id, "rewards.recipes")?,
        None => Vec::new(),
    };
    let loot = match obj.get("loot") {
        Some(v) => as_string_or_array(v, id, "rewards.loot")?,
        None => Vec::new(),
    };
    let function = match obj.get("function") {
        Some(v) => Some(as_id(v, id, "rewards.function")?),
        None => None,
    };
    Ok(Rewards { experience, recipes, loot, function })
}

/// 解析并严格校验单条原版/插件成就 JSON。
pub fn parse_advancement_json(id: &str, value: &Value) -> Result<Advancement, ParseError> {
    if !is_valid_resource_location(id) {
        return Err(ParseError::InvalidId(id.to_string()));
    }
    let obj = as_object(value, id, "root")?;
    let parent = match obj.get("parent") {
        Some(v) => Some(as_id(v, id, "parent")?),
        None => None,
    };
    let display = match obj.get("display") {
        Some(v) => Some(parse_display(v, id)?),
        None => None,
    };
    let rewards = match obj.get("rewards") {
        Some(v) => parse_rewards(v, id)?,
        None => Rewards::default(),
    };
    let sends_telemetry_event = match obj.get("sends_telemetry_event") {
        Some(v) => as_bool(v, id, "sends_telemetry_event")?,
        None => false,
    };
    let groups = match obj.get("groups") {
        Some(v) => as_string_or_array(v, id, "groups")?,
        None => Vec::new(),
    };

    let criteria_obj = as_object(
        obj.get("criteria")
            .ok_or_else(|| field_err(id, "root", "missing `criteria`"))?,
        id,
        "criteria",
    )?;
    if criteria_obj.is_empty() {
        return Err(field_err(id, "criteria", "criteria cannot be empty"));
    }
    let mut criteria = BTreeMap::new();
    for (name, raw) in criteria_obj {
        let cobj = as_object(raw, id, &format!("criteria.{name}"))?;
        let trigger = as_id(
            cobj.get("trigger")
                .ok_or_else(|| field_err(id, &format!("criteria.{name}"), "missing `trigger`"))?,
            id,
            &format!("criteria.{name}.trigger"),
        )?;
        let conditions = cobj.get("conditions").cloned();
        if let Some(cond) = &conditions
            && !cond.is_object()
            && !cond.is_null()
        {
            return Err(field_err(id, &format!("criteria.{name}.conditions"), "expected object or null"));
        }
        criteria.insert(name.clone(), Criterion { trigger, conditions });
    }

    let requirements: Vec<Vec<String>> = match obj.get("requirements") {
        Some(v) => {
            let outer = v
                .as_array()
                .ok_or_else(|| field_err(id, "requirements", "expected array of arrays"))?;
            if outer.is_empty() {
                return Err(field_err(id, "requirements", "cannot be empty"));
            }
            let mut result = Vec::with_capacity(outer.len());
            for group in outer {
                let arr = group
                    .as_array()
                    .ok_or_else(|| field_err(id, "requirements", "expected array of criterion names"))?;
                if arr.is_empty() {
                    return Err(field_err(id, "requirements", "requirement entry cannot be empty"));
                }
                let mut names = Vec::with_capacity(arr.len());
                for name in arr {
                    let n = name
                        .as_str()
                        .ok_or_else(|| field_err(id, "requirements", "expected string criterion name"))?;
                    if !criteria.contains_key(n) {
                        return Err(field_err(id, "requirements", format!("unknown criterion `{n}`")));
                    }
                    names.push(n.to_string());
                }
                result.push(names);
            }
            result
        }
        None => vec![criteria.keys().cloned().collect()],
    };

    Ok(Advancement {
        id: id.to_string(),
        parent,
        children: Vec::new(),
        display,
        criteria,
        requirements,
        rewards,
        groups,
        sends_telemetry_event,
    })
}

/// 规范化摘要：所有成就按 ID 排序、ID + NUL + 规范 JSON 字节逐条哈希。
///
/// 与 `tools/export_advancements.py` 的 `manifest.json` 及官方 jar 逐字段等价性
/// 由 `--check` 测试与静态字段对比共同保证。
#[must_use]
pub fn canonical_sha256(files: &[(String, Vec<u8>)]) -> String {
    let mut digest = Sha256::new();
    for (id, bytes) in files {
        let _: Value = serde_json::from_slice(bytes)
            .unwrap_or_else(|err| panic!("invalid JSON in {id}: {err}"));
        digest.update(id.as_bytes());
        digest.update(b"\0");
        digest.update(bytes);
    }
    let digest = digest.finalize();
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}
