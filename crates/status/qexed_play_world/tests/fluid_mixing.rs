//! 水/熔岩接触混合回归测试（26.4.1 原版 `LiquidBlock.shouldSpreadLiquid` /
//! `LavaFluid.spreadTo(DOWN)` 语义）。
//!
//! 使用自定义 void 维度 + 净空平台，避免依赖地形生成；通过 `tick_fluids_for`
//! 验证方块状态、`block_update` / `level_event(1501)` 帧与后续 tick 稳定性。

use std::sync::Arc;

use qexed_play_world::codec::{
    block_update_payload, level_event_payload, PACKET_BLOCK_UPDATE, PACKET_LEVEL_EVENT,
};
use qexed_play_world::{PlayWorld, Registry, ReplyFrames};
use qexed_sdk_core::CoreSdk;
use uuid::Uuid;

const DIM: &str = "qexed:fluid_mixing_test";
const Y: i32 = 64;

fn setup() -> (Arc<PlayWorld>, Uuid, &'static Registry) {
    let world = PlayWorld::with_view_radius(CoreSdk::default(), 0);
    let alice = Uuid::from_u128(0xF1_0001);
    let _ = world.spawn_frames_for(&alice, "Alice");
    let _ = world.switch_dimension_for(&alice, DIM);
    (world, alice, Registry::get())
}

fn state(r: &Registry, name: &str) -> u32 {
    r.block_state_id(name)
        .unwrap_or_else(|| panic!("missing block state {name}"))
}

fn fill_floor(world: &PlayWorld, r: &Registry, x0: i32, x1: i32, z0: i32, z1: i32) {
    let stone = state(r, "minecraft:stone");
    for x in x0..=x1 {
        for z in z0..=z1 {
            world.set_block_in(DIM, x, Y - 1, z, stone);
        }
    }
}

fn has_block_update(frames: &ReplyFrames, pos: (i32, i32, i32), id: u32) -> bool {
    frames.iter().any(|(name, payload)| {
        *name == PACKET_BLOCK_UPDATE && *payload == block_update_payload(pos, id)
    })
}

fn has_fizz(frames: &ReplyFrames, pos: (i32, i32, i32)) -> bool {
    frames.iter().any(|(name, payload)| {
        *name == PACKET_LEVEL_EVENT
            && *payload == level_event_payload(1501, pos, 0, false)
    })
}

fn block_name(world: &PlayWorld, r: &Registry, x: i32, y: i32, z: i32) -> String {
    world
        .get_block_in(DIM, x, y, z)
        .and_then(|id| r.block_state_name(id))
        .unwrap_or("<missing>")
        .to_string()
}

#[test]
fn water_contacting_lava_source_converts_lava_block_to_obsidian() {
    let (world, alice, r) = setup();
    fill_floor(&world, r, 6, 11, 6, 10);
    let lava0 = state(r, "minecraft:lava[level=0]");
    let water0 = state(r, "minecraft:water[level=0]");
    let obsidian = state(r, "minecraft:obsidian");

    world.set_block_in(DIM, 8, Y, 8, lava0);
    world.set_block_in(DIM, 9, Y, 8, water0);
    // 不等水 5 tick / 熔岩 20 tick 扩散间隔：放置后的下一个流体 tick 即转换。
    let frames = world.tick_fluids_for(&alice, 1);
    assert_eq!(world.get_block_in(DIM, 8, Y, 8), Some(obsidian));
    assert_eq!(world.get_block_in(DIM, 9, Y, 8), Some(water0));
    assert!(has_block_update(&frames, (8, Y, 8), obsidian));
    assert!(has_fizz(&frames, (8, Y, 8)));
    // 转换的是熔岩格本身，不是水格。
    assert!(!has_block_update(&frames, (9, Y, 8), obsidian));

    // 转换后黑曜石参与固体阻挡：后续 tick 不再被水/熔岩覆盖或二次转换。
    let obsidian_id = obsidian;
    let water = water0;
    let lava_source = lava0;
    let cobble = state(r, "minecraft:cobblestone");
    for tick in 2..=80 {
        let later = world.tick_fluids_for(&alice, tick);
        assert!(
            !later.iter().any(|(name, payload)| {
                *name == PACKET_BLOCK_UPDATE
                    && (*payload == block_update_payload((8, Y, 8), water)
                        || *payload == block_update_payload((8, Y, 8), lava_source)
                        || *payload == block_update_payload((8, Y, 8), cobble))
            }),
            "tick {tick} must not overwrite converted obsidian"
        );
    }
    assert_eq!(world.get_block_in(DIM, 8, Y, 8), Some(obsidian_id));
}

