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

/// 26.4.1 `FireBlock.bootStrap` 可燃表：`(igniteOdds, burnOdds)`。
/// 可点燃/可被烧毁 = `igniteOdds > 0`；水logged 状态两者皆 0（`getIgniteOdds/getBurnOdds` 字节码）。
fn short_base(state_name: &str) -> &str {
    let (base, _) = crate::redstone::parse_state_name(state_name);
    base.strip_prefix("minecraft:").unwrap_or(base)
}

fn fire_odds(state_name: &str) -> (i32, i32) {
    let (base, props) = crate::redstone::parse_state_name(state_name);
    if props.get("waterlogged") == Some(&"true") {
        return (0, 0);
    }
    let short = base.strip_prefix("minecraft:").unwrap_or(base);
    // `ColorCollection.forEach(setFlammable)`：羊毛/羊毛楼梯/羊毛台阶 (30,60)，地毯 (60,20)。
    if short == "wool" || short.ends_with("_wool") {
        return (30, 60);
    }
    if short.ends_with("_wool_stairs") || short.ends_with("_wool_slab") {
        return (30, 60);
    }
    if short == "carpet"
        || (short.ends_with("_carpet")
            && !matches!(short, "moss_carpet" | "pale_moss_carpet"))
    {
        return (60, 20);
    }
    // 原木/木头/去皮/竹块/煤炭块 (5,5)；排除绯红/诡异非可燃木。
    if !short.contains("crimson")
        && !short.contains("warped")
        && (short.ends_with("_log")
            || short.ends_with("_wood")
            || short == "bamboo_block"
            || short == "stripped_bamboo_block"
            || short == "coal_block")
    {
        return (5, 5);
    }
    if short.ends_with("_planks") && !short.contains("crimson") && !short.contains("warped") {
        return (5, 20);
    }
    if (short.ends_with("_slab") || short.ends_with("_stairs"))
        && !short.contains("crimson")
        && !short.contains("warped")
    {
        let prefix = short
            .strip_suffix("_slab")
            .or_else(|| short.strip_suffix("_stairs"))
            .unwrap_or(short);
        const WOODS: &[&str] = &[
            "oak", "spruce", "birch", "jungle", "acacia", "cherry", "dark_oak", "pale_oak",
            "poplar", "mangrove", "bamboo", "bamboo_mosaic",
        ];
        if WOODS.contains(&prefix) {
            return (5, 20);
        }
    }
    if (short.ends_with("_fence") || short.ends_with("_fence_gate"))
        && !short.contains("crimson")
        && !short.contains("warped")
    {
        let prefix = short
            .strip_suffix("_fence_gate")
            .or_else(|| short.strip_suffix("_fence"))
            .unwrap_or(short);
        const WOODS: &[&str] = &["oak", "spruce", "birch", "jungle", "acacia", "cherry", "dark_oak", "pale_oak", "poplar", "mangrove", "bamboo"];
        if WOODS.contains(&prefix) {
            return (5, 20);
        }
    }
    if short.ends_with("_leaves") {
        return (30, 60);
    }
    if short.ends_with("_shelf") {
        return (30, 20);
    }
    if matches!(
        short,
        "bamboo_mosaic" | "mangrove_roots" | "composter" | "beehive"
    ) {
        return (5, 20);
    }
    if short == "target" {
        return (15, 20);
    }
    if matches!(short, "bookshelf" | "lectern" | "bee_nest") {
        return (30, 20);
    }
    if short == "hay_block" {
        return (60, 20);
    }
    if short == "tnt" {
        return (15, 100);
    }
    if matches!(
        short,
        "pale_moss_block" | "pale_moss_carpet" | "pale_hanging_moss"
    ) {
        return (5, 100);
    }
    if matches!(short, "dried_kelp_block" | "straw_bed") {
        return (30, 60);
    }
    if matches!(short, "bamboo" | "scaffolding") {
        return (60, 60);
    }
    if matches!(short, "vine" | "glow_lichen") {
        return (15, 100);
    }
    if matches!(short, "cave_vines" | "cave_vines_plant") {
        return (15, 60);
    }
    if matches!(
        short,
        "azalea" | "flowering_azalea" | "hanging_roots"
    ) {
        return (30, 60);
    }
    if matches!(
        short,
        "short_grass"
            | "fern"
            | "dead_bush"
            | "short_dry_grass"
            | "tall_dry_grass"
            | "sunflower"
            | "lilac"
            | "rose_bush"
            | "peony"
            | "red_shrub"
            | "tall_grass"
            | "large_fern"
            | "dandelion"
            | "golden_dandelion"
            | "poppy"
            | "open_eyeblossom"
            | "closed_eyeblossom"
            | "blue_orchid"
            | "allium"
            | "azure_bluet"
            | "red_tulip"
            | "orange_tulip"
            | "white_tulip"
            | "pink_tulip"
            | "oxeye_daisy"
            | "cornflower"
            | "lily_of_the_valley"
            | "torchflower"
            | "pitcher_plant"
            | "wither_rose"
            | "pink_petals"
            | "wildflowers"
            | "leaf_litter"
            | "cactus_flower"
            | "sweet_berry_bush"
            | "spore_blossom"
            | "big_dripleaf"
            | "big_dripleaf_stem"
            | "small_dripleaf"
            | "firefly_bush"
            | "bush"
    ) {
        return (60, 100);
    }
    (0, 0)
}

