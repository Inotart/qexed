//! 26.4.1 流体流动（水/熔岩：重力下落、水平衰减、寻洞优先级、源生成与消退）。
//!
//! 26.4.1 `FluidState` 使用 `SOURCE` + `LEVEL`（amount 1..8）；兼容方块状态
//! `water/lava[level=0..8]` 映射：level=0 源、level=1..7 流动 amount=8-level、
//! level=8 下落（`SOURCE=false, LEVEL=8`，isFalling）。精确规则以
//! `joined-26.4.1.jar` 字节码为准：水 5 tick/dropOff1/slope4；主世界熔岩
//! 30 tick/dropOff2/slope2；下界（FAST_LAVA）熔岩 10 tick/dropOff1/slope4；
//! 水可无限生源，熔岩默认不可生源（`lava_source_conversion=false`）。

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

    /// 主世界默认间隔（水 5 tick、熔岩 30 tick）。
    pub fn tick_interval(self) -> u64 {
        self.tick_interval_for_dimension("minecraft:overworld")
    }

    /// 26.4.1 `WaterFluid/ LavaFluid.getTickDelay`：
    /// 水 5 tick；熔岩（`EnvironmentAttributes.FAST_LAVA`）下界 10 tick、其余 30 tick。
    pub fn tick_interval_for_dimension(self, dimension: &str) -> u64 {
        match self {
            Self::Water => 5,
            Self::Lava if Self::is_fast_lava(dimension) => 10,
            Self::Lava => 30,
        }
    }

    /// 水平流动后每格 `LEVEL` 衰减量（对应 `FluidState.getAmount()` 的下降量）：
    /// 水 1；熔岩 fast（下界）1、慢速（主世界/末地）2。
    pub fn drop_off_for_dimension(self, dimension: &str) -> u8 {
        match self {
            Self::Water => 1,
            Self::Lava if Self::is_fast_lava(dimension) => 1,
            Self::Lava => 2,
        }
    }

    /// 26.4.1 `getSlopeFindDistance`：水 4；熔岩 fast 4、慢速 2。
    pub fn slope_find_distance_for_dimension(self, dimension: &str) -> u8 {
        match self {
            Self::Water => 4,
            Self::Lava if Self::is_fast_lava(dimension) => 4,
            Self::Lava => 2,
        }
    }

    /// 水平流动可达到的最大 legacy `level`（水 7；熔岩 fast 7、慢速 6）。
    pub fn max_horizontal_level(self) -> u8 {
        self.max_horizontal_level_for_dimension("minecraft:overworld")
    }

    pub fn max_horizontal_level_for_dimension(self, dimension: &str) -> u8 {
        match self {
            Self::Water => 7,
            Self::Lava if Self::is_fast_lava(dimension) => 7,
            Self::Lava => 6,
        }
    }

    /// 26.4.1 `canConvertToSource`：水默认 true（water_source_conversion=true），
    /// 熔岩默认 false（lava_source_conversion=false）。
    pub fn can_convert_to_source(self) -> bool {
        matches!(self, Self::Water)
    }

    pub fn is_nether(dimension: &str) -> bool {
        matches!(dimension, "minecraft:the_nether" | "the_nether")
    }

    /// 26.4.1 `LavaFluid.isFastLava` 读取维度环境属性 `FAST_LAVA`。
    /// 原版下界为 fast，主世界/末地为慢速；项目自定义维度无维度类型环境属性，
    /// 默认按 fast（与现有流体混合回归测试的 10 tick 相位兼容）。
    pub fn is_fast_lava(dimension: &str) -> bool {
        if Self::is_nether(dimension) {
            true
        } else {
            !matches!(
                dimension,
                "minecraft:overworld"
                    | "overworld"
                    | "minecraft:the_end"
                    | "the_end"
            )
        }
    }
}

/// 方块状态 `level`（0..=8，>8 归一为 8 下落）→ `FluidState.getAmount()`。
/// 源与下落均为 8；水平流动为 `8 - level`。
pub fn fluid_amount(level: u8) -> u8 {
    if level == 0 || level >= 8 { 8 } else { 8 - level }
}

/// 方块状态是否为流体源（`SOURCE=true`，legacy level=0）。
pub fn fluid_is_source_level(level: u8) -> bool {
    level == 0
}

/// 方块状态是否为下落流体（`isFalling`，legacy level=8）。
pub fn fluid_is_falling_level(level: u8) -> bool {
    level >= 8
}

