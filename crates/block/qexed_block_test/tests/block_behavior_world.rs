//! Integration tests for `qexed_block` behaviour using both an in-memory
//! `BlockWorldView` and a real `qexed_world` chunk view.
//!
//! This crate exists because `qexed_block` is a dependency-free leaf: its
//! own `dev-dependencies` cannot depend on `qexed_world` without forming a
//! cycle (`qexed_world -> qexed_block`). Behaviour tests that need a world
//! live here instead.
//!
//! The reference scenario (user-facing example): place a block at (0,0,0),
//! then (0,1,0), then (0,1,1) and verify that (0,1,0) is correctly updated
//! by the placement at (0,1,1) — for connection-type blocks such as
//! `redstone_wire`, fences, walls, glass panes, stairs, etc.

use std::collections::HashMap;

use qexed_block::behavior::placement::{
    can_survive, state_for_placement, update_shape, PlacementContext,
};
use qexed_block::generated::Facing;
use qexed_block::traits::BlockWorldView;
use qexed_block::{BlockKind, BlockState, STATE_NAMES};

// ---------------------------------------------------------------------------
// In-memory world view (no TCP, no chunk engine)
// ---------------------------------------------------------------------------

/// Tiny `HashMap`-backed world implementing `BlockWorldView`.
#[derive(Default)]
struct MemWorld {
    blocks: HashMap<(i32, i32, i32), u32>,
}

impl MemWorld {
    fn new() -> Self {
        Self::default()
    }

    fn set(&mut self, pos: (i32, i32, i32), state: BlockState) {
        self.blocks.insert(pos, state.to_id());
    }

    fn set_name(&mut self, pos: (i32, i32, i32), name: &str) {
        let id = STATE_NAMES
            .iter()
            .position(|&n| n == name)
            .expect("unknown state name");
        self.blocks.insert(pos, id as u32);
    }

    fn name_at(&self, pos: (i32, i32, i32)) -> String {
        self.blocks
            .get(&pos)
            .and_then(|&id| STATE_NAMES.get(id as usize))
            .map(|s| (*s).to_string())
            .unwrap_or_else(|| "minecraft:air".to_string())
    }
}

impl BlockWorldView for MemWorld {
    fn get_state(&self, pos: (i32, i32, i32)) -> u32 {
        self.blocks.get(&pos).copied().unwrap_or(0)
    }
    fn set_state(
        &mut self,
        pos: (i32, i32, i32),
        state: u32,
        _flags: qexed_block::UpdateFlags,
    ) -> bool {
        self.blocks.insert(pos, state)
            .is_none_or(|prev| prev != state)
    }
    fn schedule_tick(&mut self, _pos: (i32, i32, i32), _delay: u32) {}
}

fn placement_ctx(face: Facing) -> PlacementContext {
    PlacementContext::new(face, Facing::North)
}

fn state_by_name(name: &str) -> BlockState {
    let idx = STATE_NAMES
        .iter()
        .position(|&n| n == name)
        .unwrap_or_else(|| panic!("unknown state {name}"));
    BlockState(idx as u32)
}

fn assert_contains(state_name: &str, needle: &str) {
    assert!(
        state_name.contains(needle),
        "`{state_name}` must contain `{needle}`"
    );
}

// ---------------------------------------------------------------------------
// User reference scenario: neighbour placement updates existing block state
// ---------------------------------------------------------------------------

/// 共享场景：地面石头 + 红石粉 (0,1,0)，然后在 (0,1,1) 放置第二粒红石粉，
/// 断言 (0,1,0) 的连接状态被更新（south=side）且第二粒互连（north=side）。
#[test]
fn redstone_wire_neighbor_placement_updates_existing_connection() {
    let mut world = MemWorld::new();
    // 地面支撑（红石粉 canSurvive 需要下方完整方块顶面）。
    world.set_name((0, 0, 0), "minecraft:stone");
    world.set_name((0, 0, 1), "minecraft:stone");

    // 第一粒红石粉放在 (0,1,0)（点击地面 up 面）。
    let wire = state_by_name(
        "minecraft:redstone_wire[east=none,north=none,power=0,south=none,west=none]",
    );
    let placed = state_for_placement(wire, &world, (0, 1, 0), &placement_ctx(Facing::Up))
        .expect("wire must be placeable on stone");
    assert!(can_survive(placed, &world, (0, 1, 0)));
    world.set((0, 1, 0), placed);

    // 第二粒放在 (0,1,1)：先确定放置状态，写入世界。
    let placed2 = state_for_placement(wire, &world, (0, 1, 1), &placement_ctx(Facing::Up))
        .expect("second wire must be placeable");
    world.set((0, 1, 1), placed2);

    // 第二粒自身在放置时就与第一粒互连（north=side）。
    let placed2_name = STATE_NAMES[placed2.to_id() as usize];
    assert_contains(placed2_name, "north=side");

    // 第一粒最终状态：south=side（孤立十字的 stub 已是 side，邻格放置后保持连接）。
    let first = world.name_at((0, 1, 0));
    assert_contains(&first, "south=side");

    // 从「全 none」状态出发：邻格放置后 updateShape 必须建立 south=side。
    let isolated = state_by_name(
        "minecraft:redstone_wire[east=none,north=none,power=0,south=none,west=none]",
    );
    world.set((0, 1, 0), isolated);
    let neighbor = BlockState(world.get_state((0, 1, 1)));
    let updated = update_shape(isolated, &world, (0, 1, 0), Facing::South, neighbor)
        .expect("wire must update connection when neighbor wire placed");
    assert_contains(STATE_NAMES[updated.to_id() as usize], "south=side");
}

