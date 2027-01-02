//! 核心配置事件消费模型（仅 `serde_json`，不直接读写任何配置文件）。
//!
//! `server.properties` 的 `enable-code-of-conduct` 与 `<root>/codeofconduct/*.txt`
//! 的内容均由核心读取后，经 [`qexed_kernel::PluginConfigRead`] 的规范化 JSON
//! 定向推送给 `qexed.code_of_conduct`；[`qexed_config::Config`] 1.0.0 仅用于声明
//! 配置路径/名称元数据，不触碰磁盘。

use std::collections::BTreeMap;

use qexed_config::Config as QexedConfig;
use serde::{Deserialize, Serialize};

use crate::conduct::DEFAULT_LOCALE;

/// 插件配置目录（相对服务器根目录，仅供核心定位；本插件不直接访问）。
pub const CONFIG_PATH: &str = "plugins/qexed.code_of_conduct/config";
/// 插件配置名（不含 `.toml` 后缀）。
pub const CONFIG_NAME: &str = "code_of_conduct";
/// 核心推送 `server.properties` 语义时可使用的附加配置名。
pub const SERVER_CONFIG_NAMES: &[&str] = &["server", "server.properties"];

/// `PluginConfigRead.content` 的规范化 JSON 视图（所有字段可省略，默认关闭）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ConductCoreConfig {
    /// `server.properties` 的 `enable-code-of-conduct`；默认 `false`（与原版一致）。
    #[serde(
        alias = "enable-code-of-conduct",
        alias = "enable_code_of_conduct",
        alias = "enableCodeOfConduct"
    )]
    pub enable_code_of_conduct: bool,
    /// 核心读取 `<root>/codeofconduct/<lang>.txt` 后推送的语言 -> 正文映射。
    #[serde(alias = "code_of_conduct", alias = "codeofconduct")]
    pub texts: BTreeMap<String, String>,
    /// 可选：是否允许在 `<lang>.txt` 缺失时使用外部翻译服务（默认关闭，保持 Wiki 原样回退）。
    #[serde(
        alias = "enable-ai-translation",
        alias = "enable_ai_translation",
        alias = "enableAiTranslation"
    )]
    pub enable_ai_translation: bool,
    /// 权威语言 ID（AI 翻译的源语言，默认 `en_us`）。
    #[serde(alias = "authoritative-language", alias = "authoritative_language")]
    pub authoritative_lang: String,
}

impl Default for ConductCoreConfig {
    fn default() -> Self {
        Self {
            enable_code_of_conduct: false,
            texts: BTreeMap::new(),
            enable_ai_translation: false,
            authoritative_lang: DEFAULT_LOCALE.to_string(),
        }
    }
}

impl QexedConfig for ConductCoreConfig {
    const PATH: &'static str = CONFIG_PATH;
    const NAME: &'static str = CONFIG_NAME;
}

impl ConductCoreConfig {
    /// 消费核心 `PluginConfigRead.content` 给出的规范化 JSON。
    pub fn from_core_json(json: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(json)
    }

    /// 生成核心 `PluginConfigSave.content` 所需的规范化 JSON。
    pub fn to_core_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string(self)
    }

    /// 是否为本插件关心的配置名。
    #[must_use]
    pub fn accepts_name(name: &str) -> bool {
        name == CONFIG_NAME || SERVER_CONFIG_NAMES.contains(&name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn core_json_accepts_server_properties_key_and_texts() {
        let json = r#"{
            "enable-code-of-conduct": true,
            "texts": { "en_us": "Be nice", "zh_cn": "请友善" }
        }"#;
        let cfg = ConductCoreConfig::from_core_json(json).expect("valid JSON");
        assert!(cfg.enable_code_of_conduct);
        assert_eq!(cfg.texts.get("zh_cn").map(String::as_str), Some("请友善"));
        assert_eq!(cfg.to_core_json().expect("serialize"), serde_json::to_string(&cfg).unwrap());
        assert!(ConductCoreConfig::accepts_name("code_of_conduct"));
        assert!(ConductCoreConfig::accepts_name("server"));
        assert!(!ConductCoreConfig::accepts_name("other"));
        assert_eq!(ConductCoreConfig::default(), ConductCoreConfig::from_core_json("{}").unwrap());
        assert!(!ConductCoreConfig::default().enable_ai_translation);
        assert_eq!(ConductCoreConfig::default().authoritative_lang, "en_us");
        let ai = ConductCoreConfig::from_core_json(r#"{"enable-ai-translation": true, "authoritative-language": "en_us"}"#).unwrap();
        assert!(ai.enable_ai_translation);
        assert_eq!(ai.authoritative_lang, "en_us");
        assert_eq!(ConductCoreConfig::PATH, CONFIG_PATH);
        assert_eq!(ConductCoreConfig::NAME, CONFIG_NAME);
    }
}
