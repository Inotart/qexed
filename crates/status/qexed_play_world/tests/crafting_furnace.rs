//! W-G 合成与熔炉集成测试（779 原生语义）。

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use bytes::BytesMut;
use qexed_play_world::codec::{
    PACKET_CONTAINER_SET_CONTENT, SERVERBOUND_CHANGE_GAME_MODE, SERVERBOUND_CONTAINER_CLICK,
    SERVERBOUND_SET_CREATIVE_MODE_SLOT, write_varint,
};
use qexed_play_world::crafting::{
    self, CRAFTING_TABLE_WINDOW_ID, CraftingGrid, can_add_stack,
};
use qexed_play_world::furnace::{self, COOK_TIME_TICKS, FurnaceState};
use qexed_play_world::{
    BlockEntity, CraftingRecipeContext, GameplayHooks, Inventory, ItemStack, PlayWorld, Registry,
};
use qexed_sdk_core::CoreSdk;
use uuid::Uuid;

fn container_click(window: i32, slot: i16, button: u8, input: i32) -> BytesMut {
    let mut body = Vec::new();
    write_varint(&mut body, window);
    write_varint(&mut body, 0);
    body.extend_from_slice(&slot.to_be_bytes());
    body.push(button);
    write_varint(&mut body, input);
    write_varint(&mut body, 0); // changedSlots
    write_varint(&mut body, 0); // carriedItem
    let mut frame = Vec::new();
    write_varint(&mut frame, SERVERBOUND_CONTAINER_CLICK);
    frame.extend_from_slice(&body);
    BytesMut::from(&frame[..])
}

fn frame(packet_id: i32, body: &[u8]) -> BytesMut {
    let mut out = Vec::new();
    write_varint(&mut out, packet_id);
    out.extend_from_slice(body);
    BytesMut::from(&out[..])
}

/// 通过创造模式槽位包清空全部 36 格玩家背包，再切回生存模式。
/// （`spawn_frames_for` 默认给 36 格 `minecraft:stone` ×64，用于直接放置方块。）
fn clear_inventory_via_creative(world: &PlayWorld, uuid: &Uuid) {
    let mut body = Vec::new();
    write_varint(&mut body, 1); // GameMode::Creative
    let _ = world.handle_inbound_for(uuid, &frame(SERVERBOUND_CHANGE_GAME_MODE, &body));
    for slot in 36..=44i16 {
        let mut body = Vec::new();
        body.extend_from_slice(&slot.to_be_bytes());
        write_varint(&mut body, 0); // 空 ItemStack = 清空槽位
        let _ = world.handle_inbound_for(uuid, &frame(SERVERBOUND_SET_CREATIVE_MODE_SLOT, &body));
    }
    let mut body = Vec::new();
    write_varint(&mut body, 0); // GameMode::Survival
    let _ = world.handle_inbound_for(uuid, &frame(SERVERBOUND_CHANGE_GAME_MODE, &body));
}

fn id(registry: &Registry, name: &str) -> u32 {
    registry.item_id(name).unwrap_or_else(|| panic!("missing item {name}"))
}

#[test]
fn shaped_and_shapeless_recipes_match_2x2_and_3x3_grids() {
    let r = Registry::get();
    let planks = id(r, "minecraft:oak_planks");
    let oak_log = id(r, "minecraft:oak_log");
    let cobble = id(r, "minecraft:cobblestone");
    let coal = id(r, "minecraft:coal");
    let stick = id(r, "minecraft:stick");
    let slab = id(r, "minecraft:oak_slab");

    // 2×2：木板 → 工作台；竖排 2 木板 → 木棍×4（支持网格内偏移）
    let mut g2 = CraftingGrid::new(2, 2);
    for slot in &mut g2.slots {
        *slot = ItemStack::new(planks, 1);
    }
    g2.recompute();
    assert_eq!(g2.result.item, id(r, "minecraft:crafting_table"));

    let mut g2_sticks = CraftingGrid::new(2, 2);
    g2_sticks.set_slot(0, ItemStack::new(planks, 1));
    g2_sticks.set_slot(2, ItemStack::new(planks, 1));
    assert_eq!(g2_sticks.result, ItemStack::new(stick, 4));

    // shapeless：原木 → 4 木板，煤 + 木棍 → 4 火把（顺序无关）
    let mut g_log = CraftingGrid::new(2, 2);
    g_log.set_slot(3, ItemStack::new(oak_log, 1));
    assert_eq!(g_log.result, ItemStack::new(planks, 4));
    let mut g_torch = CraftingGrid::new(2, 2);
    g_torch.set_slot(0, ItemStack::new(stick, 1));
    g_torch.set_slot(1, ItemStack::new(coal, 1));
    assert_eq!(g_torch.result, ItemStack::new(id(r, "minecraft:torch"), 4));
    let mut g_bad = CraftingGrid::new(2, 2);
    g_bad.set_slot(0, ItemStack::new(coal, 1));
    g_bad.set_slot(1, ItemStack::new(coal, 1));
    assert!(g_bad.result.is_empty());

    // 3×3：圆环形石炉、圆环木板箱、木板+木台阶桶、木镐
    let mut g3 = CraftingGrid::new(3, 3);
    for i in 0..9 {
        if i != 4 {
            g3.set_slot(i, ItemStack::new(cobble, 1));
        }
    }
    assert_eq!(g3.result, ItemStack::new(id(r, "minecraft:furnace"), 1));

    let mut g_chest = CraftingGrid::new(3, 3);
    for i in 0..9 {
        if i != 4 {
            g_chest.set_slot(i, ItemStack::new(planks, 1));
        }
    }
    assert_eq!(g_chest.result, ItemStack::new(id(r, "minecraft:chest"), 1));

    let mut g_barrel = CraftingGrid::new(3, 3);
    for i in [0, 2, 3, 5, 6, 8] {
        g_barrel.set_slot(i, ItemStack::new(planks, 1));
    }
    for i in [1, 7] {
        g_barrel.set_slot(i, ItemStack::new(slab, 1));
    }
    assert_eq!(g_barrel.result, ItemStack::new(id(r, "minecraft:barrel"), 1));

    let mut g_pick = CraftingGrid::new(3, 3);
    for i in 0..3 {
        g_pick.set_slot(i, ItemStack::new(planks, 1));
    }
    g_pick.set_slot(4, ItemStack::new(stick, 1));
    g_pick.set_slot(7, ItemStack::new(stick, 1));
    assert_eq!(g_pick.result, ItemStack::new(id(r, "minecraft:wooden_pickaxe"), 1));

    // 3×3 配方不会在 2×2 网格里误匹配成熔炉
    assert!(crafting::match_grid(&g3.slots[..4], 2, 2).is_none()
        || crafting::match_grid(&g3.slots[..4], 2, 2).unwrap().output.item != id(r, "minecraft:furnace"));
}

