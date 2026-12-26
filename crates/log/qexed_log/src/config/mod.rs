use qexed_doc_macros::Doc;
use serde::{Deserialize, Serialize};

pub mod loglevel;
pub mod mode;

use self::loglevel::LogLevel;

/// ```autodoc
/// <Name>qexed.crates.log.config.LogConfig</Name>
/// <Attr name="writable" />
/// ```
#[qexed_config_macros::app_config("/", "log")]
#[derive(Debug, Serialize, Deserialize, Doc)]
pub struct LogConfig {
    /// ```autodoc
    /// <Name>qexed.crates.log.config.LogConfig.level</Name>
    /// <Value name="system">LogLevel::default()</Value>
    /// <Default>Info</Default>
    /// ```
    pub level: loglevel::LogLevel,
    /// ```autodoc
    /// <Name>qexed.crates.log.config.LogConfig.filename</Name>
    /// <Default>./log/qexed.log</Default>
    /// ```
    pub filename: String,
    /// ```autodoc
    /// <Name>qexed.crates.log.config.LogConfig.mode</Name>
    /// <Default>DAY</Default>
    /// ```
    pub mode: mode::MODE,
    /// ```autodoc
    /// <Name>qexed.crates.log.config.LogConfig.maxbackups</Name>
    /// <Default>30</Default>
    /// ```
    pub maxbackups: u32,
    /// ```autodoc
    /// <Name>qexed.crates.log.config.LogConfig.compress</Name>
    /// <Default>true</Default>
    /// ```
    pub compress: bool,
    /// ```autodoc
    /// <Name>qexed.crates.log.config.LogConfig.json</Name>
    /// <Default>false</Default>
    /// ```
    pub json: bool,
}

impl Default for LogConfig {
    fn default() -> Self {
        Self {
            level: loglevel::LogLevel::default(),
            filename: "./log/qexed.log".to_string(),
            mode: mode::MODE::default(),
            maxbackups: 30,
            compress: true,
            json: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tip_and_warn_kinds() {
        let schema = LogConfig::schema();
        let json = schema.fields.iter().find(|f| f.path == "json").unwrap();
        assert!(json.warn.is_none());
        assert!(json.tip.is_none());
        let text = qexed_doc::classify_i18n_text("开启后日志输出为 JSON 格式，便于采集");
        assert_eq!(text.kind, qexed_doc::I18nTextKind::Text);
        let forced = qexed_doc::classify_i18n_text("text:qexed.looks.like.key");
        assert_eq!(forced.kind, qexed_doc::I18nTextKind::Text);
        let key = qexed_doc::classify_i18n_text("qexed.log.some.key");
        assert_eq!(key.kind, qexed_doc::I18nTextKind::I18n);
        let parsed: qexed_doc::serde_json::Value =
            qexed_doc::serde_json::from_str(&LogConfig::schema_json()).unwrap();
        assert_eq!(parsed["fields"].as_array().unwrap().len(), 6);
        let sample = qexed_doc::classify_i18n_text("qexed.some.key");
        let encoded = qexed_doc::serde_json::to_string(&sample).unwrap();
        assert_eq!(encoded, "{\"kind\":\"i18n\",\"value\":\"qexed.some.key\"}");
    }
}
