//! 26.4.1（协议 779）流体流动回归测试：水平衰减、向下优先/下落 level=8、
//! 寻洞斜坡优先级、实心墙阻挡、源移除消退、无限水、主世界/下界熔岩差异、
//! 队列确定性与悬空流动方块消散。
//!
//! 断言依据 `joined-26.4.1.jar` 字节码：
//! - `FlowingFluid.spread/spreadToSides/getSpread/getSlopeDistance/getNewLiquid`
//!   （向下优先、下落 `getAmount=8`、`getDropOff` 水 1/慢速熔岩 2/fast 熔岩 1、
//!   `getSlopeFindDistance` 水 4/慢速熔岩 2/fast 熔岩 4、`sourceNeighborCount >= 3`
//!   才在下落的同时水平外溢、`canPassThroughWall` 阻挡、无限水 2 邻源 + 实心下方）。
//! - `WaterFluid.getTickDelay=5`；`LavaFluid.getTickDelay` FAST_LAVA 10 / 其余 30
//!   （`isFastLava` 仅下界为 true，`minecraft:the_end` 为慢速）。
//! - 下落方块 legacy level=8（`LiquidBlock.getLegacyLevel`：amount 8 + FALLING）。

use std::sync::Arc;

use qexed_play_world::{PlayWorld, Registry, ReplyFrames};
use qexed_sdk_core::CoreSdk;
use uuid::Uuid;

/// 自定义 void 维度（无地形干扰；自定义维度熔岩按 fast=下界语义）。
const DIM: &str = "qexed:fluid_flow_water";
const Y: i32 = 65;

fn state(r: &Registry, name: &str) -> u32 {
    r.block_state_id(name)
        .unwrap_or_else(|| panic!("missing block state {name}"))
}

fn water_level(r: &Registry, level: u8) -> u32 {
    state(r, &format!("minecraft:water[level={level}]"))
}

fn lava_level(r: &Registry, level: u8) -> u32 {
    state(r, &format!("minecraft:lava[level={level}]"))
}

fn air() -> u32 {
    state(Registry::get(), "minecraft:air")
}

fn stone() -> u32 {
    state(Registry::get(), "minecraft:stone")
}

/// 在 `dimension` 建立净空测试场：先清空测试体，再铺设 y=Y-1 石平台。
/// 平台必须远大于 `getSlopeFindDistance`（水 4 / 下界熔岩 4 / 慢速熔岩 2），
/// 否则平台边缘虚空会被 `getSpread` 判为最近落水洞，改变水平扩散方向
/// （这正是 26.4.1 `FlowingFluid.getSlopeDistance` 的原版行为）。
fn setup_platform(
    world: &PlayWorld,
    r: &Registry,
    dimension: &str,
    x0: i32,
    x1: i32,
    z0: i32,
    z1: i32,
    holes: &[(i32, i32)],
) {
    let stone = stone();
    for x in x0..=x1 {
        for z in z0..=z1 {
            for y in (Y - 4)..=(Y + 3) {
                if world.get_block_in(dimension, x, y, z).is_some() {
                    world.set_block_in(dimension, x, y, z, air());
                }
            }
        }
    }
    for x in x0..=x1 {
        for z in z0..=z1 {
            if holes.contains(&(x, z)) {
                continue;
            }
            world.set_block_in(dimension, x, Y - 1, z, stone);
            let _ = r;
        }
    }
}

/// 大平台范围：水源四周 ≥8 格实心底面，边缘不会进入斜坡搜索半径。
const PLATFORM: (i32, i32, i32, i32) = (-12, 30, -12, 30);

fn big_platform(world: &PlayWorld, r: &Registry, dimension: &str, holes: &[(i32, i32)]) {
    let (x0, x1, z0, z1) = PLATFORM;
    setup_platform(world, r, dimension, x0, x1, z0, z1, holes);
}

fn run_water_ticks(world: &PlayWorld, actor: &Uuid, from: u64, to: u64) -> ReplyFrames {
    let mut frames = ReplyFrames::new();
    for tick in from..=to {
        frames.extend(world.tick_fluids_for(actor, tick));
    }
    frames
}

fn name_at(world: &PlayWorld, r: &Registry, dimension: &str, x: i32, y: i32, z: i32) -> String {
    world
        .get_block_in(dimension, x, y, z)
        .and_then(|id| r.block_state_name(id))
        .unwrap_or("<missing>")
        .to_string()
}

