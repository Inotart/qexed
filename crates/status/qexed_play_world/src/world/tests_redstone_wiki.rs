//! 对齐 MC Java Wiki 与官方 26.4.1 客户端的红石回归测试。
//! 覆盖拉杆右键、红石粉四向连接与 15→0 衰减、陷阱箱比较器容器填充度、
//! 比较器 2 tick 延迟与 compare/subtract 模式、以及红石队列有界收敛。

use super::*;
use super::tests_common::*;
use crate::codec::PACKET_SOUND;

fn state(name: &str) -> u32 {
    Registry::get().block_state_id(name).expect("known 26.4.1 state")
}

fn props_at(world: &PlayWorld, x: i32, y: i32, z: i32) -> HashMap<String, String> {
    let id = world.get_block(x, y, z).expect("block");
    let name = Registry::get().block_state_name(id).expect("state name");
    let (_, props) = redstone::parse_state_name(name);
    props.into_iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

fn power_at(world: &PlayWorld, x: i32, y: i32, z: i32) -> u8 {
    props_at(world, x, y, z)
        .get("power")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
}

fn state_name(world: &PlayWorld, x: i32, y: i32, z: i32) -> String {
    let id = world.get_block(x, y, z).expect("block");
    Registry::get().block_state_name(id).unwrap_or("").to_string()
}

fn dirt_stack(count: i32) -> ItemStack {
    let dirt = Registry::get().item_id("minecraft:dirt").expect("dirt item");
    ItemStack {
        item: dirt,
        count,
        ..ItemStack::empty()
    }
}

#[test]
fn wiki_lever_right_click_toggles_powered_and_sends_exact_779_frames() {
    let _guard = TEST_LOCK.lock().unwrap();
    let world = test_world(Menus::default());
    let alice = Uuid::from_u128(1701);
    world.spawn_frames_for(&alice, "Alice");
    let r = Registry::get();

    let lever_off = "minecraft:lever[face=floor,facing=north,powered=false]";
    let lever_on = "minecraft:lever[face=floor,facing=north,powered=true]";
    world.set_block(4, 64, 4, state(lever_off));
    world.set_block(
        5,
        64,
        4,
        state("minecraft:redstone_wire[east=none,north=none,power=0,south=none,west=none]"),
    );

    // Wiki "Lever § Activation"：右键切换 powered 属性，发送 block_update + block_changed_ack。
    let on = world.handle_inbound_for(&alice, &use_item_on(0, (4, 64, 4), 1, 17));
    assert_eq!(
        on.iter()
            .filter(|(name, _)| *name == PACKET_BLOCK_UPDATE)
            .collect::<Vec<_>>(),
        vec![&(PACKET_BLOCK_UPDATE, block_update_payload((4, 64, 4), state(lever_on)))],
    );
    let ack: Vec<_> = on
        .iter()
        .filter(|(name, _)| *name == PACKET_BLOCK_CHANGED_ACK)
        .collect();
    assert_eq!(ack.len(), 1);
    assert_eq!(ack[0].1, block_changed_ack_payload(17));
    assert_eq!(r.block_state_name(world.get_block(4, 64, 4).unwrap()), Some(lever_on));
    assert_eq!(power_at(&world, 5, 64, 4), 15);
    let wire_props = props_at(&world, 5, 64, 4);
    // getConnectionState 角规则：N/S 轴无连接时 E/W 补 side stub（孤立点连成线）。
    assert_eq!(wire_props.get("west").map(String::as_str), Some("side"));
    assert_eq!(wire_props.get("east").map(String::as_str), Some("side"));

    // 再次右键关闭：powered=false，红石粉失电。
    let off = world.handle_inbound_for(&alice, &use_item_on(0, (4, 64, 4), 1, 18));
    assert!(off.contains(&(PACKET_BLOCK_UPDATE, block_update_payload((4, 64, 4), state(lever_off)))));
    assert!(off.contains(&(PACKET_BLOCK_CHANGED_ACK, block_changed_ack_payload(18))));
    assert_eq!(power_at(&world, 5, 64, 4), 0);
}

#[test]
fn wiki_redstone_wire_forms_connected_line_and_attenuates_15_to_0() {
    let _guard = TEST_LOCK.lock().unwrap();
    let world = test_world(Menus::default());
    let alice = Uuid::from_u128(1702);
    world.spawn_frames_for(&alice, "Alice");

    let dot = "minecraft:redstone_wire[east=none,north=none,power=0,south=none,west=none]";
    world.set_block(0, 64, 0, state("minecraft:lever[face=floor,facing=north,powered=false]"));
    for x in 1..=16 {
        world.set_block(x, 64, 0, state(dot));
    }
    world.set_block(17, 64, 0, state("minecraft:redstone_lamp[lit=false]"));
    world.handle_inbound_for(&alice, &use_item_on(0, (0, 64, 0), 1, 1));
    world.on_tick_for(&alice, 1);

    // Wiki "Redstone dust"：每经过一格红石粉 -1；15 级后为 0，四向连接属性须随邻居重算。
    for (i, x) in (1..=16).enumerate() {
        let props = props_at(&world, x, 64, 0);
        assert_eq!(
            props.get("power").map(String::as_str),
            Some((15 - i).to_string().as_str()),
            "x={x} power"
        );
        assert_eq!(props.get("west").map(String::as_str), Some("side"), "x={x} west");
        // 角规则：直线端点 E/W 轴向均有 side stub（孤立点连成线）。
        assert_eq!(props.get("east").map(String::as_str), Some("side"), "x={x} east");
        assert_eq!(props.get("north").map(String::as_str), Some("none"));
        assert_eq!(props.get("south").map(String::as_str), Some("none"));
    }
    // 弱信号：1 格红石粉(power=1)即可点亮相邻红石灯，不再额外 -1。
    world.set_block(17, 64, 0, state("minecraft:redstone_lamp[lit=false]"));
    world.set_block(15, 64, 0, state("minecraft:lever[face=floor,facing=north,powered=false]"));
    world.set_block(16, 64, 0, state(dot));
    world.handle_inbound_for(&alice, &use_item_on(0, (15, 64, 0), 1, 2));
    assert_eq!(power_at(&world, 16, 64, 0), 15);
    assert_eq!(props_at(&world, 17, 64, 0).get("lit").map(String::as_str), Some("true"));
}

#[test]
fn wiki_trapped_chest_comparator_reads_container_fullness_and_2_tick_delay() {
    let _guard = TEST_LOCK.lock().unwrap();
    let world = test_world(Menus::default());
    let alice = Uuid::from_u128(1703);
    world.spawn_frames_for(&alice, "Alice");

    let chest_pos = (4, 64, 4);
    let cmp_pos = (4, 64, 5);
    let front_wire = (4, 64, 6);
    let dot = "minecraft:redstone_wire[east=none,north=none,power=0,south=none,west=none]";
    world.set_block(
        chest_pos.0,
        chest_pos.1,
        chest_pos.2,
        state("minecraft:trapped_chest[facing=south,type=single,waterlogged=false]"),
    );
    // 比较器位于箱子南侧：facing=north 表示输入侧为箱子（北），输出朝南到红石粉。
    world.set_block(
        cmp_pos.0,
        cmp_pos.1,
        cmp_pos.2,
        state("minecraft:comparator[facing=north,mode=compare,powered=false]"),
    );
    world.set_block(front_wire.0, front_wire.1, front_wire.2, state(dot));

    let fill_chest = |world: &PlayWorld, filled_slots: usize| {
        let mut entity = world
            .block_entity(OVERWORLD, chest_pos.0, chest_pos.1, chest_pos.2)
            .expect("trapped chest block entity");
        let mut items = vec![ItemStack::empty(); entity.container_size()];
        for slot in items.iter_mut().take(filled_slots) {
            *slot = dirt_stack(64);
        }
        entity.set_items(&items, world.registry());
        world.set_block_entity(OVERWORLD, entity);
    };

    // 空箱 → 0。
    fill_chest(&world, 0);
    world.on_tick_for(&alice, 1);
    world.on_tick_for(&alice, 2);
    assert_eq!(power_at(&world, front_wire.0, front_wire.1, front_wire.2), 0);

    // 27 格中 14 个满栈：floor(1 + 14/27 * 14) = 8；比较器固定 2 tick 延迟。
    fill_chest(&world, 14);
    world.on_tick_for(&alice, 3);
    assert_eq!(
        props_at(&world, cmp_pos.0, cmp_pos.1, cmp_pos.2)
            .get("powered")
            .map(String::as_str),
        Some("false"),
        "2-tick delay not yet elapsed"
    );
    assert_eq!(power_at(&world, front_wire.0, front_wire.1, front_wire.2), 0);
    world.on_tick_for(&alice, 4);
    world.on_tick_for(&alice, 5);
    assert_eq!(
        props_at(&world, cmp_pos.0, cmp_pos.1, cmp_pos.2)
            .get("powered")
            .map(String::as_str),
        Some("true")
    );
    assert_eq!(
        power_at(&world, front_wire.0, front_wire.1, front_wire.2),
        8,
        "analog container signal 8"
    );

    // 满箱（27 满栈）→ 15；B8：非零强度间的变化同样经 2 游戏刻输出缓存延迟
    // （26.4.1 `ComparatorBlock.checkTickOnNeighbor` 比较 `calculateOutputSignal()`
    // 与 `ComparatorBlockEntity.outputSignal`，不同即 `scheduleTick(..., getDelay()=2)`）。
    fill_chest(&world, 27);
    world.on_tick_for(&alice, 6);
    assert_eq!(
        power_at(&world, front_wire.0, front_wire.1, front_wire.2),
        8,
        "8→15 模拟强度变化在 2 tick 内不得提前生效"
    );
    world.on_tick_for(&alice, 7);
    assert_eq!(power_at(&world, front_wire.0, front_wire.1, front_wire.2), 15);
    fill_chest(&world, 0);
    world.on_tick_for(&alice, 8);
    assert_eq!(
        power_at(&world, front_wire.0, front_wire.1, front_wire.2),
        15,
        "15→0 模拟强度变化同样须延迟 2 游戏刻"
    );
    world.on_tick_for(&alice, 9);
    assert_eq!(power_at(&world, front_wire.0, front_wire.1, front_wire.2), 0);
}

#[test]
fn wiki_comparator_mode_toggle_and_subtract_rule() {
    let _guard = TEST_LOCK.lock().unwrap();
    let world = test_world(Menus::default());
    let alice = Uuid::from_u128(1704);
    world.spawn_frames_for(&alice, "Alice");

    let chest = (4, 64, 4);
    let cmp = (4, 64, 5);
    let wire = (4, 64, 6);
    let dot = "minecraft:redstone_wire[east=none,north=none,power=0,south=none,west=none]";
    world.set_block(
        chest.0,
        chest.1,
        chest.2,
        state("minecraft:trapped_chest[facing=south,type=single,waterlogged=false]"),
    );
    // 14 满栈 → 后沿信号 8
    let mut entity = world.block_entity(OVERWORLD, chest.0, chest.1, chest.2).unwrap();
    let mut items = vec![ItemStack::empty(); entity.container_size()];
    for slot in items.iter_mut().take(14) {
        *slot = dirt_stack(64);
    }
    entity.set_items(&items, world.registry());
    world.set_block_entity(OVERWORLD, entity);
    world.set_block(
        cmp.0,
        cmp.1,
        cmp.2,
        state("minecraft:comparator[facing=north,mode=compare,powered=false]"),
    );
    world.set_block(wire.0, wire.1, wire.2, state(dot));
    // 右侧模拟信号 3（daylight_detector）：compare 模式输出 8（8 >= 3）。
    world.set_block(
        cmp.0 + 1,
        cmp.1,
        cmp.2,
        state("minecraft:daylight_detector[inverted=false,power=3]"),
    );
    world.on_tick_for(&alice, 1);
    world.on_tick_for(&alice, 2);
    world.on_tick_for(&alice, 3);
    assert_eq!(power_at(&world, wire.0, wire.1, wire.2), 8);

    // 右键比较器切换到 subtract 模式：max(8 - 3, 0) = 5。
    let toggled = world.handle_inbound_for(&alice, &use_item_on(0, cmp, 1, 9));
    assert!(toggled.contains(&(
        PACKET_BLOCK_UPDATE,
        block_update_payload(
            cmp,
            state("minecraft:comparator[facing=north,mode=subtract,powered=true]")
        )
    )));
    world.on_tick_for(&alice, 4);
    assert_eq!(
        power_at(&world, wire.0, wire.1, wire.2),
        8,
        "8→5 模拟强度变化须延迟 2 游戏刻"
    );
    world.on_tick_for(&alice, 5);
    assert_eq!(power_at(&world, wire.0, wire.1, wire.2), 5);

    // 右侧信号提高到 10：subtract 模式 max(8 - 10, 0) = 0。
    // B8：8→5、5→0 两次数值变化均须延迟 2 游戏刻（原断言在 1 tick 后立即读到新值，
    // 与 26.4.1 ComparatorBlockEntity.outputSignal 缓存语义冲突，故改为逐 tick 验证延迟）。
    world.set_block(
        cmp.0 + 1,
        cmp.1,
        cmp.2,
        state("minecraft:daylight_detector[inverted=false,power=10]"),
    );
    world.on_tick_for(&alice, 5);
    assert_eq!(
        power_at(&world, wire.0, wire.1, wire.2),
        5,
        "5→0 在 2 tick 内不得提前生效"
    );
    world.on_tick_for(&alice, 6);
    assert_eq!(power_at(&world, wire.0, wire.1, wire.2), 5);
    world.on_tick_for(&alice, 7);
    assert_eq!(power_at(&world, wire.0, wire.1, wire.2), 0);
}

#[test]
fn wiki_redstone_queue_bounded_per_tick_and_converges_without_deadlock() {
    let _guard = TEST_LOCK.lock().unwrap();
    let world = test_world(Menus::default());
    let alice = Uuid::from_u128(1705);
    world.spawn_frames_for(&alice, "Alice");

    let dot = "minecraft:redstone_wire[east=none,north=none,power=0,south=none,west=none]";
    // 20 行 × 16 格 = 320 格孤立红石粉（队列条目 >> 256），收敛后应四向连成线且 power=0。
    for z in 0..20 {
        for x in 0..16 {
            world.set_block(x, 64, z, state(dot));
        }
    }
    // 人为灌入 > 4096 个排队坐标，验证单 tick 处理上限与有界收敛（无死锁/无无限重入）。
    for z in 0..20 {
        for x in 0..16 {
            world.enqueue_redstone(OVERWORLD, x, 64, z);
        }
    }
    let len_before = world.redstone_queue.lock().unwrap().len();
    assert!(len_before > redstone::MAX_REDSTONE_UPDATES_PER_TICK);
    let first = world.tick_redstone_for(&alice, 1);
    let first_processed = len_before - world.redstone_queue.lock().unwrap().len();
    assert!(first_processed <= redstone::MAX_REDSTONE_UPDATES_PER_TICK);
    assert!(first_processed > 0);
    assert!(frame_count(&first, PACKET_BLOCK_UPDATE) <= first_processed);

    for tick in 2..=25 {
        world.tick_redstone_for(&alice, tick);
    }
    assert_eq!(world.redstone_queue.lock().unwrap().len(), 0, "queue drained");
    // 收敛后：每行第 0..=15 格 power=0，且相邻红石粉连接属性为 side，端点外侧为 none。
    for z in 0..20 {
        for x in 0..16 {
            let props = props_at(&world, x, 64, z);
            assert_eq!(props.get("power").map(String::as_str), Some("0"));
            assert_eq!(
                props.get("west").map(String::as_str),
                Some(if x == 0 { "none" } else { "side" }),
                "x={x} z={z} west"
            );
            assert_eq!(
                props.get("east").map(String::as_str),
                Some(if x == 15 { "none" } else { "side" }),
                "x={x} z={z} east"
            );
        }
    }
    let settled = world.tick_redstone_for(&alice, 26);
    assert_eq!(frame_count(&settled, PACKET_BLOCK_UPDATE), 0, "queue converged");
}

// ============================================================================
// P1/P2 元件语义回归（26.4.1 joined jar 字节码 / MC Wiki 依据，自造 779 帧断言，无 TCP）
// ============================================================================

use std::sync::Arc as StdArc;

fn add_entity_type(payload: &[u8]) -> Option<i32> {
    let mut idx = 0;
    read_varint(payload, &mut idx)?;
    if payload.len() < idx + 16 {
        return None;
    }
    idx += 16;
    read_varint(payload, &mut idx)
}

fn frames_have_level_event(frames: &ReplyFrames, event_type: i32) -> bool {
    frames.iter().any(|(name, payload)| {
        *name == PACKET_LEVEL_EVENT
            && payload.len() >= 4
            && i32::from_be_bytes([payload[0], payload[1], payload[2], payload[3]]) == event_type
    })
}

fn frames_have_sound(frames: &ReplyFrames, name_prefix: &str) -> bool {
    frames.iter().any(|(name, payload)| {
        *name == PACKET_SOUND
            && String::from_utf8_lossy(payload).contains(name_prefix)
    })
}

fn dispenser_with_item(
    world: &Arc<PlayWorld>,
    pos: (i32, i32, i32),
    item: &str,
    is_dropper: bool,
) {
    let mut map = HashMap::new();
    map.insert(
        "id".to_string(),
        qexed_nbt::Tag::String(StdArc::from(if is_dropper {
            "minecraft:dropper"
        } else {
            "minecraft:dispenser"
        })),
    );
    map.insert("x".to_string(), qexed_nbt::Tag::Int(pos.0));
    map.insert("y".to_string(), qexed_nbt::Tag::Int(pos.1));
    map.insert("z".to_string(), qexed_nbt::Tag::Int(pos.2));
    map.insert("container_size".to_string(), qexed_nbt::Tag::Int(9));
    let mut entity = crate::block_entities::BlockEntity {
        x: pos.0,
        y: pos.1,
        z: pos.2,
        id: if is_dropper {
            "minecraft:dropper"
        } else {
            "minecraft:dispenser"
        },
        entity_type: if is_dropper { 6 } else { 5 },
        nbt: qexed_nbt::Tag::Compound(StdArc::new(map)),
    };
    let stack = ItemStack {
        item: Registry::get().item_id(item).expect("known 779 item"),
        count: 1,
        name: item.to_string(),
        ..ItemStack::empty()
    };
    entity.set_items(&[stack], Registry::get());
    world.set_block_entity(OVERWORLD, entity);
}

#[test]
fn wiki_s1_piston_extends_moves_blocks_and_contracts() {
    let _guard = TEST_LOCK.lock().unwrap();
    let world = test_world(Menus::default());
    let alice = Uuid::from_u128(1710);
    world.spawn_frames_for(&alice, "Alice");

    let piston = "minecraft:piston[extended=false,facing=east]";
    let extended = "minecraft:piston[extended=true,facing=east]";
    world.set_block(4, 64, 5, state("minecraft:lever[face=floor,facing=east,powered=true]"));
    world.set_block(5, 64, 5, state(piston));
    world.set_block(6, 64, 5, state("minecraft:stone"));

    // 26.4.1 `PistonBaseBlock.checkIfExtend` / `triggerEvent`：通电伸出，推动前方石头一格，
    // 活塞头放到 (6,64,5)，发出 `block.piston.extend` 音效。
    // 拉杆/活塞下方先放置承重石块，避免邻域支撑失效检查把悬空拉杆移除。
    world.set_block(4, 63, 5, state("minecraft:stone"));
    world.set_block(5, 63, 5, state("minecraft:stone"));
    world.set_block(6, 63, 5, state("minecraft:stone"));
    world.set_block(7, 63, 5, state("minecraft:stone"));
    let f1 = world.tick_redstone_for(&alice, 1);
    assert_eq!(
        props_at(&world, 5, 64, 5).get("extended").map(String::as_str),
        Some("true")
    );
    assert_eq!(state_name(&world, 6, 64, 5), "minecraft:piston_head[facing=east,short=false,type=normal]");
    assert_eq!(state_name(&world, 7, 64, 5), "minecraft:stone");
    assert!(frames_have_sound(&f1, "minecraft:block.piston.extend"));
    assert_eq!(world.registry().block_state_id(extended), Some(world.get_block(5, 64, 5).unwrap()));

    // 断电缩回：非粘性活塞仅移除活塞头，前方石头留在 (7,64,5)。
    world.set_block(4, 64, 5, state("minecraft:lever[face=floor,facing=east,powered=false]"));
    let f2 = world.tick_redstone_for(&alice, 2);
    assert_eq!(props_at(&world, 5, 64, 5).get("extended").map(String::as_str), Some("false"));
    assert_eq!(state_name(&world, 6, 64, 5), "minecraft:air");
    assert_eq!(state_name(&world, 7, 64, 5), "minecraft:stone");
    assert!(frames_have_sound(&f2, "minecraft:block.piston.contract"));
}

#[test]
fn wiki_s1_piston_unpushable_limit_and_sticky_pull() {
    let _guard = TEST_LOCK.lock().unwrap();
    let world = test_world(Menus::default());
    let alice = Uuid::from_u128(1711);
    world.spawn_frames_for(&alice, "Alice");

    // 基岩/黑曜石/带方块实体箱子不可推动。
    for (x, z) in [(4, 5), (5, 5), (6, 5), (4, 8), (5, 8), (4, 11), (5, 11), (6, 11), (7, 11)] {
        world.set_block(x, 63, z, state("minecraft:stone"));
    }
    world.set_block(4, 64, 5, state("minecraft:lever[face=floor,facing=east,powered=true]"));
    world.set_block(5, 64, 5, state("minecraft:piston[extended=false,facing=east]"));
    world.set_block(6, 64, 5, state("minecraft:obsidian"));
    world.tick_redstone_for(&alice, 1);
    assert_eq!(props_at(&world, 5, 64, 5).get("extended").map(String::as_str), Some("false"));
    assert_eq!(state_name(&world, 6, 64, 5), "minecraft:obsidian");

    world.set_block(6, 64, 5, state("minecraft:chest[facing=north,type=single,waterlogged=false]"));
    world.tick_redstone_for(&alice, 2);
    assert_eq!(props_at(&world, 5, 64, 5).get("extended").map(String::as_str), Some("false"));
    assert!(state_name(&world, 6, 64, 5).starts_with("minecraft:chest"));

    // 13 格石头超过 12 格上限（`PistonStructureResolver` bipush 12）。
    for x in 6..=18 {
        world.set_block(x, 64, 8, state("minecraft:stone"));
    }
    world.set_block(4, 64, 8, state("minecraft:lever[face=floor,facing=east,powered=true]"));
    world.set_block(5, 64, 8, state("minecraft:piston[extended=false,facing=east]"));
    world.tick_redstone_for(&alice, 3);
    assert_eq!(props_at(&world, 5, 64, 8).get("extended").map(String::as_str), Some("false"));
    assert_eq!(state_name(&world, 6, 64, 8), "minecraft:stone");

    // 粘性活塞缩回拉回前方可推方块。
    world.set_block(4, 64, 11, state("minecraft:lever[face=floor,facing=east,powered=true]"));
    world.set_block(5, 64, 11, state("minecraft:sticky_piston[extended=false,facing=east]"));
    world.set_block(6, 64, 11, state("minecraft:stone"));
    world.tick_redstone_for(&alice, 4);
    assert_eq!(state_name(&world, 7, 64, 11), "minecraft:stone");
    world.set_block(4, 64, 11, state("minecraft:lever[face=floor,facing=east,powered=false]"));
    world.tick_redstone_for(&alice, 5);
    assert_eq!(props_at(&world, 5, 64, 11).get("extended").map(String::as_str), Some("false"));
    assert_eq!(state_name(&world, 6, 64, 11), "minecraft:stone", "sticky piston pulls block back");
    assert_eq!(state_name(&world, 7, 64, 11), "minecraft:air");
}

#[test]
fn wiki_s2_observer_two_tick_edge_pulse() {
    let _guard = TEST_LOCK.lock().unwrap();
    let world = test_world(Menus::default());
    let alice = Uuid::from_u128(1712);
    world.spawn_frames_for(&alice, "Alice");

    // facing=west：侦测面在 (4,64,5)，输出信号朝东到 (6,64,5)（ObserverBlock.getSignal）。
    world.set_block(4, 64, 5, state("minecraft:stone"));
    world.set_block(5, 64, 5, state("minecraft:observer[facing=west,powered=false]"));
    world.set_block(6, 64, 5, state(dot_wire()));
    // 首次评估只建立输入面快照，不产生脉冲。
    world.tick_redstone_for(&alice, 1);
    assert_eq!(props_at(&world, 5, 64, 5).get("powered").map(String::as_str), Some("false"));

    // 侦测面邻格状态改变 → 2 游戏刻后通电，再过 2 游戏刻关闭。
    world.set_block(4, 64, 5, state("minecraft:dirt"));
    world.tick_redstone_for(&alice, 2);
    assert_eq!(props_at(&world, 5, 64, 5).get("powered").map(String::as_str), Some("false"), "2-tick delay");
    assert_eq!(power_at(&world, 6, 64, 5), 0);
    world.tick_redstone_for(&alice, 3);
    assert_eq!(props_at(&world, 5, 64, 5).get("powered").map(String::as_str), Some("false"));
    world.tick_redstone_for(&alice, 4);
    assert_eq!(props_at(&world, 5, 64, 5).get("powered").map(String::as_str), Some("true"));
    assert_eq!(power_at(&world, 6, 64, 5), 15, "observer output face emits 15");
    world.tick_redstone_for(&alice, 5);
    assert_eq!(power_at(&world, 6, 64, 5), 15);
    world.tick_redstone_for(&alice, 6);
    assert_eq!(props_at(&world, 5, 64, 5).get("powered").map(String::as_str), Some("false"));
    assert_eq!(power_at(&world, 6, 64, 5), 0, "2-game-tick pulse ended");
}

fn dot_wire() -> &'static str {
    "minecraft:redstone_wire[east=none,north=none,power=0,south=none,west=none]"
}

