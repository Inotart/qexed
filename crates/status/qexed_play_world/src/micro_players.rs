//! 微型世界测试工具的扩展：虚拟玩家、任意入站包注入、区块加载/卸载控制
//! 与帧断言助手（无 socket.io/TCP，全部进程内直调 `PlayWorld` 公开 API）。
//!
//! 测试要求映射：
//! 1. 网络包正确性校验：`frames` 模块把出站帧按 779 协议逐字段解码后断言
//!    （不需要走真实 socket 编解码，但字段布局与官方 codec 一致）；
//! 2. 自己造包：[`MicroWorld::send_packet`] 把任意 `VarInt(id) + payload`
//!    帧直接送入 `handle_inbound_for`；
//! 3. 无 socket/TCP：所有交互均为进程内函数调用；
//! 4. 区块加载/卸载：[`MicroWorld::load_chunk`] / [`MicroWorld::unload_chunk`]
//!    / [`MicroWorld::chunk_loaded`] / [`MicroWorld::prune_chunks`]；
//! 5. 虚拟玩家：[`MicroWorld::spawn_player`] / [`VirtualPlayer`]（移动/朝向/
//!    游戏模式/背包/退出），替代真玩家驱动世界 tick 与交互。

use uuid::Uuid;

use super::micro_world::MicroWorld;
use crate::codec::{forget_level_chunk_payload, pack_block_pos, write_varint, SERVERBOUND_MOVE_PLAYER_POS_ROT};
use crate::micro_plugins::MicroTestPlugin;
use crate::{ChunkData, OVERWORLD};

/// 区块卸载前后严格对比报告（见 [`MicroWorld::unload_chunk_roundtrip`]）。
#[derive(Debug)]
pub struct ChunkUnloadReport {
    pub before: Option<crate::world::snapshot_support::StrictChunkSnapshot>,
    pub unloaded: bool,
    pub forget_frames: crate::ReplyFrames,
    pub after_unload: Option<crate::world::snapshot_support::StrictChunkSnapshot>,
    pub reloaded: bool,
    pub after_reload: Option<crate::world::snapshot_support::StrictChunkSnapshot>,
}

impl ChunkUnloadReport {
    /// 全量方块状态（含空气与 ID）卸载→重载后是否一致（A1）。
    pub fn states_preserved(&self) -> bool {
        match (&self.before, &self.after_reload) {
            (Some(a), Some(b)) => a.states_equal(b),
            _ => false,
        }
    }

    /// BE 存在性、类型与完整 NBT 是否一致（A2/A3）。
    pub fn block_entities_preserved(&self) -> bool {
        match (&self.before, &self.after_reload) {
            (Some(a), Some(b)) => {
                a.block_entity_positions() == b.block_entity_positions()
                    && a.block_entity_types() == b.block_entity_types()
                    && a.block_entities_equal(b)
            }
            _ => false,
        }
    }

    /// 严格全量一致：状态 + BE 存在性 + BE 类型 + BE NBT（D3 共用对比函数）。
    pub fn preserved(&self) -> bool {
        match (&self.before, &self.after_reload) {
            (Some(a), Some(b)) => a.strict_equal(b),
            _ => false,
        }
    }

    /// 卸载帧中是否包含给定区块的 `forget_level_chunk`。
    pub fn forgot(&self, cx: i32, cz: i32) -> bool {
        forget_chunk_coords(&self.forget_frames).contains(&(cx, cz))
    }
}

/// 虚拟玩家句柄：代替真玩家驱动服务端逻辑。
#[derive(Clone, Copy)]
pub struct VirtualPlayer {
    pub(crate) uuid: Uuid,
}

impl VirtualPlayer {
    pub fn uuid(&self) -> Uuid {
        self.uuid
    }
}

