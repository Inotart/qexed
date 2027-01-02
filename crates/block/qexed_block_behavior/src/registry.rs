//! `BlockBehaviorRegistry`：按 `block_state_id` 路由行为、管理顶替归属与批量计划刻。
//!
//! ## 顶替与卸载语义
//!
//! - 核心默认行为 [`crate::DefaultBehavior`] 始终是兜底；
//! - 每个 `state_id` 持有一个「归属栈」，栈底最先注册、栈顶当前生效；
//! - 第三方用同一 `plugin_id` 重复注册同一批 ID 时原地替换自己的旧条目；
//! - 不同 `plugin_id` 注册同一 ID 即顶替（压栈），不删除下层归属；
//! - `unregister_plugin(plugin_id)` 从所有栈中移除该插件的全部条目，
//!   自动恢复到下一个下层归属或核心默认行为；
//! - `plugin_id == "core"` 为核心保留前缀，插件禁止使用。
//!
//! ## 无跨帧可变全局状态
//!
//! 注册表只持有配置（默认行为、归属栈、预算上限）；所有分发与批量处理
//! 均只取 `&self`，不持有 tick 计数器、待处理队列、RNG 或红石缓存。

use core::fmt;
use std::collections::HashMap;
use std::sync::Arc;

use crate::behavior::{
    BehaviorContext, BehaviorOutcome, BlockBehavior, BrokenEvent, DefaultBehavior, NeighborChangedEvent,
    PlacedEvent, PowerQuery, RandomTickEvent, ScheduledTick, ScheduledTickEvent, UseEvent,
};
use crate::context::{BlockContext, is_valid_state_id};

/// 核心保留的归属标识；插件注册时使用该值会被拒绝。
pub const CORE_PLUGIN_ID: &str = "core";

/// 红石批量计划刻的每 tick 默认预算门禁（预留 256/tick）。
pub const REDSTONE_TICK_BUDGET: usize = 256;

struct Registration {
    owner: String,
    behavior: Arc<dyn BlockBehavior>,
}

/// 行为注册表：只负责路由、替换/卸载归属与确定性批量分发。
pub struct BlockBehaviorRegistry {
    default_behavior: Arc<dyn BlockBehavior>,
    /// 按 `state_id` 索引的顶替栈（栈底 → 栈顶）。
    overrides: HashMap<u32, Vec<Registration>>,
    budget: usize,
}

impl fmt::Debug for BlockBehaviorRegistry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut ids: Vec<u32> = self.overrides.keys().copied().collect();
        ids.sort_unstable();
        f.debug_struct("BlockBehaviorRegistry")
            .field("budget", &self.budget)
            .field("registered_ids", &ids)
            .finish_non_exhaustive()
    }
}

/// 注册阶段的可恢复错误（调用前完成全部校验，失败不改动注册表）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RegistryError {
    EmptyPluginId,
    ReservedOwner,
    EmptyStateIds,
    InvalidStateId(u32),
}

impl fmt::Display for RegistryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyPluginId => f.write_str("plugin_id must not be empty"),
            Self::ReservedOwner => write!(f, "plugin_id {CORE_PLUGIN_ID:?} is reserved for core"),
            Self::EmptyStateIds => f.write_str("at least one block_state_id is required"),
            Self::InvalidStateId(id) => write!(f, "block_state_id {id} is outside core table"),
        }
    }
}

impl std::error::Error for RegistryError {}

/// 批量计划刻处理的原子拒绝错误（不执行任何行为）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BatchError {
    BudgetExceeded { requested: usize, budget: usize },
    InvalidStateId { index: usize, state_id: u32 },
}

impl fmt::Display for BatchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BudgetExceeded { requested, budget } => {
                write!(f, "batch of {requested} ticks exceeds budget {budget}")
            }
            Self::InvalidStateId { index, state_id } => {
                write!(f, "tick #{index} has invalid block_state_id {state_id}")
            }
        }
    }
}

impl std::error::Error for BatchError {}

/// 单条计划刻的分发记录，便于宿主做确定性回放与诊断。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessedTick {
    pub tick: ScheduledTick,
    /// 当前生效行为归属；`None` 表示核心默认行为。
    pub owner: Option<String>,
    pub handled: bool,
    pub action_count: usize,
    pub scheduled_count: usize,
}

/// 批量计划刻的聚合输出（严格按确定性排序后的分发顺序追加）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BatchOutcome {
    pub dispatches: Vec<ProcessedTick>,
    pub actions: Vec<crate::BehaviorAction>,
    pub schedule_ticks: Vec<ScheduledTick>,
    pub handled_count: usize,
}

