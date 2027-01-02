// 26.4.1 弓 / 弩 / 钓鱼竿真实使用流程集成测试。
//
// 全程自造 779 入站 `SERVERBOUND_USE_ITEM` 与
// `SERVERBOUND_PLAYER_ACTION(RELEASE_USE_ITEM)` 帧，无 TCP、无虚拟玩家身份，
// 仅使用虚拟玩家 UUID 走 `PlayWorld::handle_inbound_for` / `on_tick_for`。

use std::collections::HashMap;

use bytes::BytesMut;
use qexed_nbt::Tag;
use qexed_play_world::codec::{
    PACKET_ADD_ENTITY, PACKET_CONTAINER_SET_SLOT, PACKET_REMOVE_ENTITIES, PACKET_SET_ENTITY_DATA,
    PACKET_SOUND, SERVERBOUND_CHANGE_GAME_MODE, SERVERBOUND_PLAYER_ACTION,
    SERVERBOUND_SET_CREATIVE_MODE_SLOT, SERVERBOUND_USE_ITEM, pack_block_pos, read_varint,
    write_item_stack_with_components, write_varint,
};
use qexed_play_world::projectiles::{ProjectileKind, ENTITY_ARROW, ENTITY_FISHING_BOBBER};
use qexed_play_world::{
    ChunkData, GameMode, ItemStack, OVERWORLD, PlayWorld, Registry,
};
use qexed_sdk_core::CoreSdk;
use uuid::Uuid;

/// 全局静态状态按 `world_addr` 索引；串行化测试避免堆地址复用导致状态串扰。
static TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

type Frames = Vec<(&'static str, Vec<u8>)>;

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
    for cx in -1..=1 {
        for cz in -1..=1 {
            let chunk = ChunkData::from_nbt(&nbt, world.registry()).unwrap();
            world.insert_chunk_for_tests(OVERWORLD, cx, cz, chunk);
        }
    }
    world
}

fn frame(id: i32, body: &[u8]) -> BytesMut {
    let mut out = Vec::with_capacity(body.len() + 5);
    write_varint(&mut out, id);
    out.extend_from_slice(body);
    BytesMut::from(&out[..])
}

fn named<'a>(frames: &'a Frames, name: &'static str) -> Vec<&'a [u8]> {
    frames
        .iter()
        .filter(|(id, _)| *id == name)
        .map(|(_, payload)| payload.as_slice())
        .collect()
}

fn item_id(name: &str) -> u32 {
    Registry::get().item_id(name).unwrap_or_else(|| panic!("missing item {name}"))
}

fn set_slot(world: &PlayWorld, uuid: &Uuid, slot: i16, stack: &ItemStack) {
    let mut body = Vec::new();
    body.extend_from_slice(&slot.to_be_bytes());
    write_item_stack_with_components(&mut body, stack);
    world.handle_inbound_for(uuid, &frame(SERVERBOUND_SET_CREATIVE_MODE_SLOT, &body));
}

fn set_game_mode(world: &PlayWorld, uuid: &Uuid, mode: i32) {
    let mut body = Vec::new();
    write_varint(&mut body, mode);
    world.handle_inbound_for(uuid, &frame(SERVERBOUND_CHANGE_GAME_MODE, &body));
}

/// 26.4.1 `ServerboundUseItemPacket`：`hand:VarInt + sequence:VarInt + yaw:f32 BE + pitch:f32 BE`。
fn use_item_frame(hand: i32, sequence: i32, yaw: f32, pitch: f32) -> BytesMut {
    let mut body = Vec::new();
    write_varint(&mut body, hand);
    write_varint(&mut body, sequence);
    body.extend_from_slice(&yaw.to_bits().to_be_bytes());
    body.extend_from_slice(&pitch.to_bits().to_be_bytes());
    frame(SERVERBOUND_USE_ITEM, &body)
}

/// 26.4.1 `ServerboundPlayerActionPacket`：`action:VarInt + pos:i64 + direction:u8 + sequence:VarInt`。
/// `RELEASE_USE_ITEM = 6`；传 `action=2` 可覆盖宿主的兼容派发约定。
fn release_use_item_frame(action: i32, sequence: i32) -> BytesMut {
    let mut body = Vec::new();
    write_varint(&mut body, action);
    body.extend_from_slice(&pack_block_pos(0, 0, 0).to_be_bytes());
    body.push(1);
    write_varint(&mut body, sequence);
    frame(SERVERBOUND_PLAYER_ACTION, &body)
}