#[test]
fn water_above_lava_source_converts_lava_to_obsidian() {
    let (world, alice, r) = setup();
    fill_floor(&world, r, 6, 10, 6, 10);
    let lava0 = state(r, "minecraft:lava[level=0]");
    let water0 = state(r, "minecraft:water[level=0]");
    let obsidian = state(r, "minecraft:obsidian");

    world.set_block_in(DIM, 8, Y, 8, lava0);
    world.set_block_in(DIM, 8, Y + 1, 8, water0);
    let frames = world.tick_fluids_for(&alice, 1);
    assert_eq!(world.get_block_in(DIM, 8, Y, 8), Some(obsidian));
    assert_eq!(world.get_block_in(DIM, 8, Y + 1, 8), Some(water0));
    assert!(has_block_update(&frames, (8, Y, 8), obsidian));
    assert!(has_fizz(&frames, (8, Y, 8)));
}

#[test]
fn water_contacting_flowing_lava_converts_lava_flow_to_cobblestone() {
    let (world, alice, r) = setup();
    fill_floor(&world, r, 6, 11, 6, 10);
    let lava0 = state(r, "minecraft:lava[level=0]");
    let lava1 = state(r, "minecraft:lava[level=1]");
    let water0 = state(r, "minecraft:water[level=0]");
    let cobblestone = state(r, "minecraft:cobblestone");

    // 熔岩流 level=1 由上方熔岩源支撑；水平触碰水源 → 熔岩流变圆石。
    world.set_block_in(DIM, 8, Y + 1, 8, lava0);
    world.set_block_in(DIM, 8, Y, 8, lava1);
    world.set_block_in(DIM, 9, Y, 8, water0);
    let frames = world.tick_fluids_for(&alice, 1);
    assert_eq!(world.get_block_in(DIM, 8, Y, 8), Some(cobblestone));
    assert_eq!(world.get_block_in(DIM, 8, Y + 1, 8), Some(lava0));
    assert_eq!(world.get_block_in(DIM, 9, Y, 8), Some(water0));
    assert!(has_block_update(&frames, (8, Y, 8), cobblestone));
    assert!(has_fizz(&frames, (8, Y, 8)));
    // 水格保持水，不被误替换为圆石。
    assert!(!has_block_update(&frames, (9, Y, 8), cobblestone));

    for tick in 2..=40 {
        world.tick_fluids_for(&alice, tick);
        assert_eq!(world.get_block_in(DIM, 8, Y, 8), Some(cobblestone));
    }
}

#[test]
fn lava_flowing_down_into_water_converts_water_block_to_stone() {
    let (world, alice, r) = setup();
    let stone = state(r, "minecraft:stone");
    // 围住水格，排除水向四周流动的噪声。
    for (x, z) in [(7, 8), (9, 8), (8, 7), (8, 9)] {
        world.set_block_in(DIM, x, Y, z, stone);
    }
    world.set_block_in(DIM, 8, Y - 1, 8, stone);
    let water0 = state(r, "minecraft:water[level=0]");
    let lava0 = state(r, "minecraft:lava[level=0]");
    world.set_block_in(DIM, 8, Y, 8, water0);
    world.set_block_in(DIM, 8, Y + 1, 8, lava0);

    // 原版 `LiquidBlock.POSSIBLE_FLOW_DIRECTIONS` 不检查下方：上方熔岩暂不反应。
    let first = world.tick_fluids_for(&alice, 1);
    assert_eq!(world.get_block_in(DIM, 8, Y, 8), Some(water0));
    assert_eq!(world.get_block_in(DIM, 8, Y + 1, 8), Some(lava0));
    assert!(!has_fizz(&first, (8, Y, 8)));

    // 20 tick 熔岩向下流入水：水方块变石头并 fizz，熔岩不流入该格。
    let frames = world.tick_fluids_for(&alice, 20);
    assert_eq!(world.get_block_in(DIM, 8, Y, 8), Some(stone));
    assert_eq!(world.get_block_in(DIM, 8, Y + 1, 8), Some(lava0));
    assert!(has_block_update(&frames, (8, Y, 8), stone));
    assert!(has_fizz(&frames, (8, Y, 8)));

    // 石头作为固体阻挡，后续 tick 不再被熔岩覆盖。
    for tick in 21..=100 {
        world.tick_fluids_for(&alice, tick);
    }
    assert_eq!(world.get_block_in(DIM, 8, Y, 8), Some(stone));
}

