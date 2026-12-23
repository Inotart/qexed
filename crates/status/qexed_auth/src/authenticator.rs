//! `Authenticator`：RSA-1024 登录密钥 + 会话校验（`Send + Sync`，可跨 task 共享）。

use std::net::IpAddr;
use std::sync::Arc;

use qexed_packet::net_types::GameProfile;
use rsa::{PrivateKey, pkcs1v15::DecryptingKey, pkcs8::EncodePublicKey};

use crate::error::AuthError;
use crate::util::{SystemRng, minecraft_server_hash};
use crate::verifier::{AuthConfig, MojangSessionVerifier, SessionVerifier};

/// Minecraft 协议固定的空 server_id（不做 IP 绑定）。
const SERVER_ID: &str = "";
/// AES-128 shared secret 长度。
const SHARED_SECRET_LEN: usize = 16;

/// 在线认证核心：持有 RSA-1024 私钥 / 公钥 DER 与可注入的 [`SessionVerifier`]。
pub struct Authenticator {
    private_key: DecryptingKey,
    public_key_der: Vec<u8>,
    verifier: Arc<dyn SessionVerifier>,
}

impl Authenticator {
    /// 使用真实 Mojang 会话校验器构造（生成 RSA-1024）。
    pub fn new_mojang(config: AuthConfig) -> Result<Self, AuthError> {
        let verifier = Arc::new(MojangSessionVerifier::new(config)?);
        Self::new_with_verifier(verifier)
    }

    /// 使用自定义 [`SessionVerifier`] 构造（生成 RSA-1024）；测试可注入 mock。
    pub fn new_with_verifier(verifier: Arc<dyn SessionVerifier>) -> Result<Self, AuthError> {
        let private_key =
            PrivateKey::new(&mut SystemRng, 1024).map_err(|err| AuthError::Crypto(err.to_string()))?;
        let public_key_der = private_key
            .to_public_key()
            .to_public_key_der()
            .map_err(|err| AuthError::Crypto(err.to_string()))?
            .as_bytes()
            .to_vec();
        Ok(Self {
            private_key: DecryptingKey::new(private_key),
            public_key_der,
            verifier,
        })
    }

    /// 公钥 DER（即登录阶段发给客户端的 `publicKey` 内容）。
    pub fn public_key_der(&self) -> &[u8] {
        &self.public_key_der
    }

    /// RSA PKCS1 分别解密 `shared_secret` 与 `verify_token`；
    /// 校验 `verify_token == expected_verify_token` 且 `shared_secret.len() == 16`。
    pub fn decrypt_login_key(
        &self,
        encrypted_shared_secret: &[u8],
        encrypted_verify_token: &[u8],
        expected_verify_token: &[u8],
    ) -> Result<Vec<u8>, AuthError> {
        let shared_secret = self.decrypt_rsa(encrypted_shared_secret)?;
        let verify_token = self.decrypt_rsa(encrypted_verify_token)?;

        if verify_token != expected_verify_token {
            return Err(AuthError::VerifyTokenMismatch);
        }
        if shared_secret.len() != SHARED_SECRET_LEN {
            return Err(AuthError::InvalidSecretLength(shared_secret.len()));
        }

        Ok(shared_secret)
    }

    /// 校验会话：`server_id = ""`，`server_hash = SHA1("" || secret || public_key_der)`，
    /// 然后委托给 [`SessionVerifier::verify`]。
    pub async fn verify_session(
        &self,
        username: &str,
        shared_secret: &[u8],
        remote_ip: Option<IpAddr>,
    ) -> Result<GameProfile, AuthError> {
        let server_hash = minecraft_server_hash(SERVER_ID, shared_secret, &self.public_key_der);
        self.verifier.verify(username, &server_hash, remote_ip).await
    }

    /// 直接以调用方提供的 `server_hash`（即 `hasJoined` 的 `serverId`）校验会话。
    ///
    /// 26.4+ 使用 X25519/HKDF 派生的 `authenticationDigest`（40 字符大写 base32hex）
    /// 作为 `serverId`，不再走 `SHA1(server_id || shared_secret || public_key_der)`。
    pub async fn verify_session_with_hash(
        &self,
        username: &str,
        server_hash: &str,
        remote_ip: Option<IpAddr>,
    ) -> Result<GameProfile, AuthError> {
        self.verifier.verify(username, server_hash, remote_ip).await
    }

    fn decrypt_rsa(&self, data: &[u8]) -> Result<Vec<u8>, AuthError> {
        use rsa::traits::RandomizedDecryptor;

        self.private_key
            .decrypt_with_rng(&mut SystemRng, data)
            .map_err(|e| AuthError::InvalidKey(e.to_string()))
    }
}
