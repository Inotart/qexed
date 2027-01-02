//! 26.4.1 唱片机交互与红石连线/功率回归测试。
//!
//! 依据 `joined-26.4.1.jar` 官方映射：
//! - `JukeboxBlock.useItemOn` / `useWithoutItem`、`JukeboxPlayable.tryInsertIntoJukebox`、
//!   `JukeboxBlockEntity.setTheItem` / `popOutTheItem`、
//!   `JukeboxSongPlayer.play`（level event 1010，data=`jukebox_song` 注册表 ID）/ `stop`（1011）。
//! - `RedstoneWireBlock.getConnectionState` / `getConnectingSide`、
//!   `DefaultRedstoneWireEvaluator.calculateTargetStrength` / `RedstoneWireEvaluator.getIncomingWireSignal`。

use bytes::BytesMut;
use qexed_play_world::codec::{
    PACKET_ADD_ENTITY, PACKET_BLOCK_CHANGED_ACK, PACKET_BLOCK_ENTITY_DATA, PACKET_BLOCK_UPDATE,
    PACKET_CONTAINER_SET_SLOT, PACKET_LEVEL_EVENT, SERVERBOUND_CHANGE_GAME_MODE,
    SERVERBOUND_SET_CREATIVE_MODE_SLOT, SERVERBOUND_USE_ITEM_ON, block_changed_ack_payload,
    block_update_payload, level_event_payload, pack_block_pos, write_varint,
};
use qexed_play_world::redstone::{
    self, WIRE_CONNECTION_NONE, WIRE_CONNECTION_SIDE, WIRE_CONNECTION_UP, signal_toward,
    strong_signal, wire_state_from_getter,
};
use qexed_play_world::sound::{EVENT_JUKEBOX_PLAY, EVENT_JUKEBOX_STOP_PLAY};
use qexed_play_world::{PlayWorld, Registry};
use qexed_sdk_core::CoreSdk;
use uuid::Uuid;

fn frame(packet_id: i32, body: &[u8]) -> BytesMut {
    let mut out = Vec::new();
    write_varint(&mut out, packet_id);
    out.extend_from_slice(body);
    BytesMut::from(&out[..])
}

fn creative_slot_packet(slot: i16, item_id: u32, count: i32) -> BytesMut {
    let mut body = Vec::new();
    body.extend_from_slice(&slot.to_be_bytes());
    write_varint(&mut body, count);
    if count > 0 {
        write_varint(&mut body, item_id as i32);
        write_varint(&mut body, 0);
        write_varint(&mut body, 0);
    }
    frame(SERVERBOUND_SET_CREATIVE_MODE_SLOT, &body)
}

fn game_mode_packet(creative: bool) -> BytesMut {
    let mut body = Vec::new();
    write_varint(&mut body, i32::from(creative));
    frame(SERVERBOUND_CHANGE_GAME_MODE, &body)
}

fn use_item_on_packet(pos: (i32, i32, i32), sequence: i32) -> BytesMut {
    let mut body = Vec::new();
    write_varint(&mut body, 0); // main hand
    body.extend_from_slice(&pack_block_pos(pos.0, pos.1, pos.2).to_be_bytes());
    body.push(1); // UP face
    for v in [0.5_f32, 1.0, 0.5] {
        body.extend_from_slice(&v.to_bits().to_be_bytes());
    }
    body.push(0);
    body.push(0);
    write_varint(&mut body, sequence);
    frame(SERVERBOUND_USE_ITEM_ON, &body)
}

fn state_id(registry: &Registry, name: &str) -> u32 {
    registry
        .block_state_id(name)
        .unwrap_or_else(|| panic!("missing 26.4.1 block state {name}"))
}

fn state_name(world: &PlayWorld, pos: (i32, i32, i32)) -> String {
    world
        .get_block(pos.0, pos.1, pos.2)
        .and_then(|id| world.registry().block_state_name(id))
        .unwrap_or("")
        .to_string()
}

fn holds(world: &PlayWorld, uuid: &Uuid, item_id: u32) -> bool {
    world
        .session_snapshot(uuid)
        .is_some_and(|s| s.inventory.selected_stack().item == item_id)
}