fn setup_player(world: &PlayWorld, uuid: &Uuid, survival: bool) {
    let _ = world.spawn_frames_for(uuid, "RangedPlayer");
    // 默认即创造模式，可由 SET_CREATIVE_MODE_SLOT 写入背包，再切到目标模式。
    set_game_mode(world, uuid, 1);
    if survival {
        set_game_mode(world, uuid, 0);
    }
}

fn decode_add_entity(payload: &[u8]) -> (i32, i32, i32) {
    let mut pos = 0;
    let entity_id = read_varint(payload, &mut pos).expect("entity id");
    pos += 16; // UUID
    let entity_type = read_varint(payload, &mut pos).expect("entity type");
    pos += 24 + 1 + 3; // x/y/z + movement + rotations
    let data = read_varint(payload, &mut pos).unwrap_or(0);
    (entity_id, entity_type, data)
}

fn sound_names(frames: &Frames) -> Vec<String> {
    named(frames, PACKET_SOUND)
        .into_iter()
        .filter_map(|payload| {
            let mut pos = 0;
            if read_varint(payload, &mut pos) != Some(0) {
                return None;
            }
            let len = read_varint(payload, &mut pos)? as usize;
            std::str::from_utf8(payload.get(pos..pos + len)?)
                .ok()
                .map(str::to_string)
        })
        .collect()
}

fn frame_slot_stack(frames: &Frames) -> Vec<(i16, u32, i32, Vec<i32>)> {
    let mut out = Vec::new();
    for payload in named(frames, PACKET_CONTAINER_SET_SLOT) {
        let mut pos = 0;
        let _container = read_varint(payload, &mut pos);
        let _state = read_varint(payload, &mut pos);
        let slot = i16::from_be_bytes([payload[pos], payload[pos + 1]]);
        pos += 2;
        let count = read_varint(payload, &mut pos).unwrap_or(0);
        let item = read_varint(payload, &mut pos).unwrap_or(0);
        let mut components = Vec::new();
        if let Some(added) = read_varint(payload, &mut pos) {
            let _removed = read_varint(payload, &mut pos);
            for _ in 0..added {
                if let Some(id) = read_varint(payload, &mut pos) {
                    components.push(id);
                }
            }
        }
        out.push((slot, item as u32, count, components));
    }
    out
}

fn enchant(stack: &mut ItemStack, id: &str, level: i32) {
    stack.enchantments.push(qexed_plugin_api::ItemEnchantment {
        id: id.to_string(),
        level,
    });
}

#[test]
fn bow_full_charge_release_spawns_arrow_with_charge_velocity_and_damage() {
    let _guard = TEST_LOCK.lock().unwrap();
    let world = test_world();
    let alice = Uuid::from_u128(0x9001);
    setup_player(&world, &alice, false);
    set_slot(&world, &alice, 36, &ItemStack::new(item_id("minecraft:bow"), 1));
    set_slot(&world, &alice, 35, &ItemStack::new(item_id("minecraft:arrow"), 4));
    set_game_mode(&world, &alice, 0);
    let _ = world.on_tick_for(&alice, 1);

    let pull = world.handle_inbound_for(&alice, &use_item_frame(0, 1, 90.0, 0.0));
    assert!(named(&pull, PACKET_ADD_ENTITY).is_empty());
    assert_eq!(world.bow_pull_elapsed_for(&alice), Some(0));
    for tick in 2..=21 {
        let _ = world.on_tick_for(&alice, tick);
    }
    assert_eq!(world.bow_pull_elapsed_for(&alice), Some(20));

    let fired = world.handle_inbound_for(&alice, &release_use_item_frame(6, 2));
    let adds = named(&fired, PACKET_ADD_ENTITY);
    assert_eq!(adds.len(), 1);
    let (entity_id, entity_type, _) = decode_add_entity(adds[0]);
    assert_eq!(entity_type, ENTITY_ARROW);
    assert_eq!(world.bow_pull_elapsed_for(&alice), None);
    let arrow = world
        .owned_projectile_for_tests(&alice, ProjectileKind::Arrow)
        .expect("arrow entity");
    assert_eq!(arrow.entity_id, entity_id);
    assert!((arrow.vx - 3.0).abs() < 1e-6, "vx={}", arrow.vx);
    assert!((arrow.vy).abs() < 1e-6, "vy={}", arrow.vy);
    assert!((arrow.vz).abs() < 1e-6, "vz={}", arrow.vz);
    assert!(arrow.crit);
    assert_eq!(world.last_ranged_shot_tick_for(&alice), 21, "last shot tick");
    assert!((6.0..=10.0).contains(&arrow.damage), "damage={}", arrow.damage);
    assert_eq!(arrow.kind.gravity(), 0.05);
    assert!(sound_names(&fired).iter().any(|s| s == "minecraft:entity.arrow.shoot"));
    let slots = frame_slot_stack(&fired);
    assert!(slots.iter().any(|&(_, item, _, ref comps)| {
        item == item_id("minecraft:bow") && comps.contains(&3)
    }), "bow damage component should be updated");
}

