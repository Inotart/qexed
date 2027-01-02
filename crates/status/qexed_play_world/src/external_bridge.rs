//! 宿主与外部事件插件的中性桥接层。
//!
//! 服务端只通过 `CoreSdk::call_remote` 调用进程插件提供的粗粒度批量方法：
//! 未安装任何外部桥接时零开销返回空动作，保持默认原版行为与 54 协议矩阵不变。
//! 本模块不包含任何具体插件实现或第三方存储依赖。
//!
//! # 绑定模式
//!
//! - **单 sink（默认）**：`install(core, service)` 或 `QEXED_PLAY_EVENT_SERVICE`
//!   保持原有语义不变：进程级唯一 `Bridge`，`install` 覆盖既有 sink，无效服务名
//!   返回 `false` 且不覆盖，一次 `dispatch_batch` 对应一次 `call_remote`。
//! - **多消费者扇出（opt-in）**：`install_fanout_bridge` / `add_sink` 或
//!   `QEXED_PLAY_EVENT_SERVICES`（逗号分隔服务名，顺序即派发优先级）。
//!   每个服务名的合法性由 `CoreSdk::remote_service` 校验；无效服务名只记录一次
//!   `log::warn!` 并跳过，不破坏已绑定 sinks。若全部无效则保持原有绑定不变并返回
//!   `false`。`uninstall` / `clear` 清理全部绑定（含去重/告警记录）。
//!
//! # 扇出语义（确定性）
//!
//! 对输入 `EventBatch` 中的每条事件按原顺序、对每个 sink 按绑定顺序依次派发
//! `EventBatch { events: vec![event] }`，并把各 sink 的 `ActionBatch` 按
//! 「事件顺序 → sink 顺序」追加合并。单个 sink 调用失败或响应非法只告警并视作空动作，
//! 不影响其他 sink。
//!
//! **拒绝哨兵 / 短路规则**：若某个 sink 对同一事件返回拒绝哨兵，则立即短路后续
//! sink（仅保留该 sink 的动作），避免重复处理，例如 ACL 拒绝 `/gamemode` 后不再
//! 交给大厅插件：
//! 1. 显式哨兵：任意 `ExternalAction::SystemMessage` 以 [`FANOUT_REJECT_PREFIX`]
//!    开头，表示「本事件已拒绝/已短路」；宿主剥离前缀后保留其余动作。
//! 2. 隐式哨兵：`ExternalEvent::Command` 与 `ExternalEvent::Chat` 事件上，任意
//!    非空 `ActionBatch` 即视作已处理/拒绝哨兵。这与 `PlayWorld` 现有语义一致
//!    （命令/聊天事件只要外部插件返回动作，就不再执行内置命令/默认广播）。
//! 3. 其他事件（如 `PlayerJoin`）不因普通动作短路，所有 sink 的动作按序合并；
//!    需要短路时应使用 [`FANOUT_REJECT_PREFIX`] 显式哨兵。
//!
//! 因此权限/过滤类服务应排在 `QEXED_PLAY_EVENT_SERVICES` 前面，例如
//! `QEXED_PLAY_EVENT_SERVICES=qexed.lobby.acl.native,qexed.lobby.native`。

use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};

pub use qexed_plugin_api::{
    BlockDropItem, BlockDropPosition, ExternalAction, ExternalEvent, ExternalPlayer, ExternalPose,
};

use qexed_plugin_api::{ActionBatch, DISPATCH_METHOD, EventBatch, PLAY_EVENTS_SERVICE};
use qexed_sdk_core::CoreSdk;

/// 扇出显式拒绝哨兵前缀：外部插件可在 `SystemMessage` 前附加该标记以短路后续 sink。
pub const FANOUT_REJECT_PREFIX: &str = "\u{1}qexed.fanout.reject:";

#[derive(Clone)]
struct Bridge {
    core: CoreSdk,
    service: String,
}

#[derive(Default)]
struct BridgeState {
    sinks: Vec<Bridge>,
    /// `true` 表示按扇出语义派发（即便只有一个 sink）；`false` 为兼容的单 sink 模式。
    fanout: bool,
    /// 已告警过的无效服务名，避免重复报错。
    warned: HashSet<String>,
}

impl BridgeState {
    fn has_sinks(&self) -> bool {
        !self.sinks.is_empty()
    }

    fn bound_services(&self) -> Vec<String> {
        self.sinks.iter().map(|bridge| bridge.service.clone()).collect()
    }
}

