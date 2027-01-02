//! 准则内容选择、格式化代码剥离与每玩家接受版本判定。
//!
//! - 内容由宿主通过可注入的 [`CodeOfConductProvider`] 提供 `<lang> -> String`
//!   （核心负责读取 `<root>/codeofconduct/<lang>.txt`，本 crate 不做文件 I/O）；
//! - 客户端语言缺失或对应语言无内容时回退 `en_us`；两处均无有效内容时安全关闭；
//! - 剥离格式化代码：对齐 Wiki 25w36a 与 `StringUtil.stripColor`（`(?i)§[0-9A-FK-OR]`），
//!   额外兼容 `&` 类格式码；
//! - 版本以正文的 Java `String.hashCode()` + UTF-8 字节长度组合哈希表示，
//!   对齐 `ServerData.acceptedCodeOfConduct` 的原版哈希口径，且可跨重启持久化。

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, RwLock};

use qexed_configuration::DEFAULT_CLIENT_LOCALE;
use qexed_kernel::ServiceRegistry;
use qexed_language::LanguageService;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::codec::MAX_CODE_OF_CONDUCT_BYTES;

/// 内容文件目录名（相对服务器根目录，由核心负责读取）。
pub const CONDUCT_DIR: &str = "codeofconduct";
/// 默认/回退语言 ID（Wiki：`en_us`）。
pub const DEFAULT_LOCALE: &str = DEFAULT_CLIENT_LOCALE;

/// 内容提供方：核心/宿主按 `<lang>` 返回 `<root>/codeofconduct/<lang>.txt` 的原始文本。
pub trait CodeOfConductProvider: Send + Sync {
    /// 返回指定语言 ID 的原始文本；不存在返回 `None`。
    fn code_of_conduct(&self, lang: &str) -> Option<String>;
}

/// 内存内容提供方（测试/嵌入式宿主；键为归一化后的语言 ID）。
#[derive(Debug, Clone, Default)]
pub struct MemoryCodeOfConductProvider {
    texts: BTreeMap<String, String>,
}

impl MemoryCodeOfConductProvider {
    /// 创建空提供方。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 插入或覆盖某语言的原始文本。
    pub fn insert(&mut self, lang: impl Into<String>, text: impl Into<String>) {
        self.texts.insert(normalize_lang(&lang.into()), text.into());
    }

    /// 从语言文本对构造提供方。
    #[must_use]
    pub fn from_entries<I, K, V>(entries: I) -> Self
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<String>,
    {
        let mut provider = Self::new();
        for (lang, text) in entries {
            provider.insert(lang, text);
        }
        provider
    }
}

impl CodeOfConductProvider for MemoryCodeOfConductProvider {
    fn code_of_conduct(&self, lang: &str) -> Option<String> {
        self.texts.get(&normalize_lang(lang)).cloned()
    }
}

/// 空内容提供方（无内容时安全关闭）。
#[derive(Debug, Clone, Copy, Default)]
pub struct EmptyCodeOfConductProvider;

impl CodeOfConductProvider for EmptyCodeOfConductProvider {
    fn code_of_conduct(&self, _lang: &str) -> Option<String> {
        None
    }
}

/// 归一化语言 ID：小写、`-` 转 `_`，拒绝路径字符与非法标签。
#[must_use]
pub fn normalize_lang(raw: &str) -> String {
    let trimmed = raw.trim().replace('-', "_").to_ascii_lowercase();
    let bytes = trimmed.as_bytes();
    if !(2..=16).contains(&bytes.len())
        || !bytes[0].is_ascii_alphabetic()
        || !bytes
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || *b == b'_')
    {
        return DEFAULT_LOCALE.to_string();
    }
    trimmed
}

/// 剥离格式化代码（`§x` / `&x`，`x` 为 `0-9`、`a-f`、`k-o`、`r`，大小写不敏感）。
///
/// 与 26.4.1 `StringUtil.stripColor` 的 `(?i)§[0-9A-FK-OR]` 对齐，并按需求兼容 `&` 类格式码。
/// 非格式码（如 `§z`、`& `、单独的 `§`/`&`）保持原样。
#[must_use]
pub fn strip_formatting_codes(input: &str) -> String {
    let mut chars = input.chars().peekable();
    let mut out = String::with_capacity(input.len());
    while let Some(ch) = chars.next() {
        if (ch == '§' || ch == '&')
            && chars
                .peek()
                .is_some_and(|next| is_formatting_code(*next))
        {
            chars.next();
            continue;
        }
        out.push(ch);
    }
    out
}

