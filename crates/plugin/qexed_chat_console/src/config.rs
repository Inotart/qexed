//! `qexed.chat.console` 配置模型与核心事件接入。
//!
//! 配置 I/O 由核心独占：核心读取 `plugins/qexed.chat.console/config/console.toml`，
//! 解析后把规范化 JSON 经 [`qexed_kernel::PluginConfigRead`] 定向推送给本插件；
//! 本插件仅用 `serde_json` 消费，不依赖任何 TOML 库、不直接读盘。

use std::time::Duration;

use qexed_config::Config as QexedConfig;
use serde::{Deserialize, Serialize};

/// 插件配置目录（相对服务器根目录，供核心定位；本插件不直接访问）。
pub const CONFIG_PATH: &str = "plugins/qexed.chat.console/config";
/// 插件配置名（用于 `PluginConfigRead` / `PluginConfigSave` 的 `name`）。
pub const CONFIG_NAME: &str = "console";
/// 原版普通系统消息前缀。
pub const DEFAULT_PREFIX: &str = "System chat: ";
/// 同一行重复投递的去重窗口：覆盖「同条广播发给 N 个连接」与
/// 「chat hook + 系统聊天帧」在毫秒级内的重复观测。
pub const DEDUP_WINDOW: Duration = Duration::from_millis(120);

/// 控制台镜像配置（所有字段可省略，缺失或非法值安全降级）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChatConsoleConfig {
    /// 是否把聊天与系统消息镜像到控制台；`false` 时所有观测点静默。
    pub enabled: bool,
    /// 控制台输出前缀（默认 `"System chat: "`；空/含换行时回退默认）。
    pub prefix: String,
}

impl Default for ChatConsoleConfig {
    fn default() -> Self {
        Self { enabled: true, prefix: DEFAULT_PREFIX.to_string() }
    }
}

impl QexedConfig for ChatConsoleConfig {
    const PATH: &'static str = CONFIG_PATH;
    const NAME: &'static str = CONFIG_NAME;
}

impl ChatConsoleConfig {
    /// 消费核心 `PluginConfigRead.content` 给出的规范化 JSON。
    pub fn from_core_json(json: &str) -> Result<Self, serde_json::Error> {
        let config: Self = serde_json::from_str(json)?;
        Ok(config.normalized())
    }

    /// 生成核心 `PluginConfigSave.content` 所需的规范化 JSON。
    pub fn to_core_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string(&self.normalized())
    }

    /// 安全降级：非法前缀回退原版 `System chat: `。
    #[must_use]
    pub fn normalized(&self) -> Self {
        let prefix = if self.prefix.is_empty()
            || self.prefix.len() > 64
            || self.prefix.contains(['\r', '\n'])
        {
            DEFAULT_PREFIX.to_string()
        } else {
            self.prefix.clone()
        };
        Self { enabled: self.enabled, prefix }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_uses_vanilla_system_chat_prefix() {
        let cfg = ChatConsoleConfig::default();
        assert!(cfg.enabled);
        assert_eq!(cfg.prefix, "System chat: ");
        assert_eq!(cfg.to_core_json().unwrap(), r#"{"enabled":true,"prefix":"System chat: "}"#);
    }

    #[test]
    fn core_json_disables_and_normalizes_prefix() {
        let cfg = ChatConsoleConfig::from_core_json(r#"{"enabled":false,"prefix":""}"#).unwrap();
        assert!(!cfg.enabled);
        assert_eq!(cfg.prefix, DEFAULT_PREFIX);
        assert!(ChatConsoleConfig::from_core_json("not json").is_err());
    }
}
