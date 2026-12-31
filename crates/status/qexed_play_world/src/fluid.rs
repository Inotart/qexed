//! 26.4.1 基础流体流动（水/熔岩：重力下落 + 水平衰减 + 无源消散）。
//!
//! 简化边界：仅处理 6 邻域、不计算流体高度/压力平衡与红石交互；
//! 水每 5 tick、熔岩每 20 tick 推进一次，每 tick 最多处理 512 个排队位置，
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

    /// 26.4.1 / Wiki `Fluid#Spread`：下界熔岩水平 7 格、30 tick/次；
    /// 主世界熔岩保持 3 格、20 tick/次（与现有原版回归一致）；水 7 格、5 tick/次。
    pub fn tick_interval_for_dimension(self, dimension: &str) -> u64 {
        match self {
            Self::Water => 5,
            Self::Lava if Self::is_nether(dimension) => 30,
            Self::Lava => 20,
        }
    }

    pub fn max_horizontal_level(self) -> u8 {
        match self {
            Self::Water => 7,
            Self::Lava => 3,
        }
    }

    pub fn max_horizontal_level_for_dimension(self, dimension: &str) -> u8 {
        match self {
            Self::Water => 7,
            Self::Lava if Self::is_nether(dimension) => 7,
            Self::Lava => 3,
        }
    }

    pub fn is_nether(dimension: &str) -> bool {
        matches!(dimension, "minecraft:the_nether" | "the_nether")
    }
}

/// 解析流体方块状态 → `(类型, level)`；`level=0` 为源方块。
/// 无 `level` 属性时按源方块（level=0）处理，兼容默认方块状态名。
pub fn fluid_at(state_name: &str) -> Option<(FluidKind, u8)> {
    let (base, props) = crate::redstone::parse_state_name(state_name);
    let kind = match base {
        "minecraft:water" => FluidKind::Water,
        "minecraft:lava" => FluidKind::Lava,
        _ => return None,
    };
    let level = props
        .get("level")
        .map(|raw| raw.parse::<u8>().ok())
        .unwrap_or(Some(0))?;
    Some((kind, level.min(7)))
}

/// 眼睛所在方块是否含可呼吸/氧气判定的水（含 `waterlogged=true` 方块）。
pub fn is_water_state(state_name: &str) -> bool {
    let (base, props) = crate::redstone::parse_state_name(state_name);
    base == "minecraft:water" || props.get("waterlogged") == Some(&"true")
}

/// 流体可替换的非完整方块（Wiki `Fluid#Properties` 与 26.4.1 `BlockBehaviour.replaceable`）：
/// 火把、铁轨、红石粉、花、作物、草、地毯、床、梯子、蜘蛛网、门/活板门等均被水流冲走。
pub fn is_replaceable_non_full_block(base: &str) -> bool {
    const EXACT: &[&str] = &[
        "minecraft:torch",
        "minecraft:wall_torch",
        "minecraft:soul_torch",
        "minecraft:soul_wall_torch",
        "minecraft:redstone_wire",
        "minecraft:rail",
        "minecraft:powered_rail",
        "minecraft:detector_rail",
        "minecraft:activator_rail",
        "minecraft:poppy",
        "minecraft:dandelion",
        "minecraft:blue_orchid",
        "minecraft:allium",
        "minecraft:azure_bluet",
        "minecraft:red_tulip",
        "minecraft:orange_tulip",
        "minecraft:white_tulip",
        "minecraft:pink_tulip",
        "minecraft:oxeye_daisy",
        "minecraft:cornflower",
        "minecraft:lily_of_the_valley",
        "minecraft:wither_rose",
        "minecraft:sunflower",
        "minecraft:lilac",
        "minecraft:rose_bush",
        "minecraft:peony",
        "minecraft:grass",
        "minecraft:tall_grass",
        "minecraft:fern",
        "minecraft:large_fern",
        "minecraft:dead_bush",
        "minecraft:seagrass",
        "minecraft:tall_seagrass",
        "minecraft:wheat",
        "minecraft:carrots",
        "minecraft:potatoes",
        "minecraft:beetroots",
        "minecraft:melon_stem",
        "minecraft:pumpkin_stem",
        "minecraft:torchflower",
        "minecraft:torchflower_crop",
        "minecraft:pitcher_crop",
        "minecraft:cobweb",
        "minecraft:ladder",
        "minecraft:vine",
        "minecraft:tripwire",
        "minecraft:tripwire_hook",
        "minecraft:sugar_cane",
        "minecraft:bamboo",
        "minecraft:bamboo_sapling",
        "minecraft:fire",
        "minecraft:soul_fire",
        "minecraft:snow",
        "minecraft:item_frame",
        "minecraft:glow_item_frame",
        "minecraft:nether_sprouts",
        "minecraft:crimson_roots",
        "minecraft:warped_roots",
        "minecraft:crimson_fungus",
        "minecraft:warped_fungus",
        "minecraft:azalea",
        "minecraft:flowering_azalea",
        "minecraft:short_grass",
        "minecraft:brown_mushroom",
        "minecraft:red_mushroom",
        "minecraft:crimson_sapling",
        "minecraft:warped_sapling",
        "minecraft:mangrove_propagule",
    ];
    EXACT.contains(&base)
        || base.ends_with("_carpet")
        || base.ends_with("_bed")
        || base.ends_with("_torch")
        || base.ends_with("_rail")
        || base.ends_with("_stem")
        || base.ends_with("_sapling")
        || base.ends_with("_fungus")
        || base.ends_with("_roots")
}