/// 26.4.1 `FlowingFluid.getLegacyLevel`：流动 amount → 方块状态 level。
/// amount=8 为下落 level=8；amount=1..7 为水平 level=7..1；amount=0 无流体。
pub fn flow_level_for_amount(amount: u8) -> Option<u8> {
    if amount == 0 {
        None
    } else if amount >= 8 {
        Some(8)
    } else {
        Some(8 - amount)
    }
}

/// 解析液体方块状态 → `(类型, level)`；`level=0` 为源方块、`level=1..7` 流动、
/// `level=8`（以及 >8）为下落（`FluidState` isFalling）。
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
    Some((kind, level.min(8)))
}

/// 方块 `BlockState.getFluidState()` 的流体状态（含 `waterlogged=true` 方块视为
/// 水`source=true`），用于邻接/寻洞/无限水/岩浆混合判定。
pub fn fluid_state_at(state_name: &str) -> Option<(FluidKind, u8)> {
    if let Some(fluid) = fluid_at(state_name) {
        return Some(fluid);
    }
    waterlogged_fluid_at(state_name).map(|kind| (kind, 0))
}

/// 眼睛所在方块是否含可呼吸/氧气判定的水（含 `waterlogged=true` 方块）。
pub fn is_water_state(state_name: &str) -> bool {
    let (base, props) = crate::redstone::parse_state_name(state_name);
    base == "minecraft:water" || props.get("waterlogged") == Some(&"true")
}

/// 流体源方块（水/岩浆 `level=0`，或省略 `level` 的默认状态名）。
pub fn source_fluid_at(state_name: &str) -> Option<FluidKind> {
    fluid_at(state_name).and_then(|(kind, level)| (level == 0).then_some(kind))
}

/// 水logged 方块（`waterlogged=true`，基础方块不是水/岩浆）包含的水源。
pub fn waterlogged_fluid_at(state_name: &str) -> Option<FluidKind> {
    let (base, props) = crate::redstone::parse_state_name(state_name);
    if base != "minecraft:water"
        && base != "minecraft:lava"
        && props.get("waterlogged") == Some(&"true")
    {
        Some(FluidKind::Water)
    } else {
        None
    }
}

