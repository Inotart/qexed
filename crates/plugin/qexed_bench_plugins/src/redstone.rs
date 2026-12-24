//! 基准插件 3：可替换红石引擎 + 去重中间件 + 自定义注册表条目（设计文档 §16）。

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use qexed_kernel::{
    BlockPos, EngineMode, KernelError, Plugin, PluginContext, RedstoneEngine, RedstoneMiddleware,
    RedstoneRegion, ScheduledRedstoneTick, SignalChange,
};
use qexed_sdk_core::{
    CoreSdk, RegistryKind,
};

/// 自定义方块命名空间键（展示场景 3 注册表写入）。
pub const CUSTOM_BLOCK_KEY: &str = "acme:redstone_optimizer";

/// 计划刻去重中间件：按位置去重并限流（每区域最多 `max_ticks` 条）。
pub struct DedupMiddleware {
    max_ticks: usize,
    deduped: AtomicU64,
}

impl DedupMiddleware {
    /// 创建中间件。
    pub fn new(max_ticks: usize) -> Self {
        Self {
            max_ticks,
            deduped: AtomicU64::new(0),
        }
    }

    /// 累计被去重/限流的计划刻数量。
    pub fn deduped(&self) -> u64 {
        self.deduped.load(Ordering::Relaxed)
    }
}

impl RedstoneMiddleware for DedupMiddleware {
    fn filter_scheduled_ticks(&self, ticks: &mut Vec<ScheduledRedstoneTick>) {
        let before = ticks.len();
        ticks.sort_by_key(|tick| (tick.pos.x, tick.pos.y, tick.pos.z, tick.delay));
        ticks.dedup_by(|a, b| a.pos == b.pos && a.delay == b.delay);
        if ticks.len() > self.max_ticks {
            ticks.truncate(self.max_ticks);
        }
        self.deduped
            .fetch_add((before - ticks.len()) as u64, Ordering::Relaxed);
    }

    fn filter_signal_changes(&self, changes: &mut Vec<SignalChange>) {
        changes.sort_by_key(|change| (change.pos.x, change.pos.y, change.pos.z));
        changes.dedup_by(|a, b| a.pos == b.pos);
    }
}

/// 优化红石引擎：批量消费计划刻并按位置去重生成信号变化（确定性）。
#[derive(Debug, Default)]
pub struct OptimizedSignalEngine {
    ticks_processed: AtomicU64,
    signals_emitted: AtomicU64,
}

impl OptimizedSignalEngine {
    /// 累计处理计划刻数量。
    pub fn ticks_processed(&self) -> u64 {
        self.ticks_processed.load(Ordering::Relaxed)
    }

    /// 累计输出信号变化数量。
    pub fn signals_emitted(&self) -> u64 {
        self.signals_emitted.load(Ordering::Relaxed)
    }
}

impl RedstoneEngine for OptimizedSignalEngine {
    fn tick_region(&self, region: &mut RedstoneRegion) {
        let processed = region.scheduled.len();
        self.ticks_processed.fetch_add(processed as u64, Ordering::Relaxed);
        for tick in &region.scheduled {
            region.signals.push(SignalChange {
                pos: tick.pos,
                power: 15_u8.saturating_sub(tick.priority),
            });
        }
        region.signals.sort_by_key(|change| (change.pos.x, change.pos.y, change.pos.z));
        region.signals.dedup_by(|a, b| a.pos == b.pos);
        self.signals_emitted
            .fetch_add(region.signals.len() as u64, Ordering::Relaxed);
        region.scheduled.clear();
    }
}

/// 红石优化基准插件。
pub struct RedstonePlugin {
    middleware: Arc<DedupMiddleware>,
    engine: Arc<OptimizedSignalEngine>,
}

impl Default for RedstonePlugin {
    fn default() -> Self {
        Self::new()
    }
}

impl RedstonePlugin {
    /// 创建插件实例。
    pub fn new() -> Self {
        Self {
            middleware: Arc::new(DedupMiddleware::new(4096)),
            engine: Arc::new(OptimizedSignalEngine::default()),
        }
    }

    /// 去重中间件句柄。
    pub fn middleware(&self) -> Arc<DedupMiddleware> {
        self.middleware.clone()
    }

    /// 优化引擎句柄。
    pub fn engine(&self) -> Arc<OptimizedSignalEngine> {
        self.engine.clone()
    }
}

impl Plugin for RedstonePlugin {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        let core = ctx.require::<CoreSdk>()?;
        let id = ctx.id().clone();

        // 场景 3：按能力清单写入自定义注册表条目。
        core.register_entry(
            &id,
            RegistryKind::Block,
            CUSTOM_BLOCK_KEY,
            &ctx.manifest().capabilities,
        )?;
        core.add_redstone_middleware(&id, self.middleware.clone());
        core.switch_redstone_engine(&id, self.engine.clone(), EngineMode::Optimized);

        let cleanup_core = core.clone();
        let cleanup_id = id.clone();
        ctx.on_cleanup(move || {
            cleanup_core.remove_plugin(&cleanup_id);
        });
        Ok(())
    }
}

/// 构造一个红石区域批次（含 `count` 条计划刻，其中半数为重复项）。
pub fn build_region(count: usize) -> RedstoneRegion {
    let mut region = RedstoneRegion::default();
    for index in 0..count {
        let key = index / 2;
        region.scheduled.push(ScheduledRedstoneTick {
            pos: BlockPos {
                x: (key % 64) as i32,
                y: 64,
                z: (key / 64) as i32,
            },
            delay: (index % 4) as u32,
            priority: (index % 8) as u8,
        });
        region.changes.push(qexed_kernel::RedstoneChange {
            pos: BlockPos {
                x: (index % 64) as i32,
                y: 64,
                z: (index / 64) as i32,
            },
            old_state: 0,
            new_state: 1,
        });
    }
    region
}