fn assert_state(
    world: &PlayWorld,
    dimension: &str,
    pos: (i32, i32, i32),
    expected: u32,
    context: &str,
) {
    assert_eq!(
        world.get_block_in(dimension, pos.0, pos.1, pos.2),
        Some(expected),
        "{context}: ({},{},{}) 应为 {}",
        pos.0,
        pos.1,
        pos.2,
        Registry::get()
            .block_state_name(expected)
            .unwrap_or("<missing>")
    );
}

fn has_block_update(frames: &ReplyFrames, pos: (i32, i32, i32), id: u32) -> bool {
    frames.iter().any(|(name, payload)| {
        *name == qexed_play_world::codec::PACKET_BLOCK_UPDATE
            && *payload == qexed_play_world::codec::block_update_payload(pos, id)
    })
}

fn new_world(alice: &Uuid, dimension: &str) -> Arc<PlayWorld> {
    let world = PlayWorld::with_view_radius(CoreSdk::default(), 0);
    let _ = world.spawn_frames_for(alice, "Alice");
    let _ = world.switch_dimension_for(alice, dimension);
    world
}

/// 平地上水源向四向水平衰减：level 1..7（水 dropOff=1，5 tick/步），
/// 第 8 格保持空气，且每格下发精确 `block_update`。
#[test]
fn water_flat_ground_levels_1_to_7_with_exact_updates() {
    let alice = Uuid::from_u128(0xF10_001);
    let world = new_world(&alice, DIM);
    let r = Registry::get();
    big_platform(&world, r, DIM, &[]);
    let source = water_level(r, 0);
    world.set_block_in(DIM, 8, Y, 8, source);

    // tick 1..4 队列保留，不推进（水 getTickDelay=5）。
    for tick in 1..=4 {
        assert!(
            world.tick_fluids_for(&alice, tick).is_empty(),
            "tick {tick} 未到水的 5 tick 间隔"
        );
    }
    let frames = world.tick_fluids_for(&alice, 5);
    for (dx, level) in [(1, 1u8), (-1, 1), (0, 1)] {
        let pos = (8 + dx, Y, 8 + if dx == 0 { 1 } else { 0 });
        assert_state(&world, DIM, pos, water_level(r, level), "首步水平扩散");
        assert!(has_block_update(&frames, pos, water_level(r, level)));
    }

    run_water_ticks(&world, &alice, 6, 40);
    for dx in 1..=7 {
        assert_state(
            &world,
            DIM,
            (8 + dx, Y, 8),
            water_level(r, dx as u8),
            "水 dropOff=1",
        );
    }
    assert_state(&world, DIM, (16, Y, 8), air(), "第 8 格无水");
    assert_state(&world, DIM, (0, Y, 8), air(), "西侧第 8 格无水");
}

/// 向下优先：正下方可替换时先形成下落柱（legacy level=8），
/// 且无 3+ 水平源时不同 tick 内同时水平外溢（`sourceNeighborCount >= 3` 才外溢）。
#[test]
fn water_prefers_falling_and_column_has_no_side_spread() {
    let alice = Uuid::from_u128(0xF10_002);
    let world = new_world(&alice, DIM);
    let r = Registry::get();
    // 仅水源正下方无支撑，四周悬空；柱底平台在 (8,60,8)。
    world.set_block_in(DIM, 8, Y, 8, water_level(r, 0));
    world.set_block_in(DIM, 8, 60, 8, stone());

    let frames = world.tick_fluids_for(&alice, 5);
    assert_state(&world, DIM, (8, Y - 1, 8), water_level(r, 8), "下落 level=8");
    assert!(has_block_update(&frames, (8, Y - 1, 8), water_level(r, 8)));
    for pos in [(7, Y, 8), (9, Y, 8), (8, Y, 7), (8, Y, 9)] {
        assert_state(
            &world,
            DIM,
            pos,
            air(),
            "单源下落时不得同 tick 水平外溢",
        );
    }

    // 下落柱逐格延伸到柱底；原版语义：源下方已是下落水后
    // `canBeReplacedWith(DOWN)=false` → 源在顶部向四向水平外溢（getSpread 寻洞
    // slope=0），side 水又因下方为洞转为环绕立柱的下落柱。
    run_water_ticks(&world, &alice, 6, 30);
    for y in 61..=(Y - 1) {
        assert_state(&world, DIM, (8, y, 8), water_level(r, 8), "下落柱 level=8");
    }
    assert_state(&world, DIM, (7, 62, 8), water_level(r, 8), "环绕立柱的下落柱");
    assert_state(&world, DIM, (8, 59, 8), air(), "柱底之下无水");
}

