//! 统一内部事件（冷事件总线 [`crate::EventBus`] 的类型化事件）。
//!
//! 这些事件由 `qexed_plugin::HookRegistry` 在连接生命周期节点发布，供 T0/T1/T2
//! 插件通过 `PluginContext::subscribe_cold` 订阅；与阶段钩子（`qexed_status::StatusHooks`
//! 等）的分工：
//! - **阶段钩子**：需要读写协议/流程数据的扩展点（改写 JSON、拒绝登录、追加帧）；
//! - **统一事件**：只读观测与跨插件协作（统计、日志、审计、触发器）。
//!
//! 本模块只依赖标准库，保持内核不依赖具体协议 crate。

use std::net::SocketAddr;

use crate::event::Event;

/// 连接建立（开始读取握手前）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionOpened {
    /// 对端地址。
    pub peer: SocketAddr,
}

impl Event for ConnectionOpened {}

/// 收到 `minecraft:intention` 握手后。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandshakeReceived {
    /// 对端地址。
    pub peer: SocketAddr,
    /// 客户端协议号。
    pub protocol: i32,
    /// 下一状态（1=Status，2=Login，3=Transfer）。
    pub next_state: i32,
}

impl Event for HandshakeReceived {}

/// 连接关闭（成功或失败）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionClosed {
    /// 对端地址。
    pub peer: SocketAddr,
}

impl Event for ConnectionClosed {}

/// 登录成功（已产出 `LoginOutcome` 前）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginSucceeded {
    /// 客户端协议号。
    pub protocol: i32,
}

impl Event for LoginSucceeded {}

/// 登录失败（已尽力发送 `login_disconnect`）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginFailed {
    /// 客户端协议号。
    pub protocol: i32,
    /// 失败原因文本。
    pub reason: String,
}

impl Event for LoginFailed {}

/// 进入 Play 阶段（基线帧发送前）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayEntered {
    /// 客户端协议号。
    pub protocol: i32,
}

impl Event for PlayEntered {}

/// 离开 Play 阶段（连接结束/超时/错误）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayExited {
    /// 客户端协议号。
    pub protocol: i32,
}

impl Event for PlayExited {}

/// 服务器完成一次实时 tick（调度器全部阶段执行后发布；`tick` 从 0 递增）。
///
/// 由服务端实时循环（默认 20 TPS）每个 tick 发布一次；订阅者应快速返回，
/// 重计算放到阶段系统或引擎插件中（热路径不逐实体走冷事件）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TickEvent {
    /// 本次完成的 tick 编号（与 [`SystemContext::tick`](crate::SystemContext) 一致）。
    pub tick: u64,
}

impl Event for TickEvent {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::{EventBus, EventPriority};
    use std::sync::{Arc, Mutex};

    #[test]
    fn lifecycle_events_publish_through_cold_event_bus() {
        let bus = EventBus::new();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let seen_open = seen.clone();
        bus.subscribe::<ConnectionOpened, _>(EventPriority::Normal, move |event| {
            seen_open.lock().unwrap().push(format!("open:{}", event.peer));
        });
        let seen_handshake = seen.clone();
        bus.subscribe::<HandshakeReceived, _>(EventPriority::Normal, move |event| {
            seen_handshake
                .lock()
                .unwrap()
                .push(format!("handshake:{}:{}", event.protocol, event.next_state));
        });
        let seen_login = seen.clone();
        bus.subscribe::<LoginFailed, _>(EventPriority::Normal, move |event| {
            seen_login
                .lock()
                .unwrap()
                .push(format!("login_failed:{}:{}", event.protocol, event.reason));
        });

        let peer: SocketAddr = "127.0.0.1:25565".parse().unwrap();
        let mut open = ConnectionOpened { peer };
        let mut handshake = HandshakeReceived {
            peer,
            protocol: 779,
            next_state: 2,
        };
        let mut failed = LoginFailed {
            protocol: 779,
            reason: "denied".to_string(),
        };
        assert_eq!(bus.publish(&mut open), 1);
        assert_eq!(bus.publish(&mut handshake), 1);
        assert_eq!(bus.publish(&mut failed), 1);
        assert_eq!(
            *seen.lock().unwrap(),
            vec![
                "open:127.0.0.1:25565".to_string(),
                "handshake:779:2".to_string(),
                "login_failed:779:denied".to_string(),
            ]
        );
    }

    #[test]
    fn live_tick_runs_systems_then_publishes_tick_event() {
        use crate::plugin::KernelShared;
        use crate::schedule::{Phase, SystemContext, SystemDescriptor};

        let shared = KernelShared::new(".");
        let system_ticks = Arc::new(Mutex::new(Vec::new()));
        let system_ticks_clone = system_ticks.clone();
        shared.register_system_fn(
            Phase::Entities,
            SystemDescriptor::new("test.sys"),
            move |ctx: &mut SystemContext| {
                system_ticks_clone.lock().unwrap().push(ctx.tick);
            },
        );
        let event_ticks = Arc::new(Mutex::new(Vec::new()));
        let event_ticks_clone = event_ticks.clone();
        shared
            .events()
            .subscribe::<TickEvent, _>(EventPriority::Normal, move |event| {
                event_ticks_clone.lock().unwrap().push(event.tick);
            });

        let first = shared.run_live_tick();
        let second = shared.run_live_tick();
        assert_eq!((first.tick, second.tick), (0, 1));
        assert_eq!(first.systems, 1);
        assert_eq!(*system_ticks.lock().unwrap(), vec![0, 1]);
        assert_eq!(*event_ticks.lock().unwrap(), vec![0, 1]);
        assert_eq!(shared.scheduler_tick(), 2);
    }
}
