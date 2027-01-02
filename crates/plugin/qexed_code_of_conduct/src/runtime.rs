//! 准则运行时：整合核心配置、语言、内容选择、版本持久化、状态机与钩子。
//!
//! 核心接线点（不改变现有核心代码即可注入）：
//! - `PluginConfigRead` JSON → [`CodeOfConductRuntime::apply_core_config`]；
//! - `ConfigurationHooks::on_client_information` → [`CodeOfConductRuntime::on_client_information`]；
//! - `ConfigurationHooks::client_locales()` / `qexed_configuration::client_locales()` →
//!   [`CoreClientLocaleSource`]（按玩家 UUID 查询 `client_locale_opt`）；
//! - `ClientboundCodeOfConductPacket` 发送时机由 [`CodeOfConductRuntime::start_configuration`]
//!   返回 [`ConductAction::Show`] 驱动；客户端 `minecraft:accept_code_of_conduct` 帧经
//!   [`decode_client_response_frame`] 转为 [`PlayerResponse::Acknowledge`] 后调用
//!   [`CodeOfConductRuntime::handle_response`]。

use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use qexed_configuration::{ClientLocaleKey, client_locales, normalize_client_locale};
use qexed_kernel::ServiceRegistry;
use qexed_language::LanguageService;
use uuid::Uuid;

use crate::codec::{
    CodecError, ClientboundCodeOfConductPacket, decode_frame_serverbound,
};
use crate::conduct::{
    AcceptedVersionStore, CodeOfConductProvider, ConductLanguage, ContentSource, ContentVersion,
    DEFAULT_LOCALE, MemoryAcceptedVersionStore, MemoryCodeOfConductProvider, SelectedConduct,
    conduct_denied, conduct_title, conduct_version_notice, normalize_lang, strip_formatting_codes,
    truncate_to_wire_limit, version_decision, VersionDecision,
};
use crate::config::ConductCoreConfig;
use crate::hook::{CodeOfConductHooks, CodeOfConductRequest, HookOutcome, PlayerResponse};
use crate::translation::{SaveTranslationCallback, TranslationProvider, TranslationState};

/// 运行时的动作输出。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConductAction {
    /// 放行 Configuration → Play。
    AllowPlay,
    /// 发送 `ClientboundCodeOfConductPacket` 并等待客户端 `Acknowledge` / `Disconnect`。
    Show(ClientboundCodeOfConductPacket),
    /// 拒绝进入 Play（`Disconnect` 或尚未确认）。
    Deny,
}

impl ConductAction {
    /// 取出待发送的包（若有）。
    #[must_use]
    pub fn packet(&self) -> Option<&ClientboundCodeOfConductPacket> {
        match self {
            Self::Show(packet) => Some(packet),
            _ => None,
        }
    }

    /// 编码为完整 779 Configuration Clientbound 帧（若有）。
    #[must_use]
    pub fn encode_frame(&self) -> Option<Vec<u8>> {
        self.packet().map(ClientboundCodeOfConductPacket::encode_frame)
    }
}

/// 客户端语言来源（按玩家查询）；核心默认实现读取 `qexed_configuration::client_locales()`。
pub trait ClientLocaleSource: Send + Sync {
    /// 返回已记录的客户端语言；未记录返回 `None`。
    fn client_locale(&self, player: Uuid) -> Option<String>;
}

/// 读取核心 `ConfigurationHooks::client_locales()` 写入的进程级语言表。
#[derive(Debug, Clone, Copy, Default)]
pub struct CoreClientLocaleSource;

