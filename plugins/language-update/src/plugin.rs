//! 可选非内置插件 `qexed.language.update`（MIT）。
//!
//! - 经核心 `PluginConfigRead` 接收 JSON 配置；默认禁用（无配置时不发网络请求）；
//! - 拉取到的翻译 JSON 经 `PluginConfigSave`/可注入 [`TranslationStore`] 交给核心保存，
//!   并在 `qexed.language` 可用时经 `LanguageService::set_translations` 热更新内存表；
//! - 插件自身不直接写任意文件，不使用 TOML 库，不输出 println 系宏；
//! - 异步非阻塞：手动 `update_now(locale)` 为 async，后台轮询在独立线程运行
//!   current-thread tokio runtime，不阻塞宿主 `on_register`。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::thread::JoinHandle;
use std::time::Duration;

use qexed_kernel::{KernelError, Plugin, PluginConfigRead, PluginContext, PluginManifest};
use reqwest::Client;

use crate::config::{CONFIG_NAME, UpdateConfig};
use crate::error::UpdateError;
use crate::service::{ensure_translations, entry_count, fetch_plugin, fetch_qexed};
use crate::store::{CoreConfigStore, MemoryStore, TranslationStore};

/// 插件 id（与 `plugin.toml` 一致）。
pub const PLUGIN_ID: &str = "qexed.language.update";