/// 是否可被流体替换（空气、非完整可冲走方块或同类流动方块；源方块不可替换）。
pub fn is_replaceable(state_name: &str, kind: FluidKind) -> bool {
    let (base, _) = crate::redstone::parse_state_name(state_name);
    match base {
        "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air" => true,
        _ if is_replaceable_non_full_block(base) => true,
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
/// 向下流动时按原版重新从 level=1 起算（下落柱不会出现 7 格后断流）；
/// 下方不可替换时再向水平 4 邻域按 `level + 1` 扩散，最多 7 格（熔岩 3 格）。
pub fn flow_targets(kind: FluidKind, level: u8, below_replaceable: bool) -> Vec<((i32, i32, i32), u8)> {
    let mut out = Vec::new();
    if below_replaceable {
        out.push(((0, -1, 0), 1.min(kind.max_horizontal_level())));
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

/// 流动方块是否仍有同类源或更上游流体支撑（无上游则消散）。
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

/// 在 [`has_flow_support`] 基础上额外承认「上方下落柱」的支撑：
/// 原版下落水柱每格 level=1，不能仅靠 `n_level + 1 == level` 判定。
pub fn has_flow_support_from_above(
    kind: FluidKind,
    level: u8,
    above: Option<&str>,
    neighbors: &[(u8, &str)],
) -> bool {
    if level == 1
        && above.is_some_and(|name| {
            fluid_at(name).is_some_and(|(other, _)| other == kind)
        })
    {
        return true;
    }
    has_flow_support(kind, level, neighbors)
}

/// 上游水源（Wiki `Fluid#Self-generation`：JE 要求相邻水平面至少两个水源 level=0）。
fn is_upstream_stream(kind: FluidKind, name: &str) -> bool {
    fluid_at(name).is_some_and(|(other, level)| other == kind && level == 0)
}

/// 原版 `Fluid#Self-generation of water and lava sources`（JE）：
/// 至少两股同高度/上方水流从水平不同方向汇入同一格，且下方为非可替换方块时生成水源。
pub fn should_form_source_from_neighbors(
    kind: FluidKind,
    horizontal_same: &[&str],
    horizontal_above: &[&str],
) -> bool {
    if kind != FluidKind::Water {
        return false;
    }
    let streams = horizontal_same
        .iter()
        .chain(horizontal_above.iter())
        .filter(|name| is_upstream_stream(kind, name))
        .count();
    streams >= 2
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

    #[test]
    fn falling_column_and_waterlogged_detection() {
        assert_eq!(fluid_at("minecraft:water"), Some((FluidKind::Water, 0)));
        assert_eq!(flow_targets(FluidKind::Water, 5, true), vec![((0, -1, 0), 1)]);
        assert!(is_water_state("minecraft:water[level=0]"));
        assert!(is_water_state("minecraft:water[level=7]"));
        assert!(is_water_state("minecraft:oak_slab[waterlogged=true]"));
        assert!(!is_water_state("minecraft:oak_slab[waterlogged=false]"));
        assert!(!is_water_state("minecraft:lava[level=0]"));
        assert!(has_flow_support_from_above(
            FluidKind::Water,
            1,
            Some("minecraft:water[level=1]"),
            &[(1, "minecraft:air")]
        ));
        assert!(!has_flow_support_from_above(
            FluidKind::Water,
            1,
            Some("minecraft:air"),
            &[(1, "minecraft:air")]
        ));
    }

    #[test]
    fn je_replaceable_non_full_blocks_and_nether_lava_rules() {
        for block in [
            "minecraft:oak_torch",
            "minecraft:rail",
            "minecraft:redstone_wire",
            "minecraft:poppy",
            "minecraft:wheat",
            "minecraft:white_carpet",
            "minecraft:oak_bed[occupied=false,facing=north,part=foot]",
        ] {
            assert!(
                is_replaceable(block, FluidKind::Water),
                "{block} 应可被水流替换"
            );
        }
        assert!(!is_replaceable("minecraft:stone", FluidKind::Water));
        assert!(!is_replaceable("minecraft:water[level=0]", FluidKind::Water));
        assert_eq!(FluidKind::Lava.tick_interval_for_dimension("minecraft:the_nether"), 30);
        assert_eq!(FluidKind::Lava.max_horizontal_level_for_dimension("minecraft:the_nether"), 7);
        assert_eq!(FluidKind::Lava.tick_interval_for_dimension("minecraft:overworld"), 20);
        assert_eq!(FluidKind::Lava.max_horizontal_level_for_dimension("minecraft:overworld"), 3);
        assert_eq!(FluidKind::Water.tick_interval_for_dimension("minecraft:the_nether"), 5);
    }

    #[test]
    fn water_source_forms_from_two_adjacent_sources() {
        assert!(should_form_source_from_neighbors(
            FluidKind::Water,
            &["minecraft:water[level=0]", "minecraft:water[level=0]", "minecraft:air", "minecraft:air"],
            &["minecraft:air", "minecraft:air", "minecraft:air", "minecraft:air"]
        ));
        assert!(should_form_source_from_neighbors(
            FluidKind::Water,
            &["minecraft:water[level=0]", "minecraft:air", "minecraft:air", "minecraft:air"],
            &["minecraft:air", "minecraft:water[level=0]", "minecraft:air", "minecraft:air"]
        ));
        assert!(!should_form_source_from_neighbors(
            FluidKind::Water,
            &["minecraft:water[level=1]", "minecraft:water[level=1]", "minecraft:air", "minecraft:air"],
            &["minecraft:air", "minecraft:air", "minecraft:air", "minecraft:air"]
        ));
        assert!(!should_form_source_from_neighbors(
            FluidKind::Lava,
            &["minecraft:lava[level=0]", "minecraft:lava[level=0]", "minecraft:air", "minecraft:air"],
            &["minecraft:air", "minecraft:air", "minecraft:air", "minecraft:air"]
        ));
    }
}
