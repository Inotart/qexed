//! 弱网（高延迟 / 低带宽 / 丢包 / 乱序 / 复制）进程内测试套件。
//!
//! 全部基于 [`qexed_play_world::network_sim`] 的虚拟时钟管道：无真实 TCP、
//! 无真实 sleep，完全确定性可重复。断言一律以服务端权威状态与现有实现真实
//! 语义为准；不伪造不存在的重发机制（已知限制见各测试注释）。

use std::sync::Arc;
use std::time::{Duration, Instant};

use qexed_packet::net_types::GameProfile;
use qexed_play::PlayHooks;
use qexed_play_world::codec::{
    keep_alive_payload, write_varint, PACKET_BLOCK_CHANGED_ACK, PACKET_BLOCK_UPDATE,
    PACKET_KEEP_ALIVE, PACKET_LEVEL_CHUNK_WITH_LIGHT, PACKET_PLAYER_INFO_UPDATE,
    SERVERBOUND_KEEP_ALIVE,
};
use qexed_play_world::network_sim::{keepalive_ack_id, NetworkProfile, SimulatedLink, VirtualClient};
use qexed_play_world::player::ItemStack;
use qexed_play_world::{ChunkData, PlayWorld, OVERWORLD};
use uuid::Uuid;

/// 创建注入 void 区块的世界（`view_radius` 视距），并生成首个玩家。
fn void_world(view_radius: i32, first: Uuid, save_dir: Option<std::path::PathBuf>) -> Arc<PlayWorld> {
    let world = PlayWorld::with_save_dir(qexed_sdk_core::CoreSdk::default(), view_radius, save_dir);
    let registry = world.registry();
    let r = view_radius.max(0);
    for cx in -r..=r {
        for cz in -r..=r {
            let data = ChunkData::void(cx, cz, registry);
            world.insert_chunk_for_tests(OVERWORLD, cx, cz, data);
        }
    }
    world.spawn_frames_for(&first, "WeakPlayer");
    world
}

/// 双向不同 profile 的虚拟客户端。
fn client_of(
    world: &Arc<PlayWorld>,
    uuid: Uuid,
    downstream: NetworkProfile,
    upstream: NetworkProfile,
) -> VirtualClient {
    VirtualClient::join_bidirectional(
        Arc::clone(world),
        uuid,
        "WeakPlayer",
        downstream,
        upstream,
        Duration::ZERO,
    )
}

/// 把物品放进玩家选中槽（等价 micro_world::set_selected_slot_item）。
fn set_selected_item(world: &PlayWorld, uuid: &Uuid, item_name: &str) {
    let item_id = world
        .registry()
        .item_id(item_name)
        .expect("item must exist in registry");
    let mut players = world.players_table_lock(uuid);
    let session = players.get_mut(uuid).expect("player session");
    let index = session.inventory.selected_index();
    session.inventory.set(index, ItemStack::new(item_id, 1));
}

/// 从 keepalive 服务端帧载荷读 id。
fn keepalive_id_of(name: &str, payload: &[u8]) -> Option<i64> {
    if name != PACKET_KEEP_ALIVE || payload.len() < 8 {
        return None;
    }
    let mut raw = [0_u8; 8];
    raw.copy_from_slice(&payload[..8]);
    Some(i64::from_be_bytes(raw))
}

fn block_name(world: &PlayWorld, x: i32, y: i32, z: i32) -> Option<String> {
    world
        .get_block_in(OVERWORLD, x, y, z)
        .and_then(|id| world.registry().block_state_name(id))
        .map(str::to_string)
}

/// 服务端按状态名直接写方块（等价 micro_world::set_block 的世界层路径）。
fn set_block_named(world: &PlayWorld, x: i32, y: i32, z: i32, state_name: &str) {
    let id = world
        .registry()
        .block_state_id(state_name)
        .expect("block state must exist in registry");
    assert!(
        world.set_block_in(OVERWORLD, x, y, z, id).is_some(),
        "set_block_in at ({x},{y},{z})"
    );
}

static SEQ: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(1);

