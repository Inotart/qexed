//! 集成测试：26.4.1 实体音效（玩家攻击/生物受伤/生物死亡/玩家受伤）与经验球
//! `add_entity` + `set_entity_data(DATA_VALUE=VarInt)` 的真实 world 帧序列。

use std::path::PathBuf;

use bytes::BytesMut;
use qexed_play_world::codec::{
    PACKET_ADD_ENTITY, PACKET_ENTITY_EVENT, PACKET_LEVEL_EVENT, PACKET_SET_ENTITY_DATA,
    PACKET_SOUND, SERVERBOUND_ATTACK, SERVERBOUND_CHAT_COMMAND, SERVERBOUND_MOVE_PLAYER_POS,
    read_f32_be, read_string, read_varint, write_string, write_varint,
};
use qexed_play_world::entity_sounds::{
    SOURCE_HOSTILE, SOURCE_NEUTRAL, SOURCE_PLAYERS, SOUND_PLAYER_ATTACK_STRONG,
    SOUND_PLAYER_HURT, mob_sound_profile,
};
use qexed_play_world::orbs::DATA_VALUE_INDEX;
use qexed_play_world::{PlayWorld, Registry};
use qexed_plugin::{PluginManager, StaticLoader};
use qexed_world_plugin::VanillaWorldPlugin;
use uuid::Uuid;

fn test_root(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("qexed_ES_{}_{}", name, std::process::id()));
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

fn command(cmd: &str) -> BytesMut {
    let mut body = Vec::new();
    write_string(&mut body, cmd);
    frame(SERVERBOUND_CHAT_COMMAND, &body)
}

fn attack(entity_id: i32) -> BytesMut {
    let mut body = Vec::new();
    write_varint(&mut body, entity_id);
    frame(SERVERBOUND_ATTACK, &body)
}

fn move_pos(x: f64, y: f64, z: f64, on_ground: bool) -> BytesMut {
    let mut body = Vec::new();
    for value in [x, y, z] {
        body.extend_from_slice(&value.to_bits().to_be_bytes());
    }
    body.push(u8::from(on_ground));
    frame(SERVERBOUND_MOVE_PLAYER_POS, &body)
}

#[derive(Debug)]
struct ParsedSound {
    name: String,
    source: i32,
    pos: (i32, i32, i32),
    volume: f32,
    pitch: f32,
}

const PACKET_DAMAGE_EVENT: &str = "minecraft:damage_event";

