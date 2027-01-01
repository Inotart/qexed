//! Play 层多世界集成测试：`/dimension` 切维度、维度化区块缓存与存档目录、
//! 玩家 NBT 维度持久化、同维度广播隔离。

use std::path::PathBuf;

use bytes::BytesMut;
use qexed_play_world::codec::{
    pack_block_pos, read_string, read_varint, write_string, write_varint, PACKET_BLOCK_UPDATE,
    PACKET_LEVEL_CHUNK_WITH_LIGHT, PACKET_RESPAWN, PACKET_SYSTEM_CHAT, SERVERBOUND_CHAT_COMMAND,
    SERVERBOUND_PLAYER_ACTION,
};
use qexed_play_world::{PlayWorld, Registry, OVERWORLD, THE_END, THE_NETHER};
use qexed_plugin::{PluginManager, StaticLoader};
use qexed_world_plugin::VanillaWorldPlugin;
use uuid::Uuid;

fn test_root(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "qexed_multiworld_{}_{}_{}",
        name,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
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
    assert!(report.is_enabled(VanillaWorldPlugin::ID));
    manager
}

fn command(cmd: &str) -> BytesMut {
    let mut body = Vec::new();
    write_string(&mut body, cmd);
    let mut out = Vec::new();
    write_varint(&mut out, SERVERBOUND_CHAT_COMMAND);
    out.extend_from_slice(&body);
    BytesMut::from(&out[..])
}

fn player_action(action: i32, pos: (i32, i32, i32), sequence: i32) -> BytesMut {
    let mut body = Vec::new();
    write_varint(&mut body, action);
    body.extend_from_slice(&pack_block_pos(pos.0, pos.1, pos.2).to_be_bytes());
    body.push(1);
    write_varint(&mut body, sequence);
    let mut out = Vec::new();
    write_varint(&mut out, SERVERBOUND_PLAYER_ACTION);
    out.extend_from_slice(&body);
    BytesMut::from(&out[..])
}

