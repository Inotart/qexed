//! 核心 `PluginConfigRead` 事件缓存：插件侧只消费规范化 JSON，不触碰 TOML 解析。

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use qexed_kernel::PluginConfigRead;

#[derive(Debug, Clone)]
pub struct ConfigEventCache {
    plugin_id: String,
    entries: Arc<Mutex<BTreeMap<String, Option<String>>>>,
}

impl ConfigEventCache {
    #[must_use]
    pub fn new(plugin_id: impl Into<String>) -> Self {
        Self {
            plugin_id: plugin_id.into(),
            entries: Arc::new(Mutex::new(BTreeMap::new())),
        }
    }

    /// 只接收属于本插件、且不含错误的事件；配置名严格白名单，拒绝路径穿越。
    pub fn on_config_read(&self, event: &PluginConfigRead) -> bool {
        if event.plugin_id != self.plugin_id || event.error.is_some() {
            return false;
        }
        let name = event.name.as_str();
        if name.is_empty()
            || name.len() > 64
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        {
            return false;
        }
        self.entries
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(name.to_string(), event.content.clone());
        true
    }

    #[must_use]
    pub fn read_json(&self, name: &str) -> Option<Option<String>> {
        self.entries
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(name)
            .cloned()
    }
}
