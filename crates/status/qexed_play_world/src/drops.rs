//! 原版掉落物实体（`minecraft:item`，26.4.1 实体类型 74）：重力下落、延迟拾取与同步。

use std::collections::HashMap;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::Mutex;

use crate::codec::{
    add_entity_payload, entity_item_payload, PACKET_ADD_ENTITY, PACKET_SET_ENTITY_DATA,
};
use crate::player::ItemStack;
use crate::spawning::ENTITY_ITEM;

/// 原版 `Item (entity)`：自然掉落拾取冷却 10 tick（0.5 秒），
/// 玩家/海豚/狐狸抛出为 40 tick（2 秒）。
pub const PICKUP_DELAY_NATURAL: u64 = 10;
pub const PICKUP_DELAY_THROWN: u64 = 40;
/// 旧常量别名（外部调用保持兼容）。
pub const PICKUP_DELAY_TICKS: u64 = PICKUP_DELAY_NATURAL;
/// 加载且实体 tick 的区块中，6000 tick（5 分钟）后消失。
pub const DESPAWN_TICKS: u64 = 6000;
/// 每 40 tick 尝试合并一次同类可堆叠掉落物；合并判定盒 0.5×0.25×0.5。
pub const MERGE_INTERVAL_TICKS: u64 = 40;
pub const MERGE_BOX_XZ: f64 = 0.5;
pub const MERGE_BOX_Y: f64 = 0.25;
pub const MAX_STACK_COUNT: i32 = 64;
/// 原版 `ItemEntity.getDefaultGravity()` = 0.04（26.4.1 字节码 `ldc2_w 0.04d`）。
pub const GRAVITY_PER_TICK: f64 = 0.04;
/// 原版 `Entity.getAirDrag()` = 0.98（`ItemEntity.tick` 空中每 tick 三轴乘 0.98）。
pub const AIR_DRAG: f64 = 0.98;
/// 原版 `ItemEntity.setUnderwaterMovement()` = 0.99（水中阻力）。
pub const WATER_DRAG: f64 = 0.99;
/// 原版 `ItemEntity.setUnderLavaMovement()` = 0.95（岩浆阻力）。
pub const LAVA_DRAG: f64 = 0.95;
/// 空中终端下落速度：`-(g·d/(1-d)) = -1.96` 格/tick（向下为负）。
/// 注：`ItemEntity.tick` 顺序为重力→移动→乘阻力，故稳态 `v = (v - g)·d`。
pub const TERMINAL_VELOCITY: f64 = -(GRAVITY_PER_TICK * AIR_DRAG / (1.0 - AIR_DRAG));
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

    /// 原版合并判定盒：0.5×0.25×0.5（以实体中心为参照的轴对齐距离）。
    pub fn within_merge_box(a: &DroppedItem, b: &DroppedItem) -> bool {
        a.dimension == b.dimension
            && (a.x - b.x).abs() <= MERGE_BOX_XZ
            && (a.y - b.y).abs() <= MERGE_BOX_Y
            && (a.z - b.z).abs() <= MERGE_BOX_XZ
    }

    /// 空间单元键：单元尺寸取合并盒尺寸，使近邻检查有界（3×3×3 桶）。
    pub fn merge_cell(drop: &DroppedItem) -> (String, i32, i32, i32) {
        (
            drop.dimension.clone(),
            (drop.x / MERGE_BOX_XZ).floor() as i32,
            (drop.y / MERGE_BOX_Y).floor() as i32,
            (drop.z / MERGE_BOX_XZ).floor() as i32,
        )
    }
}

#[derive(Debug, Clone, Copy)]
pub struct DropMeta {
    /// 最低可拾取年龄（tick）。
    pub pickup_delay_ticks: u64,
}

impl Default for DropMeta {
    fn default() -> Self {
        Self {
            pickup_delay_ticks: PICKUP_DELAY_NATURAL,
        }
    }
}

#[derive(Default)]
pub struct DropStore {
    items: Mutex<HashMap<(String, i32), DroppedItem>>,
    metas: Mutex<HashMap<(String, i32), DropMeta>>,
    next_id: AtomicI32,
}

impl DropStore {
    pub fn new() -> Self {
        Self {
            items: Mutex::new(HashMap::new()),
            metas: Mutex::new(HashMap::new()),
            next_id: AtomicI32::new(0x6000_0000),
        }
    }

    pub fn allocate_id(&self) -> i32 {
        self.next_id.fetch_add(1, Ordering::Relaxed)
    }

