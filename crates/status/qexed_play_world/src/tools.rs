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

/// 26.4.1 `BlockBehaviour.canBeReplaced` 的常用可替换方块集合：
/// 空气/流体、草/蕨/花/树苗/蘑菇/藤蔓/雪/火/光源等 `replaceable` 属性为 true 的方块
///（台阶由 [`SlabBlock.canBeReplaced`] 的几何条件单独处理）。
pub fn can_be_replaced_clicked(name: &str) -> bool {
    let (base, props) = crate::redstone::parse_state_name(name);
    let short = base.strip_prefix("minecraft:").unwrap_or(base);
    if matches!(
        short,
        "air"
            | "cave_air"
            | "void_air"
            | "water"
            | "lava"
            | "bubble_column"
            | "fire"
            | "soul_fire"
            | "short_grass"
            | "tall_grass"
            | "fern"
            | "large_fern"
            | "dead_bush"
            | "seagrass"
            | "tall_seagrass"
            | "snow"
            | "powder_snow"
            | "light"
            | "structure_void"
            | "moving_piston"
            | "vine"
            | "glow_lichen"
            | "sculk_vein"
            | "hanging_roots"
            | "mangrove_propagule"
            | "sweet_berry_bush"
            | "nether_sprouts"
            | "crimson_roots"
            | "warped_roots"
    ) {
        return true;
    }
    if short.ends_with("_sapling")
        || short.ends_with("_flower")
        || short.ends_with("_tulip")
        || short.ends_with("_mushroom")
        || short.ends_with("_roots")
        || short.ends_with("_fungus")
        || short.ends_with("_vines")
        || short.ends_with("_vines_plant")
        || short.ends_with("_petals")
        || short.ends_with("_coral_fan")
        || short.ends_with("_coral")
    {
        return true;
    }
    // 雪层未满层时可被替换；满层（layers=8）不可替换。
    if short == "snow_layer" {
        return props.get("layers").copied() != Some("8");
    }
    false
}