#[test]
fn lava_on_soul_soil_next_to_blue_ice_becomes_basalt() {
    let (world, alice, r) = setup();
    let soul_soil = state(r, "minecraft:soul_soil");
    let soul_sand = state(r, "minecraft:soul_sand");
    let blue_ice = state(r, "minecraft:blue_ice");
    let basalt = state(r, "minecraft:basalt[axis=y]");
    let lava0 = state(r, "minecraft:lava[level=0]");
    let lava1 = state(r, "minecraft:lava[level=1]");

    // (4): 灵魂土 + 熔岩源 + 水平蓝冰 → 玄武岩。
    world.set_block_in(DIM, 4, Y - 1, 4, soul_soil);
    world.set_block_in(DIM, 5, Y, 4, blue_ice);
    world.set_block_in(DIM, 4, Y, 4, lava0);
    // (8): 灵魂土 + 熔岩流 + 水平蓝冰 → 玄武岩。
    world.set_block_in(DIM, 8, Y - 1, 4, soul_soil);
    world.set_block_in(DIM, 9, Y, 4, blue_ice);
    world.set_block_in(DIM, 8, Y + 1, 4, lava0);
    world.set_block_in(DIM, 8, Y, 4, lava1);
    // (12): 灵魂沙不满足 `Blocks.SOUL_SOIL`，不生成玄武岩。
    world.set_block_in(DIM, 12, Y - 1, 4, soul_sand);
    world.set_block_in(DIM, 13, Y, 4, blue_ice);
    world.set_block_in(DIM, 12, Y, 4, lava0);

    let frames = world.tick_fluids_for(&alice, 1);
    assert_eq!(world.get_block_in(DIM, 4, Y, 4), Some(basalt));
    assert_eq!(world.get_block_in(DIM, 8, Y, 4), Some(basalt));
    assert_eq!(world.get_block_in(DIM, 12, Y, 4), Some(lava0));
    assert!(has_block_update(&frames, (4, Y, 4), basalt));
    assert!(has_block_update(&frames, (8, Y, 4), basalt));
    assert!(has_fizz(&frames, (4, Y, 4)));
    assert!(has_fizz(&frames, (8, Y, 4)));
    assert!(!has_block_update(&frames, (12, Y, 4), basalt));
    assert!(!has_fizz(&frames, (12, Y, 4)));
    // 蓝冰与灵魂土本体不变。
    assert_eq!(world.get_block_in(DIM, 5, Y, 4), Some(blue_ice));
    assert_eq!(world.get_block_in(DIM, 9, Y, 4), Some(blue_ice));
    assert_eq!(world.get_block_in(DIM, 4, Y - 1, 4), Some(soul_soil));
    assert_eq!(world.get_block_in(DIM, 8, Y - 1, 4), Some(soul_soil));
}

