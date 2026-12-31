//! 手持工具与方块交互判定（水桶/岩浆桶、打火石、朝向放置、门铰链与完整固体判定）。

use crate::fluid::FluidKind;

/// 26.4.1 `BlockBehaviour.isRedstoneConductor` / `BlockState.isCollisionShapeFullBlock`
/// 的精确近似：仅完整 1×1×1 碰撞方块（石头、木板、玻璃、树叶、南瓜、潜影盒等）为 true；
/// 花、火把、铁轨、地毯、床、楼梯、台阶、墙、栅栏、门、按钮、红石粉等均非完整方块。
pub fn is_full_cube_block(block_name: &str) -> bool {
    let short = block_name
        .split('[')
        .next()
        .unwrap_or(block_name)
        .strip_prefix("minecraft:")
        .unwrap_or_else(|| block_name.split('[').next().unwrap_or(block_name));
    if matches!(
        short,
        "air" | "cave_air" | "void_air" | "water" | "lava" | "bubble_column"
    ) || short.starts_with("potted_")
    {
        return false;
    }
    const NON_FULL_SUFFIXES: &[&str] = &[
        "_slab", "_stairs", "_wall", "_fence", "_fence_gate", "_button", "_pressure_plate",
        "_door", "_trapdoor", "_sign", "_hanging_sign", "_banner", "_rail", "_torch", "_carpet",
        "_bed", "_candle", "_candle_cake", "_skull", "_head", "_wall_head", "_coral", "_coral_fan",
        "_wall_fan", "_roots", "_sapling", "_flower", "_grass", "_fern", "_mushroom", "_cluster",
        "_dripstone", "_vine", "_glass_pane", "_bars", "_chain", "_shelf", "_amethyst_bud",
        "_seagrass", "_tulip", "_petals", "_spike", "_lantern", "_chest", "_cauldron", "_anvil",
        "_golem_statue", "_lightning_rod", "_copper_grate", "_command_block", "_piston", "_stem",
        "_vines_plant", "_froglight",
    ];
    if NON_FULL_SUFFIXES.iter().any(|suffix| short.ends_with(suffix)) {
        return false;
    }
    const NON_FULL_EXACT: &[&str] = &[
        "fire", "soul_fire", "campfire", "soul_campfire", "cobweb", "ladder", "tripwire",
        "tripwire_hook", "flower_pot", "decorated_pot", "cake", "candle", "candle_cake",
        "farmland", "snow", "powder_snow", "redstone_wire", "lever", "repeater", "comparator",
        "observer", "target", "daylight_detector", "hopper", "chest", "trapped_chest",
        "ender_chest", "copper_chest", "brewing_stand", "beacon", "cauldron", "water_cauldron",
        "lava_cauldron", "powder_snow_cauldron", "grindstone", "end_rod", "scaffolding", "bamboo",
        "cactus", "sugar_cane", "kelp", "kelp_plant", "chorus_plant", "chorus_flower",
        "crimson_fungus", "warped_fungus", "nether_sprouts", "nether_wart", "wheat", "carrots",
        "potatoes", "beetroots", "pitcher_crop", "torchflower_crop", "cocoa", "pink_petals",
        "bush", "firefly_bush", "leaf_litter", "frogspawn", "turtle_egg", "sniffer_egg",
        "lily_pad", "glow_lichen", "sculk_vein", "cave_vines", "twisting_vines", "weeping_vines",
        "vine", "mangrove_propagule", "azalea", "flowering_azalea", "closed_eyeblossom",
        "open_eyeblossom", "torchflower", "red_shrub", "dead_bush", "short_grass", "tall_grass",
        "seagrass", "tall_seagrass", "fern", "large_fern", "poppy", "dandelion",
        "golden_dandelion", "allium", "azure_bluet", "blue_orchid", "cornflower",
        "lily_of_the_valley", "orange_tulip", "pink_tulip", "red_tulip", "white_tulip",
        "oxeye_daisy", "wither_rose", "sunflower", "lilac", "rose_bush", "peony", "conduit",
        "composter", "lectern", "respawn_anchor", "end_portal_frame", "end_gateway",
        "nether_portal", "piston_head", "moving_piston", "bell", "lantern", "soul_lantern",
        "copper_lantern", "ice_crystal", "icicle", "pointed_dripstone", "sulfur_spike",
        "small_dripleaf", "big_dripleaf", "big_dripleaf_stem", "pitcher_plant",
        "mangrove_roots", "muddy_mangrove_roots", "hanging_roots", "dragon_egg", "frosted_ice",
        "copper_grate", "iron_chain", "copper_chain", "spawner", "trial_spawner", "vault",
        "sculk_sensor", "calibrated_sculk_sensor", "sculk_shrieker", "sculk_catalyst",
        "light", "structure_void", "test_instance_block", "rail", "powered_rail", "detector_rail",
        "activator_rail", "anvil", "chipped_anvil", "damaged_anvil", "lightning_rod", "piston",
        "resin_clump", "sea_pickle", "spore_blossom", "sweet_berry_bush", "wildflowers",
        "cave_vines_plant", "twisting_vines_plant", "weeping_vines_plant", "attached_melon_stem",
        "attached_pumpkin_stem", "melon_stem", "pumpkin_stem", "creeper_head", "dragon_head",
        "piglin_head", "player_head", "skeleton_skull", "wither_skeleton_skull", "zombie_head",
        "end_portal", "torch", "soul_torch", "redstone_torch", "copper_torch", "wall_torch",
        "soul_wall_torch", "redstone_wall_torch", "copper_wall_torch", "iron_bars", "glass_pane",
    ];
    !NON_FULL_EXACT.contains(&short)
}

