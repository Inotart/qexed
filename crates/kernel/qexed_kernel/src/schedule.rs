//! Tick 阶段调度器、数据访问声明与延迟命令队列。
//!
//! 内核保留阶段栅栏（[`Phase::ALL`] 顺序固定）；插件只向阶段注册系统，不在 tick 中
//! 动态创建线程或按字符串查找系统。延迟命令在阶段末按 FIFO 顺序应用，保证确定性。

use std::any::TypeId;
use std::time::{Duration, Instant};

use crate::plugin::PluginId;

/// Tick 阶段（顺序固定，构成阶段栅栏）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Phase {
    /// 入站包解码 → 命令队列（IO 线程侧完成，tick 边界同步）。
    NetworkIngest,
    /// 时间/天气/全局状态。
    PreTick,
    /// 区域并行：感知/决策/移动/物理/伤害。
    Entities,
    /// 计划刻 + 活跃方块实体（按类型批处理）。
    BlockTicks,
    /// 命令应用、生成/销毁、区块卸载。
    PostTick,
    /// 出站快照 → 每连接批量编码/压缩/发送。
    Sync,
}

impl Phase {
    /// 全部阶段，按执行顺序排列。
    pub const ALL: [Phase; 6] = [
        Phase::NetworkIngest,
        Phase::PreTick,
        Phase::Entities,
        Phase::BlockTicks,
        Phase::PostTick,
        Phase::Sync,
    ];

    /// 阶段在 [`Phase::ALL`] 中的下标。
    pub const fn index(self) -> usize {
        match self {
            Phase::NetworkIngest => 0,
            Phase::PreTick => 1,
            Phase::Entities => 2,
            Phase::BlockTicks => 3,
            Phase::PostTick => 4,
            Phase::Sync => 5,
        }
    }
}

/// 系统数据访问声明（用于后续自动并行冲突分析；当前保持声明顺序执行）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DataAccess {
    /// 只读资源/组件类型。
    pub reads: Vec<TypeId>,
    /// 读写资源/组件类型。
    pub writes: Vec<TypeId>,
}

impl DataAccess {
    /// 声明只读类型。
    pub fn read<T: 'static>(mut self) -> Self {
        self.reads.push(TypeId::of::<T>());
        self
    }

    /// 声明读写类型。
    pub fn write<T: 'static>(mut self) -> Self {
        self.writes.push(TypeId::of::<T>());
        self
    }

    /// 两个系统的数据访问是否冲突（任一方写且另一方读/写同一类型）。
    pub fn conflicts_with(&self, other: &Self) -> bool {
        self.writes
            .iter()
            .any(|w| other.writes.contains(w) || other.reads.contains(w))
            || other
                .writes
                .iter()
                .any(|w| self.reads.contains(w) || self.writes.contains(w))
    }
}

/// 延迟命令：在阶段末接收 [`SystemContext`] 并执行（可继续压入新命令）。
pub type DeferredCommand = Box<dyn FnOnce(&mut SystemContext) + Send>;

/// FIFO 延迟命令队列（确定性顺序）。
#[derive(Default)]
pub struct CommandQueue {
    commands: Vec<DeferredCommand>,
}

impl CommandQueue {
    /// 创建空队列。
    pub fn new() -> Self {
        Self::default()
    }

    /// 追加命令。
    pub fn push<F>(&mut self, command: F)
    where
        F: FnOnce(&mut SystemContext) + Send + 'static,
    {
        self.commands.push(Box::new(command));
    }

    /// 当前待执行命令数量。
    pub fn len(&self) -> usize {
        self.commands.len()
    }

    /// 是否为空。
    pub fn is_empty(&self) -> bool {
        self.commands.is_empty()
    }

    /// 清空未执行命令。
    pub fn clear(&mut self) {
        self.commands.clear();
    }
}

/// 系统执行上下文：当前 tick、阶段与延迟命令队列。
pub struct SystemContext {
    /// 当前 tick 编号（从 0 开始）。
    pub tick: u64,
    /// 当前阶段。
    pub phase: Phase,
    /// 阶段末待应用命令。
    pub commands: CommandQueue,
}

impl SystemContext {
    /// 创建上下文。
    pub fn new(tick: u64) -> Self {
        Self {
            tick,
            phase: Phase::NetworkIngest,
            commands: CommandQueue::new(),
        }
    }

    /// 应用当前全部延迟命令（阶段末调用）；命令执行期间新增的命令也会被 FIFO 处理。
    pub fn apply_commands(&mut self) -> usize {
        let mut applied = 0;
        loop {
            let batch = std::mem::take(&mut self.commands.commands);
            if batch.is_empty() {
                break;
            }
            for command in batch {
                command(self);
                applied += 1;
            }
        }
        applied
    }
}

/// 系统描述符：名称、数据访问声明、归属插件。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemDescriptor {
    /// 系统名（观测/调试用）。
    pub name: &'static str,
    /// 数据访问声明。
    pub access: DataAccess,
    /// 归属插件（内置系统为 `None`）。
    pub plugin: Option<PluginId>,
}

impl SystemDescriptor {
    /// 创建描述符。
    pub fn new(name: &'static str) -> Self {
        Self {
            name,
            access: DataAccess::default(),
            plugin: None,
        }
    }

    /// 设置数据访问声明。
    pub fn with_access(mut self, access: DataAccess) -> Self {
        self.access = access;
        self
    }

    /// 设置归属插件。
    pub fn with_plugin(mut self, plugin: PluginId) -> Self {
        self.plugin = Some(plugin);
        self
    }
}

/// 系统标识。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SystemId(u64);

impl SystemId {
    /// 原始编号。
    pub const fn raw(self) -> u64 {
        self.0
    }
}

