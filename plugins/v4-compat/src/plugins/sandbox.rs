//! v4-compat WASM 沙箱护栏：fuel/epoch 超时与能力白名单。
//!
//! - `Config::consume_fuel(true)` + 每次调用前 `Store::set_fuel`，为单插件调用
//!   设置确定性的指令预算；`Config::epoch_interruption(true)` + 后台 epoch 时钟
//!   + `Store::set_epoch_deadline`，防止无限循环长期占用进程。两者默认宽松，
//!     以不干扰 29 个既有示例插件；触发后仅中断当前插件调用，记 warn 并返回错误。
//! - [`Capabilities`] 白名单在加载期按 WASM 模块 `qexed.*` 导入做校验，未授权
//!   能力直接拒绝加载；宿主函数内保留运行期能力检查作为兜底降级（返回错误码）。
//!
//! 可通过环境变量覆盖（不进入宿主 workspace）：
//! `QEXED_V4_WASM_FUEL`、`QEXED_V4_WASM_EPOCH_TICK_MS`、
//! `QEXED_V4_WASM_EPOCH_DEADLINE_TICKS`、`QEXED_V4_WASM_EPOCH_ENABLED`、
//! `QEXED_V4_WASM_CAPABILITIES`（逗号分隔能力名，`*` 表示允许全部）。

use std::{
    collections::{BTreeSet, HashMap},
    sync::Arc,
    time::Duration,
};

use anyhow::{Result, anyhow};
use serde::{Deserialize, Serialize};
use wasmtime::{Config, Engine, Module};

/// 单次插件调用默认允许消耗的指令预算（宽松，防止死循环）。
pub const DEFAULT_FUEL_PER_CALL: u64 = 2_000_000_000;
/// epoch 时钟推进间隔（毫秒）。
pub const DEFAULT_EPOCH_TICK_MS: u64 = 1_000;
/// 单次插件调用允许的 epoch 数（约 `epoch_tick_ms * epoch_deadline_ticks` 毫秒）。
pub const DEFAULT_EPOCH_DEADLINE_TICKS: u64 = 8;

/// `qexed` 宿主 API 的能力分组。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Capability {
    /// `config_exists` / `config_read` / `config_write`
    Config,
    /// `storage_*`（插件本地数据文件读写）
    Fs,
    /// `http_request`（可通过 `net` 别名授权）
    Http,
    /// `structured_storage_*`（含异步接口，可通过 `structured_storage` 别名授权）
    Storage,
    /// `economy_*`（含异步接口）
    Economy,
    /// `world_*`（方块与世界编辑）
    WorldEdit,
    /// `entity_*`（实体增删改）
    EntityControl,
    /// `pathfinding_find`
    Pathfinding,
    /// `plugin_call` / `plugin_service_exists`
    PluginApi,
    /// `random_pool_roll` / `lottery_roll`
    Random,
    /// `geyser_player_info`
    Geyser,
    /// `log`
    Log,
    /// `time_millis`
    Time,
    /// `localize`
    Localize,
}

