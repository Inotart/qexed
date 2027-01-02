//! 默认附魔提供者实现（复用 `qexed_play_world::enchanting` 的 26.4.1 表与公式）。
//!
//! 默认配置下 [`BuiltinEnchantingProvider`] 与
//! [`qexed_play_world::enchanting::DefaultEnchantingProvider`] 的结果逐字节等价；
//! 核心 `PluginConfigRead` 仅可收紧书架上限或关闭附魔台选项，不改 26.4.1 公式本身。

use qexed_play_world::enchanting::{
    self, EnchantOptions, EnchantingProvider, EnchantingRegistry, EnchantingSession, OPTION_COUNT,
    default_options_for,
};

use crate::config::{ConfigHandle, EnchantingConfig};

/// 由核心配置事件维护的内置默认附魔提供者。
#[derive(Debug, Clone)]
pub struct BuiltinEnchantingProvider {
    config: ConfigHandle,
}

impl BuiltinEnchantingProvider {
    /// 以共享配置句柄构造默认提供者。
    #[must_use]
    pub fn new(config: ConfigHandle) -> Self {
        Self { config }
    }

    /// 当前配置快照。
    #[must_use]
    pub fn config_snapshot(&self) -> EnchantingConfig {
        self.config
            .read()
            .unwrap_or_else(|err| err.into_inner())
            .clone()
    }
}

impl EnchantingProvider for BuiltinEnchantingProvider {
    fn options_for(&self, session: &EnchantingSession) -> EnchantOptions {
        let config = self.config_snapshot();
        if !config.table_enabled {
            return [None; OPTION_COUNT];
        }
        let mut adjusted = session.clone();
        adjusted.bookshelves = session.bookshelves.clamp(0, config.max_bookshelves);
        default_options_for(&adjusted)
    }
}

/// 零配置 26.4.1 内置兜底提供者（与 `qexed_play_world` 内置默认完全一致）。
pub type VanillaEnchantingProvider = enchanting::DefaultEnchantingProvider;

/// 从内核服务表取当前生效的附魔提供者（无服务注册时返回 26.4.1 内置默认）。
#[must_use]
pub fn provider_from_services(
    services: &qexed_kernel::ServiceRegistry,
) -> std::sync::Arc<dyn EnchantingProvider> {
    services
        .get::<EnchantingRegistry>()
        .map_or_else(enchanting::fallback_provider, |registry| {
            registry.active_provider()
        })
}