/// 26.4.1 通用支撑判定（`BlockBehaviour.canSurvive` / 各 `*Block.canSurvive`）：
/// 按方块状态属性（face/facing/half/hanging 等）与材料族统一计算，未知方块默认可放置。
/// `get` 返回坐标处完整方块状态名（不存在时 `None`）。
pub fn can_survive_at<G>(get: &G, pos: (i32, i32, i32), name: &str) -> bool
where
    G: Fn(i32, i32, i32) -> Option<String>,
{
    let (base, props) = crate::redstone::parse_state_name(name);
    let short = base.strip_prefix("minecraft:").unwrap_or(base);
    let facing = props.get("facing").copied();
    let facing_offset = |dir: &str| crate::redstone::facing_offset(dir);
    let sturdy = |p: (i32, i32, i32)| get(p.0, p.1, p.2).is_some_and(|n| is_full_cube_block(&n));
    let below = (pos.0, pos.1 - 1, pos.2);
    let above = (pos.0, pos.1 + 1, pos.2);
    let on = |soil: &[&str], at: (i32, i32, i32)| -> bool {
        get(at.0, at.1, at.2).is_some_and(|n| {
            let s = n.split('[').next().unwrap_or(&n);
            let s = s.strip_prefix("minecraft:").unwrap_or(s);
            soil.contains(&s)
        })
    };

    // 墙挂变体：支撑在 facing 反方向（WallTorchBlock.canSurvive / WallSignBlock 等）。
    // 仅当状态本身是墙挂变体（含 facing 属性的 wall 基名）时按墙挂规则判定。
    let short_is_wall_variant = short.contains("_wall_")
        || matches!(
            short,
            "wall_torch" | "soul_wall_torch" | "copper_wall_torch" | "redstone_wall_torch"
        );
    if short_is_wall_variant {
        return match facing {
            Some(dir) => {
                let (dx, dy, dz) = facing_offset(dir);
                sturdy((pos.0 - dx, pos.1 - dy, pos.2 - dz))
            }
            None => false,
        };
    }
    // 拉杆/按钮：face 決定支撑方向（FaceAttachedHorizontalDirectionalBlock.canSurvive）。
    if base == "minecraft:lever" || base.ends_with("_button") {
        return match (props.get("face").copied(), facing) {
            (Some("floor"), _) => sturdy(below),
            (Some("ceiling"), _) => sturdy(above),
            (Some("wall"), Some(dir)) => {
                let (dx, dy, dz) = facing_offset(dir);
                sturdy((pos.0 - dx, pos.1 - dy, pos.2 - dz))
            }
            _ => true,
        };
    }
    // 绊线钩：facing 反方向支撑（TripWireHookBlock.canSurvive）。
    if base == "minecraft:tripwire_hook" {
        return match facing {
            Some(dir) => {
                let (dx, dy, dz) = facing_offset(dir);
                sturdy((pos.0 - dx, pos.1 - dy, pos.2 - dz))
            }
            None => true,
        };
    }
    // 活板门：26.4.1 `TrapDoorBlock` 未覆写 `canSurvive`，继承 `BlockBehaviour.canSurvive` = true。
    // 侧面/顶部/底部附着由 `TrapDoorBlock.getStateForPlacement` 按点击面与 `half` 决定，
    // 不能用普通地面方块的下方/上方支撑规则拒绝合法活板门。
    if base.ends_with("_trapdoor") {
        return true;
    }
    // 门：下半格需要下方完整固体；上半格需要下方是同类门下半格（DoorBlock.canSurvive）。
    if base.ends_with("_door") {
        return match props.get("half").copied() {
            Some("upper") => get(below.0, below.1, below.2).is_some_and(|n| {
                let (b, p) = crate::redstone::parse_state_name(&n);
                b == base && p.get("half").copied() == Some("lower")
            }),
            _ => sturdy(below),
        };
    }
    // 床：下方完整固体（AbstractBedBlock.canSurvive）。
    if base.ends_with("_bed") {
        return sturdy(below);
    }
    // 梯子：facing 反方向支撑（LadderBlock.canSurvive）。
    if base == "minecraft:ladder" {
        return match facing {
            Some(dir) => {
                let (dx, dy, dz) = facing_offset(dir);
                sturdy((pos.0 - dx, pos.1 - dy, pos.2 - dz))
            }
            None => true,
        };
    }
    // 藤蔓：任一 true 方向有支撑即可（VineBlock.canSurvive 简化）。
    if base == "minecraft:vine" {
        let dirs: [(&str, i32, i32, i32); 5] = [
            ("up", 0, 1, 0),
            ("north", 0, 0, -1),
            ("south", 0, 0, 1),
            ("west", -1, 0, 0),
            ("east", 1, 0, 0),
        ];
        return dirs.iter().any(|(key, dx, dy, dz)| {
            props.get(*key).copied() == Some("true") && sturdy((pos.0 + dx, pos.1 + dy, pos.2 + dz))
        });
    }
    // 灯笼：hanging 由上方支撑，否则由下方支撑（LanternBlock.canSurvive）。
    if short.contains("lantern") {
        return match props.get("hanging").copied() {
            Some("true") => sturdy(above),
            _ => sturdy(below),
        };
    }
    // 红石粉：下方坚固顶面（RedstoneWireBlock.canSurviveOn：isFaceSturdy(UP) 或漏斗；
    // 顶/双层台阶的顶面同样坚固）。
    if base == "minecraft:redstone_wire" {
        return get(below.0, below.1, below.2).is_some_and(|n| {
            let (b, p) = crate::redstone::parse_state_name(&n);
            let short_below = b.strip_prefix("minecraft:").unwrap_or(b);
            is_full_cube_block(b)
                || b == "minecraft:hopper"
                || (short_below.ends_with("_slab")
                    && matches!(p.get("type").copied(), Some("top" | "double")))
        });
    }
    // 铁轨族：下方坚固顶面（BaseRailBlock.canSurvive）。
    if short.ends_with("_rail") {
        return sturdy(below);
    }
    // 压力板/中继器/比较器/雪层/地毯：下方坚固顶面。
    if short.ends_with("_pressure_plate")
        || base == "minecraft:repeater"
        || base == "minecraft:comparator"
        || short == "snow_layer"
        || short.ends_with("_carpet")
    {
        return sturdy(below);
    }
    // 站立火把族：下方支撑（BaseTorchBlock.canSurvive）。
    if short.ends_with("_torch") {
        return sturdy(below);
    }
    // 告示牌/横幅（站立）：下方支撑。
    if (short.ends_with("_sign") && !short.contains("wall"))
        || (short.ends_with("_banner") && !short.contains("wall"))
    {
        return sturdy(below);
    }
    // 仙人掌：下方沙/红沙/仙人掌（CactusBlock.canSurvive 简化，不含邻格碰撞）。
    if short == "cactus" {
        return on(&["sand", "red_sand", "cactus"], below);
    }
    // 甘蔗：下方土壤族或甘蔗（SugarCaneBlock.canSurvive 简化，不含邻格水源检查）。
    if short == "sugar_cane" {
        return on(
            &[
                "sand",
                "red_sand",
                "dirt",
                "grass_block",
                "podzol",
                "coarse_dirt",
                "moss_block",
                "sugar_cane",
            ],
            below,
        );
    }
    // 农作物：必须耕地。
    if matches!(short, "wheat" | "carrots" | "potatoes" | "beetroots" | "torchflower_crop")
        || short == "pitcher_crop"
    {
        return on(&["farmland"], below);
    }
    // 其他植物（花/树苗/草/蕨/蘑菇/枯木等）：土壤族。
    if short.ends_with("_sapling")
        || short.ends_with("_flower")
        || short.ends_with("_tulip")
        || short.ends_with("_mushroom")
        || short.ends_with("_roots")
        || short.ends_with("_fungus")
        || short.ends_with("_sprouts")
        || matches!(short, "short_grass" | "tall_grass" | "fern" | "large_fern" | "dead_bush" | "bush" | "firefly_bush" | "pink_petals" | "wildflowers" | "red_shrub" | "closed_eyeblossom" | "open_eyeblossom" | "torchflower" | "dandelion" | "poppy" | "blue_orchid" | "allium" | "azure_bluet" | "oxeye_daisy" | "cornflower" | "lily_of_the_valley" | "wither_rose" | "sunflower" | "lilac" | "rose_bush" | "peony")
        || short.ends_with("_azalea")
    {
        return on(
            &[
                "dirt",
                "grass_block",
                "podzol",
                "coarse_dirt",
                "mycelium",
                "farmland",
                "moss_block",
                "mud",
                "muddy_mangrove_roots",
                "rooted_dirt",
            ],
            below,
        );
    }
    true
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
    let door_facing = player_facing;
    let hinge = door_hinge_side(pos, player_facing, click_x, click_z, &getter);
    let powered = neighbor_powered(&getter, pos) || neighbor_powered(&getter, (x, y + 1, z));
    let powered_flag = if powered { "true" } else { "false" };
    let lower = crate::redstone::state_id_with_props(
        registry,
        name,
        &[
            ("facing", door_facing),
            ("hinge", hinge),
            ("half", "lower"),
            ("open", powered_flag),
            ("powered", powered_flag),
        ],
    )?;
    let upper = crate::redstone::state_id_with_props(
        registry,
        name,
        &[
            ("facing", door_facing),
            ("hinge", hinge),
            ("half", "upper"),
            ("open", powered_flag),
            ("powered", powered_flag),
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

/// 26.4.1 `BlockPlaceContext` 的协议侧等价快照。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlaceContext {
    /// 点击面（协议 Direction 序号：0=DOWN,1=UP,2=NORTH,3=SOUTH,4=WEST,5=EAST）。
    pub clicked_face: u8,
    /// 相对放置目标格（`getClickedPos()`）的命中坐标，范围近似 0..1。
    pub click_x: f32,
    pub click_y: f32,
    pub click_z: f32,
    pub yaw_degrees: f32,
    pub pitch_degrees: f32,
    /// `BlockPlaceContext.replacingClickedOnBlock()`（点击可替换方块，目标即点击格）。
    pub replacing_clicked_on_block: bool,
    pub sneaking: bool,
    /// 目标格是否为水源（`getClickedFluidState().isSourceOfType(WATER)`）。
    pub water_source: bool,
}

impl PlaceContext {
    pub fn new(clicked_face: u8, yaw_degrees: f32, pitch_degrees: f32) -> Self {
        Self {
            clicked_face: clicked_face.min(5),
            click_x: 0.5,
            click_y: 0.5,
            click_z: 0.5,
            yaw_degrees,
            pitch_degrees,
            replacing_clicked_on_block: false,
            sneaking: false,
            water_source: false,
        }
    }
}

const DIR_DOWN: u8 = 0;
const DIR_UP: u8 = 1;
const DIR_NORTH: u8 = 2;
const DIR_SOUTH: u8 = 3;
const DIR_WEST: u8 = 4;
const DIR_EAST: u8 = 5;

fn dir_offset(dir: u8) -> (i32, i32, i32) {
    match dir {
        DIR_DOWN => (0, -1, 0),
        DIR_UP => (0, 1, 0),
        DIR_NORTH => (0, 0, -1),
        DIR_SOUTH => (0, 0, 1),
        DIR_WEST => (-1, 0, 0),
        _ => (1, 0, 0),
    }
}

fn opposite_dir(dir: u8) -> u8 {
    dir ^ 1
}

fn dir_name(dir: u8) -> &'static str {
    match dir {
        DIR_DOWN => "down",
        DIR_UP => "up",
        DIR_NORTH => "north",
        DIR_SOUTH => "south",
        DIR_WEST => "west",
        _ => "east",
    }
}

fn dir_axis(dir: u8) -> &'static str {
    match dir {
        DIR_DOWN | DIR_UP => "y",
        DIR_NORTH | DIR_SOUTH => "z",
        _ => "x",
    }
}

