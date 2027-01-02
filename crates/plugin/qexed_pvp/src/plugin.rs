//! 静态内建战斗插件 `qexed_pvp`（MIT，`id = "qexed.pvp"`）。
//!
//! 配置由核心通过 [`qexed_kernel::PluginConfigRead`] 定向推送规范化 JSON，
//! 本插件只经 `serde_json` 反序列化并更新共享配置句柄，不直接读/写配置文件；
//! 需要保存时发布 [`qexed_kernel::PluginConfigSave`]（见 [`crate::config::publish_config_save`]）。
//!
//! 在 `Plugin::on_register` 中：
//! - 通过 `ctx.provide` 提供 [`PvpHookRegistry`]（若已有则复用），
//!   并以 `register_default` 注册 [`DefaultPvpHook`] 作为兜底；
//! - 订阅核心 `PluginConfigRead` 并挂接 `ctx.on_cleanup` 回滚；
//! - 第三方插件通过 [`PvpHookRegistry::install`] 注册 [`PvpHook`] 顶替战斗计算，
//!   注销/禁用后默认实现自动恢复。

use std::sync::{Arc, RwLock};

use qexed_kernel::{KernelError, Plugin, PluginContext, PluginManifest, PluginId};

use crate::config::{PvpConfig, PvpConfigHandle, subscribe_config_read};
use crate::hook::{DefaultPvpHook, PvpHook, PvpHookRegistry};

/// 默认内建战斗插件（MIT）。
pub struct QexedPvpPlugin {
    /// `None` 表示使用默认配置并等待核心 `PluginConfigRead` 推送；
    /// `Some` 用于显式注入（测试或无核心配置宿主的嵌入场景）。
    initial_config: Option<PvpConfig>,
    /// 与 [`DefaultPvpHook`] 共享的运行时配置句柄。
    config: PvpConfigHandle,
}

impl Default for QexedPvpPlugin {
    fn default() -> Self {
        Self::new()
    }
}

impl QexedPvpPlugin {
    /// 插件 id（与 [`crate::PLUGIN_ID`] / `plugin.toml` 一致）。
    pub const ID: &'static str = crate::PLUGIN_ID;

    /// 使用默认配置创建插件；启用后由核心 `PluginConfigRead` 事件更新。
    #[must_use]
    pub fn new() -> Self {
        Self {
            initial_config: None,
            config: Arc::new(RwLock::new(PvpConfig::default())),
        }
    }

    /// 使用显式配置创建插件（仍会响应后续核心配置事件）。
    #[must_use]
    pub fn with_config(config: PvpConfig) -> Self {
        let shared = Arc::new(RwLock::new(config.clone()));
        Self {
            initial_config: Some(config),
            config: shared,
        }
    }

    /// 共享运行时配置句柄（可读取当前配置，或由核心事件更新）。
    #[must_use]
    pub fn config_handle(&self) -> PvpConfigHandle {
        self.config.clone()
    }

    /// 内嵌清单（来自本 crate 的 `plugin.toml`）。
    #[must_use]
    pub fn manifest() -> PluginManifest {
        PluginManifest::parse_toml(include_str!("../plugin.toml"))
            .expect("embedded qexed_pvp manifest is valid")
    }
}

impl Plugin for QexedPvpPlugin {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        let registry = match ctx.require::<PvpHookRegistry>() {
            Ok(existing) => (*existing).clone(),
            Err(_) => {
                let created = Arc::new(PvpHookRegistry::default());
                ctx.provide(created.clone())?;
                (*created).clone()
            }
        };

        if let Some(config) = self.initial_config.clone() {
            *self.config.write().unwrap_or_else(|err| err.into_inner()) = config;
        }
        // 非法版本在 effective_version() 中记录 log::warn! 并安全回退 `Now`。
        let _ = self
            .config
            .read()
            .unwrap_or_else(|err| err.into_inner())
            .effective_version();

        let sub = subscribe_config_read(ctx.events(), ctx.id().as_str(), self.config.clone());
        let cleanup_events = ctx.events().clone();
        ctx.on_cleanup(move || {
            cleanup_events.unsubscribe(sub);
        });

        let default_hook: Arc<dyn PvpHook> = Arc::new(DefaultPvpHook::new(self.config.clone()));
        let id = PluginId::new(crate::PLUGIN_ID);
        registry.register_default(id.clone(), default_hook);

        let cleanup = registry;
        ctx.on_cleanup(move || {
            cleanup.remove_plugin(&id);
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use qexed_kernel::PluginConfigRead;
    use qexed_plugin::{PluginManager, StaticLoader};

    use super::*;
    use crate::config::CONFIG_NAME;
    use crate::combat::DamageType;
    use crate::version::CombatVersion;

    #[test]
    fn manifest_has_expected_id_and_static_runtime() {
        let manifest = QexedPvpPlugin::manifest();
        assert_eq!(manifest.id, crate::PLUGIN_ID);
        assert_eq!(manifest.runtime, qexed_kernel::PluginRuntime::Static);
        assert_eq!(manifest.version, "0.1.0");
        assert_eq!(manifest.provides.services, vec!["qexed:pvp_hook"]);
    }

    #[test]
    fn plugin_manager_services_config_events_and_cleans_up_default_hook() {
        let root = std::env::temp_dir().join(format!(
            "qexed_pvp_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let loader = StaticLoader::new();
        loader
            .register_builtin(qexed_plugin_example::ExamplePlugin::manifest(), || {
                Box::new(qexed_plugin_example::ExamplePlugin::new())
            })
            .expect("valid example manifest");
        loader
            .register_builtin(QexedPvpPlugin::manifest(), || Box::new(QexedPvpPlugin::new()))
            .expect("valid builtin manifest");
        let mut manager = PluginManager::new(&root);
        manager.add_loader(Box::new(loader));
        let report = manager.load_all(&root.join("plugins")).clone();
        assert!(report.is_enabled(QexedPvpPlugin::ID), "{:?}", report.failures);
        assert!(!report.has_errors(), "{:?}", report.failures);

        let registry = manager.shared().services().require::<PvpHookRegistry>().unwrap();
        assert_eq!(registry.active_provider().unwrap().as_str(), crate::PLUGIN_ID);
        assert_eq!(registry.active_version(), CombatVersion::Now);
        assert_eq!(registry.attack_damage(7.0, 0, 0, true, 0).primary, 10.5);
        assert_eq!(registry.block_damage(DamageType::player_attack(), true, false), 0.0);

        // 核心定向推送 PluginConfigRead 后立即生效（无需读盘）。
        let mut read = PluginConfigRead {
            plugin_id: crate::PLUGIN_ID.to_string(),
            name: CONFIG_NAME.to_string(),
            content: Some(r#"{"combat_version":"1.8","enable_shield":false}"#.to_string()),
            error: None,
        };
        assert_eq!(
            manager.shared().events().publish_to_plugin(crate::PLUGIN_ID, &mut read),
            1
        );
        assert_eq!(registry.active_version(), CombatVersion::V18);
        assert_eq!(registry.attack_cooldown_ticks(1.6), 0.0);
        assert_eq!(registry.block_damage(DamageType::player_attack(), false, true), 0.5);

        manager.shutdown();
        assert_eq!(registry.hook_count(), 0);
        assert_eq!(registry.active_version(), CombatVersion::Now);
        assert_eq!(registry.active_provider(), None);
        let _ = std::fs::remove_dir_all(&root);
    }
}
