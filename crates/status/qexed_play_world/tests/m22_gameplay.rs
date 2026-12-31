//! M22 集成测试：聊天/命令、背包交互、生存计时挖掘与掉落、死亡/重生、
//! 玩家数据与 `.mca` 区块持久化。

use std::path::PathBuf;
use std::time::Duration;

use bytes::BytesMut;
use qexed_packet::net_types::GameProfile;
use qexed_play::PlayHooks;
use qexed_play_world::codec::{
    self, pack_block_pos, read_varint, write_string, write_varint, PACKET_BLOCK_CHANGED_ACK,
    PACKET_BLOCK_UPDATE, PACKET_ADD_ENTITY, PACKET_CONTAINER_SET_CONTENT,
    PACKET_CONTAINER_SET_SLOT, PACKET_REMOVE_ENTITIES, PACKET_SET_ENTITY_DATA,
    PACKET_CUSTOM_PAYLOAD,
    PACKET_GAME_EVENT, PACKET_PLAYER_ABILITIES, PACKET_PLAYER_COMBAT_KILL, PACKET_PLAYER_POSITION,
    PACKET_RESPAWN, PACKET_SET_CHUNK_CACHE_CENTER, PACKET_SET_CURSOR_ITEM, PACKET_SET_EXPERIENCE,
    PACKET_SET_HELD_SLOT, PACKET_SET_TIME, PACKET_SYSTEM_CHAT, SERVERBOUND_CHANGE_GAME_MODE,
    SERVERBOUND_CHAT, SERVERBOUND_CHAT_COMMAND, SERVERBOUND_CLIENT_COMMAND,
    SERVERBOUND_CONTAINER_CLICK, SERVERBOUND_MOVE_PLAYER_POS, SERVERBOUND_PLAYER_ACTION,
    SERVERBOUND_SET_CREATIVE_MODE_SLOT,
};
use qexed_play_world::{ChunkData, GameMode, PlayWorld, PlayWorldHooks, Registry};
use qexed_plugin::{PluginManager, StaticLoader};
use qexed_world_plugin::VanillaWorldPlugin;

fn test_root(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("qexed_m22_{}_{}", name, std::process::id()));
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
        uuid: uuid::Uuid::from_u128(id),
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

fn player_action(action: i32, pos: (i32, i32, i32), sequence: i32) -> BytesMut {
    let mut body = Vec::new();
    write_varint(&mut body, action);
    body.extend_from_slice(&pack_block_pos(pos.0, pos.1, pos.2).to_be_bytes());
    body.push(1);
    write_varint(&mut body, sequence);
    frame(SERVERBOUND_PLAYER_ACTION, &body)
}

fn move_pos(x: f64, y: f64, z: f64, on_ground: bool) -> BytesMut {
    let mut body = Vec::new();
    for v in [x, y, z] {
        body.extend_from_slice(&v.to_bits().to_be_bytes());
    }
    body.push(on_ground as u8);
    frame(SERVERBOUND_MOVE_PLAYER_POS, &body)
}

fn chat(message: &str) -> BytesMut {
    let mut body = Vec::new();
    write_string(&mut body, message);
    frame(SERVERBOUND_CHAT, &body)
}

fn command(cmd: &str) -> BytesMut {
    let mut body = Vec::new();
    write_string(&mut body, cmd);
    frame(SERVERBOUND_CHAT_COMMAND, &body)
}

fn client_command(action: i32) -> BytesMut {
    let mut body = Vec::new();
    write_varint(&mut body, action);
    frame(SERVERBOUND_CLIENT_COMMAND, &body)
}

fn change_game_mode(mode: u8) -> BytesMut {
    let mut body = Vec::new();
    write_varint(&mut body, mode as i32);
    frame(SERVERBOUND_CHANGE_GAME_MODE, &body)
}

fn creative_slot(slot: i16, item: u32, count: i32) -> BytesMut {
    let mut body = Vec::new();
    body.extend_from_slice(&slot.to_be_bytes());
    if count > 0 {
        write_varint(&mut body, count);
        write_varint(&mut body, item as i32);
        write_varint(&mut body, 0); // added components
        write_varint(&mut body, 0); // removed components
    } else {
        write_varint(&mut body, 0);
    }
    frame(SERVERBOUND_SET_CREATIVE_MODE_SLOT, &body)
}