fn is_formatting_code(ch: char) -> bool {
    matches!(ch, '0'..='9' | 'a'..='f' | 'A'..='F' | 'k'..='o' | 'K'..='O' | 'r' | 'R')
}

/// 按 `stringUtf8(32767)` 上限在字符边界安全截断。
#[must_use]
pub fn truncate_to_wire_limit(text: &str) -> String {
    if text.len() <= MAX_CODE_OF_CONDUCT_BYTES {
        return text.to_string();
    }
    let mut end = MAX_CODE_OF_CONDUCT_BYTES;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_string()
}

/// 计算与 Java `String.hashCode()` 一致的值（按 UTF-16 码元迭代）。
#[must_use]
pub fn java_string_hash(text: &str) -> i32 {
    let mut hash = 0_i32;
    let mut units = [0_u16; 2];
    for ch in text.chars() {
        for unit in ch.encode_utf16(&mut units) {
            hash = hash.wrapping_mul(31).wrapping_add(i32::from(*unit));
        }
    }
    hash
}

/// 准则正文版本：由剥离格式化代码后的正文派生，可跨重启持久化。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ContentVersion(u64);

impl ContentVersion {
    /// 由最终发送给客户端的正文计算版本。
    #[must_use]
    pub fn of(text: &str) -> Self {
        let hash = java_string_hash(text) as u32;
        let len = (text.len().min(u64::from(u32::MAX) as usize)) as u32;
        Self((u64::from(len) << 32) | u64::from(hash))
    }

    /// Java `String.hashCode()` 部分（与原版客户端 `acceptedCodeOfConduct` 对齐）。
    #[must_use]
    pub fn java_hash(self) -> i32 {
        self.0 as u32 as i32
    }

    /// 正文 UTF-8 字节长度部分。
    #[must_use]
    pub fn byte_len(self) -> usize {
        (self.0 >> 32) as usize
    }

    /// 原始 64 位版本值（供持久化存储）。
    #[must_use]
    pub fn raw(self) -> u64 {
        self.0
    }

    /// 从持久化的原始值还原版本。
    #[must_use]
    pub fn from_raw(raw: u64) -> Self {
        Self(raw)
    }
}

/// 每玩家已接受版本的持久化接口（可注入数据库/存档实现；默认内存实现）。
pub trait AcceptedVersionStore: Send + Sync {
    /// 查询玩家已接受的版本；`None` 表示首次加入。
    fn accepted_version(&self, player: Uuid) -> Option<ContentVersion>;

    /// 记录玩家接受了给定版本。
    fn record_accepted(&self, player: Uuid, version: ContentVersion);

    /// 玩家数据移除时调用（默认空操作）。
    fn forget(&self, _player: Uuid) {}
}

/// 内存已接受版本存储。
#[derive(Debug, Default)]
pub struct MemoryAcceptedVersionStore {
    versions: RwLock<HashMap<Uuid, ContentVersion>>,
}

impl MemoryAcceptedVersionStore {
    /// 创建空存储。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 当前记录条数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.versions
            .read()
            .unwrap_or_else(|err| err.into_inner())
            .len()
    }

    /// 是否为空。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl AcceptedVersionStore for MemoryAcceptedVersionStore {
    fn accepted_version(&self, player: Uuid) -> Option<ContentVersion> {
        self.versions
            .read()
            .unwrap_or_else(|err| err.into_inner())
            .get(&player)
            .copied()
    }

    fn record_accepted(&self, player: Uuid, version: ContentVersion) {
        self.versions
            .write()
            .unwrap_or_else(|err| err.into_inner())
            .insert(player, version);
    }

    fn forget(&self, player: Uuid) {
        self.versions
            .write()
            .unwrap_or_else(|err| err.into_inner())
            .remove(&player);
    }
}

