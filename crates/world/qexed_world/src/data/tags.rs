//! Data pack tag registry (`data/minecraft/tags/**`), with `#tag` expansion.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use serde_json::Value;

use crate::error::WorldResult;

#[derive(Debug, Default, Clone)]
pub struct Tags {
    /// tag id (e.g. `minecraft:is_overworld`) -> resolved entry ids.
    resolved: HashMap<String, Vec<String>>,
    /// entry id -> tag ids containing it (only for tags that were resolved).
    reverse: HashMap<String, HashSet<String>>,
}

impl Tags {
    pub fn empty() -> Self {
        Self::default()
    }

    /// Loads every `*.json` under `dir`, mapping relative paths to
    /// `minecraft:<relative path without .json>`.
    pub fn load_dir(dir: &Path) -> WorldResult<Self> {
        let mut raw: HashMap<String, Vec<String>> = HashMap::new();
        if dir.is_dir() {
            collect_tags(dir, dir, &mut raw)?;
        }
        let mut tags = Tags::default();
        let keys: Vec<String> = raw.keys().cloned().collect();
        for key in keys {
            let mut visiting = Vec::new();
            let resolved = resolve(&key, &raw, &mut visiting);
            tags.resolved.insert(key.clone(), resolved.clone());
        }
        for (tag, entries) in &tags.resolved {
            for e in entries {
                tags.reverse
                    .entry(e.clone())
                    .or_default()
                    .insert(tag.clone());
            }
        }
        Ok(tags)
    }

    pub fn entries(&self, tag: &str) -> &[String] {
        self.resolved.get(tag).map(|v| v.as_slice()).unwrap_or(&[])
    }

    pub fn contains(&self, tag: &str, entry: &str) -> bool {
        self.reverse
            .get(entry)
            .is_some_and(|tags| tags.contains(tag))
    }

    pub fn tags_of(&self, entry: &str) -> Option<&HashSet<String>> {
        self.reverse.get(entry)
    }

    pub fn tag_count(&self) -> usize {
        self.resolved.len()
    }
}

fn collect_tags(
    base: &Path,
    dir: &Path,
    out: &mut HashMap<String, Vec<String>>,
) -> WorldResult<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            collect_tags(base, &path, out)?;
        } else if path.extension().is_some_and(|e| e == "json") {
            let rel = path
                .strip_prefix(base)
                .unwrap_or(&path)
                .with_extension("")
                .components()
                .map(|c| c.as_os_str().to_string_lossy().to_string())
                .collect::<Vec<_>>()
                .join("/");
            let id = format!("minecraft:{rel}");
            let value: Value = serde_json::from_str(&std::fs::read_to_string(&path)?)?;
            let values = value
                .get("values")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let mut entries = Vec::with_capacity(values.len());
            for v in values {
                match v {
                    Value::String(s) => entries.push(s),
                    Value::Object(o) => {
                        if let Some(id) = o.get("id").and_then(Value::as_str) {
                            entries.push(id.to_string());
                        }
                    }
                    _ => {}
                }
            }
            out.insert(id, entries);
        }
    }
    Ok(())
}

fn resolve(
    tag: &str,
    raw: &HashMap<String, Vec<String>>,
    visiting: &mut Vec<String>,
) -> Vec<String> {
    let Some(entries) = raw.get(tag) else {
        return Vec::new();
    };
    if visiting.iter().any(|t| t == tag) {
        return Vec::new();
    }
    visiting.push(tag.to_string());
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for e in entries {
        if let Some(sub) = e.strip_prefix('#') {
            for item in resolve(sub, raw, visiting) {
                if seen.insert(item.clone()) {
                    out.push(item);
                }
            }
        } else if seen.insert(e.clone()) {
            out.push(e.clone());
        }
    }
    visiting.pop();
    out
}
