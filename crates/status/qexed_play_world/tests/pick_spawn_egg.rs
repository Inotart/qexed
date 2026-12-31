//! 26.4.1（协议 779）中键拾取与刷怪蛋集成测试。
//!
//! 覆盖：普通/带属性方块拾取与 `block_state` 组件编码、方块实体 NBT 携带与重新放置、
//! 生物拾取刷怪蛋、非创造模式不发放物品、刷怪蛋 UseItemOn/UseItem 生成与消耗语义、
//! 89 个刷怪蛋物品→实体映射全量往返。

use std::collections::HashMap;
use std::sync::Arc;

use bytes::BytesMut;
use qexed_nbt::Tag;
use qexed_packet::net_types::GameProfile;
use qexed_packet::PacketReader;
use qexed_play_world::block_entities::{BlockEntity, TYPE_CHEST, TYPE_FURNACE, TYPE_SIGN};
use qexed_play_world::codec::{
    container_set_slot_payload, inventory_to_menu_slot, pack_block_pos, read_varint, write_varint,
    PACKET_ADD_ENTITY, PACKET_CONTAINER_SET_SLOT, PACKET_SET_HELD_SLOT,
    SERVERBOUND_CHANGE_GAME_MODE, SERVERBOUND_PICK_ITEM_FROM_BLOCK,
    SERVERBOUND_PICK_ITEM_FROM_ENTITY, SERVERBOUND_SET_CARRIED_ITEM,
    SERVERBOUND_SET_CREATIVE_MODE_SLOT, SERVERBOUND_USE_ITEM, SERVERBOUND_USE_ITEM_ON,
};
use qexed_play_world::furnace::FurnaceState;
use qexed_play_world::player::EntityDataComponent;
use qexed_play_world::world::spawn_egg::{
    SPAWN_EGG_ENTITIES, entity_data_custom_name, spawn_egg_entity,
    spawn_egg_item_for_entity_type,
};
use qexed_play_world::{GameMode, ItemStack, PlayWorld, Registry, ReplyFrames};
use qexed_plugin::{PluginManager, StaticLoader};
use qexed_world_plugin::VanillaWorldPlugin;
use uuid::Uuid;