/// 选定正文的来源，便于宿主/测试区分本地语言文件、AI 译文与 `en_us` 回退。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContentSource {
    /// `<lang>.txt` 命中。
    LocaleFile,
    /// 可选外部翻译提供方给出的译文。
    Translation,
    /// 缺失时回退权威/`en_us` 文本。
    DefaultFallback,
}

/// 选定并归一化后的准则内容。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectedConduct {
    /// 实际命中的语言 ID（`en_us` 表示回退默认）。
    pub lang: String,
    /// 已剥离格式化代码并满足线格式上限的正文。
    pub text: String,
    /// 正文版本。
    pub version: ContentVersion,
    /// 正文来源。
    pub source: ContentSource,
}

/// 按客户端语言选择内容：优先 `<lang>`，缺失或空白回退 `en_us`，均无内容返回 `None`。
#[must_use]
pub fn select_content(
    provider: &dyn CodeOfConductProvider,
    locale: &str,
) -> Option<SelectedConduct> {
    let lang = normalize_lang(locale);
    let candidates: Vec<String> = if lang == DEFAULT_LOCALE {
        vec![lang]
    } else {
        vec![lang, DEFAULT_LOCALE.to_string()]
    };
    for (index, candidate) in candidates.iter().enumerate() {
        if let Some(raw) = provider.code_of_conduct(candidate) {
            let text = truncate_to_wire_limit(&strip_formatting_codes(&raw));
            if !text.trim().is_empty() {
                let version = ContentVersion::of(&text);
                return Some(SelectedConduct {
                    lang: candidate.clone(),
                    text,
                    version,
                    source: if index == 0 {
                        ContentSource::LocaleFile
                    } else {
                        ContentSource::DefaultFallback
                    },
                });
            }
        }
    }
    None
}

/// 判断给定玩家是否需要显示准则（首次加入 / 接受旧版本）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VersionDecision {
    /// 已接受当前版本，放行。
    UpToDate,
    /// 首次加入或接受了旧版本，需显示。
    MustShow,
}

/// 基于已接受版本与当前正文版本给出判定。
#[must_use]
pub fn version_decision(
    accepted: Option<ContentVersion>,
    current: ContentVersion,
) -> VersionDecision {
    match accepted {
        Some(version) if version == current => VersionDecision::UpToDate,
        _ => VersionDecision::MustShow,
    }
}

/// 准则提示文案的英文回退（无 `LanguageService` 或未知 key 时使用）。
pub const CONDUCT_TITLE_FALLBACK: &str = "Code of Conduct";
pub const CONDUCT_DENIED_FALLBACK: &str = "You must accept the code of conduct to join this server.";
pub const CONDUCT_VERSION_NOTICE_FALLBACK: &str =
    "The code of conduct has been updated (version %{version}). Please review and accept it.";

/// 替换模板中的 `%{name}` 占位符（对齐 `qexed_language` 的插值口径）。
fn interpolate(template: &str, key: &str, value: &str) -> String {
    template.replace(&format!("%{{{key}}}"), value)
}

/// 可选语言服务句柄：持有内核服务注册表或显式注入的服务，
/// 兼容 `qexed.language` 晚于本插件启用；缺失或未知 key 时回退英文文案。
///
/// 准则正文仍由 `<root>/codeofconduct/<lang>.txt` 提供，本类型只负责公共提示文案。
#[derive(Clone, Default)]
pub struct ConductLanguage {
    services: Option<ServiceRegistry>,
    service: Option<Arc<dyn LanguageService>>,
}

impl ConductLanguage {
    /// 由插件服务注册表构造（启用期取一次，热路径按需解析可选服务）。
    #[must_use]
    pub fn new(services: ServiceRegistry) -> Self {
        Self {
            services: Some(services),
            service: None,
        }
    }

    /// 由显式可选语言服务构造（测试/嵌入式宿主）。
    #[must_use]
    pub fn with_service(service: Option<Arc<dyn LanguageService>>) -> Self {
        Self {
            services: None,
            service,
        }
    }

