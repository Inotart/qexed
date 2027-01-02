// 本地/内存多语言服务错误（无网络依赖）。
#[derive(Debug, thiserror::Error)]
pub enum LanguageError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Config Error: {0}")]
    ConfigError(#[from] qexed_config::error::ConfigError),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
}
