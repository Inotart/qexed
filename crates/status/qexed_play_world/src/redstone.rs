//! 26.4.1 基础红石信号传播（电源 → 红石粉 → 受电方块）。
//!
//! 覆盖拉杆、按钮、压力板、红石火把、红石块、中继器/比较器（作为电源）、
//! `redstone_wire[power=N]` 衰减传播，以及带 `powered`/`lit` 属性的受电方块
//! （红石灯、铁门、木门、活板门、栅栏门等）。
//! 简化边界：仅考虑 6 邻域、不含对角线与垂直线形连接、不含活塞推拉与红石火把烧断延迟；
//! 每 tick 最多迭代若干轮并去重，保证不会因环路震荡卡死。

use std::collections::{HashMap, HashSet, VecDeque};

use crate::registry::Registry;

/// 6 邻域偏移。
pub const NEIGHBORS: [(i32, i32, i32); 6] = [
    (1, 0, 0),
    (-1, 0, 0),
    (0, 1, 0),
    (0, -1, 0),
    (0, 0, 1),
    (0, 0, -1),
];

/// 拆分为 `(基础名, 属性键值)`。
pub fn parse_state_name(name: &str) -> (&str, HashMap<&str, &str>) {
    let Some((base, props)) = name.split_once('[') else {
        return (name, HashMap::new());
    };
    let props = props.trim_end_matches(']');
    let mut out = HashMap::new();
    for part in props.split(',') {
        if let Some((key, value)) = part.split_once('=') {
            out.insert(key.trim(), value.trim());
        }
    }
    (base, out)
}

/// 修改方块状态的若干属性并查询新状态 ID（属性必须存在于原状态名中）。
pub fn state_id_with_props(
    registry: &Registry,
    name: &str,
    changes: &[(&str, &str)],
) -> Option<u32> {
    let (base, mut props) = parse_state_name(name);
    for &(key, value) in changes {
        if props.contains_key(key) {
            props.insert(key, value);
        }
    }
    let mut keys: Vec<(&str, &str)> = props.into_iter().collect();
    keys.sort_unstable_by_key(|(k, _)| *k);
    let mut rebuilt = String::from(base);
    if !keys.is_empty() {
        rebuilt.push('[');
        for (i, (key, value)) in keys.iter().enumerate() {
            if i > 0 {
                rebuilt.push(',');
            }
            rebuilt.push_str(key);
            rebuilt.push('=');
            rebuilt.push_str(value);
        }
        rebuilt.push(']');
    }
    registry.block_state_id(&rebuilt)
}

/// 属性布尔翻转（`powered` / `lit` / `open` 等）。
pub fn toggle_bool_prop(registry: &Registry, name: &str, key: &str) -> Option<u32> {
    let (_, props) = parse_state_name(name);
    let current = props.get(key).copied()?;
    let next = if current == "true" { "false" } else { "true" };
    state_id_with_props(registry, name, &[(key, next)])
}

/// 设置布尔属性。
pub fn set_bool_prop(registry: &Registry, name: &str, key: &str, value: bool) -> Option<u32> {
    state_id_with_props(registry, name, &[(key, if value { "true" } else { "false" })])
}

pub fn is_redstone_wire(base: &str) -> bool {
    base == "minecraft:redstone_wire"
}

pub fn is_redstone_torch(base: &str) -> bool {
    base == "minecraft:redstone_torch" || base == "minecraft:redstone_wall_torch"
}

pub fn is_repeater(base: &str) -> bool {
    base == "minecraft:repeater"
}

pub fn is_comparator(base: &str) -> bool {
    base == "minecraft:comparator"
}

/// 水平朝向向量（与方块状态 `facing` 属性一致）。
pub fn facing_offset(facing: &str) -> (i32, i32, i32) {
    match facing {
        "north" => (0, 0, -1),
        "south" => (0, 0, 1),
        "east" => (1, 0, 0),
        "west" => (-1, 0, 0),
        _ => (0, 0, -1),
    }
}

/// 中继器延迟（1..4 tick）。
pub fn repeater_delay(props: &HashMap<&str, &str>) -> u32 {
    props
        .get("delay")
        .and_then(|value| value.parse::<u32>().ok())
        .unwrap_or(1)
        .clamp(1, 4)
}

pub fn is_wire_or_source(base: &str, props: &HashMap<&str, &str>) -> bool {
    match base {
        "minecraft:redstone_wire"
        | "minecraft:redstone_block"
        | "minecraft:redstone_torch"
        | "minecraft:redstone_wall_torch" => true,
        "minecraft:lever"
        | "minecraft:repeater"
        | "minecraft:comparator"
        | "minecraft:daylight_detector"
        | "minecraft:target" => true,
        _ if base.ends_with("_button") || base.ends_with("_pressure_plate") => true,
        _ => {
            props.contains_key("power")
                || (props.get("powered") == Some(&"true") && is_powered_consumer(base))
        }
    }
}