pub(crate) struct UpdateState {
    config: RwLock<UpdateConfig>,
    store: RwLock<Arc<dyn TranslationStore>>,
    language_service: RwLock<Option<Arc<dyn qexed_language::LanguageService>>>,
    client: Client,
    shutdown: AtomicBool,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl UpdateState {
    fn new(store: Arc<dyn TranslationStore>) -> Self {
        Self {
            config: RwLock::new(UpdateConfig::default()),
            store: RwLock::new(store),
            language_service: RwLock::new(None),
            client: Client::builder().build().unwrap_or_else(|_| Client::new()),
            shutdown: AtomicBool::new(false),
            worker: Mutex::new(None),
        }
    }

    fn config(&self) -> UpdateConfig {
        self.config
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    fn store(&self) -> Arc<dyn TranslationStore> {
        self.store.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn inject_language_service(&self, locale: &str, json: &str) {
        let service = self
            .language_service
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if let Some(service) = service
            && let Err(err) = service.set_translations(locale, json)
        {
            log::warn!(
                target: "qexed_language_update",
                "failed to inject `{locale}` into qexed.language: {err}"
            );
        }
    }

    async fn update_now(&self, locale: &str) -> Result<usize, UpdateError> {
        let config = self.config();
        if !config.enable || locale.trim().is_empty() {
            return Err(UpdateError::Disabled);
        }
        let store = self.store();
        let body = ensure_translations(
            store.as_ref(),
            locale,
            fetch_qexed(&self.client, &config, &config.commit, locale),
        )
        .await?;
        let count = entry_count(&body)?;
        self.inject_language_service(locale, &body);
        Ok(count)
    }

    async fn update_plugin_now(
        &self,
        author: &str,
        plugin: &str,
        commit: &str,
        locale: &str,
    ) -> Result<usize, UpdateError> {
        let config = self.config();
        if !config.enable || locale.trim().is_empty() {
            return Err(UpdateError::Disabled);
        }
        let store = self.store();
        let body = ensure_translations(
            store.as_ref(),
            locale,
            fetch_plugin(
                &self.client,
                &config,
                author,
                plugin,
                commit,
                locale,
            ),
        )
        .await?;
        let count = entry_count(&body)?;
        self.inject_language_service(locale, &body);
        Ok(count)
    }

    fn apply_config(self: &Arc<Self>, config: UpdateConfig) {
        *self.config.write().unwrap_or_else(|e| e.into_inner()) = config.clone();
        let should_run = config.enable && config.interval_secs > 0 && !config.locales.is_empty();
        if should_run {
            if self.worker.lock().unwrap_or_else(|e| e.into_inner()).is_none() {
                self.start_worker();
            }
        } else {
            self.stop_worker();
        }
    }

    fn start_worker(self: &Arc<Self>) {
        self.shutdown.store(false, Ordering::Release);
        let state = Arc::clone(self);
        match std::thread::Builder::new()
            .name("qexed-language-update".into())
            .spawn(move || {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .expect("tokio runtime for qexed.language.update");
                runtime.block_on(async move {
                    while !state.shutdown.load(Ordering::Acquire) {
                        let (locales, interval, timeout) = {
                            let cfg = state.config();
                            let timeout = cfg.timeout();
                            (cfg.locales, cfg.interval_secs, timeout)
                        };
                        for locale in locales {
                            if state.shutdown.load(Ordering::Acquire) {
                                return;
                            }
                            let update = state.update_now(&locale);
                            match tokio::time::timeout(timeout, update).await {
                                Ok(Ok(count)) => {
                                    log::debug!(
                                        target: "qexed_language_update",
                                        "updated `{locale}` with {count} entries"
                                    );
                                }
                                Ok(Err(err)) => {
                                    log::warn!(
                                        target: "qexed_language_update",
                                        "update `{locale}` failed: {err}"
                                    );
                                }
                                Err(_) => {
                                    log::warn!(
                                        target: "qexed_language_update",
                                        "update `{locale}` timed out"
                                    );
                                }
                            }
                        }
                        // 分段休眠以便及时响应禁用/卸载。
                        for _ in 0..(interval.saturating_mul(4)).max(4) {
                            if state.shutdown.load(Ordering::Acquire) {
                                return;
                            }
                            tokio::time::sleep(Duration::from_millis(250)).await;
                        }
                    }
                });
            }) {
            Ok(handle) => *self.worker.lock().unwrap_or_else(|e| e.into_inner()) = Some(handle),
            Err(err) => log::warn!(
                target: "qexed_language_update",
                "failed to spawn background update worker: {err}"
            ),
        }
    }

    fn stop_worker(&self) {
        self.shutdown.store(true, Ordering::Release);
        if let Some(handle) = self.worker.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = handle.join();
        }
    }

    fn reset(&self) {
        self.stop_worker();
        *self.config.write().unwrap_or_else(|e| e.into_inner()) = UpdateConfig::default();
        *self.language_service.write().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

/// 向宿主/第三方提供的类型化更新服务（由 `on_register` 通过 `ctx.provide` 注册）。
pub struct UpdateController {
    state: Arc<UpdateState>,
}

impl UpdateController {
    #[must_use]
    pub(crate) fn new(state: Arc<UpdateState>) -> Self {
        Self { state }
    }

    /// 手动异步更新一种本体语言，返回翻译条目数。
    pub async fn update_now(&self, locale: &str) -> Result<usize, UpdateError> {
        self.state.update_now(locale).await
    }

    /// 手动异步更新一种插件语言，返回翻译条目数。
    pub async fn update_plugin_now(
        &self,
        author: &str,
        plugin: &str,
        commit: &str,
        locale: &str,
    ) -> Result<usize, UpdateError> {
        self.state
            .update_plugin_now(author, plugin, commit, locale)
            .await
    }

    /// 应用核心推送的新配置。
    pub fn apply_config(&self, config: UpdateConfig) {
        self.state.apply_config(config);
    }

    /// 当前配置快照。
    #[must_use]
    pub fn config(&self) -> UpdateConfig {
        self.state.config()
    }
}

/// 可选语言在线更新插件（默认使用内存 sink，宿主注册时替换为 [`CoreConfigStore`]）。
pub struct QexedLanguageUpdatePlugin {
    state: Arc<UpdateState>,
}

impl Default for QexedLanguageUpdatePlugin {
    fn default() -> Self {
        Self::new()
    }
}

impl QexedLanguageUpdatePlugin {
    /// 插件 id（与 [`PLUGIN_ID`] / `plugin.toml` 一致）。
    pub const ID: &'static str = PLUGIN_ID;

    #[must_use]
    pub fn new() -> Self {
        Self::with_store(Arc::new(MemoryStore::new()))
    }

    /// 注入自定义的缓存/持久化 sink。
    #[must_use]
    pub fn with_store(store: Arc<dyn TranslationStore>) -> Self {
        Self {
            state: Arc::new(UpdateState::new(store)),
        }
    }

    /// 同时注入缓存 sink 与 `qexed.language` 内存服务（宿主未注册语言服务时也可手动更新）。
    #[must_use]
    pub fn with_language_service(
        store: Arc<dyn TranslationStore>,
        language_service: Arc<dyn qexed_language::LanguageService>,
    ) -> Self {
        let plugin = Self::with_store(store);
        *plugin
            .state
            .language_service
            .write()
            .unwrap_or_else(|e| e.into_inner()) = Some(language_service);
        plugin
    }

    /// 内嵌清单（来自本 crate 的 `plugin.toml`）。
    #[must_use]
    pub fn manifest() -> PluginManifest {
        PluginManifest::parse_toml(include_str!("../plugin.toml"))
            .expect("embedded qexed_language_update manifest is valid")
    }

    /// 注册给宿主的更新服务句柄。
    #[must_use]
    pub fn controller(&self) -> Arc<UpdateController> {
        Arc::new(UpdateController::new(self.state.clone()))
    }

    /// 异步更新一种本体语言；未启用或缺少 commit 时安全返回 `Err`，不伪造更新。
    pub async fn update_now(&self, locale: &str) -> Result<usize, UpdateError> {
        self.state.update_now(locale).await
    }

    /// 异步更新一种插件语言（三级服务器回退）。
    pub async fn update_plugin_now(
        &self,
        author: &str,
        plugin: &str,
        commit: &str,
        locale: &str,
    ) -> Result<usize, UpdateError> {
        self.state
            .update_plugin_now(author, plugin, commit, locale)
            .await
    }

    /// 应用配置（等价于收到核心 `PluginConfigRead`）。
    pub fn apply_config(&self, config: UpdateConfig) {
        self.state.apply_config(config);
    }
}

impl Plugin for QexedLanguageUpdatePlugin {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        let core_store: Arc<dyn TranslationStore> = Arc::new(CoreConfigStore::new(
            ctx.services().clone(),
            ctx.events().clone(),
            ctx.id().clone(),
        ));
        *self
            .state
            .store
            .write()
            .unwrap_or_else(|e| e.into_inner()) = core_store;
        if let Some(language_service) = ctx.services().get::<dyn qexed_language::LanguageService>()
        {
            *self
                .state
                .language_service
                .write()
                .unwrap_or_else(|e| e.into_inner()) = Some(language_service);
        }

        let state = self.state.clone();
        ctx.subscribe_config_read(move |event: &mut PluginConfigRead| {
            if event.plugin_id != PLUGIN_ID || event.name != CONFIG_NAME {
                return;
            }
            if let Some(err) = &event.error {
                log::warn!(target: "qexed_language_update", "config read failed: {err}");
                return;
            }
            let config = match &event.content {
                Some(json) => match UpdateConfig::from_core_json(json) {
                    Ok(config) => config,
                    Err(err) => {
                        log::warn!(
                            target: "qexed_language_update",
                            "invalid PluginConfigRead JSON: {err}; keeping previous config"
                        );
                        return;
                    }
                },
                // 配置文件不存在：保持禁用，安全降级。
                None => UpdateConfig::default(),
            };
            state.apply_config(config);
        });
        if let Some(Some(json)) = ctx.cached_config(CONFIG_NAME)
            && let Ok(config) = UpdateConfig::from_core_json(&json)
        {
            self.state.apply_config(config);
        }
        ctx.request_config_read(CONFIG_NAME);

        ctx.provide::<UpdateController>(self.controller())?;
        let state = self.state.clone();
        ctx.on_cleanup(move || state.reset());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_declares_net_capability() {
        let manifest = QexedLanguageUpdatePlugin::manifest();
        assert_eq!(manifest.id, PLUGIN_ID);
        assert!(manifest.capabilities.net);
    }

    #[tokio::test]
    async fn disabled_by_default_without_config() {
        let plugin = QexedLanguageUpdatePlugin::new();
        assert!(matches!(plugin.update_now("zh-CN").await, Err(UpdateError::Disabled)));
    }
}
