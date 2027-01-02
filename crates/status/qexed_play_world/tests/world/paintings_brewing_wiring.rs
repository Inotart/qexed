//! 26.4.1 酿造配方表与挂墙装饰实体（画/展示框/发光展示框）到 `PlayWorld` 的接线回归。
//!
//! 覆盖：
//! - `BrewingState` 委托 `status_effects::brew_result_26_4_1` / `potion_effects_26_4_1`；
//! - `handle_use_item_on_for` 的 `DecorationKind::from_item_id` + `FACING_KEEP` 分支，
//!   返回 `outcome.frames` + `BLOCK_CHANGED_ACK`，观众广播与生存模式消耗 1 件；
//! - `entity_spawn_frames_in` 重连补发挂墙实体 `spawn_frames()`；
//! - 区块离开追踪盒/卸载时按 `state.chunk_coords()` 下发 `remove_frame()`。

use std::collections::HashMap;

use bytes::BytesMut;
use qexed_nbt::Tag;
use qexed_play_world::brewing::{
    BREW_TIME_TICKS, BrewingState, FUEL_PER_POWDER, potion_effects,
};
use qexed_play_world::codec::{
    PACKET_BLOCK_CHANGED_ACK, PACKET_CONTAINER_SET_SLOT, PACKET_SET_ENTITY_DATA,
    SERVERBOUND_CHANGE_GAME_MODE, SERVERBOUND_MOVE_PLAYER_ROT, SERVERBOUND_SET_CARRIED_ITEM,
    SERVERBOUND_SET_CREATIVE_MODE_SLOT, SERVERBOUND_USE_ITEM_ON, block_changed_ack_payload,
    pack_block_pos, read_varint, write_varint,
};
use qexed_play_world::world::paintings::{
    self, DecorationKind, Facing, PACKET_ADD_ENTITY, PACKET_REMOVE_ENTITIES, parse_add_entity_payload,
    parse_set_entity_data_payload,
};
use qexed_play_world::{ChunkData, GameMode, OVERWORLD, PlayWorld, Registry};
use qexed_sdk_core::CoreSdk;
use uuid::Uuid;

fn test_world() -> std::sync::Arc<PlayWorld> {
    let world = PlayWorld::with_view_radius(CoreSdk::default(), 3);
    let mut root = HashMap::new();
    root.insert("xPos".to_string(), Tag::Int(0));
    root.insert("zPos".to_string(), Tag::Int(0));
    root.insert(
        "sections".to_string(),
        Tag::List(
            qexed_nbt::ListHeader {
                tag_id: 0x0a,
                length: 0,
            },
            Vec::new().into(),
        ),
    );
    let nbt = qexed_nbt::named::to_vec("", &Tag::Compound(root.into())).unwrap();
    let chunk = ChunkData::from_nbt(&nbt, world.registry()).unwrap();
    world.insert_chunk_for_tests(OVERWORLD, 0, 0, chunk);
    world
}

fn frame(id: i32, body: &[u8]) -> BytesMut {
    let mut out = Vec::with_capacity(body.len() + 5);
    write_varint(&mut out, id);
    out.extend_from_slice(body);
    BytesMut::from(&out[..])
}

fn set_held(world: &PlayWorld, uuid: &Uuid, item_name: &str) {
    let item = Registry::get().item_id(item_name).unwrap();
    let mut body = Vec::new();
    body.extend_from_slice(&36_i16.to_be_bytes());
    write_varint(&mut body, 1);
    write_varint(&mut body, item as i32);
    write_varint(&mut body, 0);
    write_varint(&mut body, 0);
    let _ = world.handle_inbound_for(uuid, &frame(SERVERBOUND_SET_CREATIVE_MODE_SLOT, &body));
}

fn set_carried(world: &PlayWorld, uuid: &Uuid, slot: i16) {
    let mut body = Vec::new();
    body.extend_from_slice(&slot.to_be_bytes());
    let _ = world.handle_inbound_for(uuid, &frame(SERVERBOUND_SET_CARRIED_ITEM, &body));
}

fn set_yaw(world: &PlayWorld, uuid: &Uuid, yaw: f32) {
    let mut body = Vec::new();
    body.extend_from_slice(&yaw.to_bits().to_be_bytes());
    body.extend_from_slice(&0.0_f32.to_bits().to_be_bytes());
    body.push(1);
    let _ = world.handle_inbound_for(uuid, &frame(SERVERBOUND_MOVE_PLAYER_ROT, &body));
}

