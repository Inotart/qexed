//! 离线模式档案：`uuid = MD5("OfflinePlayer:" + username)`（版本 3 / 变体 RFC 4122）。

use openssl::hash::{MessageDigest, hash};

/// 生成离线玩家 UUID：`MD5("OfflinePlayer:" + username)`，
/// 随后 `b[6] = (b[6] & 0x0f) | 0x30`、`b[8] = (b[8] & 0x3f) | 0x80`。
pub fn offline_uuid(username: &str) -> uuid::Uuid {
    let digest = hash(
        MessageDigest::md5(),
        format!("OfflinePlayer:{username}").as_bytes(),
    )
    .expect("MD5 digest should be available");

    let mut bytes = [0_u8; 16];
    bytes.copy_from_slice(digest.as_ref());
    bytes[6] = (bytes[6] & 0x0f) | 0x30;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    uuid::Uuid::from_bytes(bytes)
}

/// 生成离线玩家 `GameProfile`（uuid 为离线 UUID，properties 为空）。
pub fn offline_profile(username: &str) -> qexed_packet::net_types::GameProfile {
    qexed_packet::net_types::GameProfile {
        uuid: offline_uuid(username),
        username: username.to_string(),
        properties: Vec::new(),
    }
}
