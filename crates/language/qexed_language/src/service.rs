//! 本地/内存多语言服务：内嵌语言表、可选本地缓存、按语言与按客户端语言查询。
//!
//! 本模块**没有任何网络或异步运行时依赖**。在线拉取与缓存落盘由可选插件
//! `qexed.language.update` 与核心宿主承担，拉取结果通过 [`LanguageService::set_translations`]
//! 注入内存表，或由核心经 `PluginConfigSave` 持久化。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use qexed_doc::DocSchema;

use crate::error::LanguageError;
use crate::{EN_JSON, Translations, ZH_CN_JSON, embedded_json, translate_schema_with};

/// 客户端未记录语言时的默认回退，对齐 `qexed_configuration::DEFAULT_CLIENT_LOCALE`。
pub const DEFAULT_CLIENT_LOCALE: &str = "en_us";

/// 进程默认语言（保持历史 `qexed_language::t` 的内嵌中文兜底语义）。
pub const DEFAULT_LOCALE: &str = "zh-CN";

/// 核心配置事件名（`PluginConfigRead` 中 `"language"` 配置的 JSON）。
pub const CONFIG_NAME: &str = "language";

/// 核心 `qexed_configuration::client_locales()` 的最小桥接契约。
///
/// `qexed_language` 位于 `qexed_log → qexed_protocol → qexed_configuration` 的依赖链下游，
/// 直接依赖 `qexed_configuration` 会形成 crate 依赖环，因此由宿主/服务端启动时注入适配器
/// （接线示例见 `README.md`）。函数指针可直接作为实现。
pub trait ClientLocaleLookup: Send + Sync {
    /// 按客户端身份键（玩家 UUID 字符串）查询核心记录的语言；未记录返回 `None`。
    fn client_locale_opt(&self, client: &str) -> Option<String>;
}

impl<F> ClientLocaleLookup for F
where
    F: Fn(&str) -> Option<String> + Send + Sync,
{
    fn client_locale_opt(&self, client: &str) -> Option<String> {
        self(client)
    }
}

/// 由内置插件 `qexed.language` 在 `PluginContext::provide` 注册的类型化服务契约。
///
/// 各模块在启用期取一次 `Arc<dyn LanguageService>` 并长期持有，热路径直接调用
/// `t` / `t_for_client`，不做字符串查表。
pub trait LanguageService: Send + Sync {
    /// 按 key 与语言查翻译；未命中回退 `en_us`/内嵌默认，再回退 key 本身。
    fn t(&self, key: &str, locale: &str) -> String;

    /// 按客户端身份查翻译：经 [`ClientLocaleLookup`] 取语言，未记录回退 `en_us`。
    fn t_for_client(&self, key: &str, client: &str) -> String;

    /// 设置当前默认语言（影响全局 `qexed_language::t`）。
    fn set_locale(&self, locale: &str);

    /// 当前默认语言。
    fn current_locale(&self) -> String;

    /// 当前已装载的语言列表（排序）。
    fn available_locales(&self) -> Vec<String>;

    /// 注入/合并某语言的翻译表（JSON 对象：key → 文本）；供宿主与可选更新插件使用。
    fn set_translations(&self, locale: &str, json: &str) -> Result<usize, LanguageError>;

    /// 按指定语言回填 [`DocSchema`] 的 `document` 文本。
    fn translate_schema(&self, schema: &mut DocSchema, locale: &str);

    /// 按客户端语言回填 [`DocSchema`] 的 `document` 文本。
    fn translate_schema_for_client(&self, schema: &mut DocSchema, client: &str);

    /// 注入核心客户端语言桥接（未注入时 `t_for_client` 统一回退 `en_us`）。
    fn attach_client_locales(&self, lookup: Arc<dyn ClientLocaleLookup>);
}

/// 归一化语言标签：`zh*` → `zh-CN`，`en*` → `en_us`，其余保留原文。
///
/// 同时接受 `zh_cn`/`zh-CN`/`zh-Hans`、`en_us`/`en-US`/`en` 等客户端语言形态。
pub fn canonical_locale(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return DEFAULT_CLIENT_LOCALE.to_string();
    }
    let lower = trimmed.to_ascii_lowercase().replace('_', "-");
    if lower == "zh" || lower.starts_with("zh-") {
        "zh-CN".to_string()
    } else if lower == "en" || lower.starts_with("en-") {
        DEFAULT_CLIENT_LOCALE.to_string()
    } else {
        trimmed.to_string()
    }
}