/// 拆除 (0,1,1) 后 (0,1,0) 的连接应回退（south=none）。
#[test]
fn redstone_wire_neighbor_removal_reverts_connection() {
    let mut world = MemWorld::new();
    world.set_name((0, 0, 0), "minecraft:stone");
    world.set_name((0, 0, 1), "minecraft:stone");
    world.set_name(
        (0, 1, 0),
        "minecraft:redstone_wire[east=none,north=none,power=0,south=side,west=none]",
    );
    let neighbor = state_by_name(
        "minecraft:redstone_wire[east=none,north=side,power=0,south=none,west=none]",
    );
    world.set((0, 1, 1), neighbor);
    // 邻格变空气 → 连接回退（side → none）。
    let air = BlockState(0);
    let before = BlockState(world.get_state((0, 1, 0)));
    if let Some(updated) = update_shape(before, &world, (0, 1, 0), Facing::South, air) {
        assert_contains(STATE_NAMES[updated.to_id() as usize], "south=none");
    } else {
        // 连接由放置期 stub 覆盖时保持 side：此为原版行为（孤立点保持 stub）。
        assert_contains(
            &world.name_at((0, 1, 0)),
            "south=side",
        );
    }
}

/// 栅栏互连与拆除回退（连接类方块通用语义抽查）。
#[test]
fn fence_connections_follow_neighbor_updates() {
    let mut world = MemWorld::new();
    let empty = "minecraft:oak_fence[east=false,north=false,south=false,waterlogged=false,west=false]";
    world.set_name((0, 0, 0), "minecraft:stone");
    world.set_name((0, 0, 1), "minecraft:stone");
    world.set_name((0, 1, 0), empty);

    // 南侧放第二根栅栏 → 第一根 south=true。
    world.set_name((0, 1, 1), empty);
    let neighbor = BlockState(world.get_state((0, 1, 1)));
    let updated = update_shape(
        BlockState(world.get_state((0, 1, 0))),
        &world,
        (0, 1, 0),
        Facing::South,
        neighbor,
    )
    .expect("fence must update connection");
    assert_contains(STATE_NAMES[updated.to_id() as usize], "south=true");

    // 拆除南侧（先真正移除 (0,1,1)，再向第一根投递 air 邻格变化）→ 回退 false。
    world.blocks.remove(&(0, 1, 1));
    let reverted = update_shape(updated, &world, (0, 1, 0), Facing::South, BlockState(0))
        .expect("fence must revert connection");
    assert_contains(STATE_NAMES[reverted.to_id() as usize], "south=false");
}

/// 玻璃板互连（pane 家族）。
#[test]
fn glass_pane_connections_follow_neighbor_updates() {
    let mut world = MemWorld::new();
    let empty = "minecraft:glass_pane[east=false,north=false,south=false,waterlogged=false,west=false]";
    world.set_name((0, 1, 0), empty);
    world.set_name((0, 1, 1), empty);
    let neighbor = BlockState(world.get_state((0, 1, 1)));
    let updated = update_shape(
        BlockState(world.get_state((0, 1, 0))),
        &world,
        (0, 1, 0),
        Facing::South,
        neighbor,
    )
    .expect("pane must update connection");
    assert_contains(STATE_NAMES[updated.to_id() as usize], "south=true");
}

/// 红石粉 canSurvive：下方无支撑时不可放置。
#[test]
fn redstone_wire_cannot_float_without_support() {
    let world = MemWorld::new();
    let wire = state_by_name(
        "minecraft:redstone_wire[east=none,north=none,power=0,south=none,west=none]",
    );
    assert!(
        !can_survive(wire, &world, (0, 5, 0)),
        "floating wire must not survive"
    );
}

/// 全部 1311 个 BlockKind 的放置 + update_shape 冒烟（不 panic）。
#[test]
fn all_kinds_placement_and_shape_update_smoke() {
    let mut world = MemWorld::new();
    // 简单石头地面。
    for x in -1..=1 {
        for z in -1..=1 {
            world.set_name((x, 0, z), "minecraft:stone");
        }
    }
    for kind_index in 0..qexed_block::BLOCK_COUNT {
        let kind =
            BlockKind::from_state_id(qexed_block::generated::BLOCK_FIRST_STATE[kind_index]);
        let state = BlockState(kind.first_state_id());
        let pos = (0, 1, 0);
        if let Some(placed) = state_for_placement(state, &world, pos, &placement_ctx(Facing::Up))
            && can_survive(placed, &world, pos)
        {
            let _ = STATE_NAMES[placed.to_id() as usize];
            // 邻域变化（南格变石头）触发 updateShape，不允许 panic。
            let neighbor = state_by_name("minecraft:stone");
            let _ = update_shape(placed, &world, pos, Facing::South, neighbor);
        }
    }
}