const DIM: &str = "qexed:pick_spawn_egg_test";
static TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn test_root(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "qexed_pick_egg_{}_{}_{}",
        name,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn manager_with_vanilla() -> PluginManager {
    let root = test_root("manager");
    let loader = StaticLoader::new();
    loader
        .register_builtin(VanillaWorldPlugin::manifest(), || {
            Box::new(VanillaWorldPlugin::new())
        })
        .expect("valid builtin manifest");
    let mut manager = PluginManager::new(root.clone());
    manager.add_loader(Box::new(loader));
    let report = manager.load_all(&root.join("plugins")).clone();
    assert!(!report.has_errors(), "unexpected failures: {:?}", report.failures);
    manager
}

fn profile(id: u128, name: &str) -> GameProfile {
    GameProfile {
        uuid: Uuid::from_u128(id),
        username: name.to_string(),
        properties: Vec::new(),
    }
}

fn frame(id: i32, body: &[u8]) -> BytesMut {
    let mut out = Vec::with_capacity(body.len() + 5);
    write_varint(&mut out, id);
    out.extend_from_slice(body);
    BytesMut::from(&out[..])
}

fn setup() -> (Arc<PlayWorld>, Uuid) {
    let manager = manager_with_vanilla();
    let world = PlayWorld::with_save_dir(manager.core(), 0, None);
    let alice = profile(0x51_0001, "Alice");
    let _ = world.spawn_frames_for(&alice.uuid, &alice.username);
    let _ = world.switch_dimension_for(&alice.uuid, DIM);
    let _ = set_mode(&world, &alice.uuid, GameMode::Creative);
    (world, alice.uuid)
}

fn set_mode(world: &PlayWorld, uuid: &Uuid, mode: GameMode) -> ReplyFrames {
    let mut body = Vec::new();
    write_varint(&mut body, mode.as_u8() as i32);
    world.handle_inbound_for(uuid, &frame(SERVERBOUND_CHANGE_GAME_MODE, &body))
}

fn id(registry: &Registry, name: &str) -> u32 {
    registry.item_id(name).unwrap_or_else(|| panic!("missing item {name}"))
}

fn state(registry: &Registry, name: &str) -> u32 {
    registry
        .block_state_id(name)
        .unwrap_or_else(|| panic!("missing block state {name}"))
}

fn pick_block(pos: (i32, i32, i32), include_data: bool) -> BytesMut {
    let mut body = Vec::new();
    body.extend_from_slice(&pack_block_pos(pos.0, pos.1, pos.2).to_be_bytes());
    body.push(u8::from(include_data));
    frame(SERVERBOUND_PICK_ITEM_FROM_BLOCK, &body)
}

fn pick_entity(entity_id: i32, include_data: bool) -> BytesMut {
    let mut body = Vec::new();
    write_varint(&mut body, entity_id);
    body.push(u8::from(include_data));
    frame(SERVERBOUND_PICK_ITEM_FROM_ENTITY, &body)
}

fn use_item_on(pos: (i32, i32, i32), direction: u8, sequence: i32) -> BytesMut {
    let mut body = Vec::new();
    write_varint(&mut body, 0); // main hand
    body.extend_from_slice(&pack_block_pos(pos.0, pos.1, pos.2).to_be_bytes());
    body.push(direction);
    for _ in 0..3 {
        body.extend_from_slice(&0.5_f32.to_bits().to_be_bytes());
    }
    body.push(0);
    body.push(0);
    write_varint(&mut body, sequence);
    frame(SERVERBOUND_USE_ITEM_ON, &body)
}

fn use_item(yaw: f32, pitch: f32, sequence: i32) -> BytesMut {
    let mut body = Vec::new();
    write_varint(&mut body, 0);
    write_varint(&mut body, sequence);
    body.extend_from_slice(&yaw.to_bits().to_be_bytes());
    body.extend_from_slice(&pitch.to_bits().to_be_bytes());
    frame(SERVERBOUND_USE_ITEM, &body)
}

fn set_creative_slot_raw(world: &PlayWorld, uuid: &Uuid, menu_slot: i16, item: Option<(u32, i32)>) {
    let mut body = Vec::new();
    body.extend_from_slice(&menu_slot.to_be_bytes());
    match item {
        Some((item, count)) => {
            write_varint(&mut body, count);
            write_varint(&mut body, item as i32);
            write_varint(&mut body, 0);
            write_varint(&mut body, 0);
        }
        None => write_varint(&mut body, 0),
    }
    let _ = world.handle_inbound_for(uuid, &frame(SERVERBOUND_SET_CREATIVE_MODE_SLOT, &body));
}

fn set_carried(world: &PlayWorld, uuid: &Uuid, slot: i16) {
    let _ = world.handle_inbound_for(
        uuid,
        &frame(SERVERBOUND_SET_CARRIED_ITEM, &slot.to_be_bytes()),
    );
}

fn clear_inventory(world: &PlayWorld, uuid: &Uuid) {
    set_mode(world, uuid, GameMode::Creative);
    for slot in 36..=44i16 {
        set_creative_slot_raw(world, uuid, slot, None);
    }
    // 清空主背包（菜单槽 9..35）。
    for slot in 9..=35i16 {
        set_creative_slot_raw(world, uuid, slot, None);
    }
    set_carried(world, uuid, 0);
}

fn has_frame(frames: &ReplyFrames, name: &'static str) -> bool {
    frames.iter().any(|(frame_name, _)| *frame_name == name)
}

struct DecodedSlot {
    slot: i16,
    count: i32,
    item: u32,
    block_state: Option<Vec<(String, String)>>,
    block_entity_data: Option<(i32, Tag)>,
    entity_data: Option<(i32, Tag)>,
}

fn read_protocol_string(bytes: &[u8], pos: &mut usize) -> String {
    let len = read_varint(bytes, pos).expect("string len") as usize;
    let text = std::str::from_utf8(&bytes[*pos..*pos + len])
        .expect("utf8")
        .to_string();
    *pos += len;
    text
}

fn read_nbt(bytes: &[u8], pos: &mut usize) -> Tag {
    let mut slice = &bytes[*pos..];
    let before = slice.len();
    let mut reader = PacketReader::new(&mut slice);
    let tag = reader.deserialize::<Tag>().expect("component NBT");
    *pos += before - slice.len();
    tag
}

fn decode_slot_payload(payload: &[u8]) -> DecodedSlot {
    let mut pos = 0;
    let _window = read_varint(payload, &mut pos).unwrap();
    let _state = read_varint(payload, &mut pos).unwrap();
    let slot = i16::from_be_bytes([payload[pos], payload[pos + 1]]);
    pos += 2;
    let count = read_varint(payload, &mut pos).unwrap();
    if count <= 0 {
        return DecodedSlot {
            slot,
            count: 0,
            item: 0,
            block_state: None,
            block_entity_data: None,
            entity_data: None,
        };
    }
    let item = read_varint(payload, &mut pos).unwrap() as u32;
    let added = read_varint(payload, &mut pos).unwrap();
    let removed = read_varint(payload, &mut pos).unwrap();
    assert_eq!(removed, 0);
    let mut block_state = None;
    let mut block_entity_data = None;
    let mut entity_data = None;
    for _ in 0..added {
        let component = read_varint(payload, &mut pos).unwrap();
        match component {
            79 => {
                let len = read_varint(payload, &mut pos).unwrap();
                let mut props = Vec::new();
                for _ in 0..len {
                    let key = read_protocol_string(payload, &mut pos);
                    let value = read_protocol_string(payload, &mut pos);
                    props.push((key, value));
                }
                block_state = Some(props);
            }
            63 => {
                let type_id = read_varint(payload, &mut pos).unwrap();
                let nbt = read_nbt(payload, &mut pos);
                block_entity_data = Some((type_id, nbt));
            }
            61 => {
                let type_id = read_varint(payload, &mut pos).unwrap();
                let nbt = read_nbt(payload, &mut pos);
                entity_data = Some((type_id, nbt));
            }
            other => panic!("unexpected component id {other}"),
        }
    }
    DecodedSlot {
        slot,
        count,
        item,
        block_state,
        block_entity_data,
        entity_data,
    }
}

fn first_slot_frame(frames: &ReplyFrames, slot: i16) -> Option<DecodedSlot> {
    frames
        .iter()
        .filter(|(name, _)| *name == PACKET_CONTAINER_SET_SLOT)
        .map(|(_, payload)| decode_slot_payload(payload))
        .find(|decoded| decoded.slot == slot)
}

/// 原版 `Inventory.addAndPickItem` 优先把拾取物放进当前选中槽起环形查找的首个空快捷栏槽，
/// 因此连续拾取不同组件/物品时，同步帧的槽位随 `selected` 变化而非固定为 36。
fn selected_slot_frame(frames: &ReplyFrames, world: &PlayWorld, uuid: &Uuid) -> Option<DecodedSlot> {
    let selected = world.session_snapshot(uuid)?.inventory.selected_index();
    first_slot_frame(frames, inventory_to_menu_slot(selected))
}

fn decode_add_entity(payload: &[u8]) -> (i32, i32, f64, f64, f64) {
    let mut pos = 0;
    let entity_id = read_varint(payload, &mut pos).unwrap();
    pos += 16;
    let type_id = read_varint(payload, &mut pos).unwrap();
    let x = f64::from_be_bytes(payload[pos..pos + 8].try_into().unwrap());
    pos += 8;
    let y = f64::from_be_bytes(payload[pos..pos + 8].try_into().unwrap());
    pos += 8;
    let z = f64::from_be_bytes(payload[pos..pos + 8].try_into().unwrap());
    (entity_id, type_id, x, y, z)
}

fn player_feet(world: &PlayWorld, uuid: &Uuid) -> (i32, i32, i32) {
    let pos = world.session_snapshot(uuid).unwrap().position;
    (pos.0.floor() as i32, pos.1.floor() as i32, pos.2.floor() as i32)
}

#[test]
fn creative_pick_block_state_and_component_encoding() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (world, alice) = setup();
    let r = Registry::get();
    let (px, py, pz) = player_feet(&world, &alice);
    let stairs_pos = (px + 1, py, pz);
    let stairs_name = "minecraft:oak_stairs[facing=east,half=bottom,shape=straight,waterlogged=false]";
    world.set_block_in(DIM, stairs_pos.0, stairs_pos.1, stairs_pos.2, state(r, stairs_name));

    let frames = world.handle_inbound_for(&alice, &pick_block(stairs_pos, false));
    assert!(has_frame(&frames, PACKET_SET_HELD_SLOT));
    assert!(has_frame(&frames, PACKET_CONTAINER_SET_SLOT));
    let snapshot = world.session_snapshot(&alice).unwrap();
    let stack = snapshot.inventory.selected_stack();
    assert_eq!(stack.item, id(r, "minecraft:oak_stairs"));
    assert_eq!(stack.count, 1);
    assert!(stack.block_state.contains(&("facing".into(), "east".into())));
    assert!(stack.block_state.contains(&("half".into(), "bottom".into())));
    let decoded = selected_slot_frame(&frames, &world, &alice).expect("hotbar 0 slot frame");
    assert_eq!(decoded.item, id(r, "minecraft:oak_stairs"));
    assert_eq!(decoded.count, 1);
    let encoded_props = decoded.block_state.expect("block_state component");
    assert!(decoded.entity_data.is_none());
    assert!(encoded_props.contains(&("facing".to_string(), "east".to_string())));
    assert!(encoded_props.contains(&("half".to_string(), "bottom".to_string())));

    // 带轴向的原木状态同样被拾取为 block_state 组件。
    let log_pos = (px, py, pz + 1);
    world.set_block_in(
        DIM,
        log_pos.0,
        log_pos.1,
        log_pos.2,
        state(r, "minecraft:oak_log[axis=x]"),
    );
    let frames = world.handle_inbound_for(&alice, &pick_block(log_pos, false));
    let snapshot = world.session_snapshot(&alice).unwrap();
    let stack = snapshot.inventory.selected_stack();
    assert_eq!(stack.item, id(r, "minecraft:oak_log"));
    assert!(stack.block_state.contains(&("axis".into(), "x".into())));
    let decoded = selected_slot_frame(&frames, &world, &alice).expect("log slot frame");
    assert!(decoded
        .block_state
        .expect("log block_state")
        .contains(&("axis".to_string(), "x".to_string())));

    // 门的属性（facing/hinge/open）保留。
    let door_state = "minecraft:oak_door[facing=north,half=lower,hinge=right,open=false,powered=false]";
    let door_pos = (px + 1, py + 1, pz + 1);
    world.set_block_in(DIM, door_pos.0, door_pos.1, door_pos.2, state(r, door_state));
    let frames = world.handle_inbound_for(&alice, &pick_block(door_pos, false));
    let snapshot = world.session_snapshot(&alice).unwrap();
    let stack = snapshot.inventory.selected_stack();
    assert_eq!(stack.item, id(r, "minecraft:oak_door"));
    assert!(stack.block_state.contains(&("hinge".into(), "right".into())));
    assert!(selected_slot_frame(&frames, &world, &alice).is_some());

    // 没有物品的方块（空气/水）与无目标地址不修改背包。
    let before = world.session_snapshot(&alice).unwrap().inventory.slots;
    let water_pos = (px + 2, py, pz + 1);
    world.set_block_in(DIM, water_pos.0, water_pos.1, water_pos.2, state(r, "minecraft:water[level=0]"));
    let frames = world.handle_inbound_for(&alice, &pick_block(water_pos, false));
    assert!(frames.is_empty());
    assert_eq!(world.session_snapshot(&alice).unwrap().inventory.slots, before);
}