impl Capability {
    pub const ALL: &'static [Self] = &[
        Self::Config,
        Self::Fs,
        Self::Http,
        Self::Storage,
        Self::Economy,
        Self::WorldEdit,
        Self::EntityControl,
        Self::Pathfinding,
        Self::PluginApi,
        Self::Random,
        Self::Geyser,
        Self::Log,
        Self::Time,
        Self::Localize,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Config => "config",
            Self::Fs => "fs",
            Self::Http => "http",
            Self::Storage => "storage",
            Self::Economy => "economy",
            Self::WorldEdit => "world_edit",
            Self::EntityControl => "entity_control",
            Self::Pathfinding => "pathfinding",
            Self::PluginApi => "plugin_api",
            Self::Random => "random",
            Self::Geyser => "geyser",
            Self::Log => "log",
            Self::Time => "time",
            Self::Localize => "localize",
        }
    }

    /// 解析能力名，同时接受常见别名。
    pub fn parse(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "config" | "config_read" | "config_write" => Some(Self::Config),
            "fs" | "fs_read" | "fs_write" => Some(Self::Fs),
            "http" | "net" => Some(Self::Http),
            "storage" | "structured_storage" => Some(Self::Storage),
            "economy" => Some(Self::Economy),
            "world_edit" | "world" => Some(Self::WorldEdit),
            "entity_control" | "entity" => Some(Self::EntityControl),
            "pathfinding" => Some(Self::Pathfinding),
            "plugin_api" | "plugin" => Some(Self::PluginApi),
            "random" => Some(Self::Random),
            "geyser" => Some(Self::Geyser),
            "log" => Some(Self::Log),
            "time" => Some(Self::Time),
            "localize" => Some(Self::Localize),
            _ => None,
        }
    }

    /// 将 `qexed` 宿主导入名映射到所需能力。
    pub fn required_for_import(func_name: &str) -> Option<Self> {
        match func_name {
            "config_exists" | "config_read" | "config_write" => Some(Self::Config),
            "storage_exists" | "storage_get" | "storage_set" | "storage_delete" => Some(Self::Fs),
            "http_request" => Some(Self::Http),
            "structured_storage_exists"
            | "structured_storage_get"
            | "structured_storage_set"
            | "structured_storage_delete"
            | "structured_storage_exists_async"
            | "structured_storage_get_async"
            | "structured_storage_set_async"
            | "structured_storage_delete_async"
            | "structured_storage_async_poll"
            | "structured_storage_async_forget" => Some(Self::Storage),
            "economy_register_currency"
            | "economy_currency_info"
            | "economy_storage"
            | "economy_balance"
            | "economy_set_balance"
            | "economy_deposit"
            | "economy_withdraw"
            | "economy_balance_async"
            | "economy_set_balance_async"
            | "economy_deposit_async"
            | "economy_withdraw_async"
            | "economy_async_poll"
            | "economy_async_forget" => Some(Self::Economy),
            "world_set_block"
            | "world_set_blocks"
            | "world_break_block"
            | "world_register_edit_region" => Some(Self::WorldEdit),
            "entity_upsert" | "entity_move" | "entity_remove" => Some(Self::EntityControl),
            "pathfinding_find" => Some(Self::Pathfinding),
            "plugin_service_exists" | "plugin_call" => Some(Self::PluginApi),
            "random_pool_roll" | "lottery_roll" => Some(Self::Random),
            "geyser_player_info" => Some(Self::Geyser),
            "log" => Some(Self::Log),
            "time_millis" => Some(Self::Time),
            "localize" => Some(Self::Localize),
            _ => None,
        }
    }
}

impl std::fmt::Display for Capability {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// WASM 插件能力白名单。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Capabilities {
    allow: BTreeSet<Capability>,
}

impl Default for Capabilities {
    fn default() -> Self {
        Self::compat_default()
    }
}

impl Capabilities {
    /// 默认放行全部已知能力，保证既有 29 个示例插件零回归。
    pub fn compat_default() -> Self {
        Self {
            allow: Capability::ALL.iter().copied().collect(),
        }
    }

    pub fn empty() -> Self {
        Self {
            allow: BTreeSet::new(),
        }
    }

    pub fn from_allowed(allow: impl IntoIterator<Item = Capability>) -> Self {
        Self {
            allow: allow.into_iter().collect(),
        }
    }

    /// 解析逗号/空白分隔的能力名列表；`*` / `all` 表示放行全部。
    pub fn parse_names(names: &str) -> Result<Self> {
        let trimmed = names.trim();
        if trimmed.is_empty() {
            return Ok(Self::compat_default());
        }
        if trimmed == "*" || trimmed.eq_ignore_ascii_case("all") {
            return Ok(Self::compat_default());
        }
        let mut allow = BTreeSet::new();
        for name in trimmed.split([',', ' ', ';', '\t']) {
            if name.trim().is_empty() {
                continue;
            }
            let cap = Capability::parse(name)
                .ok_or_else(|| anyhow!("未知的 WASM 插件能力: {name}"))?;
            allow.insert(cap);
        }
        Ok(Self { allow })
    }

