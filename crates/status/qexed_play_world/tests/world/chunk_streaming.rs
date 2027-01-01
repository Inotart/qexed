//! `qexed_play_world` 动态区块流式加载/卸载集成测试。
//!
//! 使用注入的确定性轻量 `ChunkSource` 覆盖流式状态机与 779 载荷编解码全链路；
//! 真实原版地形跨区块加载由 `qexed_server/tests/play_break_place.rs` 的无头原版客户端验证。

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use bytes::BytesMut;
use qexed_kernel::{ChunkSource, EngineMode, PluginId};
use qexed_nbt::{Tag, to_vec};
use qexed_packet::net_types::GameProfile;
use qexed_play::PlayHooks;
use qexed_play_world::codec::{
    PACKET_CHUNK_BATCH_FINISHED, PACKET_CHUNK_BATCH_START, PACKET_FORGET_LEVEL_CHUNK,
    PACKET_LEVEL_CHUNK_WITH_LIGHT, PACKET_SET_CHUNK_CACHE_CENTER, PACKET_SET_CHUNK_CACHE_RADIUS,
    SERVERBOUND_MOVE_PLAYER_POS, SERVERBOUND_MOVE_PLAYER_POS_ROT, SERVERBOUND_PLAYER_ACTION,
    pack_block_pos, read_varint, unpack_chunk_pos, write_varint,
};
use qexed_play_world::{PlayWorld, PlayWorldHooks, Registry};
use qexed_sdk_core::CoreSdk;

/// 生成最小合法 26.4.1 命名 NBT（`DataVersion=5141`），避免测试重复跑昂贵原版地形生成。
struct FastChunkSource;

impl ChunkSource for FastChunkSource {
    fn generate_chunk(&self, x: i32, z: i32) -> Result<Vec<u8>, String> {
        let string_list = |items: &[&str]| -> Tag {
            Tag::List(
                qexed_nbt::ListHeader {
                    tag_id: 8,
                    length: items.len() as i32,
                },
                Arc::from(
                    items
                        .iter()
                        .map(|s| Tag::String(Arc::from(*s)))
                        .collect::<Vec<_>>(),
                ),
            )
        };
        let mut sections = Vec::new();
        for sy in -4..20i8 {
            let mut sm = HashMap::new();
            sm.insert("Y".to_string(), Tag::Byte(sy));
            let mut bs = HashMap::new();
            bs.insert(
                "palette".to_string(),
                string_list(if sy <= 0 {
                    &["minecraft:stone"]
                } else {
                    &["minecraft:air"]
                }),
            );
            sm.insert("block_states".to_string(), Tag::Compound(Arc::new(bs)));
            let mut bio = HashMap::new();
            bio.insert("palette".to_string(), string_list(&["minecraft:plains"]));
            sm.insert("biomes".to_string(), Tag::Compound(Arc::new(bio)));
            sections.push(Tag::Compound(Arc::new(sm)));
        }
        let mut hms = HashMap::new();
        for name in ["WORLD_SURFACE", "MOTION_BLOCKING", "MOTION_BLOCKING_NO_LEAVES"] {
            hms.insert(name.to_string(), Tag::LongArray(Arc::from(vec![0i64; 36])));
        }
        let mut root = HashMap::new();
        root.insert("DataVersion".to_string(), Tag::Int(5141));
        root.insert("xPos".to_string(), Tag::Int(x));
        root.insert("zPos".to_string(), Tag::Int(z));
        root.insert("status".to_string(), Tag::String(Arc::from("minecraft:full")));
        root.insert("Heightmaps".to_string(), Tag::Compound(Arc::new(hms)));
        root.insert(
            "sections".to_string(),
            Tag::List(
                qexed_nbt::ListHeader {
                    tag_id: 10,
                    length: sections.len() as i32,
                },
                Arc::from(sections),
            ),
        );
        to_vec("", &Tag::Compound(Arc::new(root))).map_err(|e| e.to_string())
    }
}

fn fast_core() -> CoreSdk {
    let core = CoreSdk::new();
    core.install_chunk(
        &PluginId::new("test.fast_chunks"),
        Arc::new(FastChunkSource),
        EngineMode::Compatibility,
    );
    core
}

fn move_pos_frame(id: i32, x: f64, y: f64, z: f64) -> BytesMut {
    let mut body = Vec::new();
    for value in [x, y, z] {
        body.extend_from_slice(&value.to_bits().to_be_bytes());
    }
    if id == SERVERBOUND_MOVE_PLAYER_POS_ROT {
        body.extend_from_slice(&0.0_f32.to_bits().to_be_bytes());
        body.extend_from_slice(&0.0_f32.to_bits().to_be_bytes());
    }
    body.push(0x01); // onGround = true
    let mut full = Vec::new();
    write_varint(&mut full, id);
    full.extend_from_slice(&body);
    BytesMut::from(&full[..])
}

