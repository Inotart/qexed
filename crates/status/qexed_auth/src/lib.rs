//! qexed_auth：离线 UUID / 离线 GameProfile / Mojang 会话认证 / RSA 登录密钥解密。
//!
//! 公开 API：
//! - [`offline_uuid`] / [`offline_profile`]：`MD5("OfflinePlayer:" + username)` 生成 UUID v3 风格离线档案；
//! - [`java_signed_hex`] / [`minecraft_server_hash`]：Java 有符号十六进制摘要与 MC 会话哈希
//!   `SHA1(server_id || shared_secret || public_key_der)`；
//! - [`parse_mojang_uuid`]：Mojang 32 位 hex 或带连字符 UUID 解析；
//! - [`random_verify_token`]：4 字节随机 verify token；
//! - [`fill_random`] / [`rsa_pkcs1_encrypt_with_public_der`]：系统 CSPRNG 与 RSA PKCS1 公钥加密
//!   （客户端/测试侧，与旧 OpenSSL 线格式兼容）；
//! - [`AuthConfig`] / [`SessionVerifier`] / [`MojangSessionVerifier`]：可注入的会话校验；
//! - [`Authenticator`]：RSA-1024 密钥对 + 登录密钥解密 + 会话校验（`Send + Sync`）；
//!   [`Authenticator::verify_session_with_hash`] 直接以外部 `serverId` 校验（26.4+）；
//! - [`session_keys`]：26.4+ X25519 + HKDF-SHA256 会话密钥派生
//!   （[`SessionKeyPair`] / [`derive_server_session`] / [`derive_client_session`] /
//!   [`DerivedSession`] / [`create_salt`] / [`DEFAULT_SERVER_NAME`] / [`HKDF_SALT`]）。

mod authenticator;
mod error;
mod model;
mod offline;
pub mod session_keys;
mod util;
mod verifier;

pub use authenticator::Authenticator;
pub use error::AuthError;
pub use offline::{offline_profile, offline_uuid};
pub use session_keys::{
    create_salt, derive_client_session, derive_server_session, DerivedSession, ServerKeyPair,
    SessionKeyPair, DEFAULT_SERVER_NAME, HKDF_SALT,
};
pub use util::{
    fill_random, java_signed_hex, minecraft_server_hash, parse_mojang_uuid, random_verify_token,
    rsa_pkcs1_encrypt_with_public_der,
};
pub use verifier::{AuthConfig, DEFAULT_SESSION_SERVER_URL, MojangSessionVerifier, SessionVerifier};