#[test]
fn jukebox_insert_and_eject_emit_block_update_and_level_event_frames() {
    let world = PlayWorld::with_view_radius(CoreSdk::default(), 0);
    world.insert_chunk_for_tests(
        "minecraft:overworld",
        0,
        0,
        qexed_play_world::ChunkData::void(0, 0, world.registry()),
    );
    let r = world.registry();
    let alice = Uuid::from_u128(0x4a55_626f_7801);
    let _ = world.spawn_frames_for(&alice, "Alice");

    let jukebox_off = "minecraft:jukebox[has_record=false,playlist_mode=false]";
    let jukebox_on = "minecraft:jukebox[has_record=true,playlist_mode=false]";
    let pos = (8, 64, 8);
    world.set_block(pos.0, pos.1 - 1, pos.2, state_id(r, "minecraft:stone"));
    world.set_block(pos.0, pos.1, pos.2, state_id(r, jukebox_off));
    assert_eq!(state_name(&world, pos), jukebox_off);
    assert_eq!(strong_signal(jukebox_off), 0);
    assert_eq!(strong_signal(jukebox_on), 15);

    // 生存模式手持 `minecraft:music_disc_cat` → jukebox_song 注册表 ID = 5。
    let disc = r.item_id("minecraft:music_disc_cat").expect("music disc cat");
    let _ = world.handle_inbound_for(&alice, &game_mode_packet(true));
    let _ = world.handle_inbound_for(&alice, &creative_slot_packet(36, disc, 1));
    let _ = world.handle_inbound_for(&alice, &game_mode_packet(false));
    assert!(holds(&world, &alice, disc));

    let insert = world.handle_inbound_for(&alice, &use_item_on_packet(pos, 11));
    assert_eq!(state_name(&world, pos), jukebox_on, "insert must flip has_record");
    assert!(
        insert.iter().any(|(n, p)| *n == PACKET_BLOCK_UPDATE
            && *p == block_update_payload(pos, state_id(r, jukebox_on))),
        "insert must emit authoritative block_update: {insert:?}"
    );
    assert!(
        insert.iter().any(|(n, p)| *n == PACKET_LEVEL_EVENT
            && *p == level_event_payload(EVENT_JUKEBOX_PLAY, pos, 5, false)),
        "insert must emit JUKEBOX_PLAY level_event with song id 5: {insert:?}"
    );
    assert!(
        insert.iter().any(|(n, p)| {
            *n == PACKET_BLOCK_ENTITY_DATA
                && String::from_utf8_lossy(p).contains("RecordItem")
                && String::from_utf8_lossy(p).contains("minecraft:music_disc_cat")
        }),
        "insert must write RecordItem to jukebox block entity"
    );
    assert!(
        insert.iter().any(|(n, p)| *n == PACKET_BLOCK_CHANGED_ACK
            && *p == block_changed_ack_payload(11)),
        "insert must ack sequence"
    );
    assert!(
        insert
            .iter()
            .any(|(n, _)| *n == PACKET_CONTAINER_SET_SLOT),
        "survival insert must sync consumed disc slot"
    );
    assert!(
        !holds(&world, &alice, disc),
        "survival insert must consume one music disc"
    );

    // 有唱片时再次右键：弹出唱片，清空 RecordItem，发送 1011 并生成掉落物。
    let eject = world.handle_inbound_for(&alice, &use_item_on_packet(pos, 12));
    assert_eq!(state_name(&world, pos), jukebox_off, "eject must clear has_record");
    assert!(
        eject.iter().any(|(n, p)| *n == PACKET_BLOCK_UPDATE
            && *p == block_update_payload(pos, state_id(r, jukebox_off))),
        "eject must emit block_update: {eject:?}"
    );
    assert!(
        eject.iter().any(|(n, p)| *n == PACKET_LEVEL_EVENT
            && *p == level_event_payload(EVENT_JUKEBOX_STOP_PLAY, pos, 0, false)),
        "eject must emit JUKEBOX_STOP_PLAY level_event: {eject:?}"
    );
    assert!(
        eject.iter().any(|(n, p)| {
            *n == PACKET_BLOCK_ENTITY_DATA
                && !String::from_utf8_lossy(p).contains("RecordItem")
        }),
        "eject must remove RecordItem from jukebox block entity"
    );
    assert!(
        eject.iter().any(|(n, _)| *n == PACKET_ADD_ENTITY),
        "eject must spawn dropped music disc entity"
    );
    assert!(
        eject.iter().any(|(n, p)| *n == PACKET_BLOCK_CHANGED_ACK
            && *p == block_changed_ack_payload(12)),
        "eject must ack sequence"
    );
    assert!(world.block_entity("minecraft:overworld", pos.0, pos.1, pos.2).is_some());
}