impl ClientLocaleSource for CoreClientLocaleSource {
    fn client_locale(&self, player: Uuid) -> Option<String> {
        client_locales().client_locale_opt(ClientLocaleKey::uuid(player))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SessionPhase {
    Idle,
    Awaiting { version: ContentVersion },
    Accepted,
    Disconnected,
    NotRequired,
}

#[derive(Debug, Clone, Copy)]
struct Session {
    phase: SessionPhase,
}

struct CompositeProvider {
    primary: MemoryCodeOfConductProvider,
    fallback: Arc<dyn CodeOfConductProvider>,
}

impl CodeOfConductProvider for CompositeProvider {
    fn code_of_conduct(&self, lang: &str) -> Option<String> {
        self.primary
            .code_of_conduct(lang)
            .or_else(|| self.fallback.code_of_conduct(lang))
    }
}

/// 准则判定与状态机运行时（`Clone` 共享状态）。
#[derive(Clone)]
pub struct CodeOfConductRuntime {
    config: Arc<RwLock<ConductCoreConfig>>,
    host_provider: Arc<dyn CodeOfConductProvider>,
    config_texts: Arc<RwLock<MemoryCodeOfConductProvider>>,
    store: Arc<dyn AcceptedVersionStore>,
    locale_source: Arc<RwLock<Arc<dyn ClientLocaleSource>>>,
    per_player_locale: Arc<RwLock<HashMap<Uuid, String>>>,
    connection_locale: Arc<RwLock<Option<String>>>,
    sessions: Arc<RwLock<HashMap<Uuid, Session>>>,
    hooks: CodeOfConductHooks,
    translation: TranslationState,
    language: Arc<RwLock<ConductLanguage>>,
}

impl std::fmt::Debug for CodeOfConductRuntime {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CodeOfConductRuntime")
            .field("enabled", &self.is_enabled())
            .field("sessions", &self.sessions.read().unwrap_or_else(|e| e.into_inner()).len())
            .field("hooks", &self.hooks)
            .finish()
    }
}

impl CodeOfConductRuntime {
    /// 使用宿主注入的内容提供方与接受版本存储构造运行时（默认关闭，直到配置事件开启）。
    #[must_use]
    pub fn new(
        provider: Arc<dyn CodeOfConductProvider>,
        store: Arc<dyn AcceptedVersionStore>,
    ) -> Self {
        Self::with_locale_source(provider, store, Arc::new(CoreClientLocaleSource))
    }

    /// 显式指定客户端语言来源（测试/自定义宿主）。
    #[must_use]
    pub fn with_locale_source(
        provider: Arc<dyn CodeOfConductProvider>,
        store: Arc<dyn AcceptedVersionStore>,
        locale_source: Arc<dyn ClientLocaleSource>,
    ) -> Self {
        Self {
            config: Arc::new(RwLock::new(ConductCoreConfig::default())),
            host_provider: provider,
            config_texts: Arc::new(RwLock::new(MemoryCodeOfConductProvider::new())),
            store,
            locale_source: Arc::new(RwLock::new(locale_source)),
            per_player_locale: Arc::new(RwLock::new(HashMap::new())),
            connection_locale: Arc::new(RwLock::new(None)),
            sessions: Arc::new(RwLock::new(HashMap::new())),
            hooks: CodeOfConductHooks::new(),
            translation: TranslationState::new(),
            language: Arc::new(RwLock::new(ConductLanguage::default())),
        }
    }

    /// 使用默认内存存储构造运行时。
    #[must_use]
    pub fn with_memory_store(provider: Arc<dyn CodeOfConductProvider>) -> Self {
        Self::new(provider, Arc::new(MemoryAcceptedVersionStore::new()))
    }

    /// 钩子聚合表（供第三方插件顶替判定逻辑）。
    #[must_use]
    pub fn hooks(&self) -> &CodeOfConductHooks {
        &self.hooks
    }

    /// 接受版本存储句柄（供宿主持久化/预热）。
    #[must_use]
    pub fn accepted_store(&self) -> Arc<dyn AcceptedVersionStore> {
        self.store.clone()
    }

    /// 消费核心 `PluginConfigRead` 的规范化 JSON。
    pub fn apply_core_config(&self, config: ConductCoreConfig) {
        let mut texts = MemoryCodeOfConductProvider::new();
        for (lang, text) in &config.texts {
            texts.insert(lang.clone(), text.clone());
        }
        *self.config_texts.write().unwrap_or_else(|err| err.into_inner()) = texts;
        *self.config.write().unwrap_or_else(|err| err.into_inner()) = config;
    }

    /// 当前 `enable-code-of-conduct` 开关。
    #[must_use]
    pub fn is_enabled(&self) -> bool {
        self.config
            .read()
            .unwrap_or_else(|err| err.into_inner())
            .enable_code_of_conduct
    }

    /// 注入客户端语言来源（默认核心 `client_locales()`）。
    pub fn set_locale_source(&self, source: Arc<dyn ClientLocaleSource>) {
        *self.locale_source.write().unwrap_or_else(|err| err.into_inner()) = source;
    }

    /// 核心 `ConfigurationHooks::on_client_information` 回调入口（连接级语言）。
    pub fn on_client_information(&self, locale: &str) {
        let normalized = normalize_lang(normalize_client_locale(locale));
        *self.connection_locale.write().unwrap_or_else(|err| err.into_inner()) =
            Some(normalized);
    }

    /// 记录玩家级客户端语言（`ClientLocaleRegistry::subscribe` 入口）。
    pub fn set_player_locale(&self, player: Uuid, locale: &str) {
        self.per_player_locale
            .write()
            .unwrap_or_else(|err| err.into_inner())
            .insert(player, normalize_lang(normalize_client_locale(locale)));
    }

