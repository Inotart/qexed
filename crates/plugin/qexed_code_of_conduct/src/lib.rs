//! `qexed_code_of_conduct`：默认内建 MIT 行为准则插件（MC Java 26.4.1 / 协议 779）。
//!
//! 对齐 MC Wiki《Server Code of Conduct》与 `joined-26.4.1.jar`：
//! - `server.properties` 的 `enable-code-of-conduct` 由核心经 `PluginConfigRead` JSON 推送；
//! - `<root>/codeofconduct/<lang>.txt` 由核心读取后通过可注入 [`CodeOfConductProvider`] 提供，
//!   本插件不直接读盘；
//! - 首次加入或接受旧版本时在 Configuration 阶段发送 `ClientboundCodeOfConductPacket`
//!   （779 ID 20，UTF-8 字符串，上限 32767 字节）；客户端 `Acknowledge` 对应
//!   `ServerboundAcceptCodeOfConductPacket`（779 ID 9，空载荷），`Disconnect` 拒绝进入 Play；
//! - 客户端语言来自核心 `ConfigurationHooks::on_client_information` /
//!   `client_locales()`，缺失语言回退 `en_us`；格式化代码在显示前剥离；
//! - [`CodeOfConductHook`] 允许第三方短路顶替内容与判定逻辑，卸载自动恢复默认；
//! - [`TranslationProvider`] 为可选外部 AI 翻译服务契约（默认空实现，缺失语言回退
//!   `en_us`，无硬依赖、不阻塞 Configuration）。

pub mod codec;
pub mod conduct;
pub mod config;
pub mod hook;
pub mod plugin;
pub mod runtime;
pub mod translation;

pub use codec::{
    CLIENTBOUND_CODE_OF_CONDUCT_ID, MAX_CODE_OF_CONDUCT_BYTES,
    SERVERBOUND_ACCEPT_CODE_OF_CONDUCT_ID, CodecError, ClientboundCodeOfConductPacket,
    ServerboundAcceptCodeOfConductPacket, decode_clientbound, decode_frame_clientbound,
    decode_frame_serverbound, decode_serverbound, encode_clientbound, encode_frame_clientbound,
    encode_frame_serverbound, encode_serverbound, read_varint, write_varint,
};
pub use conduct::{
    CONDUCT_DIR, DEFAULT_LOCALE, AcceptedVersionStore, CodeOfConductProvider, ContentSource,
    ContentVersion, EmptyCodeOfConductProvider, MemoryAcceptedVersionStore,
    MemoryCodeOfConductProvider, SelectedConduct, VersionDecision, normalize_lang,
    select_content, strip_formatting_codes,
};
pub use config::{CONFIG_NAME, CONFIG_PATH, ConductCoreConfig, SERVER_CONFIG_NAMES};
pub use hook::{
    CodeOfConductHook, CodeOfConductHooks, CodeOfConductRequest, DefaultCodeOfConductHook,
    FnCodeOfConductHook, HookLease, HookOutcome, PlayerResponse,
};
pub use plugin::{
    PLUGIN_ID, CodeOfConductConfigurationHooks, QexedCodeOfConductPlugin,
};
pub use runtime::{
    ClientLocaleSource, ConductAction, CoreClientLocaleSource, CodeOfConductRuntime,
    decode_client_response_frame,
};
pub use translation::{
    CachedTranslation, NoopTranslationProvider, SaveTranslationCallback, TranslationCache,
    TranslationError, TranslationProvider, TranslationState,
};