/// 实心墙阻挡（`canPassThroughWall`：整格碰撞方块不可穿过），
/// 墙体本身不被替换、墙后不出现水。
#[test]
fn water_cannot_pass_through_solid_wall() {
    let alice = Uuid::from_u128(0xF10_003);
    let world = new_world(&alice, DIM);
    let r = Registry::get();
    big_platform(&world, r, DIM, &[]);
    // 实心墙横贯整个平台 z 范围，杜绝绕流。
    let (_, _, z0, z1) = PLATFORM;
    for z in z0..=z1 {
        world.set_block_in(DIM, 10, Y, z, stone());
    }
    world.set_block_in(DIM, 8, Y, 8, water_level(r, 0));

    run_water_ticks(&world, &alice, 1, 60);
    assert_state(&world, DIM, (9, Y, 8), water_level(r, 1), "墙前积水");
    assert_state(&world, DIM, (10, Y, 8), stone(), "实心墙不被水替换");
    assert_state(&world, DIM, (11, Y, 8), air(), "墙后无水");
    assert_state(&world, DIM, (12, Y, 8), air(), "墙后两格无水");
}

/// `getSpread` 寻洞优先级：四个方向中仅最近落水洞方向（slope distance 最小）
/// 参与扩散，其余方向保持空气。
#[test]
fn spread_uses_slope_distance_to_prefers_hole_direction() {
    let alice = Uuid::from_u128(0xF10_004);
    let world = new_world(&alice, DIM);
    let r = Registry::get();
    // 平台在东侧 (12, Y-1, 8) 开洞 → 东向 slope distance 最小。
    big_platform(&world, r, DIM, &[(12, 8)]);
    world.set_block_in(DIM, 8, Y, 8, water_level(r, 0));

    world.tick_fluids_for(&alice, 5);
    assert_state(&world, DIM, (9, Y, 8), water_level(r, 1), "东向最近洞优先");
    assert_state(&world, DIM, (7, Y, 8), air(), "西向无洞不扩散");
    assert_state(&world, DIM, (8, Y, 7), air(), "北向无洞不扩散");
    assert_state(&world, DIM, (8, Y, 9), air(), "南向无洞不扩散");
}

/// 源移除后流动水逐周期消散为空气，不残留斜片/孤立流动块；
/// 已消散格不再重复下发 block_update。
#[test]
fn removing_source_decays_flowing_water_to_air() {
    let alice = Uuid::from_u128(0xF10_005);
    let world = new_world(&alice, DIM);
    let r = Registry::get();
    big_platform(&world, r, DIM, &[]);
    world.set_block_in(DIM, 8, Y, 8, water_level(r, 0));
    run_water_ticks(&world, &alice, 1, 40);
    assert_state(&world, DIM, (12, Y, 8), water_level(r, 4), "扩散完成");

    world.set_block_in(DIM, 8, Y, 8, air());
    let decay = run_water_ticks(&world, &alice, 41, 120);
    for x in 4..=16 {
        assert_state(&world, DIM, (x, Y, 8), air(), "源移除后全部消退");
    }
    // 消散后继续 tick：不再产生新的 block_update（无残留重排）。
    let settled = run_water_ticks(&world, &alice, 121, 130);
    assert!(
        settled.iter().all(|(name, _)| *name != qexed_play_world::codec::PACKET_BLOCK_UPDATE),
        "稳定后不应再有 block_update，frames={settled:?}"
    );
    assert!(!decay.is_empty(), "消散过程必须下发 block_update");
}

