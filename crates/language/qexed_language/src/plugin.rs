//! 静态内置多语言插件 `qexed.language`（MIT，`runtime = "static"`，`net = false`）。
//!
//! 在 `Plugin::on_register` 中通过 `ctx.provide` 注册 [`dyn LanguageService`]
//! （同时以 [`LocalLanguageService`] 具体类型提供），并订阅核心定向推送的
//! `PluginConfigRead`（`"language"`）以同步 `language` 配置；`on_cleanup` 时
//! 回滚运行期语言表、当前语言与客户端语言桥接，内核亦会自动移除已提供服务。

use std::sync::Arc;

use qexed_kernel::{KernelError, Plugin, PluginConfigRead, PluginContext, PluginManifest};
use serde_json::Value;

use crate::service::{CONFIG_NAME, LanguageService, LocalLanguageService};
use crate::global_service;

/// 插件 id（与 `plugin.toml` 一致）。
pub const PLUGIN_ID: &str = "qexed.language";

/// 内置多语言插件：只做本地/内存多语言查询与翻译，不访问网络。
pub struct QexedLanguagePlugin {
    service: Arc<LocalLanguageService>,
}

impl Default for QexedLanguagePlugin {
    fn default() -> Self {
        Self::new()
    }
}

impl QexedLanguagePlugin {
    /// 插件 id（与 [`PLUGIN_ID`] / `plugin.toml` 一致）。
    pub const ID: &'static str = PLUGIN_ID;

    /// 使用进程全局语言服务构造（宿主应优先使用此构造，`set_locale` 会同步
    /// `qexed_language::t` 与 `qexed_log` 日志前缀）。
    #[must_use]
    pub fn new() -> Self {
        Self {
            service: global_service().clone(),
        }
    }

    /// 注入独立语言服务实例（测试或隔离宿主使用）。
    #[must_use]
    pub fn with_service(service: Arc<LocalLanguageService>) -> Self {
        Self { service }
    }

    /// 当前插件持有的语言服务句柄。
    #[must_use]
    pub fn service(&self) -> Arc<LocalLanguageService> {
        self.service.clone()
    }

    /// 内嵌清单（来自本 crate 的 `plugin.toml`）。
    #[must_use]
    pub fn manifest() -> PluginManifest {
        PluginManifest::parse_toml(include_str!("../plugin.toml"))
            .expect("embedded qexed_language manifest is valid")
    }

    fn apply_config_json(service: &LocalLanguageService, json: &str) {
        let Ok(value) = serde_json::from_str::<Value>(json) else {
            log::warn!(target: "qexed_language", "invalid PluginConfigRead JSON for `language`");
            return;
        };
        if value.get("enable").and_then(Value::as_bool) == Some(false) {
            return;
        }
        if let Some(language) = value.get("language").and_then(Value::as_str) {
            service.set_locale(language);
        }
    }
}

impl Plugin for QexedLanguagePlugin {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        ctx.provide::<dyn LanguageService>(self.service.clone())?;
        ctx.provide::<LocalLanguageService>(self.service.clone())?;

        let service = self.service.clone();
        let config_service = service.clone();
        ctx.subscribe_config_read(move |event: &mut PluginConfigRead| {
            if event.plugin_id != PLUGIN_ID || event.name != CONFIG_NAME {
                return;
            }
            if let Some(err) = &event.error {
                log::warn!(target: "qexed_language", "config read failed: {err}");
                return;
            }
            if let Some(json) = &event.content {
                Self::apply_config_json(&config_service, json);
            }
        });
        if let Some(Some(json)) = ctx.cached_config(CONFIG_NAME) {
            Self::apply_config_json(&self.service, &json);
        }
        ctx.request_config_read(CONFIG_NAME);

        ctx.on_cleanup(move || {
            service.reset();
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_declares_static_builtin_without_network() {
        let manifest = QexedLanguagePlugin::manifest();
        assert_eq!(manifest.id, PLUGIN_ID);
        assert_eq!(manifest.runtime, qexed_kernel::PluginRuntime::Static);
        assert!(!manifest.capabilities.net);
        assert!(manifest.provides.services.iter().any(|s| s == "qexed.language"));
    }

    #[test]
    fn config_json_updates_locale_and_respects_enable_flag() {
        let service = Arc::new(LocalLanguageService::new());
        QexedLanguagePlugin::apply_config_json(&service, r#"{"enable":true,"language":"en_us"}"#);
        assert_eq!(service.current_locale(), "en_us");
        QexedLanguagePlugin::apply_config_json(&service, r#"{"enable":false,"language":"zh-CN"}"#);
        assert_eq!(service.current_locale(), "en_us");
        QexedLanguagePlugin::apply_config_json(&service, r#"{"enable":true,"language":"zh_cn"}"#);
        assert_eq!(service.current_locale(), "zh-CN");
    }
}
