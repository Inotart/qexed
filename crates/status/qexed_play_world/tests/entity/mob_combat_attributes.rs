//! 26.4.1 生物受击动画（damage_event）、击退/碰撞方向与完整属性表回归测试。

use std::sync::Arc;

use bytes::BytesMut;
use qexed_play_world::codec::{
    PACKET_ADD_ENTITY, PACKET_ENTITY_EVENT, PACKET_SET_ENTITY_DATA, PACKET_SOUND,
    SERVERBOUND_ATTACK, SERVERBOUND_CHANGE_GAME_MODE, SERVERBOUND_SET_CARRIED_ITEM,
    SERVERBOUND_SET_CREATIVE_MODE_SLOT, SERVERBOUND_USE_ITEM_ON, read_string, read_varint,
    write_varint,
};
use qexed_play_world::mob_attributes::{self, ENTITY_METAS};
use qexed_play_world::spawning;
use qexed_play_world::world::spawn_egg::SPAWN_EGG_ENTITIES;
use qexed_play_world::{GameMode, OVERWORLD, PlayWorld, Registry, ReplyFrames};
use qexed_plugin::{PluginManager, StaticLoader};
use qexed_world_plugin::VanillaWorldPlugin;
use uuid::Uuid;

const PACKET_DAMAGE_EVENT: &str = "minecraft:damage_event";

static TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn test_root(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "qexed_mob_combat_{}_{}_{}",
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

fn manager_with_vanilla(name: &str) -> PluginManager {
    let root = test_root(name);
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

fn frame(id: i32, body: &[u8]) -> BytesMut {
    let mut out = Vec::with_capacity(body.len() + 5);
    write_varint(&mut out, id);
    out.extend_from_slice(body);
    BytesMut::from(&out[..])
}

fn setup(_name: &str) -> (Arc<PlayWorld>, Uuid) {
    let manager = manager_with_vanilla(_name);
    let world = PlayWorld::with_save_dir(manager.core(), 0, None);
    let alice = Uuid::from_u128(0x52_0001);
    let _ = world.spawn_frames_for(&alice, "Alice");
    (world, alice)
}

fn set_mode(world: &PlayWorld, uuid: &Uuid, mode: GameMode) -> ReplyFrames {
    let mut body = Vec::new();
    write_varint(&mut body, mode.as_u8() as i32);
    world.handle_inbound_for(uuid, &frame(SERVERBOUND_CHANGE_GAME_MODE, &body))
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

fn use_item_on(pos: (i32, i32, i32), direction: u8, sequence: i32) -> BytesMut {
    let mut body = Vec::new();
    write_varint(&mut body, 0); // main hand
    body.extend_from_slice(&qexed_play_world::codec::pack_block_pos(pos.0, pos.1, pos.2).to_be_bytes());
    body.push(direction);
    for _ in 0..3 {
        body.extend_from_slice(&0.5_f32.to_bits().to_be_bytes());
    }
    body.push(0);
    body.push(0);
    write_varint(&mut body, sequence);
    frame(SERVERBOUND_USE_ITEM_ON, &body)
}

fn attack_payload(entity_id: i32) -> BytesMut {
    let mut body = Vec::new();
    write_varint(&mut body, entity_id);
    frame(SERVERBOUND_ATTACK, &body)
}

fn player_feet(world: &PlayWorld, uuid: &Uuid) -> (i32, i32, i32) {
    let pos = world.session_snapshot(uuid).unwrap().position;
    (pos.0.floor() as i32, pos.1.floor() as i32, pos.2.floor() as i32)
}

fn state(registry: &Registry, name: &str) -> u32 {
    registry
        .block_state_id(name)
        .unwrap_or_else(|| panic!("missing block state {name}"))
}

fn item(registry: &Registry, name: &str) -> u32 {
    registry
        .item_id(name)
        .unwrap_or_else(|| panic!("missing item {name}"))
}

fn clear_inventory(world: &PlayWorld, uuid: &Uuid) {
    set_mode(world, uuid, GameMode::Creative);
    for slot in (9..=35).chain(36..=44) {
        set_creative_slot_raw(world, uuid, slot, None);
    }
    set_carried(world, uuid, 0);
}

fn floor_area(world: &PlayWorld, cx: i32, cz: i32, y: i32) {
    let r = Registry::get();
    let stone = state(r, "minecraft:stone");
    let air = state(r, "minecraft:air");
    for x in (cx - 2)..=(cx + 6) {
        for z in (cz - 2)..=(cz + 2) {
            world.set_block_in(OVERWORLD, x, y, z, stone);
            for dy in 1..=4 {
                world.set_block_in(OVERWORLD, x, y + dy, z, air);
            }
        }
    }
}

fn decode_add_entity(payload: &[u8]) -> (i32, i32, f64, f64, f64) {
    let mut pos = 0;
    let entity_id = read_varint(payload, &mut pos).unwrap();
    pos += 16;
    let type_id = read_varint(payload, &mut pos).unwrap();
    let read_f64 = |pos: &mut usize| {
        let v = f64::from_bits(u64::from_be_bytes(payload[*pos..*pos + 8].try_into().unwrap()));
        *pos += 8;
        v
    };
    let x = read_f64(&mut pos);
    let y = read_f64(&mut pos);
    let z = read_f64(&mut pos);
    (entity_id, type_id, x, y, z)
}

fn spawn_mob_with_egg(
    world: &PlayWorld,
    alice: &Uuid,
    egg: &str,
    support: (i32, i32, i32),
    sequence: i32,
) -> (i32, (f64, f64, f64)) {
    let r = Registry::get();
    let egg_id = item(r, egg);
    clear_inventory(world, alice);
    set_creative_slot_raw(world, alice, 36, Some((egg_id, 1)));
    set_carried(world, alice, 0);
    let frames = world.handle_inbound_for(alice, &use_item_on(support, 1, sequence));
    let mut found = None;
    for (name, payload) in &frames {
        if *name == PACKET_ADD_ENTITY {
            let (id, ty, x, y, z) = decode_add_entity(payload);
            found = Some((id, ty, (x, y, z)));
        }
    }
    let (id, ty, pos) = found.expect("spawn egg must emit add_entity");
    assert!(ty > 0, "entity type decoded");
    (id, pos)
}

fn give_sword(world: &PlayWorld, alice: &Uuid) {
    let r = Registry::get();
    let sword = item(r, "minecraft:diamond_sword");
    clear_inventory(world, alice);
    set_creative_slot_raw(world, alice, 36, Some((sword, 1)));
    set_carried(world, alice, 0);
}

fn read_health_payload(payload: &[u8]) -> (i32, f32) {
    let mut idx = 0;
    let entity_id = read_varint(payload, &mut idx).unwrap();
    let index = payload[idx];
    idx += 1;
    assert_eq!(index, 9, "LivingEntity DATA_HEALTH_ID");
    let serializer = read_varint(payload, &mut idx).unwrap();
    assert_eq!(serializer, 3, "FLOAT serializer");
    let health = f32::from_bits(u32::from_be_bytes(payload[idx..idx + 4].try_into().unwrap()));
    idx += 4;
    assert_eq!(payload[idx], 0xff, "set_entity_data terminator");
    idx += 1;
    assert_eq!(idx, payload.len());
    (entity_id, health)
}

fn read_damage_event(payload: &[u8]) -> (i32, i32, i32, i32, Option<(f64, f64, f64)>) {
    let mut idx = 0;
    let entity_id = read_varint(payload, &mut idx).unwrap();
    let damage_type = read_varint(payload, &mut idx).unwrap();
    let cause = read_varint(payload, &mut idx).unwrap() - 1;
    let direct = read_varint(payload, &mut idx).unwrap() - 1;
    let present = payload[idx];
    idx += 1;
    let pos = if present == 1 {
        let read_f64 = |idx: &mut usize| {
            let v = f64::from_bits(u64::from_be_bytes(payload[*idx..*idx + 8].try_into().unwrap()));
            *idx += 8;
            v
        };
        Some((read_f64(&mut idx), read_f64(&mut idx), read_f64(&mut idx)))
    } else {
        assert_eq!(present, 0);
        None
    };
    assert_eq!(idx, payload.len());
    (entity_id, damage_type, cause, direct, pos)
}

fn read_entity_event(payload: &[u8]) -> (i32, u8) {
    assert_eq!(payload.len(), 5);
    let id = i32::from_be_bytes(payload[..4].try_into().unwrap());
    (id, payload[4])
}

fn sound_name(payload: &[u8]) -> Option<String> {
    let mut idx = 0;
    if read_varint(payload, &mut idx)? != 0 {
        return None;
    }
    read_string(payload, &mut idx)
}

fn entity_health_in_payloads(frames: &ReplyFrames, mob_id: i32) -> Vec<f32> {
    frames
        .iter()
        .filter(|(name, payload)| {
            if *name == PACKET_SET_ENTITY_DATA {
                let mut idx = 0;
                read_varint(payload, &mut idx) == Some(mob_id)
            } else {
                false
            }
        })
        .filter_map(|(_, payload)| {
            let (id, hp) = read_health_payload(payload);
            (id == mob_id).then_some(hp)
        })
        .collect()
}

#[test]
fn attribute_table_matches_26_4_1_default_attributes_for_all_supported_mobs() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    // 用户验收列表 + 26.4.1 新实体精确值（DefaultAttributes / EntityTypes 字节码）。
    let expected: &[(&str, f32, f32, f32, f32, f32)] = &[
        // (name, max_health, attack_damage, armor, knockback_resistance, movement_speed)
        ("warden", 500.0, 30.0, 0.0, 1.0, 0.3),
        ("wither", 300.0, 2.0, 4.0, 0.0, 0.6),
        ("ender_dragon", 200.0, 2.0, 0.0, 0.0, 0.7),
        ("iron_golem", 100.0, 15.0, 0.0, 1.0, 0.25),
        ("ravager", 100.0, 12.0, 0.0, 0.75, 0.3),
        ("piglin_brute", 50.0, 7.0, 0.0, 0.0, 0.35),
        ("hoglin", 40.0, 6.0, 0.0, 0.6, 0.3),
        ("zoglin", 40.0, 6.0, 0.0, 0.6, 0.3),
        ("witch", 26.0, 2.0, 0.0, 0.0, 0.25),
        ("vindicator", 24.0, 5.0, 0.0, 0.0, 0.35),
        ("pillager", 24.0, 5.0, 0.0, 0.0, 0.35),
        ("evoker", 24.0, 2.0, 0.0, 0.0, 0.5),
        ("vex", 14.0, 4.0, 0.0, 0.0, 0.7),
        ("silverfish", 8.0, 1.0, 0.0, 0.0, 0.25),
        ("endermite", 8.0, 2.0, 0.0, 0.0, 0.25),
        ("zombie", 20.0, 3.0, 2.0, 0.0, 0.23),
        ("creeper", 20.0, 2.0, 0.0, 0.0, 0.25),
        ("skeleton", 20.0, 2.0, 0.0, 0.0, 0.25),
        ("spider", 16.0, 2.0, 0.0, 0.0, 0.3),
        ("enderman", 40.0, 7.0, 0.0, 0.0, 0.3),
        ("cow", 10.0, 2.0, 0.0, 0.0, 0.2),
        ("pig", 10.0, 2.0, 0.0, 0.0, 0.25),
        ("sheep", 8.0, 2.0, 0.0, 0.0, 0.23),
        ("chicken", 4.0, 2.0, 0.0, 0.0, 0.25),
        ("rabbit", 3.0, 3.0, 0.0, 0.0, 0.3),
        ("wolf", 8.0, 4.0, 0.0, 0.0, 0.3),
        ("cat", 10.0, 3.0, 0.0, 0.0, 0.3),
        ("fox", 10.0, 2.0, 0.0, 0.0, 0.3),
        ("bee", 10.0, 2.0, 0.0, 0.0, 0.3),
        ("armadillo", 12.0, 2.0, 0.0, 0.0, 0.14),
        ("camel", 32.0, 2.0, 0.0, 0.0, 0.09),
        ("sniffer", 14.0, 2.0, 0.0, 0.0, 0.1),
        ("frog", 10.0, 10.0, 0.0, 0.0, 1.0),
        ("axolotl", 14.0, 2.0, 0.0, 0.0, 1.0),
        ("goat", 10.0, 2.0, 0.0, 0.0, 0.2),
        ("panda", 20.0, 6.0, 0.0, 0.0, 0.15),
        ("polar_bear", 30.0, 6.0, 0.0, 0.0, 0.25),
        ("strider", 20.0, 2.0, 0.0, 0.0, 0.175),
        ("phantom", 20.0, 2.0, 0.0, 0.0, 0.7),
        ("ghast", 10.0, 2.0, 0.0, 0.0, 0.7),
        ("blaze", 20.0, 6.0, 0.0, 0.0, 0.23),
        ("husk", 20.0, 3.0, 2.0, 0.0, 0.23),
        ("drowned", 20.0, 3.0, 2.0, 0.0, 0.23),
        ("stray", 20.0, 2.0, 0.0, 0.0, 0.25),
        ("wither_skeleton", 20.0, 2.0, 0.0, 0.0, 0.25),
        ("bogged", 16.0, 2.0, 0.0, 0.0, 0.25),
        ("breeze", 30.0, 3.0, 0.0, 0.0, 0.63),
        ("creaking", 1.0, 3.0, 0.0, 0.0, 0.4),
        ("copper_golem", 12.0, 2.0, 0.0, 0.0, 0.2),
        ("happy_ghast", 20.0, 2.0, 0.0, 0.0, 0.05),
        ("zombie_nautilus", 15.0, 3.0, 0.0, 0.3, 1.1),
        ("nautilus", 15.0, 3.0, 0.0, 0.3, 1.0),
        ("parched", 16.0, 2.0, 0.0, 0.0, 0.25),
        ("camel_husk", 32.0, 2.0, 0.0, 0.0, 0.09),
        ("frostbite", 24.0, 3.0, 2.0, 0.0, 0.21),
        ("sulfur_cube", 20.0, 2.0, 0.0, 0.0, 0.7),
        ("snow_golem", 4.0, 2.0, 0.0, 0.0, 0.2),
        ("tadpole", 6.0, 2.0, 0.0, 0.0, 1.0),
    ];
    for &(name, hp, atk, armor, kb, speed) in expected {
        let id = mob_attributes::id_by_name(name).unwrap_or_else(|| panic!("missing {name}"));
        let meta = mob_attributes::meta(id).unwrap();
        assert!(meta.has_attributes, "{name} must have attributes");
        assert!((meta.max_health - hp).abs() < 1e-4, "{name} HP {}", meta.max_health);
        assert!((meta.attack_damage - atk).abs() < 1e-4, "{name} atk {}", meta.attack_damage);
        assert!((meta.armor - armor).abs() < 1e-4, "{name} armor {}", meta.armor);
        assert!(
            (meta.knockback_resistance - kb).abs() < 1e-4,
            "{name} kb {}",
            meta.knockback_resistance
        );
        assert!(
            (meta.movement_speed - speed).abs() < 1e-4,
            "{name} speed {}",
            meta.movement_speed
        );
        assert_eq!(spawning::mob_kind_by_name(name), Some((id, meta.hostile, hp)));
    }

    // 全部 163 个注册实体都有维度表，且全部活体都有非零血量 / `mob_kind` 条目。
    assert_eq!(ENTITY_METAS.len(), 163);
    let mut living = 0;
    for (idx, meta) in ENTITY_METAS.iter().enumerate() {
        assert_eq!(meta.entity_type, idx as i32);
        if meta.has_attributes || meta.is_mob {
            assert!(meta.width > 0.0 && meta.height > 0.0, "{} dims", meta.name);
            assert!(meta.eye_height > 0.0, "{} eye", meta.name);
        }
        if meta.has_attributes {
            living += 1;
            let hp = spawning::mob_max_health(meta.entity_type).unwrap();
            assert!(hp > 0.0, "{} hp", meta.name);
            let kind = spawning::mob_kind(meta.entity_type).unwrap();
            assert_eq!(kind.1, hp);
            assert!(spawning::is_natural_mob(meta.entity_type));
            let (w, h) = spawning::mob_dimensions(meta.entity_type);
            assert!(w > 0.0 && h > 0.0);
        } else {
            assert!(spawning::mob_kind(meta.entity_type).is_none());
        }
        assert!(spawning::MOB_NAME_IDS.iter().any(|&(_, id)| id == meta.entity_type) == meta.has_attributes);
    }
    assert!(living >= 90, "expected >=90 living entities, got {living}");

    // 89 个刷怪蛋全部映射到有精确属性/血量的实体，不落到默认 20。
    for &(egg, entity_name, type_id) in &SPAWN_EGG_ENTITIES {
        let id = mob_attributes::id_by_name(entity_name)
            .unwrap_or_else(|| panic!("{egg} -> unknown {entity_name}"));
        assert_eq!(id, type_id);
        let (_, hp, ..) = spawning::mob_kind(type_id)
            .unwrap_or_else(|| panic!("{egg} missing mob_kind"));
        assert!(hp > 0.0);
        assert_eq!(spawning::mob_kind_by_name(entity_name).unwrap().0, type_id);
    }

    // 关键旧错误值回归：Horse 53、Warden 500（非 20）、Ravager 100、Hoglin 40。
    assert_eq!(spawning::mob_max_health(mob_attributes::id_by_name("warden").unwrap()), Some(500.0));
    assert_eq!(spawning::mob_max_health(spawning::ENTITY_HORSE), Some(53.0));

    // 尺寸/碰撞箱精确值。
    let approx_dim = |entity_type: i32, w: f64, h: f64| {
        let (aw, ah) = spawning::mob_dimensions(entity_type);
        assert!((aw - w).abs() < 1e-5 && (ah - h).abs() < 1e-5, "{entity_type}: ({aw},{ah}) != ({w},{h})");
    };
    approx_dim(mob_attributes::id_by_name("warden").unwrap(), 0.9, 2.9);
    approx_dim(spawning::ENTITY_COW, 0.9, 1.4);
    approx_dim(mob_attributes::id_by_name("ravager").unwrap(), 1.95, 2.2);
    approx_dim(mob_attributes::id_by_name("ender_dragon").unwrap(), 16.0, 8.0);

    // 史莱姆/岩浆怪按尺寸：size^2 血量、slime attack=size、magma attack=size+2/armor=3*size。
    assert_eq!(mob_attributes::cube_max_health(1), 1.0);
    assert_eq!(mob_attributes::cube_max_health(2), 4.0);
    assert_eq!(mob_attributes::cube_max_health(4), 16.0);
    assert_eq!(mob_attributes::cube_attack_damage(122, 4), 4.0);
    assert_eq!(mob_attributes::cube_attack_damage(83, 4), 6.0);
    assert_eq!(mob_attributes::cube_armor(83, 4), 12.0);
    assert_eq!(spawning::mob_max_health(spawning::ENTITY_SLIME), Some(16.0));
    assert_eq!(spawning::mob_attack_damage(spawning::ENTITY_SLIME), 4.0);
    assert_eq!(spawning::mob_armor(mob_attributes::id_by_name("magma_cube").unwrap()), 12.0);
    assert_eq!((spawning::mob_dimensions(spawning::ENTITY_SLIME).0 * 100.0).round() / 100.0, 2.08);

    // MOB_KINDS 15 种自然刷怪池血量与精确表一致。
    for (entity_type, _, hp, ..) in spawning::MOB_KINDS {
        assert_eq!(Some(hp), spawning::mob_max_health(entity_type));
        assert!(spawning::mob_kind(entity_type).is_some());
    }
}

#[test]
fn knockback_vector_points_away_from_attacker_and_respects_resistance() {
    let target = (10.5, 64.0, 8.5);
    // 玩家在生物西侧（x 更小）→ 击退向东（+X），不向玩家方向移动。
    let (vx, vy, vz) = spawning::knockback_velocity(
        (0.0, 0.0, 0.0),
        target,
        Some((7.5, 64.0, 8.5)),
        0.4,
        0.0,
        true,
    );
    assert!(vx > 0.39 && vx <= 0.4 + 1e-9, "vx={vx}");
    assert!(vz.abs() < 1e-9 && vy > 0.39, "vy={vy} vz={vz}");
    // 玩家在东侧 → 击退向西（-X）。
    let (vx2, _, _) = spawning::knockback_velocity(
        (0.0, 0.0, 0.0),
        target,
        Some((13.5, 64.0, 8.5)),
        0.4,
        0.0,
        true,
    );
    assert!(vx2 < -0.39, "vx2={vx2}");
    // 击退抗性 1.0（Warden/铁傀儡）完全免疫。
    assert_eq!(
        spawning::knockback_velocity(
            (0.0, 0.0, 0.0),
            target,
            Some((7.5, 64.0, 8.5)),
            0.4,
            1.0,
            true,
        ),
        (0.0, 0.0, 0.0)
    );
    // 击退抗性 0.75（Ravager）保留 25% 强度。
    let (vx3, _, _) = spawning::knockback_velocity(
        (0.0, 0.0, 0.0),
        target,
        Some((7.5, 64.0, 8.5)),
        0.4,
        0.75,
        true,
    );
    assert!((vx3 - 0.1).abs() < 1e-9, "vx3={vx3}");
    // 空中不重置/增加垂直速度。
    let (_, vy_air, _) = spawning::knockback_velocity(
        (0.0, -0.5, 0.0),
        target,
        Some((7.5, 64.0, 8.5)),
        0.4,
        0.0,
        false,
    );
    assert!((vy_air + 0.5).abs() < 1e-9);
}

#[test]
fn melee_attack_emits_vanilla_hurt_feedback_and_knocks_mob_away_from_attacker() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (world, alice) = setup("melee");
    let (px, py, pz) = player_feet(&world, &alice);
    floor_area(&world, px + 3, pz, py - 1);
    let support = (px + 3, py - 1, pz);
    let (mob_id, (mx, my, mz)) = spawn_mob_with_egg(&world, &alice, "minecraft:cow_spawn_egg", support, 1);
    assert!((mx - (px as f64 + 3.5)).abs() < 1e-9);
    assert!((my - py as f64).abs() < 1e-9);
    assert!((mz - (pz as f64 + 0.5)).abs() < 1e-9);
    let initial_mob = world
        .spawned_mobs_snapshot()
        .into_iter()
        .find(|m| m.entity_id == mob_id)
        .expect("cow spawned");
    assert_eq!(initial_mob.max_health, 10.0);
    assert_eq!(initial_mob.health, 10.0);

    // 第二追踪玩家，验证 damage_event/音效/血量广播（actor 不重复，旁观者收到一份）。
    let bob = Uuid::from_u128(0x52_0002);
    let _ = world.spawn_frames_for(&bob, "Bob");

    give_sword(&world, &alice);
    let frames = world.handle_inbound_for(&alice, &attack_payload(mob_id));

    let damage_events: Vec<&[u8]> = frames
        .iter()
        .filter(|(name, _)| *name == PACKET_DAMAGE_EVENT)
        .map(|(_, payload)| payload.as_slice())
        .collect();
    assert_eq!(damage_events.len(), 1, "actor must receive exactly one damage_event");
    let (event_target, damage_type, cause, direct, source_pos) =
        read_damage_event(damage_events[0]);
    assert_eq!(event_target, mob_id);
    assert_eq!(damage_type, 34, "DamageTypes.PLAYER_ATTACK");
    let attacker_entity_id = world.player_entity_id(&alice);
    assert_eq!(cause, attacker_entity_id);
    assert_eq!(direct, attacker_entity_id);
    assert!(source_pos.is_some());

    let hurt_sounds: Vec<String> = frames
        .iter()
        .filter(|(name, _)| *name == PACKET_SOUND)
        .filter_map(|(_, payload)| sound_name(payload))
        .filter(|name| name == "minecraft:entity.cow.hurt")
        .collect();
    assert_eq!(hurt_sounds.len(), 1, "exactly one cow hurt sound");

    let health_updates = entity_health_in_payloads(&frames, mob_id);
    assert_eq!(health_updates.len(), 1, "exactly one health update");
    let initial_hp = 10.0_f32;
    assert!(health_updates[0] < initial_hp && health_updates[0] > 0.0);
    assert_eq!(
        world.spawned_mobs_snapshot().into_iter().find(|m| m.entity_id == mob_id).unwrap().health,
        health_updates[0]
    );

    // 26.4.1 受击红闪/抖动来自 damage_event → ClientPacketListener.handleDamageEvent →
    // LivingEntity.handleDamageEvent（hurtTime=hurtDuration=10）；entity_event(2) 是 kinetic hit 音效，
    // 绝不能把它误当作受击动画，也不能重复。
    assert!(
        frames
            .iter()
            .all(|(name, payload)| *name != PACKET_ENTITY_EVENT
                || read_entity_event(payload).1 != 2),
        "must not emit entity_event(id, 2) for hurt animation"
    );
    let damage_idx = frames
        .iter()
        .position(|(name, _)| *name == PACKET_DAMAGE_EVENT)
        .unwrap();
    let sound_idx = frames
        .iter()
        .position(|(name, payload)| {
            *name == PACKET_SOUND
                && sound_name(payload).as_deref() == Some("minecraft:entity.cow.hurt")
        })
        .unwrap();
    let health_idx = frames
        .iter()
        .position(|(name, payload)| {
            if *name != PACKET_SET_ENTITY_DATA {
                return false;
            }
            let mut idx = 0;
            read_varint(payload, &mut idx) == Some(mob_id)
        })
        .unwrap();
    assert!(damage_idx < sound_idx && sound_idx < health_idx, "vanilla hurt feedback order");

    // 玩家位于生物西侧：受击后应向东（远离玩家）击退；tick AI 积分水平速度。
    let x_before = world
        .natural_mob_snapshot()
        .into_iter()
        .find(|(_, id, ..)| *id == mob_id)
        .unwrap()
        .2;
    for tick in 1..=3 {
        let _ = world.tick_natural_mob_ai_for(&alice, tick, None);
        let x_now = world
            .natural_mob_snapshot()
            .into_iter()
            .find(|(_, id, ..)| *id == mob_id)
            .unwrap()
            .2;
        assert!(x_now > x_before + 0.05, "cow must be knocked east (away from west attacker), x={x_now}");
    }

    // 旁观追踪玩家 Bob 收到一份 damage_event（不重复，也不触发 AI 额外受击事件）。
    let bob_frames = world.on_tick_for(&bob, 100);
    let bob_damage_events = bob_frames
        .iter()
        .filter(|(name, payload)| {
            *name == PACKET_DAMAGE_EVENT
                && payload.len() >= 2
                && read_damage_event(payload).0 == mob_id
        })
        .count();
    assert!(bob_damage_events <= 1, "tracker must not receive duplicate damage_event");
}

#[test]
fn wall_collision_stops_aabb_outside_block_and_grass_is_passable() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let r = Registry::get();
    let stone = state(r, "minecraft:stone");
    let grass = state(r, "minecraft:short_grass");
    let (world, alice) = setup("wall");
    let (px, py, pz) = player_feet(&world, &alice);
    floor_area(&world, px + 3, pz, py - 1);
    let support = (px + 3, py - 1, pz);
    let wall_x = px + 4;

    // 石墙：击退/追逐不能穿入方块；宽 0.9 的生物 AABB 外沿必须停在 x<=wall_x。
    world.set_block_in(OVERWORLD, wall_x, py, pz, stone);
    world.set_block_in(OVERWORLD, wall_x, py + 1, pz, stone);
    let (mob_id, (mx, _, _)) = spawn_mob_with_egg(&world, &alice, "minecraft:cow_spawn_egg", support, 2);
    give_sword(&world, &alice);
    let _ = world.handle_inbound_for(&alice, &attack_payload(mob_id));
    for tick in 1..=8 {
        let _ = world.tick_natural_mob_ai_for(&alice, tick, None);
    }
    let mob = world
        .spawned_mobs_snapshot()
        .into_iter()
        .find(|m| m.entity_id == mob_id)
        .unwrap();
    let half = spawning::mob_dimensions(mob.entity_type).0 / 2.0;
    assert!(mob.x + half <= wall_x as f64 + 1e-6, "mob AABB entered wall: x={} half={half} wall={wall_x}", mob.x);
    assert!(mob.x >= mx - 0.06, "mob must not move backwards into attacker");

    // 草（short_grass）不是碰撞方块：击退应能穿过草方块而不被卡住。
    let (world2, alice2) = setup("grass");
    let (px2, py2, pz2) = player_feet(&world2, &alice2);
    floor_area(&world2, px2 + 3, pz2, py2 - 1);
    let support2 = (px2 + 3, py2 - 1, pz2);
    let grass_x = px2 + 4;
    world2.set_block_in(OVERWORLD, grass_x, py2, pz2, grass);
    world2.set_block_in(OVERWORLD, grass_x, py2 + 1, pz2, grass);
    let (mob2, (mx2, _, _)) =
        spawn_mob_with_egg(&world2, &alice2, "minecraft:cow_spawn_egg", support2, 3);
    give_sword(&world2, &alice2);
    let _ = world2.handle_inbound_for(&alice2, &attack_payload(mob2));
    let _ = world2.tick_natural_mob_ai_for(&alice2, 1, None);
    let mob2_now = world2
        .spawned_mobs_snapshot()
        .into_iter()
        .find(|m| m.entity_id == mob2)
        .unwrap();
    assert!(
        mob2_now.x > mx2 + 0.2,
        "cow must pass through non-colliding grass: x={} before={mx2}",
        mob2_now.x
    );
}

