//! 可选 AI 翻译扩展点（无硬依赖，默认不启用）。
//!
//! 本模块只定义与 `qexed.openai.api` 等外部服务对接的**可注入契约**，不发起任何网络请求，
//! 也不依赖 `async-openai` 或任何异步运行时：
//!
//! - [`TranslationProvider`] 由外部插件实现；可在 [`TranslationProvider::translate`] 内
//!   调度异步任务（`tokio::spawn` 等）并通过 [`crate::runtime::CodeOfConductRuntime::publish_translation`]
//!   回填结果，或下一次调用时直接返回缓存译文；
//! - [`NoopTranslationProvider`] 始终返回 `Ok(None)`；未注入 provider 或未开启配置开关时，
//!   缺失语言严格按 Wiki 回退 `en_us`、零阻塞；
//! - 译文采用后经 [`SaveTranslationCallback`] 交宿主，由宿主通过 `PluginConfigSave`
//!   请求核心将 `<root>/codeofconduct/<lang>.txt` 持久化（本 crate 不做文件 I/O）。

use std::collections::BTreeMap;
use std::sync::{Arc, RwLock};

use thiserror::Error;

use crate::conduct::{ContentVersion, strip_formatting_codes};

/// 翻译失败原因；所有失败都立即回退 `en_us`，绝不阻塞 Configuration。
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum TranslationError {
    /// 外部服务不可用（未安装/未就绪）。
    #[error("translation service unavailable: {0}")]
    Unavailable(&'static str),
    /// 请求或解析失败。
    #[error("translation failed: {0}")]
    Failed(String),
}

/// 可选翻译提供方契约（输入权威正文、目标语言、权威语言 ID）。
///
/// 返回值语义：
/// - `Ok(Some(text))`：立即使用译文（正常展示 + 版本判定 + 触发保存回调）；
/// - `Ok(None)`：暂无译文（可已在后台异步发起请求），本次立即回退 `en_us`；
/// - `Err(_)`：失败，立即回退 `en_us`。
pub trait TranslationProvider: Send + Sync {
    /// 请求 `<lang>` 的译文；不得阻塞 Configuration 线程。
    fn translate(
        &self,
        authoritative_text: &str,
        lang: &str,
        authoritative_lang: &str,
    ) -> Result<Option<String>, TranslationError>;
}

/// 默认空实现：始终无译文，等价于 Wiki 原样回退 `en_us`。
#[derive(Debug, Clone, Copy, Default)]
pub struct NoopTranslationProvider;

impl TranslationProvider for NoopTranslationProvider {
    fn translate(
        &self,
        _authoritative_text: &str,
        _lang: &str,
        _authoritative_lang: &str,
    ) -> Result<Option<String>, TranslationError> {
        Ok(None)
    }
}

/// 宿主保存译文的回调：`(lang, translated_text)`；
/// 宿主可据此发布 `PluginConfigSave` 请求核心写入 `<root>/codeofconduct/<lang>.txt`。
pub type SaveTranslationCallback = Arc<dyn Fn(&str, &str) + Send + Sync>;

/// 与权威正文版本绑定的译文缓存（权威正文变化时自动失效）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CachedTranslation {
    /// 权威正文版本（由剥离格式化代码后的权威文本派生）。
    pub authoritative_version: ContentVersion,
    /// 译文正文（已剥离格式化代码并满足线格式上限）。
    pub translated: String,
}

/// 线程安全的译文缓存，供异步回填与同步选择共享。
#[derive(Debug, Default)]
pub struct TranslationCache {
    entries: RwLock<BTreeMap<String, CachedTranslation>>,
}

impl TranslationCache {
    /// 创建空缓存。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 读取仍然匹配当前权威版本的译文。
    #[must_use]
    pub fn get(&self, lang: &str, authoritative_version: ContentVersion) -> Option<String> {
        self.entries
            .read()
            .unwrap_or_else(|err| err.into_inner())
            .get(lang)
            .filter(|entry| entry.authoritative_version == authoritative_version)
            .map(|entry| entry.translated.clone())
    }

