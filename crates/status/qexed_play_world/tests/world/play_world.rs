//! `qexed_play_world` 集成测试：经 `VanillaWorldPlugin` 生成真实原版区块，
//! 验证 779 区块载荷、方块破坏/放置状态机与即时回复帧。

use std::path::PathBuf;

use bytes::BytesMut;
use qexed_plugin::{PluginManager, StaticLoader};
use qexed_play_world::codec::{
    PACKET_BLOCK_CHANGED_ACK, PACKET_BLOCK_UPDATE, PACKET_LEVEL_CHUNK_WITH_LIGHT,
    PACKET_PLAYER_POSITION, PACKET_SET_HELD_SLOT, SERVERBOUND_MOVE_PLAYER_POS,
    SERVERBOUND_PLAYER_ACTION, SERVERBOUND_SET_CREATIVE_MODE_SLOT, SERVERBOUND_USE_ITEM_ON,
    pack_block_pos, write_varint,
};
use qexed_play_world::{PlayWorld, PlayWorldHooks, Registry};
use qexed_play::PlayHooks;
use qexed_packet::net_types::GameProfile;
use qexed_world_plugin::VanillaWorldPlugin;

fn test_root(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("qexed_play_world_{}_{}", name, std::process::id()))
}

fn manager_with_vanilla() -> PluginManager {
    let loader = StaticLoader::new();
    loader
        .register_builtin(VanillaWorldPlugin::manifest(), || {
            Box::new(VanillaWorldPlugin::new())
        })
        .expect("valid builtin manifest");
    let mut manager = PluginManager::new(test_root("manager"));
    manager.add_loader(Box::new(loader));
    let report = manager.load_all(&test_root("plugins")).clone();
    assert!(!report.has_errors(), "unexpected failures: {:?}", report.failures);
    assert!(report.is_enabled(VanillaWorldPlugin::ID));
    manager
}

fn player_action_frame(action: i32, x: i32, y: i32, z: i32, sequence: i32) -> BytesMut {
    let mut body = Vec::new();
    write_varint(&mut body, action);
    body.extend_from_slice(&pack_block_pos(x, y, z).to_be_bytes());
    body.push(1); // Direction.UP
    write_varint(&mut body, sequence);
    let mut frame = BytesMut::new();
    frame.extend_from_slice(&body);
    let mut full = Vec::new();
    write_varint(&mut full, SERVERBOUND_PLAYER_ACTION);
    full.extend_from_slice(&frame);
    BytesMut::from(&full[..])
}

fn use_item_on_frame(x: i32, y: i32, z: i32, direction: u8, sequence: i32) -> BytesMut {
    let mut body = Vec::new();
    write_varint(&mut body, 0); // InteractionHand.MAIN_HAND
    body.extend_from_slice(&pack_block_pos(x, y, z).to_be_bytes());
    body.push(direction);
    for _ in 0..3 {
        body.extend_from_slice(&0.5_f32.to_bits().to_be_bytes());
    }
    body.push(0); // inside
    body.push(0); // worldBorderHit
    write_varint(&mut body, sequence);
    let mut frame = BytesMut::new();
    frame.extend_from_slice(&body);
    let mut full = Vec::new();
    write_varint(&mut full, SERVERBOUND_USE_ITEM_ON);
    full.extend_from_slice(&frame);
    BytesMut::from(&full[..])
}