impl MicroWorld {
    /// 创建一个虚拟玩家并注入入服帧（join 同步、区块流送、背包空）。
    /// 返回可驱动移动/交互的 [`VirtualPlayer`] 句柄。
    pub fn spawn_player(&self, name: &str) -> VirtualPlayer {
        let uuid = Uuid::new_v4();
        self.world.spawn_frames_for(&uuid, name);
        VirtualPlayer { uuid }
    }

    /// 直接把任意入站帧 `VarInt(id) + payload` 送入服务端处理
    /// （测试自己造包；无需真实网络）。
    pub fn send_packet(&self, player: &VirtualPlayer, id: i32, payload: &[u8]) -> crate::ReplyFrames {
        let mut frame = Vec::with_capacity(payload.len() + 5);
        write_varint(&mut frame, id);
        frame.extend_from_slice(payload);
        self.world
            .handle_inbound_for(&player.uuid, &bytes_to_mut(frame))
    }

    /// 发送移动包（pos+rot，flags=on_ground）。
    pub fn move_player(&self, player: &VirtualPlayer, x: f64, y: f64, z: f64, yaw: f32, pitch: f32, on_ground: bool) -> crate::ReplyFrames {
        let mut body = Vec::with_capacity(41);
        body.extend_from_slice(&x.to_bits().to_be_bytes());
        body.extend_from_slice(&y.to_bits().to_be_bytes());
        body.extend_from_slice(&z.to_bits().to_be_bytes());
        body.extend_from_slice(&yaw.to_bits().to_be_bytes());
        body.extend_from_slice(&pitch.to_bits().to_be_bytes());
        body.push(u8::from(on_ground));
        self.send_packet(player, SERVERBOUND_MOVE_PLAYER_POS_ROT, &body)
    }

    /// 给虚拟玩家选中槽放入指定物品（按物品名解析；用于自造放置包前的准备）。
    pub fn set_selected_slot_item_by(&self, player: &VirtualPlayer, item_name: &str) {
        let item_id = self
            .world
            .registry()
            .item_id(item_name)
            .unwrap_or_else(|| panic!("[micro_players] unknown item {item_name}"));
        let mut players = self.world.players_table_lock(&player.uuid);
        if let Some(session) = players.get_mut(&player.uuid) {
            let index = session.inventory.selected_index();
            session
                .inventory
                .set(index, crate::player::ItemStack::new(item_id, 1));
        }
    }

    /// 虚拟玩家手持指定物品对目标格右键（用于多玩家实体/交互用例）。
    pub fn use_item_on_with_for(
        &self,
        player: &VirtualPlayer,
        clicked: (i32, i32, i32),
        face: u8,
        hit: (f32, f32, f32),
        item_name: &str,
        sequence: i32,
    ) -> crate::ReplyFrames {
        self.set_selected_slot_item_by(player, item_name);
        self.send_packet(
            player,
            crate::codec::SERVERBOUND_USE_ITEM_ON,
            &use_item_on_body(clicked, face, hit, sequence),
        )
    }

    /// 设置虚拟玩家朝向（决定朝向类方块的放置面，如门/楼梯/中继器）。
    pub fn set_player_facing_for(&self, player: &VirtualPlayer, yaw: f32, pitch: f32) {
        let mut players = self.world.players_table_lock(&player.uuid);
        if let Some(session) = players.get_mut(&player.uuid) {
            session.yaw = yaw;
            session.pitch = pitch;
        }
    }

    /// 设置虚拟玩家坐标（用于放置距离/视线/碰撞相关用例）。
    pub fn set_player_position_for(&self, player: &VirtualPlayer, pos: (f64, f64, f64)) {
        let mut players = self.world.players_table_lock(&player.uuid);
        if let Some(session) = players.get_mut(&player.uuid) {
            session.position = pos;
        }
    }

