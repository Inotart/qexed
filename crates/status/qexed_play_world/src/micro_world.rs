//! 微型世界测试工具：无 TCP/插件/存档的快速 `PlayWorld` 夹具，
//! 用于「放置方块 A → 放置方块 B → 断言 A 被正确更新」这类方块/实体行为测试。
//!
//! 设计目标（与 `tests_common::test_world` 的区别）：
//! - **公开 API**：集成测试（`crates/status/qexed_play_world/tests/`）可直接使用；
//! - **微小世界**：仅预填充 1 个区块（0,0），测试自己负责再插入所需区块；
//! - **无网络**：不启动服务器、不建 TCP 连接；方块更新直接走
//!   `set_block_in` / `use_item_on_frame` 并从返回帧读取 `block_update`；
//! - **帧断言助手**：`frames.block_updates()` 把 `ReplyFrames` 解析成
//!   `(x, y, z, 状态名)`，直接对比目标方块状态字符串。
//!
//! # 示例
//! ```no_run
//! use qexed_play_world::micro_world::{MicroWorld, frames::BlockUpdate};
//!
//! let world = MicroWorld::new();
//! world.set_block(0, 0, 0, "minecraft:stone");
//! let frames = world.place(0, 1, 0, "minecraft:redstone_wire");
//! let updates = frames.block_updates();
//! assert!(updates.contains(&(0, 1, 0, "minecraft:redstone_wire[east=none,north=none,power=0,south=none,west=none]")));
//! ```

use uuid::Uuid;

use crate::codec::{pack_block_pos, write_varint};
use crate::OVERWORLD;

/// 一个玩家/世界的统一句柄：无 TCP、无插件引擎的微型测试世界。
pub struct MicroWorld {
    pub(crate) world: std::sync::Arc<crate::world::PlayWorld>,
    pub(crate) player: Uuid,
}

/// 出站帧集合的解析助手。
pub mod frames {
    use crate::codec::{read_varint, unpack_block_pos};
    
    /// `minecraft:block_update` 帧：`(x, y, z, 完整状态名)`。
    pub type BlockUpdate = (i32, i32, i32, String);

    /// 解析帧列表中的全部 `block_update`。
    pub fn block_updates(frames: &crate::world::ReplyFrames) -> Vec<BlockUpdate> {
        frames
            .iter()
            .filter(|(name, _)| *name == crate::codec::PACKET_BLOCK_UPDATE)
            .map(|(_, payload)| {
                let mut pos = 0;
                let packed = {
                    let mut raw = [0u8; 8];
                    raw.copy_from_slice(&payload[pos..pos + 8]);
                    i64::from_be_bytes(raw)
                };
                pos += 8;
                let (x, y, z) = unpack_block_pos(packed);
                let state_id = read_varint(payload, &mut pos).unwrap_or(0) as u32;
                let name = crate::registry::Registry::get()
                    .block_state_name(state_id)
                    .unwrap_or("unknown")
                    .to_string();
                (x, y, z, name)
            })
            .collect()
    }

    /// 解析帧列表中的 `block_changed_ack` 序号。
    pub fn acks(frames: &crate::world::ReplyFrames) -> Vec<i32> {
        frames
            .iter()
            .filter(|(name, _)| *name == crate::codec::PACKET_BLOCK_CHANGED_ACK)
            .filter_map(|(_, payload)| {
                let mut pos = 0;
                read_varint(payload, &mut pos)
            })
            .collect()
    }
}

impl MicroWorld {
    /// 创建 1 区块全空气微型世界（无存档、无菜单、无插件）。
    pub fn new() -> Self {
        Self::with_chunks(1)
    }

    /// 创建注入了区块来源的微型世界：替换默认区块创建（真实世界扩展 API，
    /// 存档读写仍走原链路）。`source(dimension, cx, cz) -> Option<NBT bytes>`；
    /// 返回 `None` 的坐标回退纯空气 void 区块。
    pub fn with_chunk_source(
        view_radius: i32,
        source: impl Fn(&str, i32, i32) -> Option<Vec<u8>> + Send + Sync + 'static,
    ) -> Self {
        let world = crate::world::PlayWorld::with_save_dir(
            qexed_sdk_core::CoreSdk::default(),
            view_radius,
            None,
        );
        world.set_chunk_source(Some(std::sync::Arc::new(
            move |dimension: &str, cx: i32, cz: i32| {
                Ok(source(dimension, cx, cz))
            },
        )));
        let player = Uuid::from_u128(0xC0FF_EE00_0000_0001);
        world.spawn_frames_for(&player, "MicroPlayer");
        Self { world, player }
    }

    /// 全部区块为纯空气 void 的注入源（最轻量测试世界）。
    /// 注入源直接返回 void 区块 NBT（替换默认区块创建，而不是回退引擎）。
    pub fn with_void_chunks(view_radius: i32) -> Self {
        Self::with_chunk_source(view_radius, |dimension, cx, cz| {
            let _ = dimension;
            let registry = crate::registry::Registry::get();
            crate::ChunkData::void(cx, cz, registry)
                .to_nbt_bytes(registry)
                .ok()
        })
    }