    /// 移除玩家级语言缓存（连接结束）。
    pub fn clear_player_locale(&self, player: Uuid) {
        self.per_player_locale
            .write()
            .unwrap_or_else(|err| err.into_inner())
            .remove(&player);
    }

    /// 当前解析到的客户端语言（玩家级 → 核心表 → 连接级 → `en_us`）。
    #[must_use]
    pub fn client_locale(&self, player: Uuid) -> String {
        if let Some(locale) = self
            .per_player_locale
            .read()
            .unwrap_or_else(|err| err.into_inner())
            .get(&player)
        {
            return locale.clone();
        }
        let source = self.locale_source.read().unwrap_or_else(|err| err.into_inner()).clone();
        if let Some(locale) = source.client_locale(player) {
            return normalize_lang(&locale);
        }
        self.connection_locale
            .read()
            .unwrap_or_else(|err| err.into_inner())
            .clone()
            .unwrap_or_else(|| DEFAULT_LOCALE.to_string())
    }

    /// 可选翻译扩展点状态（默认无 provider、无保存回调）。
    #[must_use]
    pub fn translation_state(&self) -> &TranslationState {
        &self.translation
    }

    /// 挂载内核服务注册表，供后续按需解析可选 `dyn LanguageService`。
    pub fn set_language_services(&self, services: ServiceRegistry) {
        *self.language.write().unwrap_or_else(|err| err.into_inner()) =
            ConductLanguage::new(services);
    }

    /// 注入显式可选语言服务（测试/嵌入式宿主）。
    pub fn set_language_service(&self, service: Option<Arc<dyn LanguageService>>) {
        *self.language.write().unwrap_or_else(|err| err.into_inner()) =
            ConductLanguage::with_service(service);
    }

    /// 按玩家客户端语言渲染准则标题（`conduct.title`）。
    #[must_use]
    pub fn title(&self, player: Uuid) -> String {
        let locale = self.client_locale(player);
        let lang = self.language.read().unwrap_or_else(|err| err.into_inner()).clone();
        conduct_title(&lang, &locale)
    }

    /// 按玩家客户端语言渲染拒绝进入提示（`conduct.denied`）。
    #[must_use]
    pub fn denial_message(&self, player: Uuid) -> String {
        let locale = self.client_locale(player);
        let lang = self.language.read().unwrap_or_else(|err| err.into_inner()).clone();
        conduct_denied(&lang, &locale)
    }

    /// 按玩家客户端语言渲染准则版本更新提示（`conduct.version_notice`）。
    #[must_use]
    pub fn version_notice(&self, player: Uuid, version: ContentVersion) -> String {
        let locale = self.client_locale(player);
        let lang = self.language.read().unwrap_or_else(|err| err.into_inner()).clone();
        conduct_version_notice(&lang, &locale, version.raw())
    }

    /// 安装/移除外部翻译提供方；`None` 时严格按 Wiki 回退 `en_us`。
    pub fn set_translation_provider(&self, provider: Option<Arc<dyn TranslationProvider>>) {
        self.translation.set_provider(provider);
    }

    /// 安装保存译文回调（宿主可经 `PluginConfigSave` 请求核心持久化）。
    pub fn set_save_translation_callback(&self, callback: Option<SaveTranslationCallback>) {
        self.translation.set_save_callback(callback);
    }

    /// 异步翻译完成后回填译文，并触发保存回调；权威正文版本不匹配时忽略。
    pub fn publish_translation(
        &self,
        lang: &str,
        translated: &str,
        authoritative_text: &str,
    ) -> bool {
        let authoritative = truncate_to_wire_limit(&strip_formatting_codes(authoritative_text));
        if authoritative.trim().is_empty() {
            return false;
        }
        let clean = truncate_to_wire_limit(&strip_formatting_codes(translated));
        if clean.trim().is_empty() {
            return false;
        }
        let lang = normalize_lang(lang);
        if lang == normalize_lang(&self.config.read().unwrap_or_else(|err| err.into_inner()).authoritative_lang) {
            return false;
        }
        let version = ContentVersion::of(&authoritative);
        self.store_translation(&lang, version, clean);
        true
    }

    fn store_translation(&self, lang: &str, authoritative_version: ContentVersion, clean: String) {
        self.translation
            .cache()
            .insert(lang.to_string(), authoritative_version, clean.clone());
        self.translation.notify_saved(lang, &clean);
    }