#[test]
fn separated_water_and_lava_do_not_convert() {
    let (world, alice, r) = setup();
    let stone = state(r, "minecraft:stone");
    let water0 = state(r, "minecraft:water[level=0]");
    let lava0 = state(r, "minecraft:lava[level=0]");

    // 两个各自封闭在石头中的液体格，中间以实心石头分隔。
    for (x, y, z) in [
        (4, Y - 1, 8),
        (3, Y, 8),
        (5, Y, 8),
        (4, Y, 7),
        (4, Y, 9),
        (4, Y + 1, 8),
        (8, Y - 1, 8),
        (7, Y, 8),
        (9, Y, 8),
        (8, Y, 7),
        (8, Y, 9),
        (8, Y + 1, 8),
    ] {
        world.set_block_in(DIM, x, y, z, stone);
    }
    world.set_block_in(DIM, 4, Y, 8, water0);
    world.set_block_in(DIM, 8, Y, 8, lava0);

    let mut frames = ReplyFrames::new();
    for tick in 1..=100 {
        frames.extend(world.tick_fluids_for(&alice, tick));
    }
    assert_eq!(world.get_block_in(DIM, 4, Y, 8), Some(water0));
    assert_eq!(world.get_block_in(DIM, 8, Y, 8), Some(lava0));
    assert_eq!(world.get_block_in(DIM, 5, Y, 8), Some(stone));
    assert!(
        !frames
            .iter()
            .any(|(name, payload)| *name == PACKET_LEVEL_EVENT && payload.len() == 17),
        "separated fluids must not fizz"
    );
    for x in 0..=15 {
        for z in 0..=15 {
            let name = block_name(&world, r, x, Y, z);
            assert!(
                !(name.starts_with("minecraft:obsidian")
                    || name.starts_with("minecraft:cobblestone")
                    || name.starts_with("minecraft:basalt")
                    || name.starts_with("minecraft:brittle_ice")),
                "unexpected conversion block {name} at ({x}, {Y}, {z})"
            );
        }
    }
}

#[test]
fn air_gap_water_and_lava_convert_only_when_flow_bridges_contact() {
    let (world, alice, r) = setup();
    // 平台足够大：水源/间隙四周 ≥8 格内无边缘洞（`getSpread` slope 全部 1000）→
    // 按原版四向均匀扩散，向东桥接接触熔岩。
    fill_floor(&world, r, -8, 16, -6, 14);
    let water0 = state(r, "minecraft:water[level=0]");
    let water1 = state(r, "minecraft:water[level=1]");
    let lava0 = state(r, "minecraft:lava[level=0]");
    let obsidian = state(r, "minecraft:obsidian");
    let air = state(r, "minecraft:air");

    // 中间隔一格空气：未接触不转换。
    world.set_block_in(DIM, 2, Y, 3, water0);
    world.set_block_in(DIM, 4, Y, 3, lava0);
    let tick1 = world.tick_fluids_for(&alice, 1);
    assert_eq!(world.get_block_in(DIM, 2, Y, 3), Some(water0));
    assert_eq!(world.get_block_in(DIM, 4, Y, 3), Some(lava0));
    assert_eq!(world.get_block_in(DIM, 3, Y, 3), Some(air));
    assert!(!has_fizz(&tick1, (4, Y, 3)));

    // tick 5 水流入中间格 (3,Y,3)，与右侧熔岩源接触 → 熔岩源变黑曜石。
    let tick5 = world.tick_fluids_for(&alice, 5);
    assert_eq!(world.get_block_in(DIM, 3, Y, 3), Some(water1));
    assert_eq!(world.get_block_in(DIM, 4, Y, 3), Some(obsidian));
    assert!(has_block_update(&tick5, (4, Y, 3), obsidian));
    assert!(has_fizz(&tick5, (4, Y, 3)));
}

#[test]
fn water_next_to_blue_ice_becomes_brittle_ice() {
    let (world, alice, r) = setup();
    fill_floor(&world, r, 4, 8, 4, 8);
    let water0 = state(r, "minecraft:water[level=0]");
    let blue_ice = state(r, "minecraft:blue_ice");
    let brittle_ice = state(r, "minecraft:brittle_ice[age=0]");

    world.set_block_in(DIM, 6, Y, 6, water0);
    world.set_block_in(DIM, 7, Y, 6, blue_ice);
    let frames = world.tick_fluids_for(&alice, 1);
    assert_eq!(world.get_block_in(DIM, 6, Y, 6), Some(brittle_ice));
    assert_eq!(world.get_block_in(DIM, 7, Y, 6), Some(blue_ice));
    assert!(has_block_update(&frames, (6, Y, 6), brittle_ice));
    assert!(has_fizz(&frames, (6, Y, 6)));
}
