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
use crate::codec::{
    pack_block_pos, write_varint, SERVERBOUND_MOVE_PLAYER_POS_ROT,
};
use crate::{ChunkData, OVERWORLD};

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
    pub fn load_chunk(&self, cx: i32, cz: i32) -> bool {
        self.ensure_chunk(cx, cz)
    }

    /// 用指定的区块 NBT 原样插入一个区块（自定义地形测试）。
    pub fn insert_chunk_data(&self, cx: i32, cz: i32, data: ChunkData) {
        self.world.insert_chunk_for_tests(OVERWORLD, cx, cz, data);
    }

    /// 卸载区块：同步落盘（如启用存档）并从内存缓存移除，返回是否实际移除。
    pub fn unload_chunk(&self, cx: i32, cz: i32) -> bool {
        self.world.unload_chunk_for_tests(OVERWORLD, cx, cz)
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

/// `forget_level_chunk` 出站帧摘要：卸载的区块坐标。
pub fn forget_chunk_coords(frames: &crate::ReplyFrames) -> Vec<(i32, i32)> {
    frames
        .iter()
        .filter(|(name, _)| *name == crate::codec::PACKET_FORGET_LEVEL_CHUNK)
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