    /// 以指定虚拟玩家身份放置方块，可同时指定玩家朝向（放置面）。
    /// 走真实 `SERVERBOUND_USE_ITEM_ON` 包路径，受该玩家背包/位置/朝向/权限约束。
    pub fn place_as(
        &self,
        player: &VirtualPlayer,
        clicked: (i32, i32, i32),
        face: u8,
        hit: (f32, f32, f32),
        item_name: &str,
        facing: Option<(f32, f32)>,
    ) -> crate::ReplyFrames {
        if let Some((yaw, pitch)) = facing {
            self.set_player_facing_for(player, yaw, pitch);
        }
        let sequence = crate::micro_world::NEXT_SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.use_item_on_with_for(player, clicked, face, hit, item_name, sequence)
    }

    /// 读取虚拟玩家的会话快照（位置/朝向/维度/游戏模式/背包）。
    pub fn player_snapshot(&self, player: &VirtualPlayer) -> Option<crate::PlayerSession> {
        self.world.session_snapshot(&player.uuid)
    }

    /// 虚拟玩家退出（保存玩家数据并清理会话/广播队列）。
    pub fn despawn_player(&self, player: &VirtualPlayer) {
        self.world.on_exit(&player.uuid);
    }

    /// 显式加载区块：优先真实区块引擎/存档；无引擎（`CoreSdk::default()` 测试态）
    /// 时回退插入纯空气 void 区块，保证测试世界永远可用。
    /// 重载后为区块内红石/流体方块重新入队（上限 64），保证待更新方块后续继续推进。
    pub fn load_chunk(&self, cx: i32, cz: i32) -> bool {
        let loaded = self.ensure_chunk(cx, cz);
        if loaded {
            self.world.requeue_updates_after_chunk_load(OVERWORLD, cx, cz);
        }
        loaded
    }

    /// 用指定的区块 NBT 原样插入一个区块（自定义地形测试）。
    pub fn insert_chunk_data(&self, cx: i32, cz: i32, data: ChunkData) {
        self.world.insert_chunk_for_tests(OVERWORLD, cx, cz, data);
    }

    /// 卸载区块：同步落盘（如启用存档）并从内存缓存移除，返回是否实际移除。
    /// `qexed.test.chunk_streaming` 插件启用时，同步从主玩家 `sent` 移除并生成
    /// `forget_level_chunk` 出站帧（用于断言卸载前后世界与客户端视图）。
    pub fn unload_chunk(&self, cx: i32, cz: i32) -> bool {
        self.unload_chunk_with_frames(cx, cz).0
    }

    /// 卸载区块并回传客户端视角的卸载帧。
    pub fn unload_chunk_with_frames(&self, cx: i32, cz: i32) -> (bool, crate::ReplyFrames) {
        let existed = self.world.unload_chunk_for_tests(OVERWORLD, cx, cz);
        let mut frames = crate::ReplyFrames::new();
        if self.plugins.is_enabled(MicroTestPlugin::ChunkStreaming)
            && let Some(uuid) = self.player
        {
            let removed_from_sent = {
                let mut players = self.world.players_table_lock(&uuid);
                players
                    .get_mut(&uuid)
                    .is_some_and(|session| session.sent.remove(&(cx, cz)))
            };
            if removed_from_sent {
                frames.push((
                    crate::codec::PACKET_FORGET_LEVEL_CHUNK,
                    forget_level_chunk_payload(cx, cz),
                ));
            }
        }
        (existed, frames)
    }

    /// 全量严格区块快照：逐坐标 `block_state_id`（含空气，FNV-1a 哈希）+ 区块内全部
    /// BlockEntity 的存在性、`id` 类型与完整 NBT。区块未加载返回 `None`（A1/A2/A3）。
    pub fn chunk_state_snapshot(
        &self,
        cx: i32,
        cz: i32,
    ) -> Option<crate::world::snapshot_support::StrictChunkSnapshot> {
        self.world.strict_chunk_snapshot_for_tests(OVERWORLD, cx, cz)
    }