    /// 自然掉落（方块破坏、生物死亡等）：拾取冷却 10 tick。
    pub fn insert(&self, item: DroppedItem) {
        let key = (item.dimension.clone(), item.entity_id);
        self.items
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(key.clone(), item);
        self.metas
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(key, DropMeta::default());
    }

    /// 玩家 `Q` 抛出：拾取冷却 40 tick。
    pub fn insert_thrown(&self, item: DroppedItem) {
        let key = (item.dimension.clone(), item.entity_id);
        self.items
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(key.clone(), item);
        self.metas.lock().unwrap_or_else(|e| e.into_inner()).insert(
            key,
            DropMeta {
                pickup_delay_ticks: PICKUP_DELAY_THROWN,
            },
        );
    }

    pub fn remove(&self, dimension: &str, entity_id: i32) -> Option<DroppedItem> {
        let key = (dimension.to_string(), entity_id);
        self.metas
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&key);
        self.items
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&key)
    }

    pub fn meta(&self, dimension: &str, entity_id: i32) -> DropMeta {
        self.metas
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&(dimension.to_string(), entity_id))
            .copied()
            .unwrap_or_default()
    }

    pub fn snapshot(&self) -> Vec<DroppedItem> {
        let guard = self.items.lock().unwrap_or_else(|e| e.into_inner());
        guard.values().cloned().collect()
    }

    /// 持锁原地只读遍历（与 `snapshot` 相同顺序），供按坐标过滤时避免全量克隆。
    /// 回调不得重入本 store 的任何加锁方法。
    pub(crate) fn for_each<F: FnMut(&DroppedItem)>(&self, mut f: F) {
        let guard = self.items.lock().unwrap_or_else(|e| e.into_inner());
        for item in guard.values() {
            f(item);
        }
    }

    /// 一次性返回掉落物及其元数据（用于每 tick 推进，避免重复加锁）。
    pub fn snapshot_with_meta(&self) -> Vec<(DroppedItem, DropMeta)> {
        let items = self.items.lock().unwrap_or_else(|e| e.into_inner());
        let metas = self.metas.lock().unwrap_or_else(|e| e.into_inner());
        items
            .iter()
            .map(|(key, item)| {
                (
                    item.clone(),
                    metas.get(key).copied().unwrap_or_default(),
                )
            })
            .collect()
    }

    /// 以推进后的 survivors 覆盖全部掉落物与元数据（合并/消失/拾取后统一提交）。
    pub fn replace_all(&self, survivors: Vec<(DroppedItem, DropMeta)>) {
        let mut items = self.items.lock().unwrap_or_else(|e| e.into_inner());
        let mut metas = self.metas.lock().unwrap_or_else(|e| e.into_inner());
        items.clear();
        metas.clear();
        for (item, meta) in survivors {
            let key = (item.dimension.clone(), item.entity_id);
            items.insert(key.clone(), item);
            metas.insert(key, meta);
        }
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

    #[test]
    fn je_pickup_delays_despawn_and_merge_box() {
        assert_eq!(PICKUP_DELAY_NATURAL, 10);
        assert_eq!(PICKUP_DELAY_THROWN, 40);
        assert_eq!(DESPAWN_TICKS, 6000);
        assert_eq!(MERGE_INTERVAL_TICKS, 40);
        let store = DropStore::new();
        let mut a = DroppedItem {
            entity_id: store.allocate_id(),
            uuid: DropStore::stable_uuid(0x6000_0000),
            dimension: "minecraft:overworld".to_string(),
            stack: ItemStack::new(42, 3),
            x: 8.5,
            y: 64.5,
            z: 8.5,
            age_ticks: 0,
            on_ground: true,
            motion: (0.0, 0.0, 0.0),
        };
        store.insert(a.clone());
        assert_eq!(store.meta(&a.dimension, a.entity_id).pickup_delay_ticks, 10);
        let b = DroppedItem {
            entity_id: store.allocate_id(),
            ..a.clone()
        };
        store.insert_thrown(b.clone());
        assert_eq!(store.meta(&b.dimension, b.entity_id).pickup_delay_ticks, 40);
        assert!(DroppedItem::within_merge_box(&a, &b));
        a.x += 0.75;
        assert!(!DroppedItem::within_merge_box(&a, &b));
        assert_eq!(store.snapshot_with_meta().len(), 2);
        store.replace_all(vec![(a, DropMeta::default())]);
        assert_eq!(store.snapshot().len(), 1);
    }
}
