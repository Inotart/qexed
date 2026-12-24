//! 内核统一错误类型。

use crate::registry::RegistryError;

/// 内核/插件生命周期错误。
#[derive(Debug, thiserror::Error)]
pub enum KernelError {
    #[error("service already provided: {0}")]
    ServiceAlreadyProvided(&'static str),
    #[error("service not found: {0}")]
    ServiceNotFound(&'static str),
    #[error("invalid plugin manifest: {0}")]
    InvalidManifest(String),
    #[error("plugin not found: {0}")]
    PluginNotFound(String),
    #[error("plugin already registered: {0}")]
    PluginAlreadyRegistered(String),
    #[error("plugin dependency not found: {plugin} requires {dependency}")]
    DependencyNotFound { plugin: String, dependency: String },
    #[error("plugin dependency not enabled: {plugin} requires {dependency}")]
    DependencyNotEnabled { plugin: String, dependency: String },
    #[error("plugin dependency cycle detected: {0}")]
    DependencyCycle(String),
    #[error("plugin is enabled and required by: {0}")]
    DependentPluginEnabled(String),
    #[error("invalid plugin state for {plugin}: {state:?}")]
    InvalidState {
        plugin: String,
        state: crate::plugin::PluginState,
    },
    #[error("plugin lifecycle error: {0}")]
    Plugin(String),
    #[error("no plugin loader for runtime {0:?}")]
    UnsupportedRuntime(crate::manifest::PluginRuntime),
    #[error("plugin loader error: {0}")]
    Loader(String),
    #[error(transparent)]
    Registry(#[from] RegistryError),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}