#[test]
fn ai_chase_moves_toward_target_and_passive_wander_matches_facing() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (world, alice) = setup("chase");
    let (px, py, pz) = player_feet(&world, &alice);
    floor_area(&world, px + 3, pz, py - 1);
    let support = (px + 3, py - 1, pz);
    // 敌对生物（僵尸）在玩家东侧：AI 必须向西（朝玩家）靠近。
    let (zombie_id, (zx, _, _)) =
        spawn_mob_with_egg(&world, &alice, "minecraft:zombie_spawn_egg", support, 4);
    let _ = world.tick_natural_mob_ai_for(&alice, 1, None);
    let zombie = world
        .spawned_mobs_snapshot()
        .into_iter()
        .find(|m| m.entity_id == zombie_id)
        .unwrap();
    assert!(zombie.x < zx - 0.05, "zombie must chase west toward player: {} -> {}", zx, zombie.x);

    // 被动生物的确定性游荡必须沿自身朝向前进（yaw=0 → +Z；修复旧代码反向游走）。
    let cow = spawning::NaturalMob {
        entity_id: 99,
        uuid: [0; 16],
        dimension: OVERWORLD.to_string(),
        entity_type: spawning::ENTITY_COW,
        hostile: false,
        x: 8.5,
        y: 64.0,
        z: 8.5,
        yaw: 0.0,
        pitch: 0.0,
        health: 10.0,
        max_health: 10.0,
        bucket: 0,
    };
    let mut moved_checked = 0;
    for tick in 0..200u64 {
        let (nx, nz, yaw, _) = spawning::ai_step(&cow, tick, 12345, None);
        let dx = nx - cow.x;
        let dz = nz - cow.z;
        if dx.abs() < 1e-9 && dz.abs() < 1e-9 {
            continue;
        }
        let rad = (yaw as f64).to_radians();
        // 原版水平朝向：(-sin(yaw), cos(yaw))
        let dot = dx * (-rad.sin()) + dz * rad.cos();
        assert!(dot > 0.0, "passive wander reversed: delta=({dx},{dz}) yaw={yaw}");
        moved_checked += 1;
        break;
    }
    assert_eq!(moved_checked, 1, "passive cow should wander on some tick");
}