#[test]
fn bow_partial_charge_and_power_enchantment_scale_velocity_and_damage() {
    let _guard = TEST_LOCK.lock().unwrap();
    let world = test_world();
    let alice = Uuid::from_u128(0x9002);
    setup_player(&world, &alice, false);
    let mut bow = ItemStack::new(item_id("minecraft:bow"), 1);
    enchant(&mut bow, "power", 5);
    set_slot(&world, &alice, 36, &bow);
    set_slot(&world, &alice, 35, &ItemStack::new(item_id("minecraft:arrow"), 2));
    set_game_mode(&world, &alice, 0);
    // 等待攻击冷却完成（p=1.0）再蓄力，避免 0.2+0.8p² 缩放影响力量附魔断言。
    for tick in 1..=25 {
        let _ = world.on_tick_for(&alice, tick);
    }

    let _ = world.handle_inbound_for(&alice, &use_item_frame(0, 1, 0.0, 0.0));
    for tick in 26..=35 {
        let _ = world.on_tick_for(&alice, tick);
    }
    assert_eq!(world.bow_pull_elapsed_for(&alice), Some(10));
    let fired = world.handle_inbound_for(&alice, &release_use_item_frame(6, 2));
    assert_eq!(named(&fired, PACKET_ADD_ENTITY).len(), 1);
    let arrow = world
        .owned_projectile_for_tests(&alice, ProjectileKind::Arrow)
        .expect("arrow entity");
    // getPowerForTime(10) = 1/3 → speed = 1.0, power V → base = 5.0 → ceil(1*5)=5
    assert!((arrow.vz + 1.0).abs() < 1e-6, "vz={}", arrow.vz);
    assert!(!arrow.crit);
    assert_eq!(arrow.damage, 5.0);
}

#[test]
fn bow_creative_mode_does_not_consume_arrows_or_durability() {
    let _guard = TEST_LOCK.lock().unwrap();
    let world = test_world();
    let alice = Uuid::from_u128(0x9003);
    setup_player(&world, &alice, false);
    set_slot(&world, &alice, 36, &ItemStack::new(item_id("minecraft:bow"), 1));
    set_slot(&world, &alice, 35, &ItemStack::new(item_id("minecraft:arrow"), 3));
    let _ = world.on_tick_for(&alice, 1);

    let pull = world.handle_inbound_for(&alice, &use_item_frame(0, 1, 0.0, 0.0));
    assert!(pull.iter().any(|(n, _)| *n == "minecraft:block_changed_ack"), "creative use_item ack, frames={:?}", pull.iter().map(|(n, _)| *n).collect::<Vec<_>>());
    assert_eq!(world.bow_pull_elapsed_for(&alice), Some(0), "creative pull started");
    for tick in 2..=21 {
        let _ = world.on_tick_for(&alice, tick);
    }
    assert_eq!(world.bow_pull_elapsed_for(&alice), Some(20), "creative pull elapsed");
    let fired = world.handle_inbound_for(&alice, &release_use_item_frame(6, 2));
    assert_eq!(named(&fired, PACKET_ADD_ENTITY).len(), 1);
    assert!(frame_slot_stack(&fired).is_empty(), "creative must not send durability patch");
    // 背包中的箭与弓均未变化（通过再次发射确认箭仍存在）。
    let _ = world.handle_inbound_for(&alice, &use_item_frame(0, 3, 0.0, 0.0));
    assert_eq!(world.bow_pull_elapsed_for(&alice), Some(0), "second pull should start");
    for tick in 22..=41 {
        let _ = world.on_tick_for(&alice, tick);
    }
    assert_eq!(world.bow_pull_elapsed_for(&alice), Some(20), "second pull elapsed");
    let second = world.handle_inbound_for(&alice, &release_use_item_frame(6, 4));
    assert_eq!(named(&second, PACKET_ADD_ENTITY).len(), 1);
}

