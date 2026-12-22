//! Mojang 会话服务器响应模型与 `GameProfile` 转换。

use qexed_packet::net_types::{GameProfile, ProfileProperty};
use serde::Deserialize;

use crate::error::AuthError;

#[derive(Debug, Deserialize)]
pub(crate) struct SessionProfile {
    pub(crate) id: String,
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) properties: Vec<SessionProperty>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct SessionProperty {
    pub(crate) name: String,
    pub(crate) value: String,
    #[serde(default)]
    pub(crate) signature: Option<String>,
}

/// 解析 `hasJoined` 响应 JSON 为 `GameProfile`。
pub(crate) fn parse_session_profile(body: &str) -> Result<GameProfile, AuthError> {
    let profile: SessionProfile = serde_json::from_str(body)
        .map_err(|e| AuthError::Parse(format!("invalid session profile json: {e}")))?;

    Ok(GameProfile {
        uuid: crate::parse_mojang_uuid(&profile.id)?,
        username: profile.name,
        properties: profile
            .properties
            .into_iter()
            .map(|property| ProfileProperty {
                name: property.name,
                value: property.value,
                signature: property.signature,
            })
            .collect(),
    })
}
