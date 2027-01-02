use qexed_doc::Doc;
use serde::{Deserialize, Serialize};

/// 内置多语言配置（仅本地语言选择；远程下载配置已迁至可选插件 `qexed_language_update`）。
///
/// ```autodoc
/// <Name>qexed.crates.language.config.LanguageConfig</Name>
/// <Attr name="writable" />
/// ```
#[qexed_config::app_config("/", "language")]
#[derive(Debug, Serialize, Deserialize, Doc)]
pub struct LanguageConfig {
    /// ```autodoc
    /// <Name>qexed.crates.language.config.LanguageConfig.enable</Name>
    /// <Default>true</Default>
    /// ```
    pub enable: bool,
    /// ```autodoc
    /// <Name>qexed.crates.language.config.LanguageConfig.language</Name>
    /// <Default>zh-CN</Default>
    /// ```
    pub language: String,
}

qexed_doc::register_doc_config!(LanguageConfig, 10);

impl Default for LanguageConfig {
    fn default() -> Self {
        Self {
            enable: true,
            language: "zh-CN".to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use qexed_config::Config;

    #[test]
    fn registered_in_doc_export() {
        let items = qexed_doc::export_items().expect("export_items should succeed");
        let item = items
            .iter()
            .find(|it| it.path == LanguageConfig::PATH && it.name == "language")
            .expect("LanguageConfig must be registered for doc export");
        assert_eq!(item.name, "language");
        assert!(!item.schema.fields.is_empty(), "schema must be non-empty");
        assert!(!item.data.is_empty(), "data must be non-empty");
    }

    #[test]
    fn local_only_schema_has_no_network_fields() {
        let schema = LanguageConfig::schema();
        let paths: Vec<&str> = schema.fields.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(paths, vec!["enable", "language"]);
        assert!(!paths.iter().any(|p| p.contains("server_url")));
    }

    #[test]
    fn storage_dir_under_config_path() {
        let tmp = std::env::temp_dir().join("qexed_lang_test_cfg");
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        qexed_config::init_config_path(tmp.clone()).unwrap();
        let dir = crate::storage_dir().unwrap();
        assert_eq!(dir, tmp.join("languages"));
    }
}