#[test]
fn bow_without_arrows_in_survival_does_not_fire() {
    let _guard = TEST_LOCK.lock().unwrap();
    let world = test_world();
    let alice = Uuid::from_u128(0x9004);
    setup_player(&world, &alice, false);
    set_slot(&world, &alice, 36, &ItemStack::new(item_id("minecraft:bow"), 1));
    set_game_mode(&world, &alice, 0);
    let _ = world.on_tick_for(&alice, 1);

    let pull = world.handle_inbound_for(&alice, &use_item_frame(0, 1, 0.0, 0.0));
    assert!(named(&pull, PACKET_ADD_ENTITY).is_empty());
    assert_eq!(world.bow_pull_elapsed_for(&alice), None);
    let _ = world.on_tick_for(&alice, 2);
    let fired = world.handle_inbound_for(&alice, &release_use_item_frame(6, 2));
    assert!(named(&fired, PACKET_ADD_ENTITY).is_empty());
    assert!(named(&fired, PACKET_SOUND).is_empty());
    assert!(frame_slot_stack(&fired).is_empty());
}

#[test]
fn bow_release_dispatch_supports_legacy_action_2_while_pulling() {
    let _guard = TEST_LOCK.lock().unwrap();
    let world = test_world();
    let alice = Uuid::from_u128(0x9005);
    setup_player(&world, &alice, false);
    set_slot(&world, &alice, 36, &ItemStack::new(item_id("minecraft:bow"), 1));
    set_slot(&world, &alice, 35, &ItemStack::new(item_id("minecraft:arrow"), 2));
    set_game_mode(&world, &alice, 0);
    let _ = world.on_tick_for(&alice, 1);
    let _ = world.handle_inbound_for(&alice, &use_item_frame(0, 1, 180.0, 0.0));
    for tick in 2..=21 {
        let _ = world.on_tick_for(&alice, tick);
    }
    let fired = world.handle_inbound_for(&alice, &release_use_item_frame(2, 2));
    assert_eq!(named(&fired, PACKET_ADD_ENTITY).len(), 1);
    let arrow = world
        .owned_projectile_for_tests(&alice, ProjectileKind::Arrow)
        .expect("arrow entity");
    assert!(arrow.vz > 2.99, "yaw=180 should travel toward +Z: vz={}", arrow.vz);
}

#[test]
fn crossbow_loads_25_ticks_writes_charged_component_then_fires_arrow() {
    let _guard = TEST_LOCK.lock().unwrap();
    let world = test_world();
    let alice = Uuid::from_u128(0x9006);
    setup_player(&world, &alice, false);
    set_slot(&world, &alice, 36, &ItemStack::new(item_id("minecraft:crossbow"), 1));
    set_slot(&world, &alice, 35, &ItemStack::new(item_id("minecraft:arrow"), 3));
    set_game_mode(&world, &alice, 0);
    let _ = world.on_tick_for(&alice, 1);

    let begin = world.handle_inbound_for(&alice, &use_item_frame(0, 1, 0.0, 0.0));
    assert!(named(&begin, PACKET_ADD_ENTITY).is_empty());
    assert!(sound_names(&begin)
        .iter()
        .any(|s| s == "minecraft:item.crossbow.loading_start"));
    let mut charged_frame = None;
    for tick in 2..=26 {
        let frames = world.on_tick_for(&alice, tick);
        if frames
            .iter()
            .any(|(name, payload)| *name == PACKET_CONTAINER_SET_SLOT && payload.contains(&52))
        {
            charged_frame = Some(frames);
        }
    }
    let charged_frames = charged_frame.expect("loading completion must emit charged_projectiles(52)");
    assert!(sound_names(&charged_frames)
        .iter()
        .any(|s| s == "minecraft:item.crossbow.loading_end"));
    assert_eq!(world.crossbow_charged_item_for(&alice), Some(item_id("minecraft:arrow")));

    let fire = world.handle_inbound_for(&alice, &use_item_frame(0, 2, 0.0, 0.0));
    assert_eq!(named(&fire, PACKET_ADD_ENTITY).len(), 1);
    assert_eq!(world.crossbow_charged_item_for(&alice), None);
    let arrow = world
        .owned_projectile_for_tests(&alice, ProjectileKind::Arrow)
        .expect("crossbow arrow");
    assert!((arrow.vz + 3.15).abs() < 1e-6, "vz={}", arrow.vz);
    assert!(arrow.crit);
    assert!((7.0..=11.0).contains(&arrow.damage), "damage={}", arrow.damage);
    assert!(sound_names(&fire)
        .iter()
        .any(|s| s == "minecraft:item.crossbow.shoot"));
}

