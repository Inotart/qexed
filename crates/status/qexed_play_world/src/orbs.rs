//! 原版经验球实体（`minecraft:experience_orb`，26.4.1 实体类型 50）：重力、吸附与拾取。

use std::collections::HashMap;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::Mutex;

use uuid::Uuid;

use crate::codec::{
    add_entity_payload, set_entity_data_payload, ENTITY_DATA_INT, PACKET_ADD_ENTITY,
    PACKET_SET_ENTITY_DATA,
};
use crate::spawning::ENTITY_EXPERIENCE_ORB;

/// 经验球实体 `DATA_VALUE` 索引（Entity 8 个字段 0..7，ExperienceOrb 紧随其后）。
pub const DATA_VALUE_INDEX: u8 = 8;
/// 拾取冷却（tick）。
pub const PICKUP_DELAY_TICKS: u64 = 10;
/// 玩家吸附半径（水平，方块）。
pub const ATTRACT_RADIUS: f64 = 3.0;
/// 拾取半径（水平，方块）。
pub const PICKUP_RADIUS: f64 = 1.0;
/// 每 tick 重力。
pub const GRAVITY_PER_TICK: f64 = 0.04;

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
                    &[(DATA_VALUE_INDEX, ENTITY_DATA_INT, self.amount.to_be_bytes().to_vec())],
                ),
            ),
        ]
    }
}

#[derive(Default)]
pub struct OrbStore {
    items: Mutex<HashMap<(String, i32), XpOrb>>,
    next_id: AtomicI32,
}

impl OrbStore {
    pub fn new() -> Self {
        Self {
            items: Mutex::new(HashMap::new()),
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
        let mut guard = self.items.lock().unwrap_or_else(|e| e.into_inner());
        guard.remove(&(dimension.to_string(), entity_id))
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
        assert_eq!(frames[0].0, PACKET_ADD_ENTITY);
        assert_eq!(frames[1].0, PACKET_SET_ENTITY_DATA);
        assert_eq!(
            frames[1].1,
            set_entity_data_payload(id, &[(8, ENTITY_DATA_INT, 5_i32.to_be_bytes().to_vec())])
        );
    }
}
