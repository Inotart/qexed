//! 26.4.1 基础流体流动（水/熔岩：重力下落 + 水平衰减 + 无源消散）。
//!
//! 简化边界：仅处理 6 邻域、不计算流体高度/压力平衡与红石交互；
//! 水每 5 tick、熔岩每 20 tick 推进一次，每 tick 最多处理 64 个排队位置，
//! 每区块内扩散由 `level` 上限自然收敛（水 7、熔岩 3）。

use crate::registry::Registry;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FluidKind {
    Water,
    Lava,
}

impl FluidKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Water => "minecraft:water",
            Self::Lava => "minecraft:lava",
        }
    }

    pub fn tick_interval(self) -> u64 {
        match self {
            Self::Water => 5,
            Self::Lava => 20,
        }
    }

    pub fn max_horizontal_level(self) -> u8 {
        match self {
            Self::Water => 7,
            Self::Lava => 3,
        }
    }
}

/// 解析流体方块状态 → `(类型, level)`；`level=0` 为源方块。
pub fn fluid_at(state_name: &str) -> Option<(FluidKind, u8)> {
    let (base, props) = crate::redstone::parse_state_name(state_name);
    let kind = match base {
        "minecraft:water" => FluidKind::Water,
        "minecraft:lava" => FluidKind::Lava,
        _ => return None,
    };
    let level = props.get("level")?.parse::<u8>().ok()?;
    Some((kind, level.min(7)))
}

/// 是否可被流体替换（空气或同类流动方块；源方块不可替换）。
pub fn is_replaceable(state_name: &str, kind: FluidKind) -> bool {
    match state_name {
        "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air" => true,
        _ => fluid_at(state_name).is_some_and(|(other, level)| {
            other == kind && level > 0
        }),
    }
}

pub fn fluid_state_id(registry: &Registry, kind: FluidKind, level: u8) -> Option<u32> {
    registry.block_state_id(&format!("{}[level={}]", kind.name(), level.min(7)))
}

/// 6 邻域偏移（与 `redstone::NEIGHBORS` 一致）。
pub const NEIGHBORS: [(i32, i32, i32); 6] = [
    (1, 0, 0),
    (-1, 0, 0),
    (0, 1, 0),
    (0, -1, 0),
    (0, 0, 1),
    (0, 0, -1),
];

/// 计算单个流体方块在本 tick 产生的扩散目标 `(dx, dy, dz, level)`。
pub fn flow_targets(kind: FluidKind, level: u8, below_replaceable: bool) -> Vec<((i32, i32, i32), u8)> {
    let mut out = Vec::new();
    if below_replaceable {
        // 下方无法承载时仍可向下流，level 递增表示水流距离。
        out.push(((0, -1, 0), level.saturating_add(1).min(7)));
        return out;
    }
    if level < kind.max_horizontal_level() {
        let next = level + 1;
        out.push(((1, 0, 0), next));
        out.push(((-1, 0, 0), next));
        out.push(((0, 0, 1), next));
        out.push(((0, 0, -1), next));
    }
    out
}

/// 流动方块是否仍有同类源或更上游流体支撑（无源则消散）。
pub fn has_flow_support(
    kind: FluidKind,
    level: u8,
    neighbors: &[(u8, &str)],
) -> bool {
    if level == 0 {
        return true;
    }
    neighbors.iter().any(|&(dist, name)| {
        fluid_at(name).is_some_and(|(other, n_level)| {
            other == kind && (n_level == 0 || n_level + 1 == level)
        }) && dist <= 1
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fluid_parsing_and_levels() {
        assert_eq!(fluid_at("minecraft:water[level=0]"), Some((FluidKind::Water, 0)));
        assert_eq!(fluid_at("minecraft:lava[level=3]"), Some((FluidKind::Lava, 3)));
        assert_eq!(fluid_at("minecraft:stone"), None);
        assert!(is_replaceable("minecraft:air", FluidKind::Water));
        assert!(is_replaceable("minecraft:water[level=2]", FluidKind::Water));
        assert!(!is_replaceable("minecraft:water[level=0]", FluidKind::Water));
        assert!(!is_replaceable("minecraft:lava[level=2]", FluidKind::Water));
        assert_eq!(fluid_state_id(Registry::get(), FluidKind::Water, 1),
            Registry::get().block_state_id("minecraft:water[level=1]"));
    }

    #[test]
    fn gravity_and_horizontal_convergence() {
        assert_eq!(
            flow_targets(FluidKind::Water, 0, true),
            vec![((0, -1, 0), 1)]
        );
        assert_eq!(flow_targets(FluidKind::Water, 0, false).len(), 4);
        assert!(flow_targets(FluidKind::Lava, 3, false).is_empty());
        assert!(flow_targets(FluidKind::Water, 7, false).is_empty());
        assert!(has_flow_support(FluidKind::Water, 1, &[(1, "minecraft:water[level=0]")]));
        assert!(!has_flow_support(FluidKind::Water, 1, &[(1, "minecraft:air")]));
    }
}
