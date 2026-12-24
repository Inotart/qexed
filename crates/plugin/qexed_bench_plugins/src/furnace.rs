//! 基准插件 2：熔炉/漏斗式批量计算（设计文档 §8）。
//!
//! - 活跃位图确保只有活跃熔炉进入 tick 循环，空闲熔炉零成本跳过；
//! - [`FurnacePlugin`] 在 `on_register` 中把默认熔炉批处理器替换为
//!   `FurnaceBatch::with_capacity(1_000_000)`，`on_cleanup` 时恢复默认。

use std::sync::Arc;

use qexed_kernel::{BlockPos, KernelError, Plugin, PluginContext};
use qexed_sdk_core::{
    BehaviorCtx, CommandBuffer, CoreSdk, FurnaceBatch, FurnaceState, FurnaceTickStats,
};

/// 熔炉基准插件。
pub struct FurnacePlugin {
    batch: Arc<FurnaceBatch>,
}

impl Default for FurnacePlugin {
    fn default() -> Self {
        Self::new()
    }
}

impl FurnacePlugin {
    /// 创建插件（默认预分配 100 万活跃位）。
    pub fn new() -> Self {
        Self {
            batch: Arc::new(FurnaceBatch::with_capacity(1_000_000)),
        }
    }

    /// 共享批处理器句柄（供外部激活/观测）。
    pub fn batch(&self) -> Arc<FurnaceBatch> {
        self.batch.clone()
    }
}

impl Plugin for FurnacePlugin {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        let core = ctx.require::<CoreSdk>()?;
        let id = ctx.id().clone();
        core.set_furnace_batch(&id, self.batch.clone());
        let cleanup_core = core.clone();
        let cleanup_id = id.clone();
        ctx.on_cleanup(move || {
            cleanup_core.remove_plugin(&cleanup_id);
        });
        Ok(())
    }
}

/// 构造 `active` 个活跃熔炉与 `idle` 个空闲熔炉，并激活前 `active` 个下标。
pub fn build_furnaces(active: usize, idle: usize) -> (Vec<FurnaceState>, FurnaceBatch) {
    let total = active + idle;
    let batch = FurnaceBatch::with_capacity(total);
    let mut states = Vec::with_capacity(total);
    for index in 0..total {
        let is_active = index < active;
        states.push(FurnaceState {
            pos: BlockPos {
                x: (index % 1000) as i32,
                y: 64,
                z: (index / 1000) as i32,
            },
            cook: 0,
            fuel: 0,
            burn: 0,
            input: u8::from(is_active),
            fuel_slot: u8::from(is_active),
            output: 0,
            dirty: false,
        });
        if is_active {
            batch.activate(index);
        }
    }
    (states, batch)
}

/// 经 `CoreSdk` 当前批处理器执行 `ticks` 个熔炉 tick，累计统计。
pub fn run_furnace_ticks(
    core: &CoreSdk,
    ticks: u64,
    states: &mut [FurnaceState],
) -> FurnaceTickStats {
    let mut commands = CommandBuffer::new();
    let mut total = FurnaceTickStats::default();
    for tick in 0..ticks {
        let mut ctx = BehaviorCtx::new(tick, &mut commands);
        let stats = core.tick_furnaces(&mut ctx, states);
        total.processed += stats.processed;
        total.produced += stats.produced;
        total.cleared_idle += stats.cleared_idle;
        total.active_remaining = stats.active_remaining;
    }
    total
}