/// 26.4.1 `FireBlock.getIgniteOdds(BlockState)`（含 waterlogged 归零）。
pub fn ignite_odds(state_name: &str) -> i32 {
    fire_odds(state_name).0
}

/// 26.4.1 `FireBlock.getBurnOdds(BlockState)`（含 waterlogged 归零）。
pub fn burn_odds(state_name: &str) -> i32 {
    fire_odds(state_name).1
}

/// 是否是可被火焰点燃/维持的可燃方块（原版 `FireBlock.canBurn` = igniteOdds > 0）。
pub fn is_flammable(state_name: &str) -> bool {
    ignite_odds(state_name) > 0
}

/// 具有完整 1×1×1 碰撞形状的火焰支撑面（原版 `state.isFaceSturdy(UP)` 的保守近似）。
pub fn is_sturdy_support(state_name: &str) -> bool {
    let short = short_base(state_name);
    crate::tools::is_full_cube_block(short)
}

/// 原版维度 `infiniburn` 近似：下界岩/岩浆块在下界、基岩在末地永燃。
pub fn is_infiniburn(dimension: &str, below_name: &str) -> bool {
    let base = below_name.split('[').next().unwrap_or(below_name);
    let dim = crate::dimension::normalize(dimension).unwrap_or_else(|| dimension.to_string());
    matches!(
        (dim.as_str(), base),
        (crate::dimension::THE_NETHER, "minecraft:netherrack" | "minecraft:magma_block")
            | (crate::dimension::THE_END, "minecraft:bedrock")
    )
}

/// 是否为可被火焰替换的空气状态。
pub fn is_air(state_name: &str) -> bool {
    matches!(
        state_name.split('[').next().unwrap_or(state_name),
        "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
    )
}

/// 火焰扩散的 5 个水平 + 上方偏移（保留兼容旧调用）。
pub const SPREAD_OFFSETS: [(i32, i32, i32, &str); 5] = [
    (1, 0, 0, "east"),
    (-1, 0, 0, "west"),
    (0, 0, -1, "north"),
    (0, 0, 1, "south"),
    (0, 1, 0, "up"),
];

/// 26.4.1 `FireBlock.tick` 的 6 邻域烧毁顺序（east/west/below/above/north/south）。
pub const BURN_OFFSETS: [(i32, i32, i32); 6] = [
    (1, 0, 0),
    (-1, 0, 0),
    (0, -1, 0),
    (0, 1, 0),
    (0, 0, -1),
    (0, 0, 1),
];

/// 26.4.1 `FireBlock.isValidFireLocation`：任一 6 邻域可点燃即视为有效位置。
pub const NEIGHBOR_OFFSETS: [(i32, i32, i32); 6] = [
    (1, 0, 0),
    (-1, 0, 0),
    (0, 1, 0),
    (0, -1, 0),
    (0, 0, 1),
    (0, 0, -1),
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
