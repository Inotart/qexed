//! 数据库后端 SPI：trait 抽象、参数化语句、后端注册表与 SQL 注入防护入口。
//!
//! 具体驱动（如 `qexed_database_mysql`）实现 [`DatabaseBackend`] 与
//! [`DatabaseConnection`]，通过 [`BackendRegistry`] 或 [`crate::abi`] 的 C ABI 注册。
//! 核心插件不包含任何具体数据库驱动，也不硬编码 SQL 方言。

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::config::{is_safe_identifier, scheme_of};
use crate::error::DatabaseError;

/// 后端 C ABI 版本号（见 [`crate::abi`]）。
pub const BACKEND_ABI_VERSION: u32 = 1;
/// 内置、非持久化内存后端名。
pub const MEMORY_BACKEND_NAME: &str = "memory";

/// JSON 描述的后端元数据，供宿主与上层插件查询能力。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackendDescriptor {
    /// 唯一后端名（小写字母/数字/`_`/`-`）。
    pub name: String,
    /// 后端版本字符串。
    pub version: String,
    /// 支持的 URL scheme（不含 `://`，如 `mysql`、`mariadb`）。
    pub schemes: Vec<String>,
    /// 是否持久化（内存后端必须为 `false`）。
    pub persistent: bool,
    /// 是否支持事务提交/回滚。
    pub supports_transactions: bool,
    /// 是否支持参数化 SQL 语句。
    pub supports_parameterized_sql: bool,
}

impl BackendDescriptor {
    /// 校验描述符基本合法性。
    pub fn validate(&self) -> Result<(), DatabaseError> {
        if self.name.is_empty()
            || !self
                .name
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-'))
        {
            return Err(DatabaseError::BackendRejected(
                "backend name must be lowercase [a-z0-9_-]+".to_string(),
            ));
        }
        if self.version.is_empty() {
            return Err(DatabaseError::BackendRejected(
                "backend version must not be empty".to_string(),
            ));
        }
        if self.schemes.is_empty()
            || self.schemes.iter().any(|s| scheme_of(&format!("{s}://x")) != Some(s.as_str()))
        {
            return Err(DatabaseError::BackendRejected(
                "backend must declare at least one valid URL scheme".to_string(),
            ));
        }
        Ok(())
    }
}

/// 参数化语句：`sql` 中只允许占位符，业务值一律放在 `params` 由驱动绑定。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Statement {
    pub sql: String,
    pub params: Vec<Value>,
}

impl Statement {
    #[must_use]
    pub fn new(sql: impl Into<String>, params: Vec<Value>) -> Self {
        Self {
            sql: sql.into(),
            params,
        }
    }
}

/// 查询结果（列名 + 行数组，值均为 JSON）。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct QueryResult {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<Value>>,
}

/// 执行结果（受影响行数，可选最后插入 id）。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ExecuteResult {
    pub affected: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_insert_id: Option<String>,
}

/// 单个物理连接的 SPI；所有方法在独立后台运行时内调用。
pub trait DatabaseConnection: Send + 'static {
    fn health_check(&mut self) -> Result<(), DatabaseError>;
    fn query(&mut self, stmt: &Statement) -> Result<QueryResult, DatabaseError>;
    fn execute(&mut self, stmt: &Statement) -> Result<ExecuteResult, DatabaseError>;
    fn begin(&mut self) -> Result<(), DatabaseError>;
    fn commit(&mut self) -> Result<(), DatabaseError>;
    fn rollback(&mut self) -> Result<(), DatabaseError>;
    fn close(&mut self) -> Result<(), DatabaseError>;

    /// 驱动占位符（如 `?` / `$1` / `:p1`），供默认 KV SQL 实现使用。
    #[must_use]
    fn placeholder(&self, index: usize) -> String {
        format!("${index}")
    }

    /// 默认 KV 读：固定 SQL + 参数化 key；`table` 已由白名单校验。
    fn kv_get(&mut self, table: &str, key: &str) -> Result<Option<Value>, DatabaseError> {
        if !is_safe_identifier(table) {
            return Err(DatabaseError::InvalidRequest("unsafe kv table".to_string()));
        }
        let sql = format!(
            "SELECT value FROM {table} WHERE key = {}",
            self.placeholder(1)
        );
        let result = self.query(&Statement::new(sql, vec![Value::String(key.to_string())]))?;
        Ok(result
            .rows
            .first()
            .and_then(|row| row.first())
            .cloned()
            .filter(|v| !v.is_null()))
    }

    /// 默认 KV 写：固定 UPSERT SQL + 参数化 key/value。
    fn kv_set(
        &mut self,
        table: &str,
        key: &str,
        value: &Value,
    ) -> Result<(), DatabaseError> {
        if !is_safe_identifier(table) {
            return Err(DatabaseError::InvalidRequest("unsafe kv table".to_string()));
        }
        let value_text = serde_json::to_string(value)
            .map_err(|err| DatabaseError::InvalidRequest(format!("invalid JSON value: {err}")))?;
        let sql = format!(
            "INSERT INTO {table} (key, value) VALUES ({}, {}) \
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            self.placeholder(1),
            self.placeholder(2)
        );
        self.execute(&Statement::new(
            sql,
            vec![Value::String(key.to_string()), Value::String(value_text)],
        ))?;
        Ok(())
    }

    /// 默认 KV 删除：固定 SQL + 参数化 key，返回是否删除了记录。
    fn kv_delete(&mut self, table: &str, key: &str) -> Result<bool, DatabaseError> {
        if !is_safe_identifier(table) {
            return Err(DatabaseError::InvalidRequest("unsafe kv table".to_string()));
        }
        let sql = format!("DELETE FROM {table} WHERE key = {}", self.placeholder(1));
        let result = self.execute(&Statement::new(sql, vec![Value::String(key.to_string())]))?;
        Ok(result.affected > 0)
    }
}

