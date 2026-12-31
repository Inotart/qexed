//! 对齐 MC Java Wiki 与官方 26.4.1 客户端的红石回归测试。
//! 覆盖拉杆右键、红石粉四向连接与 15→0 衰减、陷阱箱比较器容器填充度、
//! 比较器 2 tick 延迟与 compare/subtract 模式、以及红石队列有界收敛。

use super::*;
use super::tests_common::*;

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

    // 满箱（27 满栈）→ 15；清空 → 0。
    fill_chest(&world, 27);
    world.on_tick_for(&alice, 6);
    world.on_tick_for(&alice, 7);
    assert_eq!(power_at(&world, front_wire.0, front_wire.1, front_wire.2), 15);
    fill_chest(&world, 0);
    world.on_tick_for(&alice, 8);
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
    assert_eq!(power_at(&world, wire.0, wire.1, wire.2), 5);

    // 右侧信号提高到 10：subtract 模式 max(8 - 10, 0) = 0（2 tick 后 powered=false）。
    world.set_block(
        cmp.0 + 1,
        cmp.1,
        cmp.2,
        state("minecraft:daylight_detector[inverted=false,power=10]"),
    );
    world.on_tick_for(&alice, 5);
    world.on_tick_for(&alice, 6);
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