#[test]
fn craft_consumes_grid_once_and_rolls_back_when_inventory_full() {
    let r = Registry::get();
    let planks = id(r, "minecraft:oak_planks");
    let crafting_table = id(r, "minecraft:crafting_table");
    let mut grid = CraftingGrid::new(2, 2);
    for slot in &mut grid.slots {
        *slot = ItemStack::new(planks, 2);
    }
    let mut inv = Inventory::empty();

    assert_eq!(grid.take_result(&mut inv), Some(ItemStack::new(crafting_table, 1)));
    assert_eq!(inv.get(0), ItemStack::new(crafting_table, 1));
    assert!(grid.slots.iter().all(|s| s.count == 1));
    assert_eq!(grid.take_result(&mut inv), Some(ItemStack::new(crafting_table, 1)));
    assert!(grid.slots.iter().all(|s| s.is_empty()));
    assert!(grid.result.is_empty());

    // 背包占满时不得消耗原料（失败回滚）
    let mut full = Inventory::empty();
    for slot in &mut full.slots {
        *slot = ItemStack::new(id(r, "minecraft:stone"), 64);
    }
    assert!(!can_add_stack(&full, &ItemStack::new(crafting_table, 1)));
    for slot in &mut grid.slots {
        *slot = ItemStack::new(planks, 2);
    }
    grid.recompute();
    let before = grid.slots.clone();
    assert_eq!(grid.take_result(&mut full), None);
    assert_eq!(grid.slots, before);
}

#[test]
fn container_click_crafts_in_inventory_grid_and_3x3_table() {
    let world = PlayWorld::with_view_radius(CoreSdk::default(), 0);
    let r = world.registry();
    let alice = Uuid::from_u128(701);
    let _ = world.spawn_frames_for(&alice, "Alice");
    clear_inventory_via_creative(&world, &alice);
    let planks = id(r, "minecraft:oak_planks");
    let cobble = id(r, "minecraft:cobblestone");
    let table_id = id(r, "minecraft:crafting_table");
    let furnace_id = id(r, "minecraft:furnace");

    // 背包 2×2 网格：4 木板 → 工作台
    for i in 0..4 {
        world.set_crafting_grid_slot(&alice, false, i, ItemStack::new(planks, 1));
    }
    assert_eq!(world.crafting_grid(&alice, false).result.item, table_id);
    let frames = world.handle_inbound_for(&alice, &container_click(0, 0, 0, 0));
    assert!(frames.iter().any(|(name, _)| *name == PACKET_CONTAINER_SET_CONTENT));
    let inv = world.session_snapshot(&alice).unwrap().inventory;
    assert!(inv.slots.iter().any(|s| s.item == table_id && s.count == 1));
    assert!(world.crafting_grid(&alice, false).slots.iter().all(ItemStack::is_empty));

    // 3×3 工作台：8 圆石 → 熔炉
    let open = world.open_crafting_table_for(&alice);
    assert!(open.iter().any(|(name, _)| *name == "minecraft:open_screen"));
    for i in 0..9 {
        if i != 4 {
            world.set_crafting_grid_slot(&alice, true, i, ItemStack::new(cobble, 1));
        }
    }
    assert_eq!(world.crafting_grid(&alice, true).result.item, furnace_id);
    let frames = world.handle_inbound_for(&alice, &container_click(CRAFTING_TABLE_WINDOW_ID, 0, 0, 0));
    assert!(frames.iter().any(|(name, _)| *name == PACKET_CONTAINER_SET_CONTENT));
    let inv = world.session_snapshot(&alice).unwrap().inventory;
    assert!(inv.slots.iter().any(|s| s.item == furnace_id && s.count == 1));
    assert!(world.crafting_grid(&alice, true).slots.iter().all(ItemStack::is_empty));

    // 公开 craft API 同样可用：1 原木 → 4 木板（无序配方）
    world.set_crafting_grid_slot(&alice, false, 0, ItemStack::new(id(r, "minecraft:oak_log"), 1));
    assert_eq!(world.craft(&alice, 2, 2), Some(ItemStack::new(planks, 4)));
}

