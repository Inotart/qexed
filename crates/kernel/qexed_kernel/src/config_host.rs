//! 核心侧插件配置宿主：独占配置文件 I/O 与 TOML 解析，按 `plugin_id` 分发事件。
//!
//! 路径一律由冻结的 `qexed_config` 1.0.0 公开 API
//! （[`qexed_config::plugin_root_at`] / [`qexed_config::plugin_config_file_at`]）推导，
//! 禁止 `..`、绝对路径与非 `config/**` 访问；读取/保存通过
//! [`crate::config_events::PluginConfigRead`] 事件定向推送给对应插件。
//!
//! TOML 文本只在本模块内由白名单允许的 `toml_edit` 解析/序列化，向插件发送的
//! `content` 为规范化 JSON；插件侧无需任何 TOML 库。

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};

use qexed_config::{Config, plugin_config_file_at, plugin_root_at};

use crate::config_events::{PluginConfigRead, PluginConfigSave};
use crate::error::KernelError;
use crate::event::{EventBus, EventPriority, SubscriptionId};

/// 核心配置宿主错误。
#[derive(Debug, thiserror::Error)]
pub enum ConfigHostError {
    #[error("invalid plugin config path: {0}")]
    InvalidPath(String),
    #[error("invalid plugin config content: {0}")]
    InvalidContent(String),
    #[error("config error: {0}")]
    Config(#[from] qexed_config::error::ConfigError),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

impl From<ConfigHostError> for KernelError {
    fn from(err: ConfigHostError) -> Self {
        KernelError::Plugin(err.to_string())
    }
}

/// 核心配置宿主：路径校验、文件读写、TOML ↔ JSON 转换、事件缓存与定向发布。
pub struct PluginConfigHost {
    root: PathBuf,
    events: EventBus,
    /// 最近一次成功推送给各插件的配置内容缓存（键为 `(plugin_id, name)`）。
    cache: Arc<RwLock<BTreeMap<(String, String), Option<String>>>>,
    save_subscription: Mutex<Option<SubscriptionId>>,
}

impl PluginConfigHost {
    /// 创建核心配置宿主；`root` 即 `<QEXED_ROOT>`。
    pub fn new(root: impl Into<PathBuf>, events: EventBus) -> Self {
        Self {
            root: root.into(),
            events,
            cache: Arc::new(RwLock::new(BTreeMap::new())),
            save_subscription: Mutex::new(None),
        }
    }

    /// 服务器根目录。
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// 挂载 [`PluginConfigSave`] 监听；重复调用幂等。
    pub fn attach(&self) -> SubscriptionId {
        let mut guard = self.save_subscription.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(id) = *guard {
            return id;
        }
        let host = self.clone_handle();
        let id = self.events.subscribe::<PluginConfigSave, _>(
            EventPriority::Normal,
            move |event| host.handle_save(event),
        );
        *guard = Some(id);
        id
    }

    /// 缓存句柄（供原生 `host_api.config_read` 事件桥接线点使用）。
    pub fn cache(&self) -> Arc<RwLock<BTreeMap<(String, String), Option<String>>>> {
        self.cache.clone()
    }

    /// 查询已缓存的配置 JSON；`None` 表示尚未收到该插件的事件，`Some(None)` 表示文件不存在。
    pub fn cached(&self, plugin_id: &str, name: &str) -> Option<Option<String>> {
        self.cache
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(&(plugin_id.to_string(), name.to_string()))
            .cloned()
    }

    /// 插件配置目录：`<root>/plugins/<plugin_id>/config`。
    pub fn resolve_config_dir(&self, plugin_id: &str) -> Result<PathBuf, ConfigHostError> {
        let plugin_root = plugin_root_at(&self.root, plugin_id)?;
        let config_dir = plugin_root.join("config");
        if !config_dir.starts_with(&plugin_root) {
            return Err(ConfigHostError::InvalidPath(format!(
                "config dir escapes plugin root: {plugin_id}"
            )));
        }
        Ok(config_dir)
    }

    /// 插件配置文件路径：`<root>/plugins/<plugin_id>/config/<name>.toml`。
    ///
    /// `plugin_id` / `name` 的合法性完全由 `qexed_config` 1.0.0 校验：
    /// 拒绝 `..`、绝对路径、分隔符与带 `.toml` 后缀的 `name`。
    pub fn resolve_config_path(
        &self,
        plugin_id: &str,
        name: &str,
    ) -> Result<PathBuf, ConfigHostError> {
        let config_dir = self.resolve_config_dir(plugin_id)?;
        let path = plugin_config_file_at(&self.root, plugin_id, name)?;
        if path.parent() != Some(config_dir.as_path()) || !path.starts_with(&config_dir) {
            return Err(ConfigHostError::InvalidPath(format!(
                "config path escapes config/** for {plugin_id}/{name}"
            )));
        }
        Ok(path)
    }

    /// 通过 `qexed_config` 1.0.0 的 `Config` trait 读取指定插件的类型化配置
    /// （含默认字段合并与 secrets 回填），根目录限定为该插件隔离目录。
    pub fn load_with_defaults<C: Config>(
        &self,
        plugin_id: &str,
        save: bool,
    ) -> Result<C, ConfigHostError> {
        let plugin_root = plugin_root_at(&self.root, plugin_id)?;
        let path = plugin_config_file_at(&self.root, plugin_id, C::NAME)?;
        if path.parent() != Some(plugin_root.join("config").as_path()) {
            return Err(ConfigHostError::InvalidPath(format!(
                "typed config escapes config/** for {plugin_id}/{}",
                C::NAME
            )));
        }
        Ok(C::load_file_at(&plugin_root, save)?)
    }

    /// 读取并解析插件配置，返回规范化 JSON；文件不存在返回 `Ok(None)`。
    pub fn read_config(
        &self,
        plugin_id: &str,
        name: &str,
    ) -> Result<Option<String>, ConfigHostError> {
        let path = self.resolve_config_path(plugin_id, name)?;
        if !path.is_file() {
            return Ok(None);
        }
        let raw = fs::read_to_string(&path)?;
        Ok(Some(toml_to_json(&raw)?))
    }

    /// 保存插件配置：校验路径与 JSON 内容，转换为 TOML 后原子写盘，返回规范化 JSON。
    pub fn save_config(
        &self,
        plugin_id: &str,
        name: &str,
        json_content: &str,
    ) -> Result<String, ConfigHostError> {
        let path = self.resolve_config_path(plugin_id, name)?;
        let serialized = json_to_toml(json_content)?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        static TMP_SEQ: AtomicU64 = AtomicU64::new(0);
        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let tmp = path.with_file_name(format!(
            ".{}.{}.{}.tmp",
            path.file_name().unwrap_or_default().to_string_lossy(),
            std::process::id(),
            seq
        ));
        if let Err(err) = fs::write(&tmp, serialized.as_bytes()) {
            let _ = fs::remove_file(&tmp);
            return Err(err.into());
        }
        if let Err(err) = fs::rename(&tmp, &path) {
            let _ = fs::remove_file(&tmp);
            return Err(err.into());
        }
        toml_to_json(&serialized)
    }

    /// 读取指定插件配置的当前内容并定向发布 [`PluginConfigRead`]。
    pub fn publish_read(&self, plugin_id: &str, name: &str) {
        let (content, error) = match self.read_config(plugin_id, name) {
            Ok(content) => (content, None),
            Err(err) => (None, Some(err.to_string())),
        };
        if error.is_none() {
            self.set_cache(plugin_id, name, content.clone());
        }
        let mut event = PluginConfigRead {
            plugin_id: plugin_id.to_string(),
            name: name.to_string(),
            content,
            error,
        };
        self.events.publish_to_plugin(plugin_id, &mut event);
    }

    /// 发布该插件 `config/*.toml` 目录内所有配置的读取事件（启动加载 / 重载使用）。
    pub fn publish_plugin_configs(&self, plugin_id: &str) {
        let Ok(dir) = self.resolve_config_dir(plugin_id) else {
            return;
        };
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        let mut names: Vec<String> = entries
            .flatten()
            .filter_map(|entry| {
                let path = entry.path();
                if path.extension().and_then(|ext| ext.to_str()) != Some("toml") {
                    return None;
                }
                path.file_stem()
                    .and_then(|stem| stem.to_str())
                    .map(ToString::to_string)
            })
            .collect();
        names.sort();
        for name in names {
            self.publish_read(plugin_id, &name);
        }
    }

    fn handle_save(&self, event: &mut PluginConfigSave) {
        match self.save_config(&event.plugin_id, &event.name, &event.content) {
            Ok(_) => self.publish_read(&event.plugin_id, &event.name),
            Err(err) => {
                let mut receipt = PluginConfigRead {
                    plugin_id: event.plugin_id.clone(),
                    name: event.name.clone(),
                    content: None,
                    error: Some(err.to_string()),
                };
                self.events
                    .publish_to_plugin(&event.plugin_id, &mut receipt);
            }
        }
    }

    fn set_cache(&self, plugin_id: &str, name: &str, content: Option<String>) {
        self.cache
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .insert((plugin_id.to_string(), name.to_string()), content);
    }

    /// 轻量句柄克隆（仅克隆 `Arc` 缓存与事件总线，避免重复 `attach`）。
    fn clone_handle(&self) -> Arc<PluginConfigHost> {
        Arc::new(Self {
            root: self.root.clone(),
            events: self.events.clone(),
            cache: self.cache.clone(),
            save_subscription: Mutex::new(None),
        })
    }
}

/// 核心侧 TOML → 规范化 JSON（唯一允许解析 TOML 的地方，插件无需 TOML 库）。
pub fn toml_to_json(raw: &str) -> Result<String, ConfigHostError> {
    let doc: toml_edit::DocumentMut = raw
        .parse::<toml_edit::DocumentMut>()
        .map_err(|err: toml_edit::TomlError| ConfigHostError::InvalidContent(err.to_string()))?;
    let value: serde_json::Value = toml_edit::de::from_document(doc)
        .map_err(|err: toml_edit::de::Error| ConfigHostError::InvalidContent(err.to_string()))?;
    serde_json::to_string(&value)
        .map_err(|err| ConfigHostError::InvalidContent(err.to_string()))
}

/// 核心侧 JSON → TOML（插件 `PluginConfigSave` 的落盘转换）。
pub fn json_to_toml(json: &str) -> Result<String, ConfigHostError> {
    let value: serde_json::Value = serde_json::from_str(json)
        .map_err(|err| ConfigHostError::InvalidContent(err.to_string()))?;
    if !value.is_object() {
        return Err(ConfigHostError::InvalidContent(
            "config JSON must be an object".to_string(),
        ));
    }
    let doc: toml_edit::DocumentMut = toml_edit::ser::to_document(&value)
        .map_err(|err| ConfigHostError::InvalidContent(err.to_string()))?;
    let serialized = doc.to_string();
    let _: toml_edit::DocumentMut = serialized
        .parse::<toml_edit::DocumentMut>()
        .map_err(|err: toml_edit::TomlError| ConfigHostError::InvalidContent(err.to_string()))?;
    Ok(serialized)
}