/// `minecraft:` 前缀无关的水平朝向顺时针 90°（26.4.1 `Direction.getClockWise`）。
pub fn horizontal_clockwise(facing: &str) -> &'static str {
    match facing {
        "north" => "east",
        "east" => "south",
        "south" => "west",
        _ => "north",
    }
}

pub fn horizontal_counter_clockwise(facing: &str) -> &'static str {
    horizontal_clockwise(horizontal_clockwise(horizontal_clockwise(facing)))
}

/// 26.4.1 `DoorBlock.getHinge` 字节码逐行对齐：
/// 1) 相邻同类门且把手相接 → 相反铰链；
/// 2) 两侧完整固体面数（下+上共 4 格）较多一侧为铰链；
/// 3) 平分时取更靠近玩家瞄准点（`click_x`/`click_z`）的一侧。
pub fn door_hinge_side<G>(
    (x, y, z): (i32, i32, i32),
    player_facing: &str,
    click_x: f64,
    click_z: f64,
    getter: &G,
) -> &'static str
where
    G: Fn(i32, i32, i32) -> Option<String>,
{
    let is_door_lower = |name: &str| -> bool {
        let (base, props) = crate::redstone::parse_state_name(name);
        base.ends_with("_door") && props.get("half") == Some(&"lower")
    };
    let is_solid = |name: Option<&str>| -> bool {
        name.is_some_and(|n| is_full_cube_block(n.split('[').next().unwrap_or(n)))
    };
    let ccw = horizontal_counter_clockwise(player_facing);
    let cw = horizontal_clockwise(player_facing);
    let (ccw_dx, _, ccw_dz) = crate::redstone::facing_offset(ccw);
    let (cw_dx, _, cw_dz) = crate::redstone::facing_offset(cw);
    let s1 = getter(x + ccw_dx, y, z + ccw_dz);
    let s2 = getter(x + ccw_dx, y + 1, z + ccw_dz);
    let s3 = getter(x + cw_dx, y, z + cw_dz);
    let s4 = getter(x + cw_dx, y + 1, z + cw_dz);
    let solid_score = i32::from(is_solid(s3.as_deref()))
        + i32::from(is_solid(s4.as_deref()))
        - i32::from(is_solid(s1.as_deref()))
        - i32::from(is_solid(s2.as_deref()));
    let flag_ccw_door = s1.as_deref().is_some_and(is_door_lower);
    let flag_cw_door = s3.as_deref().is_some_and(is_door_lower);
    if (flag_ccw_door && !flag_cw_door) || solid_score > 0 {
        return "right";
    }
    if (!flag_ccw_door && flag_cw_door) || solid_score < 0 {
        return "left";
    }
    let (step_x, _, step_z) = crate::redstone::facing_offset(player_facing);
    let dx = click_x - x as f64;
    let dz = click_z - z as f64;
    let right = (step_x < 0 && dz < 0.5)
        || (step_x > 0 && dz > 0.5)
        || (step_z < 0 && dx > 0.5)
        || (step_z > 0 && dx >= 0.5);
    if right { "right" } else { "left" }
}