#[test]
fn creative_pick_block_entity_nbt_and_replace_restores_data() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (world, alice) = setup();
    let r = Registry::get();
    let (px, py, pz) = player_feet(&world, &alice);
    let chest_pos = (px + 1, py, pz);
    world.set_block_in(
        DIM,
        chest_pos.0,
        chest_pos.1,
        chest_pos.2,
        state(r, "minecraft:chest[facing=north,type=single,waterlogged=false]"),
    );
    let mut chest = BlockEntity::chest(chest_pos.0, chest_pos.1, chest_pos.2, 27, Some("Loot Chest"));
    let mut items = vec![ItemStack::empty(); 27];
    items[2] = ItemStack::new(id(r, "minecraft:diamond"), 7);
    chest.set_items(&items, r);
    let _ = world.set_block_entity(DIM, chest);

    // includeData=true 携带 block_entity_data 组件；无数据版本不携带。
    let no_data = world.handle_inbound_for(&alice, &pick_block(chest_pos, false));
    assert!(selected_slot_frame(&no_data, &world, &alice)
        .expect("chest slot")
        .block_entity_data
        .is_none());

    let frames = world.handle_inbound_for(&alice, &pick_block(chest_pos, true));
    let snapshot = world.session_snapshot(&alice).unwrap();
    let stack = snapshot.inventory.selected_stack();
    assert_eq!(stack.item, id(r, "minecraft:chest"));
    let component = stack.block_entity_data.clone().expect("block_entity_data");
    assert_eq!(component.type_id, TYPE_CHEST);
    let Tag::Compound(map) = &component.nbt else {
        panic!("chest block entity data must be compound");
    };
    assert!(map.contains_key("Items") && map.contains_key("CustomName"));
    assert!(!map.contains_key("id") && !map.contains_key("x") && !map.contains_key("z"));
    let decoded = selected_slot_frame(&frames, &world, &alice).expect("chest slot frame");
    let (type_id, nbt) = decoded.block_entity_data.expect("wire block_entity_data");
    assert_eq!(type_id, TYPE_CHEST);
    let Tag::Compound(wire_map) = &nbt else {
        panic!("wire block entity NBT must be compound");
    };
    assert!(wire_map.contains_key("Items") && wire_map.contains_key("CustomName"));
    let props = decoded.block_state.expect("chest block_state");
    assert!(props.contains(&("facing".to_string(), "north".to_string())));

    // 告示牌与熔炉同样携带 NBT。
    let sign_pos = (px + 1, py, pz + 1);
    world.set_block_in(
        DIM,
        sign_pos.0,
        sign_pos.1,
        sign_pos.2,
        state(r, "minecraft:oak_sign[rotation=0,waterlogged=false]"),
    );
    let mut sign = BlockEntity::sign(sign_pos.0, sign_pos.1, sign_pos.2);
    sign.set_sign_lines(["第一行".into(), "第二行".into(), String::new(), String::new()]);
    let _ = world.set_block_entity(DIM, sign);
    let _ = world.handle_inbound_for(&alice, &pick_block(sign_pos, true));
    let sign_stack = world.session_snapshot(&alice).unwrap().inventory.selected_stack();
    assert_eq!(sign_stack.item, id(r, "minecraft:oak_sign"));
    let sign_component = sign_stack.block_entity_data.expect("sign nbt");
    assert_eq!(sign_component.type_id, TYPE_SIGN);
    let Tag::Compound(sign_map) = &sign_component.nbt else {
        panic!("sign NBT");
    };
    assert!(sign_map.contains_key("front_text") || sign_map.contains_key("Text1"));

    let furnace_pos = (px + 1, py, pz + 2);
    world.set_block_in(
        DIM,
        furnace_pos.0,
        furnace_pos.1,
        furnace_pos.2,
        state(r, "minecraft:furnace[facing=north,lit=false]"),
    );
    let mut furnace = BlockEntity::furnace(furnace_pos.0, furnace_pos.1, furnace_pos.2, Some("Smelter"));
    let furnace_state = FurnaceState {
        input: ItemStack::new(id(r, "minecraft:raw_iron"), 3),
        fuel: ItemStack::new(id(r, "minecraft:coal"), 2),
        output: ItemStack::new(id(r, "minecraft:iron_ingot"), 1),
        burn_time: 432,
        burn_time_total: 1600,
        cook_time: 55,
        cook_time_total: 200,
    };
    furnace.set_furnace_state(&furnace_state, r);
    let _ = world.set_block_entity(DIM, furnace);
    let _ = world.handle_inbound_for(&alice, &pick_block(furnace_pos, true));
    let furnace_stack = world.session_snapshot(&alice).unwrap().inventory.selected_stack();
    assert_eq!(furnace_stack.item, id(r, "minecraft:furnace"));
    let furnace_component = furnace_stack.block_entity_data.expect("furnace nbt");
    assert_eq!(furnace_component.type_id, TYPE_FURNACE);
    let Tag::Compound(furnace_map) = &furnace_component.nbt else {
        panic!("furnace NBT");
    };
    assert!(furnace_map.contains_key("Items") && furnace_map.contains_key("BurnTime"));

    // 重新放置箱子：block_state + block_entity_data 组件均生效。
    // 主世界允许玩家放置（自定义维度受编辑区域保护默认拒绝玩家放置）。
    let _ = world.handle_inbound_for(&alice, &pick_block(chest_pos, true));
    let _ = world.switch_dimension_for(&alice, qexed_play_world::OVERWORLD);
    let (ox, oy, oz) = player_feet(&world, &alice);
    let support = (ox + 2, oy - 1, oz);
    let target = (ox + 2, oy, oz);
    world.set_block_in(
        qexed_play_world::OVERWORLD,
        support.0,
        support.1,
        support.2,
        state(r, "minecraft:stone"),
    );
    world.set_block_in(
        qexed_play_world::OVERWORLD,
        target.0,
        target.1,
        target.2,
        state(r, "minecraft:air"),
    );
    let place_frames = world.handle_inbound_for(&alice, &use_item_on(support, 1, 77));
    let placed_state = world
        .get_block_in(qexed_play_world::OVERWORLD, target.0, target.1, target.2)
        .and_then(|id| r.block_state_name(id))
        .unwrap_or("");
    assert!(
        placed_state.starts_with("minecraft:chest") && placed_state.contains("facing=north"),
        "placed state = {placed_state}"
    );
    let restored = world
        .block_entity(qexed_play_world::OVERWORLD, target.0, target.1, target.2)
        .expect("placed chest block entity");
    assert_eq!(restored.custom_name().as_deref(), Some("Loot Chest"));
    assert_eq!(restored.items(r)[2], ItemStack::new(id(r, "minecraft:diamond"), 7));
    assert!(
        place_frames.iter().any(|(name, _)| *name == "minecraft:block_entity_data"),
        "re-place should sync block_entity_data"
    );
}

