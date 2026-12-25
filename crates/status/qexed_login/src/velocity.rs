//! Velocity modern forwarding（`velocity:player_info`）登录期查询与载荷解析。
//!
//! 线格式参考 Velocity `PlayerDataForwarding.createForwardingData` 与 Paper
//! `VelocityProxy`：
//!
//! - 服务端在 Login 阶段发送 `minecraft:custom_query`（`message_id = 0`，
//!   `channel = "velocity:player_info"`，`data = [1]` 请求 forwarding version 1）；
//! - 代理以 `minecraft:custom_query_answer` 回传：
//!   `HmacSHA256(secret, payload)` 32 字节签名前缀 + `payload`；
//! - `payload`（version 1，与 version 4 相同的基础字段布局）：
//!   `version: VarInt(=1)`、`address: String`、`uuid: 16B`、`username: String`、
//!   `properties: VarInt count`（每项 `name: String`、`value: String`、
//!   `has_signature: bool` + 可选 `signature: String`）。
//!
//! 只接受 version 1（本服务端请求的版本，亦为 Paper `SUPPORTED_FORWARDING_VERSION`）
//! 与基础字段同形的 version 4（`MODERN_LAZY_SESSION`，无额外 key 字段）；version 2/3
//! 附带玩家公钥数据，本服务端不请求也不解析。

use bytes::BytesMut;
use hmac::{Hmac, KeyInit, Mac};
use qexed_packet::error::PacketError;
use qexed_packet::net_types::{GameProfile, ProfileProperty, VarInt};
use qexed_packet::{PacketCodec, PacketReader};
use sha2::Sha256;

type HmacSha256 = Hmac<Sha256>;

/// Velocity 转发查询通道名。
pub const VELOCITY_FORWARDING_CHANNEL: &str = "velocity:player_info";
/// 本服务端请求的 forwarding version（与 Paper `SUPPORTED_FORWARDING_VERSION` 一致）。
pub const VELOCITY_FORWARDING_VERSION: i32 = 1;
/// `custom_query` 的 `message_id`（单次登录仅一问一答）。
pub const VELOCITY_QUERY_MESSAGE_ID: i32 = 0;
/// HMAC-SHA256 签名前缀长度。
pub const VELOCITY_SIGNATURE_BYTES: usize = 32;
/// 转发档案属性数量上限（与 `GameProfile` 编解码上限一致）。
pub const MAX_FORWARDED_PROPERTIES: usize = 16;