/// `Direction.orderedByNearest(Entity)` 字节码逐行对齐（按视线与 6 轴点积排序）。
fn ordered_by_nearest(yaw: f32, pitch: f32) -> [u8; 6] {
    let pitch_rad = pitch * 0.017_453_292_f32;
    let yaw_rad = -yaw * 0.017_453_292_f32;
    let sin_pitch = pitch_rad.sin();
    let cos_pitch = pitch_rad.cos();
    let sin_yaw = yaw_rad.sin();
    let cos_yaw = yaw_rad.cos();
    let east = sin_yaw > 0.0;
    let up = sin_pitch < 0.0;
    let south = cos_yaw > 0.0;
    let dx = if east { sin_yaw } else { -sin_yaw };
    let dy = if up { -sin_pitch } else { sin_pitch };
    let dz = if south { cos_yaw } else { -cos_yaw };
    let dx_cos = dx * cos_pitch;
    let dz_cos = dz * cos_pitch;
    let dir_x = if east { DIR_EAST } else { DIR_WEST };
    let dir_y = if up { DIR_UP } else { DIR_DOWN };
    let dir_z = if south { DIR_SOUTH } else { DIR_NORTH };
    let (a, b, c) = if dx > dz {
        if dy > dx_cos {
            (dir_y, dir_x, dir_z)
        } else if dz_cos > dy {
            (dir_x, dir_z, dir_y)
        } else {
            (dir_x, dir_y, dir_z)
        }
    } else if dy > dz_cos {
        (dir_y, dir_z, dir_x)
    } else if dx_cos > dy {
        (dir_z, dir_x, dir_y)
    } else {
        (dir_z, dir_y, dir_x)
    };
    [a, b, c, opposite_dir(c), opposite_dir(b), opposite_dir(a)]
}

/// `BlockPlaceContext.getNearestLookingDirections()`：
/// 非替换点击时把 `clickedFace.getOpposite()` 移到队首。
fn nearest_looking_directions(ctx: &PlaceContext) -> [u8; 6] {
    let mut dirs = ordered_by_nearest(ctx.yaw_degrees, ctx.pitch_degrees);
    if !ctx.replacing_clicked_on_block {
        let front = opposite_dir(ctx.clicked_face);
        if let Some(index) = dirs.iter().position(|&dir| dir == front)
            && index > 0
        {
            dirs.copy_within(0..index, 1);
            dirs[0] = front;
        }
    }
    dirs
}

fn sturdy_at<G>(get: &G, pos: (i32, i32, i32)) -> bool
where
    G: Fn(i32, i32, i32) -> Option<String>,
{
    get(pos.0, pos.1, pos.2).is_some_and(|name| is_full_cube_block(&name))
}

/// 26.4.1 `Level.hasNeighborSignal(pos)`：6 邻域中是否有方块向目标格发射 >0 信号。
/// 红石粉按连接属性决定弱信号方向（`signal_toward`），其余信号源使用状态强信号。
pub fn neighbor_powered<G>(get: &G, pos: (i32, i32, i32)) -> bool
where
    G: Fn(i32, i32, i32) -> Option<String>,
{
    const SOURCE_DIRS: [(u8, i32, i32, i32); 6] = [
        (0, 0, -1, 0),
        (1, 0, 1, 0),
        (2, 0, 0, -1),
        (3, 0, 0, 1),
        (4, -1, 0, 0),
        (5, 1, 0, 0),
    ];
    SOURCE_DIRS.iter().any(|&(dir, dx, dy, dz)| {
        get(pos.0 + dx, pos.1 + dy, pos.2 + dz)
            .is_some_and(|name| crate::redstone::signal_toward(&name, dir) > 0)
    })
}

fn is_wall_block(name: &str) -> bool {
    let short = name.strip_prefix("minecraft:").unwrap_or(name);
    short == "wall" || short.ends_with("_wall")
}

/// `RotationSegment.convertToSegment(float)`（16 段，四舍五入到最近段）。
fn rotation_segment(degrees: f32) -> i32 {
    ((degrees * 16.0 / 360.0 + 0.5).floor() as i32) & 15
}

/// 上下朝向变体（StandingAndWallBlockItem 的墙挂方块）基础名映射。
fn wall_variant_base(base: &str) -> Option<String> {
    let short = base.strip_prefix("minecraft:")?;
    let mapped = match short {
        "torch" => "wall_torch".to_string(),
        "soul_torch" => "soul_wall_torch".to_string(),
        "copper_torch" => "copper_wall_torch".to_string(),
        "redstone_torch" => "redstone_wall_torch".to_string(),
        s if s.ends_with("_hanging_sign") && !s.contains("_wall_") => {
            s.replace("_hanging_sign", "_wall_hanging_sign")
        }
        s if s.ends_with("_sign") && !s.contains("_wall_") => s.replace("_sign", "_wall_sign"),
        s if s.ends_with("_banner") && !s.contains("_wall_") => {
            s.replace("_banner", "_wall_banner")
        }
        s if s.ends_with("_skull") && !s.contains("_wall_") => {
            s.replace("_skull", "_wall_skull")
        }
        s if s.ends_with("_head")
            && !s.contains("_wall_")
            && matches!(
                s,
                "zombie_head" | "player_head" | "creeper_head" | "dragon_head" | "piglin_head"
            ) =>
        {
            s.replace("_head", "_wall_head")
        }
        s if s.ends_with("_coral_fan") && !s.contains("_wall_") => {
            s.replace("_coral_fan", "_coral_wall_fan")
        }
        _ => return None,
    };
    Some(format!("minecraft:{mapped}"))
}

fn wall_variant_state(
    registry: &crate::registry::Registry,
    wall_base: &str,
    facing: &str,
    waterlogged: bool,
) -> Option<u32> {
    let wl = if waterlogged { "true" } else { "false" };
    let changes: Vec<(&str, &str)> = if wall_base.ends_with("_wall_sign")
        || wall_base.ends_with("_wall_hanging_sign")
        || wall_base.ends_with("_coral_wall_fan")
    {
        vec![("facing", facing), ("waterlogged", wl)]
    } else if wall_base.ends_with("redstone_wall_torch") {
        vec![("facing", facing), ("lit", "true")]
    } else {
        vec![("facing", facing)]
    };
    crate::redstone::state_id_with_props_or_insert(registry, wall_base, &changes)
}

fn place_floor_variant<G>(
    registry: &crate::registry::Registry,
    base: &str,
    name: &str,
    props: &std::collections::HashMap<&str, &str>,
    pos: (i32, i32, i32),
    ctx: &PlaceContext,
    get: &G,
) -> Option<u32>
where
    G: Fn(i32, i32, i32) -> Option<String>,
{
    let short = base.strip_prefix("minecraft:").unwrap_or(base);
    let below = (pos.0, pos.1 - 1, pos.2);
    let above = (pos.0, pos.1 + 1, pos.2);
    let wl = if ctx.water_source { "true" } else { "false" };
    if matches!(short, "torch" | "soul_torch" | "copper_torch") {
        if !sturdy_at(get, below) {
            return None;
        }
        return registry.block_state_id(name);
    }
    if short == "redstone_torch" {
        if !sturdy_at(get, below) {
            return None;
        }
        return crate::redstone::state_id_with_props(registry, name, &[("lit", "true")]);
    }
    if short.ends_with("_hanging_sign") {
        if !sturdy_at(get, above) {
            return None;
        }
        let rot = rotation_segment(ctx.yaw_degrees + 180.0).to_string();
        return crate::redstone::state_id_with_props(
            registry,
            name,
            &[("attached", "false"), ("rotation", &rot), ("waterlogged", wl)],
        );
    }
    if short.ends_with("_sign") {
        if !sturdy_at(get, below) {
            return None;
        }
        let rot = rotation_segment(ctx.yaw_degrees + 180.0).to_string();
        return crate::redstone::state_id_with_props(
            registry,
            name,
            &[("rotation", &rot), ("waterlogged", wl)],
        );
    }
    if short.ends_with("_banner") {
        if !sturdy_at(get, below) {
            return None;
        }
        let rot = rotation_segment(ctx.yaw_degrees + 180.0).to_string();
        return crate::redstone::state_id_with_props(registry, name, &[("rotation", &rot)]);
    }
    if short.ends_with("_skull") || short.ends_with("_head") {
        if !sturdy_at(get, below) {
            return None;
        }
        let rot = rotation_segment(ctx.yaw_degrees).to_string();
        let mut changes: Vec<(&str, &str)> = vec![("rotation", &rot)];
        if props.contains_key("powered") {
            changes.push(("powered", "false"));
        }
        return crate::redstone::state_id_with_props(registry, name, &changes);
    }
    if short.ends_with("_coral_fan") {
        if !sturdy_at(get, below) {
            return None;
        }
        return crate::redstone::state_id_with_props(registry, name, &[("waterlogged", wl)]);
    }
    None
}