/// 26.4.1 `DoorBlock.getStateForPlacement` + `setPlacedBy`：
/// 校验下方完整固体支撑与上半格可替换空间，返回 `(lower, upper)` 方块状态 ID。
/// `getter` 返回指定坐标的完整方块状态名（含属性）。
pub fn door_place_states<G>(
    registry: &crate::registry::Registry,
    base_state_id: u32,
    yaw_degrees: f32,
    pos: (i32, i32, i32),
    click_x: f64,
    click_z: f64,
    getter: G,
) -> Option<(u32, u32)>
where
    G: Fn(i32, i32, i32) -> Option<String>,
{
    let (x, y, z) = pos;
    let name = registry.block_state_name(base_state_id)?;
    let (base, props) = crate::redstone::parse_state_name(name);
    if !base.ends_with("_door") || !props.contains_key("hinge") || !props.contains_key("half") {
        return None;
    }
    let below = getter(x, y - 1, z)?;
    if !is_full_cube_block(&below) {
        return None;
    }
    let above = getter(x, y + 1, z).unwrap_or_default();
    let above_base = above.split('[').next().unwrap_or(&above);
    if !matches!(above_base, "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air")
        && !crate::fluid::fluid_at(above_base).is_some()
    {
        return None;
    }
    let player_facing = crate::redstone::horizontal_facing_from_yaw(yaw_degrees);
    let door_facing = crate::redstone::opposite_horizontal_facing(player_facing);
    let hinge = door_hinge_side(pos, player_facing, click_x, click_z, &getter);
    let lower = crate::redstone::state_id_with_props(
        registry,
        name,
        &[
            ("facing", door_facing),
            ("hinge", hinge),
            ("half", "lower"),
            ("open", "false"),
            ("powered", "false"),
        ],
    )?;
    let upper = crate::redstone::state_id_with_props(
        registry,
        name,
        &[
            ("facing", door_facing),
            ("hinge", hinge),
            ("half", "upper"),
            ("open", "false"),
            ("powered", "false"),
        ],
    )?;
    Some((lower, upper))
}

/// 破坏门半格时另一半格是否属于同一扇门（`DoorBlock` 的下/上配对）。
pub fn door_companion_half(name: &str) -> Option<bool> {
    let (base, props) = crate::redstone::parse_state_name(name);
    if !base.ends_with("_door") {
        return None;
    }
    match props.get("half").copied() {
        Some("lower") => Some(true),  // 同伴在 y+1（upper）
        Some("upper") => Some(false), // 同伴在 y-1（lower）
        _ => None,
    }
}

/// 按玩家朝向将 `facing` 属性应用到待放置的方块状态。
/// 原版坐标约定：yaw=0 面向 +Z(south)，90 面向 -X(west)，180 面向 -Z(north)，270 面向 +X(east)。
pub fn oriented_place_state(
    registry: &crate::registry::Registry,
    base_state_id: u32,
    yaw_degrees: f32,
    half_upper: bool,
) -> u32 {
    let Some(name) = registry.block_state_name(base_state_id) else {
        return base_state_id;
    };
    let (base, props) = crate::redstone::parse_state_name(name);
    if !props.contains_key("facing") {
        return base_state_id;
    }
    let yaw = ((yaw_degrees % 360.0) + 360.0) % 360.0;
    let player_facing = match yaw.round() as i32 {
        0..=44 | 315..=360 => "south",
        45..=134 => "west",
        135..=224 => "north",
        _ => "east",
    };
    // 门/熔炉/箱子/梯子等正面朝向玩家；中继器/比较器/活塞/楼梯朝向玩家视线方向。
    let toward_player = base.ends_with("_door")
        || matches!(
            base,
            "minecraft:furnace"
                | "minecraft:blast_furnace"
                | "minecraft:smoker"
                | "minecraft:ladder"
                | "minecraft:chest"
                | "minecraft:trapped_chest"
                | "minecraft:ender_chest"
        );
    let mut changes = vec![(
        "facing",
        if toward_player {
            match player_facing {
                "south" => "north",
                "north" => "south",
                "east" => "west",
                _ => "east",
            }
        } else {
            player_facing
        },
    )];
    if half_upper && props.contains_key("half") {
        changes.push(("half", "upper"));
    }
    if props.contains_key("hinge") {
        // 默认右铰链，与原版一致；双门时由门对侧自动补齐。
        changes.push(("hinge", "right"));
    }
    crate::redstone::state_id_with_props(registry, name, &changes).unwrap_or(base_state_id)
}