/// 转发解析错误。
#[derive(Debug, thiserror::Error)]
pub enum VelocityForwardingError {
    #[error("forwarding secret is empty")]
    EmptySecret,
    #[error("forwarding data is too short")]
    TooShort,
    #[error("invalid forwarding signature")]
    InvalidSignature,
    #[error("decode error: {0}")]
    Decode(#[from] PacketError),
    #[error("unsupported forwarding version: {0}")]
    UnsupportedVersion(i32),
    #[error("trailing bytes in forwarding data: {0}")]
    TrailingBytes(usize),
    #[error("too many forwarded properties: {0}")]
    TooManyProperties(usize),
    #[error("negative forwarded property count: {0}")]
    NegativePropertyCount(i32),
    #[error("forwarded username is empty")]
    EmptyUsername,
    #[error("forwarded username mismatch: expected {expected:?}, got {actual:?}")]
    UsernameMismatch { expected: String, actual: String },
}

/// 验签并解析成功后的 Velocity 转发玩家数据。
#[derive(Debug, Clone, PartialEq)]
pub struct ForwardedPlayer {
    /// 转发档案（UUID / 用户名 / 皮肤属性）。
    pub profile: GameProfile,
    /// 玩家连接代理的原始地址字符串（由代理提供，仅作记录/透传）。
    pub address: String,
    /// 实际 forwarding version（1 或 4）。
    pub version: i32,
}

/// 验签并解析 `minecraft:custom_query_answer.data` 的 Velocity modern forwarding 载荷。
///
/// `data` 必须以 32 字节 HMAC-SHA256 签名开头，签名覆盖其后全部字节；校验使用
/// 常量时间比较。载荷必须恰好消费完（尾随字节报错）。
pub fn parse_velocity_forwarding(
    data: &[u8],
    secret: &str,
) -> Result<ForwardedPlayer, VelocityForwardingError> {
    if secret.is_empty() {
        return Err(VelocityForwardingError::EmptySecret);
    }
    if data.len() < VELOCITY_SIGNATURE_BYTES {
        return Err(VelocityForwardingError::TooShort);
    }
    let (signature, payload) = data.split_at(VELOCITY_SIGNATURE_BYTES);
    let mut mac = HmacSha256::new_from_slice(secret.as_bytes())
        .map_err(|_| VelocityForwardingError::InvalidSignature)?;
    mac.update(payload);
    mac.verify_slice(signature)
        .map_err(|_| VelocityForwardingError::InvalidSignature)?;

    let mut payload = BytesMut::from(payload);
    let mut reader = PacketReader::new(&mut payload);

    let version: VarInt = reader.deserialize()?;
    let version = version.0;
    if version != VELOCITY_FORWARDING_VERSION && version != 4 {
        return Err(VelocityForwardingError::UnsupportedVersion(version));
    }

    let address: String = reader.deserialize()?;
    let uuid: uuid::Uuid = reader.deserialize()?;
    let username: String = reader.deserialize()?;
    if username.is_empty() {
        return Err(VelocityForwardingError::EmptyUsername);
    }

    let count: VarInt = reader.deserialize()?;
    if count.0 < 0 {
        return Err(VelocityForwardingError::NegativePropertyCount(count.0));
    }
    let count = count.0 as usize;
    if count > MAX_FORWARDED_PROPERTIES {
        return Err(VelocityForwardingError::TooManyProperties(count));
    }
    let mut properties = Vec::with_capacity(count);
    for _ in 0..count {
        let name: String = reader.deserialize()?;
        let value: String = reader.deserialize()?;
        let has_signature: bool = reader.deserialize()?;
        let signature = if has_signature {
            Some(reader.deserialize::<String>()?)
        } else {
            None
        };
        properties.push(ProfileProperty {
            name,
            value,
            signature,
        });
    }

    let remaining = reader.buf.remaining();
    if remaining != 0 {
        return Err(VelocityForwardingError::TrailingBytes(remaining));
    }

    Ok(ForwardedPlayer {
        profile: GameProfile {
            uuid,
            username,
            properties,
        },
        address,
        version,
    })
}

/// 按 Velocity `PlayerDataForwarding.createForwardingData`（version 1）编码并签名
/// 载荷；供单元测试与登录测试构造合法响应。
pub fn encode_velocity_forwarding(
    secret: &str,
    address: &str,
    profile: &GameProfile,
    version: i32,
) -> Result<Vec<u8>, VelocityForwardingError> {
    use qexed_packet::PacketWriter;

    let mut payload = BytesMut::new();
    {
        let mut writer = PacketWriter::new(&mut payload);
        VarInt(version).serialize(&mut writer)?;
        address.to_string().serialize(&mut writer)?;
        profile.uuid.serialize(&mut writer)?;
        profile.username.serialize(&mut writer)?;
        VarInt(profile.properties.len() as i32).serialize(&mut writer)?;
        for property in &profile.properties {
            property.name.serialize(&mut writer)?;
            property.value.serialize(&mut writer)?;
            property.signature.is_some().serialize(&mut writer)?;
            if let Some(signature) = &property.signature {
                signature.serialize(&mut writer)?;
            }
        }
    }

    let mut mac = HmacSha256::new_from_slice(secret.as_bytes())
        .map_err(|_| VelocityForwardingError::InvalidSignature)?;
    mac.update(&payload);
    let signature = mac.finalize().into_bytes();

    let mut data = Vec::with_capacity(VELOCITY_SIGNATURE_BYTES + payload.len());
    data.extend_from_slice(&signature);
    data.extend_from_slice(&payload);
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hmac::KeyInit;

    fn profile() -> GameProfile {
        GameProfile {
            uuid: uuid::Uuid::from_u128(0x0011_2233_4455_6677_8899_aabb_ccdd_eeff),
            username: "Player".to_string(),
            properties: vec![ProfileProperty {
                name: "textures".to_string(),
                value: "skin".to_string(),
                signature: Some("sig".to_string()),
            }],
        }
    }

    #[test]
    fn parses_version_1_payload_and_verifies_signature() {
        let data = encode_velocity_forwarding("secret", "203.0.113.10", &profile(), 1).unwrap();
        let parsed = parse_velocity_forwarding(&data, "secret").unwrap();
        assert_eq!(parsed.version, 1);
        assert_eq!(parsed.address, "203.0.113.10");
        assert_eq!(parsed.profile, profile());
    }

    #[test]
    fn accepts_base_fields_version_4_but_rejects_2_and_3() {
        let data = encode_velocity_forwarding("secret", "127.0.0.1", &profile(), 4).unwrap();
        let parsed = parse_velocity_forwarding(&data, "secret").unwrap();
        assert_eq!(parsed.version, 4);

        for version in [0, 2, 3, 5] {
            let data =
                encode_velocity_forwarding("secret", "127.0.0.1", &profile(), version).unwrap();
            assert!(matches!(
                parse_velocity_forwarding(&data, "secret"),
                Err(VelocityForwardingError::UnsupportedVersion(v)) if v == version
            ));
        }
    }

    #[test]
    fn rejects_wrong_secret_tampering_short_and_trailing_bytes() {
        let data = encode_velocity_forwarding("secret", "127.0.0.1", &profile(), 1).unwrap();
        assert!(matches!(
            parse_velocity_forwarding(&data, "wrong"),
            Err(VelocityForwardingError::InvalidSignature)
        ));

        let mut tampered = data.clone();
        let last = tampered.len() - 1;
        tampered[last] ^= 0x01;
        assert!(matches!(
            parse_velocity_forwarding(&tampered, "secret"),
            Err(VelocityForwardingError::InvalidSignature)
        ));

        assert!(matches!(
            parse_velocity_forwarding(&data[..31], "secret"),
            Err(VelocityForwardingError::TooShort)
        ));
        assert!(matches!(
            parse_velocity_forwarding(&data, ""),
            Err(VelocityForwardingError::EmptySecret)
        ));

        // 尾部追加字节会改变签名覆盖区；重新签名后应报 trailing bytes。
        let mut extra = data[VELOCITY_SIGNATURE_BYTES..].to_vec();
        extra.push(0xAA);
        let mut mac = HmacSha256::new_from_slice(b"secret").unwrap();
        mac.update(&extra);
        let sig = mac.finalize().into_bytes();
        let mut with_trailing = sig.to_vec();
        with_trailing.extend_from_slice(&extra);
        assert!(matches!(
            parse_velocity_forwarding(&with_trailing, "secret"),
            Err(VelocityForwardingError::TrailingBytes(1))
        ));
    }

    #[test]
    fn rejects_to_many_properties_and_empty_username() {
        let mut too_many = profile();
        too_many.properties = vec![
            ProfileProperty {
                name: "p".to_string(),
                value: "v".to_string(),
                signature: None,
            };
            MAX_FORWARDED_PROPERTIES + 1
        ];
        let data = encode_velocity_forwarding("secret", "127.0.0.1", &too_many, 1).unwrap();
        assert!(matches!(
            parse_velocity_forwarding(&data, "secret"),
            Err(VelocityForwardingError::TooManyProperties(n))
                if n == MAX_FORWARDED_PROPERTIES + 1
        ));

        let mut empty_name = profile();
        empty_name.username = String::new();
        let data = encode_velocity_forwarding("secret", "127.0.0.1", &empty_name, 1).unwrap();
        assert!(matches!(
            parse_velocity_forwarding(&data, "secret"),
            Err(VelocityForwardingError::EmptyUsername)
        ));
    }
}
