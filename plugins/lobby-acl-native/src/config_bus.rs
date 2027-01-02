//! 核心 `PluginConfigRead` 事件缓存（宿主事件桥注入，插件侧不触碰任何 TOML 库）。
//!
//! 核心负责插件配置文件的独占 I/O 与 TOML 解析，事件携带规范化 JSON；
//! 本模块按 `plugin_id` 严格过滤，确保不会缓存其他插件的配置。

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use qexed_kernel::PluginConfigRead;

/// 核心配置事件缓存：仅响应本插件 `plugin_id` 的读取事件。
#[derive(Debug, Clone)]
pub struct ConfigEventCache {
    plugin_id: String,
    entries: Arc<Mutex<BTreeMap<String, Option<String>>>>,
}

impl ConfigEventCache {
    /// 创建指定插件的事件缓存。
    pub fn new(plugin_id: impl Into<String>) -> Self {
        Self {
            plugin_id: plugin_id.into(),
            entries: Arc::new(Mutex::new(BTreeMap::new())),
        }
    }

    /// 接收核心 `PluginConfigRead` 事件；`plugin_id` 不符、名称非法或事件含错误时忽略。
    pub fn on_config_read(&self, event: &PluginConfigRead) -> bool {
        if event.plugin_id != self.plugin_id || event.error.is_some() {
            return false;
        }
        // 复用 qexed_config 1.0.0 的现有公开路径校验，拒绝路径穿越与非法配置名。
        if qexed_config::plugin_config_file_at(Path::new("."), &self.plugin_id, &event.name).is_err()
        {
            return false;
        }
        self.entries
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .insert(event.name.clone(), event.content.clone());
        true
    }

    /// 查询已缓存的核心解析 JSON：`None` 表示尚未收到事件，`Some(None)` 表示配置文件不存在。
    pub fn get(&self, name: &str) -> Option<Option<String>> {
        self.entries
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .get(name)
            .cloned()
    }

    /// 读取缓存内容；尚未由核心事件桥注入时返回明确错误并保持安全默认。
    pub fn read_json(&self, name: &str) -> Result<Vec<u8>, String> {
        match self.get(name) {
            Some(Some(json)) => Ok(json.into_bytes()),
            Some(None) => Err(format!("[lobby.acl] config `{name}` not found")),
            None => Err(format!(
                "[lobby.acl] no PluginConfigRead event for `{name}` (core config event bridge not wired)"
            )),
        }
    }
}
