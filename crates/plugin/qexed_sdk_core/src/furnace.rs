//! 批量方块实体处理（以熔炉为例，设计文档 §8.2）。
//!
//! - [`FurnaceState`]：紧凑熔炉状态（24 字节），按切片批处理；
//! - [`ActiveSet`]：活跃位图（`Vec<AtomicU64>`），只有活跃项进入 tick 遍历，空闲熔炉零成本跳过；
//! - [`FurnaceBatch`]：默认批处理器，实现 [`BlockEntityBatch`]，插件可替换/包裹；
//! - 稳态零分配：遍历位图与状态切片均不分配内存。

use std::sync::atomic::{AtomicU64, Ordering};

use qexed_kernel::BlockPos;

use crate::slot::BehaviorCtx;

/// 熔炉单次烧炼所需 tick。
pub const FURNACE_COOK_TICKS: u16 = 200;

/// 单个燃料物品燃烧 tick。
pub const FURNACE_BURN_TICKS: u16 = 200;

/// 熔炉状态（紧凑布局，批处理切片元素）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FurnaceState {
    /// 方块坐标。
    pub pos: BlockPos,
    /// 当前烧炼进度（0..=[`FURNACE_COOK_TICKS`]）。
    pub cook: u16,
    /// 剩余燃烧时间。
    pub fuel: u16,
    /// 当前燃料剩余燃烧 tick。
    pub burn: u16,
    /// 输入槽物品数量。
    pub input: u8,
    /// 燃料槽物品数量。
    pub fuel_slot: u8,
    /// 输出槽物品数量。
    pub output: u8,
    /// 本 tick 是否发生变化（用于批量同步）。
    pub dirty: bool,
}

/// 一次熔炉批处理统计。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FurnaceTickStats {
    /// 本 tick 处理的活跃熔炉数量。
    pub processed: usize,
    /// 本 tick 产出物品数量。
    pub produced: usize,
    /// 处理结束后仍活跃的熔炉数量。
    pub active_remaining: usize,
    /// 本 tick 因空闲被移出活跃集的熔炉数量。
    pub cleared_idle: usize,
}

/// 活跃位图：按位记录进入 tick 遍历的方块实体下标。
#[derive(Debug, Default)]
pub struct ActiveSet {
    words: std::sync::RwLock<Vec<u64>>,
}

impl ActiveSet {
    /// 创建空活跃集。
    pub fn new() -> Self {
        Self::default()
    }

    /// 创建可容纳 `bits` 位的活跃集。
    pub fn with_capacity(bits: usize) -> Self {
        Self {
            words: std::sync::RwLock::new(vec![0; bits.div_ceil(64)]),
        }
    }

    fn lock_words(&self) -> std::sync::RwLockReadGuard<'_, Vec<u64>> {
        self.words.read().unwrap_or_else(|err| err.into_inner())
    }

    fn lock_words_mut(&self) -> std::sync::RwLockWriteGuard<'_, Vec<u64>> {
        self.words.write().unwrap_or_else(|err| err.into_inner())
    }

    /// 置位（`index` 超出当前容量时按需扩展）；接受 `&self` 以支持共享批处理器外部激活。
    pub fn insert(&self, index: usize) {
        let word = index / 64;
        let mut words = self.lock_words_mut();
        if words.len() <= word {
            words.resize(word + 1, 0);
        }
        words[word] |= 1_u64 << (index % 64);
    }

    /// 清位。
    pub fn remove(&self, index: usize) {
        let word = index / 64;
        let mut words = self.lock_words_mut();
        if let Some(slot) = words.get_mut(word) {
            *slot &= !(1_u64 << (index % 64));
        }
    }

    /// 是否置位。
    #[inline]
    pub fn contains(&self, index: usize) -> bool {
        let word = index / 64;
        self.lock_words()
            .get(word)
            .is_some_and(|bits| *bits & (1_u64 << (index % 64)) != 0)
    }

    /// 置位数量。
    pub fn len(&self) -> usize {
        self.lock_words()
            .iter()
            .map(|bits| bits.count_ones() as usize)
            .sum()
    }

    /// 是否为空。
    pub fn is_empty(&self) -> bool {
        self.lock_words().iter().all(|bits| *bits == 0)
    }

    /// 清空全部位。
    pub fn clear(&self) {
        self.lock_words_mut().fill(0);
    }

    /// 位图字数。
    pub fn word_len(&self) -> usize {
        self.lock_words().len()
    }

    /// 读取第 `word_index` 个字（遍历活跃项使用；每 64 位仅加锁一次）。
    #[inline]
    pub fn word(&self, word_index: usize) -> u64 {
        self.lock_words().get(word_index).copied().unwrap_or(0)
    }
}

