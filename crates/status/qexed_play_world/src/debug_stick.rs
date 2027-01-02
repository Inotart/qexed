//! 原版调试棒（`minecraft:debug_stick`）方块状态编辑逻辑。
//!
//! 依据 Minecraft Wiki 26.4.1：
//! - 仅在创造模式且启用命令时生效；
//! - 左键敲击方块：选择要编辑的方块状态键（潜行反向循环）；
//! - 右键使用方块：循环所选键的有效值（潜行反向循环）；
//! - 选中键按 `minecraft:debug_stick_state` 组件语义按方块 ID 分别记忆。

use std::collections::HashMap;

use crate::registry::Registry;

pub const DEBUG_STICK_ITEM: &str = "minecraft:debug_stick";

pub fn is_debug_stick(registry: &Registry, item_id: u32) -> bool {
    registry
        .item(item_id)
        .is_some_and(|info| info.name == DEBUG_STICK_ITEM)
}

/// 解析状态名 `(base, [(key, value), ...])`，属性键按字典序（原版属性定义顺序的稳定近似）。
fn parse_props(name: &str) -> (&str, Vec<(&str, &str)>) {
    let (base, props) = crate::redstone::parse_state_name(name);
    let mut out: Vec<(&str, &str)> = props.into_iter().collect();
    out.sort_unstable_by_key(|(k, _)| *k);
    (base, out)
}

/// 左键敲击：切换选中属性键；返回 `(block_id, 新选中键)`。
pub fn next_property_key(
    registry: &Registry,
    state_id: u32,
    current: Option<&str>,
    reverse: bool,
) -> Option<(String, String)> {
    let name = registry.block_state_name(state_id)?;
    let (base, props) = parse_props(name);
    if props.is_empty() {
        return None;
    }
    let keys: Vec<&str> = props.iter().map(|(k, _)| *k).collect();
    let next = match current {
        None => if reverse { *keys.last()? } else { keys[0] },
        Some(cur) => {
            let idx = keys.iter().position(|&k| k == cur)?;
            if reverse {
                keys[(idx + keys.len() - 1) % keys.len()]
            } else {
                keys[(idx + 1) % keys.len()]
            }
        }
    };
    Some((base.to_string(), next.to_string()))
}

/// 右键使用：循环选中属性键的值；返回新的 `block_state_id`。
pub fn next_property_value(
    registry: &Registry,
    state_id: u32,
    key: &str,
    reverse: bool,
) -> Option<u32> {
    let name = registry.block_state_name(state_id)?;
    let (base, props) = parse_props(name);
    if !props.iter().any(|(k, _)| *k == key) {
        return None;
    }
    // 收集同一方块、除目标键外其余属性完全一致的全部合法值（来自 37,840 官方状态表）。
    let mut values: Vec<String> = Vec::new();
    for candidate in 0..registry.block_state_count() {
        let Some(cname) = registry.block_state_name(candidate as u32) else {
            continue;
        };
        let (cbase, cprops) = parse_props(cname);
        if cbase != base || cprops.len() != props.len() {
            continue;
        }
        if cprops.iter().zip(props.iter()).all(|((ck, cv), (pk, pv))| {
            if *ck == key {
                *ck == *pk
            } else {
                ck == pk && cv == pv
            }
        }) {
            let value = cprops
                .iter()
                .find(|(ck, _)| *ck == key)
                .map(|(_, v)| (*v).to_string())?;
            if !values.contains(&value) {
                values.push(value);
            }
        }
    }
    if values.is_empty() {
        return None;
    }
    values.sort();
    let current = props.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)?;
    let idx = values.iter().position(|v| v == current)?;
    let next = if reverse {
        &values[(idx + values.len() - 1) % values.len()]
    } else {
        &values[(idx + 1) % values.len()]
    };
    let mut next_props: Vec<(String, String)> = props
        .iter()
        .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
        .collect();
    if let Some(entry) = next_props.iter_mut().find(|(k, _)| k == key) {
        entry.1 = next.clone();
    }
    let query = format!(
        "{base}[{}]",
        next_props
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join(",")
    );
    registry.block_state_id(&query)
}

/// 玩家调试棒选中状态（`minecraft:debug_stick_state` 组件等价）。
#[derive(Debug, Default, Clone)]
pub struct DebugStickState {
    pub selected: HashMap<String, String>,
}

impl DebugStickState {
    pub fn selected_key(&self, block_id: &str) -> Option<&str> {
        self.selected.get(block_id).map(String::as_str)
    }

    pub fn select(&mut self, block_id: String, key: String) {
        self.selected.insert(block_id, key);
    }
}
