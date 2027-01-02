//! 26.4.1 创造模式药水组件回填与画/展示框交互击落的接线回归。
//!
//! 覆盖：
//! - `handle_set_creative_mode_slot_for` 经 `read_set_creative_mode_slot_payload`
//!   保留 `potion_contents`（ID 54）并回发完整组件栈；
//! - `handle_interact_for` 的 `ItemFrame#interact` 空框放入 1 件（生存扣量）与旋转 45°；
//! - `handle_attack_for` 的展示框掉落内物品+本体、画击落移除与 `remove_frame` / 实体表一致。
//!
//! 全程自造 779 帧，无 TCP、无虚拟玩家身份；使用虚拟玩家 UUID 走 `handle_inbound_for`。

use std::collections::HashMap;

use bytes::BytesMut;
use qexed_nbt::Tag;
use qexed_play_world::codec::{
    COMPONENT_POTION_CONTENTS, PACKET_ADD_ENTITY, PACKET_CONTAINER_SET_SLOT,
    PACKET_REMOVE_ENTITIES, PACKET_SET_ENTITY_DATA, PACKET_SOUND, SERVERBOUND_ATTACK,
    SERVERBOUND_CHANGE_GAME_MODE, SERVERBOUND_INTERACT, SERVERBOUND_SET_CREATIVE_MODE_SLOT,
    SERVERBOUND_USE_ITEM_ON, pack_block_pos, read_item_stack_with_components, read_varint,
    write_item_stack_with_components, write_varint,
};
use qexed_play_world::world::paintings::{
    DecorationKind, ENTITY_DATA_INDEX_FRAME_ITEM, ENTITY_DATA_INDEX_FRAME_ROTATION,
    ENTITY_DATA_SERIALIZER_INT, ENTITY_DATA_SERIALIZER_ITEM_STACK, parse_set_entity_data_payload,
};
use qexed_play_world::{ChunkData, GameMode, ItemStack, OVERWORLD, PlayWorld, Registry};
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

fn potion_stack(potion: &str) -> ItemStack {
    let mut stack = ItemStack::new(Registry::get().item_id("minecraft:potion").unwrap(), 1);
    stack.potion = Some(potion.to_string());
    stack
}

fn creative_slot_frame(slot: i16, stack: &ItemStack) -> BytesMut {
    let mut body = Vec::new();
    body.extend_from_slice(&slot.to_be_bytes());
    write_item_stack_with_components(&mut body, stack);
    frame(SERVERBOUND_SET_CREATIVE_MODE_SLOT, &body)
}

fn decode_container_slot(payload: &[u8]) -> (i16, ItemStack) {
    let mut pos = 0;
    assert_eq!(read_varint(payload, &mut pos), Some(0)); // containerId
    assert_eq!(read_varint(payload, &mut pos), Some(0)); // stateId
    let slot = i16::from_be_bytes([payload[pos], payload[pos + 1]]);
    pos += 2;
    let stack = read_item_stack_with_components(payload, &mut pos).expect("带组件的 container_set_slot");
    assert_eq!(pos, payload.len());
    (slot, stack)
}

fn interact_frame(entity_id: i32, hand: i32) -> BytesMut {
    let mut body = Vec::new();
    write_varint(&mut body, entity_id);
    write_varint(&mut body, hand);
    frame(SERVERBOUND_INTERACT, &body)
}