/// 方块实体批处理契约：一次处理同类型方块实体的整批切片。
///
/// v1 先为熔炉定义具体状态切片；后续可按方块实体类型扩展为多类型表。
pub trait BlockEntityBatch: Send + Sync {
    /// 批量处理活跃方块实体；返回本 tick 统计。
    fn tick_batch(
        &self,
        ctx: &mut BehaviorCtx<'_>,
        states: &mut [FurnaceState],
    ) -> FurnaceTickStats;
}

/// 默认熔炉批处理器：按活跃位图遍历，空闲项直接跳过。
#[derive(Debug, Default)]
pub struct FurnaceBatch {
    active: ActiveSet,
    produced_total: AtomicU64,
    processed_total: AtomicU64,
    cleared_idle_total: AtomicU64,
}

impl FurnaceBatch {
    /// 创建空批处理器。
    pub fn new() -> Self {
        Self::default()
    }

    /// 创建可容纳 `active_bits` 个熔炉下标的批处理器。
    pub fn with_capacity(active_bits: usize) -> Self {
        Self {
            active: ActiveSet::with_capacity(active_bits),
            ..Self::default()
        }
    }

    /// 活跃位图。
    pub fn active(&self) -> &ActiveSet {
        &self.active
    }

    /// 激活下标。
    pub fn activate(&self, index: usize) {
        self.active.insert(index);
    }

    /// 确保活跃位图可容纳 `bits` 位。
    pub fn reserve(&self, bits: usize) {
        let word_count = bits.div_ceil(64);
        let mut words = self.active.lock_words_mut();
        if words.len() < word_count {
            words.resize(word_count, 0);
        }
    }

    /// 停用下标。
    pub fn deactivate(&self, index: usize) {
        self.active.remove(index);
    }

    /// 活跃熔炉数量。
    pub fn active_len(&self) -> usize {
        self.active.len()
    }

    /// 累计产出物品数量。
    pub fn produced_total(&self) -> u64 {
        self.produced_total.load(Ordering::Relaxed)
    }

    /// 累计处理活跃项次数。
    pub fn processed_total(&self) -> u64 {
        self.processed_total.load(Ordering::Relaxed)
    }

    /// 累计因空闲移出活跃集数量。
    pub fn cleared_idle_total(&self) -> u64 {
        self.cleared_idle_total.load(Ordering::Relaxed)
    }

    /// 处理一整批熔炉状态（只遍历活跃位图置位项，稳态零分配）。
    pub fn tick(&self, states: &mut [FurnaceState]) -> FurnaceTickStats {
        let mut processed = 0;
        let mut produced = 0;
        let mut cleared_idle = 0;

        for word_index in 0..self.active.word_len() {
            let mut bits = self.active.word(word_index);
            while bits != 0 {
                let bit = bits.trailing_zeros() as usize;
                bits &= bits - 1;
                let index = word_index * 64 + bit;
                let Some(state) = states.get_mut(index) else {
                    continue;
                };
                processed += 1;

                if state.burn > 0 {
                    state.burn -= 1;
                    if state.input > 0 {
                        if state.cook < FURNACE_COOK_TICKS {
                            state.cook += 1;
                        }
                        if state.cook >= FURNACE_COOK_TICKS {
                            state.cook = 0;
                            state.input -= 1;
                            state.output = state.output.saturating_add(1);
                            state.dirty = true;
                            produced += 1;
                        }
                    } else if state.cook > 0 {
                        state.cook = 0;
                        state.dirty = true;
                    }
                } else if state.fuel_slot > 0 && state.input > 0 {
                    state.fuel_slot -= 1;
                    state.burn = FURNACE_BURN_TICKS;
                    state.dirty = true;
                } else if state.cook > 0 {
                    state.cook = 0;
                    state.dirty = true;
                }

                if state.burn == 0 && state.fuel_slot == 0 && state.input == 0 {
                    self.active.remove(index);
                    cleared_idle += 1;
                }
            }
        }

        self.processed_total
            .fetch_add(processed as u64, Ordering::Relaxed);
        self.produced_total
            .fetch_add(produced as u64, Ordering::Relaxed);
        self.cleared_idle_total
            .fetch_add(cleared_idle as u64, Ordering::Relaxed);

        FurnaceTickStats {
            processed,
            produced,
            active_remaining: self.active.len(),
            cleared_idle,
        }
    }
}