#[test]
fn crossbow_quick_charge_multishot_and_piercing_apply() {
    let _guard = TEST_LOCK.lock().unwrap();
    let world = test_world();
    let alice = Uuid::from_u128(0x9007);
    setup_player(&world, &alice, false);
    let mut crossbow = ItemStack::new(item_id("minecraft:crossbow"), 1);
    enchant(&mut crossbow, "quick_charge", 3);
    enchant(&mut crossbow, "multishot", 1);
    enchant(&mut crossbow, "piercing", 2);
    set_slot(&world, &alice, 36, &crossbow);
    set_slot(&world, &alice, 35, &ItemStack::new(item_id("minecraft:arrow"), 2));
    set_game_mode(&world, &alice, 0);
    let _ = world.on_tick_for(&alice, 1);

    let _ = world.handle_inbound_for(&alice, &use_item_frame(0, 1, 0.0, 0.0));
    for tick in 2..=11 {
        let _ = world.on_tick_for(&alice, tick);
    }
    assert_eq!(world.crossbow_charged_item_for(&alice), Some(item_id("minecraft:arrow")));
    let fire = world.handle_inbound_for(&alice, &use_item_frame(0, 2, 0.0, 0.0));
    assert_eq!(named(&fire, PACKET_ADD_ENTITY).len(), 3, "multishot fires 3 arrows");
    let arrows = world.projectile_snapshot_for_tests(&alice, ProjectileKind::Arrow);
    assert_eq!(arrows.len(), 3);
    assert!(arrows.iter().all(|a| a.piercing == 2));
    let mut vys: Vec<f64> = arrows.iter().map(|a| a.vy).collect();
    vys.sort_by(|a, b| a.total_cmp(b));
    assert!(
        (vys[0] + 0.547).abs() < 0.01 && vys[1].abs() < 0.01 && (vys[2] - 0.547).abs() < 0.01,
        "multishot ±10° spread: {vys:?}"
    );
    // 耐久消耗 3 点（multishot 每发 1 点）。
    assert!(frame_slot_stack(&fire).iter().any(|&(_, item, _, ref comps)| {
        item == item_id("minecraft:crossbow") && comps.contains(&3)
    }));
}

#[test]
fn fishing_rod_cast_spawns_fishing_bobber_entity_with_owner_attachment() {
    let _guard = TEST_LOCK.lock().unwrap();
    let world = test_world();
    let alice = Uuid::from_u128(0x9008);
    setup_player(&world, &alice, false);
    set_slot(&world, &alice, 36, &ItemStack::new(item_id("minecraft:fishing_rod"), 1));
    let _ = world.on_tick_for(&alice, 1);

    let cast = world.handle_inbound_for(&alice, &use_item_frame(0, 1, 0.0, 10.0));
    let adds = named(&cast, PACKET_ADD_ENTITY);
    assert_eq!(adds.len(), 1);
    let (entity_id, entity_type, data) = decode_add_entity(adds[0]);
    assert_eq!(entity_type, ENTITY_FISHING_BOBBER);
    assert_eq!(Some(entity_id), world.bobber_entity_for(&alice));
    assert!(data > 0, "add_entity.data must be the owner player entity ID");
    assert!(sound_names(&cast)
        .iter()
        .any(|s| s == "minecraft:entity.fishing_bobber.throw"));
    assert!(frame_slot_stack(&cast).is_empty(), "casting does not consume durability");
}

#[test]
fn fishing_rod_retrieve_removes_bobber_and_wears_durability() {
    let _guard = TEST_LOCK.lock().unwrap();
    let world = test_world();
    let alice = Uuid::from_u128(0x9009);
    setup_player(&world, &alice, false);
    set_slot(&world, &alice, 36, &ItemStack::new(item_id("minecraft:fishing_rod"), 1));
    set_game_mode(&world, &alice, 0);
    let _ = world.on_tick_for(&alice, 1);

    let cast = world.handle_inbound_for(&alice, &use_item_frame(0, 1, 0.0, 10.0));
    let entity_id = decode_add_entity(named(&cast, PACKET_ADD_ENTITY)[0]).0;
    let retrieve = world.handle_inbound_for(&alice, &use_item_frame(0, 2, 0.0, 10.0));
    assert_eq!(named(&retrieve, PACKET_REMOVE_ENTITIES).len(), 1);
    let rem = named(&retrieve, PACKET_REMOVE_ENTITIES)[0];
    let mut rp = 0;
    assert_eq!(read_varint(rem, &mut rp), Some(1));
    assert_eq!(read_varint(rem, &mut rp), Some(entity_id));
    assert_eq!(world.bobber_entity_for(&alice), None);
    assert!(sound_names(&retrieve)
        .iter()
        .any(|s| s == "minecraft:entity.fishing_bobber.retrieve"));
    assert!(frame_slot_stack(&retrieve)
        .iter()
        .any(|&(_, item, _, ref comps)| item == item_id("minecraft:fishing_rod") && comps.contains(&3)));
}

