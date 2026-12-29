//! 原版 TNT 引信与爆炸计算（半径 3.4、80 tick 引信、抗性过滤与距离衰减伤害）。

use crate::registry::Registry;

pub const TNT_UNSTABLE_STATE: &str = "minecraft:tnt[unstable=true]";
pub const TNT_STABLE_STATE: &str = "minecraft:tnt[unstable=false]";
pub const FUSE_TICKS: u64 = 80;
pub const EXPLOSION_RADIUS: f64 = 3.4;
pub const MAX_EXPLOSION_DAMAGE: f32 = 8.0;

/// 爆炸破坏 resisted 方块：基岩/屏障/黑曜石/远古残骸/水与岩浆不可破坏。
pub fn is_blast_resistant(registry: &Registry, state_id: u32) -> bool {
    let Some(name) = registry.block_state_name(state_id) else {
        return true;
    };
    let base = name.split('[').next().unwrap_or(name);
    matches!(
        base,
        "minecraft:bedrock"
            | "minecraft:barrier"
            | "minecraft:structure_void"
            | "minecraft:obsidian"
            | "minecraft:crying_obsidian"
            | "minecraft:ancient_debris"
            | "minecraft:water"
            | "minecraft:lava"
            | "minecraft:air"
            | "minecraft:cave_air"
            | "minecraft:void_air"
    )
}

/// 球体范围内按距中心由近及远枚举候选破坏坐标。
pub fn blast_offsets(radius: f64) -> Vec<(i32, i32, i32)> {
    let r = radius.ceil() as i32;
    let mut out = Vec::new();
    for dx in -r..=r {
        for dy in -r..=r {
            for dz in -r..=r {
                let d = (dx * dx + dy * dy + dz * dz) as f64;
                if d <= radius * radius {
                    out.push((dx, dy, dz));
                }
            }
        }
    }
    out.sort_by_key(|(dx, dy, dz)| dx * dx + dy * dy + dz * dz);
    out
}

/// 距离衰减爆炸伤害（中心最高 `MAX_EXPLOSION_DAMAGE`，边缘 0）。
pub fn explosion_damage(distance: f64, radius: f64) -> f32 {
    if distance >= radius || radius <= 0.0 {
        return 0.0;
    }
    (MAX_EXPLOSION_DAMAGE * (1.0 - (distance / radius) as f32)).max(0.5)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blast_offsets_are_sorted_and_respect_radius() {
        let offsets = blast_offsets(EXPLOSION_RADIUS);
        assert!(offsets.len() > 100);
        assert_eq!(offsets[0], (0, 0, 0));
        assert!(offsets
            .iter()
            .all(|(dx, dy, dz)| (dx * dx + dy * dy + dz * dz) as f64 <= EXPLOSION_RADIUS.powi(2)));
        assert!(offsets.windows(2).all(|w| {
            let a = w[0].0 * w[0].0 + w[0].1 * w[0].1 + w[0].2 * w[0].2;
            let b = w[1].0 * w[1].0 + w[1].1 * w[1].1 + w[1].2 * w[1].2;
            a <= b
        }));
    }

    #[test]
    fn explosion_damage_decays_with_distance_and_resistance_filters() {
        assert_eq!(explosion_damage(0.0, EXPLOSION_RADIUS), 8.0);
        assert_eq!(explosion_damage(3.4, EXPLOSION_RADIUS), 0.0);
        assert!(explosion_damage(3.0, EXPLOSION_RADIUS) > 0.0);
        let registry = Registry::get();
        assert!(is_blast_resistant(
            registry,
            registry.block_state_id("minecraft:bedrock").unwrap()
        ));
        assert!(!is_blast_resistant(
            registry,
            registry.block_state_id("minecraft:stone").unwrap()
        ));
    }
}