fn place_standing_and_wall<G>(
    registry: &crate::registry::Registry,
    base: &str,
    name: &str,
    props: &std::collections::HashMap<&str, &str>,
    wall_base: &str,
    pos: (i32, i32, i32),
    ctx: &PlaceContext,
    get: &G,
) -> Option<u32>
where
    G: Fn(i32, i32, i32) -> Option<String>,
{
    for look in nearest_looking_directions(ctx) {
        if look == DIR_UP {
            continue;
        }
        if look == DIR_DOWN {
            if let Some(id) = place_floor_variant(registry, base, name, props, pos, ctx, get) {
                return Some(id);
            }
            continue;
        }
        let facing = dir_name(opposite_dir(look));
        let (ox, oy, oz) = dir_offset(look);
        if sturdy_at(get, (pos.0 + ox, pos.1 + oy, pos.2 + oz))
            && let Some(id) = wall_variant_state(registry, wall_base, facing, ctx.water_source)
        {
            return Some(id);
        }
    }
    None
}

/// 26.4.1 `Block.getStateForPlacement(BlockPlaceContext)` 的逐族实现。
/// `pos` 为即将放置的目标坐标；`get` 返回世界坐标处方块状态名。
/// 返回 `None` 表示原版该上下文拒绝放置（例如火把点击底面且无支撑）。
pub fn oriented_place_state_with_context<G>(
    registry: &crate::registry::Registry,
    base_state_id: u32,
    pos: (i32, i32, i32),
    ctx: &PlaceContext,
    get: G,
) -> Option<u32>
where
    G: Fn(i32, i32, i32) -> Option<String>,
{
    let name = registry.block_state_name(base_state_id)?;
    let (base, props) = crate::redstone::parse_state_name(name);
    let player_facing = crate::redstone::horizontal_facing_from_yaw(ctx.yaw_degrees);
    let player_opposite = crate::redstone::opposite_horizontal_facing(player_facing);
    let wl = if ctx.water_source { "true" } else { "false" };
    let closest = ordered_by_nearest(ctx.yaw_degrees, ctx.pitch_degrees)[0];
    let opposite_closest = dir_name(opposite_dir(closest));
    let short = base.strip_prefix("minecraft:").unwrap_or(base);

    // 26.4.1 火焰/红石火把等 `StandingAndWallBlockItem` 按视线顺序逐向尝试：
    // 落地变体需下方支撑；侧面墙挂变体需点击方向反向支撑；底面本身不会直接禁止放置
    //（仍可落到侧面墙挂或其余候选方向）。
    if let Some(wall_base) = wall_variant_base(base) {
        return place_standing_and_wall(registry, base, name, &props, &wall_base, pos, ctx, &get);
    }

    // 门由 interact.rs::door_place_states 走完整铰链/双格流程；此处保留朝向覆盖。
    if base.ends_with("_door") && props.contains_key("half") {
        let mut changes: Vec<(&str, &str)> = vec![
            ("facing", player_facing),
            ("hinge", "right"),
            ("half", "lower"),
            ("open", "false"),
            ("powered", "false"),
        ];
        changes.retain(|(key, _)| props.contains_key(*key));
        return crate::redstone::state_id_with_props(registry, name, &changes);
    }

    // 拉杆与按钮：FaceAttachedHorizontalDirectionalBlock.getStateForPlacement。
    if base == "minecraft:lever" || base.ends_with("_button") {
        for look in nearest_looking_directions(ctx) {
            let (face, facing, support) = if look == DIR_UP || look == DIR_DOWN {
                let face = if look == DIR_UP { "ceiling" } else { "floor" };
                let support_dir = if look == DIR_UP { DIR_UP } else { DIR_DOWN };
                (face, player_facing, support_dir)
            } else {
                ("wall", dir_name(opposite_dir(look)), look)
            };
            let (sx, sy, sz) = dir_offset(support);
            if !sturdy_at(&get, (pos.0 + sx, pos.1 + sy, pos.2 + sz)) {
                continue;
            }
            let mut changes: Vec<(&str, &str)> = vec![("face", face), ("facing", facing)];
            if props.contains_key("powered") {
                changes.push(("powered", "false"));
            }
            if let Some(id) = crate::redstone::state_id_with_props(registry, name, &changes) {
                return Some(id);
            }
        }
        return None;
    }

    // 活板门：TrapDoorBlock.getStateForPlacement。
    if base.ends_with("_trapdoor") && props.contains_key("half") {
        let horizontal_face = matches!(
            ctx.clicked_face,
            DIR_NORTH | DIR_SOUTH | DIR_WEST | DIR_EAST
        );
        let (facing, half) = if !ctx.replacing_clicked_on_block && horizontal_face {
            (
                dir_name(ctx.clicked_face),
                if ctx.click_y > 0.5 { "top" } else { "bottom" },
            )
        } else {
            (
                player_opposite,
                if ctx.clicked_face == DIR_UP {
                    "bottom"
                } else {
                    "top"
                },
            )
        };
        let mut changes: Vec<(&str, &str)> = vec![("facing", facing), ("half", half)];
        if props.contains_key("open") {
            changes.push(("open", if neighbor_powered(&get, pos) { "true" } else { "false" }));
        }
        if props.contains_key("powered") {
            changes.push(("powered", if neighbor_powered(&get, pos) { "true" } else { "false" }));
        }
        if props.contains_key("waterlogged") {
            changes.push(("waterlogged", wl));
        }
        return crate::redstone::state_id_with_props(registry, name, &changes);
    }

    // 楼梯：StairBlock.getStateForPlacement。
    if base.ends_with("_stairs") && props.contains_key("half") {
        let half = if ctx.clicked_face == DIR_DOWN {
            "top"
        } else if ctx.clicked_face == DIR_UP {
            "bottom"
        } else if ctx.click_y > 0.5 {
            "top"
        } else {
            "bottom"
        };
        let mut changes: Vec<(&str, &str)> =
            vec![("facing", player_facing), ("half", half), ("shape", "straight")];
        if props.contains_key("waterlogged") {
            changes.push(("waterlogged", wl));
        }
        return crate::redstone::state_id_with_props(registry, name, &changes);
    }

    // 台阶：SlabBlock.getStateForPlacement（含同种台阶合并 double）。
    if base.ends_with("_slab") && props.contains_key("type") {
        if let Some(existing) = get(pos.0, pos.1, pos.2) {
            let (existing_base, existing_props) = crate::redstone::parse_state_name(&existing);
            if existing_base == base {
                let mut changes: Vec<(&str, &str)> = vec![("type", "double")];
                if existing_props.contains_key("waterlogged") {
                    changes.push(("waterlogged", "false"));
                }
                if let Some(id) = crate::redstone::state_id_with_props(registry, &existing, &changes)
                {
                    return Some(id);
                }
            }
        }
        let slab_type = if ctx.clicked_face == DIR_DOWN
            || (ctx.clicked_face != DIR_UP && ctx.click_y > 0.5)
        {
            "top"
        } else {
            "bottom"
        };
        let mut changes: Vec<(&str, &str)> = vec![("type", slab_type)];
        if props.contains_key("waterlogged") {
            changes.push(("waterlogged", wl));
        }
        return crate::redstone::state_id_with_props(registry, name, &changes);
    }

    // 床：AbstractBedBlock.getStateForPlacement（脚部，朝向玩家水平方向）。
    if base.ends_with("_bed") && props.contains_key("part") {
        let mut changes: Vec<(&str, &str)> = vec![
            ("facing", player_facing),
            ("part", "foot"),
            ("occupied", "false"),
        ];
        changes.retain(|(key, _)| props.contains_key(*key));
        return crate::redstone::state_id_with_props(registry, name, &changes);
    }

    // 梯子：LadderBlock.getStateForPlacement。
    if base == "minecraft:ladder" {
        if !ctx.replacing_clicked_on_block {
            let (ox, oy, oz) = dir_offset(opposite_dir(ctx.clicked_face));
            if let Some(support) = get(pos.0 + ox, pos.1 + oy, pos.2 + oz) {
                let (support_base, support_props) = crate::redstone::parse_state_name(&support);
                if support_base == base
                    && support_props.get("facing").copied() == Some(dir_name(ctx.clicked_face))
                {
                    return None;
                }
            }
        }
        for look in nearest_looking_directions(ctx) {
            if look == DIR_UP || look == DIR_DOWN {
                continue;
            }
            let (ox, oy, oz) = dir_offset(look);
            if !sturdy_at(&get, (pos.0 + ox, pos.1 + oy, pos.2 + oz)) {
                continue;
            }
            let facing = dir_name(opposite_dir(look));
            let mut changes: Vec<(&str, &str)> = vec![("facing", facing)];
            if props.contains_key("waterlogged") {
                changes.push(("waterlogged", wl));
            }
            if let Some(id) = crate::redstone::state_id_with_props(registry, name, &changes) {
                return Some(id);
            }
        }
        return None;
    }

    // 藤蔓：VineBlock.getStateForPlacement（设置支撑面方向属性）。
    if base == "minecraft:vine" {
        for look in nearest_looking_directions(ctx) {
            if look == DIR_DOWN {
                continue;
            }
            let (ox, oy, oz) = dir_offset(look);
            if !sturdy_at(&get, (pos.0 + ox, pos.1 + oy, pos.2 + oz)) {
                continue;
            }
            let key = match look {
                DIR_UP => "up",
                DIR_NORTH => "north",
                DIR_SOUTH => "south",
                DIR_WEST => "west",
                _ => "east",
            };
            if let Some(id) = crate::redstone::state_id_with_props(registry, name, &[(key, "true")])
            {
                return Some(id);
            }
        }
        return None;
    }

    // 观察者：facing = 最近视线方向（双重 getOpposite）。
    if base == "minecraft:observer" {
        let mut changes: Vec<(&str, &str)> = vec![("facing", dir_name(closest))];
        if props.contains_key("powered") {
            changes.push(("powered", "false"));
        }
        return crate::redstone::state_id_with_props(registry, name, &changes);
    }

    // 活塞/发射器/投掷器/木桶：facing = getNearestLookingDirection().getOpposite()。
    if matches!(
        short,
        "piston" | "sticky_piston" | "dispenser" | "dropper" | "barrel"
    ) {
        let mut changes: Vec<(&str, &str)> = vec![("facing", opposite_closest)];
        if props.contains_key("extended") {
            changes.push(("extended", "false"));
        }
        if props.contains_key("triggered") {
            changes.push(("triggered", "false"));
        }
        if props.contains_key("open") {
            changes.push(("open", "false"));
        }
        return crate::redstone::state_id_with_props(registry, name, &changes);
    }

    // 漏斗：facing = 点击面反方向（Y 轴时固定 down）。
    if base == "minecraft:hopper" {
        let base_dir = opposite_dir(ctx.clicked_face);
        let facing = if base_dir == DIR_UP || base_dir == DIR_DOWN {
            "down"
        } else {
            dir_name(base_dir)
        };
        let mut changes: Vec<(&str, &str)> = vec![("facing", facing)];
        if props.contains_key("enabled") {
            changes.push(("enabled", "true"));
        }
        return crate::redstone::state_id_with_props(registry, name, &changes);
    }

    // 末地烛：默认朝向点击面；若点击反向已有同向末地烛则反向连接。
    if base == "minecraft:end_rod" {
        let clicked_name = dir_name(ctx.clicked_face);
        let (ox, oy, oz) = dir_offset(opposite_dir(ctx.clicked_face));
        let facing = match get(pos.0 + ox, pos.1 + oy, pos.2 + oz) {
            Some(neighbor) => {
                let (nbase, nprops) = crate::redstone::parse_state_name(&neighbor);
                if nbase == base && nprops.get("facing").copied() == Some(clicked_name) {
                    dir_name(opposite_dir(ctx.clicked_face))
                } else {
                    clicked_name
                }
            }
            None => clicked_name,
        };
        return crate::redstone::state_id_with_props(registry, name, &[("facing", facing)]);
    }

    // 潜影盒 / 避雷针 / 铜灯等按点击面朝向。
    if short == "shulker_box"
        || short.ends_with("_shulker_box")
        || short == "lightning_rod"
        || short.ends_with("_lightning_rod")
    {
        let mut changes: Vec<(&str, &str)> = vec![("facing", dir_name(ctx.clicked_face))];
        if props.contains_key("waterlogged") {
            changes.push(("waterlogged", wl));
        }
        if props.contains_key("powered") {
            changes.push(("powered", "false"));
        }
        return crate::redstone::state_id_with_props(registry, name, &changes);
    }

    if base.ends_with("copper_bulb") {
        let mut changes: Vec<(&str, &str)> = Vec::new();
        if props.contains_key("lit") {
            changes.push(("lit", "false"));
        }
        if props.contains_key("powered") {
            changes.push(("powered", "false"));
        }
        if changes.is_empty() {
            return Some(base_state_id);
        }
        return crate::redstone::state_id_with_props(registry, name, &changes);
    }

    // 箱子：ChestBlock.getStateForPlacement（含双箱左右判定）。
    if props.contains_key("type") && base.ends_with("_chest") {
        let mut facing = player_opposite;
        let mut chest_type = "single";
        let clicked_name = dir_name(ctx.clicked_face);
        if matches!(
            ctx.clicked_face,
            DIR_NORTH | DIR_SOUTH | DIR_WEST | DIR_EAST
        ) && ctx.sneaking
        {
            let opp = crate::redstone::opposite_horizontal_facing(clicked_name);
            if let Some(partner_facing) =
                chest_partner_facing(base, &get, pos, opp)
            {
                let partner_axis = if crate::redstone::facing_offset(partner_facing).0 != 0 {
                    "x"
                } else {
                    "z"
                };
                if partner_axis != dir_axis(ctx.clicked_face) {
                    facing = partner_facing;
                    chest_type = if horizontal_counter_clockwise(partner_facing) == opp {
                        "right"
                    } else {
                        "left"
                    };
                }
            }
        }
        if chest_type == "single" && !ctx.sneaking {
            let cw = horizontal_clockwise(facing);
            let ccw = horizontal_counter_clockwise(facing);
            if chest_partner_facing(base, &get, pos, cw) == Some(facing) {
                chest_type = "left";
            } else if chest_partner_facing(base, &get, pos, ccw) == Some(facing) {
                chest_type = "right";
            }
        }
        let mut changes: Vec<(&str, &str)> =
            vec![("facing", facing), ("type", chest_type)];
        if props.contains_key("waterlogged") {
            changes.push(("waterlogged", wl));
        }
        return crate::redstone::state_id_with_props(registry, name, &changes);
    }

    // 熔炉/织布机/切石机/带釉陶瓦/雕刻南瓜/蜂巢/末影箱/营火：朝向玩家反方向。
    if matches!(
        short,
        "furnace"
            | "blast_furnace"
            | "smoker"
            | "loom"
            | "stonecutter"
            | "carved_pumpkin"
            | "jack_o_lantern"
            | "beehive"
            | "bee_nest"
            | "ender_chest"
            | "campfire"
            | "soul_campfire"
    ) || short.ends_with("_glazed_terracotta")
    {
        let facing = if matches!(short, "campfire" | "soul_campfire") {
            player_facing
        } else {
            player_opposite
        };
        let mut changes: Vec<(&str, &str)> = vec![("facing", facing)];
        if props.contains_key("lit") {
            changes.push((
                "lit",
                if matches!(short, "campfire" | "soul_campfire") && !ctx.water_source {
                    "true"
                } else {
                    "false"
                },
            ));
        }
        if props.contains_key("waterlogged") {
            changes.push(("waterlogged", wl));
        }
        if props.contains_key("honey_level") {
            changes.push(("honey_level", "0"));
        }
        if props.contains_key("signal_fire") {
            changes.push(("signal_fire", "false"));
        }
        return crate::redstone::state_id_with_props(registry, name, &changes);
    }

    // 栅栏门：facing = 玩家水平朝向；open/powered 取放置点邻域信号；in_wall 检查左右墙。
    if base.ends_with("_fence_gate") && props.contains_key("facing") {
        let powered = neighbor_powered(&get, pos);
        let (left, right) = match player_facing {
            "north" | "south" => ((-1, 0), (1, 0)),
            _ => ((0, -1), (0, 1)),
        };
        let in_wall = get(pos.0 + left.0, pos.1, pos.2 + left.1)
            .is_some_and(|n| is_wall_block(n.split('[').next().unwrap_or(&n)))
            || get(pos.0 + right.0, pos.1, pos.2 + right.1)
                .is_some_and(|n| is_wall_block(n.split('[').next().unwrap_or(&n)));
        let mut changes: Vec<(&str, &str)> = vec![("facing", player_facing)];
        if props.contains_key("open") {
            changes.push(("open", if powered { "true" } else { "false" }));
        }
        if props.contains_key("powered") {
            changes.push(("powered", if powered { "true" } else { "false" }));
        }
        if props.contains_key("in_wall") {
            changes.push(("in_wall", if in_wall { "true" } else { "false" }));
        }
        return crate::redstone::state_id_with_props(registry, name, &changes);
    }

    // 绊线钩：facing = 最近可附着水平视线反方向（TripWireHookBlock.getStateForPlacement）。
    if base == "minecraft:tripwire_hook" {
        for look in nearest_looking_directions(ctx) {
            if matches!(look, DIR_UP | DIR_DOWN) {
                continue;
            }
            let (ox, oy, oz) = dir_offset(look);
            if !sturdy_at(&get, (pos.0 + ox, pos.1 + oy, pos.2 + oz)) {
                continue;
            }
            let facing = dir_name(opposite_dir(look));
            let mut changes: Vec<(&str, &str)> =
                vec![("facing", facing), ("attached", "false"), ("powered", "false")];
            changes.retain(|(key, _)| props.contains_key(*key));
            if let Some(id) = crate::redstone::state_id_with_props(registry, name, &changes) {
                return Some(id);
            }
        }
        return None;
    }

    // 灯笼：点击顶面/底面决定 hanging。
    if short == "lantern"
        || short == "soul_lantern"
        || short == "copper_lantern"
        || short.ends_with("_copper_lantern")
    {
        for look in nearest_looking_directions(ctx) {
            if look != DIR_UP && look != DIR_DOWN {
                continue;
            }
            let hanging = look == DIR_UP;
            if hanging && !sturdy_at(&get, (pos.0, pos.1 + 1, pos.2)) {
                continue;
            }
            if !hanging && !sturdy_at(&get, (pos.0, pos.1 - 1, pos.2)) {
                continue;
            }
            let mut changes: Vec<(&str, &str)> =
                vec![("hanging", if hanging { "true" } else { "false" })];
            if props.contains_key("waterlogged") {
                changes.push(("waterlogged", wl));
            }
            if let Some(id) = crate::redstone::state_id_with_props(registry, name, &changes) {
                return Some(id);
            }
        }
        return None;
    }

    // 红石灯：RedstoneLampBlock.getStateForPlacement 直接按邻域信号设置 lit。
    if base == "minecraft:redstone_lamp" && props.contains_key("lit") {
        let lit = if neighbor_powered(&get, pos) { "true" } else { "false" };
        return crate::redstone::state_id_with_props(registry, name, &[("lit", lit)]);
    }

    // 中继器/比较器：facing = 玩家水平反方向；重置初始属性。
    if base == "minecraft:repeater" && props.contains_key("facing") {
        let mut changes: Vec<(&str, &str)> = vec![
            ("facing", player_opposite),
            ("delay", "1"),
            ("locked", "false"),
            ("powered", "false"),
        ];
        changes.retain(|(key, _)| props.contains_key(*key));
        return crate::redstone::state_id_with_props(registry, name, &changes);
    }
    if base == "minecraft:comparator" && props.contains_key("facing") {
        let mut changes: Vec<(&str, &str)> = vec![
            ("facing", player_opposite),
            ("mode", "compare"),
            ("powered", "false"),
        ];
        changes.retain(|(key, _)| props.contains_key(*key));
        return crate::redstone::state_id_with_props(registry, name, &changes);
    }

    // 红石粉：getStateForPlacement 直接计算邻域连接状态。
    if base == "minecraft:redstone_wire" {
        return crate::redstone::wire_state_for_placement(
            registry, name, pos.0, pos.1, pos.2, get,
        )
        .or(Some(base_state_id));
    }

    // 铁轨：RailBlock/BaseRailBlock.getStateForPlacement。
    if base == "minecraft:rail"
        || (base.ends_with("_rail") && props.contains_key("shape"))
    {
        let shape = if matches!(player_facing, "east" | "west") {
            "east_west"
        } else {
            "north_south"
        };
        let mut changes: Vec<(&str, &str)> = vec![("shape", shape)];
        if props.contains_key("waterlogged") {
            changes.push(("waterlogged", wl));
        }
        if props.contains_key("powered") {
            changes.push(("powered", "false"));
        }
        return crate::redstone::state_id_with_props(registry, name, &changes);
    }

    // 原木/石英柱/玄武岩/深板岩/锁链/苍白之眼的轴：轴随点击面。
    if props.contains_key("axis") {
        return crate::redstone::state_id_with_props(
            registry,
            name,
            &[("axis", dir_axis(ctx.clicked_face))],
        );
    }

    // 通用朝向回退：墙挂类朝向点击面，其余水平朝向按玩家反方向。
    if props.contains_key("facing") {
        let is_wall = base.contains("_wall_")
            || matches!(
                base,
                "minecraft:wall_torch"
                    | "minecraft:soul_wall_torch"
                    | "minecraft:copper_wall_torch"
                    | "minecraft:redstone_wall_torch"
            );
        let facing = if is_wall {
            dir_name(ctx.clicked_face)
        } else if props.contains_key("facing") && base.ends_with("_sign") {
            dir_name(ctx.clicked_face)
        } else {
            player_opposite
        };
        return crate::redstone::state_id_with_props(registry, name, &[("facing", facing)]);
    }

    Some(base_state_id)
}

