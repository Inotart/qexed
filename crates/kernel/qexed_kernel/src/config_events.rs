//! 核心配置事件：核心独占插件配置文件 I/O 与 TOML 解析，插件仅经事件收发配置。
//!
//! - [`PluginConfigRead`]：由核心在插件 `on_register` / 启动加载 / 配置重载 / 保存回执时
//!   定向发布给指定 `plugin_id`；`content` 为**核心解析 TOML 后的规范化 JSON**，
//!   插件用既有 `serde_json` 反序列化即可，无需 TOML 库。
//! - [`PluginConfigSave`]：插件向核心请求持久化自身配置；`content` 为 JSON 文本，
//!   核心校验路径与内容后转换为 TOML 写盘，再发布 [`PluginConfigRead`] 回执。
//!
//! 事件按 `plugin_id` 严格路由：见 [`crate::EventBus::subscribe_for_plugin`] 与
//! [`crate::EventBus::publish_to_plugin`]。

use crate::event::Event;

/// 核心向指定插件推送其自身配置内容。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginConfigRead {
    /// 目标插件 id（与 `PluginManifest::id` 一致）。
    pub plugin_id: String,
    /// 配置名（不含 `.toml` 后缀），如 `"lobby"`、`"permissions"`。
    pub name: String,
    /// 核心解析后的规范化 JSON；配置文件不存在时为 `None`。
    pub content: Option<String>,
    /// 读取或解析失败原因；成功时为 `None`。
    pub error: Option<String>,
}

impl Event for PluginConfigRead {}

/// 插件向核心请求保存自身配置。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginConfigSave {
    /// 请求插件 id；核心校验必须等于事件发布者自身 id。
    pub plugin_id: String,
    /// 配置名（不含 `.toml` 后缀）。
    pub name: String,
    /// 插件生成的 JSON 配置文本；核心负责转换为 TOML 并写盘。
    pub content: String,
}

impl Event for PluginConfigSave {}
