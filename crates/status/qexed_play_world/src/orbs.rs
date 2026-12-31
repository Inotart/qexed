//! 原版经验球实体（`minecraft:experience_orb`，26.4.1 实体类型 50）：重力、吸附与拾取。

use std::collections::HashMap;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::Mutex;

use uuid::Uuid;

use crate::codec::{
    ENTITY_DATA_INT, PACKET_ADD_ENTITY, PACKET_SET_ENTITY_DATA, add_entity_payload,
    entity_data_int_value, set_entity_data_payload,
};
use crate::spawning::ENTITY_EXPERIENCE_ORB;

/// 经验球实体 `DATA_VALUE` 索引（Entity 8 个字段 0..7，ExperienceOrb 紧随其后）。
/// 26.4.1 字节码核对：`Entity` 定义 DATA_SHARED_FLAGS_ID(0)、DATA_AIR_SUPPLY_ID(1)、
/// DATA_CUSTOM_NAME(2)、DATA_CUSTOM_NAME_VISIBLE(3)、DATA_SILENT(4)、DATA_NO_GRAVITY(5)、
/// DATA_POSE(6)、DATA_TICKS_FROZEN(7)；`ExperienceOrb.defineSynchedData` 定义 `DATA_VALUE` 为第 9 个
/// accessor（索引 8，INT serializer = 1）。
pub const DATA_VALUE_INDEX: u8 = 8;
/// 拾取冷却（tick）。
pub const PICKUP_DELAY_TICKS: u64 = 10;
/// 玩家吸附半径（水平，方块）。
pub const ATTRACT_RADIUS: f64 = 3.0;
/// 拾取半径（水平，方块）。
pub const PICKUP_RADIUS: f64 = 1.0;
/// 原版 `ExperienceOrb.getDefaultGravity()` = 0.03（26.4.1 字节码 `ldc2_w 0.03d`）。
pub const GRAVITY_PER_TICK: f64 = 0.03;
/// 原版 `ExperienceOrb.getAirDrag()` = 0.98（`float 0.98f`）。
pub const AIR_DRAG: f64 = 0.98;
/// 空中终端下落速度：`-(g·d/(1-d)) = -1.47` 格/tick（向下为负）。
/// 注：`ExperienceOrb.tick` 顺序为重力→移动→乘阻力，故稳态 `v = (v - g)·d`。
pub const TERMINAL_VELOCITY: f64 = -(GRAVITY_PER_TICK * AIR_DRAG / (1.0 - AIR_DRAG));

#[derive(Debug, Clone)]
pub struct XpOrb {
    pub entity_id: i32,
    pub uuid: [u8; 16],
    pub dimension: String,
    pub amount: i32,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub age_ticks: u64,
    /// 大服死亡经验球的唯一拾取者；其余玩家无法拾取，也看不到实体动画。
    pub claimant: Option<Uuid>,
}

impl XpOrb {
    pub fn spawn_frames(&self) -> Vec<(&'static str, Vec<u8>)> {
        vec![
            (
                PACKET_ADD_ENTITY,
                add_entity_payload(
                    self.entity_id,
                    &self.uuid,
                    ENTITY_EXPERIENCE_ORB,
                    self.x,
                    self.y,
                    self.z,
                    0.0,
                    0.0,
                    0.0,
                ),
            ),
            (
                PACKET_SET_ENTITY_DATA,
                set_entity_data_payload(
                    self.entity_id,
                    &[(
                        DATA_VALUE_INDEX,
                        ENTITY_DATA_INT,
                        entity_data_int_value(self.amount),
                    )],
                ),
            ),
        ]
    }
}

#[derive(Default)]
pub struct OrbStore {
    items: Mutex<HashMap<(String, i32), XpOrb>>,
    /// 垂直速度（格/tick）：原版 `Entity.deltaMovement.y`，按 0.03 重力 + 0.98 阻力积分。
    velocities: Mutex<HashMap<(String, i32), f64>>,
    next_id: AtomicI32,
}

impl OrbStore {
    pub fn new() -> Self {
        Self {
            items: Mutex::new(HashMap::new()),
            velocities: Mutex::new(HashMap::new()),
            next_id: AtomicI32::new(0x7500_0000),
        }
    }

    pub fn allocate_id(&self) -> i32 {
        self.next_id.fetch_add(1, Ordering::Relaxed)
    }

    pub fn insert(&self, orb: XpOrb) {
        let mut guard = self.items.lock().unwrap_or_else(|e| e.into_inner());
        guard.insert((orb.dimension.clone(), orb.entity_id), orb);
    }

