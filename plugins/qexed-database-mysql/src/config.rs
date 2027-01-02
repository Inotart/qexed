//! 插件配置与连接 URL 规范化（不解析任何 TOML，配置由核心 `PluginConfigRead` 提供 JSON）。

use serde::{Deserialize, Serialize};
use url::Url;

use crate::error::{BackendError, ErrorCode};
use crate::redact::redact_url;

/// 核心配置事件中本插件的配置名（不含扩展名）。
pub const CONFIG_NAME: &str = "database_mysql";
/// 默认 KV 表名。
pub const DEFAULT_KV_TABLE: &str = "qexed_kv";
/// 默认最大连接数。
pub const DEFAULT_MAX_CONNECTIONS: usize = 8;
/// 默认获取连接/单语句超时（秒）。
pub const DEFAULT_ACQUIRE_TIMEOUT_SECS: u64 = 5;
/// 默认单次查询返回行数上限。
pub const DEFAULT_MAX_ROWS: usize = 1000;
/// 单次查询返回行数硬上限，防止响应膨胀。
pub const HARD_MAX_ROWS: usize = 10_000;
/// 空闲连接回收时间（秒），配合健康检查与断连重连。
const INACTIVE_CONNECTION_TTL_SECS: u64 = 300;

/// 声明支持的 URL scheme。
pub const SCHEMES: &[&str] = &["mysql", "mariadb"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MysqlConfig {
    /// 连接串，支持 `mysql://` 与 `mariadb://`；空值表示尚未配置。
    pub url: String,
    /// 连接池最大连接数，与 `qexed_database` 的 `max_connections` 对齐。
    pub max_connections: usize,
    /// 获取连接与单次操作的超时（秒），与 `qexed_database` 的 `acquire_timeout_secs` 对齐。
    pub acquire_timeout_secs: u64,
    /// JSON KV 表名（仅允许安全标识符）。
    pub kv_table: String,
    /// 单次 `query` 最多返回的行数。
    pub max_rows: usize,
}

impl Default for MysqlConfig {
    fn default() -> Self {
        Self {
            url: String::new(),
            max_connections: DEFAULT_MAX_CONNECTIONS,
            acquire_timeout_secs: DEFAULT_ACQUIRE_TIMEOUT_SECS,
            kv_table: DEFAULT_KV_TABLE.to_string(),
            max_rows: DEFAULT_MAX_ROWS,
        }
    }
}

impl MysqlConfig {
    /// 从核心 `PluginConfigRead` 提供的规范化 JSON 解析配置。
    pub fn from_core_json(raw: &str) -> Result<Self, BackendError> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Ok(Self::default());
        }
        let mut config: Self = serde_json::from_str(trimmed)?;
        if config.max_connections == 0 {
            config.max_connections = DEFAULT_MAX_CONNECTIONS;
        }
        if config.acquire_timeout_secs == 0 {
            config.acquire_timeout_secs = DEFAULT_ACQUIRE_TIMEOUT_SECS;
        }
        if config.max_rows == 0 {
            config.max_rows = DEFAULT_MAX_ROWS;
        }
        config.max_rows = config.max_rows.min(HARD_MAX_ROWS);
        if config.kv_table.trim().is_empty() {
            config.kv_table = DEFAULT_KV_TABLE.to_string();
        }
        validate_identifier(&config.kv_table)?;
        Ok(config)
    }

    /// 校验并规范化 URL，同时构造 `mysql_async` 连接池参数。
    ///
    /// `mariadb://` 会被归一化为 `mysql://`；`max_connections` 覆盖 URL 中的 `pool_max`，
    /// 保证与 `qexed_database` 配置一致。返回的 URL 已脱敏，可直接用于日志/响应。
    pub fn normalized_url(&self) -> Result<(String, mysql_async::Opts), BackendError> {
        normalize_url(&self.url, self.max_connections)
    }

    /// 脱敏后的展示用 URL。
    #[must_use]
    pub fn redacted_url(&self) -> String {
        redact_url(&self.url)
    }
}