/// 空桶拾取水logged 方块后的新状态（`waterlogged=false`），保留其余属性。
pub fn clear_waterlogged_state_id(registry: &Registry, state_name: &str) -> Option<u32> {
    waterlogged_fluid_at(state_name)?;
    crate::redstone::state_id_with_props(registry, state_name, &[("waterlogged", "false")])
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
        "minecraft:kelp",
        "minecraft:kelp_plant",
        "minecraft:lever",
        "minecraft:short_dry_grass",
        "minecraft:tall_dry_grass",
        "minecraft:bush",
        "minecraft:leaf_litter",
        "minecraft:pink_petals",
        "minecraft:wildflowers",
        "minecraft:glow_lichen",
        "minecraft:resin_clump",
        "minecraft:nether_wart",
        "minecraft:lily_pad",
        "minecraft:sea_pickle",
        "minecraft:moss_carpet",
        "minecraft:pale_moss_carpet",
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

fn is_air_base(base: &str) -> bool {
    matches!(
        base,
        "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
    )
}

/// 26.4.1 `FluidState` 碰撞形状是否占满整格（`Shapes.block()`）：
/// 水/空气/可被流体冲走的非完整方块为空；台阶（double 除外）/楼梯/栅栏/门/
/// 活板门/告示牌/墙等为不完整形状，其余方块默认整格阻挡。
pub fn is_full_collision_block(state_name: &str) -> bool {
    let (base, props) = crate::redstone::parse_state_name(state_name);
    if is_air_base(base)
        || matches!(
            base,
            "minecraft:water" | "minecraft:lava" | "minecraft:bubble_column"
        )
        || is_replaceable_non_full_block(base)
    {
        return false;
    }
    if base.ends_with("_slab") {
        return props.get("type") == Some(&"double");
    }
    const PARTIAL_SUFFIXES: &[&str] = &[
        "_stairs",
        "_fence",
        "_fence_gate",
        "_wall",
        "_door",
        "_trapdoor",
        "_pane",
        "_bars",
        "_sign",
        "_banner",
        "_button",
        "_pressure_plate",
        "_carpet",
        "_bed",
        "_torch",
        "_rail",
        "_candle",
        "_flower_pot",
        "_skull",
        "_head",
        "_lantern",
        "_chain",
        "_vine",
        "_roots",
        "_sapling",
        "_mushroom",
        "_bush",
        "_lily_pad",
        "_egg",
        "_coral",
        "_coral_fan",
        "_wall_fan",
        "_amethyst_bud",
        "_amethyst_cluster",
        "_lever",
        "_tripwire_hook",
    ];
    !PARTIAL_SUFFIXES.iter().any(|suffix| base.ends_with(suffix))
}

/// 状态是否带 `waterlogged` 属性（`SimpleWaterloggedBlock` / `LiquidBlockContainer`）。
pub fn has_waterlogged_property(state_name: &str) -> bool {
    crate::redstone::parse_state_name(state_name)
        .1
        .contains_key("waterlogged")
}

/// 26.4.1 `FlowingFluid.canHoldAnyFluid`：`LiquidBlockContainer`（含 waterlogged 属性）
/// 或 `BlockTags.WASHED_AWAY_BY_FLUIDS`（空气、植物、水体/熔岩方块等）。
pub fn can_hold_any_fluid(state_name: &str) -> bool {
    let (base, props) = crate::redstone::parse_state_name(state_name);
    is_air_base(base)
        || fluid_at(state_name).is_some()
        || is_replaceable_non_full_block(base)
        || props.contains_key("waterlogged")
}

/// 26.4.1 `BlockState.isSolid()`（`legacySolid`）近似：用于无限水源下方方块判定。
pub fn is_solid_block_name(state_name: &str) -> bool {
    let (base, _) = crate::redstone::parse_state_name(state_name);
    !is_air_base(base)
        && base != "minecraft:bubble_column"
        && fluid_at(state_name).is_none()
        && !is_replaceable_non_full_block(base)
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
    registry.block_state_id(&format!("{}[level={}]", kind.name(), level.min(8)))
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
/// 向下流为 falling `level=8`；下方不可替换时按 amount-dropOff 向水平衰减
/// （默认主世界参数：水 dropOff1、熔岩 dropOff2）。
pub fn flow_targets(kind: FluidKind, level: u8, below_replaceable: bool) -> Vec<((i32, i32, i32), u8)> {
    let mut out = Vec::new();
    if below_replaceable {
        out.push(((0, -1, 0), 8));
        return out;
    }
    let drop_off = match kind {
        FluidKind::Water => 1,
        FluidKind::Lava => 2,
    };
    if let Some(next) = flow_level_for_amount(fluid_amount(level).saturating_sub(drop_off))
        && next < 8
    {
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

/// 26.4.1 `LiquidBlock.POSSIBLE_FLOW_DIRECTIONS`（`DOWN, SOUTH, NORTH, EAST, WEST`）
/// 经 `BlockPos.relative(direction.getOpposite())` 后实际检查的相邻位置顺序：
/// 上、北、南、西、东（不含下方）。
pub const LIQUID_MIX_NEIGHBORS: [(i32, i32, i32); 5] = [
    (0, 1, 0),
    (0, 0, -1),
    (0, 0, 1),
    (-1, 0, 0),
    (1, 0, 0),
];

/// `LiquidBlock.shouldSpreadLiquid` 对单个相邻方块的判定输入。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LiquidMixNeighbor {
    /// `BlockState.getFluidState().is(FluidTags.WATER)`（含 `waterlogged=true` 方块）。
    pub water: bool,
    /// 方块状态本体为 `minecraft:blue_ice`。
    pub blue_ice: bool,
}

/// 26.4.1 `LiquidBlock.shouldSpreadLiquid`（`onPlace`/`neighborChanged`）原版规则：
/// 返回当前液体方块**自身**应转换成的固体方块状态名。
/// - 熔岩（源或流动）的命中顺序为 [`LIQUID_MIX_NEIGHBORS`]：遇水即停，
///   `level == 0` 源 → `minecraft:obsidian`，流动 → `minecraft:cobblestone`；
///   下方为灵魂土且命中蓝冰 → `minecraft:basalt`。
/// - 水在四个水平方向接触蓝冰 → `minecraft:brittle_ice`。
pub fn liquid_mix_result(
    kind: FluidKind,
    level: u8,
    below_is_soul_soil: bool,
    neighbors: [LiquidMixNeighbor; 5],
) -> Option<&'static str> {
    match kind {
        FluidKind::Lava => {
            for neighbor in neighbors {
                if neighbor.water {
                    return Some(if level == 0 {
                        "minecraft:obsidian"
                    } else {
                        "minecraft:cobblestone"
                    });
                }
                if below_is_soul_soil && neighbor.blue_ice {
                    return Some("minecraft:basalt[axis=y]");
                }
            }
            None
        }
        FluidKind::Water => {
            // 原版水只遍历 `Direction.Plane.HORIZONTAL`（不含上/下）。
            if neighbors[1..].iter().any(|neighbor| neighbor.blue_ice) {
                Some("minecraft:brittle_ice[age=0]")
            } else {
                None
            }
        }
    }
}

/// 方块状态本体是否为灵魂土（`Blocks.SOUL_SOIL`，不含灵魂沙）。
pub fn is_soul_soil(state_name: &str) -> bool {
    crate::redstone::parse_state_name(state_name).0 == "minecraft:soul_soil"
}

/// 方块状态本体是否为蓝冰。
pub fn is_blue_ice(state_name: &str) -> bool {
    crate::redstone::parse_state_name(state_name).0 == "minecraft:blue_ice"
}

/// 26.4.1 `LavaFluid.spreadTo` 向下（`Direction.DOWN`）流入水：
/// 目标流体为 Water tag 时熔岩不流入；目标方块本体为液体方块
/// （`minecraft:water` 任意 level）则目标位置变为 `minecraft:stone`。
/// 目标为水logged 非液体方块时返回 `None`（不替换方块，熔岩同样不流入）。
pub fn lava_down_into_water_result(target_name: &str) -> Option<&'static str> {
    fluid_at(target_name)
        .is_some_and(|(kind, _)| kind == FluidKind::Water)
        .then_some("minecraft:stone")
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
            vec![((0, -1, 0), 8)]
        );
        assert_eq!(flow_targets(FluidKind::Water, 0, false).len(), 4);
        assert_eq!(flow_targets(FluidKind::Water, 0, false)[0].1, 1);
        assert!(flow_targets(FluidKind::Lava, 6, false).is_empty());
        assert_eq!(flow_targets(FluidKind::Lava, 0, false)[0].1, 2);
        assert!(flow_targets(FluidKind::Water, 7, false).is_empty());
        assert!(has_flow_support(FluidKind::Water, 1, &[(1, "minecraft:water[level=0]")]));
        assert!(!has_flow_support(FluidKind::Water, 1, &[(1, "minecraft:air")]));
    }

    #[test]
    fn falling_column_and_waterlogged_detection() {
        assert_eq!(fluid_at("minecraft:water"), Some((FluidKind::Water, 0)));
        assert_eq!(fluid_at("minecraft:water[level=8]"), Some((FluidKind::Water, 8)));
        assert_eq!(fluid_at("minecraft:water[level=15]"), Some((FluidKind::Water, 8)));
        assert_eq!(flow_targets(FluidKind::Water, 5, true), vec![((0, -1, 0), 8)]);
        assert_eq!(flow_level_for_amount(7), Some(1));
        assert_eq!(flow_level_for_amount(1), Some(7));
        assert_eq!(flow_level_for_amount(8), Some(8));
        assert_eq!(flow_level_for_amount(0), None);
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
        assert_eq!(FluidKind::Lava.tick_interval_for_dimension("minecraft:the_nether"), 10);
        assert_eq!(FluidKind::Lava.max_horizontal_level_for_dimension("minecraft:the_nether"), 7);
        assert_eq!(FluidKind::Lava.drop_off_for_dimension("minecraft:the_nether"), 1);
        assert_eq!(FluidKind::Lava.slope_find_distance_for_dimension("minecraft:the_nether"), 4);
        assert_eq!(FluidKind::Lava.tick_interval_for_dimension("minecraft:overworld"), 30);
        assert_eq!(FluidKind::Lava.max_horizontal_level_for_dimension("minecraft:overworld"), 6);
        assert_eq!(FluidKind::Lava.drop_off_for_dimension("minecraft:overworld"), 2);
        assert_eq!(FluidKind::Lava.slope_find_distance_for_dimension("minecraft:overworld"), 2);
        assert_eq!(FluidKind::Water.tick_interval_for_dimension("minecraft:the_nether"), 5);
        assert!(FluidKind::Water.can_convert_to_source());
        assert!(!FluidKind::Lava.can_convert_to_source());
        // 形状判定：整格石头阻挡；台阶/栅栏/门/活板门不完整；空气/水为空。
        assert!(is_full_collision_block("minecraft:stone"));
        assert!(!is_full_collision_block("minecraft:oak_slab[type=bottom]"));
        assert!(is_full_collision_block("minecraft:oak_slab[type=double]"));
        assert!(!is_full_collision_block("minecraft:oak_fence"));
        assert!(!is_full_collision_block("minecraft:oak_door[half=lower,facing=north,hinge=left,open=false,powered=false]"));
        assert!(!is_full_collision_block("minecraft:oak_trapdoor[facing=north,half=bottom,open=false,powered=false,waterlogged=false]"));
        assert!(!is_full_collision_block("minecraft:water[level=1]"));
        assert!(!is_full_collision_block("minecraft:oak_sign[rotation=0,waterlogged=false]"));
        assert!(!is_replaceable("minecraft:oak_fence[waterlogged=false]", FluidKind::Water));
        assert!(!is_replaceable("minecraft:oak_door[half=lower,facing=north,hinge=left,open=false,powered=false]", FluidKind::Water));
        assert!(!is_replaceable("minecraft:oak_slab[type=bottom,waterlogged=false]", FluidKind::Water));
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

    #[test]
    fn liquid_mix_rules_match_vanilla_liquid_block_should_spread_liquid() {
        let none = [LiquidMixNeighbor::default(); 5];
        let water_at = |index: usize| {
            let mut neighbors = none;
            neighbors[index].water = true;
            neighbors
        };
        let blue_ice_at = |index: usize| {
            let mut neighbors = none;
            neighbors[index].blue_ice = true;
            neighbors
        };

        // 熔岩源（level=0）上/水平接触水源或水流 → 黑曜石。
        for index in 0..5 {
            assert_eq!(
                liquid_mix_result(FluidKind::Lava, 0, false, water_at(index)),
                Some("minecraft:obsidian")
            );
        }
        // 流动熔岩接触水 → 圆石。
        for level in 1..=7 {
            assert_eq!(
                liquid_mix_result(FluidKind::Lava, level, false, water_at(4)),
                Some("minecraft:cobblestone")
            );
        }
        // 下方无灵魂土 / 灵魂土但无蓝冰：不转换。
        assert_eq!(
            liquid_mix_result(FluidKind::Lava, 0, false, blue_ice_at(1)),
            None
        );
        assert_eq!(liquid_mix_result(FluidKind::Lava, 0, true, none), None);
        // 下方灵魂土 + 上/水平蓝冰：熔岩源或熔岩流都变玄武岩。
        assert_eq!(
            liquid_mix_result(FluidKind::Lava, 0, true, blue_ice_at(0)),
            Some("minecraft:basalt[axis=y]")
        );
        assert_eq!(
            liquid_mix_result(FluidKind::Lava, 3, true, blue_ice_at(3)),
            Some("minecraft:basalt[axis=y]")
        );
        // 按原版检查顺序（上、北、南、西、东）：先命中蓝冰先生成玄武岩，先命中水先生成黑曜石。
        let mut both = blue_ice_at(0);
        both[4].water = true;
        assert_eq!(
            liquid_mix_result(FluidKind::Lava, 0, true, both),
            Some("minecraft:basalt[axis=y]")
        );
        let mut water_first = blue_ice_at(4);
        water_first[0].water = true;
        assert_eq!(
            liquid_mix_result(FluidKind::Lava, 0, true, water_first),
            Some("minecraft:obsidian")
        );
        // 水仅在水平方向（北/南/西/东）接触蓝冰变脆冰；上方蓝冰不触发。
        assert_eq!(
            liquid_mix_result(FluidKind::Water, 0, false, blue_ice_at(0)),
            None
        );
        for index in 1..5 {
            assert_eq!(
                liquid_mix_result(FluidKind::Water, 4, false, blue_ice_at(index)),
                Some("minecraft:brittle_ice[age=0]")
            );
        }
        assert!(is_soul_soil("minecraft:soul_soil"));
        assert!(!is_soul_soil("minecraft:soul_sand"));
        assert!(is_blue_ice("minecraft:blue_ice"));
    }

    #[test]
    fn lava_down_into_water_converts_only_liquid_water_to_stone() {
        for level in 0..=7 {
            assert_eq!(
                lava_down_into_water_result(&format!("minecraft:water[level={level}]")),
                Some("minecraft:stone")
            );
        }
        assert_eq!(lava_down_into_water_result("minecraft:water"), Some("minecraft:stone"));
        // 含水非液体方块由 LavaFluid.spreadTo 的 `instanceof LiquidBlock` 排除。
        assert_eq!(
            lava_down_into_water_result("minecraft:oak_slab[type=bottom,waterlogged=true]"),
            None
        );
        assert_eq!(lava_down_into_water_result("minecraft:lava[level=0]"), None);
        assert_eq!(lava_down_into_water_result("minecraft:stone"), None);
    }
}
