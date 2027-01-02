//! 可注入的会话校验器（真实 Mojang HTTP 实现 + trait 供测试 mock）。

use std::future::Future;
use std::net::IpAddr;
use std::pin::Pin;
use std::time::Duration;

use qexed_packet::net_types::GameProfile;

use crate::error::AuthError;

/// Mojang `hasJoined` 会话服务器默认地址。
pub const DEFAULT_SESSION_SERVER_URL: &str =
    "https://sessionserver.mojang.com/session/minecraft/hasJoined";

/// 认证配置。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthConfig {
    /// 会话校验地址（默认 [`DEFAULT_SESSION_SERVER_URL`]）。
    pub session_server_url: String,
}

impl Default for AuthConfig {
    fn default() -> Self {
        Self {
            session_server_url: DEFAULT_SESSION_SERVER_URL.to_string(),
        }
    }
}

impl AuthConfig {
    /// 使用自定义会话服务器地址。
    pub fn new(session_server_url: impl Into<String>) -> Self {
        Self {
            session_server_url: session_server_url.into(),
        }
    }
}

/// 会话校验抽象：给定用户名与 server hash（以及可选远端 IP）返回已确认的 `GameProfile`。
pub trait SessionVerifier: Send + Sync {
    fn verify<'a>(
        &'a self,
        username: &'a str,
        server_hash: &'a str,
        remote_ip: Option<IpAddr>,
    ) -> Pin<
        Box<
            dyn Future<Output = Result<GameProfile, AuthError>> + Send + 'a,
        >,
    >;
}

/// 真实 Mojang 会话校验器：`GET <session_server_url>?username=..&serverId=..[&ip=..]`。
pub struct MojangSessionVerifier {
    http: reqwest::Client,
    session_server_url: String,
}

impl MojangSessionVerifier {
    /// 构造 HTTP 客户端（10s 超时，UA = `qexed/<crate version>`）。
    pub fn new(config: AuthConfig) -> Result<Self, AuthError> {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .user_agent(concat!("qexed/", env!("CARGO_PKG_VERSION")))
            .build()?;
        Ok(Self {
            http,
            session_server_url: config.session_server_url,
        })
    }

    /// 会话服务器地址。
    pub fn session_server_url(&self) -> &str {
        &self.session_server_url
    }
}

impl SessionVerifier for MojangSessionVerifier {
    fn verify<'a>(
        &'a self,
        username: &'a str,
        server_hash: &'a str,
        remote_ip: Option<IpAddr>,
    ) -> Pin<
        Box<
            dyn Future<Output = Result<GameProfile, AuthError>> + Send + 'a,
        >,
    > {
        Box::pin(async move {
            let mut query: Vec<(&str, String)> = vec![
                ("username", username.to_string()),
                ("serverId", server_hash.to_string()),
            ];
            if let Some(ip) = remote_ip {
                query.push(("ip", ip.to_string()));
            }

            let response = self
                .http
                .get(&self.session_server_url)
                .query(&query)
                .send()
                .await
                .map_err(|_| AuthError::SessionServerUnavailable)?;
            let status = response.status();

            if status == reqwest::StatusCode::NO_CONTENT {
                return Err(AuthError::SessionNotConfirmed(username.to_string()));
            }
            if !status.is_success() {
                return Err(AuthError::SessionServerStatus(status));
            }

            let body = response
                .text()
                .await
                .map_err(|_| AuthError::SessionServerUnavailable)?;
            crate::model::parse_session_profile(&body)
        })
    }
}