#[test]
fn wiki_s3_dispenser_projectiles_buckets_ignite_and_drop() {
    let _guard = TEST_LOCK.lock().unwrap();
    let world = test_world(Menus::default());
    let alice = Uuid::from_u128(1713);
    world.spawn_frames_for(&alice, "Alice");

    let disp = (5, 64, 5);
    let front = (6, 64, 5);
    world.set_block(4, 63, 5, state("minecraft:stone"));
    world.set_block(5, 63, 5, state("minecraft:stone"));
    let lever = state("minecraft:lever[face=floor,facing=east,powered=true]");
    let lever_off = state("minecraft:lever[face=floor,facing=east,powered=false]");
    world.set_block(disp.0, disp.1, disp.2, state("minecraft:dispenser[facing=east,triggered=false]"));

    let cases: [(&str, Option<i32>); 8] = [
        ("minecraft:arrow", Some(6)),
        ("minecraft:egg", Some(40)),
        ("minecraft:snowball", Some(125)),
        ("minecraft:firework_rocket", Some(54)),
        ("minecraft:bow", None),
        ("minecraft:water_bucket", None),
        ("minecraft:flint_and_steel", None),
        ("minecraft:stone", None),
    ];
    let mut tick = 1_u64;
    for (item, expected_entity_type) in cases {
        // 每轮重置发射器前方与方块实体内容，先无电稳定一 tick。
        world.set_block(4, 64, 5, lever_off);
        world.set_block(front.0, front.1, front.2, u32::from(AIR_STATE_ID));
        world.set_block(disp.0, disp.1, disp.2, state("minecraft:dispenser[facing=east,triggered=false]"));
        dispenser_with_item(&world, disp, item, false);
        world.tick_redstone_for(&alice, tick);
        tick += 1;
        assert_eq!(props_at(&world, disp.0, disp.1, disp.2).get("triggered").map(String::as_str), Some("false"));

        // 26.4.1 `DispenserBlock.neighborChanged`：上升沿 scheduling 4 tick 触发刻；
        // 随后断电复位 `triggered=false`，但已计划的触发刻仍会执行（原版不取消计划刻）。
        world.set_block(4, 64, 5, lever);
        let t0 = tick;
        world.tick_redstone_for(&alice, t0);
        assert_eq!(props_at(&world, disp.0, disp.1, disp.2).get("triggered").map(String::as_str), Some("true"));
        world.set_block(4, 64, 5, lever_off);
        let mut all = Vec::new();
        for t in t0 + 1..=t0 + 4 {
            all.extend(world.tick_redstone_for(&alice, t));
        }
        tick = t0 + 5;
        assert!(frames_have_level_event(&all, redstone::EVENT_DISPENSER_DISPENSE), "item={item}");
        assert_eq!(
            props_at(&world, disp.0, disp.1, disp.2).get("triggered").map(String::as_str),
            Some("false")
        );
        if let Some(entity_type) = expected_entity_type {
            assert!(
                all.iter().any(|(name, payload)| *name == PACKET_ADD_ENTITY
                    && add_entity_type(payload) == Some(entity_type)),
                "item={item} must spawn entity {entity_type}"
            );
        }
        match item {
            "minecraft:water_bucket" => {
                assert_eq!(state_name(&world, front.0, front.1, front.2), "minecraft:water[level=0]");
                let be = world.block_entity(OVERWORLD, disp.0, disp.1, disp.2).unwrap();
                assert!(be.items(Registry::get()).iter().any(|s| s.name == "minecraft:bucket"));
            }
            "minecraft:flint_and_steel" => {
                assert_eq!(
                    state_name(&world, front.0, front.1, front.2),
                    "minecraft:fire[age=0,east=true,north=true,south=true,up=true,west=true]"
                );
            }
            "minecraft:firework_rocket" => {
                assert!(frames_have_sound(&all, "minecraft:entity.firework_rocket.shoot"));
            }
            "minecraft:bow" | "minecraft:stone" => {
                assert!(
                    all.iter().any(|(name, _)| *name == crate::codec::PACKET_ADD_ENTITY),
                    "default/drop_item behavior must drop an item entity"
                );
            }
            _ => {}
        }
    }

    // 投掷器仅执行 `dropper.json`（insert_into_container → drop_item），不发射弹射物。
    world.set_block(4, 64, 5, lever_off);
    world.set_block(front.0, front.1, front.2, u32::from(AIR_STATE_ID));
    world.set_block(disp.0, disp.1, disp.2, state("minecraft:dropper[facing=east,triggered=false]"));
    dispenser_with_item(&world, disp, "minecraft:arrow", true);
    world.tick_redstone_for(&alice, tick);
    tick += 1;
    world.set_block(4, 64, 5, lever);
    let t0 = tick;
    world.tick_redstone_for(&alice, t0);
    world.set_block(4, 64, 5, lever_off);
    let mut dropper_frames = Vec::new();
    for t in t0 + 1..=t0 + 4 {
        dropper_frames.extend(world.tick_redstone_for(&alice, t));
    }
    assert!(
        dropper_frames.iter().any(|(name, payload)| {
            *name == PACKET_ADD_ENTITY && add_entity_type(payload) != Some(6)
        }),
        "dropper must drop item entity, not arrow projectile"
    );
}