/// 纯本地/内存的多语言服务实现（编译期内嵌兜底 + 运行时注入表）。
#[derive(Default)]
pub struct LocalLanguageService {
    tables: RwLock<BTreeMap<String, Translations>>,
    current: RwLock<String>,
    client_locales: RwLock<Option<Arc<dyn ClientLocaleLookup>>>,
}

impl LocalLanguageService {
    /// 构造服务并装载内嵌 `zh-CN` / `en_us` 两张表。
    #[must_use]
    pub fn new() -> Self {
        Self {
            tables: RwLock::new(Self::embedded_tables()),
            current: RwLock::new(DEFAULT_LOCALE.to_string()),
            client_locales: RwLock::new(None),
        }
    }

    fn embedded_tables() -> BTreeMap<String, Translations> {
        let mut tables = BTreeMap::new();
        if let Ok(zh) = Translations::from_json(ZH_CN_JSON) {
            tables.insert("zh-CN".to_string(), zh);
        }
        if let Ok(en) = Translations::from_json(EN_JSON) {
            tables.insert(DEFAULT_CLIENT_LOCALE.to_string(), en);
        }
        tables
    }

    fn lookup(&self, canonical: &str, key: &str) -> Option<String> {
        let guard = self.tables.read().unwrap_or_else(|err| err.into_inner());
        guard
            .get(canonical)
            .and_then(|table| table.get(key))
            .map(ToString::to_string)
    }

    fn resolve_client_locale(&self, client: &str) -> String {
        let lookup = self
            .client_locales
            .read()
            .unwrap_or_else(|err| err.into_inner())
            .clone();
        lookup
            .and_then(|source| source.client_locale_opt(client))
            .unwrap_or_else(|| DEFAULT_CLIENT_LOCALE.to_string())
    }

    /// 回滚运行期注入的翻译表、当前语言与客户端语言桥接（插件 `on_cleanup` 使用）。
    pub fn reset(&self) {
        *self.tables.write().unwrap_or_else(|err| err.into_inner()) = Self::embedded_tables();
        *self.current.write().unwrap_or_else(|err| err.into_inner()) =
            DEFAULT_LOCALE.to_string();
        *self.client_locales.write().unwrap_or_else(|err| err.into_inner()) = None;
    }

    /// 注入一份已解析的翻译表（与既有表合并，后者覆盖同 key）。
    pub fn set_table(&self, locale: &str, table: Translations) -> usize {
        let canonical = canonical_locale(locale);
        let mut tables = self.tables.write().unwrap_or_else(|err| err.into_inner());
        let merged = tables.entry(canonical).or_default();
        merged.extend(table);
        merged.len()
    }

    /// 按语言查询已装载表中是否存在该 key。
    #[must_use]
    pub fn has(&self, key: &str, locale: &str) -> bool {
        let canonical = canonical_locale(locale);
        let guard = self.tables.read().unwrap_or_else(|err| err.into_inner());
        guard
            .get(&canonical)
            .is_some_and(|table| table.get(key).is_some())
    }
}

impl LanguageService for LocalLanguageService {
    fn t(&self, key: &str, locale: &str) -> String {
        let canonical = canonical_locale(locale);
        if let Some(text) = self.lookup(&canonical, key) {
            return text;
        }
        if canonical != DEFAULT_CLIENT_LOCALE
            && let Some(text) = self.lookup(DEFAULT_CLIENT_LOCALE, key)
        {
            return text;
        }
        key.to_string()
    }

    fn t_for_client(&self, key: &str, client: &str) -> String {
        let locale = self.resolve_client_locale(client);
        self.t(key, &locale)
    }

    fn set_locale(&self, locale: &str) {
        let canonical = canonical_locale(locale);
        *self.current.write().unwrap_or_else(|err| err.into_inner()) = canonical;
    }

    fn current_locale(&self) -> String {
        self.current
            .read()
            .unwrap_or_else(|err| err.into_inner())
            .clone()
    }

    fn available_locales(&self) -> Vec<String> {
        self.tables
            .read()
            .unwrap_or_else(|err| err.into_inner())
            .keys()
            .cloned()
            .collect()
    }

    fn set_translations(&self, locale: &str, json: &str) -> Result<usize, LanguageError> {
        let incoming = Translations::from_json(json)?;
        let canonical = canonical_locale(locale);
        let mut tables = self.tables.write().unwrap_or_else(|err| err.into_inner());
        let merged = tables.entry(canonical).or_default();
        merged.extend(incoming);
        Ok(merged.len())
    }

    fn translate_schema(&self, schema: &mut DocSchema, locale: &str) {
        translate_schema_with(schema, &|key| self.t(key, locale));
    }