#[test]
fn jukebox_passes_non_disc_interaction_to_normal_placement() {
    let world = PlayWorld::with_view_radius(CoreSdk::default(), 0);
    world.insert_chunk_for_tests(
        "minecraft:overworld",
        0,
        0,
        qexed_play_world::ChunkData::void(0, 0, world.registry()),
    );
    let r = world.registry();
    let alice = Uuid::from_u128(0x4a55_626f_7802);
    let _ = world.spawn_frames_for(&alice, "Alice");

    let pos = (9, 64, 8);
    world.set_block(pos.0, pos.1 - 1, pos.2, state_id(r, "minecraft:stone"));
    world.set_block(
        pos.0,
        pos.1,
        pos.2,
        state_id(r, "minecraft:jukebox[has_record=false,playlist_mode=false]"),
    );
    let stone = r.item_id("minecraft:stone").expect("stone item");
    let _ = world.handle_inbound_for(&alice, &game_mode_packet(true));
    let _ = world.handle_inbound_for(&alice, &creative_slot_packet(36, stone, 64));
    let _ = world.handle_inbound_for(&alice, &game_mode_packet(false));

    let frames = world.handle_inbound_for(&alice, &use_item_on_packet(pos, 21));
    assert!(
        !frames
            .iter()
            .any(|(n, _)| *n == PACKET_LEVEL_EVENT),
        "non-disc right-click must not emit jukebox level event"
    );
    assert_eq!(
        state_name(&world, pos),
        "minecraft:jukebox[has_record=false,playlist_mode=false]",
        "non-disc right-click must not flip has_record"
    );
    assert!(
        frames
            .iter()
            .any(|(n, _)| *n == PACKET_BLOCK_UPDATE),
        "non-disc right-click falls through to normal placement"
    );
}

#[test]
fn jukebox_drives_comparator_only_with_record() {
    let world = PlayWorld::with_view_radius(CoreSdk::default(), 0);
    world.insert_chunk_for_tests(
        "minecraft:overworld",
        0,
        0,
        qexed_play_world::ChunkData::void(0, 0, world.registry()),
    );
    let r = world.registry();
    let alice = Uuid::from_u128(0x4a55_626f_7803);
    let _ = world.spawn_frames_for(&alice, "Alice");

    let jukebox_pos = (8, 64, 8);
    let comparator_pos = (7, 64, 8);
    let jukebox_off = "minecraft:jukebox[has_record=false,playlist_mode=false]";
    let _jukebox_on = "minecraft:jukebox[has_record=true,playlist_mode=false]";
    let comparator_off = "minecraft:comparator[facing=east,mode=compare,powered=false]";
    let comparator_on = "minecraft:comparator[facing=east,mode=compare,powered=true]";
    world.set_block(8, 63, 8, state_id(r, "minecraft:stone"));
    world.set_block(7, 63, 8, state_id(r, "minecraft:stone"));
    world.set_block(jukebox_pos.0, jukebox_pos.1, jukebox_pos.2, state_id(r, jukebox_off));
    world.set_block(comparator_pos.0, comparator_pos.1, comparator_pos.2, state_id(r, comparator_off));

    let disc = r.item_id("minecraft:music_disc_cat").expect("music disc cat");
    let _ = world.handle_inbound_for(&alice, &game_mode_packet(true));
    let _ = world.handle_inbound_for(&alice, &creative_slot_packet(36, disc, 2));
    let _ = world.handle_inbound_for(&alice, &game_mode_packet(false));

    let _ = world.handle_inbound_for(&alice, &use_item_on_packet(jukebox_pos, 31));
    for tick in 1..=4 {
        let _ = world.tick_redstone_for(&alice, tick);
    }
    assert_eq!(state_name(&world, comparator_pos), comparator_on);

    let _ = world.handle_inbound_for(&alice, &use_item_on_packet(jukebox_pos, 32));
    for tick in 5..=8 {
        let _ = world.tick_redstone_for(&alice, tick);
    }
    assert_eq!(state_name(&world, comparator_pos), comparator_off);
}

