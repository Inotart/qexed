//! 后端结构化错误：错误码 + 已脱敏消息，绝不携带凭据。

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::redact::redact_text;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    NotConfigured,
    InvalidScheme,
    InvalidUrl,
    InvalidSql,
    MultipleStatements,
    ParameterCountMismatch,
    InvalidParameter,
    InvalidIdentifier,
    UnsupportedBackend,
    UnknownMethod,
    InvalidRequest,
    ConnectionFailed,
    AcquireTimeout,
    HealthCheckFailed,
    QueryFailed,
    TransactionFailed,
    RuntimeReentrancy,
    Disabled,
}

impl ErrorCode {
    /// 稳定字符串形式，供 `qexed_database` 分类处理。
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NotConfigured => "NOT_CONFIGURED",
            Self::InvalidScheme => "INVALID_SCHEME",
            Self::InvalidUrl => "INVALID_URL",
            Self::InvalidSql => "INVALID_SQL",
            Self::MultipleStatements => "MULTIPLE_STATEMENTS",
            Self::ParameterCountMismatch => "PARAMETER_COUNT_MISMATCH",
            Self::InvalidParameter => "INVALID_PARAMETER",
            Self::InvalidIdentifier => "INVALID_IDENTIFIER",
            Self::UnsupportedBackend => "UNSUPPORTED_BACKEND",
            Self::UnknownMethod => "UNKNOWN_METHOD",
            Self::InvalidRequest => "INVALID_REQUEST",
            Self::ConnectionFailed => "CONNECTION_FAILED",
            Self::AcquireTimeout => "ACQUIRE_TIMEOUT",
            Self::HealthCheckFailed => "HEALTH_CHECK_FAILED",
            Self::QueryFailed => "QUERY_FAILED",
            Self::TransactionFailed => "TRANSACTION_FAILED",
            Self::RuntimeReentrancy => "RUNTIME_REENTRANCY",
            Self::Disabled => "DISABLED",
        }
    }
}

#[derive(Debug, Clone)]
pub struct BackendError {
    pub code: ErrorCode,
    pub message: String,
}

impl BackendError {
    #[must_use]
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: redact_text(&message.into()),
        }
    }

    #[must_use]
    pub fn to_json_value(&self) -> serde_json::Value {
        serde_json::json!({
            "ok": false,
            "code": self.code.as_str(),
            "error": self.message,
        })
    }
}

impl fmt::Display for BackendError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] {}", self.code.as_str(), self.message)
    }
}

impl std::error::Error for BackendError {}

impl From<mysql_async::Error> for BackendError {
    fn from(err: mysql_async::Error) -> Self {
        let code = if err.is_fatal() {
            ErrorCode::ConnectionFailed
        } else {
            ErrorCode::QueryFailed
        };
        Self::new(code, err.to_string())
    }
}

impl From<tokio::time::error::Elapsed> for BackendError {
    fn from(_: tokio::time::error::Elapsed) -> Self {
        Self::new(ErrorCode::AcquireTimeout, "mysql operation timed out")
    }
}

impl From<serde_json::Error> for BackendError {
    fn from(err: serde_json::Error) -> Self {
        Self::new(ErrorCode::InvalidRequest, err.to_string())
    }
}