/// 是否为可受电方块（修改 `powered` 或 `lit` 属性）。
pub fn is_powered_consumer(base: &str) -> bool {
    matches!(
        base,
        "minecraft:redstone_lamp"
            | "minecraft:iron_door"
            | "minecraft:oak_door"
            | "minecraft:spruce_door"
            | "minecraft:birch_door"
            | "minecraft:jungle_door"
            | "minecraft:acacia_door"
            | "minecraft:dark_oak_door"
            | "minecraft:mangrove_door"
            | "minecraft:cherry_door"
            | "minecraft:pale_oak_door"
            | "minecraft:iron_trapdoor"
            | "minecraft:oak_trapdoor"
            | "minecraft:spruce_trapdoor"
            | "minecraft:birch_trapdoor"
            | "minecraft:jungle_trapdoor"
            | "minecraft:acacia_trapdoor"
            | "minecraft:dark_oak_trapdoor"
            | "minecraft:mangrove_trapdoor"
            | "minecraft:cherry_trapdoor"
            | "minecraft:pale_oak_trapdoor"
            | "minecraft:oak_fence_gate"
            | "minecraft:spruce_fence_gate"
            | "minecraft:birch_fence_gate"
            | "minecraft:jungle_fence_gate"
            | "minecraft:acacia_fence_gate"
            | "minecraft:dark_oak_fence_gate"
            | "minecraft:mangrove_fence_gate"
            | "minecraft:cherry_fence_gate"
            | "minecraft:pale_oak_fence_gate"
            | "minecraft:dispenser"
            | "minecraft:dropper"
            | "minecraft:note_block"
            | "minecraft:piston"
            | "minecraft:sticky_piston"
            | "minecraft:bell"
            | "minecraft:hopper"
    )
}

/// 方块状态输出的强信号强度（0..=15）。
pub fn strong_signal(state_name: &str) -> u8 {
    let (base, props) = parse_state_name(state_name);
    match base {
        "minecraft:redstone_block" => 15,
        "minecraft:redstone_wire" => props
            .get("power")
            .and_then(|value| value.parse::<u8>().ok())
            .unwrap_or(0)
            .min(15),
        "minecraft:redstone_torch" | "minecraft:redstone_wall_torch" => {
            if props.get("lit") == Some(&"true") {
                15
            } else {
                0
            }
        }
        "minecraft:repeater" | "minecraft:comparator" => {
            if props.get("powered") == Some(&"true") {
                15
            } else {
                0
            }
        }
        "minecraft:lever" | "minecraft:daylight_detector" | "minecraft:target" => {
            if base == "minecraft:lever" && props.get("powered") != Some(&"true") {
                0
            } else {
                15
            }
        }
        _ if (base.ends_with("_button") || base.ends_with("_pressure_plate"))
            && props.get("powered") == Some(&"true") =>
        {
            15
        }
        _ => 0,
    }
}

/// 红石更新队列（按坐标去重，限制每 tick 迭代轮数防震荡）。
#[derive(Debug, Default)]
pub struct RedstoneQueue {
    pending: VecDeque<(String, i32, i32, i32)>,
    queued: HashSet<(String, i32, i32, i32)>,
}

impl RedstoneQueue {
    pub fn enqueue(&mut self, dimension: &str, pos: (i32, i32, i32)) {
        let key = (dimension.to_string(), pos.0, pos.1, pos.2);
        if self.queued.insert(key.clone()) {
            self.pending.push_back(key);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }

    pub fn pop(&mut self) -> Option<(String, i32, i32, i32)> {
        let key = self.pending.pop_front()?;
        self.queued.remove(&key);
        Some(key)
    }

    pub fn clear(&mut self) {
        self.pending.clear();
        self.queued.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::Registry;

    #[test]
    fn parse_and_rebuild_state_names() {
        let (base, props) = parse_state_name("minecraft:lever[face=floor,facing=north,powered=true]");
        assert_eq!(base, "minecraft:lever");
        assert_eq!(props.get("powered"), Some(&"true"));
        let r = Registry::get();
        let off = toggle_bool_prop(r, "minecraft:lever[face=floor,facing=north,powered=true]", "powered")
            .expect("lever off state");
        assert_eq!(
            r.block_state_name(off),
            Some("minecraft:lever[face=floor,facing=north,powered=false]")
        );
        assert_eq!(
            strong_signal("minecraft:lever[face=floor,facing=north,powered=true]"),
            15
        );
        assert_eq!(strong_signal("minecraft:redstone_wire[east=up,north=up,power=7,south=up,west=up]"), 7);
        assert!(is_powered_consumer("minecraft:redstone_lamp"));
        assert!(!is_powered_consumer("minecraft:stone"));
        assert_eq!(facing_offset("east"), (1, 0, 0));
        assert_eq!(facing_offset("south"), (0, 0, 1));
        assert_eq!(repeater_delay(&parse_state_name("minecraft:repeater[delay=3,facing=north,locked=false,powered=false]").1), 3);
    }
}