fn chest_partner_facing<G>(
    base: &str,
    get: &G,
    pos: (i32, i32, i32),
    dir: &str,
) -> Option<&'static str>
where
    G: Fn(i32, i32, i32) -> Option<String>,
{
    let (dx, _, dz) = crate::redstone::facing_offset(dir);
    let name = get(pos.0 + dx, pos.1, pos.2 + dz)?;
    let (nbase, props) = crate::redstone::parse_state_name(&name);
    if nbase != base || props.get("type").copied() != Some("single") {
        return None;
    }
    match props.get("facing").copied()? {
        "north" => Some("north"),
        "south" => Some("south"),
        "east" => Some("east"),
        "west" => Some("west"),
        _ => None,
    }
}


/// 旧版兼容包装：按点击顶面上下文推断目标状态；无法放置时返回原状态 ID。
/// 原版坐标约定：yaw=0 面向 +Z(south)，90 面向 -X(west)，180 面向 -Z(north)，270 面向 +X(east)。
pub fn oriented_place_state(
    registry: &crate::registry::Registry,
    base_state_id: u32,
    yaw_degrees: f32,
    half_upper: bool,
) -> u32 {
    let mut ctx = PlaceContext::new(if half_upper { DIR_DOWN } else { DIR_UP }, yaw_degrees, 0.0);
    if half_upper {
        ctx.click_y = 0.75;
    }
    oriented_place_state_with_context(registry, base_state_id, (0, 0, 0), &ctx, |_, _, _| {
        Some("minecraft:stone".to_string())
    })
    .unwrap_or(base_state_id)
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

/// 满桶对应的收集产物物品名（26.4.1 `FlowingFluid.getBucket`）。
pub fn bucket_item_for_fluid(kind: FluidKind) -> &'static str {
    match kind {
        FluidKind::Water => "minecraft:water_bucket",
        FluidKind::Lava => "minecraft:lava_bucket",
    }
}

