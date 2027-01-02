//! 认证错误类型。

/// qexed_auth 的全部错误。
#[derive(Debug, thiserror::Error)]
pub enum AuthError {
    /// 加密 / 摘要 / 随机数错误（如 RSA 密钥生成失败）。
    #[error("crypto error: {0}")]
    Crypto(String),

    /// RSA 私钥解密失败（密文非法、长度不符或 padding 错误）。
    #[error("invalid login key: {0}")]
    InvalidKey(String),

    /// 解密出的 verify token 与服务器下发的 token 不一致。
    #[error("verify token mismatch")]
    VerifyTokenMismatch,

    /// 解密出的 shared secret 不是 16 字节（AES-128 密钥长度）。
    #[error("invalid shared secret length: {0} (expected 16)")]
    InvalidSecretLength(usize),

    /// 会话服务器返回 204：该玩家未通过正版会话确认。
    #[error("session not confirmed for player: {0}")]
    SessionNotConfirmed(String),

    /// 会话服务器返回 204 之外的非 2xx 状态码。
    #[error("session server returned unexpected status: {0}")]
    SessionServerStatus(reqwest::StatusCode),

    /// 会话服务器通信失败（连接错误、超时、响应体读取失败）。
    ///
    /// 故意不携带 `reqwest::Error`：其 Display/Debug 包含完整请求 URL，
    /// 会泄露 26.4+ 的 `serverId=authenticationDigest`。
    #[error("authentication servers are unavailable")]
    SessionServerUnavailable,

    /// HTTP 客户端构造错误（不含请求 URL）。
    #[error("authentication servers are unavailable")]
    Http(#[from] reqwest::Error),

    /// UUID 或会话服务器响应 JSON 解析失败。
    #[error("parse error: {0}")]
    Parse(String),

    /// X25519 公钥 DER 非法、不是 X25519 曲线或原始公钥长度异常（26.4+ 会话密钥交换）。
    #[error("invalid X25519 public key: {0}")]
    InvalidPublicKey(String),

    /// 会话密钥交换 / HKDF 派生失败（26.4+）。
    #[error("key exchange error: {0}")]
    KeyExchange(String),
}