    /// 卸载前后世界观察报告：使用同一套严格快照对比函数（D3）。
    ///
    /// 有存档（`with_plugins_and_save_dir(..., Some(dir))`）时，卸载会先落盘，
    /// 重载可恢复编辑；纯内存 + void 源时，重载按 void 区块重建，编辑不保留。
    pub fn unload_chunk_roundtrip(&self, cx: i32, cz: i32) -> ChunkUnloadReport {
        let before = self.chunk_state_snapshot(cx, cz);
        let (unloaded, forget_frames) = self.unload_chunk_with_frames(cx, cz);
        let after_unload = self.chunk_state_snapshot(cx, cz);
        let reloaded = self.load_chunk(cx, cz);
        let after_reload = self.chunk_state_snapshot(cx, cz);
        ChunkUnloadReport {
            before,
            unloaded,
            forget_frames,
            after_unload,
            reloaded,
            after_reload,
        }
    }

    /// B1：推进 `n` tick 后返回累积帧（不绑定实时 20 TPS）。
    pub fn tick_for(&self, n: u32) -> crate::ReplyFrames {
        self.tick_for_with(n, |_, _| {})
    }

    /// B1：推进 `n` tick，每 tick 调用断言钩子 `(第几 tick, 本 tick 帧)`（0 起）。
    pub fn tick_for_with(
        &self,
        n: u32,
        mut on_tick: impl FnMut(u32, &crate::ReplyFrames),
    ) -> crate::ReplyFrames {
        let mut all = crate::ReplyFrames::new();
        for index in 0..n {
            let frames = self.tick();
            on_tick(index, &frames);
            all.extend(frames);
        }
        all
    }

    /// B2：当前中继器计划刻队列（含剩余 tick 数）。
    pub fn scheduled_ticks(&self) -> Vec<crate::world::snapshot_support::ScheduledTickInfo> {
        self.world.scheduled_ticks_for_tests()
    }

    /// B2：当前流体待处理队列。
    pub fn fluid_queue(&self) -> Vec<(String, i32, i32, i32)> {
        self.world.fluid_queue_for_tests()
    }

    /// B2：按钮自动释放计划刻。
    pub fn button_releases(&self) -> Vec<(u64, String, i32, i32, i32)> {
        self.world.button_releases_for_tests()
    }

    /// B3：当前方块事件队列（红石 PP/NC 级联位置）。
    pub fn block_events(&self) -> Vec<(String, i32, i32, i32)> {
        self.world.block_event_queue_for_tests()
    }

    /// C1：严格放置模式——先清除区域内的实体、计划刻、方块事件与流体队列项，
    /// 再把区域内方块清空为空气，然后执行 `build` 构造结构，最后同步收敛红石队列。
    /// 返回清理的队列项数；不推进世界 tick。
    pub fn place_structure_strict(
        &self,
        min: (i32, i32, i32),
        max: (i32, i32, i32),
        build: impl FnOnce(&Self),
    ) -> usize {
        let cleared = self
            .world
            .clear_simulation_area_for_tests(OVERWORLD, min, max);
        let air = crate::registry::AIR_STATE_ID as u32;
        for x in min.0..=max.0 {
            for y in min.1..=max.1 {
                for z in min.2..=max.2 {
                    self.ensure_chunk(x.div_euclid(16), z.div_euclid(16));
                    let _ = self.world.set_block_in(OVERWORLD, x, y, z, air);
                }
            }
        }
        build(self);
        self.world.propagate_redstone_now_for_tests();
        cleared
    }

    /// A4：观测世界中全部真实实体（TNT / 自然生物 / 掉落物 / 经验球 / 投射物）。
    pub fn entities(&self) -> Vec<crate::world::snapshot_support::EntitySnapshot> {
        self.world.entity_snapshots_for_tests()
    }