fn parse_sounds(frames: &[(&'static str, Vec<u8>)]) -> Vec<ParsedSound> {
    let mut out = Vec::new();
    for (id, payload) in frames {
        if *id != PACKET_SOUND {
            continue;
        }
        let mut idx = 0;
        assert_eq!(read_varint(payload, &mut idx), Some(0)); // direct holder
        let name = read_string(payload, &mut idx).unwrap();
        assert_eq!(payload[idx], 0); // fixed range None
        idx += 1;
        let source = read_varint(payload, &mut idx).unwrap();
        let read_i32 = |idx: &mut usize| {
            let v = i32::from_be_bytes(payload[*idx..*idx + 4].try_into().unwrap());
            *idx += 4;
            v
        };
        let x = read_i32(&mut idx);
        let y = read_i32(&mut idx);
        let z = read_i32(&mut idx);
        let volume = read_f32_be(payload, &mut idx).unwrap();
        let pitch = read_f32_be(payload, &mut idx).unwrap();
        let _seed = i64::from_be_bytes(payload[idx..idx + 8].try_into().unwrap());
        idx += 8;
        assert_eq!(idx, payload.len());
        out.push(ParsedSound {
            name,
            source,
            pos: (x, y, z),
            volume,
            pitch,
        });
    }
    out
}

fn find_sound(frames: &[(&'static str, Vec<u8>)], name: &str) -> Option<ParsedSound> {
    parse_sounds(frames).into_iter().find(|s| s.name == name)
}

#[derive(Debug)]
struct ParsedAddEntity {
    entity_id: i32,
    uuid: [u8; 16],
    type_id: i32,
    x: f64,
    y: f64,
    z: f64,
    data: i32,
}

fn parse_add_entities(frames: &[(&'static str, Vec<u8>)]) -> Vec<ParsedAddEntity> {
    let mut out = Vec::new();
    for (id, payload) in frames {
        if *id != PACKET_ADD_ENTITY {
            continue;
        }
        let mut idx = 0;
        let entity_id = read_varint(payload, &mut idx).unwrap();
        let mut uuid = [0u8; 16];
        uuid.copy_from_slice(&payload[idx..idx + 16]);
        idx += 16;
        let type_id = read_varint(payload, &mut idx).unwrap();
        let read_f64 = |idx: &mut usize| {
            let v = f64::from_bits(u64::from_be_bytes(payload[*idx..*idx + 8].try_into().unwrap()));
            *idx += 8;
            v
        };
        let x = read_f64(&mut idx);
        let y = read_f64(&mut idx);
        let z = read_f64(&mut idx);
        assert_eq!(payload[idx], 0); // zero movement LP vector
        idx += 1;
        idx += 3; // pitch / yaw / head yaw
        let data = read_varint(payload, &mut idx).unwrap();
        assert_eq!(idx, payload.len());
        out.push(ParsedAddEntity {
            entity_id,
            uuid,
            type_id,
            x,
            y,
            z,
            data,
        });
    }
    out
}

/// 解析 `set_entity_data` 的 DataValue 列表；返回 `(index, serializer, raw_value_bytes)`。
fn parse_entity_data(frames: &[(&'static str, Vec<u8>)], entity_id: i32) -> Vec<(u8, i32, Vec<u8>)> {
    let mut out = Vec::new();
    for (id, payload) in frames {
        if *id != PACKET_SET_ENTITY_DATA {
            continue;
        }
        let mut idx = 0;
        if read_varint(payload, &mut idx) != Some(entity_id) {
            continue;
        }
        loop {
            let index = payload[idx];
            idx += 1;
            if index == 0xff {
                break;
            }
            let serializer = read_varint(payload, &mut idx).unwrap();
            let start = idx;
            match serializer {
                1 => {
                    let _ = read_varint(payload, &mut idx).unwrap();
                }
                3 => {
                    let _ = read_f32_be(payload, &mut idx).unwrap();
                }
                other => panic!("unexpected serializer {other} at index {index}"),
            }
            out.push((index, serializer, payload[start..idx].to_vec()));
        }
        assert_eq!(idx, payload.len());
    }
    out
}

#[test]
fn mob_combat_emits_player_attack_and_target_hurt_then_death_sound_with_xp_orb_frames() {
    let manager = manager_with_vanilla("mob_combat");
    let world = PlayWorld::with_save_dir(manager.core(), 0, None);
    let alice = Uuid::from_u128(0xE501);
    let bob = Uuid::from_u128(0xE502);
    world.spawn_frames_for(&alice, "Alice");
    world.spawn_frames_for(&bob, "Bob");
    assert!(world.set_operator_for(Some(alice), "Alice", true));
    let _ = world.handle_inbound_for(&alice, &command("/tp 8.5 64 8.5"));
    let _ = world.handle_inbound_for(&alice, &command("/clear"));
    let _ = world.handle_inbound_for(&alice, &command("/give minecraft:diamond_sword 1"));
    let _ = world.handle_inbound_for(&alice, &command("/summon cow 8 64 8"));
    let mobs = world.natural_mob_snapshot();
    assert_eq!(mobs.len(), 1);
    let (_, mob_id, mob_x, mob_y, mob_z) = mobs[0].clone();
    let profile = mob_sound_profile(30); // cow
    assert_eq!(profile.source, SOURCE_NEUTRAL);

    // 第一击：钻石剑 8 伤害，牛 10 HP → 2 HP 存活，应发玩家攻击音效 + 牛受伤音效。
    let first = world.handle_inbound_for(&alice, &attack(mob_id));
    let sounds = parse_sounds(&first);
    let attack_sound = sounds
        .iter()
        .find(|s| s.name == SOUND_PLAYER_ATTACK_STRONG)
        .expect("player attack strong sound");
    assert_eq!(attack_sound.source, SOURCE_PLAYERS);
    assert_eq!(attack_sound.volume, 1.0);
    assert_eq!(attack_sound.pitch, 1.0);
    let hurt = sounds
        .iter()
        .find(|s| s.name == "minecraft:entity.cow.hurt")
        .expect("cow hurt sound");
    assert_eq!(hurt.source, SOURCE_NEUTRAL);
    assert_eq!(hurt.volume, 1.0);
    assert!((0.8..1.2).contains(&hurt.pitch), "pitch={}", hurt.pitch);
    let expected_pos = (
        (mob_x * 8.0) as i32,
        (mob_y * 8.0) as i32,
        (mob_z * 8.0) as i32,
    );
    assert_eq!(hurt.pos, expected_pos);
    assert_eq!(first.iter().filter(|(n, _)| *n == PACKET_DAMAGE_EVENT).count(), 1);
    // 附近玩家 Bob 也能听到该受伤音效（按追踪范围广播，不仅是 actor）。
    let bob_tick = world.on_tick_for(&bob, 1);
    assert!(
        find_sound(&bob_tick, "minecraft:entity.cow.hurt").is_some(),
        "nearby player must receive cow hurt sound"
    );

    // 第二击击杀：攻击音效 + 死亡音效 + event 3 + 经验球 add_entity/set_entity_data。
    let kill = world.handle_inbound_for(&alice, &attack(mob_id));
    let kill_sounds = parse_sounds(&kill);
    assert!(kill_sounds.iter().any(|s| s.name == SOUND_PLAYER_ATTACK_STRONG));
    let death = kill_sounds
        .iter()
        .find(|s| s.name == "minecraft:entity.cow.death")
        .expect("cow death sound");
    assert_eq!(death.source, SOURCE_NEUTRAL);
    assert!((0.8..1.2).contains(&death.pitch));
    assert_eq!(
        kill.iter()
            .filter(|(n, _)| *n == PACKET_ENTITY_EVENT)
            .count(),
        1,
        "death event 3 once"
    );
    assert!(
        kill_sounds
            .iter()
            .all(|s| s.name != "minecraft:entity.cow.hurt"),
        "lethal hit must play death sound, not hurt sound"
    );
    assert!(
        kill.iter().all(|(n, _)| *n != PACKET_LEVEL_EVENT),
        "XP orb spawn must not emit particle/flame level_event"
    );

    let adds = parse_add_entities(&kill);
    assert_eq!(adds.len(), 1, "exactly one XP orb add_entity");
    let orb = &adds[0];
    assert_eq!(orb.type_id, 50, "minecraft:experience_orb");
    assert_eq!(orb.data, 0);
    assert!((orb.x - (mob_x + 0.5)).abs() < 1e-6);
    assert!((orb.y - (mob_y + 0.8)).abs() < 1e-6);
    assert!((orb.z - (mob_z + 0.5)).abs() < 1e-6);
    assert_eq!(orb.uuid[15], 0x04);
    let data = parse_entity_data(&kill, orb.entity_id);
    assert_eq!(data.len(), 1);
    assert_eq!(data[0].0, DATA_VALUE_INDEX);
    assert_eq!(data[0].0, 8);
    assert_eq!(data[0].1, 1); // EntityDataSerializers.INT
    let mut value_idx = 0;
    assert_eq!(read_varint(&data[0].2, &mut value_idx), Some(2)); // cow XP=2 encoded as VarInt
    assert_eq!(value_idx, data[0].2.len());
    assert!(!data.iter().any(|(index, ..)| *index == 0), "no shared flags corruption");

    // 附近玩家 Bob 也能听到死亡音效。
    let bob_death = world.on_tick_for(&bob, 2);
    assert!(
        find_sound(&bob_death, "minecraft:entity.cow.death").is_some(),
        "nearby player must receive cow death sound"
    );
}

#[test]
fn pvp_hurt_emits_single_player_hurt_and_survives_nearby_broadcast() {
    let manager = manager_with_vanilla("pvp");
    let world = PlayWorld::with_save_dir(manager.core(), 0, None);
    let alice = Uuid::from_u128(0xE511);
    let bob = Uuid::from_u128(0xE512);
    let carol = Uuid::from_u128(0xE513);
    for (uuid, name) in [(alice, "Alice"), (bob, "Bob"), (carol, "Carol")] {
        world.spawn_frames_for(&uuid, name);
    }
    assert!(world.set_operator_for(Some(alice), "Alice", true));
    let _ = world.handle_inbound_for(&alice, &command("/gamerule pvp true"));
    let _ = world.handle_inbound_for(&alice, &command("/tp 8.5 64 8.5"));
    let bob_id = world.player_entity_id(&bob);
    let before = world.session_snapshot(&bob).unwrap().survival.health;
    let frames = world.handle_inbound_for(&alice, &attack(bob_id));
    let sounds = parse_sounds(&frames);
    assert!(
        sounds.iter().any(|s| s.name == SOUND_PLAYER_ATTACK_STRONG),
        "attacker receives attack sound"
    );
    assert_eq!(
        sounds
            .iter()
            .filter(|s| s.name == SOUND_PLAYER_HURT)
            .count(),
        1,
        "attacker/nearby sees exactly one player hurt sound frame"
    );
    assert_eq!(
        frames
            .iter()
            .filter(|(n, _)| *n == PACKET_DAMAGE_EVENT)
            .count(),
        1
    );
    let hurt = sounds
        .iter()
        .find(|s| s.name == SOUND_PLAYER_HURT)
        .unwrap();
    assert_eq!(hurt.source, SOURCE_PLAYERS);
    assert_eq!(hurt.volume, 1.0);
    assert_eq!(hurt.pitch, 1.0);
    assert!(
        world.session_snapshot(&bob).unwrap().survival.health < before,
        "target player must lose health"
    );

    // 受害者 Bob 的队列恰好收到一份 player.hurt 与一份 damage_event（无重复）。
    let bob_frames = world.on_tick_for(&bob, 1);
    let bob_sounds = parse_sounds(&bob_frames);
    assert_eq!(
        bob_sounds
            .iter()
            .filter(|s| s.name == SOUND_PLAYER_HURT)
            .count(),
        1,
        "victim receives hurt sound exactly once"
    );
    assert_eq!(
        bob_frames
            .iter()
            .filter(|(n, _)| *n == PACKET_DAMAGE_EVENT)
            .count(),
        1,
        "victim receives damage_event exactly once"
    );
    // Carol 也收到附近广播（单次）。
    let carol_frames = world.on_tick_for(&carol, 1);
    assert_eq!(
        parse_sounds(&carol_frames)
            .iter()
            .filter(|s| s.name == SOUND_PLAYER_HURT)
            .count(),
        1
    );
}

#[test]
fn hostile_and_passive_mob_profiles_match_vanilla_sources() {
    let reg = Registry::get();
    assert!(reg.entity_type_id("minecraft:cow").is_some());
    let cow = mob_sound_profile(30);
    assert_eq!((cow.hurt, cow.death, cow.source), (
        "minecraft:entity.cow.hurt",
        "minecraft:entity.cow.death",
        SOURCE_NEUTRAL
    ));
    let zombie = mob_sound_profile(156);
    assert_eq!(zombie.source, SOURCE_HOSTILE);
    assert_eq!(zombie.hurt, "minecraft:entity.zombie.hurt");
    assert_eq!(zombie.death, "minecraft:entity.zombie.death");
}

#[test]
fn movement_ground_flag_is_parsed_for_crit_and_sweep_decisions() {
    // 仅验证公开入站移动包格式可达，确保攻击音效条件测试夹具与真实客户端字段一致。
    let manager = manager_with_vanilla("movement");
    let world = PlayWorld::with_save_dir(manager.core(), 0, None);
    let alice = Uuid::from_u128(0xE521);
    world.spawn_frames_for(&alice, "Alice");
    let frames = world.handle_inbound_for(&alice, &move_pos(8.5, 64.0, 8.5, true));
    assert!(!frames.iter().any(|(n, _)| *n == PACKET_SOUND));
}