fn game_mode(world: &PlayWorld, uuid: &Uuid, mode: i32) {
    let mut body = Vec::new();
    write_varint(&mut body, mode);
    let _ = world.handle_inbound_for(uuid, &frame(SERVERBOUND_CHANGE_GAME_MODE, &body));
}

fn use_item_on(
    world: &PlayWorld,
    uuid: &Uuid,
    clicked: (i32, i32, i32),
    direction: u8,
    sequence: i32,
) -> Vec<(&'static str, Vec<u8>)> {
    let mut body = Vec::new();
    write_varint(&mut body, 0); // MAIN_HAND
    body.extend_from_slice(&pack_block_pos(clicked.0, clicked.1, clicked.2).to_be_bytes());
    body.push(direction);
    for value in [0.5_f32, 0.5, 0.5] {
        body.extend_from_slice(&value.to_bits().to_be_bytes());
    }
    body.push(0);
    body.push(0);
    write_varint(&mut body, sequence);
    world.handle_inbound_for(uuid, &frame(SERVERBOUND_USE_ITEM_ON, &body))
}

fn frames_named<'a>(
    frames: &'a [(&'static str, Vec<u8>)],
    name: &'static str,
) -> Vec<&'a [u8]> {
    frames
        .iter()
        .filter(|(frame_name, _)| *frame_name == name)
        .map(|(_, payload)| payload.as_slice())
        .collect()
}

fn build_wall(world: &PlayWorld, cells: &[(i32, i32, i32)]) {
    let stone = Registry::get()
        .block_state_id("minecraft:stone")
        .expect("stone block state");
    for &(x, y, z) in cells {
        assert!(world.set_block_in(OVERWORLD, x, y, z, stone).is_some());
    }
}

#[test]
fn brewing_state_tick_uses_26_4_1_recipe_and_effect_table() {
    let r = Registry::get();
    let stack = |name: &str, potion: Option<&str>| {
        let mut stack = qexed_play_world::player::ItemStack::new(r.item_id(name).unwrap(), 1);
        stack.potion = potion.map(str::to_string);
        stack
    };
    // 26.4.1：water + redstone -> mundane（旧链路拒绝）；glowstone_dust 不接受 long_*。
    let mut state = BrewingState {
        bottles: [stack("minecraft:potion", Some("water")), Default::default(), Default::default()],
        ingredient: stack("minecraft:redstone", None),
        fuel: stack("minecraft:blaze_powder", None),
        ..BrewingState::default()
    };
    for _ in 0..BREW_TIME_TICKS {
        state.tick();
    }
    assert_eq!(state.bottles[0].potion.as_deref(), Some("mundane"));
    assert_eq!(state.fuel_power, FUEL_PER_POWDER - 1);

    assert_eq!(potion_effects("strong_poison")[0].duration_ticks, 432);
    assert_eq!(potion_effects("strong_regeneration")[0].duration_ticks, 450);
    assert_eq!(potion_effects("freezing")[0].duration_ticks, 900);
    assert_eq!(potion_effects("long_freezing")[0].duration_ticks, 1800);
}

#[test]
fn hanging_items_place_broadcast_reconnect_and_unload_remove() {
    let world = test_world();
    let alice = Uuid::from_u128(9201);
    let bob = Uuid::from_u128(9202);
    let _ = world.spawn_frames_for(&alice, "Alice");
    let _ = world.spawn_frames_for(&bob, "Bob");
    assert_eq!(world.session_snapshot(&alice).unwrap().game_mode, GameMode::Creative);
    assert_eq!(world.session_snapshot(&bob).unwrap().game_mode, GameMode::Creative);

    // 南向墙位于 z=11，点击 SOUTH 面(3) 后贴附格为 (10,64,12)，支撑格为 (10,64,11)。
    build_wall(&world, &[(10, 64, 11)]);
    set_held(&world, &alice, "minecraft:item_frame");
    let placed = use_item_on(&world, &alice, (10, 64, 11), 3, 1);

    let add_frames = frames_named(&placed, PACKET_ADD_ENTITY);
    assert_eq!(add_frames.len(), 1, "应放置 1 个展示框实体");
    let add = parse_add_entity_payload(add_frames[0]).unwrap();
    assert_eq!(add.type_id, DecorationKind::ItemFrame.entity_type_id());
    assert_eq!((add.x, add.y, add.z), (10.0, 64.0, 12.0));
    assert_eq!(add.data, Facing::South.three_d() as i32);
    assert_eq!(
        frames_named(&placed, PACKET_SET_ENTITY_DATA).len(),
        1
    );
    assert_eq!(
        frames_named(&placed, PACKET_BLOCK_CHANGED_ACK),
        vec![block_changed_ack_payload(1).as_slice()]
    );

    // 观众 Bob 应通过广播收到同一 add_entity + set_entity_data 帧。
    let bob_frames = world.on_tick_for(&bob, 1);
    assert_eq!(frames_named(&bob_frames, PACKET_ADD_ENTITY), vec![add_frames[0]]);
    assert_eq!(
        frames_named(&bob_frames, PACKET_SET_ENTITY_DATA).len(),
        1
    );

    // 重连补发：entity_spawn_frames_in 应包含该挂墙实体。
    let reconnect = world.spawn_frames_for(&alice, "Alice");
    assert!(
        frames_named(&reconnect, PACKET_ADD_ENTITY)
            .iter()
            .any(|payload| parse_add_entity_payload(payload).map(|f| f.entity_id) == Some(add.entity_id))
    );

    // 区块离开追踪盒（4 区块）后，按 state.chunk_coords() 补发 remove_frame()。
    world.update_center_for(&alice, 40, 40);
    let unloaded = world.on_tick_for(&alice, 2);
    let remove_frames = frames_named(&unloaded, PACKET_REMOVE_ENTITIES);
    assert_eq!(remove_frames.len(), 1);
    let mut idx = 0;
    assert_eq!(read_varint(remove_frames[0], &mut idx), Some(1));
    assert_eq!(read_varint(remove_frames[0], &mut idx), Some(add.entity_id));
    assert_eq!(idx, remove_frames[0].len());
}

