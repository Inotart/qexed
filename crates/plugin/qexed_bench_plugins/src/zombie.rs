//! 基准插件 1：10k 僵尸批量 AI（设计文档 §5）。
//!
//! - 行为槽：`Tick`（批量 AI）、`Spawn`、`Damage`、`TargetSelect`；
//! - 批量 AI：每次调用处理整片 `&mut [EntityState]`，按 `tick` 错峰（奇偶 id 分组），
//!   不做逐实体插件回调；接近目标时向 `CommandBuffer` 压入 `CoreCommand::Damage`；
//! - 批量 ABI：基准工具可用 `encode_entities_into`/`decode_entities_into` 做线性内存往返。

use std::sync::Arc;

use qexed_kernel::{
    DamageContext, EntityState, KernelError, Plugin, PluginContext, RawId,
};
use qexed_sdk_core::{
    Behavior, BehaviorCtx, BehaviorOp, CommandBuffer, CoreCommand, CoreSdk, SlotKind, priority,
};

/// 基准僵尸实体类型 RawId。
pub const ZOMBIE_TYPE_RAW_ID: RawId = RawId::new(1);

/// 目标点（模拟玩家坐标）。
pub const TARGET_POS: [f64; 3] = [0.0, 64.0, 0.0];

/// 每 tick 移动速度（格）。
pub const ZOMBIE_SPEED: f64 = 0.05;

/// 攻击距离平方。
pub const ATTACK_DIST_SQ: f64 = 4.0;

/// 批量僵尸 AI 行为（所有同类型僵尸共享一个实例，热路径零查表）。
#[derive(Debug, Default)]
pub struct ZombieBehavior {
    attacks: std::sync::atomic::AtomicU64,
}

impl ZombieBehavior {
    /// 累计攻击命令数。
    pub fn attacks(&self) -> u64 {
        self.attacks.load(std::sync::atomic::Ordering::Relaxed)
    }
}

impl Behavior for ZombieBehavior {
    fn on_spawn(&self, _ctx: &mut BehaviorCtx<'_>, state: &mut EntityState) {
        state.alive = true;
        state.type_raw_id = ZOMBIE_TYPE_RAW_ID;
    }

    fn tick_batch(&self, ctx: &mut BehaviorCtx<'_>, entities: &mut [EntityState]) {
        let tick = ctx.tick;
        for entity in entities.iter_mut().filter(|entity| entity.alive) {
            // 错峰：一半实体在偶数 tick 决策，另一半在奇数 tick 决策。
            if (entity.entity_id & 1) != (tick & 1) {
                continue;
            }
            let dx = TARGET_POS[0] - entity.pos[0];
            let dz = TARGET_POS[2] - entity.pos[2];
            let distance_sq = dx * dx + dz * dz;
            if distance_sq <= ATTACK_DIST_SQ {
                ctx.commands.push(CoreCommand::Damage {
                    entity_id: entity.entity_id,
                    amount: 3.0,
                    source_raw_id: ZOMBIE_TYPE_RAW_ID,
                });
                self.attacks
                    .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                continue;
            }
            let distance = distance_sq.sqrt();
            if distance > f64::EPSILON {
                entity.pos[0] += dx / distance * ZOMBIE_SPEED;
                entity.pos[2] += dz / distance * ZOMBIE_SPEED;
                entity.yaw = (dx.atan2(dz) * 180.0 / std::f64::consts::PI) as f32;
            }
        }
    }

    fn on_damage(
        &self,
        _ctx: &mut BehaviorCtx<'_>,
        state: &mut EntityState,
        damage: &mut DamageContext,
    ) {
        if damage.amount > 0.0 && !damage.cancelled {
            state.alive = false;
        }
    }

    fn target_select(&self, _ctx: &mut BehaviorCtx<'_>, state: &mut EntityState) {
        state.yaw = 0.0;
    }
}

/// 僵尸基准插件。
pub struct ZombiePlugin {
    behavior: Arc<ZombieBehavior>,
}

impl Default for ZombiePlugin {
    fn default() -> Self {
        Self::new()
    }
}

impl ZombiePlugin {
    /// 创建插件实例。
    pub fn new() -> Self {
        Self {
            behavior: Arc::new(ZombieBehavior::default()),
        }
    }

    /// 共享 AI 行为句柄（观测攻击次数）。
    pub fn behavior(&self) -> Arc<ZombieBehavior> {
        self.behavior.clone()
    }
}

impl Plugin for ZombiePlugin {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        let core = ctx.require::<CoreSdk>()?;
        let id = ctx.id().clone();
        let behavior: Arc<dyn Behavior> = self.behavior.clone();

        for slot in [
            SlotKind::Spawn,
            SlotKind::Tick,
            SlotKind::Damage,
            SlotKind::TargetSelect,
        ] {
            core.register_behavior(
                &id,
                ZOMBIE_TYPE_RAW_ID,
                slot,
                BehaviorOp::Replace,
                priority::PLUGIN_DEFAULT,
                behavior.clone(),
            )?;
        }
        let resolution = core.resolve_behaviors();
        debug_assert!(resolution.diagnostics.is_empty());
        debug_assert_eq!(resolution.table.populated_count(), 4);

        let cleanup_core = core.clone();
        let cleanup_id = id.clone();
        ctx.on_cleanup(move || {
            cleanup_core.remove_plugin(&cleanup_id);
            cleanup_core.resolve_behaviors();
        });
        Ok(())
    }
}

/// 构造 `count` 只僵尸（确定性分布，围绕目标点 8..128 格）。
pub fn build_zombies(count: usize) -> Vec<EntityState> {
    (0..count)
        .map(|index| {
            let index = index as f64;
            let angle = index * 0.618_033_988_749_894 * std::f64::consts::TAU;
            let radius = 8.0 + (index * 0.37) % 120.0;
            EntityState {
                entity_id: index as u64 + 1,
                type_raw_id: ZOMBIE_TYPE_RAW_ID,
                pos: [
                    TARGET_POS[0] + radius * angle.cos(),
                    TARGET_POS[1],
                    TARGET_POS[2] + radius * angle.sin(),
                ],
                yaw: 0.0,
                pitch: 0.0,
                alive: true,
            }
        })
        .collect()
}

/// 执行 `ticks` 个批量 tick，返回应用的命令总数。
pub fn run_zombie_ticks(
    core: &CoreSdk,
    ticks: u64,
    entities: &mut [EntityState],
) -> u64 {
    let flat = core.flat_behaviors();
    let mut commands = CommandBuffer::with_capacity(1024);
    let mut applied = 0;
    for tick in 0..ticks {
        let mut ctx = BehaviorCtx::new(tick, &mut commands);
        flat.dispatch_tick(ZOMBIE_TYPE_RAW_ID, &mut ctx, entities);
        applied += commands.apply(|_, _| {}) as u64;
    }
    applied
}