#[test]
fn redstone_wire_direction_and_power_match_vanilla_evaluator_bytecode() {
    let r = Registry::get();
    let wire = "minecraft:redstone_wire[east=none,north=none,power=0,south=none,west=none]";
    // 26.4.1 `RedstoneWireBlock.getSignal`：接收方→源偏移 dir 读取源方块 `direction.getOpposite()` 属性。
    let wire_powered_west =
        "minecraft:redstone_wire[east=none,north=none,power=9,south=none,west=side]";
    assert_eq!(signal_toward(wire_powered_west, 5), 9); // EAST 侧邻居读 west=side
    assert_eq!(signal_toward(wire_powered_west, 4), 0); // WEST 侧邻居读 east=none
    assert_eq!(signal_toward(wire_powered_west, 1), 9); // UP 不检查水平连接
    assert_eq!(signal_toward(wire_powered_west, 0), 0); // DOWN 恒为 0
    // 26.4.1 `RedstoneTorchBlock.getSignal`：direction == UP 时返回 0。
    assert_eq!(signal_toward("minecraft:redstone_torch[lit=true]", 1), 0);
    assert_eq!(signal_toward("minecraft:redstone_torch[lit=true]", 0), 15);
    // 26.4.1 `DiodeBlock.getSignal`：仅 FACING == direction（接收方在输出侧）输出。
    let repeater = "minecraft:repeater[delay=1,facing=north,locked=false,powered=true]";
    assert_eq!(signal_toward(repeater, 2), 15);
    assert_eq!(signal_toward(repeater, 3), 0);

    // 双中继器 + 红石粉高频时钟（石台）：验证 `wire_state_from_getter` 方向约定与衰减。
    let mut world: std::collections::HashMap<(i32, i32, i32), String> =
        std::collections::HashMap::new();
    for x in -2..=8 {
        world.insert((x, 63, 0), "minecraft:stone".into());
    }
    world.insert(
        (-1, 64, 0),
        "minecraft:repeater[delay=1,facing=south,locked=false,powered=true]".into(),
    );
    world.insert(
        (4, 64, 0),
        "minecraft:repeater[delay=1,facing=north,locked=false,powered=false]".into(),
    );
    for x in 0..=3 {
        world.insert((x, 64, 0), wire.into());
    }
    let get = |x: i32, y: i32, z: i32| world.get(&(x, y, z)).cloned();
    // 中继器朝南（facing=south）在北侧 (-1,64,0) 输出，向东衰减 15→12。
    let target = wire_state_from_getter(r, wire, 12, 0, 64, 0, get).unwrap();
    assert_eq!(
        r.block_state_name(target),
        Some("minecraft:redstone_wire[east=side,north=none,power=12,south=none,west=side]")
    );
    // 26.4.1 `shouldConnectTo(level, pos)` 无方向约束：爬坡邻格上方的中继器（横向 facing）
    // 仍为信号源，东侧应取 `up`（下方石头是完整面）。
    let mut climb = world.clone();
    climb.insert((1, 64, 0), "minecraft:stone".into());
    climb.insert(
        (1, 65, 0),
        "minecraft:repeater[delay=1,facing=north,locked=false,powered=false]".into(),
    );
    let get_climb = |x: i32, y: i32, z: i32| climb.get(&(x, y, z)).cloned();
    let up_state = wire_state_from_getter(r, wire, 0, 0, 64, 0, get_climb).unwrap();
    assert_eq!(
        r.block_state_name(up_state),
        Some("minecraft:redstone_wire[east=up,north=none,power=0,south=none,west=side]")
    );
    // 下坡分支同样无方向约束：非导体邻格下方的信号源也建立 side 连接。
    let mut down = std::collections::HashMap::new();
    down.insert((0, 64, 0), wire.into());
    down.insert((1, 64, 0), "minecraft:glass".into());
    down.insert((1, 63, 0), "minecraft:redstone_block".into());
    let down_state = wire_state_from_getter(r, wire, 0, 0, 64, 0, |x, y, z| {
        down.get(&(x, y, z)).cloned()
    })
    .unwrap();
    let (_, props) = redstone::parse_state_name(r.block_state_name(down_state).unwrap());
    assert_eq!(props.get("east"), Some(&WIRE_CONNECTION_SIDE));
    assert_eq!(props.get("north"), Some(&WIRE_CONNECTION_NONE));
    assert_eq!(props.get("south"), Some(&WIRE_CONNECTION_NONE));
    assert_eq!(props.get("west"), Some(&WIRE_CONNECTION_SIDE));

    // `JukeboxBlock.isSignalSource` 恒为 true，唱片机始终与红石粉建立视觉连接。
    let mut jukebox_world = std::collections::HashMap::new();
    jukebox_world.insert((0, 64, 0), wire.into());
    jukebox_world.insert(
        (1, 64, 0),
        "minecraft:jukebox[has_record=false,playlist_mode=false]".into(),
    );
    let jukebox_state = wire_state_from_getter(r, wire, 0, 0, 64, 0, |x, y, z| {
        jukebox_world.get(&(x, y, z)).cloned()
    })
    .unwrap();
    let (_, props) = redstone::parse_state_name(r.block_state_name(jukebox_state).unwrap());
    assert_eq!(props.get("east"), Some(&WIRE_CONNECTION_SIDE));
    assert_eq!(props.get("north"), Some(&WIRE_CONNECTION_NONE));
    assert_eq!(props.get("south"), Some(&WIRE_CONNECTION_NONE));
    assert_eq!(props.get("west"), Some(&WIRE_CONNECTION_SIDE));
    assert_eq!(WIRE_CONNECTION_UP, "up");
}
