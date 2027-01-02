//! 语言 JSON 的缓存/持久化 sink：核心或宿主实现，插件自身不直接写任意文件。
//!
//! 在真实宿主中由 [`CoreConfigStore`] 经 `PluginConfigRead` 缓存查询与
//! `PluginConfigSave` 事件交给核心写盘；在测试/隔离环境中可注入 [`MemoryStore`]。

use std::collections::BTreeMap;
use std::sync::RwLock;

use qexed_kernel::config_host::PluginConfigHost;
use qexed_kernel::{EventBus, PluginConfigSave, PluginId, ServiceRegistry};

use crate::config::saved_config_name;
use crate::error::UpdateError;

/// 语言翻译 JSON 的读取缓存与保存 sink。
pub trait TranslationStore: Send + Sync {
    /// 读取已缓存的某种语言 JSON；缺失返回 `None`。
    fn load(&self, locale: &str) -> Option<String>;

    /// 将拉取到的语言 JSON 交给核心/宿主保存；失败返回错误（不伪造成功）。
    fn save(&self, locale: &str, json: &str) -> Result<(), UpdateError>;
}

/// 内存缓存/持久化 sink（无文件 I/O；适用于测试与嵌入式宿主）。
#[derive(Default)]
pub struct MemoryStore {
    entries: RwLock<BTreeMap<String, String>>,
}

impl MemoryStore {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 已保存的语言数量。
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.read().unwrap_or_else(|e| e.into_inner()).len()
    }

    /// 是否为空。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// 移除某语言的缓存（测试触发重新拉取使用）。
    pub fn remove(&self, locale: &str) -> Option<String> {
        self.entries
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .remove(locale)
    }
}

impl TranslationStore for MemoryStore {
    fn load(&self, locale: &str) -> Option<String> {
        self.entries
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(locale)
            .cloned()
    }

    fn save(&self, locale: &str, json: &str) -> Result<(), UpdateError> {
        self.entries
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .insert(locale.to_string(), json.to_string());
        Ok(())
    }
}

/// 核心配置宿主 sink：读取核心事件缓存，写入通过 `PluginConfigSave` 事件交给核心。
pub struct CoreConfigStore {
    services: ServiceRegistry,
    events: EventBus,
    plugin_id: PluginId,
}

impl CoreConfigStore {
    #[must_use]
    pub fn new(services: ServiceRegistry, events: EventBus, plugin_id: PluginId) -> Self {
        Self {
            services,
            events,
            plugin_id,
        }
    }
}

impl TranslationStore for CoreConfigStore {
    fn load(&self, locale: &str) -> Option<String> {
        let host = self.services.get::<PluginConfigHost>()?;
        let name = saved_config_name(locale);
        host.cached(self.plugin_id.as_str(), &name)
            .flatten()
    }

    fn save(&self, locale: &str, json: &str) -> Result<(), UpdateError> {
        let mut event = PluginConfigSave {
            plugin_id: self.plugin_id.as_str().to_string(),
            name: saved_config_name(locale),
            content: json.to_string(),
        };
        if self.events.publish(&mut event) == 0 {
            return Err(UpdateError::NoHostSink);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    use qexed_kernel::KernelShared;
    use qexed_kernel::config_host::PluginConfigHost;
    use qexed_kernel::{EventPriority, PluginConfigSave};

    #[test]
    fn memory_store_round_trips_locale_json() {
        let store = MemoryStore::new();
        assert!(store.is_empty());
        assert_eq!(store.load("zh-CN"), None);
        store.save("zh-CN", r#"{"k":"v"}"#).unwrap();
        assert_eq!(store.load("zh-CN").as_deref(), Some(r#"{"k":"v"}"#));
        assert_eq!(store.len(), 1);
    }

    #[test]
    fn core_config_store_uses_events_only() {
        let root = std::env::temp_dir().join(format!(
            "qexed_lang_update_store_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let shared = Arc::new(KernelShared::new(&root));
        let host = Arc::new(PluginConfigHost::new(&root, (*shared.events()).clone()));
        shared.services().provide::<PluginConfigHost>(host.clone()).unwrap();
        host.attach();

        let received = Arc::new(Mutex::new(Vec::<PluginConfigSave>::new()));
        let received_for_handler = Arc::clone(&received);
        shared.events().subscribe::<PluginConfigSave, _>(
            EventPriority::Normal,
            move |event| {
                received_for_handler
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(event.clone());
            },
        );
        let store = CoreConfigStore::new(
            shared.services().clone(),
            shared.events().clone(),
            PluginId::new("qexed.language.update"),
        );
        assert_eq!(store.load("zh-CN"), None);
        store.save("zh-CN", r#"{"k":"v"}"#).unwrap();
        let saved = received.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].name, "language_zh_CN");
        assert_eq!(saved[0].content, r#"{"k":"v"}"#);
        drop(saved);

        // 核心 PluginConfigHost 自动落盘并通过 PluginConfigRead 回执缓存，插件可再次 load 命中。
        assert_eq!(store.load("zh-CN").as_deref(), Some(r#"{"k":"v"}"#));
        let _ = std::fs::remove_dir_all(&root);
    }
}