/// 阶段系统契约：每个系统在一次阶段栅栏内处理整批数据。
pub trait System: Send {
    /// 执行一次。
    fn run(&mut self, ctx: &mut SystemContext);
}

struct FnSystem<F>(F);

impl<F> System for FnSystem<F>
where
    F: FnMut(&mut SystemContext) + Send,
{
    fn run(&mut self, ctx: &mut SystemContext) {
        (self.0)(ctx);
    }
}

struct SystemEntry {
    id: SystemId,
    descriptor: SystemDescriptor,
    system: Box<dyn System>,
}

/// 一次阶段执行统计。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PhaseRun {
    /// 执行的系统数量。
    pub systems: usize,
    /// 应用的延迟命令数量。
    pub commands: usize,
}

/// 一次完整 tick 执行统计。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TickReport {
    /// 执行的 tick 编号。
    pub tick: u64,
    /// 执行的系统数量。
    pub systems: usize,
    /// 应用的延迟命令数量。
    pub commands: usize,
    /// 总耗时。
    pub elapsed: Duration,
}

/// Tick 阶段调度器。
pub struct Scheduler {
    phases: [Vec<SystemEntry>; 6],
    next_id: u64,
    tick: u64,
}

impl Default for Scheduler {
    fn default() -> Self {
        Self::new()
    }
}

impl Scheduler {
    /// 创建空调度器。
    pub fn new() -> Self {
        Self {
            phases: std::array::from_fn(|_| Vec::new()),
            next_id: 1,
            tick: 0,
        }
    }

    /// 向指定阶段注册系统，按注册顺序执行。
    pub fn register(
        &mut self,
        phase: Phase,
        descriptor: SystemDescriptor,
        system: Box<dyn System>,
    ) -> SystemId {
        let id = SystemId(self.next_id);
        self.next_id += 1;
        self.phases[phase.index()].push(SystemEntry {
            id,
            descriptor,
            system,
        });
        id
    }

    /// 以闭包形式注册系统。
    pub fn register_fn<F>(
        &mut self,
        phase: Phase,
        descriptor: SystemDescriptor,
        run: F,
    ) -> SystemId
    where
        F: FnMut(&mut SystemContext) + Send + 'static,
    {
        self.register(phase, descriptor, Box::new(FnSystem(run)))
    }

    /// 指定阶段已注册系统数量。
    pub fn system_count(&self, phase: Phase) -> usize {
        self.phases[phase.index()].len()
    }

    /// 注销系统；返回是否找到并移除（插件禁用/失败回滚使用）。
    pub fn unregister(&mut self, id: SystemId) -> bool {
        for entries in &mut self.phases {
            if let Some(index) = entries.iter().position(|entry| entry.id == id) {
                entries.remove(index);
                return true;
            }
        }
        false
    }

    /// 按标识查找系统描述符。
    pub fn system_descriptor(&self, id: SystemId) -> Option<&SystemDescriptor> {
        self.phases
            .iter()
            .flat_map(|entries| entries.iter())
            .find(|entry| entry.id == id)
            .map(|entry| &entry.descriptor)
    }

    /// 已执行完成的 tick 数量。
    pub fn tick(&self) -> u64 {
        self.tick
    }

    /// 执行单个阶段：按注册顺序运行系统，随后应用该阶段延迟命令。
    pub fn run_phase(&mut self, phase: Phase, ctx: &mut SystemContext) -> PhaseRun {
        ctx.phase = phase;
        let mut systems = 0;
        for entry in &mut self.phases[phase.index()] {
            entry.system.run(ctx);
            systems += 1;
        }
        let commands = ctx.apply_commands();
        PhaseRun { systems, commands }
    }

    /// 按固定阶段顺序执行一次完整 tick。
    pub fn run_tick(&mut self, ctx: &mut SystemContext) -> TickReport {
        let started = Instant::now();
        ctx.tick = self.tick;
        let mut systems = 0;
        let mut commands = 0;
        for phase in Phase::ALL {
            let run = self.run_phase(phase, ctx);
            systems += run.systems;
            commands += run.commands;
        }
        let tick = self.tick;
        self.tick += 1;
        TickReport {
            tick,
            systems,
            commands,
            elapsed: started.elapsed(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[test]
    fn phases_run_in_order_and_commands_apply_at_phase_end() {
        let log = Arc::new(Mutex::new(Vec::new()));
        let mut scheduler = Scheduler::new();
        let log_a = log.clone();
        scheduler.register_fn(
            Phase::Entities,
            SystemDescriptor::new("entities"),
            move |ctx| {
                log_a.lock().unwrap().push(format!("system:{}", ctx.tick));
                let log_cmd = log_a.clone();
                ctx.commands.push(move |_| {
                    log_cmd.lock().unwrap().push("command".to_string());
                });
            },
        );
        let log_b = log.clone();
        scheduler.register_fn(
            Phase::PostTick,
            SystemDescriptor::new("post"),
            move |_| log_b.lock().unwrap().push("post".to_string()),
        );

        let mut ctx = SystemContext::new(0);
        let report = scheduler.run_tick(&mut ctx);
        assert_eq!(report.tick, 0);
        assert_eq!(report.systems, 2);
        assert_eq!(report.commands, 1);
        assert_eq!(
            *log.lock().unwrap(),
            vec!["system:0", "command", "post"]
        );
        assert_eq!(scheduler.tick(), 1);
    }

    #[test]
    fn data_access_conflict_detection() {
        struct A;
        struct B;
        let write_a = DataAccess::default().write::<A>();
        let read_a = DataAccess::default().read::<A>();
        let write_b = DataAccess::default().write::<B>();
        assert!(write_a.conflicts_with(&read_a));
        assert!(write_a.conflicts_with(&write_a));
        assert!(!write_a.conflicts_with(&write_b));
    }
}