    /// 当前已注册的 `dyn LanguageService`（可选）。
    #[must_use]
    pub fn service(&self) -> Option<Arc<dyn LanguageService>> {
        self.service
            .clone()
            .or_else(|| self.services.as_ref()?.get::<dyn LanguageService>())
    }

    /// 按语言查翻译；缺失服务或未知 key 时回退 `fallback`。
    #[must_use]
    pub fn t(&self, key: &str, locale: &str, fallback: &str) -> String {
        match self.service() {
            Some(service) => {
                let text = service.t(key, locale);
                if text == key {
                    fallback.to_string()
                } else {
                    text
                }
            }
            None => fallback.to_string(),
        }
    }

    /// 按客户端身份查翻译；缺失服务或未知 key 时回退 `fallback`。
    #[must_use]
    pub fn t_for_client(&self, key: &str, client: &str, fallback: &str) -> String {
        match self.service() {
            Some(service) => {
                let text = service.t_for_client(key, client);
                if text == key {
                    fallback.to_string()
                } else {
                    text
                }
            }
            None => fallback.to_string(),
        }
    }
}

/// 准则标题（`conduct.title`）。
#[must_use]
pub fn conduct_title(lang: &ConductLanguage, locale: &str) -> String {
    lang.t("conduct.title", locale, CONDUCT_TITLE_FALLBACK)
}

/// 拒绝进入 Play 的提示（`conduct.denied`）。
#[must_use]
pub fn conduct_denied(lang: &ConductLanguage, locale: &str) -> String {
    lang.t("conduct.denied", locale, CONDUCT_DENIED_FALLBACK)
}

/// 准则版本更新提示（`conduct.version_notice`）。
#[must_use]
pub fn conduct_version_notice(lang: &ConductLanguage, locale: &str, version: u64) -> String {
    let template = lang.t("conduct.version_notice", locale, CONDUCT_VERSION_NOTICE_FALLBACK);
    interpolate(&template, "version", &version.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formatting_codes_are_stripped_for_section_and_ampersand() {
        assert_eq!(
            strip_formatting_codes("§aHello §kSecret §1World §r&cWarn &Khidden&R"),
            "Hello Secret World Warn hidden"
        );
        assert_eq!(strip_formatting_codes("§z & &x A§Z"), "§z & &x A§Z");
        assert_eq!(java_string_hash("abc"), 96354);
    }

    #[test]
    fn select_content_falls_back_to_en_us_and_closes_when_blank() {
        let provider = MemoryCodeOfConductProvider::from_entries([
            ("en_us", "§aEnglish rules"),
            ("zh_cn", "中文规则"),
        ]);
        assert_eq!(
            select_content(&provider, "zh_cn"),
            Some(SelectedConduct {
                lang: "zh_cn".into(),
                text: "中文规则".into(),
                version: ContentVersion::of("中文规则"),
                source: ContentSource::LocaleFile,
            })
        );
        let fallback = select_content(&provider, "fr_fr").unwrap();
        assert_eq!(fallback.lang, "en_us");
        assert_eq!(fallback.source, ContentSource::DefaultFallback);
        assert_eq!(select_content(&provider, "zh_cn").unwrap().text, "中文规则");

        let blank = MemoryCodeOfConductProvider::from_entries([("zh_cn", "  §r  ")]);
        assert_eq!(select_content(&blank, "zh_cn"), None);
        assert_eq!(select_content(&EmptyCodeOfConductProvider, "en_us"), None);
    }

    #[test]
    fn content_version_is_stable_and_distinguishes_edits() {
        let v1 = ContentVersion::of("Rules v1");
        let v2 = ContentVersion::of("Rules v2");
        assert_ne!(v1, v2);
        assert_eq!(ContentVersion::from_raw(v1.raw()), v1);
        assert_eq!(v1.java_hash(), java_string_hash("Rules v1"));
        assert_eq!(v1.byte_len(), "Rules v1".len());
        assert_eq!(version_decision(None, v1), VersionDecision::MustShow);
        assert_eq!(version_decision(Some(v1), v1), VersionDecision::UpToDate);
        assert_eq!(version_decision(Some(v2), v1), VersionDecision::MustShow);
    }
}