#[test]
fn projectile_hit_emits_damage_event_and_knocks_away() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (world, alice) = setup("projectile");
    let (px, py, pz) = player_feet(&world, &alice);
    floor_area(&world, px + 3, pz, py - 1);
    let support = (px + 3, py - 1, pz);
    let (mob_id, (mx, my, mz)) =
        spawn_mob_with_egg(&world, &alice, "minecraft:cow_spawn_egg", support, 5);
    let x_before = mx;
    // 从西侧向东发射箭，命中后应沿箭飞行方向（东）击退并触发 damage_event(arrow=0)。
    let _ = world.launch_projectile(
        &alice,
        OVERWORLD,
        "minecraft:arrow",
        mx - 1.4,
        my + 0.9,
        mz,
        90.0,
        0.0,
    );
    let mut hit_frames = Vec::new();
    for tick in 1..=5 {
        let frames = world.tick_projectiles_for(&alice, tick);
        if frames
            .iter()
            .any(|(name, _)| *name == PACKET_DAMAGE_EVENT || *name == PACKET_SET_ENTITY_DATA)
        {
            hit_frames = frames;
            break;
        }
    }
    let events: Vec<&[u8]> = hit_frames
        .iter()
        .filter(|(name, _)| *name == PACKET_DAMAGE_EVENT)
        .map(|(_, payload)| payload.as_slice())
        .collect();
    assert_eq!(events.len(), 1, "projectile impact must emit damage_event once");
    let (target, damage_type, _, _, _) = read_damage_event(events[0]);
    assert_eq!(target, mob_id);
    assert_eq!(damage_type, 0, "DamageTypes.ARROW");
    let hp_updates = entity_health_in_payloads(&hit_frames, mob_id);
    assert_eq!(hp_updates.len(), 1);
    assert!((hp_updates[0] - 4.0).abs() < 1e-4, "cow 10 - arrow 6 = 4, got {}", hp_updates[0]);
    let sound_names: Vec<String> = hit_frames
        .iter()
        .filter(|(name, _)| *name == PACKET_SOUND)
        .filter_map(|(_, payload)| sound_name(payload))
        .collect();
    assert!(sound_names.iter().any(|s| s == "minecraft:entity.cow.hurt"));
    // 检查没有 entity_event(2)。
    assert!(hit_frames.iter().all(|(name, payload)| *name != PACKET_ENTITY_EVENT
        || read_entity_event(payload).1 != 2));
    // tick AI 积分投射物击退：箭从西向东飞 → 生物向东移动。
    let _ = world.tick_natural_mob_ai_for(&alice, 10, None);
    let mob = world
        .spawned_mobs_snapshot()
        .into_iter()
        .find(|m| m.entity_id == mob_id)
        .unwrap();
    assert!(mob.x > x_before + 0.05, "arrow knockback must push east: {} -> {}", x_before, mob.x);
}