#[test]
fn creative_pick_entity_returns_spawn_egg_and_non_creative_is_noop() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (world, alice) = setup();
    let r = Registry::get();
    let (px, py, pz) = player_feet(&world, &alice);
    let support = (px + 2, py - 1, pz);
    world.set_block_in(DIM, support.0, support.1, support.2, state(r, "minecraft:stone"));

    // 用刷怪蛋生成僵尸/嘎枝，再从空背包拾取对应实体得到刷怪蛋。
    clear_inventory(&world, &alice);
    let mut last_entity_id = 0;
    for (index, (egg_name, expected_type)) in [
        ("minecraft:zombie_spawn_egg", 156),
        ("minecraft:creaking_spawn_egg", 31),
    ]
    .into_iter()
    .enumerate()
    {
        let support = (px + 2 + index as i32, py - 1, pz);
        world.set_block_in(DIM, support.0, support.1, support.2, state(r, "minecraft:stone"));
        set_creative_slot_raw(&world, &alice, 36, Some((id(r, egg_name), 1)));
        set_carried(&world, &alice, 0);
        let spawn_frames =
            world.handle_inbound_for(&alice, &use_item_on(support, 1, 10 + index as i32));
        let (entity_id, type_id, _, _, _) = spawn_frames
            .iter()
            .find_map(|(name, payload)| {
                (*name == PACKET_ADD_ENTITY).then(|| decode_add_entity(payload))
            })
            .expect("spawn egg add_entity");
        assert_eq!(type_id, expected_type);
        last_entity_id = entity_id;

        set_creative_slot_raw(&world, &alice, 36, None);
        set_carried(&world, &alice, 0);
        let pick_frames = world.handle_inbound_for(&alice, &pick_entity(entity_id, false));
        assert!(has_frame(&pick_frames, PACKET_SET_HELD_SLOT));
        assert!(has_frame(&pick_frames, PACKET_CONTAINER_SET_SLOT));
        let snapshot = world.session_snapshot(&alice).unwrap();
        let stack = snapshot.inventory.selected_stack();
        assert_eq!(stack.item, id(r, egg_name));
        let decoded = first_slot_frame(&pick_frames, 36).expect("picked egg slot frame");
        assert_eq!(decoded.item, id(r, egg_name));
        assert_eq!(decoded.count, 1);
    }

    // 非创造模式：空背包拾取方块/实体不发放物品、不改槽位。
    let dirt_pos = (px - 1, py, pz);
    world.set_block_in(DIM, dirt_pos.0, dirt_pos.1, dirt_pos.2, state(r, "minecraft:dirt"));
    clear_inventory(&world, &alice);
    set_mode(&world, &alice, GameMode::Survival);
    let block_pick = world.handle_inbound_for(&alice, &pick_block(dirt_pos, false));
    assert!(!has_frame(&block_pick, PACKET_CONTAINER_SET_SLOT));
    let entity_pick = world.handle_inbound_for(&alice, &pick_entity(last_entity_id, false));
    assert!(!has_frame(&entity_pick, PACKET_CONTAINER_SET_SLOT));
    let snapshot = world.session_snapshot(&alice).unwrap();
    assert!(snapshot.inventory.slots.iter().all(ItemStack::is_empty));
    assert_eq!(snapshot.inventory.selected_index(), 0);
}

