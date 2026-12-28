//! `qexed_kernel::Plugin` 实现与 `qexed_sdk_core::RemoteService` 契约。

use std::sync::Arc;
use std::time::Duration;

use qexed_kernel::{Event, KernelError, Plugin, PluginContext};
use qexed_plugin_api::{ActionBatch, DISPATCH_METHOD, EventBatch};
use qexed_sdk_core::{CoreSdk, RemoteService};

use crate::config::{PLUGIN_ID, SERVICE_NAME};
use crate::process::{JvmBridgeConfig, JvmBridgeProcess};

/// JVM 桥主动推送到宿主内核冷事件总线的事件。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BukkitBridgePushEvent {
    /// 来源插件 id。
    pub plugin: String,
    /// 事件名（UTF-8）。
    pub event: String,
    /// 事件负载（双方约定）。
    pub payload: Vec<u8>,
}

impl Event for BukkitBridgePushEvent {}

/// 注册到 `CoreSdk` 的远程服务：`dispatch` / `describe` / `notify("reload")`。
#[derive(Debug, Clone)]
pub struct BukkitBridgeService {
    process: Arc<JvmBridgeProcess>,
}

impl BukkitBridgeService {
    /// 以共享进程句柄构造服务。
    #[must_use]
    pub const fn new(process: Arc<JvmBridgeProcess>) -> Self {
        Self { process }
    }

    /// 共享 JVM 桥进程句柄（供健康检查/观测）。
    #[must_use]
    pub fn process(&self) -> &Arc<JvmBridgeProcess> {
        &self.process
    }
}

impl RemoteService for BukkitBridgeService {
    fn call(&self, method: &str, payload: &[u8]) -> Result<Vec<u8>, String> {
        match method {
            DISPATCH_METHOD => {
                // 严格校验宿主中性 EventBatch/ActionBatch JSON 口径，避免非法帧进入 Java 侧。
                EventBatch::from_json(payload)?;
                let response = self.process.call(DISPATCH_METHOD, payload)?;
                ActionBatch::from_json(&response)?;
                Ok(response)
            }
            "describe" => {
                let methods = self.process.describe()?;
                serde_json::to_vec(&methods).map_err(|err| format!("encode describe: {err}"))
            }
            other => self.process.call(other, payload),
        }
    }

    fn notify(&self, event: &str, payload: &[u8]) -> Result<(), String> {
        if event == "reload" {
            log::info!("qexed_bukkit_host reload requested; restarting JVM bridge");
            self.process.restart();
            return Ok(());
        }
        self.process.notify(event, payload)
    }

    fn methods(&self) -> Vec<String> {
        let mut methods = self.process.describe().unwrap_or_default();
        for name in [DISPATCH_METHOD, "describe"] {
            if !methods.iter().any(|existing| existing == name) {
                methods.push(name.to_string());
            }
        }
        methods
    }
}

#[derive(Debug, Clone)]
pub struct BukkitBridgePlugin {
    process: Arc<JvmBridgeProcess>,
}

impl BukkitBridgePlugin {
    /// 从 `<QEXED_ROOT>` 解析启动配置。
    #[must_use]
    pub fn new(root: &std::path::Path) -> Self {
        Self::from_config(JvmBridgeConfig::from_root(root))
    }

    /// 按显式配置与请求超时构造插件实例（子进程在 `on_register` 健康检查时惰性启动）。
    #[must_use]
    pub fn with_timeout(config: JvmBridgeConfig, timeout: Duration) -> Self {
        Self {
            process: Arc::new(JvmBridgeProcess::new(config).with_timeout(timeout)),
        }
    }

    /// 按显式配置构造插件实例（子进程在 `on_register` 健康检查时惰性启动）。
    #[must_use]
    pub fn from_config(config: JvmBridgeConfig) -> Self {
        Self {
            process: Arc::new(JvmBridgeProcess::new(config)),
        }
    }

    /// 共享 JVM 桥进程句柄（供健康检查/测试）。
    #[must_use]
    pub const fn process(&self) -> &Arc<JvmBridgeProcess> {
        &self.process
    }

    /// 构造对外的远程服务句柄。
    #[must_use]
    pub fn service(&self) -> BukkitBridgeService {
        BukkitBridgeService::new(self.process.clone())
    }
}

impl Plugin for BukkitBridgePlugin {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        let id = ctx.id().clone();
        let core = ctx.require::<CoreSdk>()?;
        // 健康检查：子进程不可用时只返回错误，不替换任何主引擎、不拖垮宿主。
        self.process.ping().map_err(|err| {
            KernelError::Plugin(format!(
                "bukkit bridge `{id}` ping failed ({}): {err}",
                self.process.config().launch.describe()
            ))
        })?;
        let service = Arc::new(self.service());
        let remote: Arc<dyn RemoteService> = service.clone();
        core.register_remote_service(&id, id.to_string(), remote.clone())?;
        if let Err(err) = core.register_remote_service(&id, SERVICE_NAME.to_string(), remote) {
            core.unregister_remote_service(&id.to_string());
            return Err(KernelError::Plugin(format!(
                "register remote service `{SERVICE_NAME}`: {err}"
            )));
        }
        let events = ctx.events().clone();
        let plugin_id = PLUGIN_ID.to_string();
        self.process.set_push_handler(move |event, payload| {
            let mut pushed = BukkitBridgePushEvent {
                plugin: plugin_id.clone(),
                event: event.to_string(),
                payload: payload.to_vec(),
            };
            events.publish(&mut pushed);
        });
        log::info!(
            "qexed_bukkit_host registered service `{SERVICE_NAME}` via {}",
            self.process.config().launch.describe()
        );
        let cleanup_core = core;
        let cleanup_process = self.process.clone();
        ctx.on_cleanup(move || {
            cleanup_core.unregister_remote_service(SERVICE_NAME);
            cleanup_core.unregister_remote_service(&id.to_string());
            cleanup_process.shutdown();
        });
        Ok(())
    }

    fn on_unload(&mut self, _ctx: &mut PluginContext) -> Result<(), KernelError> {
        self.process.shutdown();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn plugin_constructs_service_without_spawning() {
        let config = JvmBridgeConfig::from_root(Path::new("D:/nonexistent-qexed"));
        let plugin = BukkitBridgePlugin::from_config(config);
        assert_eq!(plugin.process().child_id(), None);
        assert_eq!(plugin.service().process().crash_count(), 0);
    }

    #[test]
    fn service_validates_dispatch_json_before_forwarding() {
        let config = JvmBridgeConfig::from_root(Path::new("D:/nonexistent-qexed"));
        let service = BukkitBridgePlugin::from_config(config).service();
        let err = RemoteService::call(&service, DISPATCH_METHOD, b"not json")
            .expect_err("invalid EventBatch JSON must be rejected");
        assert!(err.contains("invalid event batch"));
    }

    #[test]
    fn notify_reload_never_panics_without_child() {
        let config = JvmBridgeConfig::from_root(Path::new("D:/nonexistent-qexed"));
        let service = BukkitBridgePlugin::from_config(config).service();
        assert!(RemoteService::notify(&service, "reload", b"{}").is_ok());
    }
}