/// 无限水：两股同高水源夹 1 格空位，首个流体 tick 内直接形成水源
/// （`getNewLiquid` sourceNeighborCount>=2 且下方实心 → getSource）；
/// 移除一侧源后中间源保持（源不衰减），独立流动格消退。
#[test]
fn infinite_water_forms_source_immediately_and_persists() {
    let alice = Uuid::from_u128(0xF10_006);
    let world = new_world(&alice, DIM);
    let r = Registry::get();
    big_platform(&world, r, DIM, &[]);
    world.set_block_in(DIM, 8, Y, 8, water_level(r, 0));
    world.set_block_in(DIM, 10, Y, 8, water_level(r, 0));

    world.tick_fluids_for(&alice, 5);
    assert_state(&world, DIM, (9, Y, 8), water_level(r, 0), "无限水一步成源");

    // 移除一侧源：中间源不衰减（源永久存在），旧源格被剩余源重新以 level=1 回填
    //（原版 `getNewLiquid` 以剩余源重算）。
    world.set_block_in(DIM, 10, Y, 8, air());
    run_water_ticks(&world, &alice, 6, 60);
    assert_state(&world, DIM, (9, Y, 8), water_level(r, 0), "源不因邻源移除而衰减");
    assert_state(&world, DIM, (10, Y, 8), water_level(r, 1), "旧源格被剩余源回填");
}

/// 悬空流动方块（无上游支撑）在其流体 tick 内消散为空气：
/// 水平 level=3 孤立方块与无上游的下落 level=8 均不得残留。
#[test]
fn orphan_flowing_water_without_support_disappears() {
    let alice = Uuid::from_u128(0xF10_007);
    let world = new_world(&alice, DIM);
    let r = Registry::get();
    big_platform(&world, r, DIM, &[]);
    world.set_block_in(DIM, 8, Y, 8, water_level(r, 3));
    world.set_block_in(DIM, 12, Y, 8, water_level(r, 8));

    let frames = world.tick_fluids_for(&alice, 5);
    assert_state(&world, DIM, (8, Y, 8), air(), "无上游流动水消散");
    assert_state(&world, DIM, (12, Y, 8), air(), "无上游下落水消散");
    assert!(has_block_update(&frames, (8, Y, 8), air()));
    assert!(has_block_update(&frames, (12, Y, 8), air()));
}

/// 熔岩维度差异（26.4.1 `LavaFluid` 字节码）：
/// - FAST_LAVA（下界 / 自定义维度默认 fast）：10 tick、dropOff 1、slope 4 →
///   世界级扩散水平 level 1..7，第 8 格空气；
/// - 慢速（主世界/末地）：30 tick、dropOff 2、slope 2、水平最多 3 格（level 2/4/6），
///   经 `FluidKind::{tick_interval,drop_off,slope_find_distance}_for_dimension` 纯函数
///   断言（集成测试无原版维度区块生成器，世界级路径由 fast 场景覆盖，
///   引擎本身与维度无关）。
#[test]
fn lava_dimension_semantics_fast_10t_dropoff1_and_slow_30t_dropoff2() {
    use qexed_play_world::fluid::FluidKind;

    // 维度参数奇偶校验（`LavaFluid.isFastLava` → `getTickDelay/getDropOff/getSlopeFindDistance`）。
    for dim in ["minecraft:the_nether", "qexed:fluid_flow_water"] {
        assert_eq!(FluidKind::Lava.tick_interval_for_dimension(dim), 10, "{dim} fast lava");
        assert_eq!(FluidKind::Lava.drop_off_for_dimension(dim), 1, "{dim} fast lava");
        assert_eq!(
            FluidKind::Lava.slope_find_distance_for_dimension(dim),
            4,
            "{dim} fast lava"
        );
    }
    for dim in ["minecraft:overworld", "minecraft:the_end"] {
        assert_eq!(FluidKind::Lava.tick_interval_for_dimension(dim), 30, "{dim} slow lava");
        assert_eq!(FluidKind::Lava.drop_off_for_dimension(dim), 2, "{dim} slow lava");
        assert_eq!(
            FluidKind::Lava.slope_find_distance_for_dimension(dim),
            2,
            "{dim} slow lava"
        );
        assert_eq!(FluidKind::Lava.max_horizontal_level_for_dimension(dim), 6);
    }
    assert_eq!(FluidKind::Water.tick_interval_for_dimension("minecraft:overworld"), 5);
    assert_eq!(FluidKind::Water.drop_off_for_dimension("minecraft:overworld"), 1);

    // 世界级 fast 熔岩（= 下界语义）：10 tick/步、dropOff 1 → 水平 level 1..7。
    let alice = Uuid::from_u128(0xF10_009);
    let world = new_world(&alice, DIM);
    let r = Registry::get();
    big_platform(&world, r, DIM, &[]);
    world.set_block_in(DIM, 8, Y, 8, lava_level(r, 0));

    for tick in 1..=9 {
        assert!(
            world.tick_fluids_for(&alice, tick).is_empty(),
            "下界熔岩 10 tick 前不应推进（tick={tick}）"
        );
    }
    world.tick_fluids_for(&alice, 10);
    assert_state(&world, DIM, (9, Y, 8), lava_level(r, 1), "下界熔岩 dropOff=1");

    for tick in (20..=80).step_by(10) {
        world.tick_fluids_for(&alice, tick);
    }
    for dx in 1..=7 {
        assert_state(
            &world,
            DIM,
            (8 + dx, Y, 8),
            lava_level(r, dx as u8),
            "下界熔岩水平 7 格",
        );
    }
    assert_state(&world, DIM, (16, Y, 8), air(), "下界熔岩第 8 格空气");
}