    /// A4：按类别过滤实体（`primed_tnt` / `natural_mob` / `dropped_item` / `xp_orb` / `projectile`）。
    pub fn entities_of(
        &self,
        category: &str,
    ) -> Vec<crate::world::snapshot_support::EntitySnapshot> {
        self.entities()
            .into_iter()
            .filter(|e| e.category == category)
            .collect()
    }

    /// 当前引燃的 TNT 实体（含 `entity_id` / 坐标 / 引信剩余 tick）。
    pub fn primed_tnt(&self) -> Vec<crate::world::snapshot_support::EntitySnapshot> {
        self.entities_of("primed_tnt")
    }

    /// 手持指定物品对目标格右键（用于打火石点 TNT、桶、刷怪蛋等用例）。
    pub fn use_item_on_with(
        &self,
        clicked: (i32, i32, i32),
        face: u8,
        hit: (f32, f32, f32),
        item_name: &str,
    ) -> crate::ReplyFrames {
        if !self.has_main_player() {
            log::warn!("[micro_world] use_item_on_with requires `qexed.test.main_player`");
            return Vec::new();
        }
        let item_id = self
            .world
            .registry()
            .item_id(item_name)
            .unwrap_or_else(|| panic!("[micro_world] unknown item {item_name}"));
        self.set_selected_slot_item(item_id);
        self.use_item_on(clicked, face, hit)
    }

    /// 区块是否已在内存缓存中。
    pub fn chunk_loaded(&self, cx: i32, cz: i32) -> bool {
        self.world.chunk_cached_for_tests(OVERWORLD, cx, cz)
    }

    /// 维度缓存超限淘汰（离中心最远、未发送给玩家的干净区块），
    /// 返回本轮淘汰的区块数。`sent` 用虚拟玩家实际收到的区块近似。
    pub fn prune_chunks(&self, center: (i32, i32), max_chunks: usize) -> usize {
        let sent = self
            .player_snapshot(&self.main_player())
            .map(|s| s.sent.clone())
            .unwrap_or_default();
        self.world
            .prune_dimension_chunks_for_tests(OVERWORLD, center, &sent, max_chunks)
    }

    fn main_player(&self) -> VirtualPlayer {
        VirtualPlayer {
            uuid: *self.player(),
        }
    }
}

fn bytes_to_mut(vec: Vec<u8>) -> bytes::BytesMut {
    bytes::BytesMut::from(&vec[..])
}

// ---------------------------------------------------------------------------
// frames: 出站帧的 779 逐字段解码断言助手（不走 socket，但布局对齐官方 codec）
// ---------------------------------------------------------------------------

/// `level_chunk_with_light` 出站帧摘要：区块坐标 + sections 数。
pub fn level_chunk_headers(frames: &crate::ReplyFrames) -> Vec<(i32, i32)> {
    frames
        .iter()
        .filter(|(name, _)| *name == crate::codec::PACKET_LEVEL_CHUNK_WITH_LIGHT)
        .filter_map(|(_, payload)| {
            if payload.len() < 8 {
                return None;
            }
            let x = i32::from_be_bytes(payload[0..4].try_into().unwrap());
            let z = i32::from_be_bytes(payload[4..8].try_into().unwrap());
            Some((x, z))
        })
        .collect()
}

/// `forget_level_chunk` 出站帧摘要：卸载的区块坐标（i64 BE `ChunkPos.pack()`）。
pub fn forget_chunk_coords(frames: &crate::ReplyFrames) -> Vec<(i32, i32)> {
    frames
        .iter()
        .filter(|(name, _)| *name == crate::codec::PACKET_FORGET_LEVEL_CHUNK)
        .filter_map(|(_, payload)| {
            if payload.len() < 8 {
                return None;
            }
            let packed = i64::from_be_bytes(payload[0..8].try_into().unwrap());
            Some(crate::codec::unpack_chunk_pos(packed))
        })
        .collect()
}