#[test]
fn fishing_rod_bite_in_water_grants_loot_xp_and_durability() {
    let _guard = TEST_LOCK.lock().unwrap();
    let world = test_world();
    let alice = Uuid::from_u128(0x900A);
    setup_player(&world, &alice, false);
    set_slot(&world, &alice, 36, &ItemStack::new(item_id("minecraft:fishing_rod"), 1));
    set_game_mode(&world, &alice, 0);
    // 全空气世界的出生高度为 MIN_Y+1 = -63，玩家在 (8.5, -63.0, 8.5)；
    // 先铺 y=-64 固体底面防止水流走，再铺 y=-63/-62 两层水源。
    let stone = Registry::get()
        .block_state_id("minecraft:stone")
        .expect("stone block state");
    let water = Registry::get()
        .block_state_id("minecraft:water[level=0]")
        .expect("water block state");
    for x in 5..=12 {
        for z in 1..=10 {
            assert!(world.set_block_in(OVERWORLD, x, -64, z, stone).is_some());
            assert!(world.set_block_in(OVERWORLD, x, -63, z, water).is_some());
            assert!(world.set_block_in(OVERWORLD, x, -62, z, water).is_some());
        }
    }
    let _ = world.on_tick_for(&alice, 1);

    let cast = world.handle_inbound_for(&alice, &use_item_frame(0, 1, 0.0, 25.0));
    assert_eq!(named(&cast, PACKET_ADD_ENTITY).len(), 1);
    let _ = world.on_tick_for(&alice, 2);
    let dbg = world.bobber_debug_for(&alice);
    assert!(dbg.is_some_and(|(_, _, _, water, _, _)| water > 0), "bobber should be in water: {dbg:?}");
    let mut bit = false;
    for tick in 2..=700 {
        let frames = world.on_tick_for(&alice, tick);
        if world.bobber_biting_for(&alice) {
            assert!(frames.iter().any(|(name, payload)| {
                if *name != PACKET_SET_ENTITY_DATA {
                    return false;
                }
                let mut p = 0;
                let _id = read_varint(payload, &mut p);
                payload.get(p).copied() == Some(9)
            }), "biting must set FishingHook DATA_BITING=9");
            assert!(sound_names(&frames)
                .iter()
                .any(|s| s == "minecraft:entity.fishing_bobber.splash"));
            bit = true;
            break;
        }
    }
    assert!(bit, "bobber should bite within 5..30s in water");
    let retrieve = world.handle_inbound_for(&alice, &use_item_frame(0, 2, 0.0, 25.0));
    assert_eq!(named(&retrieve, PACKET_REMOVE_ENTITIES).len(), 1);
    // 战利品经 add_item/inventory_frames 或 XP 球实体发放。
    let has_reward = !named(&retrieve, PACKET_CONTAINER_SET_SLOT).is_empty()
        || !named(&retrieve, PACKET_ADD_ENTITY).is_empty();
    assert!(has_reward, "biting catch must grant loot or xp orb");
    assert!(frame_slot_stack(&retrieve)
        .iter()
        .any(|&(_, item, _, ref comps)| item == item_id("minecraft:fishing_rod") && comps.contains(&3)));
}

#[test]
fn gameplay_constants_match_26_4_1_bytecode() {
    let _guard = TEST_LOCK.lock().unwrap();
    use qexed_play_world::projectiles::{
        attack_damage_scale, bow_power_for_time, crossbow_charge_ticks, fishing_loot_roll,
    };
    assert!((bow_power_for_time(20) - 1.0).abs() < 1e-6);
    assert_eq!(crossbow_charge_ticks(0), 25);
    assert!((attack_damage_scale(20) - 1.0).abs() < 1e-6);
    assert!(fishing_loot_roll(0x1234, 5, 0).0.is_some());
    assert!(GameMode::Survival.is_survival_like());
    assert_eq!(ENTITY_ARROW, 6);
    assert_eq!(ENTITY_FISHING_BOBBER, 162);
}