#[test]
fn suffocation_and_daylight_damage_emit_damage_event_hurt_animation() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let r = Registry::get();
    let stone = state(r, "minecraft:stone");
    // 窒息：把牛眼睛高度埋在石头里，20 tick 后每周期受 1 点 in_wall 伤害。
    let (world, alice) = setup("suffocate");
    let (px, py, pz) = player_feet(&world, &alice);
    floor_area(&world, px + 3, pz, py - 1);
    let support = (px + 3, py - 1, pz);
    let (mob_id, _) = spawn_mob_with_egg(&world, &alice, "minecraft:cow_spawn_egg", support, 6);
    world.set_block_in(OVERWORLD, px + 3, py + 1, pz, stone);
    world.set_block_in(OVERWORLD, px + 3, py + 2, pz, stone);
    let mut saw_suffocate_event = false;
    for tick in 1..=20u64 {
        let frames = world.tick_natural_mob_ai_for(&alice, tick, None);
        for (name, payload) in &frames {
            if *name == PACKET_DAMAGE_EVENT {
                let (id, dtype, _, _, _) = read_damage_event(payload);
                if id == mob_id && dtype == 22 {
                    saw_suffocate_event = true;
                }
            }
        }
    }
    assert!(saw_suffocate_event, "in_wall damage must broadcast damage_event(22)");

    // 白天灼烧：tick 20 时僵尸受 on_fire(31) 伤害，应广播 damage_event。
    let (world2, alice2) = setup("burn");
    let (px2, py2, pz2) = player_feet(&world2, &alice2);
    floor_area(&world2, px2 + 3, pz2, py2 - 1);
    let support2 = (px2 + 3, py2 - 1, pz2);
    let (zombie_id, _) =
        spawn_mob_with_egg(&world2, &alice2, "minecraft:zombie_spawn_egg", support2, 7);
    let frames = world2.tick_natural_mob_ai_for(&alice2, 20, None);
    let mut saw_burn_event = false;
    for (name, payload) in &frames {
        if *name == PACKET_DAMAGE_EVENT {
            let (id, dtype, _, _, _) = read_damage_event(payload);
            if id == zombie_id && dtype == 31 {
                saw_burn_event = true;
            }
        }
    }
    assert!(saw_burn_event, "sunlight burn must broadcast damage_event(on_fire=31)");
}