#[test]
fn hanging_keep_facing_and_survival_consumption_wired() {
    let world = test_world();
    let alice = Uuid::from_u128(9203);
    let _ = world.spawn_frames_for(&alice, "Alice");
    world.set_operator_for(Some(alice), "Alice", true);
    game_mode(&world, &alice, 0); // SURVIVAL
    assert_eq!(world.session_snapshot(&alice).unwrap().game_mode, GameMode::Survival);

    // KEEP(255) + yaw=90° -> WEST，贴附格取点击格自身，支撑墙位于 x=11。
    build_wall(&world, &[(11, 64, 10), (10, 65, 10)]);
    set_yaw(&world, &alice, 90.0);
    assert!(world.give_item_for(&alice, 0, "minecraft:painting", 2, None));
    let item_id = Registry::get().item_id("minecraft:painting").unwrap();
    assert_eq!(world.session_snapshot(&alice).unwrap().inventory.get(0).item, item_id);
    assert_eq!(world.session_snapshot(&alice).unwrap().inventory.get(0).count, 2);

    let placed = use_item_on(&world, &alice, (10, 64, 10), paintings::FACING_KEEP, 77);
    let add_frames = frames_named(&placed, PACKET_ADD_ENTITY);
    assert_eq!(add_frames.len(), 1);
    let add = parse_add_entity_payload(add_frames[0]).unwrap();
    assert_eq!(add.type_id, DecorationKind::Painting.entity_type_id());
    assert_eq!((add.x, add.y, add.z), (10.0, 64.0, 10.0));
    assert_eq!(add.data, Facing::West.three_d() as i32);
    let (_, fields) = parse_set_entity_data_payload(frames_named(&placed, PACKET_SET_ENTITY_DATA)[0]).unwrap();
    assert!(fields.iter().any(|f| f.serializer == paintings::ENTITY_DATA_SERIALIZER_PAINTING_VARIANT));
    assert_eq!(
        frames_named(&placed, PACKET_BLOCK_CHANGED_ACK),
        vec![block_changed_ack_payload(77).as_slice()]
    );
    assert_eq!(frames_named(&placed, PACKET_CONTAINER_SET_SLOT).len(), 1);
    assert_eq!(world.session_snapshot(&alice).unwrap().inventory.get(0).count, 1);

    // 发光展示框同样走独立分支（DOWN 面：点击 (10,65,10)，贴附格 (10,64,10)）。
    // 生存模式下用 SERVERBOUND_SET_CARRIED_ITEM 切换手持槽（CREATIVE_MODE_SLOT 会被忽略）。
    assert!(world.give_item_for(&alice, 0, "minecraft:glow_item_frame", 1, None));
    set_carried(&world, &alice, 0);
    let glow = use_item_on(&world, &alice, (10, 65, 10), 0, 78);
    let add_frames = frames_named(&glow, PACKET_ADD_ENTITY);
    assert_eq!(add_frames.len(), 1);
    let glow_add = parse_add_entity_payload(add_frames[0]).unwrap();
    assert_eq!(glow_add.type_id, DecorationKind::GlowItemFrame.entity_type_id());
    assert_eq!(glow_add.data, Facing::Down.three_d() as i32);
}