#[test]
fn spawn_egg_use_on_use_item_and_consumption() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (world, alice) = setup();
    let r = Registry::get();
    let (px, py, pz) = player_feet(&world, &alice);
    clear_inventory(&world, &alice);

    let cow_egg = id(r, "minecraft:cow_spawn_egg");
    let support = (px + 2, py - 1, pz);
    world.set_block_in(DIM, support.0, support.1, support.2, state(r, "minecraft:stone"));
    set_creative_slot_raw(&world, &alice, 36, Some((cow_egg, 2)));
    set_carried(&world, &alice, 0);

    // 创造模式：UseItemOn 在点击面上方生成，不消耗物品。
    let frames = world.handle_inbound_for(&alice, &use_item_on(support, 1, 21));
    let (cow_id, type_id, x, y, z) = frames
        .iter()
        .find_map(|(name, payload)| {
            (*name == PACKET_ADD_ENTITY).then(|| decode_add_entity(payload))
        })
        .expect("creative spawn add_entity");
    assert_eq!(type_id, 30);
    assert_eq!((x, y, z), (support.0 as f64 + 0.5, py as f64, pz as f64 + 0.5));
    let mob = world
        .spawned_mobs_snapshot()
        .into_iter()
        .find(|mob| mob.entity_id == cow_id)
        .expect("cow in world");
    assert_eq!(mob.entity_type, 30);
    assert_eq!(mob.dimension, DIM);
    assert!((mob.x - (px as f64 + 2.5)).abs() < 1e-9);
    assert!((mob.y - py as f64).abs() < 1e-9);
    assert!((mob.z - (pz as f64 + 0.5)).abs() < 1e-9);
    let snapshot = world.session_snapshot(&alice).unwrap();
    assert_eq!(snapshot.inventory.get(0).count, 2, "creative must not consume");

    // 生存模式：生成成功消耗 1 个并同步选中槽。
    set_mode(&world, &alice, GameMode::Survival);
    let survival_frames = world.handle_inbound_for(&alice, &use_item_on(support, 1, 22));
    assert!(survival_frames
        .iter()
        .any(|(name, _)| *name == PACKET_ADD_ENTITY));
    let decoded = first_slot_frame(&survival_frames, 36).expect("consumed slot frame");
    assert_eq!(decoded.item, cow_egg);
    assert_eq!(decoded.count, 1);
    let snapshot = world.session_snapshot(&alice).unwrap();
    assert_eq!(snapshot.inventory.get(0).count, 1);

    // UseItem：视线命中液体源方块时在液体方块中心生成（原版 use(SOURCE_ONLY)）。
    let water_pos = (px, py + 1, pz + 2);
    world.set_block_in(
        DIM,
        water_pos.0,
        water_pos.1,
        water_pos.2,
        state(r, "minecraft:water[level=0]"),
    );
    let liquid_frames = world.handle_inbound_for(&alice, &use_item(0.0, 0.0, 23));
    let (_, liquid_type, lx, ly, lz) = liquid_frames
        .iter()
        .find_map(|(name, payload)| {
            (*name == PACKET_ADD_ENTITY).then(|| decode_add_entity(payload))
        })
        .expect("UseItem liquid spawn add_entity");
    assert_eq!(liquid_type, 30);
    assert_eq!(
        (lx, ly, lz),
        (
            px as f64 + 0.5,
            (py + 1) as f64,
            pz as f64 + 2.5
        )
    );
    let snapshot = world.session_snapshot(&alice).unwrap();
    assert!(snapshot.inventory.get(0).is_empty(), "last egg consumed in survival");
}