/// 后端工厂 SPI；实现者可包装同步驱动，或在方法内部 `block_on` 自有异步驱动运行时。
pub trait DatabaseBackend: Send + Sync + 'static {
    fn descriptor(&self) -> BackendDescriptor;

    /// URL scheme 匹配（默认按描述符声明schemes自动判断）。
    fn supports_url(&self, url: &str) -> bool {
        scheme_of(url).is_some_and(|scheme| {
            self.descriptor()
                .schemes
                .iter()
                .any(|s| s.eq_ignore_ascii_case(scheme))
        })
    }

    /// 建立一个物理连接；失败必须返回明确错误，禁止返回伪造连接对象。
    fn connect(&self, url: &str) -> Result<Box<dyn DatabaseConnection>, DatabaseError>;
}

/// 参数化查询入口的安全校验：拒绝多语句、注释与 NUL 字节。
///
/// 驱动侧仍必须使用参数绑定 API，禁止将 `params` 格式化进 SQL 文本。
pub fn validate_statement(stmt: &Statement) -> Result<(), DatabaseError> {
    let bytes = stmt.sql.as_bytes();
    if bytes.is_empty() {
        return Err(DatabaseError::InvalidRequest("empty SQL".to_string()));
    }
    if bytes.contains(&0) {
        return Err(DatabaseError::SqlInjectionGuard(
            "NUL byte in SQL".to_string(),
        ));
    }
    let mut in_single = false;
    let mut in_double = false;
    let mut in_backtick = false;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        match b {
            b'\'' if !in_double && !in_backtick => {
                if in_single && bytes.get(i + 1) == Some(&b'\'') {
                    i += 1;
                } else {
                    in_single = !in_single;
                }
            }
            b'"' if !in_single && !in_backtick => {
                if in_double && bytes.get(i + 1) == Some(&b'"') {
                    i += 1;
                } else {
                    in_double = !in_double;
                }
            }
            b'`' if !in_single && !in_double => in_backtick = !in_backtick,
            b';' if !in_single && !in_double && !in_backtick => {
                // 允许末尾单个分号，拒绝堆叠语句。
                if stmt.sql[i + 1..]
                    .bytes()
                    .any(|c| !c.is_ascii_whitespace())
                {
                    return Err(DatabaseError::SqlInjectionGuard(
                        "stacked statements are not allowed".to_string(),
                    ));
                }
            }
            b'-' if !in_single && !in_double && !in_backtick && bytes.get(i + 1) == Some(&b'-') => {
                return Err(DatabaseError::SqlInjectionGuard(
                    "SQL comments are not allowed".to_string(),
                ));
            }
            b'/' if !in_single && !in_double && !in_backtick && bytes.get(i + 1) == Some(&b'*') => {
                return Err(DatabaseError::SqlInjectionGuard(
                    "SQL comments are not allowed".to_string(),
                ));
            }
            _ => {}
        }
        i += 1;
    }
    if in_single || in_double || in_backtick {
        return Err(DatabaseError::SqlInjectionGuard(
            "unterminated SQL string literal".to_string(),
        ));
    }
    Ok(())
}

/// 扩展后端注册表：支持注册、同名顶替与卸载；内置 `memory` 作为兜底，不占用注册表。
#[derive(Clone, Default)]
pub struct BackendRegistry {
    entries: Arc<Mutex<BTreeMap<String, Arc<dyn DatabaseBackend>>>>,
}

impl std::fmt::Debug for BackendRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BackendRegistry")
            .field("names", &self.names())
            .finish()
    }
}

impl BackendRegistry {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 注册或同名顶替一个后端，返回被顶替的旧描述符（若有）。
    pub fn register(
        &self,
        backend: Arc<dyn DatabaseBackend>,
    ) -> Result<Option<BackendDescriptor>, DatabaseError> {
        let desc = backend.descriptor();
        desc.validate()?;
        let mut map = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        let previous = map.get(&desc.name).map(|b| b.descriptor());
        map.insert(desc.name.clone(), backend);
        Ok(previous)
    }

    /// 按名称卸载后端，返回被卸载的描述符。
    pub fn unregister(&self, name: &str) -> Option<BackendDescriptor> {
        self.entries
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&name.to_ascii_lowercase())
            .map(|b| b.descriptor())
    }

    /// 返回所有已注册扩展后端的描述符（按名称排序）。
    #[must_use]
    pub fn descriptors(&self) -> Vec<BackendDescriptor> {
        self.entries
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .values()
            .map(|b| b.descriptor())
            .collect()
    }

    #[must_use]
    pub fn names(&self) -> Vec<String> {
        self.entries
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .keys()
            .cloned()
            .collect()
    }

    /// 按 `preferred` 名称或 URL scheme 解析后端；找不到时返回 `None`（不伪造连接）。
    #[must_use]
    pub fn resolve(&self, url: &str, preferred: Option<&str>) -> Option<Arc<dyn DatabaseBackend>> {
        let map = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(name) = preferred {
            if let Some(backend) = map.get(&name.to_ascii_lowercase()) {
                return Some(Arc::clone(backend));
            }
            return None;
        }
        let scheme = scheme_of(url)?;
        map.values()
            .find(|backend| backend.supports_url(url) && backend.descriptor().schemes.iter().any(|s| s == scheme))
            .map(Arc::clone)
    }

    /// 是否存在指定名称的后端。
    #[must_use]
    pub fn contains(&self, name: &str) -> bool {
        self.entries
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains_key(&name.to_ascii_lowercase())
    }
}