    /// 创建带指定玩家视距（0..=3）的微型世界，用于区块流送/卸载测试。
    pub fn with_view_radius(radius: i32) -> Self {
        let world = crate::world::PlayWorld::with_save_dir(
            qexed_sdk_core::CoreSdk::default(),
            radius,
            None,
        );
        let player = Uuid::from_u128(0xC0FF_EE00_0000_0001);
        world.spawn_frames_for(&player, "MicroPlayer");
        Self { world, player }
    }

    /// 创建 `(2*chunks-1)²` 区块的方形空气世界（0,0 为中心）。
    /// 区块经 `CoreSdk` 区块引擎惰性生成（平坦地形），无需手动插入。
    pub fn with_chunks(radius: i32) -> Self {
        let world = crate::world::PlayWorld::with_save_dir(
            qexed_sdk_core::CoreSdk::default(),
            0,
            None,
        );
        // 预热目标范围区块（并行后台预填充，不触碰客户端帧与会话）。
        let mut coords = Vec::new();
        for cx in -radius..=radius {
            for cz in -radius..=radius {
                coords.push((cx, cz));
            }
        }
        world.prewarm_chunks_parallel(OVERWORLD, &coords, 4);
        let player = Uuid::from_u128(0xC0FF_EE00_0000_0001);
        world.spawn_frames_for(&player, "MicroPlayer");
        Self { world, player }
    }


    /// 底层世界句柄（可调用 `PlayWorld` 的全部公开方法）。
    pub fn world(&self) -> &std::sync::Arc<crate::world::PlayWorld> {
        &self.world
    }

    /// 测试玩家 UUID。
    pub fn player(&self) -> &Uuid {
        &self.player
    }

    /// 读取坐标处方块状态名（`None` = 越界/未加载/空气?）。
    /// 空气会返回 `Some("minecraft:air")`。
    pub fn block(&self, x: i32, y: i32, z: i32) -> Option<String> {
        self.world
            .get_block_in(OVERWORLD, x, y, z)
            .and_then(|id| self.world.registry().block_state_name(id))
            .map(str::to_string)
    }

    /// 确保坐标所在区块已加载（惰性同步生成，超平坦测试世界必需）。
    pub fn ensure_chunk(&self, cx: i32, cz: i32) -> bool {
        if self.world.chunk_in(OVERWORLD, cx, cz).is_ok() {
            return true;
        }
        // `CoreSdk::default()` 在测试环境可能没有区块引擎（生成报错）：
        // 回退为插入纯空气 void 区块，保证微型世界永远可用。
        let data = crate::ChunkData::void(cx, cz, self.world.registry());
        self.world.insert_chunk_for_tests(OVERWORLD, cx, cz, data)
    }

    /// 服务端直接写方块（返回是否成功），并自动推进 1 tick 使邻域更新落地。
    /// `state_name` 可为完整状态名或裸基名（如 `minecraft:redstone_wire`），
    /// 裸名会解析为该方块的首个（默认）状态。
    pub fn set_block(&self, x: i32, y: i32, z: i32, state_name: &str) -> bool {
        self.ensure_chunk(x.div_euclid(16), z.div_euclid(16));
        let registry = self.world.registry();
        let id = match registry.block_state_id(state_name) {
            Some(id) => id,
            None => {
                // 裸基名 → 首个状态（registry 按官方顺序存储）。
                let base = state_name.split('[').next().unwrap_or(state_name);
                (0..registry.block_state_count())
                    .find(|&i| {
                        registry
                            .block_state_name(i as u32)
                            .is_some_and(|name| name.split('[').next() == Some(base))
                    })
                    .and_then(|i| registry.block_state_name(i as u32).map(|_| i as u32))
                    .unwrap_or_else(|| {
                        log::warn!("[micro_world] unknown state {state_name}");
                        u32::MAX
                    })
            }
        };
        if id == u32::MAX {
            return false;
        }
        match self.world.set_block_in(OVERWORLD, x, y, z, id) {
            Some(_) => true,
            None => {
                log::warn!("[micro_world] set_block_in returned None at ({x},{y},{z}) for {state_name}");
                false
            }
        }
    }

    /// 推进 1 个世界 tick（驱动红石/流体/随机刻/邻域更新），返回该 tick 帧。
    pub fn tick(&self) -> crate::world::ReplyFrames {
        // 推进全部在线虚拟玩家（每个玩家取自己的区块就绪队列/广播队列），
        // 保证 spawn_player 创建的玩家也能收到流送帧。
        let tick = self.next_tick();
        let mut all = crate::world::ReplyFrames::new();
        let uuids = self.world.online_uuids_for_tests();
        for uuid in uuids {
            all.extend(self.world.on_tick_for(&uuid, tick));
        }
        all
    }

    fn next_tick(&self) -> u64 {
        static TICK: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        TICK.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1
    }