static BRIDGE: OnceLock<Mutex<BridgeState>> = OnceLock::new();

#[cfg(test)]
static TEST_HANDLER: OnceLock<
    Mutex<Option<std::sync::Arc<dyn Fn(ExternalEvent) -> Vec<ExternalAction> + Send + Sync>>>,
> = OnceLock::new();

/// 仅单元测试用的事件注入：绕过跨进程桥接直接返回插件动作。
#[cfg(test)]
pub fn install_test_handler(
    handler: impl Fn(ExternalEvent) -> Vec<ExternalAction> + Send + Sync + 'static,
) {
    let slot = TEST_HANDLER.get_or_init(|| Mutex::new(None));
    *slot.lock().unwrap_or_else(|e| e.into_inner()) =
        Some(std::sync::Arc::new(handler));
}

#[cfg(test)]
pub fn clear_test_handler() {
    if let Some(slot) = TEST_HANDLER.get() {
        *slot.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

fn slot() -> &'static Mutex<BridgeState> {
    BRIDGE.get_or_init(|| Mutex::new(BridgeState::default()))
}

fn warn_invalid_service(state: &mut BridgeState, name: &str) {
    if state.warned.insert(name.to_string()) {
        log::warn!("[qexed_play_world] external event bridge `{name}` is not registered; skipped");
    }
}

/// 注册外部事件服务（由 `qexed_play_plugin` 在服务启动时按清单发现调用）。
/// 覆盖既有 sink 并回到单 sink 模式；无效服务名返回 `false` 且不覆盖。
pub fn install(core: CoreSdk, service: Option<&str>) -> bool {
    let name = service
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(PLAY_EVENTS_SERVICE)
        .to_string();
    if core.remote_service(&name).is_err() {
        return false;
    }
    let mut guard = slot().lock().unwrap_or_else(|e| e.into_inner());
    guard.sinks = vec![Bridge { core, service: name }];
    guard.fanout = false;
    true
}

/// 安装 opt-in 多消费者扇出桥接，按 `services` 顺序绑定全部合法服务名。
///
/// 重复服务名去重；无效服务名只告警一次并跳过。全部无效时返回 `false` 且不改动
/// 已绑定 sinks；至少一个合法时以合法子集替换既有绑定并启用扇出模式。
pub fn install_fanout_bridge<S: AsRef<str>>(core: &CoreSdk, services: &[S]) -> bool {
    let mut guard = slot().lock().unwrap_or_else(|e| e.into_inner());
    let mut sinks = Vec::new();
    for raw in services {
        let name = raw.as_ref().trim();
        if name.is_empty() || sinks.iter().any(|bridge: &Bridge| bridge.service == name) {
            continue;
        }
        if core.remote_service(name).is_err() {
            warn_invalid_service(&mut guard, name);
            continue;
        }
        sinks.push(Bridge {
            core: core.clone(),
            service: name.to_string(),
        });
    }
    if sinks.is_empty() {
        return false;
    }
    guard.sinks = sinks;
    guard.fanout = true;
    true
}

/// 追加一个消费者到现有桥接（单 sink 会升级为扇出，既有 sink 保持在前）。
/// 服务名已绑定时视为成功且不改变顺序；无效服务名只告警一次并返回 `false`。
pub fn add_sink(core: &CoreSdk, service: &str) -> bool {
    let name = service.trim();
    if name.is_empty() {
        return false;
    }
    let mut guard = slot().lock().unwrap_or_else(|e| e.into_inner());
    if guard.sinks.iter().any(|bridge| bridge.service == name) {
        return true;
    }
    if core.remote_service(name).is_err() {
        warn_invalid_service(&mut guard, name);
        return false;
    }
    guard.sinks.push(Bridge {
        core: core.clone(),
        service: name.to_string(),
    });
    guard.fanout = true;
    true
}

/// 卸载外部事件桥接（清理全部 sinks 与告警记录）。
pub fn uninstall() {
    let mut guard = slot().lock().unwrap_or_else(|e| e.into_inner());
    *guard = BridgeState::default();
}

/// 清理全部桥接状态（`uninstall` 的别名，测试环境同时清理测试 handler）。
pub fn clear() {
    uninstall();
    #[cfg(test)]
    clear_test_handler();
}

/// 当前是否安装了外部事件桥接。
pub fn has_sink() -> bool {
    #[cfg(test)]
    if TEST_HANDLER
        .get()
        .and_then(|slot| slot.lock().ok())
        .is_some_and(|guard| guard.is_some())
    {
        return true;
    }
    slot()
        .lock()
        .ok()
        .is_some_and(|guard| guard.has_sinks())
}

/// 当前是否处于多消费者扇出模式。
pub fn is_fanout() -> bool {
    slot()
        .lock()
        .ok()
        .is_some_and(|guard| guard.fanout && guard.has_sinks())
}

/// 按绑定顺序返回已绑定的服务名（未安装时为空）。
pub fn bound_services() -> Vec<String> {
    slot()
        .lock()
        .ok()
        .map(|guard| guard.bound_services())
        .unwrap_or_default()
}

/// 派发单条事件并取回插件动作；未安装桥接时返回空列表。
pub fn dispatch(event: ExternalEvent) -> Vec<ExternalAction> {
    dispatch_batch(vec![event])
}

/// 批量派发事件（冷路径，单次跨进程往返，受进程插件超时约束）。
/// 扇出模式下按单事件顺序依次派发各 sink，以保证拒绝哨兵的短路语义确定。
pub fn dispatch_batch(events: Vec<ExternalEvent>) -> Vec<ExternalAction> {
    if events.is_empty() {
        return Vec::new();
    }
    #[cfg(test)]
    {
        let handler = TEST_HANDLER
            .get()
            .and_then(|slot| slot.lock().ok())
            .and_then(|guard| guard.clone());
        if let Some(handler) = handler {
            return events.into_iter().flat_map(|event| handler(event)).collect();
        }
    }
    let (fanout, sinks) = {
        let guard = slot().lock().unwrap_or_else(|e| e.into_inner());
        (guard.fanout, guard.sinks.clone())
    };
    if fanout {
        return dispatch_fanout(&sinks, events);
    }
    let Some(bridge) = sinks.first() else {
        return Vec::new();
    };
    call_sink(bridge, events)
}

fn call_sink(bridge: &Bridge, events: Vec<ExternalEvent>) -> Vec<ExternalAction> {
    let service = &bridge.service;
    let payload = EventBatch { events }.to_json();
    match bridge.core.call_remote(service, DISPATCH_METHOD, &payload) {
        Ok(bytes) => ActionBatch::from_json(&bytes)
            .map(|batch| batch.actions)
            .unwrap_or_default(),
        Err(err) => {
            log::warn!("[qexed_play_world] external event bridge `{service}` failed: {err}");
            Vec::new()
        }
    }
}

fn dispatch_fanout(sinks: &[Bridge], events: Vec<ExternalEvent>) -> Vec<ExternalAction> {
    let mut actions = Vec::new();
    for event in events {
        let is_command_or_chat = matches!(
            event,
            ExternalEvent::Command { .. } | ExternalEvent::Chat { .. }
        );
        for sink in sinks {
            let batch = call_sink(sink, vec![event.clone()]);
            let (short_circuit, cleaned) = classify_sink_batch(&batch, is_command_or_chat);
            actions.extend(cleaned);
            if short_circuit {
                break;
            }
        }
    }
    actions
}

/// 返回 `(是否短路后续 sink, 剥离显式标记后的动作)`。
fn classify_sink_batch(
    batch: &[ExternalAction],
    is_command_or_chat: bool,
) -> (bool, Vec<ExternalAction>) {
    let mut rejected = false;
    let mut actions = Vec::with_capacity(batch.len());
    for action in batch {
        match action {
            ExternalAction::SystemMessage(msg)
                if let Some(rest) = msg.strip_prefix(FANOUT_REJECT_PREFIX) =>
            {
                rejected = true;
                if !rest.is_empty() {
                    actions.push(ExternalAction::SystemMessage(rest.to_string()));
                }
            }
            other => actions.push(other.clone()),
        }
    }
    (
        rejected || (is_command_or_chat && !batch.is_empty()),
        actions,
    )
}

/// 供进程插件侧复用的服务名常量。
pub const DEFAULT_SERVICE: &str = PLAY_EVENTS_SERVICE;

/// 便于类型别名兼容的辅助构造（不引入具体插件概念）。
pub type Event = ExternalEvent;
pub type Action = ExternalAction;
pub type Player = qexed_plugin_api::ExternalPlayer;
pub type Pose = qexed_plugin_api::ExternalPose;