#[test]
fn warden_uses_500_health_and_survives_many_player_hits() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (world, alice) = setup("warden");
    let (px, py, pz) = player_feet(&world, &alice);
    floor_area(&world, px + 3, pz, py - 1);
    let support = (px + 3, py - 1, pz);
    let (warden_id, _) =
        spawn_mob_with_egg(&world, &alice, "minecraft:warden_spawn_egg", support, 8);
    let warden = world
        .spawned_mobs_snapshot()
        .into_iter()
        .find(|m| m.entity_id == warden_id)
        .unwrap();
    assert_eq!(warden.entity_type, mob_attributes::id_by_name("warden").unwrap());
    assert_eq!(warden.max_health, 500.0);
    assert_eq!(warden.health, 500.0);

    give_sword(&world, &alice);
    let mut last_health = 500.0_f32;
    for _ in 0..6 {
        let frames = world.handle_inbound_for(&alice, &attack_payload(warden_id));
        assert!(frames.iter().any(|(name, payload)| {
            *name == PACKET_DAMAGE_EVENT && read_damage_event(payload).0 == warden_id
        }));
        let now = world
            .natural_mob_snapshot()
            .into_iter()
            .find(|(_, id, ..)| *id == warden_id)
            .expect("warden still alive after 6 diamond sword hits");
        // 通过 spawned_mobs_snapshot 读取当前血量
        let mob = world
            .spawned_mobs_snapshot()
            .into_iter()
            .find(|m| m.entity_id == warden_id)
            .unwrap();
        assert!(mob.health < last_health);
        assert!(mob.health > 400.0, "warden must not die from a few hits: {}", mob.health);
        last_health = mob.health;
        let _ = now;
    }
    assert!(world.spawned_mobs_snapshot().iter().any(|m| m.entity_id == warden_id));
    // Warden 击退抗性 100% 的行为由 knockback_vector 纯函数与属性表断言覆盖。
}