fn attack_frame(entity_id: i32) -> BytesMut {
    let mut body = Vec::new();
    write_varint(&mut body, entity_id);
    frame(SERVERBOUND_ATTACK, &body)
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

fn build_wall(world: &PlayWorld, cells: &[(i32, i32, i32)]) {
    let stone = Registry::get()
        .block_state_id("minecraft:stone")
        .expect("stone block state");
    for &(x, y, z) in cells {
        assert!(world.set_block_in(OVERWORLD, x, y, z, stone).is_some());
    }
}

fn held_stack_frame(slot: i16, name: &str, count: i32) -> BytesMut {
    let stack = ItemStack::new(Registry::get().item_id(name).unwrap(), count);
    creative_slot_frame(slot, &stack)
}

fn set_survival(world: &PlayWorld, uuid: &Uuid) {
    let mut body = Vec::new();
    write_varint(&mut body, 0); // SURVIVAL
    world.handle_inbound_for(uuid, &frame(SERVERBOUND_CHANGE_GAME_MODE, &body));
}

fn remove_payload_entity_id(payload: &[u8]) -> i32 {
    let mut pos = 0;
    assert_eq!(read_varint(payload, &mut pos), Some(1));
    let entity_id = read_varint(payload, &mut pos).expect("remove entity id");
    assert_eq!(pos, payload.len());
    entity_id
}

fn optional_drop_stack(payload: &[u8]) -> Option<ItemStack> {
    let mut pos = 0;
    let _entity_id = read_varint(payload, &mut pos)?;
    if payload.get(pos).copied() != Some(8) {
        return None;
    }
    pos += 1;
    assert_eq!(read_varint(payload, &mut pos), Some(ENTITY_DATA_SERIALIZER_ITEM_STACK));
    let stack = read_item_stack_with_components(payload, &mut pos)?;
    assert_eq!(payload.get(pos), Some(&0xff));
    Some(stack)
}

#[test]
fn creative_mode_potion_slot_roundtrip_keeps_potion_contents() {
    let world = test_world();
    let alice = Uuid::from_u128(9301);
    let _ = world.spawn_frames_for(&alice, "Alice");
    assert_eq!(world.session_snapshot(&alice).unwrap().game_mode, GameMode::Creative);

    for (slot, potion) in [(36_i16, "swiftness"), (37_i16, "healing")] {
        let expected = potion_stack(potion);
        let frames = world.handle_inbound_for(&alice, &creative_slot_frame(slot, &expected));
        let slots = frames_named(&frames, PACKET_CONTAINER_SET_SLOT);
        assert_eq!(slots.len(), 1, "创造模式槽应回填 1 个 container_set_slot");
        let (echo_slot, decoded) = decode_container_slot(slots[0]);
        assert_eq!(echo_slot, slot);
        assert_eq!(decoded, expected);
        assert_eq!(decoded.potion.as_deref(), Some(potion));
        assert!(decoded.name.is_empty(), "中文显示名交给客户端本地化，不写 custom_name");

        // 数据组件补丁中必须出现 potion_contents(54)，而非 PotionContents.EMPTY。
        let mut cursor = 0;
        assert_eq!(read_varint(slots[0], &mut cursor), Some(0));
        assert_eq!(read_varint(slots[0], &mut cursor), Some(0));
        cursor += 2;
        let _ = read_varint(slots[0], &mut cursor); // count
        let _ = read_varint(slots[0], &mut cursor); // item id
        assert_eq!(read_varint(slots[0], &mut cursor), Some(1)); // added
        assert_eq!(read_varint(slots[0], &mut cursor), Some(0)); // removed
        assert_eq!(
            read_varint(slots[0], &mut cursor),
            Some(COMPONENT_POTION_CONTENTS)
        );
        assert_ne!(
            &slots[0][cursor..],
            &[0, 0, 0, 0],
            "{potion} 不能渲染为 PotionContents.EMPTY"
        );
        assert_eq!(
            world.session_snapshot(&alice).unwrap().inventory.get((slot - 36) as usize),
            expected
        );
    }

    // 清空槽仍需正常回发空栈；随后切生存模式验证创造槽被忽略。
    let cleared = world.handle_inbound_for(&alice, &creative_slot_frame(36, &ItemStack::empty()));
    assert_eq!(decode_container_slot(frames_named(&cleared, PACKET_CONTAINER_SET_SLOT)[0]).1, ItemStack::empty());
    set_survival(&world, &alice);
    let ignored = world.handle_inbound_for(&alice, &creative_slot_frame(38, &potion_stack("night_vision")));
    assert!(frames_named(&ignored, PACKET_CONTAINER_SET_SLOT).is_empty());
    assert_eq!(
        world.session_snapshot(&alice).unwrap().inventory.get(2),
        ItemStack::empty()
    );
}

#[test]
fn item_frame_interact_put_rotate_and_attack_drops() {
    let world = test_world();
    let alice = Uuid::from_u128(9302);
    let bob = Uuid::from_u128(9303);
    let _ = world.spawn_frames_for(&alice, "Alice");
    let _ = world.spawn_frames_for(&bob, "Bob");

    // 南向墙 z=11，点击 SOUTH 面 -> 展示框贴附格 (10,64,12)。
    build_wall(&world, &[(10, 64, 11)]);
    let _ = world.handle_inbound_for(
        &alice,
        &held_stack_frame(36, "minecraft:item_frame", 1),
    );
    let placed = use_item_on(&world, &alice, (10, 64, 11), 3, 1);
    let add = qexed_play_world::world::paintings::parse_add_entity_payload(
        frames_named(&placed, PACKET_ADD_ENTITY)[0],
    )
    .expect("valid add_entity");
    assert_eq!(add.type_id, DecorationKind::ItemFrame.entity_type_id());
    let frame_entity_id = add.entity_id;

    // 右键空框：放入手持 1 件石头（手持 3 件，创造模式不扣量）。
    let _ = world.handle_inbound_for(&alice, &held_stack_frame(36, "minecraft:stone", 3));
    let put = world.handle_inbound_for(&alice, &interact_frame(frame_entity_id, 0));
    let put_data = frames_named(&put, PACKET_SET_ENTITY_DATA);
    assert_eq!(put_data.len(), 1);
    let (id, fields) = parse_set_entity_data_payload(put_data[0]).expect("展示框 set_entity_data");
    assert_eq!(id, frame_entity_id);
    let item_field = fields
        .iter()
        .find(|f| f.index == ENTITY_DATA_INDEX_FRAME_ITEM)
        .expect("ITEM_STACK 字段");
    assert_eq!(item_field.serializer, ENTITY_DATA_SERIALIZER_ITEM_STACK);
    assert_eq!(item_field.value, vec![1, 1, 0, 0]); // 1×apple, 空组件补丁
    let rotation_field = fields
        .iter()
        .find(|f| f.index == ENTITY_DATA_INDEX_FRAME_ROTATION)
        .expect("INT rotation 字段");
    assert_eq!(rotation_field.serializer, ENTITY_DATA_SERIALIZER_INT);
    assert_eq!(rotation_field.value, vec![0]);
    assert!(frames_named(&put, PACKET_SOUND).iter().any(|p| p
        .windows("entity.item_frame.add_item".len())
        .any(|w| w == b"entity.item_frame.add_item")));
    assert_eq!(
        world.session_snapshot(&alice).unwrap().inventory.get(0).count,
        3,
        "创造模式放入展示框不消耗手持物品"
    );
    let bob_frames = world.on_tick_for(&bob, 1);
    assert!(
        frames_named(&bob_frames, PACKET_SET_ENTITY_DATA).contains(&put_data[0]),
        "观众 Bob 应收到放入物品后的 set_entity_data 帧"
    );

    // 空手连续右键 8 次：旋转 0..7 循环（每次 +1，45°/档）。
    let _ = world.handle_inbound_for(&alice, &creative_slot_frame(36, &ItemStack::empty()));
    for expected in 1..=8_i32 {
        let rotated = world.handle_inbound_for(&alice, &interact_frame(frame_entity_id, 0));
        let (_, fields) = parse_set_entity_data_payload(
            frames_named(&rotated, PACKET_SET_ENTITY_DATA)[0],
        )
        .unwrap();
        assert_eq!(
            fields
                .iter()
                .find(|f| f.index == ENTITY_DATA_INDEX_FRAME_ROTATION)
                .unwrap()
                .value,
            vec![(expected % 8) as u8],
            "rotation 第 {expected} 次右键"
        );
        assert_eq!(
            fields
                .iter()
                .find(|f| f.index == ENTITY_DATA_INDEX_FRAME_ITEM)
                .unwrap()
                .value,
            vec![1, 1, 0, 0],
            "旋转不改变框内物品"
        );
    }
    // 重连补发应反映实体表中的最新状态（rotation 回到 0）。
    let reconnect = world.spawn_frames_for(&alice, "Alice");
    let mut saw_updated = false;
    for payload in frames_named(&reconnect, PACKET_SET_ENTITY_DATA) {
        if let Some((id, fields)) = parse_set_entity_data_payload(payload)
            && id == frame_entity_id
        {
            assert!(fields.iter().any(|f| f.index == ENTITY_DATA_INDEX_FRAME_ROTATION
                && f.value == vec![0]));
            saw_updated = true;
        }
    }
    assert!(saw_updated, "实体表应保存旋转后的展示框状态");

    // 攻击展示框：掉落内物品（苹果）+ 展示框本体，实体表移除并发 remove_frame。
    let hit = world.handle_inbound_for(&alice, &attack_frame(frame_entity_id));
    let removes = frames_named(&hit, PACKET_REMOVE_ENTITIES);
    assert_eq!(removes.len(), 1);
    assert_eq!(remove_payload_entity_id(removes[0]), frame_entity_id);
    let drops: Vec<ItemStack> = frames_named(&hit, PACKET_SET_ENTITY_DATA)
        .into_iter()
        .filter_map(optional_drop_stack)
        .collect();
    assert_eq!(drops.len(), 2, "应掉落框内石头与展示框本体");
    assert!(drops.iter().any(|s| s.item == Registry::get().item_id("minecraft:stone").unwrap() && s.count == 1));
    assert!(drops.iter().any(|s| s.item == Registry::get().item_id("minecraft:item_frame").unwrap() && s.count == 1));
    assert_eq!(frames_named(&hit, PACKET_ADD_ENTITY).len(), 2);

    // 实体表与 remove_frame 一致：重连不再补发该展示框。
    let after = world.spawn_frames_for(&alice, "Alice");
    assert!(
        !frames_named(&after, PACKET_ADD_ENTITY).iter().any(|p| {
            qexed_play_world::world::paintings::parse_add_entity_payload(p)
                .is_some_and(|f| f.entity_id == frame_entity_id)
        }),
        "击落后实体表应移除展示框"
    );
    // flush_hanging_views 应向观众补发 remove_frame。
    let bob_after = world.on_tick_for(&bob, 2);
    assert!(frames_named(&bob_after, PACKET_REMOVE_ENTITIES)
        .iter()
        .any(|p| remove_payload_entity_id(p) == frame_entity_id));
}

#[test]
fn survival_put_consumes_one_and_painting_attack_removes_entity() {
    let world = test_world();
    let alice = Uuid::from_u128(9304);
    let bob = Uuid::from_u128(9305);
    let _ = world.spawn_frames_for(&alice, "Alice");
    let _ = world.spawn_frames_for(&bob, "Bob");
    world.set_operator_for(Some(alice), "Alice", true);

    // 1×1 独立墙：放置发光展示框，生存模式放入物品扣 1 件。
    build_wall(&world, &[(12, 64, 11)]);
    let _ = world.handle_inbound_for(&alice, &held_stack_frame(36, "minecraft:glow_item_frame", 1));
    let placed = use_item_on(&world, &alice, (12, 64, 11), 3, 10);
    let add = qexed_play_world::world::paintings::parse_add_entity_payload(
        frames_named(&placed, PACKET_ADD_ENTITY)[0],
    )
    .unwrap();
    assert_eq!(add.type_id, DecorationKind::GlowItemFrame.entity_type_id());
    let glow_id = add.entity_id;

    set_survival(&world, &alice);
    assert!(world.give_item_for(&alice, 0, "minecraft:gold_ingot", 2, None));
    let put = world.handle_inbound_for(&alice, &interact_frame(glow_id, 0));
    assert_eq!(frames_named(&put, PACKET_SET_ENTITY_DATA).len(), 1);
    assert!(frames_named(&put, PACKET_SOUND).iter().any(|p| p
        .windows("entity.glow_item_frame.add_item".len())
        .any(|w| w == b"entity.glow_item_frame.add_item")));
    let slot_frames = frames_named(&put, PACKET_CONTAINER_SET_SLOT);
    assert_eq!(slot_frames.len(), 1);
    assert_eq!(decode_container_slot(slot_frames[0]).1.count, 1);
    assert_eq!(world.session_snapshot(&alice).unwrap().inventory.get(0).count, 1);

    // 画：单格墙只能放下 1×1 画布；攻击后立即移除并发 remove_frame + 画布掉落。
    build_wall(&world, &[(13, 64, 13)]);
    let _ = world.handle_inbound_for(
        &alice,
        &frame(
            SERVERBOUND_CHANGE_GAME_MODE,
            &{
                let mut b = Vec::new();
                write_varint(&mut b, 1);
                b
            },
        ),
    );
    let _ = world.handle_inbound_for(&alice, &held_stack_frame(36, "minecraft:painting", 1));
    let placed_painting = use_item_on(&world, &alice, (13, 64, 13), 3, 11);
    let painting_add = qexed_play_world::world::paintings::parse_add_entity_payload(
        frames_named(&placed_painting, PACKET_ADD_ENTITY)[0],
    )
    .unwrap();
    assert_eq!(painting_add.type_id, DecorationKind::Painting.entity_type_id());
    let painting_id = painting_add.entity_id;

    let hit = world.handle_inbound_for(&alice, &attack_frame(painting_id));
    let removes = frames_named(&hit, PACKET_REMOVE_ENTITIES);
    assert_eq!(removes.len(), 1);
    assert_eq!(remove_payload_entity_id(removes[0]), painting_id);
    let painting_item = Registry::get().item_id("minecraft:painting").unwrap();
    assert!(
        frames_named(&hit, PACKET_SET_ENTITY_DATA)
            .into_iter()
            .filter_map(optional_drop_stack)
            .any(|s| s.item == painting_item && s.count == 1),
        "画击落应掉落画物品"
    );
    let bob_frames = world.on_tick_for(&bob, 3);
    assert!(frames_named(&bob_frames, PACKET_REMOVE_ENTITIES)
        .iter()
        .any(|p| remove_payload_entity_id(p) == painting_id));
}