/// 原版 `BucketPickup.getPickupSound` / `Fluids.WATER|LAVA` 注册的 fill 音效。
pub fn bucket_fill_sound(kind: FluidKind) -> &'static str {
    match kind {
        FluidKind::Water => "minecraft:item.bucket.fill",
        FluidKind::Lava => "minecraft:item.bucket.fill_lava",
    }
}

/// 原版 `BucketItem.playEmptySound` 的 empty 音效。
pub fn bucket_empty_sound(kind: FluidKind) -> &'static str {
    match kind {
        FluidKind::Water => "minecraft:item.bucket.empty",
        FluidKind::Lava => "minecraft:item.bucket.empty_lava",
    }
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
    use crate::registry::Registry;

    fn test_ctx(face: u8, yaw: f32, pitch: f32) -> PlaceContext {
        PlaceContext::new(face, yaw, pitch)
    }

    fn name_of(id: u32) -> String {
        Registry::get().block_state_name(id).unwrap().to_string()
    }

    #[test]
    fn oriented_placement_families_match_26_4_1_bytecode() {
        let r = Registry::get();
        let stone = "minecraft:stone".to_string();
        let get = |_x: i32, _y: i32, _z: i32| Some(stone.clone());
        let state = |id: &str| r.block_state_id(id).expect("known state");
        let place = |state_id: u32, ctx: &PlaceContext| {
            oriented_place_state_with_context(r, state_id, (0, 0, 0), ctx, get)
                .map(name_of)
        };

        // 拉杆：点击顶面→floor 且 facing=玩家水平朝向；侧面→wall/facing=点击面；底面→ceiling。
        let lever = state("minecraft:lever[face=wall,facing=north,powered=false]");
        assert_eq!(
            place(lever, &test_ctx(DIR_UP, 0.0, 90.0)).as_deref(),
            Some("minecraft:lever[face=floor,facing=south,powered=false]")
        );
        assert_eq!(
            place(lever, &test_ctx(DIR_DOWN, 0.0, -90.0)).as_deref(),
            Some("minecraft:lever[face=ceiling,facing=south,powered=false]")
        );
        for (face, facing) in [
            (DIR_EAST, "east"),
            (DIR_WEST, "west"),
            (DIR_NORTH, "north"),
            (DIR_SOUTH, "south"),
        ] {
            let expected = format!("minecraft:lever[face=wall,facing={facing},powered=false]");
            assert_eq!(
                place(lever, &test_ctx(face, 180.0, 0.0)).as_deref(),
                Some(expected.as_str()),
                "lever face {face}"
            );
        }
        let oak_button = state("minecraft:oak_button[face=wall,facing=north,powered=false]");
        assert_eq!(
            place(oak_button, &test_ctx(DIR_UP, 0.0, 90.0)).as_deref(),
            Some("minecraft:oak_button[face=floor,facing=south,powered=false]")
        );
        let stone_button = state("minecraft:stone_button[face=wall,facing=north,powered=false]");
        assert_eq!(
            place(stone_button, &test_ctx(DIR_EAST, 0.0, 0.0)).as_deref(),
            Some("minecraft:stone_button[face=wall,facing=east,powered=false]")
        );

        // 火把 / 红石火把：顶面→落地状态；侧面→墙挂变体 facing=点击面；底面→None。
        assert_eq!(
            place(state("minecraft:torch"), &test_ctx(DIR_UP, 0.0, 90.0)).as_deref(),
            Some("minecraft:torch")
        );
        assert_eq!(
            place(state("minecraft:torch"), &test_ctx(DIR_EAST, 0.0, 0.0)).as_deref(),
            Some("minecraft:wall_torch[facing=east]")
        );
        assert_eq!(
            place(
                state("minecraft:redstone_torch[lit=true]"),
                &test_ctx(DIR_UP, 0.0, 90.0)
            )
            .as_deref(),
            Some("minecraft:redstone_torch[lit=true]")
        );
        assert_eq!(
            place(
                state("minecraft:redstone_torch[lit=true]"),
                &test_ctx(DIR_NORTH, 0.0, 0.0)
            )
            .as_deref(),
            Some("minecraft:redstone_wall_torch[facing=north,lit=true]")
        );
        let empty_get = |_x: i32, _y: i32, _z: i32| None;
        assert_eq!(
            oriented_place_state_with_context(
                r,
                state("minecraft:torch"),
                (0, 0, 0),
                &test_ctx(DIR_DOWN, 0.0, -90.0),
                empty_get,
            ),
            None
        );

        // 楼梯：facing=玩家水平朝向，half 随点击面/click_y。
        let stairs = state("minecraft:oak_stairs[facing=north,half=bottom,shape=straight,waterlogged=false]");
        assert_eq!(
            place(stairs, &test_ctx(DIR_UP, 90.0, 90.0)).as_deref(),
            Some("minecraft:oak_stairs[facing=west,half=bottom,shape=straight,waterlogged=false]")
        );
        assert_eq!(
            place(stairs, &test_ctx(DIR_DOWN, 0.0, -90.0)).as_deref(),
            Some("minecraft:oak_stairs[facing=south,half=top,shape=straight,waterlogged=false]")
        );
        let mut side = test_ctx(DIR_EAST, 180.0, 0.0);
        side.click_y = 0.75;
        side.click_x = 0.0;
        assert_eq!(
            place(stairs, &side).as_deref(),
            Some("minecraft:oak_stairs[facing=north,half=top,shape=straight,waterlogged=false]")
        );
        side.click_y = 0.25;
        assert_eq!(
            place(stairs, &side).as_deref(),
            Some("minecraft:oak_stairs[facing=north,half=bottom,shape=straight,waterlogged=false]")
        );

        // 台阶：top/bottom 及同种台阶合并 double。
        let slab = state("minecraft:oak_slab[type=bottom,waterlogged=false]");
        assert_eq!(
            place(slab, &test_ctx(DIR_UP, 0.0, 90.0)).as_deref(),
            Some("minecraft:oak_slab[type=bottom,waterlogged=false]")
        );
        assert_eq!(
            place(slab, &test_ctx(DIR_DOWN, 0.0, -90.0)).as_deref(),
            Some("minecraft:oak_slab[type=top,waterlogged=false]")
        );
        let mut slab_side = test_ctx(DIR_EAST, 0.0, 0.0);
        slab_side.click_y = 0.75;
        assert_eq!(
            place(slab, &slab_side).as_deref(),
            Some("minecraft:oak_slab[type=top,waterlogged=false]")
        );
        let existing_slab = |_x: i32, _y: i32, _z: i32| {
            Some("minecraft:oak_slab[type=bottom,waterlogged=false]".to_string())
        };
        assert_eq!(
            oriented_place_state_with_context(
                r,
                slab,
                (0, 0, 0),
                &test_ctx(DIR_UP, 0.0, 90.0),
                existing_slab,
            )
            .map(name_of)
            .as_deref(),
            Some("minecraft:oak_slab[type=double,waterlogged=false]")
        );

        // 原木：axis 随点击面。
        let log = state("minecraft:oak_log[axis=y]");
        assert_eq!(
            place(log, &test_ctx(DIR_UP, 0.0, 90.0)).as_deref(),
            Some("minecraft:oak_log[axis=y]")
        );
        assert_eq!(
            place(log, &test_ctx(DIR_EAST, 0.0, 0.0)).as_deref(),
            Some("minecraft:oak_log[axis=x]")
        );
        assert_eq!(
            place(log, &test_ctx(DIR_NORTH, 0.0, 0.0)).as_deref(),
            Some("minecraft:oak_log[axis=z]")
        );

        // 活板门：facing/half 按 TrapDoorBlock 字节码。
        let trapdoor = state(
            "minecraft:oak_trapdoor[facing=north,half=bottom,open=false,powered=false,waterlogged=false]",
        );
        assert_eq!(
            place(trapdoor, &test_ctx(DIR_UP, 0.0, 90.0)).as_deref(),
            Some("minecraft:oak_trapdoor[facing=north,half=bottom,open=false,powered=false,waterlogged=false]")
        );
        let mut door_side = test_ctx(DIR_EAST, 0.0, 0.0);
        door_side.click_y = 0.75;
        assert_eq!(
            place(trapdoor, &door_side).as_deref(),
            Some("minecraft:oak_trapdoor[facing=east,half=top,open=false,powered=false,waterlogged=false]")
        );
        door_side.click_y = 0.25;
        assert_eq!(
            place(trapdoor, &door_side).as_deref(),
            Some("minecraft:oak_trapdoor[facing=east,half=bottom,open=false,powered=false,waterlogged=false]")
        );
        assert_eq!(
            place(trapdoor, &test_ctx(DIR_DOWN, 90.0, -90.0)).as_deref(),
            Some("minecraft:oak_trapdoor[facing=east,half=top,open=false,powered=false,waterlogged=false]")
        );

        // 观察者/活塞/发射器/熔炉/箱子/中继器/比较器/铁轨。
        assert_eq!(
            place(
                state("minecraft:observer[facing=south,powered=false]"),
                &test_ctx(DIR_UP, 0.0, 90.0)
            )
            .as_deref(),
            Some("minecraft:observer[facing=down,powered=false]")
        );
        assert_eq!(
            place(
                state("minecraft:piston[extended=false,facing=north]"),
                &test_ctx(DIR_UP, 180.0, 0.0)
            )
            .as_deref(),
            Some("minecraft:piston[extended=false,facing=south]")
        );
        assert_eq!(
            place(
                state("minecraft:furnace[facing=north,lit=false]"),
                &test_ctx(DIR_UP, 180.0, 0.0)
            )
            .as_deref(),
            Some("minecraft:furnace[facing=south,lit=false]")
        );
        assert_eq!(
            place(
                state("minecraft:repeater[delay=1,facing=north,locked=false,powered=false]"),
                &test_ctx(DIR_UP, 180.0, 0.0)
            )
            .as_deref(),
            Some("minecraft:repeater[delay=1,facing=south,locked=false,powered=false]")
        );
        assert_eq!(
            place(
                state("minecraft:comparator[facing=north,mode=compare,powered=false]"),
                &test_ctx(DIR_UP, 90.0, 0.0)
            )
            .as_deref(),
            Some("minecraft:comparator[facing=east,mode=compare,powered=false]")
        );
        assert_eq!(
            place(
                state("minecraft:rail[shape=north_south,waterlogged=false]"),
                &test_ctx(DIR_UP, 90.0, 90.0)
            )
            .as_deref(),
            Some("minecraft:rail[shape=east_west,waterlogged=false]")
        );
    }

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