#[test]
fn vanilla_chunks_support_break_and_place_blocks() {
    let manager = manager_with_vanilla();
    let world = PlayWorld::with_spawn_radius(manager.core(), 0);
    let registry = Registry::get();
    assert_eq!(
        qexed_packet_id_table::protocol_id_of_packet(
            779,
            qexed_network::Stage::Play,
            qexed_network::Direction::Clientbound,
            "minecraft:block_update"
        ),
        Some(9)
    );
    assert_eq!(
        qexed_packet_id_table::protocol_id_of_packet(
            779,
            qexed_network::Stage::Play,
            qexed_network::Direction::Clientbound,
            "minecraft:block_changed_ack"
        ),
        Some(5)
    );
    let stone = registry.block_state_id("minecraft:stone").unwrap();
    let air = registry.block_state_id("minecraft:air").unwrap();

    let frames = world.spawn_frames();
    let chunks: Vec<_> = frames
        .iter()
        .filter(|(name, _)| *name == PACKET_LEVEL_CHUNK_WITH_LIGHT)
        .collect();
    assert_eq!(chunks.len(), 1, "spawn radius 0 loads exactly one chunk");
    assert!(
        frames.iter().any(|(name, _)| *name == PACKET_PLAYER_POSITION),
        "spawn frames must position the player"
    );
    assert!(
        frames.iter().any(|(name, _)| *name == PACKET_SET_HELD_SLOT),
        "spawn frames must set held slot"
    );

    // 测试前置：生产默认背包为空；显式通过创造槽位包给快捷栏槽 0 放入 64 石头。
    let mut creative_body = Vec::new();
    creative_body.extend_from_slice(&36_i16.to_be_bytes()); // menu slot 36 = 快捷栏 0
    write_varint(&mut creative_body, 64);
    write_varint(&mut creative_body, registry.item_id("minecraft:stone").unwrap() as i32);
    write_varint(&mut creative_body, 0); // added components
    write_varint(&mut creative_body, 0); // removed components
    let mut creative_frame = Vec::new();
    write_varint(&mut creative_frame, SERVERBOUND_SET_CREATIVE_MODE_SLOT);
    creative_frame.extend_from_slice(&creative_body);
    world.handle_inbound(&BytesMut::from(&creative_frame[..]));
    assert_eq!(
        world.session_snapshot(&uuid::Uuid::nil()).unwrap().inventory.slots[0],
        qexed_play_world::ItemStack::new(registry.item_id("minecraft:stone").unwrap(), 64)
    );

    // 选一个真实存在的地面方块（出生点附近，y 从高到低找第一个非空气方块）。
    let spawn_y = world.spawn_y(8, 8);
    let target_y = spawn_y - 1;
    let ground = world.get_block(8, target_y, 8).expect("ground block");
    assert_ne!(ground, air, "spawn column must have solid ground");

    // 破坏：START_DESTROY_BLOCK (0) + STOP_DESTROY_BLOCK (3)
    let start = player_action_frame(0, 8, target_y, 8, 7);
    let replies = world.handle_inbound(&start);
    let update = replies
        .iter()
        .find(|(name, _)| *name == PACKET_BLOCK_UPDATE)
        .expect("block_update on break");
    assert_eq!(
        &update.1[..8],
        &pack_block_pos(8, target_y, 8).to_be_bytes()
    );
    assert_eq!(&update.1[8..], &[0]); // air
    assert!(
        replies
            .iter()
            .any(|(name, payload)| *name == PACKET_BLOCK_CHANGED_ACK && payload == &[7]),
        "block_changed_ack must echo sequence 7"
    );
    assert_eq!(world.get_block(8, target_y, 8), Some(air));

    // 放置：对刚破坏的位置的下方方块顶面（Direction.UP=1）使用物品。
    // 26.4.1 `replaceClicked` 会把水等可替换方块原位替换；默认海洋地形下
    // (8, target_y - 1, 8) 可能是水，显式铺实点击支撑格，保证测试验证的是
    // 「破坏后按 UP 面在相邻格放置」链路而非流体替换分支。
    world.set_block(8, target_y - 1, 8, stone);
    let place = use_item_on_frame(8, target_y - 1, 8, 1, 9);
    let replies = world.handle_inbound(&place);
    let update = replies
        .iter()
        .find(|(name, _)| *name == PACKET_BLOCK_UPDATE)
        .expect("block_update on place");
    assert_eq!(
        &update.1[..8],
        &pack_block_pos(8, target_y, 8).to_be_bytes()
    );
    let mut cursor = 8;
    let state = qexed_play_world::codec::read_varint(&update.1, &mut cursor).unwrap();
    assert_eq!(state as u32, stone, "explicit held item is stone");
    assert!(
        replies
            .iter()
            .any(|(name, payload)| *name == PACKET_BLOCK_CHANGED_ACK && payload == &[9]),
        "block_changed_ack must echo sequence 9"
    );
    assert_eq!(world.get_block(8, target_y, 8), Some(stone));

    // 通过 PlayWorldHooks 的 on_serverbound_reply 走同一条钩子路径。
    let hooks = PlayWorldHooks::new(world.clone());
    let profile = GameProfile {
        uuid: uuid::Uuid::nil(),
        username: "tester".into(),
        properties: Vec::new(),
    };
    let break_frame = player_action_frame(3, 8, target_y, 8, 11);
    let reply = hooks.on_serverbound_reply(779, &profile, &mut break_frame.clone());
    assert!(reply.iter().any(|(name, _)| *name == PACKET_BLOCK_UPDATE));
    assert_eq!(world.get_block(8, target_y, 8), Some(air));
    // 旧协议不触发世界逻辑，保持零回归。
    assert!(hooks
        .on_serverbound_reply(340, &profile, &mut break_frame.clone())
        .is_empty());

    // 可选导出所有 779 基准帧供官方映射 jar 逐字节 codec 核验。
    if let Ok(dir) = std::env::var("QEXED_PLAY_WORLD_DUMP_DIR") {
        let dir = PathBuf::from(dir);
        std::fs::create_dir_all(&dir).expect("create dump dir");
        for (i, (name, payload)) in frames.iter().enumerate() {
            let short = name.trim_start_matches("minecraft:");
            std::fs::write(dir.join(format!("spawn_{i:02}_{short}.bin")), payload)
                .expect("dump spawn frame");
        }
        for (i, (name, payload)) in reply.iter().enumerate() {
            let short = name.trim_start_matches("minecraft:");
            std::fs::write(dir.join(format!("reply_{i:02}_{short}.bin")), payload)
                .expect("dump reply frame");
        }
    }

    // 真实 TCP 双工验证：handle_play_with_hooks + PlayWorldHooks 完整链路。
    let runtime = tokio::runtime::Runtime::new().expect("tokio runtime");
    runtime.block_on(async move {
        use qexed_network::{ConnectionState, Direction, PacketSink, PacketStream, Stage};
        use qexed_packet_id_table::packet_name_of_id;
        use qexed_play::handle_play_with_hooks;
        use qexed_status::ServerSettings;
        use tokio::io::AsyncWriteExt;
        use tokio::net::{TcpListener, TcpStream};

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server_hooks = PlayWorldHooks::new(world.clone());
        let server = tokio::spawn(async move {
            let (socket, _) = listener.accept().await.unwrap();
            let (read, write) = socket.into_split();
            let state = ConnectionState::new(779);
            let mut packets = PacketStream::with_connection_state(read, state.clone());
            let mut sink = PacketSink::with_connection_state(write, state);
            handle_play_with_hooks(
                &mut packets,
                &mut sink,
                &profile,
                779,
                &ServerSettings {
                    io_timeout: std::time::Duration::from_secs(5),
                    ..Default::default()
                },
                &server_hooks,
            )
            .await
        });

        let socket = TcpStream::connect(addr).await.unwrap();
        let (mut read, mut write) = socket.into_split();

        // 基线包由 initial_play_baseline(login 等) + spawn_frames 组成，
        // 读到 spawn_frames 的最后一帧 set_held_slot 即表示出生包全部送达。
        let mut seen = 0;
        loop {
            let frame = read_raw_frame(&mut read).await;
            let (id, _header_len) = qexed_network::split_packet_id(&frame).unwrap();
            let name = packet_name_of_id(779, Stage::Play, Direction::Clientbound, id)
                .unwrap_or("unknown");
            assert!(!name.starts_with("unknown"), "unexpected clientbound id {id}");
            seen += 1;
            if name == "minecraft:set_held_slot" {
                break;
            }
        }
        assert!(seen >= frames.len());

        // 放置发包（目标此时为空气）-> 立即收到 block_update(stone) + block_changed_ack(21)
        let mut wire = Vec::new();
        encode_packet(&mut wire, &use_item_on_frame(8, target_y - 1, 8, 1, 21));
        write.write_all(&wire).await.unwrap();
        write.flush().await.unwrap();
        let (name, payload) = read_next_non_sound(&mut read).await;
        assert_eq!(name, "minecraft:block_update");
        assert_eq!(
            &payload[..8],
            &pack_block_pos(8, target_y, 8).to_be_bytes()
        );
        let mut cursor = 8;
        let state = qexed_play_world::codec::read_varint(&payload, &mut cursor).unwrap();
        assert_eq!(state as u32, stone);
        let (name, payload) = read_next_non_sound(&mut read).await;
        assert_eq!(name, "minecraft:block_changed_ack");
        assert_eq!(payload, vec![21]);
        assert_eq!(world.get_block(8, target_y, 8), Some(stone));

        // 断开发包 -> 立即收到 block_update(air) + block_changed_ack(22)
        let mut wire = Vec::new();
        encode_packet(&mut wire, &player_action_frame(0, 8, target_y, 8, 22));
        write.write_all(&wire).await.unwrap();
        write.flush().await.unwrap();
        let (name, payload) = read_next_non_sound(&mut read).await;
        assert_eq!(name, "minecraft:block_update");
        assert_eq!(
            &payload[..8],
            &pack_block_pos(8, target_y, 8).to_be_bytes()
        );
        assert_eq!(&payload[8..], &[0]);
        let (name, payload) = read_next_non_sound(&mut read).await;
        assert_eq!(name, "minecraft:block_changed_ack");
        assert_eq!(payload, vec![22]);
        assert_eq!(world.get_block(8, target_y, 8), Some(air));

        drop(write);
        drop(read);
        server.await.unwrap().unwrap();
    });
}