#[test]
fn wiki_s4_note_block_sound_and_level_event_1005() {
    let _guard = TEST_LOCK.lock().unwrap();
    let world = test_world(Menus::default());
    let alice = Uuid::from_u128(1714);
    world.spawn_frames_for(&alice, "Alice");

    let note = "minecraft:note_block[instrument=harp,note=12,powered=false]";
    world.set_block(3, 63, 5, state("minecraft:stone"));
    world.set_block(3, 64, 5, state("minecraft:lever[face=floor,facing=east,powered=true]"));
    world.set_block(4, 64, 5, state(note));
    let f1 = world.tick_redstone_for(&alice, 1);
    assert_eq!(props_at(&world, 4, 64, 5).get("powered").map(String::as_str), Some("true"));
    assert!(frames_have_sound(&f1, "minecraft:block.note_block.harp"), "26.4.1 NoteBlock.triggerEvent");
    assert!(frames_have_level_event(&f1, 1005), "audit levelEvent 1005 note frame");

    // 断电下降沿不发声。
    world.set_block(3, 64, 5, state("minecraft:lever[face=floor,facing=east,powered=false]"));
    let f2 = world.tick_redstone_for(&alice, 2);
    assert_eq!(props_at(&world, 4, 64, 5).get("powered").map(String::as_str), Some("false"));
    assert!(!frames_have_sound(&f2, "minecraft:block.note_block.harp"));
    assert!(!frames_have_level_event(&f2, 1005));
}