impl BlockEntityBatch for FurnaceBatch {
    fn tick_batch(
        &self,
        _ctx: &mut BehaviorCtx<'_>,
        states: &mut [FurnaceState],
    ) -> FurnaceTickStats {
        self.tick(states)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::CommandBuffer;

    fn furnace(x: i32, input: u8, fuel_slot: u8) -> FurnaceState {
        FurnaceState {
            pos: BlockPos { x, y: 64, z: 0 },
            cook: 0,
            fuel: 0,
            burn: 0,
            input,
            fuel_slot,
            output: 0,
            dirty: false,
        }
    }

    #[test]
    fn only_active_furnaces_are_processed_and_idle_are_cleared() {
        let batch = FurnaceBatch::with_capacity(256);
        let mut states = vec![furnace(0, 0, 0); 256];
        // 两个活跃熔炉：一个烧炼，一个无输入无燃料（将在本轮被移出活跃集）。
        states[5] = furnace(5, 1, 1);
        states[200] = furnace(200, 0, 0);
        batch.activate(5);
        batch.activate(200);
        assert_eq!(batch.active_len(), 2);

        let mut commands = CommandBuffer::new();
        let mut ctx = BehaviorCtx::new(0, &mut commands);
        let stats = batch.tick_batch(&mut ctx, &mut states);
        assert_eq!(stats.processed, 2);
        assert_eq!(stats.cleared_idle, 1);
        assert_eq!(stats.active_remaining, 1);
        assert_eq!(batch.active_len(), 1);
        assert!(batch.active().contains(5));
        assert!(!batch.active().contains(200));
        // 第 1 tick：消耗燃料并点燃。
        assert_eq!(states[5].burn, FURNACE_BURN_TICKS);
        assert_eq!(states[5].fuel_slot, 0);
        // 非活跃熔炉未被触碰。
        assert!(!states[4].dirty);
        assert_eq!(states[4].burn, 0);

        // 烧炼到产出。
        let mut total_produced = 0;
        for tick in 1..=FURNACE_BURN_TICKS + 2 {
            let mut ctx = BehaviorCtx::new(tick as u64, &mut commands);
            total_produced += batch.tick_batch(&mut ctx, &mut states).produced;
        }
        assert_eq!(total_produced, 1);
        assert_eq!(states[5].output, 1);
        assert_eq!(states[5].input, 0);
        assert_eq!(batch.produced_total(), 1);
        // 燃尽后空闲被清除。
        assert_eq!(batch.active_len(), 0);
        assert_eq!(batch.cleared_idle_total(), 2);
    }

    #[test]
    fn idle_large_batch_costs_only_bitmap_scan() {
        let batch = FurnaceBatch::with_capacity(100_000);
        let mut states = vec![furnace(0, 0, 0); 100_000];
        let mut commands = CommandBuffer::new();
        let mut ctx = BehaviorCtx::new(0, &mut commands);
        let stats = batch.tick_batch(&mut ctx, &mut states);
        assert_eq!(stats.processed, 0);
        assert_eq!(stats.active_remaining, 0);
        assert_eq!(batch.processed_total(), 0);
    }
}