    fn composite_provider(&self) -> CompositeProvider {
        CompositeProvider {
            primary: self
                .config_texts
                .read()
                .unwrap_or_else(|err| err.into_inner())
                .clone(),
            fallback: self.host_provider.clone(),
        }
    }

    /// 按当前语言选择内容：本地 `<lang>.txt` → 可选 AI 译文 → 权威/`en_us` 回退。
    #[must_use]
    pub fn selected_content(&self, locale: &str) -> Option<SelectedConduct> {
        let lang = normalize_lang(locale);
        let composite = self.composite_provider();
        if let Some(raw) = composite.code_of_conduct(&lang) {
            let text = truncate_to_wire_limit(&strip_formatting_codes(&raw));
            if !text.trim().is_empty() {
                return Some(SelectedConduct {
                    lang,
                    version: ContentVersion::of(&text),
                    text,
                    source: ContentSource::LocaleFile,
                });
            }
        }

        let (authoritative_lang, ai_enabled) = {
            let config = self.config.read().unwrap_or_else(|err| err.into_inner());
            (normalize_lang(&config.authoritative_lang), config.enable_ai_translation)
        };
        let candidates: Vec<String> = if authoritative_lang == DEFAULT_LOCALE {
            vec![authoritative_lang.clone()]
        } else {
            vec![authoritative_lang.clone(), DEFAULT_LOCALE.to_string()]
        };
        let mut authoritative = None;
        for candidate in candidates {
            if let Some(raw) = composite.code_of_conduct(&candidate) {
                let text = truncate_to_wire_limit(&strip_formatting_codes(&raw));
                if !text.trim().is_empty() {
                    authoritative = Some((candidate, text));
                    break;
                }
            }
        }
        let (fallback_lang, authoritative_text) = authoritative?;
        let authoritative_version = ContentVersion::of(&authoritative_text);

        if ai_enabled && lang != authoritative_lang {
            if let Some(cached) = self.translation.cache().get(&lang, authoritative_version) {
                let text = truncate_to_wire_limit(&strip_formatting_codes(&cached));
                if !text.trim().is_empty() {
                    return Some(SelectedConduct {
                        lang,
                        version: ContentVersion::of(&text),
                        text,
                        source: ContentSource::Translation,
                    });
                }
            }
            // 不持锁调用外部 provider；Ok(None)/Err/空白均立即回退权威文本，绝不阻塞 Configuration。
            if let Ok(Some(translated)) = self.translation.translate(
                &authoritative_text,
                &lang,
                &authoritative_lang,
            ) {
                let text = truncate_to_wire_limit(&strip_formatting_codes(&translated));
                if !text.trim().is_empty() {
                    self.store_translation(&lang, authoritative_version, text.clone());
                    return Some(SelectedConduct {
                        lang,
                        version: ContentVersion::of(&text),
                        text,
                        source: ContentSource::Translation,
                    });
                }
            }
        }

        Some(SelectedConduct {
            lang: fallback_lang,
            text: authoritative_text,
            version: authoritative_version,
            source: ContentSource::DefaultFallback,
        })
    }

    /// Configuration 阶段决定是否需要显示准则。
    #[must_use]
    pub fn start_configuration(&self, player: Uuid) -> ConductAction {
        let locale = self.client_locale(player);
        let accepted = self.store.accepted_version(player);
        let request = CodeOfConductRequest {
            player,
            locale: &locale,
            enabled: self.is_enabled(),
            accepted_version: accepted,
        };
        if let Some(outcome) = self.hooks.decide(&request) {
            return self.apply_hook_outcome(player, outcome, accepted);
        }
        if !self.is_enabled() {
            self.set_phase(player, SessionPhase::NotRequired);
            return ConductAction::AllowPlay;
        }
        let Some(selected) = self.selected_content(&locale) else {
            // 无有效文本（含 `en_us` 回退也为空）：安全关闭，不拦连接。
            self.set_phase(player, SessionPhase::NotRequired);
            return ConductAction::AllowPlay;
        };
        match version_decision(accepted, selected.version) {
            VersionDecision::UpToDate => {
                self.set_phase(player, SessionPhase::Accepted);
                ConductAction::AllowPlay
            }
            VersionDecision::MustShow => {
                self.set_phase(player, SessionPhase::Awaiting {
                    version: selected.version,
                });
                ConductAction::Show(ClientboundCodeOfConductPacket::new(selected.text))
            }
        }
    }