/// 队列确定性：两个独立世界执行相同方块变更与相同 tick 序列，最终状态逐格一致；
/// 单次 tick 内同一位置不产生重复 block_update。
#[test]
fn fluid_queue_is_deterministic_and_without_duplicate_updates() {
    let build = |seed_hi: u128| -> (Arc<PlayWorld>, Uuid) {
        let alice = Uuid::from_u128(seed_hi);
        let world = new_world(&alice, DIM);
        let r = Registry::get();
        big_platform(&world, r, DIM, &[]);
        world.set_block_in(DIM, 8, Y, 8, water_level(r, 0));
        world.set_block_in(DIM, 14, Y, 10, water_level(r, 0));
        (world, alice)
    };
    let (world_a, alice_a) = build(0xF10_00A);
    let (world_b, alice_b) = build(0xF10_00B);

    for tick in 1..=60u64 {
        world_a.tick_fluids_for(&alice_a, tick);
        world_b.tick_fluids_for(&alice_b, tick);
    }
    for x in 0..=20 {
        for z in 4..=12 {
            for y in (Y - 4)..=(Y + 3) {
                assert_eq!(
                    world_a.get_block_in(DIM, x, y, z),
                    world_b.get_block_in(DIM, x, y, z),
                    "确定性：({x},{y},{z}) 两世界状态应一致"
                );
            }
        }
    }

    // 同一 tick 内同一位置不重复广播。
    let frames = world_a.tick_fluids_for(&alice_a, 65);
    let mut seen = std::collections::HashSet::new();
    for (name, payload) in &frames {
        assert!(
            seen.insert((*name, payload.clone())),
            "重复帧：{name} {payload:?}"
        );
    }
}

/// 水logged 语义：流动水（非源）不得使可含水方块 waterlogged；
/// 只有源级流体进入才写 `waterlogged=true`（`SimpleWaterloggedBlock.placeLiquid`）。
#[test]
fn only_source_water_waterlogs_slabs() {
    let alice = Uuid::from_u128(0xF10_00C);
    let world = new_world(&alice, DIM);
    let r = Registry::get();
    big_platform(&world, r, DIM, &[]);
    let dry_slab = state(r, "minecraft:oak_slab[type=bottom,waterlogged=false]");
    // 干台阶夹在两股源之间：getNewLiquid 得到源级 → waterlogged=true。
    world.set_block_in(DIM, 8, Y, 8, water_level(r, 0));
    world.set_block_in(DIM, 10, Y, 8, water_level(r, 0));
    world.set_block_in(DIM, 9, Y, 8, dry_slab);
    // 远处独立场景：单个源旁的台阶只得到流动水（非源级），不得 waterlogged。
    world.set_block_in(DIM, 23, Y, 25, water_level(r, 0));
    world.set_block_in(DIM, 24, Y, 25, dry_slab);

    run_water_ticks(&world, &alice, 1, 30);
    assert_eq!(
        name_at(&world, r, DIM, 9, Y, 8),
        "minecraft:oak_slab[type=bottom,waterlogged=true]",
        "两侧源夹持的台阶应被水源 waterlogged"
    );
    assert_eq!(
        name_at(&world, r, DIM, 24, Y, 25),
        "minecraft:oak_slab[type=bottom,waterlogged=false]",
        "流动水不得 waterlogged 台阶"
    );
}