    pub fn remove(&self, dimension: &str, entity_id: i32) -> Option<XpOrb> {
        let key = (dimension.to_string(), entity_id);
        self.velocities
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&key);
        let mut guard = self.items.lock().unwrap_or_else(|e| e.into_inner());
        guard.remove(&key)
    }

    /// 当前垂直速度（新生成/落地/传送后为 0）。
    pub fn vertical_velocity(&self, dimension: &str, entity_id: i32) -> f64 {
        self.velocities
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&(dimension.to_string(), entity_id))
            .copied()
            .unwrap_or(0.0)
    }

    pub fn set_vertical_velocity(&self, dimension: &str, entity_id: i32, vy: f64) {
        self.velocities
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert((dimension.to_string(), entity_id), vy);
    }

    /// 出生/传送/击退等事件后清零垂直速度。
    pub fn reset_velocity(&self, dimension: &str, entity_id: i32) {
        self.velocities
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&(dimension.to_string(), entity_id));
    }

    pub fn snapshot(&self) -> Vec<XpOrb> {
        let guard = self.items.lock().unwrap_or_else(|e| e.into_inner());
        guard.values().cloned().collect()
    }

    /// 持锁原地只读遍历（与 `snapshot` 相同顺序），供按坐标过滤时避免全量克隆。
    /// 回调不得重入本 store 的任何加锁方法。
    pub(crate) fn for_each<F: FnMut(&XpOrb)>(&self, mut f: F) {
        let guard = self.items.lock().unwrap_or_else(|e| e.into_inner());
        for orb in guard.values() {
            f(orb);
        }
    }

    pub fn stable_uuid(entity_id: i32) -> [u8; 16] {
        let mut bytes = [0u8; 16];
        bytes[..4].copy_from_slice(&entity_id.to_be_bytes());
        bytes[4..8].copy_from_slice(&0x4A7B_5C6D_u32.to_be_bytes());
        bytes[15] = 0x04;
        bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codec::read_varint;

    #[test]
    fn xp_orb_spawn_frames_match_official_entity_type_and_int_data() {
        let id = 0x7500_0000;
        let orb = XpOrb {
            entity_id: id,
            uuid: OrbStore::stable_uuid(id),
            dimension: "minecraft:overworld".to_string(),
            amount: 5,
            x: 8.5,
            y: 64.5,
            z: 8.5,
            age_ticks: 0,
            claimant: None,
        };
        let frames = orb.spawn_frames();
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0].0, PACKET_ADD_ENTITY);
        assert_eq!(frames[1].0, PACKET_SET_ENTITY_DATA);

        // 逐字段解析 26.4.1 ClientboundAddEntityPacket。
        let add = &frames[0].1;
        let mut idx = 0;
        assert_eq!(read_varint(add, &mut idx), Some(id));
        assert_eq!(&add[idx..idx + 16], &orb.uuid);
        idx += 16;
        assert_eq!(read_varint(add, &mut idx), Some(ENTITY_EXPERIENCE_ORB));
        assert_eq!(ENTITY_EXPERIENCE_ORB, 50);
        for expected in [8.5_f64, 64.5, 8.5] {
            let actual = f64::from_bits(u64::from_be_bytes(
                add[idx..idx + 8].try_into().unwrap(),
            ));
            assert_eq!(actual, expected);
            idx += 8;
        }
        assert_eq!(add[idx], 0x00); // Vec3(0,0,0) LP_STREAM_CODEC
        idx += 1;
        assert_eq!(&add[idx..idx + 3], &[0, 0, 0]); // pitch / yaw / head yaw
        idx += 3;
        assert_eq!(read_varint(add, &mut idx), Some(0)); // data = 0（ExperienceOrb 未覆写 getAddEntityPacket）
        assert_eq!(idx, add.len());

        // 逐字段解析 26.4.1 ClientboundSetEntityDataPacket（INT 值为 VarInt，不是定长 BE）。
        let data = &frames[1].1;
        let mut idx = 0;
        assert_eq!(read_varint(data, &mut idx), Some(id));
        let mut parsed = Vec::new();
        loop {
            let index = data[idx];
            idx += 1;
            if index == 0xff {
                break;
            }
            let serializer = read_varint(data, &mut idx).unwrap();
            assert_eq!((index, serializer), (DATA_VALUE_INDEX, ENTITY_DATA_INT));
            let value = read_varint(data, &mut idx).unwrap();
            assert_eq!(value, 5);
            parsed.push((index, serializer, value));
        }
        assert_eq!(parsed, vec![(8, 1, 5)]);
        assert_eq!(idx, data.len());
        assert_eq!(
            data,
            &set_entity_data_payload(id, &[(DATA_VALUE_INDEX, ENTITY_DATA_INT, vec![5])])
        );
        // 旧错误编码 00 00 00 05 会被客户端误读为 shared flags=0x05（着火）而非 DATA_VALUE=0。
        assert!(!data.windows(4).any(|w| w == [0, 0, 0, 5]));
    }

    #[test]
    fn xp_orb_varint_value_handles_multi_byte_amounts() {
        let id = 0x7500_0001;
        let orb = XpOrb {
            entity_id: id,
            uuid: OrbStore::stable_uuid(id),
            dimension: "minecraft:overworld".to_string(),
            amount: 300,
            x: 0.0,
            y: 64.0,
            z: 0.0,
            age_ticks: 0,
            claimant: None,
        };
        let data = &orb.spawn_frames()[1].1;
        let mut idx = 0;
        assert_eq!(read_varint(data, &mut idx), Some(id));
        assert_eq!(data[idx], DATA_VALUE_INDEX);
        idx += 1;
        assert_eq!(read_varint(data, &mut idx), Some(ENTITY_DATA_INT));
        assert_eq!(read_varint(data, &mut idx), Some(300)); // 0xAC 0x02
        assert_eq!(data[idx..], [0xff]);
    }
}