#[test]
fn wiki_s5_target_hit_charges_signal_and_decays_after_twenty_ticks() {
    let _guard = TEST_LOCK.lock().unwrap();
    let world = test_world(Menus::default());
    let alice = Uuid::from_u128(1715);
    world.spawn_frames_for(&alice, "Alice");

    world.set_block(5, 64, 5, state("minecraft:target[power=0]"));
    world.set_block(6, 64, 5, state(dot_wire()));
    let frames = world.hit_target_at(OVERWORLD, 5, 64, 5, (5.5, 64.5, 5.5), "north", true);
    assert_eq!(props_at(&world, 5, 64, 5).get("power").map(String::as_str), Some("15"));
    assert!(!frames.is_empty(), "target hit emits block_update");
    let mut all = world.tick_redstone_for(&alice, 1);
    all.extend(frames.iter().cloned());
    assert_eq!(power_at(&world, 6, 64, 5), 15);

    // `TargetBlock.ACTIVATION_TICKS_ARROWS = 20`：命中后 20 游戏刻到期归零。
    for tick in 2..=20 {
        world.tick_redstone_for(&alice, tick);
    }
    assert_eq!(props_at(&world, 5, 64, 5).get("power").map(String::as_str), Some("15"));
    world.tick_redstone_for(&alice, 21);
    assert_eq!(props_at(&world, 5, 64, 5).get("power").map(String::as_str), Some("0"));
    world.tick_redstone_for(&alice, 22);
    assert_eq!(power_at(&world, 6, 64, 5), 0);

    // 非箭弹丸 8 tick 衰减（26.4.1 `ACTIVATION_TICKS_OTHER`）。
    world.hit_target_at(OVERWORLD, 5, 64, 5, (5.0, 64.5, 5.5), "north", false);
    world.tick_redstone_for(&alice, 23);
    assert_eq!(props_at(&world, 5, 64, 5).get("power").map(String::as_str), Some("1"));
    world.tick_redstone_for(&alice, 29);
    assert_eq!(props_at(&world, 5, 64, 5).get("power").map(String::as_str), Some("1"));
    world.tick_redstone_for(&alice, 30);
    assert_eq!(props_at(&world, 5, 64, 5).get("power").map(String::as_str), Some("0"));
}

