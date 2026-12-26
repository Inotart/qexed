//! v4 服务端插件宿主配置兼容结构（经济与结构化存储）。
//! 字段与 v4 `qexed_config::app::qexed::server` 对齐，默认使用本地 SQLite，
//! 可选 MySQL / MongoDB / Redis 引擎由 r1 配置层按需注入。

pub mod mongodb;
pub mod mysql;
pub mod pika;

use serde::{Deserialize, Serialize};

pub use mongodb::MongoConfig;
pub use mysql::MysqlConfig;
pub use pika::{ConnectionMode, PikaConfig};

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct PluginStructuredStorage {
    #[serde(default)]
    pub engine: PluginStructuredStorageEngine,
    #[serde(default)]
    pub mysql: MysqlConfig,
    #[serde(default)]
    pub mongodb: MongoConfig,
}

impl Default for PluginStructuredStorage {
    fn default() -> Self {
        Self {
            engine: PluginStructuredStorageEngine::default(),
            mysql: MysqlConfig::default(),
            mongodb: MongoConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginStructuredStorageEngine {
    #[default]
    Sqlite,
    Mysql,
    Mongodb,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct Economy {
    #[serde(default)]
    pub currencies: Vec<EconomyCurrency>,
    #[serde(default)]
    pub mysql: MysqlConfig,
    #[serde(default)]
    pub mongodb: MongoConfig,
    #[serde(default)]
    pub redis: PikaConfig,
}

impl Default for Economy {
    fn default() -> Self {
        Self {
            currencies: vec![EconomyCurrency::default()],
            mysql: MysqlConfig::default(),
            mongodb: MongoConfig::default(),
            redis: PikaConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct EconomyCurrency {
    #[serde(default = "default_currency_id")]
    pub id: String,
    #[serde(default = "default_currency_name")]
    pub name: String,
    #[serde(default = "default_currency_symbol")]
    pub symbol: String,
    #[serde(default = "default_fractional_digits")]
    pub fractional_digits: i32,
    #[serde(default)]
    pub storage: EconomyStorageEngine,
}

impl Default for EconomyCurrency {
    fn default() -> Self {
        Self {
            id: default_currency_id(),
            name: default_currency_name(),
            symbol: default_currency_symbol(),
            fractional_digits: default_fractional_digits(),
            storage: EconomyStorageEngine::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EconomyStorageEngine {
    #[default]
    Sqlite,
    Mysql,
    Redis,
    Mongodb,
}

fn default_currency_id() -> String {
    "qexed:coin".to_string()
}
fn default_currency_name() -> String {
    "Coin".to_string()
}
fn default_currency_symbol() -> String {
    "Q".to_string()
}
fn default_fractional_digits() -> i32 {
    2
}