/// 由计划刻输入派生的确定性随机种子（纯函数，无全局 RNG 状态）。
pub fn deterministic_seed(tick: &ScheduledTick) -> u64 {
    const GOLDEN: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut h = GOLDEN;
    let words = [
        tick.tick,
        tick.priority as u64,
        tick.sequence,
        tick.address.dimension() as u64,
        tick.address.x() as u64,
        tick.address.y() as u64,
        tick.address.z() as u64,
        tick.state_id as u64,
        tick.payload as u64,
    ];
    for word in words {
        h ^= word.wrapping_add(GOLDEN).wrapping_mul(0x517C_C1B7_2722_0A95);
        h ^= h >> 31;
    }
    h
}

impl BlockBehaviorRegistry {
    /// 创建注册表；默认核心兜底行为与 256/tick 红石预算。
    pub fn new(default_behavior: Arc<dyn BlockBehavior>) -> Self {
        Self {
            default_behavior,
            overrides: HashMap::new(),
            budget: REDSTONE_TICK_BUDGET,
        }
    }

    #[inline]
    pub fn with_default() -> Self {
        Self::new(Arc::new(DefaultBehavior))
    }

    /// 覆写每批计划刻上限（例如红石门禁设为 256）。
    pub fn with_budget(mut self, budget: usize) -> Self {
        self.budget = budget;
        self
    }

    #[inline]
    pub fn budget(&self) -> usize {
        self.budget
    }

    /// 替换核心默认兜底行为；不影响已注册的第三方归属。
    pub fn set_default_behavior(&mut self, behavior: Arc<dyn BlockBehavior>) {
        self.default_behavior = behavior;
    }

    /// 注册或替换 `plugin_id` 在指定 `state_ids` 上的行为（压入顶替栈顶）。
    ///
    /// 原子校验：任何非法 ID / 空归属 / 核心保留名都会使整次注册失败。
    pub fn register(
        &mut self,
        plugin_id: impl Into<String>,
        state_ids: impl IntoIterator<Item = u32>,
        behavior: Arc<dyn BlockBehavior>,
    ) -> Result<(), RegistryError> {
        let owner = plugin_id.into();
        if owner.is_empty() {
            return Err(RegistryError::EmptyPluginId);
        }
        if owner == CORE_PLUGIN_ID {
            return Err(RegistryError::ReservedOwner);
        }
        let mut ids: Vec<u32> = state_ids.into_iter().collect();
        if ids.is_empty() {
            return Err(RegistryError::EmptyStateIds);
        }
        ids.sort_unstable();
        ids.dedup();
        for &id in &ids {
            if !is_valid_state_id(id) {
                return Err(RegistryError::InvalidStateId(id));
            }
        }

        for id in ids {
            let stack = self.overrides.entry(id).or_default();
            // 同一插件重复注册：移除自己的旧条目后再压栈，避免重复归属。
            stack.retain(|entry| entry.owner != owner);
            stack.push(Registration {
                owner: owner.clone(),
                behavior: Arc::clone(&behavior),
            });
        }
        Ok(())
    }

    /// 卸载插件：从所有 `state_id` 顶替栈移除其归属，返回受影响的 ID（升序）。
    ///
    /// 卸载后自动恢复下层插件行为，或回落至核心默认行为。
    pub fn unregister_plugin(&mut self, plugin_id: &str) -> Vec<u32> {
        if plugin_id.is_empty() || plugin_id == CORE_PLUGIN_ID {
            return Vec::new();
        }
        let mut affected = Vec::new();
        for (&id, stack) in self.overrides.iter_mut() {
            let before = stack.len();
            stack.retain(|entry| entry.owner != plugin_id);
            if stack.len() != before {
                affected.push(id);
            }
        }
        self.overrides.retain(|_, stack| !stack.is_empty());
        affected.sort_unstable();
        affected
    }

    /// 解析生效行为；越界 ID 返回 `None`。
    pub fn resolve(&self, state_id: u32) -> Option<&dyn BlockBehavior> {
        if !is_valid_state_id(state_id) {
            return None;
        }
        Some(
            self.overrides
                .get(&state_id)
                .and_then(|stack| stack.last())
                .map_or(self.default_behavior.as_ref(), |entry| {
                    entry.behavior.as_ref()
                }),
        )
    }

    /// 当前生效行为的归属插件；`None` 表示核心默认行为。
    pub fn registered_owner(&self, state_id: u32) -> Option<&str> {
        self.overrides
            .get(&state_id)
            .and_then(|stack| stack.last())
            .map(|entry| entry.owner.as_str())
    }

    /// 按栈底→栈顶返回某 ID 的完整归属顺序（诊断用）。
    pub fn ownership_stack(&self, state_id: u32) -> Vec<&str> {
        self.overrides
            .get(&state_id)
            .map(|stack| stack.iter().map(|entry| entry.owner.as_str()).collect())
            .unwrap_or_default()
    }

