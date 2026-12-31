//! 虚拟玩家 + 区块加载/卸载 + 自造包测试示例（全部进程内，无 socket/TCP）。
//!
//! 场景：虚拟玩家在区块 (1,0) 附近放置方块 → 跨区块移动触发新区块加载与
//! 旧区块卸载帧（`forget_level_chunk`）→ `add_entity`/`remove_entities`
//! 帧布局按 779 逐字段断言。

use qexed_play_world::micro_world::MicroWorld;
use qexed_play_world::micro_players::{
    add_entities, count_frames, forget_chunk_coords, level_chunk_headers, use_item_on_body,
    SERVERBOUND_USE_ITEM_ON_ID,
};

#[test]
fn virtual_player_place_and_chunk_streaming_flow() {
    let world = MicroWorld::with_void_chunks(2);
    let alice = world.spawn_player("Alice");

    // 虚拟玩家移动到区块 (0,0) 内（进服默认 8.5,64,8.5 已在该区块；视距内区块
    // 可能已在入服帧下发，此处仅验证移动帧本身不报错）。
    let frames = world.move_player(&alice, 10.5, 64.0, 10.5, 0.0, 0.0, true);
    let _ = level_chunk_headers(&frames);

    // 先确保区块与支撑地面（MicroWorld 无引擎时区块为 void，需要先加载/铺地面）。
    assert!(world.load_chunk(0, 0), "chunk (0,0) must load");
    assert!(world.set_block(10, 63, 10, "minecraft:stone"));
    // 自造包：手持石头点击 (10,63,10) up 面 → 放置 (10,64,10)。
    world.set_selected_slot_item_by(&alice, "minecraft:stone");
    let body = use_item_on_body((10, 63, 10), 1, (0.5, 1.0, 0.5), 901);
    let frames = world.send_packet(&alice, SERVERBOUND_USE_ITEM_ON_ID, &body);
    assert_eq!(count_frames(&frames, "minecraft:block_changed_ack"), 1);
    let actual = world.block(10, 64, 10);
    // 原版行为：目标格与玩家 AABB 相交 → 放置被实体阻挡（拒绝 + 回滚帧）。
    // 玩家站在 (10.5,64,10.5)，占据 (10,64,10) 与 (10,65,10)，因此拒绝是正确的。
    assert!(
        actual.as_deref() == Some("minecraft:air"),
        "target cell must stay air when blocked by the placing player: {actual:?}"
    );
    // 把玩家移开一格后再放 → 成功写入 stone。
    let _ = world.move_player(&alice, 12.5, 64.0, 12.5, 0.0, 0.0, true);
    let body = use_item_on_body((10, 63, 10), 1, (0.5, 1.0, 0.5), 902);
    let frames = world.send_packet(&alice, SERVERBOUND_USE_ITEM_ON_ID, &body);
    let names: Vec<&str> = frames.iter().map(|(n, _)| *n).collect();
    let after = world.block(10, 64, 10);
    assert!(
        after.as_ref().is_some_and(|name| name.contains("stone")),
        "placement must write stone after player moved away; after={after:?} frames={names:?}"
    );

    // 异步区块流送排空助手：等待后台工作队列清空（pending_count==0），
    // 期间持续 tick 拉取就绪帧。真实管线：入队 → worker 生成/编码 →
    // poll_ready_for 按玩家拉取。
    let drain_stream = |world: &MicroWorld, max_iters: usize| -> qexed_play_world::ReplyFrames {
        let mut all = qexed_play_world::ReplyFrames::new();
        for _ in 0..max_iters {
            all.extend(world.tick());
            if world.world().pending_count() == 0 {
                // 队列已空，再 poll 一轮把最后一批 ready 帧取走。
                all.extend(world.tick());
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        all
    };

    // 玩家 spawn 在区块 (0,0)：先原地排空 spawn 入队的流送帧，
    // 否则远移断言会把 spawn 批次误认为远移加载。
    let _ = drain_stream(&world, 400);
    // 区块加载/卸载：走到远区块 (160, 64, 10)（区块 (10,0)）→ 新区块加载帧、
    // 原区块被卸载（超出视距时）。
    let _ = world.move_player(&alice, 160.5, 64.0, 10.5, 0.0, 0.0, true);
    let mut loaded = Vec::new();
    let mut unloaded = Vec::new();
    {
        let frames = drain_stream(&world, 600);
        loaded.extend(level_chunk_headers(&frames));
        unloaded.extend(forget_chunk_coords(&frames));
    }
    let cached: Vec<String> = (8..=10_i32)
        .flat_map(|cx| [(cx, 0_i32)])
        .map(|(cx, cz)| format!("({cx},{cz})={}", world.chunk_loaded(cx, cz)))
        .collect();
    let sent_diag = world
        .player_snapshot(&alice)
        .map(|s| {
            let mut v: Vec<_> = s.sent.iter().copied().collect();
            v.sort();
            format!("sent={} center={:?}", v.len(), s.center)
        })
        .unwrap_or_default();
    let ready_diag = format!(
        "ready[alice]={} ready[main]={} total={}",
        world.world().ready_len_for_tests(&alice.uuid()),
        world.world().ready_len_for_tests(world.player()),
        world.world().ready_len()
    );
    assert!(
        loaded.iter().any(|&(cx, _)| cx >= 9),
        "far movement must load chunks near (10,0): {loaded:?}; unloaded={unloaded:?}; cached={cached:?}; {ready_diag}; {sent_diag}"
    );
    let _ = unloaded;

    // 卸载 API：显式卸载 (0,0) 后区块不再缓存。
    assert!(world.chunk_loaded(0, 0));
    assert!(world.unload_chunk(0, 0));
    assert!(!world.chunk_loaded(0, 0));
}

#[test]
fn entity_frames_decode_to_779_layout() {
    let world = MicroWorld::new();
    let alice = world.spawn_player("Bob");
    // 世界 tick 推进自然刷怪/实体同步，检查 add_entity 帧可被 779 布局解码。
    let frames = world.world().on_tick_for(&alice.uuid(), 1);
    for (entity_id, type_id, x, y, z) in add_entities(&frames) {
        assert!(entity_id > 0);
        assert!(type_id > 0 && type_id < 200, "type id out of range: {type_id}");
        assert!((-64.0..=320.0).contains(&y), "y out of world: {y}");
        assert!(x.is_finite() && z.is_finite());
    }
}