fn container_click(slot: i16, button: u8, input: i32) -> BytesMut {
    let mut body = Vec::new();
    write_varint(&mut body, 0); // containerId = player inventory
    write_varint(&mut body, 0); // stateId
    body.extend_from_slice(&slot.to_be_bytes());
    body.push(button);
    write_varint(&mut body, input); // ContainerInput
    write_varint(&mut body, 0); // changedSlots
    write_varint(&mut body, 0); // carried item (empty)
    frame(SERVERBOUND_CONTAINER_CLICK, &body)
}

fn dump_frames(prefix: &str, frames: &[(&'static str, Vec<u8>)]) {
    let Ok(dir) = std::env::var("QEXED_PLAY_WORLD_DUMP_DIR") else {
        return;
    };
    let dir = PathBuf::from(dir);
    std::fs::create_dir_all(&dir).expect("create dump dir");
    for (i, (name, payload)) in frames.iter().enumerate() {
        let short = name.trim_start_matches("minecraft:");
        std::fs::write(dir.join(format!("{short}__{prefix}_{i:02}.bin")), payload)
            .expect("dump frame");
    }
}

fn has(frames: &[(&'static str, Vec<u8>)], name: &str) -> bool {
    frames.iter().any(|(n, _)| *n == name)
}

fn system_text(frames: &[(&'static str, Vec<u8>)]) -> String {
    let mut out = String::new();
    for (name, payload) in frames {
        if *name == PACKET_SYSTEM_CHAT {
            // component_literal("..."): 08 00 <len VarInt> <utf8> 00(overlay)
            let mut pos = 2;
            if let Some(len) = read_varint(payload, &mut pos)
                && let Ok(text) = std::str::from_utf8(&payload[pos..pos + len as usize]) {
                    out.push_str(text);
                    out.push('\n');
                }
        }
    }
    out
}

#[test]
fn chat_commands_inventory_and_creative_slots() {
    let manager = manager_with_vanilla();
    let world = PlayWorld::with_save_dir(manager.core(), 0, None);
    let registry = Registry::get();
    let alice = profile(1, "Alice");
    let bob = profile(2, "Bob");
    world.spawn_frames_for(&alice.uuid, &alice.username);
    world.spawn_frames_for(&bob.uuid, &bob.username);
    assert!(world.set_operator_for(Some(alice.uuid), "Alice", true));

    // 聊天：回显给发送者，并广播到其他玩家。
    let reply = world.handle_inbound_for(&alice.uuid, &chat("hello world"));
    dump_frames("chat", &reply);
    assert!(has(&reply, PACKET_SYSTEM_CHAT));
    assert!(system_text(&reply).contains("<Alice> hello world"));
    let bob_tick = world.on_tick_for(&bob.uuid, 1);
    assert!(system_text(&bob_tick).contains("<Alice> hello world"));
    // 发送者自己不会在 tick 中再次收到广播。
    assert!(system_text(&world.on_tick_for(&alice.uuid, 1)).is_empty());

    // /version 与 /list
    let reply = world.handle_inbound_for(&alice.uuid, &command("version"));
    assert!(system_text(&reply).contains("qexed"));
    let reply = world.handle_inbound_for(&alice.uuid, &command("list"));
    let list_text = system_text(&reply);
    assert!(list_text.contains("Alice") && list_text.contains("Bob"));

    // /server <name>：无参提示；带参先提示后发 bungeecord:main 的 Connect 插件消息。
    let reply = world.handle_inbound_for(&alice.uuid, &command("server"));
    assert!(system_text(&reply).contains("用法：/server <name>"));
    assert!(!has(&reply, PACKET_CUSTOM_PAYLOAD));
    let reply = world.handle_inbound_for(&alice.uuid, &command("server lobby"));
    assert!(system_text(&reply).contains("正在发送你到 lobby..."));
    let (_, connect_payload) = reply
        .iter()
        .find(|(name, _)| *name == PACKET_CUSTOM_PAYLOAD)
        .expect("/server must emit custom_payload");
    let (channel, data) = codec::parse_custom_payload(connect_payload).unwrap();
    assert_eq!(channel, "bungeecord:main");
    assert_eq!(data, b"\x00\x07Connect\x00\x05lobby");

    // /clear + /give diamond 3
    let reply = world.handle_inbound_for(&alice.uuid, &command("clear"));
    dump_frames("clear", &reply);
    assert!(has(&reply, PACKET_CONTAINER_SET_CONTENT));
    assert!(world
        .session_snapshot(&alice.uuid)
        .unwrap()
        .inventory
        .slots
        .iter()
        .all(|s| s.count == 0));
    let reply = world.handle_inbound_for(&alice.uuid, &command("give diamond 3"));
    dump_frames("give", &reply);
    assert!(has(&reply, PACKET_CONTAINER_SET_CONTENT));
    let snapshot = world.session_snapshot(&alice.uuid).unwrap();
    let diamond = registry.item_id("minecraft:diamond").unwrap();
    assert!(snapshot
        .inventory
        .slots
        .iter()
        .any(|s| s.item == diamond && s.count == 3));

    // /gamemode survival：abilities + game_event(3)
    let reply = world.handle_inbound_for(&alice.uuid, &command("gamemode survival"));
    dump_frames("gm_survival", &reply);
    assert!(has(&reply, PACKET_PLAYER_ABILITIES));
    assert!(has(&reply, PACKET_GAME_EVENT));
    assert_eq!(
        world.session_snapshot(&alice.uuid).unwrap().game_mode,
        GameMode::Survival
    );

    // 客户端发包切回创造模式（ServerboundChangeGameModePacket）。
    let reply = world.handle_inbound_for(&alice.uuid, &change_game_mode(1));
    dump_frames("gm_creative", &reply);
    assert!(has(&reply, PACKET_PLAYER_ABILITIES));
    assert_eq!(
        world.session_snapshot(&alice.uuid).unwrap().game_mode,
        GameMode::Creative
    );

    // /tp 16.5 64 8.5 -> player_position + cache center (1, 0)
    let reply = world.handle_inbound_for(&alice.uuid, &command("tp 16.5 64 8.5"));
    dump_frames("tp", &reply);
    assert!(has(&reply, PACKET_PLAYER_POSITION));
    assert!(has(&reply, PACKET_SET_CHUNK_CACHE_CENTER));
    assert_eq!(world.center_for(&alice.uuid), (1, 0));
    assert_eq!(
        world.session_snapshot(&alice.uuid).unwrap().position,
        (16.5, 64.0, 8.5)
    );

    // /time set 1000 -> set_time
    let reply = world.handle_inbound_for(&alice.uuid, &command("time set 1000"));
    dump_frames("time", &reply);
    assert!(has(&reply, PACKET_SET_TIME));
    assert!(system_text(&reply).contains("1000"));

    // /xp add 10 -> set_experience（7 升级 + 剩余 3）
    let reply = world.handle_inbound_for(&alice.uuid, &command("xp add 10"));
    dump_frames("xp", &reply);
    assert!(has(&reply, PACKET_SET_EXPERIENCE));
    let snapshot = world.session_snapshot(&alice.uuid).unwrap();
    assert_eq!((snapshot.xp_level, snapshot.xp_total), (1, 10));

    // /kill -> player_combat_kill 并标记死亡
    let reply = world.handle_inbound_for(&alice.uuid, &command("kill"));
    dump_frames("kill", &reply);
    assert!(has(&reply, PACKET_PLAYER_COMBAT_KILL));
    assert!(world.session_snapshot(&alice.uuid).unwrap().survival.dead);

    // 客户端请求重生 -> respawn + 入服帧子集，存活且回到出生点。
    let reply = world.handle_inbound_for(&alice.uuid, &client_command(0));
    dump_frames("respawn", &reply);
    assert!(has(&reply, PACKET_RESPAWN));
    assert!(has(&reply, PACKET_SET_HELD_SLOT));
    let snapshot = world.session_snapshot(&alice.uuid).unwrap();
    assert!(!snapshot.survival.dead);
    assert_eq!(snapshot.survival.health, 20.0);
    assert_eq!(snapshot.position.0, 8.5);

    // 创造模式设置槽位：菜单槽 36 对应内部快捷栏 0。
    let reply = world.handle_inbound_for(&alice.uuid, &creative_slot(36, diamond, 12));
    dump_frames("creative_slot", &reply);
    let (_, payload) = reply
        .iter()
        .find(|(n, _)| *n == PACKET_CONTAINER_SET_SLOT)
        .expect("container_set_slot");
    // containerId VarInt(0) + stateId VarInt(0) + slot i16 BE
    assert_eq!(&payload[2..4], &36_i16.to_be_bytes());
    let snapshot = world.session_snapshot(&alice.uuid).unwrap();
    assert_eq!(snapshot.inventory.slots[0].item, diamond);
    assert_eq!(snapshot.inventory.slots[0].count, 12);

    // 背包点击 PICKUP：拿起整组 -> 回发内容 + cursor。
    let reply = world.handle_inbound_for(&alice.uuid, &container_click(36, 0, 0));
    dump_frames("click", &reply);
    assert!(has(&reply, PACKET_CONTAINER_SET_CONTENT));
    assert!(has(&reply, PACKET_SET_CURSOR_ITEM));
    let snapshot = world.session_snapshot(&alice.uuid).unwrap();
    assert_eq!(snapshot.inventory.cursor.item, diamond);
    assert_eq!(snapshot.inventory.cursor.count, 12);
    assert_eq!(snapshot.inventory.slots[0].count, 0);

    // 非创造模式忽略创意槽位包。
    world.handle_inbound_for(&alice.uuid, &change_game_mode(0));
    let reply = world.handle_inbound_for(&alice.uuid, &creative_slot(36, diamond, 64));
    assert!(reply.is_empty());

    world.on_exit(&alice.uuid);
    world.on_exit(&bob.uuid);
}

#[test]
fn survival_timed_mining_drops_and_fall_damage() {
    let manager = manager_with_vanilla();
    let world = PlayWorld::with_save_dir(manager.core(), 0, None);
    let registry = Registry::get();
    let player = profile(3, "Miner");
    world.spawn_frames_for(&player.uuid, &player.username);
    assert!(world.set_operator_for(Some(player.uuid), "Miner", true));
    world.handle_inbound_for(&player.uuid, &command("clear"));
    world.handle_inbound_for(&player.uuid, &command("gamemode survival"));

    let dirt = registry.block_state_id("minecraft:dirt").unwrap();
    let air = registry.block_state_id("minecraft:air").unwrap();
    let dirt_item = registry.item_id("minecraft:dirt").unwrap();
    let spawn_y = world.spawn_y(8, 8);
    let y = spawn_y - 1;
    assert!(world.set_block(8, y, 8, dirt).is_some());
    // 物理掉落物需要固体地面才能停在拾取范围内。
    assert!(world.set_block(8, y - 1, 8, dirt).is_some());
    assert!(world.set_block(9, y - 1, 8, dirt).is_some());

    // 立即释放（STOP 早于挖掘时长）：只 ACK，不破坏。
    let reply = world.handle_inbound_for(&player.uuid, &player_action(0, (8, y, 8), 1));
    assert!(has(&reply, PACKET_BLOCK_CHANGED_ACK));
    assert!(!has(&reply, PACKET_BLOCK_UPDATE));
    let reply = world.handle_inbound_for(&player.uuid, &player_action(3, (8, y, 8), 2));
    assert!(has(&reply, PACKET_BLOCK_CHANGED_ACK));
    assert!(!has(&reply, PACKET_BLOCK_UPDATE));
    assert_eq!(world.get_block(8, y, 8), Some(dirt));

    // 原版生存挖掘：dirt 硬度 0.5 -> 19 tick × 40ms = 760ms（+75ms 容差），
    // STOP 破坏后生成物理掉落物，20 tick 拾取冷却后才进入背包。
    world.handle_inbound_for(&player.uuid, &player_action(0, (8, y, 8), 3));
    assert_eq!(world.get_block(8, y, 8), Some(dirt));
    std::thread::sleep(Duration::from_millis(950));
    let reply = world.handle_inbound_for(&player.uuid, &player_action(3, (8, y, 8), 4));
    dump_frames("survival_break", &reply);
    assert!(has(&reply, PACKET_BLOCK_UPDATE));
    assert!(reply
        .iter()
        .any(|(n, p)| *n == PACKET_BLOCK_CHANGED_ACK && p == &[4]));
    assert!(has(&reply, PACKET_ADD_ENTITY), "physical drop entity");
    assert!(has(&reply, PACKET_SET_ENTITY_DATA), "drop item stack data");
    assert!(
        !has(&reply, PACKET_CONTAINER_SET_CONTENT),
        "no direct inventory grant"
    );
    assert_eq!(world.get_block(8, y, 8), Some(air));
    let mut picked = false;
    for tick in 1..=30 {
        if has(&world.tick_dropped_items_for(&player.uuid, tick), PACKET_REMOVE_ENTITIES) {
            picked = true;
            break;
        }
    }
    assert!(picked, "dropped dirt should be picked up after cooldown");
    let snapshot = world.session_snapshot(&player.uuid).unwrap();
    assert!(snapshot
        .inventory
        .slots
        .iter()
        .any(|s| s.item == dirt_item && s.count == 1));

    // ABORT 取消挖掘；tick 驱动完成另一处方块。
    assert!(world.set_block(9, y, 8, dirt).is_some());
    world.handle_inbound_for(&player.uuid, &player_action(0, (9, y, 8), 5));
    world.handle_inbound_for(&player.uuid, &player_action(2, (9, y, 8), 6));
    std::thread::sleep(Duration::from_millis(650));
    let tick = world.on_tick_for(&player.uuid, 1);
    assert!(!has(&tick, PACKET_BLOCK_UPDATE));
    assert_eq!(world.get_block(9, y, 8), Some(dirt));

    world.handle_inbound_for(&player.uuid, &player_action(0, (9, y, 8), 7));
    std::thread::sleep(Duration::from_millis(950));
    let tick = world.on_tick_for(&player.uuid, 2);
    assert!(has(&tick, PACKET_BLOCK_UPDATE));
    assert_eq!(world.get_block(9, y, 8), Some(air));

    // 摔落伤害：20 格落差 -> 20 - 3 = 17 点伤害（剩余 3）。
    world.handle_inbound_for(&player.uuid, &move_pos(8.5, 100.0, 8.5, false));
    let reply = world.handle_inbound_for(&player.uuid, &move_pos(8.5, 80.0, 8.5, true));
    dump_frames("fall", &reply);
    let (_, health) = reply
        .iter()
        .find(|(n, _)| *n == codec::PACKET_SET_HEALTH)
        .expect("set_health after fall");
    let mut pos = 0;
    let got = codec::read_f32_be(health, &mut pos).unwrap();
    assert!((got - 3.0).abs() < 1e-4, "health={got}");
    assert_eq!(world.session_snapshot(&player.uuid).unwrap().survival.health, 3.0);

    // 死亡后 tick 会下发 combat kill；客户端重生恢复满血。
    let reply = world.handle_inbound_for(&player.uuid, &command("kill"));
    assert!(has(&reply, PACKET_PLAYER_COMBAT_KILL));
    let reply = world.handle_inbound_for(&player.uuid, &client_command(0));
    assert!(has(&reply, PACKET_RESPAWN));
    assert_eq!(world.session_snapshot(&player.uuid).unwrap().survival.health, 20.0);

    world.on_exit(&player.uuid);
}

#[test]
fn player_data_and_region_persistence_roundtrip() {
    let save_dir = test_root("save");
    let registry = Registry::get();
    let player = profile(4, "Saver");

    // 真实原版区块 NBT 往返：to_nbt_bytes -> from_nbt 保持方块一致。
    let manager = manager_with_vanilla();
    let raw = manager.core().generate_chunk(0, 0).expect("generate chunk 0,0");
    let original = ChunkData::from_nbt(&raw, registry).expect("parse vanilla chunk");
    let encoded = original.to_nbt_bytes(registry).expect("encode chunk nbt");
    let reparsed = ChunkData::from_nbt(&encoded, registry).expect("reparse chunk nbt");
    for y in [-64, 0, 32, 64, 100, 250, 319] {
        for (x, z) in [(0, 0), (5, 7), (15, 15)] {
            assert_eq!(
                original.block(x, y, z),
                reparsed.block(x, y, z),
                "block mismatch at ({x},{y},{z})"
            );
        }
    }
    assert_eq!(original.biomes.len(), reparsed.biomes.len());
    for (a, b) in original.biomes.iter().zip(reparsed.biomes.iter()) {
        assert_eq!(a, b, "biome mismatch");
    }

    // 第一实例：修改状态与方块后退出保存。
    let world1 = PlayWorld::with_save_dir(manager.core(), 0, Some(save_dir.clone()));
    world1.spawn_frames_for(&player.uuid, &player.username);
    assert!(world1.set_operator_for(Some(player.uuid), "Saver", true));
    let diamond = registry.item_id("minecraft:diamond").unwrap();
    let gold = registry.block_state_id("minecraft:gold_block").unwrap();
    let dirt = registry.block_state_id("minecraft:dirt").unwrap();
    world1.handle_inbound_for(&player.uuid, &command("clear"));
    world1.handle_inbound_for(&player.uuid, &command("give diamond 7"));
    world1.handle_inbound_for(&player.uuid, &command("gamemode survival"));
    world1.handle_inbound_for(&player.uuid, &command("tp 40.5 80.0 -20.5"));
    assert!(world1.set_block(40, 79, -20, gold).is_some());
    let spawn_y = world1.spawn_y(8, 8);
    assert!(world1.set_block(8, spawn_y - 1, 8, dirt).is_some());
    world1.on_exit(&player.uuid);

    let player_file = save_dir
        .join("playerdata")
        .join(format!("{}.dat", player.uuid));
    assert!(player_file.exists(), "playerdata not saved: {player_file:?}");
    let region_file = save_dir.join("region").join("r.0.0.mca");
    assert!(region_file.exists(), "region file missing: {region_file:?}");
    let region_file_neg = save_dir.join("region").join("r.0.-1.mca");
    assert!(
        region_file_neg.exists(),
        "region file for negative z missing: {region_file_neg:?}"
    );

    // 第二实例（全新插件管理器）：优先读取 .mca 与 playerdata。
    let manager2 = manager_with_vanilla();
    let world2 = PlayWorld::with_save_dir(manager2.core(), 0, Some(save_dir.clone()));
    let frames = world2.spawn_frames_for(&player.uuid, &player.username);
    let snapshot = world2.session_snapshot(&player.uuid).unwrap();
    assert_eq!(snapshot.game_mode, GameMode::Survival);
    assert_eq!(snapshot.position, (40.5, 80.0, -20.5));
    assert!(snapshot
        .inventory
        .slots
        .iter()
        .any(|s| s.item == diamond && s.count == 7));
    assert_eq!(world2.center_for(&player.uuid), (2, -2));
    assert!(frames
        .iter()
        .any(|(n, _)| *n == PACKET_PLAYER_POSITION));
    assert_eq!(world2.get_block(8, spawn_y - 1, 8), Some(dirt));
    let raw_saved = qexed_world::region::read_chunk(&region_file_neg, 2, 30)
        .expect("read saved region chunk")
        .expect("saved region chunk present");
    let parsed_saved = ChunkData::from_nbt(&raw_saved, registry).expect("parse saved region chunk");
    assert_eq!(parsed_saved.block(8, 79, 12), Some(gold), "saved chunk edit mismatch");
    assert_eq!(world2.get_block(40, 79, -20), Some(gold));
    world2.on_exit(&player.uuid);

    // hooks 路由：重连时按 profile.uuid 恢复，退出时再次保存。
    let hooks = PlayWorldHooks::new(world2.clone());
    let mut baseline = Vec::new();
    hooks.on_play_enter(779, &player, &mut baseline);
    assert!(baseline.iter().any(|(n, _)| *n == PACKET_PLAYER_POSITION));
    hooks.on_play_exit_profile(779, &player);
    assert!(world2.session_snapshot(&player.uuid).is_none());
    assert!(player_file.exists());

    let _ = std::fs::remove_dir_all(&save_dir);
}