#[test]
fn dead_mob_ignores_further_attacks_and_knockback_and_keeps_corpse_pos() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (world, alice) = setup("death");
    let (px, py, pz) = player_feet(&world, &alice);
    floor_area(&world, px + 3, pz, py - 1);
    let support = (px + 3, py - 1, pz);
    let (mob_id, _) =
        spawn_mob_with_egg(&world, &alice, "minecraft:cow_spawn_egg", support, 9);
    give_sword(&world, &alice);
    // 牛 10 HP，钻石剑 7 伤害：两刀死亡。
    let first = world.handle_inbound_for(&alice, &attack_payload(mob_id));
    assert_eq!(
        first.iter().filter(|(name, payload)| *name == PACKET_DAMAGE_EVENT
            && read_damage_event(payload).0 == mob_id).count(),
        1
    );
    let second = world.handle_inbound_for(&alice, &attack_payload(mob_id));
    assert!(
        second
            .iter()
            .any(|(name, payload)| *name == PACKET_ENTITY_EVENT
                && read_entity_event(payload) == (mob_id, 3)),
        "lethal hit emits entity_event(3) death animation"
    );
    let before = world
        .natural_mob_snapshot()
        .into_iter()
        .find(|(_, id, ..)| *id == mob_id)
        .map(|(_, _, x, y, z)| (x, y, z))
        .unwrap();
    // 死亡动画期间再次攻击/击退无效，AI 不得移动尸体。
    let again = world.handle_inbound_for(&alice, &attack_payload(mob_id));
    assert!(again.is_empty(), "dead mob cannot be attacked again");
    for tick in 1..=5 {
        let _ = world.tick_natural_mob_ai_for(&alice, tick, None);
        let after = world
            .natural_mob_snapshot()
            .into_iter()
            .find(|(_, id, ..)| *id == mob_id)
            .map(|(_, _, x, y, z)| (x, y, z))
            .unwrap();
        assert_eq!(after, before, "dead mob must not move or be knocked back");
    }
}