#[test]
fn wiki_b8_comparator_analog_strength_changes_delay_two_ticks() {
    let _guard = TEST_LOCK.lock().unwrap();
    let world = test_world(Menus::default());
    let alice = Uuid::from_u128(1716);
    world.spawn_frames_for(&alice, "Alice");

    let chest = (4, 64, 4);
    let cmp = (4, 64, 5);
    let wire = (4, 64, 6);
    world.set_block(chest.0, chest.1, chest.2, state("minecraft:trapped_chest[facing=south,type=single,waterlogged=false]"));
    world.set_block(cmp.0, cmp.1, cmp.2, state("minecraft:comparator[facing=north,mode=compare,powered=false]"));
    world.set_block(wire.0, wire.1, wire.2, state(dot_wire()));

    let fill = |world: &Arc<PlayWorld>, filled: usize| {
        let mut entity = world.block_entity(OVERWORLD, chest.0, chest.1, chest.2).unwrap();
        let mut items = vec![ItemStack::empty(); entity.container_size()];
        for slot in items.iter_mut().take(filled) {
            *slot = dirt_stack(64);
        }
        entity.set_items(&items, world.registry());
        world.set_block_entity(OVERWORLD, entity);
    };
    fill(&world, 14); // 8
    for t in 1..=4 {
        world.tick_redstone_for(&alice, t);
    }
    assert_eq!(power_at(&world, wire.0, wire.1, wire.2), 8);
    // 8 → 5（14 满栈 → 9 满栈）：powered 不翻转，但模拟强度变化仍须延迟 2 游戏刻。
    fill(&world, 9);
    world.tick_redstone_for(&alice, 5);
    assert_eq!(power_at(&world, wire.0, wire.1, wire.2), 8, "cached outputSignal persists");
    world.tick_redstone_for(&alice, 6);
    assert_eq!(power_at(&world, wire.0, wire.1, wire.2), 5);
    // 5 → 15：同样延迟 2 游戏刻。
    fill(&world, 27);
    world.tick_redstone_for(&alice, 7);
    assert_eq!(power_at(&world, wire.0, wire.1, wire.2), 5);
    world.tick_redstone_for(&alice, 8);
    assert_eq!(power_at(&world, wire.0, wire.1, wire.2), 15);
}

