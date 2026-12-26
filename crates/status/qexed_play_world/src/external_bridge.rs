//! 宿主与外部事件插件的中性桥接层。
//!
//! 服务端只通过 `CoreSdk::call_remote` 调用进程插件提供的粗粒度批量方法：
//! 未安装任何外部桥接时零开销返回空动作，保持默认原版行为与 54 协议矩阵不变。
//! 本模块不包含任何具体插件实现或第三方存储依赖。

use std::sync::{Mutex, OnceLock};

pub use qexed_plugin_api::{ExternalAction, ExternalEvent, ExternalPlayer, ExternalPose};

use qexed_plugin_api::{ActionBatch, DISPATCH_METHOD, EventBatch, PLAY_EVENTS_SERVICE};
use qexed_sdk_core::CoreSdk;

struct Bridge {
    core: CoreSdk,
    service: String,
}

static BRIDGE: OnceLock<Mutex<Option<Bridge>>> = OnceLock::new();

fn slot() -> &'static Mutex<Option<Bridge>> {
    BRIDGE.get_or_init(|| Mutex::new(None))
}

/// 注册外部事件服务（由 `qexed_play_plugin` 在服务启动时按清单发现调用）。
pub fn install(core: CoreSdk, service: Option<&str>) -> bool {
    let name = service
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(PLAY_EVENTS_SERVICE)
        .to_string();
    if core.remote_service(&name).is_err() {
        return false;
    }
    if let Ok(mut guard) = slot().lock() {
        *guard = Some(Bridge { core, service: name });
        true
    } else {
        false
    }
}

/// 卸载外部事件桥接。
pub fn uninstall() {
    if let Ok(mut guard) = slot().lock() {
        *guard = None;
    }
}

/// 是否安装了外部事件桥接。
pub fn has_sink() -> bool {
    slot()
        .lock()
        .ok()
        .is_some_and(|guard| guard.is_some())
}

/// 派发单条事件并取回插件动作；未安装桥接时返回空列表。
pub fn dispatch(event: ExternalEvent) -> Vec<ExternalAction> {
    dispatch_batch(vec![event])
}

/// 批量派发事件（冷路径，单次跨进程往返，受进程插件超时约束）。
pub fn dispatch_batch(events: Vec<ExternalEvent>) -> Vec<ExternalAction> {
    if events.is_empty() {
        return Vec::new();
    }
    let bridge = slot().lock().ok().and_then(|guard| {
        guard.as_ref().map(|b| (b.core.clone(), b.service.clone()))
    });
    let Some((core, service)) = bridge else {
        return Vec::new();
    };
    let payload = EventBatch { events }.to_json();
    match core.call_remote(&service, DISPATCH_METHOD, &payload) {
        Ok(bytes) => ActionBatch::from_json(&bytes)
            .map(|batch| batch.actions)
            .unwrap_or_default(),
        Err(err) => {
            log::warn!("[qexed_play_world] external event bridge `{service}` failed: {err}");
            Vec::new()
        }
    }
}

/// 供进程插件侧复用的服务名常量。
pub const DEFAULT_SERVICE: &str = PLAY_EVENTS_SERVICE;

/// 便于类型别名兼容的辅助构造（不引入具体插件概念）。
pub type Event = ExternalEvent;
pub type Action = ExternalAction;
pub type Player = qexed_plugin_api::ExternalPlayer;
pub type Pose = qexed_plugin_api::ExternalPose;