/// `minecraft:fire[age=0,...]`（全部朝向为 false 的初始状态）。
pub const FIRE_STATE: &str =
    "minecraft:fire[age=0,east=false,north=false,south=false,up=false,west=false]";

/// 手持装满流体的桶名 → 可放置的源流体类型。
pub fn bucket_place_fluid(item_name: &str) -> Option<FluidKind> {
    match item_name {
        "minecraft:water_bucket" => Some(FluidKind::Water),
        "minecraft:lava_bucket" => Some(FluidKind::Lava),
        _ => None,
    }
}

/// 是否为空桶（可收集流体源）。
pub fn is_empty_bucket(item_name: &str) -> bool {
    item_name == "minecraft:bucket"
}

/// 打火石能否在下方方块上点火（可燃固体支撑面）。
pub fn is_ignitable_support(block_name: &str) -> bool {
    let base = block_name.split('[').next().unwrap_or(block_name);
    matches!(
        base,
        "minecraft:oak_planks"
            | "minecraft:spruce_planks"
            | "minecraft:birch_planks"
            | "minecraft:jungle_planks"
            | "minecraft:acacia_planks"
            | "minecraft:dark_oak_planks"
            | "minecraft:mangrove_planks"
            | "minecraft:cherry_planks"
            | "minecraft:bamboo_planks"
            | "minecraft:oak_log"
            | "minecraft:spruce_log"
            | "minecraft:birch_log"
            | "minecraft:jungle_log"
            | "minecraft:acacia_log"
            | "minecraft:dark_oak_log"
            | "minecraft:mangrove_log"
            | "minecraft:cherry_log"
            | "minecraft:grass_block"
            | "minecraft:dirt"
            | "minecraft:coarse_dirt"
            | "minecraft:podzol"
            | "minecraft:mycelium"
            | "minecraft:farmland"
            | "minecraft:wool"
            | "minecraft:white_wool"
            | "minecraft:orange_wool"
            | "minecraft:magenta_wool"
            | "minecraft:light_blue_wool"
            | "minecraft:yellow_wool"
            | "minecraft:lime_wool"
            | "minecraft:pink_wool"
            | "minecraft:gray_wool"
            | "minecraft:light_gray_wool"
            | "minecraft:cyan_wool"
            | "minecraft:purple_wool"
            | "minecraft:blue_wool"
            | "minecraft:brown_wool"
            | "minecraft:green_wool"
            | "minecraft:red_wool"
            | "minecraft:black_wool"
            | "minecraft:hay_block"
            | "minecraft:bookshelf"
            | "minecraft:crafting_table"
            | "minecraft:chest"
            | "minecraft:leaves"
            | "minecraft:oak_leaves"
            | "minecraft:spruce_leaves"
            | "minecraft:birch_leaves"
            | "minecraft:jungle_leaves"
            | "minecraft:acacia_leaves"
            | "minecraft:dark_oak_leaves"
            | "minecraft:campfire"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bucket_and_flint_interaction_predicates() {
        assert_eq!(bucket_place_fluid("minecraft:water_bucket"), Some(FluidKind::Water));
        assert_eq!(bucket_place_fluid("minecraft:lava_bucket"), Some(FluidKind::Lava));
        assert_eq!(bucket_place_fluid("minecraft:bucket"), None);
        assert!(is_empty_bucket("minecraft:bucket"));
        assert!(!is_empty_bucket("minecraft:water_bucket"));
        assert!(is_ignitable_support("minecraft:oak_planks"));
        assert!(is_ignitable_support("minecraft:grass_block[snowy=false]"));
        assert!(!is_ignitable_support("minecraft:stone"));
        assert!(!is_ignitable_support("minecraft:water[level=0]"));
    }
}