    /// 从 `QEXED_V4_WASM_CAPABILITIES` 读取白名单；未设置时保持兼容默认。
    pub fn from_env() -> Self {
        match std::env::var("QEXED_V4_WASM_CAPABILITIES") {
            Ok(value) => match Self::parse_names(&value) {
                Ok(capabilities) => capabilities,
                Err(err) => {
                    log::warn!("invalid QEXED_V4_WASM_CAPABILITIES, falling back to default: {err}");
                    Self::compat_default()
                }
            },
            Err(_) => Self::compat_default(),
        }
    }

    pub fn allows(&self, capability: Capability) -> bool {
        self.allow.contains(&capability)
    }

    pub fn allowed(&self) -> &BTreeSet<Capability> {
        &self.allow
    }

    /// 返回 WASM 模块导入所要求的全部能力集合（不存在的导入映射不在此列）。
    pub fn required_by_module(module: &Module) -> BTreeSet<Capability> {
        let mut required = BTreeSet::new();
        for import in module.imports() {
            if import.module() == "qexed"
                && let Some(capability) = Capability::required_for_import(import.name())
            {
                required.insert(capability);
            }
        }
        required
    }

    /// 返回模块所需但未被白名单授权的能力（有序，便于日志与测试断言）。
    pub fn missing_for_module(&self, module: &Module) -> Vec<Capability> {
        Self::required_by_module(module)
            .into_iter()
            .filter(|capability| !self.allows(*capability))
            .collect()
    }
}

/// WASM 沙箱运行配置。
#[derive(Debug, Clone)]
pub struct SandboxConfig {
    pub capabilities: Arc<Capabilities>,
    pub fuel_per_call: u64,
    pub epoch_tick_ms: u64,
    pub epoch_deadline_ticks: u64,
    pub epoch_enabled: bool,
}

impl Default for SandboxConfig {
    fn default() -> Self {
        Self::from_env()
    }
}

impl SandboxConfig {
    pub fn compat_default() -> Self {
        Self {
            capabilities: Arc::new(Capabilities::compat_default()),
            fuel_per_call: DEFAULT_FUEL_PER_CALL,
            epoch_tick_ms: DEFAULT_EPOCH_TICK_MS,
            epoch_deadline_ticks: DEFAULT_EPOCH_DEADLINE_TICKS,
            epoch_enabled: true,
        }
    }

    pub fn from_env() -> Self {
        Self {
            capabilities: Arc::new(Capabilities::from_env()),
            fuel_per_call: env_u64("QEXED_V4_WASM_FUEL", DEFAULT_FUEL_PER_CALL),
            epoch_tick_ms: env_u64("QEXED_V4_WASM_EPOCH_TICK_MS", DEFAULT_EPOCH_TICK_MS),
            epoch_deadline_ticks: env_u64(
                "QEXED_V4_WASM_EPOCH_DEADLINE_TICKS",
                DEFAULT_EPOCH_DEADLINE_TICKS,
            ),
            epoch_enabled: env_bool("QEXED_V4_WASM_EPOCH_ENABLED", true),
        }
    }

    /// 按本配置创建 wasmtime `Engine`，并按需启动 epoch 看门狗线程。
    ///
    /// 看门狗只持有 `Weak<Engine>`，当引擎（以及所有引用它的插件实例）释放后自动退出。
    pub fn engine(&self) -> Result<Engine> {
        let mut config = Config::new();
        config.consume_fuel(true);
        let epoch_guard = self.epoch_enabled && self.epoch_tick_ms > 0 && self.epoch_deadline_ticks > 0;
        if epoch_guard {
            config.epoch_interruption(true);
        }
        let engine = Arc::new(
            Engine::new(&config).map_err(|err| anyhow!("创建 WASM 沙箱引擎失败: {err}"))?,
        );
        if epoch_guard {
            let weak = Arc::downgrade(&engine);
            let interval = Duration::from_millis(self.epoch_tick_ms);
            let spawned = std::thread::Builder::new()
                .name("qexed-v4-epoch".to_string())
                .spawn(move || {
                    while let Some(engine) = weak.upgrade() {
                        engine.increment_epoch();
                        std::thread::sleep(interval);
                    }
                });
            if let Err(err) = spawned {
                log::warn!("WASM epoch watchdog thread spawn failed: {err}");
            }
        }
        Ok(Arc::try_unwrap(engine).unwrap_or_else(|engine| (*engine).clone()))
    }
}