/// 校验裸 SQL 标识符（表名），杜绝配置侧 SQL 注入。
pub fn validate_identifier(name: &str) -> Result<(), BackendError> {
    let bytes = name.as_bytes();
    if bytes.is_empty()
        || bytes.len() > 64
        || !bytes[0].is_ascii_alphabetic() && bytes[0] != b'_'
        || !bytes.iter().all(|b| b.is_ascii_alphanumeric() || *b == b'_')
    {
        return Err(BackendError::new(
            ErrorCode::InvalidIdentifier,
            "invalid SQL identifier: expected [A-Za-z_][A-Za-z0-9_]* (max 64 chars)",
        ));
    }
    Ok(())
}

/// 规范化 URL：scheme 校验、`mariadb` → `mysql`、连接池参数注入。
pub fn normalize_url(
    raw: &str,
    max_connections: usize,
) -> Result<(String, mysql_async::Opts), BackendError> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err(BackendError::new(
            ErrorCode::NotConfigured,
            "mysql backend URL is not configured",
        ));
    }
    let Some((scheme, _)) = raw.split_once("://") else {
        return Err(BackendError::new(
            ErrorCode::InvalidUrl,
            format!("malformed database URL: {}", redact_url(raw)),
        ));
    };
    let scheme_lower = scheme.to_ascii_lowercase();
    if !SCHEMES.contains(&scheme_lower.as_str()) {
        return Err(BackendError::new(
            ErrorCode::InvalidScheme,
            format!(
                "unsupported URL scheme `{scheme_lower}` (expected mysql or mariadb) for {}",
                redact_url(raw)
            ),
        ));
    }
    let canonical = if scheme_lower == "mariadb" {
        format!("mysql://{}", &raw[scheme.len() + 3..])
    } else {
        raw.to_string()
    };
    let mut parsed = Url::parse(&canonical).map_err(|err| {
        BackendError::new(
            ErrorCode::InvalidUrl,
            format!("invalid database URL: {err}; url={}", redact_url(raw)),
        )
    })?;
    if !parsed.has_host() || parsed.host_str().is_none_or(str::is_empty) {
        return Err(BackendError::new(
            ErrorCode::InvalidUrl,
            format!("database URL has no host: {}", redact_url(raw)),
        ));
    }
    let max = max_connections.max(1);
    let existing: Vec<(String, String)> = parsed
        .query_pairs()
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .filter(|(k, _)| k != "pool_min" && k != "pool_max")
        .collect();
    let has_ttl = existing
        .iter()
        .any(|(k, _)| k == "inactive_connection_ttl");
    parsed.set_query(None);
    {
        let mut pairs = parsed.query_pairs_mut();
        for (k, v) in &existing {
            pairs.append_pair(k, v);
        }
        pairs.append_pair("pool_min", "0");
        pairs.append_pair("pool_max", &max.to_string());
        if !has_ttl {
            pairs.append_pair(
                "inactive_connection_ttl",
                &INACTIVE_CONNECTION_TTL_SECS.to_string(),
            );
        }
    }
    let canonical = parsed.to_string();
    let opts = mysql_async::Opts::from_url(&canonical).map_err(|err| {
        BackendError::new(
            ErrorCode::InvalidUrl,
            format!("invalid mysql options: {err}; url={}", redact_url(raw)),
        )
    })?;
    Ok((redact_url(&canonical), opts))
}

/// JSON KV 表 DDL：`key` 是 MySQL 保留字，必须反引号；VARCHAR(191) 兼容 utf8mb4 索引长度限制。
#[must_use]
pub fn kv_table_ddl(table: &str) -> String {
    let table = if validate_identifier(table).is_ok() {
        table
    } else {
        DEFAULT_KV_TABLE
    };
    format!(
        "CREATE TABLE IF NOT EXISTS `{table}` (\
         namespace VARCHAR(191) NOT NULL, \
         `key` VARCHAR(191) NOT NULL, \
         value JSON NOT NULL, \
         PRIMARY KEY (namespace, `key`)\
         ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4"
    )
}