    /// 写入译文并返回是否确实新增/替换。
    pub fn insert(
        &self,
        lang: String,
        authoritative_version: ContentVersion,
        translated: String,
    ) -> bool {
        let mut inner = self.entries.write().unwrap_or_else(|err| err.into_inner());
        let new_entry = CachedTranslation {
            authoritative_version,
            translated,
        };
        inner
            .insert(lang, new_entry.clone())
            .is_none_or(|previous| previous != new_entry)
    }

    /// 当前缓存条目数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries
            .read()
            .unwrap_or_else(|err| err.into_inner())
            .len()
    }

    /// 缓存是否为空。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// 清空缓存。
    pub fn clear(&self) {
        self.entries
            .write()
            .unwrap_or_else(|err| err.into_inner())
            .clear();
    }

    /// 由权威正文计算版本（与 [`crate::conduct::ContentVersion::of`] 同口径，先剥离格式码）。
    #[must_use]
    pub fn version_of_authoritative(authoritative_text: &str) -> ContentVersion {
        ContentVersion::of(&strip_formatting_codes(authoritative_text))
    }
}

/// 可注入的翻译运行时句柄（`Clone` 共享内部状态）。
#[derive(Clone, Default)]
pub struct TranslationState {
    provider: Arc<RwLock<Option<Arc<dyn TranslationProvider>>>>,
    save_callback: Arc<RwLock<Option<SaveTranslationCallback>>>,
    cache: Arc<TranslationCache>,
}

impl std::fmt::Debug for TranslationState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TranslationState")
            .field("cache_len", &self.cache.len())
            .field("has_save_callback", &self.save_callback.read().unwrap_or_else(|e| e.into_inner()).is_some())
            .finish()
    }
}

impl TranslationState {
    /// 创建默认状态（无 provider、无保存回调）。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 安装外部翻译提供方；`None` 恢复 [`NoopTranslationProvider`] 行为。
    pub fn set_provider(&self, provider: Option<Arc<dyn TranslationProvider>>) {
        *self.provider.write().unwrap_or_else(|err| err.into_inner()) = provider;
    }

    /// 当前是否已安装非默认 provider。
    #[must_use]
    pub fn has_provider(&self) -> bool {
        self.provider
            .read()
            .unwrap_or_else(|err| err.into_inner())
            .is_some()
    }

    /// 调用当前 provider（未经配置开关检查）；无 provider 时等价于 [`NoopTranslationProvider`]。
    pub fn translate(
        &self,
        authoritative_text: &str,
        lang: &str,
        authoritative_lang: &str,
    ) -> Result<Option<String>, TranslationError> {
        let Some(provider) = self.provider.read().unwrap_or_else(|err| err.into_inner()).clone()
        else {
            return NoopTranslationProvider.translate(authoritative_text, lang, authoritative_lang);
        };
        provider.translate(authoritative_text, lang, authoritative_lang)
    }

    /// 安装保存回调。
    pub fn set_save_callback(&self, callback: Option<SaveTranslationCallback>) {
        *self.save_callback.write().unwrap_or_else(|err| err.into_inner()) = callback;
    }

    /// 触发保存回调（由宿主决定如何经 `PluginConfigSave` 持久化）。
    pub fn notify_saved(&self, lang: &str, translated: &str) {
        if let Some(callback) = self
            .save_callback
            .read()
            .unwrap_or_else(|err| err.into_inner())
            .clone()
        {
            callback(lang, translated);
        }
    }

    /// 译文缓存句柄。
    #[must_use]
    pub fn cache(&self) -> &TranslationCache {
        &self.cache
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noop_translation_provider_never_produces_text() {
        let state = TranslationState::new();
        assert_eq!(
            state.translate("rules", "zh_cn", "en_us"),
            Ok(None)
        );
        assert!(state.cache().is_empty());
    }

    #[test]
    fn cache_invalidates_when_authoritative_text_changes() {
        let cache = TranslationCache::new();
        let v1 = TranslationCache::version_of_authoritative("§aRules v1");
        assert!(cache.insert("zh_cn".into(), v1, "规则 v1".into()));
        assert_eq!(cache.get("zh_cn", v1).as_deref(), Some("规则 v1"));
        let v2 = TranslationCache::version_of_authoritative("Rules v2");
        assert_eq!(cache.get("zh_cn", v2), None);
    }
}