/// `add_entity` 出站帧摘要：`(entity_id, type_id, x, y, z)`（779 布局）。
pub fn add_entities(frames: &crate::ReplyFrames) -> Vec<(i32, i32, f64, f64, f64)> {
    use crate::codec::read_varint;
    frames
        .iter()
        .filter(|(name, _)| *name == crate::codec::PACKET_ADD_ENTITY)
        .filter_map(|(_, payload)| {
            let mut pos = 0;
            let entity_id = read_varint(payload, &mut pos)?;
            pos += 16; // uuid
            let type_id = read_varint(payload, &mut pos)?;
            if payload.len() < pos + 24 {
                return None;
            }
            let f64_at = |off: usize| {
                f64::from_be_bytes(payload[off..off + 8].try_into().unwrap())
            };
            let (x, y, z) = (
                f64_at(pos),
                f64_at(pos + 8),
                f64_at(pos + 16),
            );
            Some((entity_id, type_id, x, y, z))
        })
        .collect()
}

/// `remove_entities` 出站帧摘要：移除的实体 ID 列表。
pub fn removed_entities(frames: &crate::ReplyFrames) -> Vec<i32> {
    use crate::codec::read_varint;
    frames
        .iter()
        .filter(|(name, _)| *name == crate::codec::PACKET_REMOVE_ENTITIES)
        .flat_map(|(_, payload)| {
            let mut pos = 0;
            let count = read_varint(payload, &mut pos).unwrap_or(0);
            (0..count)
                .filter_map(|_| read_varint(payload, &mut pos))
                .collect::<Vec<i32>>()
        })
        .collect()
}

/// `entity_event` 出站帧摘要：`(entity_id, event_id)`。
pub fn entity_events(frames: &crate::ReplyFrames) -> Vec<(i32, u8)> {
    use crate::codec::read_varint;
    frames
        .iter()
        .filter(|(name, _)| *name == crate::codec::PACKET_ENTITY_EVENT)
        .filter_map(|(_, payload)| {
            let mut pos = 0;
            let entity_id = read_varint(payload, &mut pos)?;
            let event_id = *payload.get(pos)?;
            Some((entity_id, event_id))
        })
        .collect()
}

/// `set_entity_data` 帧字节摘要（用于断言 primed TNT fuse DATA_FUSE_ID）。
pub fn entity_data_payloads(frames: &crate::ReplyFrames) -> Vec<Vec<u8>> {
    frames
        .iter()
        .filter(|(name, _)| *name == crate::codec::PACKET_SET_ENTITY_DATA)
        .map(|(_, payload)| payload.to_vec())
        .collect()
}

/// 统计某类出站帧数量（按帧名）。
pub fn count_frames(frames: &crate::ReplyFrames, name: &str) -> usize {
    frames.iter().filter(|(n, _)| *n == name).count()
}

pub use crate::codec::PACKET_ADD_ENTITY;
pub use crate::codec::PACKET_FORGET_LEVEL_CHUNK;
pub use crate::codec::PACKET_LEVEL_CHUNK_WITH_LIGHT;
pub use crate::codec::PACKET_REMOVE_ENTITIES;

/// 便捷：构造 use_item_on 帧体（hand=0, inside=false, border=false）。
pub fn use_item_on_body(
    clicked: (i32, i32, i32),
    face: u8,
    hit: (f32, f32, f32),
    sequence: i32,
) -> Vec<u8> {
    let mut body = Vec::with_capacity(30);
    write_varint(&mut body, 0);
    body.extend_from_slice(&pack_block_pos(clicked.0, clicked.1, clicked.2).to_be_bytes());
    body.push(face);
    for value in [hit.0, hit.1, hit.2] {
        body.extend_from_slice(&value.to_bits().to_be_bytes());
    }
    body.push(0);
    body.push(0);
    write_varint(&mut body, sequence);
    body
}

pub const SERVERBOUND_USE_ITEM_ON_ID: i32 = crate::codec::SERVERBOUND_USE_ITEM_ON;
