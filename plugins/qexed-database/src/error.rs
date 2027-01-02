//! 统一错误类型与稳定错误码。
//!
//! 所有错误文本在返回给宿主或写入日志前，都必须经过 [`crate::config::redact_text`]
//! 脱敏；本模块不持有任何凭据。

use std::fmt;

/// 数据库插件统一错误。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DatabaseError {
    /// 配置解析/校验失败（消息已脱敏）。
    InvalidConfig(String),
    /// URL scheme 没有对应扩展后端注册（不伪造数据库连接）。
    NoBackend { scheme: String },
    /// 后端 ABI 或描述符不合规。
    BackendRejected(String),
    /// 显式指定了未知后端名。
    UnknownBackend(String),
    /// 在配置时间内未能获取连接。
    AcquireTimeout { secs: u64 },
    /// 异步任务队列已满，提交端立即失败而不阻塞调用方。
    QueueFull,
    /// 连接池或插件已关闭。
    PoolClosed,
    /// 瞬时断连/连接失效，可触发一次失效重建与有限重试。
    Disconnected(String),
    /// 事务或写锁被其它连接占用。
    Busy(String),
    /// 请求 JSON/字段非法。
    InvalidRequest(String),
    /// 参数化查询入口的安全检查拦截（多语句、注释、NUL 字节等）。
    SqlInjectionGuard(String),
    /// 当前后端不支持该操作（如内存后端不支持 SQL）。
    UnsupportedOperation(String),
    /// 后端执行失败（消息已脱敏）。
    Backend(String),
}

impl DatabaseError {
    /// 稳定的机器可读错误码（用于 `ResponseFrame.error.code`）。
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::InvalidConfig(_) => "invalid_config",
            Self::NoBackend { .. } => "no_backend",
            Self::BackendRejected(_) => "backend_rejected",
            Self::UnknownBackend(_) => "unknown_backend",
            Self::AcquireTimeout { .. } => "acquire_timeout",
            Self::QueueFull => "queue_full",
            Self::PoolClosed => "pool_closed",
            Self::Disconnected(_) => "disconnected",
            Self::Busy(_) => "busy",
            Self::InvalidRequest(_) => "invalid_request",
            Self::SqlInjectionGuard(_) => "sql_injection_guard",
            Self::UnsupportedOperation(_) => "unsupported_operation",
            Self::Backend(_) => "backend_error",
        }
    }

    /// 该错误是否代表瞬时断连，可安全触发有限重试。
    #[must_use]
    pub const fn is_transient(&self) -> bool {
        matches!(self, Self::Disconnected(_))
    }
}

impl fmt::Display for DatabaseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfig(msg) => write!(f, "invalid database config: {msg}"),
            Self::NoBackend { scheme } => {
                write!(f, "no database backend registered for scheme `{scheme}`")
            }
            Self::BackendRejected(msg) => write!(f, "backend rejected: {msg}"),
            Self::UnknownBackend(name) => write!(f, "unknown database backend `{name}`"),
            Self::AcquireTimeout { secs } => {
                write!(f, "timed out acquiring connection after {secs}s")
            }
            Self::QueueFull => write!(f, "database request queue is full"),
            Self::PoolClosed => write!(f, "database pool is closed"),
            Self::Disconnected(msg) => write!(f, "database connection disconnected: {msg}"),
            Self::Busy(msg) => write!(f, "database busy: {msg}"),
            Self::InvalidRequest(msg) => write!(f, "invalid database request: {msg}"),
            Self::SqlInjectionGuard(msg) => write!(f, "parameterized SQL guard: {msg}"),
            Self::UnsupportedOperation(msg) => {
                write!(f, "unsupported database operation: {msg}")
            }
            Self::Backend(msg) => write!(f, "database backend error: {msg}"),
        }
    }
}

impl std::error::Error for DatabaseError {}