#[test]
fn moving_center_streams_new_chunks_and_unloads_old_ones() {
    let manager = manager_with_vanilla();
    let world = PlayWorld::with_spawn_radius(manager.core(), 0);
    let hooks = PlayWorldHooks::new(world.clone());
    let profile = GameProfile {
        uuid: uuid::Uuid::nil(),
        username: "tester".into(),
        properties: Vec::new(),
    };
    assert!(world
        .spawn_frames()
        .iter()
        .any(|(name, _)| *name == PACKET_LEVEL_CHUNK_WITH_LIGHT));
    assert!(hooks
        .on_tick(779, 1, &profile)
        .iter()
        .all(|(name, _)| *name != PACKET_LEVEL_CHUNK_WITH_LIGHT));
    assert_eq!(world.center(), (0, 0));

    let mut move_frame = Vec::new();
    write_varint(&mut move_frame, SERVERBOUND_MOVE_PLAYER_POS); // 30
    for value in [16.5_f64, 64.0, 8.5] {
        move_frame.extend_from_slice(&value.to_bits().to_be_bytes());
    }
    move_frame.push(1); // onGround
    let mut frame = BytesMut::new();
    frame.extend_from_slice(&move_frame);
    let replies = hooks.on_serverbound_reply(779, &profile, &mut frame);
    assert_eq!(world.center(), (1, 0));
    assert!(replies.iter().any(|(name, _)| *name == "minecraft:forget_level_chunk"));
    assert!(replies.iter().any(|(name, _)| *name == "minecraft:set_chunk_cache_center"));

    // 后台线程异步生成新中心区块；轮询直到 poll_ready 下发。
    let mut received = false;
    for _ in 0..400 {
        if hooks
            .on_tick(779, 2, &profile)
            .iter()
            .any(|(name, _)| *name == PACKET_LEVEL_CHUNK_WITH_LIGHT)
        {
            received = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert!(received, "moving player must stream new chunk (1,0)");
}

fn encode_packet(out: &mut Vec<u8>, body: &BytesMut) {
    qexed_play_world::codec::write_varint(out, body.len() as i32);
    out.extend_from_slice(body);
}

async fn read_raw_frame(socket: &mut tokio::net::tcp::OwnedReadHalf) -> Vec<u8> {
    use tokio::io::AsyncReadExt;
    let mut len = 0usize;
    let mut shift = 0;
    loop {
        let mut b = [0u8; 1];
        tokio::time::timeout(std::time::Duration::from_secs(5), socket.read_exact(&mut b))
            .await
            .expect("timeout reading length prefix")
            .expect("tcp read error");
        len |= ((b[0] & 0x7f) as usize) << shift;
        if b[0] & 0x80 == 0 {
            break;
        }
        shift += 7;
    }
    let mut buf = vec![0u8; len];
    socket.read_exact(&mut buf).await.expect("tcp read body");
    buf
}

/// 读取下一个非音效帧（原版音效由 hooks 层按动作异步追加，不参与方块协议顺序断言）。
async fn read_next_non_sound(socket: &mut tokio::net::tcp::OwnedReadHalf) -> (String, Vec<u8>) {
    loop {
        let (name, payload) = read_named_raw(socket).await;
        if name != "minecraft:sound" {
            return (name, payload);
        }
    }
}

async fn read_named_raw(socket: &mut tokio::net::tcp::OwnedReadHalf) -> (String, Vec<u8>) {
    use qexed_network::{Direction, Stage};
    use qexed_packet_id_table::packet_name_of_id;
    let frame = read_raw_frame(socket).await;
    let (id, header_len) = qexed_network::split_packet_id(&frame).unwrap();
    let name = packet_name_of_id(779, Stage::Play, Direction::Clientbound, id)
        .unwrap_or("unknown")
        .to_string();
    (name, frame[header_len..].to_vec())
}