fn env_u64(key: &str, default: u64) -> u64 {
    match std::env::var(key) {
        Ok(value) => match value.trim().parse::<u64>() {
            Ok(parsed) => parsed,
            Err(err) => {
                log::warn!("invalid {key}={value}, using default {default}: {err}");
                default
            }
        },
        Err(_) => default,
    }
}

fn env_bool(key: &str, default: bool) -> bool {
    match std::env::var(key) {
        Ok(value) => match value.trim().to_ascii_lowercase().as_str() {
            "0" | "false" | "off" | "no" => false,
            "1" | "true" | "on" | "yes" => true,
            _ => {
                log::warn!("invalid {key}={value}, using default {default}");
                default
            }
        },
        Err(_) => default,
    }
}

/// 记录模块导入到能力集合的映射，供测试与运维核对。
pub fn module_required_capabilities(module: &Module) -> HashMap<String, Option<Capability>> {
    module
        .imports()
        .filter(|import| import.module() == "qexed")
        .map(|import| {
            (
                import.name().to_string(),
                Capability::required_for_import(import.name()),
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compat_default_allows_all_capability_names() {
        let caps = Capabilities::compat_default();
        for capability in Capability::ALL {
            assert!(caps.allows(*capability));
        }
        assert!(caps.allows(Capability::parse("net").unwrap()));
        assert!(caps.allows(Capability::parse("structured_storage").unwrap()));
    }

    #[test]
    fn capability_names_and_aliases_parse() {
        assert_eq!(Capability::parse("config"), Some(Capability::Config));
        assert_eq!(Capability::parse("fs_read"), Some(Capability::Fs));
        assert_eq!(Capability::parse("net"), Some(Capability::Http));
        assert_eq!(Capability::parse("http"), Some(Capability::Http));
        assert_eq!(
            Capability::parse("structured_storage"),
            Some(Capability::Storage)
        );
        assert_eq!(Capability::parse("unknown"), None);
        assert_eq!(
            Capability::required_for_import("http_request"),
            Some(Capability::Http)
        );
        assert_eq!(
            Capability::required_for_import("config_write"),
            Some(Capability::Config)
        );
        assert_eq!(
            Capability::required_for_import("storage_set"),
            Some(Capability::Fs)
        );
        assert_eq!(Capability::required_for_import("qexed_plugin_init"), None);
    }

    #[test]
    fn capabilities_parse_list_and_reject_unknown() {
        let caps = Capabilities::parse_names("config, fs, net").unwrap();
        assert!(caps.allows(Capability::Config));
        assert!(caps.allows(Capability::Fs));
        assert!(caps.allows(Capability::Http));
        assert!(!caps.allows(Capability::Economy));
        assert!(Capabilities::parse_names("*").unwrap().allows(Capability::Economy));
        assert!(Capabilities::parse_names("").unwrap().allows(Capability::Economy));
        assert!(Capabilities::parse_names("config, bogus").is_err());
        assert_eq!(Capabilities::empty().allowed().len(), 0);
    }

    #[test]
    fn sandbox_engine_enables_fuel_and_epoch() {
        let config = SandboxConfig {
            capabilities: Arc::new(Capabilities::compat_default()),
            fuel_per_call: 123_456,
            epoch_tick_ms: 10_000,
            epoch_deadline_ticks: 20,
            epoch_enabled: true,
        };
        let engine = config.engine().unwrap();
        let mut store = wasmtime::Store::new(&engine, ());
        store.set_fuel(config.fuel_per_call).unwrap();
        assert_eq!(store.get_fuel().unwrap(), 123_456);
        store.set_epoch_deadline(config.epoch_deadline_ticks);
    }
}