    fn translate_schema_for_client(&self, schema: &mut DocSchema, client: &str) {
        let locale = self.resolve_client_locale(client);
        self.translate_schema(schema, &locale);
    }

    fn attach_client_locales(&self, lookup: Arc<dyn ClientLocaleLookup>) {
        *self.client_locales.write().unwrap_or_else(|err| err.into_inner()) = Some(lookup);
    }
}

/// 本体语言文件的本地缓存路径：`<config>/languages/qexed/{commit}/{language}.json`。
///
/// 仅路径推导，不负责下载与写盘；写盘由核心/宿主或可选更新插件执行。
pub fn qexed_cache_path(commit: &str, language: &str) -> Result<PathBuf, LanguageError> {
    Ok(crate::storage_dir()?
        .join("qexed")
        .join(commit)
        .join(format!("{language}.json")))
}

/// 插件语言文件的本地缓存路径：`<config>/languages/{author}/{plugin}/{commit}/{language}.json`。
pub fn plugin_cache_path(
    author: &str,
    plugin: &str,
    commit: &str,
    language: &str,
) -> Result<PathBuf, LanguageError> {
    Ok(crate::storage_dir()?
        .join(author)
        .join(plugin)
        .join(commit)
        .join(format!("{language}.json")))
}

/// 读取本地缓存的翻译 JSON；不存在返回 `None`，损坏返回 `Err`。
pub fn load_cached_translations(path: &Path) -> Result<Option<Translations>, LanguageError> {
    if !path.is_file() {
        return Ok(None);
    }
    let text = std::fs::read_to_string(path)?;
    Ok(Some(Translations::from_json(&text)?))
}

/// 按语言取内嵌兜底翻译表。
pub fn embedded_translations(language: &str) -> Translations {
    Translations::from_json(embedded_json(language)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_locale_normalizes_client_tags() {
        assert_eq!(canonical_locale("zh_cn"), "zh-CN");
        assert_eq!(canonical_locale("zh-Hans"), "zh-CN");
        assert_eq!(canonical_locale("ZH_CN"), "zh-CN");
        assert_eq!(canonical_locale("en_us"), "en_us");
        assert_eq!(canonical_locale("en-US"), "en_us");
        assert_eq!(canonical_locale(""), "en_us");
        assert_eq!(canonical_locale("ja_jp"), "ja_jp");
    }

    #[test]
    fn local_service_translates_by_locale_and_falls_back_to_key() {
        let svc = LocalLanguageService::new();
        assert_eq!(svc.t("qexed.server.started", "zh_cn"), "Qexed 服务器已启动，监听 %{addr}");
        assert_eq!(svc.t("qexed.server.started", "en_us"), "Qexed server started, listening on %{addr}");
        assert_eq!(svc.t("totally.unknown", "zh-CN"), "totally.unknown");
        assert_eq!(svc.available_locales(), vec!["en_us", "zh-CN"]);
    }

    #[test]
    fn client_locale_lookup_defaults_to_en_us_and_follows_bridge() {
        let svc = LocalLanguageService::new();
        // 未注入桥接：安全回退 en_us。
        assert_eq!(
            svc.t_for_client("qexed.server.started", "00000000-0000-0000-0000-000000000001"),
            "Qexed server started, listening on %{addr}"
        );
        let key = "00000000-0000-0000-0000-000000000001";
        svc.attach_client_locales(Arc::new(move |client: &str| {
            (client == key).then(|| "zh_cn".to_string())
        }));
        assert_eq!(
            svc.t_for_client("qexed.server.started", key),
            "Qexed 服务器已启动，监听 %{addr}"
        );
        assert_eq!(
            svc.t_for_client("qexed.server.started", "other-uuid"),
            "Qexed server started, listening on %{addr}"
        );
    }

    #[test]
    fn set_translations_merges_with_embedded_and_reset_rolls_back() {
        let svc = LocalLanguageService::new();
        let count = svc
            .set_translations("ja_jp", r#"{"qexed.server.started":"サーバー起動"}"#)
            .unwrap();
        assert_eq!(count, 1);
        assert_eq!(svc.t("qexed.server.started", "ja_jp"), "サーバー起動");
        // 未覆盖的 key 仍回退 en_us 内嵌表。
        assert_eq!(
            svc.t("qexed.server.stopping", "ja_jp"),
            "Qexed server is shutting down"
        );
        assert_eq!(svc.available_locales(), vec!["en_us", "ja_jp", "zh-CN"]);
        svc.reset();
        assert_eq!(svc.available_locales(), vec!["en_us", "zh-CN"]);
        assert_eq!(svc.current_locale(), "zh-CN");
    }
}