    /// 所有存在第三方注册的 `state_id`（升序）。
    pub fn registered_ids(&self) -> Vec<u32> {
        let mut ids: Vec<u32> = self.overrides.keys().copied().collect();
        ids.sort_unstable();
        ids
    }

    fn resolve_checked(&self, state_id: u32) -> Result<&dyn BlockBehavior, RegistryError> {
        self.resolve(state_id)
            .ok_or(RegistryError::InvalidStateId(state_id))
    }

    pub fn on_placed(
        &self,
        ctx: &dyn BlockContext,
        event: &PlacedEvent,
    ) -> Result<BehaviorOutcome, RegistryError> {
        Ok(self.resolve_checked(event.base.state_id)?.on_placed(ctx, event))
    }

    pub fn on_broken(
        &self,
        ctx: &dyn BlockContext,
        event: &BrokenEvent,
    ) -> Result<BehaviorOutcome, RegistryError> {
        Ok(self.resolve_checked(event.base.state_id)?.on_broken(ctx, event))
    }

    pub fn on_neighbor_changed(
        &self,
        ctx: &dyn BlockContext,
        event: &NeighborChangedEvent,
    ) -> Result<BehaviorOutcome, RegistryError> {
        Ok(self
            .resolve_checked(event.base.state_id)?
            .on_neighbor_changed(ctx, event))
    }

    pub fn on_use(
        &self,
        ctx: &dyn BlockContext,
        event: &UseEvent,
    ) -> Result<BehaviorOutcome, RegistryError> {
        Ok(self.resolve_checked(event.base.state_id)?.on_use(ctx, event))
    }

    pub fn on_scheduled_tick(
        &self,
        ctx: &dyn BlockContext,
        event: &ScheduledTickEvent,
    ) -> Result<BehaviorOutcome, RegistryError> {
        Ok(self
            .resolve_checked(event.base.state_id)?
            .on_scheduled_tick(ctx, event))
    }

    pub fn on_random_tick(
        &self,
        ctx: &dyn BlockContext,
        event: &RandomTickEvent,
    ) -> Result<BehaviorOutcome, RegistryError> {
        Ok(self.resolve_checked(event.base.state_id)?.on_random_tick(ctx, event))
    }

    pub fn strong_power(
        &self,
        ctx: &dyn BlockContext,
        query: &PowerQuery,
    ) -> Result<u8, RegistryError> {
        Ok(self.resolve_checked(query.base.state_id)?.strong_power(ctx, query))
    }

    pub fn weak_power(
        &self,
        ctx: &dyn BlockContext,
        query: &PowerQuery,
    ) -> Result<u8, RegistryError> {
        Ok(self.resolve_checked(query.base.state_id)?.weak_power(ctx, query))
    }

    /// 批量、同步、确定性处理计划刻。
    ///
    /// 1. 超预算或含越界 `state_id` 时**原子拒绝**，不执行任何行为；
    /// 2. 按 [`ScheduledTick`] 的字段顺序稳定排序（相同键保持输入先后）；
    /// 3. 逐条按 `tick.state_id` 路由分发；种子由纯函数 [`deterministic_seed`] 派生；
    /// 4. 聚合动作与下级计划刻，宿主按返回顺序执行。
    pub fn process_scheduled_ticks(
        &self,
        ctx: &dyn BlockContext,
        mut ticks: Vec<ScheduledTick>,
    ) -> Result<BatchOutcome, BatchError> {
        if ticks.len() > self.budget {
            return Err(BatchError::BudgetExceeded {
                requested: ticks.len(),
                budget: self.budget,
            });
        }
        for (index, tick) in ticks.iter().enumerate() {
            if !is_valid_state_id(tick.state_id) {
                return Err(BatchError::InvalidStateId {
                    index,
                    state_id: tick.state_id,
                });
            }
        }
        ticks.sort(); // core::slice::sort 稳定排序，平局保持输入顺序

        let mut outcome = BatchOutcome::default();
        for tick in ticks {
            // 前置校验已保证不会失败。
            let behavior = self
                .resolve(tick.state_id)
                .expect("validated state id must resolve");
            let event = ScheduledTickEvent {
                base: BehaviorContext {
                    address: tick.address,
                    state_id: tick.state_id,
                    tick: tick.tick,
                    seed: deterministic_seed(&tick),
                },
                priority: tick.priority,
                payload: tick.payload,
            };
            let single = behavior.on_scheduled_tick(ctx, &event);
            outcome.dispatches.push(ProcessedTick {
                tick,
                owner: self.registered_owner(tick.state_id).map(str::to_owned),
                handled: single.handled,
                action_count: single.actions.len(),
                scheduled_count: single.schedule_ticks.len(),
            });
            if single.handled {
                outcome.handled_count += 1;
            }
            outcome.actions.extend(single.actions);
            outcome.schedule_ticks.extend(single.schedule_ticks);
        }
        Ok(outcome)
    }
}