#[test]
fn wiki_b14_locked_repeater_cycles_delay_and_lock_updates_immediately() {
    let _guard = TEST_LOCK.lock().unwrap();
    let world = test_world(Menus::default());
    let alice = Uuid::from_u128(1717);
    world.spawn_frames_for(&alice, "Alice");

    // 目标中继器 (5,64,5) 朝北（输入北、输出南）；侧向二极管 (6,64,5) 朝东
    // （输入东侧红石块、输出西指向本中继器）→ 26.4.1 `RepeaterBlock.updateShape` 即时锁定。
    let target = "minecraft:repeater[delay=1,facing=north,locked=false,powered=false]";
    world.set_block(5, 64, 5, state(target));
    world.set_block(6, 64, 5, state("minecraft:repeater[delay=1,facing=east,locked=false,powered=false]"));
    world.set_block(7, 64, 5, state("minecraft:redstone_block"));
    let mut lock_frames = Vec::new();
    for t in 1..=3 {
        lock_frames.extend(world.tick_redstone_for(&alice, t));
    }
    assert_eq!(props_at(&world, 5, 64, 5).get("locked").map(String::as_str), Some("true"));
    assert!(lock_frames.iter().any(|(name, payload)| {
        *name == PACKET_BLOCK_UPDATE
            && payload == &block_update_payload((5, 64, 5), state("minecraft:repeater[delay=1,facing=north,locked=true,powered=false]"))
    }), "lock change must emit block_update");

    // 26.4.1 `RepeaterBlock.useWithoutItem`：锁定中继器右键仍可换档 1→2。
    let frames = world.handle_inbound_for(
        &alice,
        &use_item_on(0, (5, 64, 5), 1, 902),
    );
    assert_eq!(props_at(&world, 5, 64, 5).get("locked").map(String::as_str), Some("true"));
    assert_eq!(props_at(&world, 5, 64, 5).get("delay").map(String::as_str), Some("2"));
    assert!(frames.contains(&(
        PACKET_BLOCK_UPDATE,
        block_update_payload((5, 64, 5), state("minecraft:repeater[delay=2,facing=north,locked=true,powered=false]"))
    )));
}
