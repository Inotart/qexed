//! 原版火焰生命周期（age 递增、自然熄灭、雨天熄灭、向邻近可燃方块蔓延）。

use crate::registry::Registry;

/// 火焰最大 age（之后熄灭为空气）。
pub const FIRE_AGE_MAX: u8 = 15;
/// 火焰推进间隔（tick）；与 `randomTickSpeed` 联动（默认 3 → 20 tick）。
pub const FIRE_TICK_INTERVAL: u64 = 20;

/// 从方块状态名解析火焰 age；非火焰返回 `None`。
pub fn fire_age(state_name: &str) -> Option<u8> {
    let (base, props) = crate::redstone::parse_state_name(state_name);
    if base != "minecraft:fire" {
        return None;
    }
    props.get("age")?.parse::<u8>().ok()
}

/// 按 age 与 5 个可燃邻接方向编码 26.4.1 `minecraft:fire[...]` 状态名。
pub fn fire_state_name(age: u8, east: bool, north: bool, south: bool, up: bool, west: bool) -> String {
    format!(
        "minecraft:fire[age={},east={},north={},south={},up={},west={}]",
        age.min(FIRE_AGE_MAX),
        east,
        north,
        south,
        up,
        west
    )
}

pub fn fire_state_id(
    registry: &Registry,
    age: u8,
    east: bool,
    north: bool,
    south: bool,
    up: bool,
    west: bool,
) -> Option<u32> {
    registry.block_state_id(&fire_state_name(age, east, north, south, up, west))
}

/// 是否是可被火焰点燃/维持的固体（复用工具交互的可燃表）。
pub fn is_flammable(state_name: &str) -> bool {
    crate::tools::is_ignitable_support(state_name)
}

/// 是否为可被火焰替换的空气状态。
pub fn is_air(state_name: &str) -> bool {
    matches!(
        state_name.split('[').next().unwrap_or(state_name),
        "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
    )
}

/// 火焰扩散的 5 个水平 + 上方偏移；火焰不向下直接蔓延。
pub const SPREAD_OFFSETS: [(i32, i32, i32, &str); 5] = [
    (1, 0, 0, "east"),
    (-1, 0, 0, "west"),
    (0, 0, -1, "north"),
    (0, 0, 1, "south"),
    (0, 1, 0, "up"),
];

/// 确定性伪随机（0..1000），用于火焰 age 与蔓延判定。
pub fn roll(tick: u64, seed: i64, x: i32, y: i32, z: i32) -> u64 {
    let mut h = tick
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add((seed as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9))
        .wrapping_add((x as i64 as u64).wrapping_mul(0x517C_C1B7_2722_0A95))
        .wrapping_add((y as i64 as u64).wrapping_mul(0x7FEB_352D_EA4B_2C1B))
        .wrapping_add((z as i64 as u64).wrapping_mul(0x94D0_49BB_1331_11EB));
    h ^= h >> 30;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 27;
    h.wrapping_mul(0x94D0_49BB_1331_11EB) >> 54
}

/// 火焰推进间隔随 `randomTickSpeed` 缩短（0 时停止蔓延，但仍自然熄灭）。
pub fn interval_for(random_tick_speed: i32) -> u64 {
    if random_tick_speed <= 0 {
        return FIRE_TICK_INTERVAL;
    }
    (FIRE_TICK_INTERVAL * 3 / random_tick_speed.clamp(1, 60) as u64).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fire_state_and_age_parse_roundtrip() {
        assert_eq!(fire_age("minecraft:fire[age=3,east=true]"), Some(3));
        assert_eq!(fire_age("minecraft:oak_planks"), None);
        assert_eq!(
            fire_state_name(0, false, false, false, false, false),
            crate::tools::FIRE_STATE
        );
        let registry = Registry::get();
        let id = fire_state_id(registry, 0, false, false, false, false, false).unwrap();
        assert_eq!(registry.block_state_name(id), Some(crate::tools::FIRE_STATE));
    }

    #[test]
    fn fire_interval_and_flammability() {
        assert_eq!(interval_for(3), 20);
        assert_eq!(interval_for(6), 10);
        assert_eq!(interval_for(0), 20);
        assert!(is_flammable("minecraft:oak_planks"));
        assert!(!is_flammable("minecraft:stone"));
        assert!(is_air("minecraft:air"));
        assert!(!is_air("minecraft:water[level=0]"));
    }
}
