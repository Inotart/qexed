//! 原版掉落物实体（`minecraft:item`，26.4.1 实体类型 74）：重力下落、延迟拾取与同步。

use std::collections::HashMap;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::Mutex;

use crate::codec::{
    add_entity_payload, entity_item_payload, PACKET_ADD_ENTITY, PACKET_SET_ENTITY_DATA,
};
use crate::player::ItemStack;
use crate::spawning::ENTITY_ITEM;

/// 拾取冷却（tick，20 = 1 秒，与原版一致）。
pub const PICKUP_DELAY_TICKS: u64 = 20;
/// 每 tick 下落距离（方块）。
pub const GRAVITY_PER_TICK: f64 = 0.12;
/// 拾取半径（水平，方块）。
pub const PICKUP_RADIUS: f64 = 1.6;

#[derive(Debug, Clone)]
pub struct DroppedItem {
    pub entity_id: i32,
    pub uuid: [u8; 16],
    pub dimension: String,
    pub stack: ItemStack,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub age_ticks: u64,
    pub on_ground: bool,
    /// 投掷初速度（格/tick），水平受摩擦衰减、垂直受重力加速。
    pub motion: (f64, f64, f64),
}

impl DroppedItem {
    pub fn spawn_frames(&self) -> Vec<(&'static str, Vec<u8>)> {
        vec![
            (
                PACKET_ADD_ENTITY,
                add_entity_payload(
                    self.entity_id,
                    &self.uuid,
                    ENTITY_ITEM,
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
                entity_item_payload(self.entity_id, &self.stack),
            ),
        ]
    }
}

#[derive(Default)]
pub struct DropStore {
    items: Mutex<HashMap<(String, i32), DroppedItem>>,
    next_id: AtomicI32,
}

impl DropStore {
    pub fn new() -> Self {
        Self {
            items: Mutex::new(HashMap::new()),
            next_id: AtomicI32::new(0x6000_0000),
        }
    }

    pub fn allocate_id(&self) -> i32 {
        self.next_id.fetch_add(1, Ordering::Relaxed)
    }

    pub fn insert(&self, item: DroppedItem) {
        let mut guard = self.items.lock().unwrap_or_else(|e| e.into_inner());
        guard.insert((item.dimension.clone(), item.entity_id), item);
    }

    pub fn remove(&self, dimension: &str, entity_id: i32) -> Option<DroppedItem> {
        let mut guard = self.items.lock().unwrap_or_else(|e| e.into_inner());
        guard.remove(&(dimension.to_string(), entity_id))
    }

    pub fn snapshot(&self) -> Vec<DroppedItem> {
        let guard = self.items.lock().unwrap_or_else(|e| e.into_inner());
        guard.values().cloned().collect()
    }

    pub fn stable_uuid(entity_id: i32) -> [u8; 16] {
        let mut bytes = [0u8; 16];
        bytes[..4].copy_from_slice(&entity_id.to_be_bytes());
        bytes[4..8].copy_from_slice(&0x1D0F_1E1B_u32.to_be_bytes());
        bytes[15] = 0x02;
        bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dropped_item_spawn_frames_use_item_entity_and_stack_payload() {
        let entity_id = 0x6000_0000;
        let drop = DroppedItem {
            entity_id,
            uuid: DropStore::stable_uuid(entity_id),
            dimension: "minecraft:overworld".to_string(),
            stack: ItemStack::new(42, 3),
            x: 8.5,
            y: 64.5,
            z: 8.5,
            age_ticks: 0,
            on_ground: false,
            motion: (0.0, 0.0, 0.0),
        };
        let frames = drop.spawn_frames();
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0].0, PACKET_ADD_ENTITY);
        assert_eq!(frames[1].0, PACKET_SET_ENTITY_DATA);
        assert_eq!(frames[1].1, entity_item_payload(entity_id, &drop.stack));
    }
}
