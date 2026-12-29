//! 26.4.1 随机刻：作物生长（每 tick 对已加载区块做确定性稀疏采样，避免全量扫描）。

use crate::registry::Registry;

/// 返回作物最大 `age`（超过则不再生长）；非作物返回 `None`。
pub fn crop_max_age(base: &str) -> Option<u8> {
    match base {
        "minecraft:wheat" | "minecraft:carrots" | "minecraft:potatoes" => Some(7),
        "minecraft:beetroots" | "minecraft:nether_wart" => Some(3),
        "minecraft:torchflower_crop" | "minecraft:pitcher_crop" => Some(4),
        _ => None,
    }
}

/// 推进作物到下一 `age`；返回新状态 ID（已成熟或非法状态返回 `None`）。
pub fn next_crop_state(registry: &Registry, name: &str) -> Option<u32> {
    let (base, props) = crate::redstone::parse_state_name(name);
    let max_age = crop_max_age(base)?;
    let age_key = if props.contains_key("age") {
        "age"
    } else {
        return None;
    };
    let age = props.get(age_key)?.parse::<u8>().ok()?;
    if age >= max_age {
        return None;
    }
    let next = (age + 1).to_string();
    registry.block_state_id(&format!("{base}[{age_key}={next}]"))
}

/// 骨粉催熟：按 `seed` 确定性推进 2..=5 个 age 并夹到最大 age；已成熟/非作物返回 `None`。
pub fn bone_meal_crop(registry: &Registry, name: &str, seed: u64) -> Option<u32> {
    let mut current = registry.block_state_id(name)?;
    let mut steps = 2 + (pseudo_rand(seed) % 4) as u8;
    let mut changed = false;
    while steps > 0 {
        let current_name = registry.block_state_name(current)?;
        let Some(next) = next_crop_state(registry, current_name) else {
            break;
        };
        current = next;
        changed = true;
        steps -= 1;
    }
    changed.then_some(current)
}

/// 确定性伪随机整数（splitmix64 步进），用于随机刻采样，保证同 seed/tick 结果可复现。
pub fn pseudo_rand(seed: u64) -> u64 {
    let mut z = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// 每区块每 tick 的随机刻采样坐标（`speed` 水平位置 × y=62..=66，上限 8）。
pub fn sample_positions(tick: u64, cx: i32, cz: i32, seed: i64, speed: i32) -> Vec<(i32, i32, i32)> {
    let mut out = Vec::with_capacity((speed.clamp(0, 8) * 5) as usize);
    for n in 0..speed.clamp(0, 8) as u64 {
        let r = pseudo_rand(
            tick ^ ((cx as u64) << 32) ^ ((cz as u64) << 16) ^ (n.wrapping_mul(0x517c_c1b7_2722_0a95)) ^ (seed as u64),
        );
        let lx = (r & 15) as i32;
        let lz = ((r >> 4) & 15) as i32;
        let y = 62 + ((r >> 8) % 5) as i32;
        out.push((cx * 16 + lx, y, cz * 16 + lz));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crop_ages_and_next_states() {
        let r = Registry::get();
        let wheat0 = r.block_state_id("minecraft:wheat[age=0]").unwrap();
        let name = r.block_state_name(wheat0).unwrap();
        let wheat1 = next_crop_state(r, name).unwrap();
        assert_eq!(r.block_state_name(wheat1), Some("minecraft:wheat[age=1]"));
        assert_eq!(crop_max_age("minecraft:wheat"), Some(7));
        assert_eq!(crop_max_age("minecraft:beetroots"), Some(3));
        assert_eq!(crop_max_age("minecraft:stone"), None);
        let ripe = r.block_state_id("minecraft:wheat[age=7]").unwrap();
        assert!(next_crop_state(r, r.block_state_name(ripe).unwrap()).is_none());
        let grown = bone_meal_crop(r, "minecraft:wheat[age=0]", 42).unwrap();
        let age: u8 = r
            .block_state_name(grown)
            .unwrap()
            .split("age=")
            .nth(1)
            .unwrap()
            .trim_end_matches(']')
            .parse()
            .unwrap();
        assert!((2..=5).contains(&age));
        assert!(bone_meal_crop(r, "minecraft:wheat[age=7]", 42).is_none());
    }

    #[test]
    fn sampling_is_deterministic() {
        assert_eq!(sample_positions(42, 1, -2, 12345, 3), sample_positions(42, 1, -2, 12345, 3));
        assert_ne!(sample_positions(42, 1, -2, 12345, 3), sample_positions(43, 1, -2, 12345, 3));
        assert_eq!(sample_positions(1, 0, 0, 0, 3).len(), 3);
        assert!(sample_positions(1, 0, 0, 0, 0).is_empty());
    }
}