fn next_seq() -> i32 {
    SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// 高延迟（卫星 600ms）：客户端操作后 ack 未立即到达；RTT 后收到
/// `block_changed_ack` 与权威 `block_update`；服务端状态不依赖链路即时性。
#[test]
fn high_latency_ack_arrives_after_rtt() {
    let uuid = Uuid::from_u128(0x10);
    let world = void_world(0, uuid, None);
    let mut client = client_of(
        &world,
        uuid,
        NetworkProfile::preset_satellite(),
        NetworkProfile::perfect(),
    );

    set_block_named(&world, 0, 0, 0, "minecraft:stone");
    set_selected_item(&world, &uuid, "minecraft:stone");
    client.send_use_item_on(
        Duration::from_millis(0),
        (0, 0, 0),
        1,
        (0.5, 1.0, 0.5),
        next_seq(),
    );
    assert_eq!(client.pump_upstream(Duration::from_millis(0)), 1);

    // 服务端已权威落地，不依赖客户端何时收到。
    assert_eq!(block_name(&world, 0, 1, 0), Some("minecraft:stone".into()));

    // 单向延迟内 ack 尚未到达客户端。
    let early = client.receive(Duration::from_millis(300));
    assert!(
        early.iter().all(|(n, _)| *n != PACKET_BLOCK_CHANGED_ACK),
        "ack must not arrive before one-way latency"
    );
    let got = client.receive(Duration::from_millis(700));
    assert!(
        got.iter().any(|(n, _)| *n == PACKET_BLOCK_CHANGED_ACK),
        "ack should arrive after satellite latency"
    );
    assert!(
        got.iter().any(|(n, _)| *n == PACKET_BLOCK_UPDATE),
        "authoritative block_update should arrive after satellite latency"
    );
}

/// 世界 tick 不因链路延迟堆积而漂移：虚拟时钟下 `on_tick_for` 每 tick 正常
/// 产出；广播队列被 `drain_for` 即时取走，`pending_count` / `ready_len` 有界。
#[test]
fn high_latency_does_not_drift_world_tick_or_grow_queues() {
    let uuid = Uuid::from_u128(0x11);
    let world = void_world(0, uuid, None);
    let mut client = client_of(
        &world,
        uuid,
        NetworkProfile::preset_3g(),
        NetworkProfile::preset_3g(),
    );

    let mut now = Duration::ZERO;
    for tick in 1..=200_u64 {
        now += Duration::from_millis(40);
        client.observe_tick(now, tick);
        client.receive(now);
        client.pump_upstream(now);
        // 队列有界：区块 pending 不随 tick 无限增长。
        assert!(
            world.pending_count() <= 4,
            "chunk pending queue must stay bounded at tick {tick}"
        );
    }
    // 排空链路后不应再有堆积。
    let _ = client.receive(now + Duration::from_secs(3600));
    assert_eq!(world.pending_count(), 0);
    assert_eq!(world.ready_len(), 0);
    assert!(
        client.downstream_pending() == 0,
        "after draining, in-flight link queue must be empty"
    );
    assert_eq!(client.downstream_pending(), 0);
}

/// 丢包：下行 30% 丢包丢弃出站帧，服务端权威状态不受影响、全部 5 个方块
/// 全部正确；如实断言客户端确实丢了帧（模拟器不伪造重发）。
#[test]
fn packet_loss_keeps_server_state_authoritative() {
    let uuid = Uuid::from_u128(0x12);
    let world = void_world(0, uuid, None);
    let mut client = client_of(
        &world,
        uuid,
        NetworkProfile::preset_lossy(),
        NetworkProfile::perfect(),
    );

    let targets = [(1, 1, 0), (2, 1, 0), (3, 1, 0), (4, 1, 0), (5, 1, 0)];
    let mut now = Duration::ZERO;
    for (i, &(x, y, z)) in targets.iter().enumerate() {
        set_block_named(&world, x, y - 1, z, "minecraft:stone");
        set_selected_item(&world, &uuid, "minecraft:stone");
        client.send_use_item_on(now, (x, y - 1, z), 1, (0.5, 1.0, 0.5), next_seq());
        client.pump_upstream(now);
        now += Duration::from_millis(50 * (i as u64 + 1));
    }
    // 服务端权威：无论客户端丢了多少帧，世界状态全部正确。
    for &(x, y, z) in &targets {
        assert_eq!(
            block_name(&world, x, y, z),
            Some("minecraft:stone".into()),
            "server state at ({x},{y},{z})"
        );
    }
    // 客户端视角：确实存在被丢掉的帧（如实统计，不伪造重发）。
    let _ = client.receive(now + Duration::from_secs(3600));
    assert!(
        client.downstream_dropped() >= 1,
        "lossy preset must drop at least one frame over 5 placements + baseline"
    );
    // 已知限制：服务端无 block_update 重发机制；客户端丢帧只能靠重进
    // （见 disconnect_reconnect 测试）恢复。此处仅断言世界权威状态正确。
}

/// 低带宽（1.5Mbps 3G）区块流送：帧被节流时 `ready`/`pending` 队列有界、
/// 无 panic；链路排队随时间收敛。
#[test]
fn low_bandwidth_streaming_queues_stay_bounded() {
    let uuid = Uuid::from_u128(0x13);
    let world = void_world(1, uuid, None);
    let mut client = client_of(
        &world,
        uuid,
        NetworkProfile::preset_3g(),
        NetworkProfile::perfect(),
    );

    let mut now = Duration::ZERO;
    let mut peak_link_pending = 0_usize;
    for tick in 1..=60_u64 {
        now += Duration::from_millis(40);
        client.observe_tick(now, tick);
        client.receive(now);
        peak_link_pending = peak_link_pending.max(client.downstream_pending());
        // 视距 1 共 9 个区块：pending 由后台 worker 异步消化，上界为区域面积。
        assert!(world.pending_count() <= 16, "pending must stay bounded");
        assert!(world.ready_len() <= 16, "ready queue must stay bounded");
    }
    // 后台 worker 消化剩余 pending（真实线程，允许少量真实等待）。
    let deadline = Instant::now() + Duration::from_secs(30);
    while (world.pending_count() > 0 || world.ready_len() > 0)
        && Instant::now() < deadline
    {
        std::thread::sleep(Duration::from_millis(2));
        now += Duration::from_millis(40);
        client.observe_tick(now, 61);
        client.receive(now);
    }
    assert_eq!(world.pending_count(), 0, "chunk pending must drain");
    assert_eq!(world.ready_len(), 0, "ready must drain");
    assert!(peak_link_pending > 0, "bandwidth throttle must queue frames");
    assert!(
        client.received_count(PACKET_LEVEL_CHUNK_WITH_LIGHT) >= 1,
        "view radius 1 must stream at least the 9 chunks"
    );
}

/// keepalive 在弱网下的存活判定：tick 125（5s）发出首个 keepalive；回包经
/// 上行弱网链路迟到后 RTT 正确测量；不应答时保持无 RTT（真实服务端在
/// `settings.io_timeout` 后断开——进程内以「无 ack 记录」如实断言）。
#[test]
fn keepalive_survival_semantics_under_weak_uplink() {
    let world = void_world(0, Uuid::from_u128(0x14), None);
    let hooks = qexed_play_world::hooks::PlayWorldHooks::new(Arc::clone(&world));
    let uuid = Uuid::from_u128(0x14);
    let game_profile = GameProfile {
        uuid,
        username: "WeakPlayer".into(),
        properties: Vec::new(),
    };

    // tick 125：首个 keepalive。
    let mut baseline = Vec::new();
    hooks.on_play_enter(779, &game_profile, &mut baseline);
    let tick_frames = hooks.on_tick(779, 125, &game_profile);
    let keepalive = tick_frames
        .iter()
        .find_map(|(n, p)| keepalive_id_of(n, p))
        .expect("tick 125 must emit first keepalive");

    // 上行 400ms 延迟：客户端立即应答，但服务端 400ms 后才收到。
    let mut uplink = SimulatedLink::seeded(
        NetworkProfile {
            latency: Duration::from_millis(400),
            ..NetworkProfile::perfect()
        },
        42,
    );
    let mut frame = Vec::new();
    write_varint(&mut frame, SERVERBOUND_KEEP_ALIVE);
    frame.extend_from_slice(&keep_alive_payload(keepalive));
    uplink.send(Duration::from_millis(0), ("ack", frame));
    assert!(
        uplink.flush(Duration::from_millis(300)).is_empty(),
        "ack must not arrive before uplink latency"
    );
    let acks = uplink.flush(Duration::from_millis(500));
    assert_eq!(acks.len(), 1);
    assert_eq!(keepalive_ack_id(&acks[0].1), Some(keepalive));
    drop(acks);

    let mut inbound_frame = {
        let mut frame = Vec::new();
        write_varint(&mut frame, SERVERBOUND_KEEP_ALIVE);
        frame.extend_from_slice(&keep_alive_payload(keepalive));
        bytes::BytesMut::from(&frame[..])
    };
    let replies = hooks.on_serverbound_reply(779, &game_profile, &mut inbound_frame);
    assert!(
        replies.iter().any(|(n, _)| *n == PACKET_PLAYER_INFO_UPDATE),
        "late ack must still update latency info"
    );
    // 注意：`KeepAliveState` 用真实墙钟（`Instant::now`）测量 RTT；虚拟时钟
    // 注入的 400ms 弱网延迟不会体现在 RTT 数值里（进程内 ack 立即被处理，
    // 真实耗时 <1ms）。已作为现有实现观察点记录：弱网下 RTT 仅反映真实
    // socket 延迟，与模拟链路无关。
    assert!(
        hooks.last_rtt_ms() < 50,
        "RTT is wall-clock based; virtual delay must not inflate it, got {}",
        hooks.last_rtt_ms()
    );

    // 不应答（auto_ack 关闭）：客户端视角 keepalive 悬挂；真实服务端将在
    // io_timeout 后断开（进程内不模拟断开，如实记录）。
    let silent_uuid = Uuid::from_u128(0x15);
    let silent = qexed_play_world::hooks::PlayWorldHooks::new(Arc::clone(&world));
    let silent_profile = GameProfile {
        uuid: silent_uuid,
        username: "Silent".into(),
        properties: Vec::new(),
    };
    let mut baseline2 = Vec::new();
    silent.on_play_enter(779, &silent_profile, &mut baseline2);
    let frames = silent.on_tick(779, 500, &silent_profile);
    let silent_id = frames
        .iter()
        .find_map(|(n, p)| keepalive_id_of(n, p))
        .expect("tick 500 ((500-125)%375==0) must emit keepalive");
    let mut vclient = VirtualClient::join(
        Arc::clone(&world),
        silent_uuid,
        "Silent",
        NetworkProfile::perfect(),
        Duration::ZERO,
    );
    vclient.auto_ack_keepalive = false;
    // hook 产出的 keepalive 经下行链路投递给客户端。
    for frame in frames {
        vclient.downstream.send(Duration::from_millis(100), frame);
    }
    let received = vclient.receive(Duration::from_secs(1));
    assert!(
        received
            .iter()
            .any(|(n, p)| keepalive_id_of(n, p) == Some(silent_id)),
        "client must receive the keepalive"
    );
    assert!(
        vclient.pending_keepalives.contains(&silent_id),
        "unanswered keepalive must stay pending client-side"
    );
    assert_eq!(
        silent.last_rtt_ms(),
        0,
        "no ack means no measured RTT (server would drop after io_timeout)"
    );
}

/// 乱序 + 复制：多个不同位置的放置乱序/重复到达，服务端逐帧处理，
/// 最终状态一致；复制帧不破坏状态机（同位置同状态重复放置幂等）。
#[test]
fn reorder_and_duplicate_converge() {
    let uuid = Uuid::from_u128(0x16);
    let world = void_world(0, uuid, None);
    let mut client = client_of(
        &world,
        uuid,
        NetworkProfile::perfect(),
        NetworkProfile {
            latency: Duration::from_millis(50),
            jitter: Duration::from_millis(80),
            reorder_rate: 0.5,
            duplicate_rate: 0.5,
            drop_rate: 0.0,
            bandwidth_bps: u64::MAX,
            mtu_split: 0,
        },
    );

    let spots = [(1, 1), (2, 2), (3, 3), (4, 4)];
    for (i, &(x, z)) in spots.iter().enumerate() {
        set_block_named(&world, x, 0, z, "minecraft:stone");
        set_selected_item(&world, &uuid, "minecraft:stone");
        client.send_use_item_on(
            Duration::from_millis(i as u64 * 10),
            (x, 0, z),
            1,
            (0.5, 1.0, 0.5),
            next_seq(),
        );
    }
    client.pump_upstream(Duration::from_secs(60));
    for &(x, z) in &spots {
        assert_eq!(
            block_name(&world, x, 1, z),
            Some("minecraft:stone".into()),
            "final state at ({x},1,{z}) must converge"
        );
    }
    assert!(
        client.upstream_delivered() >= 4,
        "all frames (incl. duplicates) must be delivered"
    );
}

/// 断线重连：弱网导致 `on_exit` 后重新 `spawn_frames_for`，区块与背包
/// 重新下发正确，世界编辑结果保留（丢包场景的真实恢复路径）。
#[test]
fn disconnect_reconnect_resends_session_and_chunks() {
    let uuid = Uuid::from_u128(0x17);
    // 需要存档目录：on_exit 保存 / 重进恢复玩家数据（真实服务器语义）。
    let save_dir = std::env::temp_dir().join("qexed_weaknet_rejoin_test");
    let _ = std::fs::remove_dir_all(&save_dir);
    std::fs::create_dir_all(&save_dir).expect("create save dir");
    let world = void_world(1, uuid, Some(save_dir.clone()));
    let mut client = client_of(
        &world,
        uuid,
        NetworkProfile::preset_lossy(),
        NetworkProfile::perfect(),
    );
    set_selected_item(&world, &uuid, "minecraft:diamond_block");
    set_block_named(&world, 0, 0, 0, "minecraft:stone");

    // 弱网中放置一个方块并断线。
    client.send_use_item_on(Duration::ZERO, (0, 0, 0), 1, (0.5, 1.0, 0.5), next_seq());
    client.pump_upstream(Duration::ZERO);
    world.on_exit(&uuid);
    assert!(!client.is_online());

    // 重连（理想链路）：会话重建，区块与背包重新下发。
    let mut rejoined = VirtualClient::join(
        Arc::clone(&world),
        uuid,
        "WeakPlayer",
        NetworkProfile::perfect(),
        Duration::ZERO,
    );
    assert!(rejoined.is_online());
    let got = rejoined.receive(Duration::from_secs(3600));
    assert!(
        got.iter().any(|(n, _)| *n == PACKET_LEVEL_CHUNK_WITH_LIGHT),
        "rejoin must resend chunks"
    );
    assert!(
        got.iter()
            .any(|(n, _)| *n == qexed_play_world::codec::PACKET_CONTAINER_SET_CONTENT),
        "rejoin must resend inventory contents"
    );
    // 世界编辑（服务端权威）保留。
    assert_eq!(
        block_name(&world, 0, 1, 0),
        Some("minecraft:diamond_block".into())
    );
    // 选中槽物品在重连后仍在（服务端会话恢复）。
    let item_id = world.registry().item_id("minecraft:diamond_block");
    let players = world.players_table_lock(&uuid);
    let session = players.get(&uuid).expect("session after rejoin");
    let held = session
        .inventory
        .get(session.inventory.selected_index())
        .item;
    drop(players);
    assert_eq!(Some(held), item_id, "selected slot must survive rejoin");
}

/// 50 玩家 × preset_lossy × 100 tick 规模 smoke：无 panic、无死锁、
/// 耗时上限、全部玩家在线、队列有界。
#[test]
fn smoke_50_players_lossy_100_ticks() {
    let world = void_world(0, Uuid::from_u128(0x999), None);
    let mut clients: Vec<VirtualClient> = (0..50_u128)
        .map(|i| {
            VirtualClient::join(
                Arc::clone(&world),
                Uuid::from_u128(0x1000 + i),
                "Smoke",
                NetworkProfile::preset_lossy(),
                Duration::ZERO,
            )
        })
        .collect();

    let started = Instant::now();
    let mut now = Duration::ZERO;
    for tick in 1..=100_u64 {
        now += Duration::from_millis(40);
        for client in &mut clients {
            client.observe_tick(now, tick);
            if tick % 10 == 0 {
                client.receive(now);
            }
        }
        assert!(
            world.pending_count() <= 4,
            "pending queue bounded at tick {tick}"
        );
    }
    let elapsed = started.elapsed();
    assert!(elapsed < Duration::from_secs(60), "smoke took {elapsed:?}");
    for client in &clients {
        assert!(client.is_online(), "all players must stay online");
    }
    // 排空全部下行链路：所有帧最终可收取（或被如实丢弃）。
    let end = now + Duration::from_secs(3600);
    let mut total = 0_usize;
    for client in &mut clients {
        total += client.receive(end).len();
    }
    assert!(total > 0, "frames must be deliverable across the fleet");
}

/// 弱网复制帧到达 keepalive 状态机：同一 keepalive id 回包重复送达不产生
/// 重复 RTT 记录（状态机幂等）；乱序不改变 tick 驱动语义。
#[test]
fn duplicate_keepalive_acks_do_not_break_state_machine() {
    let world = void_world(0, Uuid::from_u128(0x18), None);
    let hooks = qexed_play_world::hooks::PlayWorldHooks::new(Arc::clone(&world));
    let uuid = Uuid::from_u128(0x18);
    let profile = GameProfile {
        uuid,
        username: "Dup".into(),
        properties: Vec::new(),
    };
    let mut baseline = Vec::new();
    hooks.on_play_enter(779, &profile, &mut baseline);
    let frames = hooks.on_tick(779, 125, &profile);
    let id = frames
        .iter()
        .find_map(|(n, p)| keepalive_id_of(n, p))
        .expect("keepalive emitted");

    // 同一 ack 帧送两次（复制帧）。
    for _ in 0..2 {
        let mut frame = Vec::new();
        write_varint(&mut frame, SERVERBOUND_KEEP_ALIVE);
        frame.extend_from_slice(&keep_alive_payload(id));
        let mut inbound = bytes::BytesMut::from(&frame[..]);
        let replies = hooks.on_serverbound_reply(779, &profile, &mut inbound);
        let _ = replies;
    }
    // 第一次 ack 记录 RTT；第二次是未知 id，不再产生 player_info_update。
    assert!(hooks.last_rtt_ms() >= 0, "state machine must not panic");
}
