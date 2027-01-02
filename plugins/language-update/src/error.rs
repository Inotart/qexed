//! 可选语言更新插件错误类型。

#[derive(Debug, thiserror::Error)]
pub enum UpdateError {
    #[error("http client error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("remote fetch failed: {0}")]
    Remote(String),
    #[error("all language sources failed: {0}")]
    AllSourcesFailed(String),
    #[error("invalid translation json: {0}")]
    InvalidJson(String),
    #[error("no core/host sink available to persist fetched translations")]
    NoHostSink,
    #[error("update disabled or no server configured")]
    Disabled,
}