fn system_text(frames: &[(&'static str, Vec<u8>)]) -> String {
    let mut out = String::new();
    for (name, payload) in frames {
        if *name == PACKET_SYSTEM_CHAT {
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

/// 解析 respawn 负载的 `(dimension_type_id, dimension)`。
fn respawn_dimension(payload: &[u8]) -> (i32, String) {
    let mut pos = 0;
    let type_id = read_varint(payload, &mut pos).expect("dimension type");
    let dimension = read_string(payload, &mut pos).expect("dimension name");
    (type_id, dimension)
}

fn respawn_frames(frames: &[(&'static str, Vec<u8>)]) -> Vec<(i32, String)> {
    frames
        .iter()
        .filter(|(name, _)| *name == PACKET_RESPAWN)
        .map(|(_, payload)| respawn_dimension(payload))
        .collect()
}

#[test]
fn dimension_command_switches_dims_and_respawns_client() {
    let mut manager = manager_with_vanilla("switch");
    let world = PlayWorld::with_save_dir(manager.core(), 0, None);
    let alice = Uuid::from_u128(11);
    world.spawn_frames_for(&alice, "Alice");
    assert_eq!(world.dimension_of(&alice).as_deref(), Some(OVERWORLD));

    // /dimension nether：respawn 帧带下界类型 ID 1 与维度键，随后重新下发初始世界帧。
    let reply = world.handle_inbound_for(&alice, &command("/dimension nether"));
    let respawns = respawn_frames(&reply);
    assert_eq!(respawns, vec![(1, THE_NETHER.to_string())]);
    assert!(
        reply
            .iter()
            .any(|(name, _)| *name == PACKET_LEVEL_CHUNK_WITH_LIGHT),
        "switch must re-stream chunks in the new dimension"
    );
    assert!(system_text(&reply).contains(THE_NETHER));
    assert_eq!(world.dimension_of(&alice).as_deref(), Some(THE_NETHER));
    let snapshot = world.session_snapshot(&alice).unwrap();
    assert_eq!(snapshot.dimension, THE_NETHER);
    let spawn_y = world.spawn_y_in(THE_NETHER, 8, 8);
    assert_eq!(snapshot.position, (8.5, spawn_y as f64, 8.5));
    // 下界出生区块与主世界缓存分离。
    assert!(world.get_block_in(THE_NETHER, 8, spawn_y - 1, 8).is_some());

    // 查询当前维度。
    let query = world.handle_inbound_for(&alice, &command("/dimension"));
    assert!(system_text(&query).contains(THE_NETHER));

    // 末地：类型 ID 2。
    let end = world.handle_inbound_for(&alice, &command("/dim end"));
    assert_eq!(
        respawn_frames(&end),
        vec![(2, THE_END.to_string())]
    );
    assert_eq!(world.dimension_of(&alice).as_deref(), Some(THE_END));

    // 切回主世界：类型 ID 0，且重复切换同一维度不产生帧。
    let back = world.handle_inbound_for(&alice, &command("/dimension overworld"));
    assert_eq!(
        respawn_frames(&back),
        vec![(0, OVERWORLD.to_string())]
    );
    let repeat = world.handle_inbound_for(&alice, &command("/dimension overworld"));
    assert!(respawn_frames(&repeat).is_empty());
    assert!(system_text(&repeat).contains("当前已在维度"));

    // 合法自定义维度可切换；非法名称被拒绝且不改变当前维度。
    let custom = world.handle_inbound_for(&alice, &command("/dimension acme:arena"));
    assert_eq!(
        respawn_frames(&custom),
        vec![(0, "acme:arena".to_string())]
    );
    assert_eq!(world.dimension_of(&alice).as_deref(), Some("acme:arena"));
    let invalid = world.handle_inbound_for(&alice, &command("/dimension nope"));
    assert!(system_text(&invalid).contains("用法"));
    assert_eq!(world.dimension_of(&alice).as_deref(), Some("acme:arena"));
    let back_overworld = world.handle_inbound_for(&alice, &command("/dimension overworld"));
    assert_eq!(
        respawn_frames(&back_overworld),
        vec![(0, OVERWORLD.to_string())]
    );
    let _ = manager.shutdown();
}

#[test]
fn dimension_chunks_persist_in_vanilla_dir_layout_and_broadcast_isolated() {
    let save = test_root("save");
    let alice = Uuid::from_u128(21);
    let bob = Uuid::from_u128(22);
    let carol = Uuid::from_u128(23);
    let registry = Registry::get();
    let gold = registry.block_state_id("minecraft:gold_block").unwrap();
    let air = registry.block_state_id("minecraft:air").unwrap();

    let mut manager1 = manager_with_vanilla("world1");
    let world1 = PlayWorld::with_save_dir(manager1.core(), 0, Some(save.clone()));
    world1.spawn_frames_for(&alice, "Alice");
    world1.spawn_frames_for(&bob, "Bob");
    world1.spawn_frames_for(&carol, "Carol");
    assert!(world1.set_operator_for(Some(alice), "Alice", true));
    // 三名玩家切到下界；bob 回到主世界。
    world1.handle_inbound_for(&alice, &command("/dimension nether"));
    world1.handle_inbound_for(&carol, &command("/dimension nether"));
    world1.handle_inbound_for(&bob, &command("/dimension overworld"));

    // 下界放置方块：写入 DIM-1/region，不影响主世界同坐标。
    world1
        .set_block_in(THE_NETHER, 40, 79, -20, gold)
        .expect("place gold in nether");
    world1.flush_dirty_chunks();
    assert_eq!(
        world1.get_block_in(THE_NETHER, 40, 79, -20),
        Some(gold)
    );
    assert_ne!(world1.get_block(40, 79, -20), Some(gold));
    let nether_region = save.join("DIM-1").join("region");
    assert!(nether_region.is_dir(), "DIM-1/region must exist");
    assert!(
        std::fs::read_dir(&nether_region)
            .unwrap()
            .filter_map(Result::ok)
            .next()
            .is_some(),
        "nether chunk must be written to DIM-1/region"
    );

    // 广播隔离：alice 在下界生存模式瞬时破坏火把，只有同维度的 carol 收到
    // block_update；主世界的 bob 收不到。
    let spawn_y = world1.spawn_y_in(THE_NETHER, 8, 8);
    let torch = registry.block_state_id("minecraft:torch").unwrap();
    world1
        .set_block_in(THE_NETHER, 8, spawn_y, 8, torch)
        .expect("place torch in nether");
    world1.handle_inbound_for(&alice, &command("/gamemode survival"));
    let _ = world1.handle_inbound_for(&alice, &player_action(0, (8, spawn_y, 8), 1));
    assert_eq!(
        world1.get_block_in(THE_NETHER, 8, spawn_y, 8),
        Some(air)
    );
    let _ = world1.on_tick_for(&bob, 1);
    let bob_tick = world1.on_tick_for(&bob, 26);
    assert!(
        !bob_tick
            .iter()
            .any(|(name, _)| *name == PACKET_BLOCK_UPDATE),
        "overworld player must not receive nether block updates"
    );
    let carol_tick = world1.on_tick_for(&carol, 1);
    assert!(
        carol_tick
            .iter()
            .any(|(name, _)| *name == PACKET_BLOCK_UPDATE),
        "same-dimension player should receive block updates"
    );

    // 退出保存玩家数据（含 Dimension）。
    world1.on_exit(&alice);
    let _ = manager1.shutdown();

    // 重新加载世界：下界方块仍在，玩家以保存的维度入服并收到对应 respawn。
    let mut manager2 = manager_with_vanilla("world2");
    let world2 = PlayWorld::with_save_dir(manager2.core(), 0, Some(save.clone()));
    assert_eq!(
        world2.get_block_in(THE_NETHER, 40, 79, -20),
        Some(gold)
    );
    let frames = world2.spawn_frames_for(&alice, "Alice");
    assert_eq!(
        respawn_frames(&frames),
        vec![(1, THE_NETHER.to_string())]
    );
    assert_eq!(world2.dimension_of(&alice).as_deref(), Some(THE_NETHER));
    // 主世界新玩家不会附加 respawn 帧。
    let overworld_frames = world2.spawn_frames_for(&Uuid::from_u128(99), "Dora");
    assert!(respawn_frames(&overworld_frames).is_empty());
    let _ = manager2.shutdown();
    let _ = std::fs::remove_dir_all(&save);
}

#[test]
fn custom_dimension_void_chunks_bypass_engine_and_persist_edits() {
    let save = test_root("void_save");
    let alice = Uuid::from_u128(31);
    let registry = Registry::get();
    let air = registry.block_state_id("minecraft:air").unwrap();
    let stone = registry.block_state_id("minecraft:stone").unwrap();
    let dim = "qexed:tictactoe_game";

    // 启用原版地形引擎时，自定义维度仍由 host 直接给出 void 区块，不走 Overworld 地形。
    let mut manager1 = manager_with_vanilla("void_world1");
    let world1 = PlayWorld::with_save_dir(manager1.core(), 0, Some(save.clone()));
    world1.spawn_frames_for(&alice, "Alice");
    // 原版维度仍调用区块引擎且地形非空，自定义维度由 host 直接给出 void 区块。
    let core_bytes = manager1
        .core()
        .generate_chunk(0, 0)
        .expect("overworld engine chunk");
    let data = qexed_world::data::VanillaData::bundled().expect("bundled data");
    let nbt = qexed_world_plugin::VanillaChunkSource::decode_chunk_nbt(&core_bytes)
        .expect("decode overworld NBT");
    let blocks = qexed_world::chunk::nbt::decode_chunk_blocks(&data, &nbt, -64, 384)
        .expect("decode overworld blocks");
    assert!(blocks.iter().any(|&b| b != 0), "overworld must still use vanilla terrain");
    assert!(world1.chunk_in(OVERWORLD, 0, 0).is_ok());
    assert_eq!(world1.get_block_in(dim, 8, -52, 8), Some(air));
    assert_eq!(world1.get_block_in(dim, 0, 64, -24), Some(air));

    let frames = world1.handle_inbound_for(&alice, &command("/dimension qexed:tictactoe_game"));
    assert_eq!(respawn_frames(&frames), vec![(0, dim.to_string())]);
    assert!(
        frames
            .iter()
            .any(|(name, _)| *name == PACKET_LEVEL_CHUNK_WITH_LIGHT),
        "custom dimension spawn must send void chunks immediately"
    );
    // 插件 world_set_blocks 编辑写入独立存档目录并可读。
    assert_eq!(world1.set_block_in(dim, 8, -52, 8, stone), Some(air));
    world1.flush_dirty_chunks();
    assert_eq!(world1.get_block_in(dim, 8, -52, 8), Some(stone));
    assert_ne!(world1.get_block_in(OVERWORLD, 8, -52, 8), Some(stone));
    let region = save.join("dimensions").join("qexed").join("tictactoe_game").join("region");
    assert!(region.is_dir(), "custom dimension region dir must exist");
    assert!(
        std::fs::read_dir(&region)
            .unwrap()
            .filter_map(Result::ok)
            .next()
            .is_some(),
        "edited custom dimension chunk must be persisted"
    );
    world1.on_exit(&alice);
    let _ = manager1.shutdown();

    // 重载后编辑保留，未编辑区域仍为空气。
    let mut manager2 = manager_with_vanilla("void_world2");
    let world2 = PlayWorld::with_save_dir(manager2.core(), 0, Some(save.clone()));
    assert_eq!(world2.get_block_in(dim, 8, -52, 8), Some(stone));
    assert_eq!(world2.get_block_in(dim, 9, -52, 8), Some(air));
    assert_eq!(world2.get_block_in("qexed:xiangqi_lobby", 8, -52, 8), Some(air));
    let _ = manager2.shutdown();
    let _ = std::fs::remove_dir_all(&save);
}