#[test]
fn spawn_egg_entity_data_component_encodes_and_extracts_custom_name() {
    let r = Registry::get();
    let mut stack = ItemStack::new(id(r, "minecraft:zombie_spawn_egg"), 1);
    let mut nbt_map = HashMap::new();
    nbt_map.insert(
        "CustomName".to_string(),
        Tag::String(Arc::from("测试僵尸")),
    );
    stack.entity_data = Some(EntityDataComponent {
        type_id: 156,
        type_name: "minecraft:zombie".to_string(),
        nbt: Tag::Compound(Arc::new(nbt_map)),
    });
    let payload = container_set_slot_payload(36, &stack);
    let decoded = decode_slot_payload(&payload);
    let (type_id, nbt) = decoded.entity_data.expect("entity_data component");
    assert_eq!(type_id, 156);
    assert_eq!(entity_data_custom_name(&nbt).as_deref(), Some("测试僵尸"));
}

#[test]
fn spawn_egg_mapping_covers_all_registry_entries() {
    let r = Registry::get();
    assert_eq!(SPAWN_EGG_ENTITIES.len(), 89);
    let mut seen = std::collections::HashSet::new();
    for &(egg_name, entity_name, type_id) in &SPAWN_EGG_ENTITIES {
        assert!(seen.insert(egg_name), "duplicate mapping {egg_name}");
        let item_id = r.item_id(egg_name).unwrap_or_else(|| panic!("missing {egg_name}"));
        assert_eq!(
            r.entity_type_id(entity_name),
            Some(type_id),
            "entity id mismatch for {entity_name}"
        );
        assert_eq!(spawn_egg_entity(egg_name), Some((entity_name, type_id)));
        let short = egg_name.strip_prefix("minecraft:").unwrap();
        assert_eq!(spawn_egg_entity(short), Some((entity_name, type_id)));
        assert_eq!(spawn_egg_item_for_entity_type(r, type_id), Some(item_id));
    }
    let mut registry_eggs = 0;
    for item_id in 0..r.item_count() as u32 {
        let Some(info) = r.item(item_id) else {
            continue;
        };
        if info.name.ends_with("_spawn_egg") {
            registry_eggs += 1;
            assert!(
                spawn_egg_entity(info.name).is_some(),
                "unmapped registry spawn egg: {}",
                info.name
            );
        }
    }
    assert_eq!(registry_eggs, SPAWN_EGG_ENTITIES.len());
}