fn unpack_chunk_payloads(frames: &[(&'static str, Vec<u8>)], name: &'static str) -> Vec<(i32, i32)> {
    let mut out = Vec::new();
    for (packet_name, payload) in frames {
        if *packet_name == name {
            if name == PACKET_LEVEL_CHUNK_WITH_LIGHT {
                let cx = i32::from_be_bytes(payload[0..4].try_into().unwrap());
                let cz = i32::from_be_bytes(payload[4..8].try_into().unwrap());
                out.push((cx, cz));
            } else if name == PACKET_FORGET_LEVEL_CHUNK {
                let packed = i64::from_be_bytes(payload[0..8].try_into().unwrap());
                out.push(unpack_chunk_pos(packed));
            } else if name == PACKET_SET_CHUNK_CACHE_CENTER {
                let mut idx = 0;
                let cx = read_varint(payload, &mut idx).unwrap();
                let cz = read_varint(payload, &mut idx).unwrap();
                out.push((cx, cz));
            }
        }
    }
    out
}

fn batch_finished_count(frames: &[(&'static str, Vec<u8>)]) -> i32 {
    frames
        .iter()
        .filter(|(n, _)| *n == PACKET_CHUNK_BATCH_FINISHED)
        .map(|(_, payload)| read_varint(payload, &mut 0).unwrap())
        .sum()
}

/// 等待后台地形工作线程完成当前队列并取出所有就绪帧（模拟 `on_tick` 的 `poll_ready`）。
fn drain_background(world: &PlayWorld) -> Vec<(&'static str, Vec<u8>)> {
    use std::thread;
    use std::time::{Duration, Instant};
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut out = Vec::new();
    loop {
        out.extend(world.poll_ready());
        if world.pending_count() == 0 && world.ready_len() == 0 {
            return out;
        }
        assert!(Instant::now() < deadline, "background chunk generation timed out");
        thread::sleep(Duration::from_millis(2));
    }
}

fn spawn_all(world: &PlayWorld) -> Vec<(&'static str, Vec<u8>)> {
    let mut frames = world.spawn_frames();
    frames.extend(drain_background(world));
    frames
}

fn move_all(world: &PlayWorld, frame: &BytesMut) -> Vec<(&'static str, Vec<u8>)> {
    let mut frames = world.handle_inbound(frame);
    frames.extend(drain_background(world));
    frames
}

fn dump_frames(prefix: &str, frames: &[(&'static str, Vec<u8>)]) {
    let Ok(dir) = std::env::var("QEXED_PLAY_WORLD_DUMP_DIR") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).expect("create dump dir");
    for (i, (name, payload)) in frames.iter().enumerate() {
        let short = name.trim_start_matches("minecraft:");
        std::fs::write(dir.join(format!("{short}__{prefix}_{i:02}.bin")), payload)
            .expect("dump frame");
    }
}

#[test]
fn shared_chunk_tickets_generate_once_and_fan_out() {
    struct CountingChunkSource {
        generated: AtomicUsize,
    }
    impl ChunkSource for CountingChunkSource {
        fn generate_chunk(&self, x: i32, z: i32) -> Result<Vec<u8>, String> {
            self.generated.fetch_add(1, Ordering::Relaxed);
            FastChunkSource.generate_chunk(x, z)
        }
    }

    let core = CoreSdk::new();
    let source = Arc::new(CountingChunkSource {
        generated: AtomicUsize::new(0),
    });
    core.install_chunk(
        &PluginId::new("test.counting_chunks"),
        source.clone(),
        EngineMode::Compatibility,
    );
    let world = PlayWorld::with_view_radius(core, 1);
    let alice = uuid::Uuid::from_u128(1);
    let bob = uuid::Uuid::from_u128(2);
    let mut alice_frames = world.spawn_frames_for(&alice, "Alice");
    let mut bob_frames = world.spawn_frames_for(&bob, "Bob");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        alice_frames.extend(world.poll_ready_for(&alice));
        bob_frames.extend(world.poll_ready_for(&bob));
        if world.pending_count() == 0 && world.ready_len() == 0 {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "background chunk generation timed out");
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let chunk_frames = |frames: &[(&'static str, Vec<u8>)]| {
        frames
            .iter()
            .filter(|(name, _)| *name == PACKET_LEVEL_CHUNK_WITH_LIGHT)
            .count()
    };
    assert_eq!(chunk_frames(&alice_frames), 9);
    assert_eq!(chunk_frames(&bob_frames), 9);
    assert_eq!(world.sent_chunks_for(&alice).len(), 9);
    assert_eq!(world.sent_chunks_for(&bob).len(), 9);
    assert_eq!(
        source.generated.load(Ordering::Relaxed),
        9,
        "shared chunk tickets must generate each chunk once"
    );

    // 两个玩家同时跨到同一新中心：新增列同样共享票据。
    let frame = move_pos_frame(SERVERBOUND_MOVE_PLAYER_POS_ROT, 24.5, 64.0, 8.5);
    let mut alice_move = world.handle_inbound_for(&alice, &frame);
    let mut bob_move = world.handle_inbound_for(&bob, &frame);
    loop {
        alice_move.extend(world.poll_ready_for(&alice));
        bob_move.extend(world.poll_ready_for(&bob));
        if world.pending_count() == 0 && world.ready_len() == 0 {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "background chunk generation timed out");
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert_eq!(chunk_frames(&alice_move), 3);
    assert_eq!(chunk_frames(&bob_move), 3);
    assert_eq!(
        source.generated.load(Ordering::Relaxed),
        12,
        "only the three new column chunks are generated"
    );
}

#[test]
fn concurrent_chunk_loads_generate_once() {
    struct SlowChunkSource {
        generated: AtomicUsize,
        first: AtomicBool,
    }
    impl ChunkSource for SlowChunkSource {
        fn generate_chunk(&self, x: i32, z: i32) -> Result<Vec<u8>, String> {
            self.generated.fetch_add(1, Ordering::Relaxed);
            if !self.first.swap(true, Ordering::SeqCst) {
                std::thread::sleep(std::time::Duration::from_millis(80));
            }
            FastChunkSource.generate_chunk(x, z)
        }
    }

    let core = CoreSdk::new();
    let source = Arc::new(SlowChunkSource {
        generated: AtomicUsize::new(0),
        first: AtomicBool::new(false),
    });
    core.install_chunk(
        &PluginId::new("test.slow_chunks"),
        source.clone(),
        EngineMode::Compatibility,
    );
    let world = PlayWorld::with_view_radius(core, 0);
    let handles: Vec<_> = (0..4)
        .map(|_| {
            let world = world.clone();
            std::thread::spawn(move || world.chunk_in("minecraft:overworld", 5, -3))
        })
        .collect();
    for handle in handles {
        assert!(handle.join().expect("chunk loader thread").is_ok());
    }
    assert_eq!(
        source.generated.load(Ordering::Relaxed),
        1,
        "concurrent loads of the same chunk must generate once"
    );
}

#[test]
fn moving_across_chunks_streams_load_and_unload() {
    let world = PlayWorld::with_view_radius(fast_core(), 1);
    let spawn = spawn_all(&world);
    assert_eq!(
        spawn
            .iter()
            .filter(|(name, _)| *name == PACKET_LEVEL_CHUNK_WITH_LIGHT)
            .count(),
        9,
        "view radius 1 loads 3x3 chunks"
    );
    assert!(spawn.iter().any(|(name, payload)| *name == PACKET_SET_CHUNK_CACHE_RADIUS
        && payload == &[1]));
    assert_eq!(
        unpack_chunk_payloads(&spawn, PACKET_SET_CHUNK_CACHE_CENTER),
        vec![(0, 0)]
    );
    assert_eq!(batch_finished_count(&spawn), 9);
    assert_eq!(world.sent_chunks().len(), 9);

    // 玩家从区块 (0,0) 走到 (1,0)：卸载 x=-1 整列，加载 x=2 整列。
    let replies = move_all(
        &world,
        &move_pos_frame(SERVERBOUND_MOVE_PLAYER_POS_ROT, 24.5, 64.0, 8.5),
    );
    let mut unloaded = unpack_chunk_payloads(&replies, PACKET_FORGET_LEVEL_CHUNK);
    unloaded.sort();
    assert_eq!(unloaded, vec![(-1, -1), (-1, 0), (-1, 1)]);
    assert_eq!(
        unpack_chunk_payloads(&replies, PACKET_SET_CHUNK_CACHE_CENTER),
        vec![(1, 0)]
    );
    let mut loaded = unpack_chunk_payloads(&replies, PACKET_LEVEL_CHUNK_WITH_LIGHT);
    loaded.sort();
    assert_eq!(loaded, vec![(2, -1), (2, 0), (2, 1)]);
    assert!(replies
        .iter()
        .any(|(n, _)| *n == PACKET_CHUNK_BATCH_START));
    assert_eq!(batch_finished_count(&replies), 3);
    assert_eq!(world.center(), (1, 0));
    assert_eq!(world.sent_chunks().len(), 9);
    assert!(world.sent_chunks().contains(&(2, 1)));
    assert!(!world.sent_chunks().contains(&(-1, 0)));

    // 同一区块内移动不产生任何流式帧。
    assert!(world
        .handle_inbound(&move_pos_frame(SERVERBOUND_MOVE_PLAYER_POS, 30.5, 64.0, 12.5))
        .is_empty());

    // 连续跨多区块走远：已发送集合始终等于以玩家为中心的目标视距集合。
    let replies = move_all(
        &world,
        &move_pos_frame(SERVERBOUND_MOVE_PLAYER_POS_ROT, 56.5, 64.0, -40.5),
    );
    assert_eq!(world.center(), (3, -3));
    assert_eq!(
        unpack_chunk_payloads(&replies, PACKET_SET_CHUNK_CACHE_CENTER),
        vec![(3, -3)]
    );
    let expected: HashSet<(i32, i32)> = (-1..=1)
        .flat_map(|dz| (-1..=1).map(move |dx| (3 + dx, -3 + dz)))
        .collect();
    assert_eq!(world.sent_chunks(), expected);
    assert_eq!(
        unpack_chunk_payloads(&replies, PACKET_FORGET_LEVEL_CHUNK).len(),
        9
    );
    assert_eq!(batch_finished_count(&replies), 9);
    dump_frames("spawn", &spawn);
    dump_frames("move", &replies);
}

#[test]
fn player_block_edits_survive_chunk_unload_and_reload() {
    let world = PlayWorld::with_view_radius(fast_core(), 0);
    world.spawn_frames();
    let registry = Registry::get();
    let air = registry.block_state_id("minecraft:air").unwrap();
    let stone = registry.block_state_id("minecraft:stone").unwrap();
    let y = world.spawn_y(8, 8) - 1;
    assert_eq!(world.get_block(8, y, 8), Some(stone));

    // 破坏方块（dirty），随后离开区块触发卸载，再返回重新下发。
    let mut body = Vec::new();
    write_varint(&mut body, 0); // START_DESTROY_BLOCK
    body.extend_from_slice(&pack_block_pos(8, y, 8).to_be_bytes());
    body.push(1);
    write_varint(&mut body, 5);
    let mut frame = Vec::new();
    write_varint(&mut frame, SERVERBOUND_PLAYER_ACTION);
    frame.extend_from_slice(&body);
    assert!(world
        .handle_inbound(&BytesMut::from(&frame[..]))
        .iter()
        .any(|(n, _)| *n == "minecraft:block_update"));
    assert_eq!(world.get_block(8, y, 8), Some(air));

    let away = world.handle_inbound(&move_pos_frame(
        SERVERBOUND_MOVE_PLAYER_POS_ROT,
        24.5,
        64.0,
        8.5,
    ));
    assert_eq!(
        unpack_chunk_payloads(&away, PACKET_FORGET_LEVEL_CHUNK),
        vec![(0, 0)]
    );
    assert!(!world.sent_chunks().contains(&(0, 0)));
    assert_eq!(world.get_block(8, y, 8), Some(air), "dirty chunk must stay cached");

    let mut back = world.handle_inbound(&move_pos_frame(
        SERVERBOUND_MOVE_PLAYER_POS_ROT,
        8.5,
        64.0,
        8.5,
    ));
    // 跨区块移动统一走多区域后台 worker 编码，tx 帧经 poll_ready 下发。
    back.extend(drain_background(&world));
    assert_eq!(
        unpack_chunk_payloads(&back, PACKET_LEVEL_CHUNK_WITH_LIGHT),
        vec![(0, 0)]
    );
    assert_eq!(world.get_block(8, y, 8), Some(air));

    // 仅 779 生效的钩子路径与旧协议零回归。
    let hooks = PlayWorldHooks::new(world.clone());
    let profile = GameProfile {
        uuid: uuid::Uuid::nil(),
        username: "tester".into(),
        properties: Vec::new(),
    };
    let mut move_frame = move_pos_frame(SERVERBOUND_MOVE_PLAYER_POS_ROT, 40.5, 64.0, 8.5);
    assert!(hooks
        .on_serverbound_reply(340, &profile, &mut move_frame)
        .is_empty());
    assert_eq!(world.center(), (0, 0));
    let replies = hooks.on_serverbound_reply(779, &profile, &mut move_frame);
    assert_eq!(
        unpack_chunk_payloads(&replies, PACKET_SET_CHUNK_CACHE_CENTER),
        vec![(2, 0)]
    );
    assert_eq!(world.center(), (2, 0));
}