#[test]
fn furnace_ticks_200_ticks_consumes_fuel_and_produces_output() {
    let r = Registry::get();
    let mut state = FurnaceState {
        input: ItemStack::new(id(r, "minecraft:oak_log"), 2),
        fuel: ItemStack::new(id(r, "minecraft:coal"), 1),
        ..FurnaceState::default()
    };
    assert_eq!(state.current_recipe().unwrap().output, "minecraft:charcoal");
    assert_eq!(furnace::fuel_ticks(&state.fuel), 1600);
    for _ in 0..COOK_TIME_TICKS {
        assert!(state.tick());
    }
    assert_eq!(state.input, ItemStack::new(id(r, "minecraft:oak_log"), 1));
    assert!(state.fuel.is_empty());
    assert_eq!(state.output, ItemStack::new(id(r, "minecraft:charcoal"), 1));
    assert_eq!(state.burn_time, 1600 - COOK_TIME_TICKS);
    assert_eq!(state.burn_time_total, 1600);
    assert_eq!(state.cook_time, 0);
    assert_eq!(state.cook_time_total, COOK_TIME_TICKS);

    // 无燃料/不可熔炼输入：不推进
    let mut idle = FurnaceState {
        input: ItemStack::new(id(r, "minecraft:stone"), 1),
        fuel: ItemStack::new(id(r, "minecraft:coal"), 1),
        ..FurnaceState::default()
    };
    for _ in 0..10 {
        assert!(!idle.tick());
    }
    assert_eq!(idle.fuel.count, 1);
    assert_eq!(idle.burn_time, 0);

    // 产物槽满：阻塞时不消耗燃料
    let mut blocked = FurnaceState {
        input: ItemStack::new(id(r, "minecraft:sand"), 1),
        fuel: ItemStack::new(id(r, "minecraft:coal"), 1),
        output: ItemStack::new(id(r, "minecraft:glass"), 64),
        ..FurnaceState::default()
    };
    for _ in 0..10 {
        assert!(!blocked.tick());
    }
    assert_eq!(blocked.fuel.count, 1);
    assert_eq!(blocked.input.count, 1);
}

#[test]
fn gameplay_hooks_intercept_crafting_and_furnace() {
    let world = PlayWorld::with_view_radius(CoreSdk::default(), 0);
    let r = world.registry();
    let alice = Uuid::from_u128(702);
    let _ = world.spawn_frames_for(&alice, "Alice");
    let planks = id(r, "minecraft:oak_planks");
    let ticks = Arc::new(AtomicUsize::new(0));
    let ticks_hook = Arc::clone(&ticks);

    world.install_gameplay_hooks(GameplayHooks {
        crafting_recipe: Some(Arc::new(|_ctx: CraftingRecipeContext| None)),
        craft_item: Some(Arc::new(|_| false)),
        furnace_recipe: Some(Arc::new(move |input| {
            (input.item == id(r, "minecraft:sand"))
                .then(|| (ItemStack::new(id(r, "minecraft:diamond"), 1), 1))
        })),
        furnace_tick: Some(Arc::new(move |_| {
            ticks_hook.fetch_add(1, Ordering::Relaxed);
        })),
    });

    for i in 0..4 {
        world.set_crafting_grid_slot(&alice, false, i, ItemStack::new(planks, 1));
    }
    assert!(world.craft(&alice, 2, 2).is_none());

    let dim = "qexed:craft_hook_lobby";
    let mut furnace = BlockEntity::furnace(1, 64, 1, None);
    let state = FurnaceState {
        input: ItemStack::new(id(r, "minecraft:sand"), 1),
        fuel: ItemStack::new(id(r, "minecraft:coal"), 1),
        ..FurnaceState::default()
    };
    furnace.set_furnace_state(&state, r);
    let _ = world.set_block_entity(dim, furnace);
    assert!(world.tick_furnace_at(dim, 1, 64, 1));
    let out = world.furnace_state_at(dim, 1, 64, 1).unwrap();
    assert_eq!(out.output.item, id(r, "minecraft:diamond"));
    assert!(ticks.load(Ordering::Relaxed) >= 1);
}