    /// 处理玩家响应（`Acknowledge` / `Disconnect`）。
    #[must_use]
    pub fn handle_response(&self, player: Uuid, response: PlayerResponse) -> ConductAction {
        if let Some(outcome) = self.hooks.on_response(player, response) {
            let accepted = self.store.accepted_version(player);
            return self.apply_hook_outcome(player, outcome, accepted);
        }
        let phase = self.session_phase(player);
        match (phase, response) {
            (SessionPhase::Disconnected, _) => ConductAction::Deny,
            (SessionPhase::Awaiting { version }, PlayerResponse::Acknowledge) => {
                self.store.record_accepted(player, version);
                self.set_phase(player, SessionPhase::Accepted);
                ConductAction::AllowPlay
            }
            (SessionPhase::Awaiting { .. }, PlayerResponse::Disconnect)
            | (SessionPhase::Idle, _)
            | (SessionPhase::NotRequired, PlayerResponse::Disconnect)
            | (SessionPhase::Accepted, PlayerResponse::Disconnect) => {
                self.set_phase(player, SessionPhase::Disconnected);
                ConductAction::Deny
            }
            (SessionPhase::Accepted | SessionPhase::NotRequired, PlayerResponse::Acknowledge) => {
                ConductAction::AllowPlay
            }
        }
    }

    /// 是否允许从 Configuration 进入 Play（已接受或无需显示）。
    #[must_use]
    pub fn can_enter_play(&self, player: Uuid) -> bool {
        matches!(
            self.session_phase(player),
            SessionPhase::Accepted | SessionPhase::NotRequired
        )
    }

    /// 连接结束清理会话与语言缓存（不影响已持久化接受版本）。
    pub fn end_connection(&self, player: Uuid) {
        self.sessions
            .write()
            .unwrap_or_else(|err| err.into_inner())
            .remove(&player);
        self.clear_player_locale(player);
    }

    fn session_phase(&self, player: Uuid) -> SessionPhase {
        self.sessions
            .read()
            .unwrap_or_else(|err| err.into_inner())
            .get(&player)
            .map_or(SessionPhase::Idle, |session| session.phase)
    }

    fn set_phase(&self, player: Uuid, phase: SessionPhase) {
        self.sessions
            .write()
            .unwrap_or_else(|err| err.into_inner())
            .insert(player, Session { phase });
    }

    fn apply_hook_outcome(
        &self,
        player: Uuid,
        outcome: HookOutcome,
        accepted: Option<ContentVersion>,
    ) -> ConductAction {
        match outcome {
            HookOutcome::Allow => {
                if let (Some(version), SessionPhase::Awaiting { .. }) =
                    (accepted, self.session_phase(player))
                {
                    self.store.record_accepted(player, version);
                }
                self.set_phase(player, SessionPhase::Accepted);
                ConductAction::AllowPlay
            }
            HookOutcome::Show(raw) => {
                let text = truncate_to_wire_limit(&strip_formatting_codes(&raw));
                if text.trim().is_empty() {
                    self.set_phase(player, SessionPhase::NotRequired);
                    return ConductAction::AllowPlay;
                }
                self.set_phase(player, SessionPhase::Awaiting {
                    version: ContentVersion::of(&text),
                });
                ConductAction::Show(ClientboundCodeOfConductPacket::new(text))
            }
            HookOutcome::Deny => {
                self.set_phase(player, SessionPhase::Disconnected);
                ConductAction::Deny
            }
        }
    }
}

/// 将 779 Configuration Serverbound 帧解码为玩家响应。
///
/// `minecraft:accept_code_of_conduct`（ID 9）= [`PlayerResponse::Acknowledge`]；
/// 其他包 ID（例如客户端试图直接发 `finish_configuration`）返回错误，调用方应拒绝进入 Play。
pub fn decode_client_response_frame(frame: &[u8]) -> Result<PlayerResponse, CodecError> {
    decode_frame_serverbound(frame).map(|_| PlayerResponse::Acknowledge)
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::conduct::MemoryCodeOfConductProvider;

    #[test]
    fn disabled_and_missing_content_never_block() {
        let provider = Arc::new(MemoryCodeOfConductProvider::from_entries([(
            "en_us", "Rules",
        )]));
        let runtime = CodeOfConductRuntime::with_memory_store(provider);
        let player = Uuid::from_u128(1);
        assert_eq!(runtime.start_configuration(player), ConductAction::AllowPlay);
        assert!(runtime.can_enter_play(player));

        runtime.apply_core_config(ConductCoreConfig {
            enable_code_of_conduct: true,
            ..ConductCoreConfig::default()
        });
        let other = Uuid::from_u128(2);
        assert!(matches!(runtime.start_configuration(other), ConductAction::Show(_)));
        assert!(!runtime.can_enter_play(other));
    }
}
