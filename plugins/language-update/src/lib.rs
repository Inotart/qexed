//! `qexed_language_update`：可选非内置多语言在线更新插件（MIT）。
//!
//! 将基于 HTTP 的语言文档/翻译拉取与缓存能力从内置 `qexed.language` 剥离。
//! **无此插件时 `qexed.language`（`id = "qexed.language"`）完全正常工作**，仅使用
//! 编译期内嵌的中英文表与本地缓存查询。

pub mod config;
pub mod error;
pub mod plugin;
pub mod service;
pub mod store;

pub use config::{CONFIG_NAME, DEFAULT_SERVER_URL, UpdateConfig, saved_config_name};
pub use error::UpdateError;
pub use plugin::{PLUGIN_ID, QexedLanguageUpdatePlugin, UpdateController};
pub use store::{CoreConfigStore, MemoryStore, TranslationStore};