    /// 推进 `n` 个 tick。
    pub fn ticks(&self, n: u64) -> crate::world::ReplyFrames {
        let mut all = crate::world::ReplyFrames::new();
        for _ in 0..n {
            all.extend(self.tick());
        }
        all
    }

    /// 给测试玩家选中槽放入物品（公开 wrapper；测试无需触碰私有字段）。
    pub fn set_selected_slot_item(&self, item_id: u32) {
        let mut players = self.world.players_table_lock(&self.player);
        if let Some(session) = players.get_mut(&self.player) {
            let index = session.inventory.selected_index();
            session
                .inventory
                .set(index, crate::player::ItemStack::new(item_id, 1));
        }
    }

    /// 模拟真实客户端「手持 `state_name` 方块物品，对 `face` 面点击 `clicked` 块」的放置，
    /// 返回服务端响应帧（含 `block_update` / `block_changed_ack`）。
    ///
    /// `face`：0=down 1=up 2=north 3=south 4=west 5=east；
    /// `hit`：相对命中坐标（原版协议 f32）。
    pub fn place(
        &self,
        clicked: (i32, i32, i32),
        face: u8,
        hit: (f32, f32, f32),
        item_state_name: &str,
    ) -> crate::world::ReplyFrames {
        let short = item_state_name.strip_prefix("minecraft:").unwrap_or(item_state_name);
        let registry = self.world.registry();
        let item_id = registry
            .item_id(&format!("minecraft:{short}"))
            .or_else(|| {
                let stripped = short.strip_suffix("_wire").unwrap_or(short);
                registry.item_id(&format!("minecraft:{stripped}"))
            });
        let Some(item_id) = item_id else {
            log::warn!("[micro_world] unknown item for placement: {item_state_name}");
            return Vec::new();
        };
        self.ensure_chunk(clicked.0.div_euclid(16), clicked.2.div_euclid(16));
        // 创造模式把物品放入选中槽（无需 OP / give）。
        self.set_selected_slot_item(item_id);
        let dir = match face {
            1 => (0.0_f32, 1.0, 0.0),
            2 => (0.0, 0.0, -1.0),
            3 => (0.0, 0.0, 1.0),
            4 => (-1.0, 0.0, 0.0),
            5 => (1.0, 0.0, 0.0),
            _ => (0.0, -1.0, 0.0),
        };
        let (dx, dy, dz) = (dir.0 * 8.0, dir.1 * 8.0, dir.2 * 8.0);
        let _ = (dx, dy, dz);
        let mut body = Vec::new();
        write_varint(&mut body, 0); // main hand
        body.extend_from_slice(&pack_block_pos(clicked.0, clicked.1, clicked.2).to_be_bytes());
        body.push(face);
        for value in [hit.0, hit.1, hit.2] {
            body.extend_from_slice(&value.to_bits().to_be_bytes());
        }
        body.push(0); // insideBlock=false
        body.push(0); // worldBorderHit=false
        let sequence = NEXT_SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        write_varint(&mut body, sequence);
        let mut frame = Vec::with_capacity(body.len() + 5);
        write_varint(&mut frame, crate::codec::SERVERBOUND_USE_ITEM_ON);
        frame.extend_from_slice(&body);
        self.world
            .handle_inbound_for(&self.player, &bytesmut(frame))
    }

    /// 模拟右键交互（不放置）：与 `place` 相同的帧入口，返回响应帧。
    pub fn use_item_on(
        &self,
        clicked: (i32, i32, i32),
        face: u8,
        hit: (f32, f32, f32),
    ) -> crate::world::ReplyFrames {
        let mut body = Vec::new();
        write_varint(&mut body, 0);
        body.extend_from_slice(&pack_block_pos(clicked.0, clicked.1, clicked.2).to_be_bytes());
        body.push(face);
        for value in [hit.0, hit.1, hit.2] {
            body.extend_from_slice(&value.to_bits().to_be_bytes());
        }
        body.push(0);
        body.push(0);
        let sequence = NEXT_SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        write_varint(&mut body, sequence);
        let mut frame = Vec::with_capacity(body.len() + 5);
        write_varint(&mut frame, crate::codec::SERVERBOUND_USE_ITEM_ON);
        frame.extend_from_slice(&body);
        self.world
            .handle_inbound_for(&self.player, &bytesmut(frame))
    }

    /// 广播队列中尚未投递给 `other` 的 `block_update`（模拟「另一个在线玩家」收到的更新）。
    pub fn broadcast_updates_for(&self, other: &Uuid) -> Vec<frames::BlockUpdate> {
        frames::block_updates(&self.world.on_tick_for(other, self.next_tick()))
    }
}

fn bytesmut(vec: Vec<u8>) -> bytes::BytesMut {
    bytes::BytesMut::from(&vec[..])
}

static NEXT_SEQUENCE: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(1);

impl Default for MicroWorld {
    fn default() -> Self {
        Self::new()
    }
}
