//! 哈希与编码工具：Java 有符号 hex、MC 会话哈希、Mojang UUID 解析、随机 verify token。

use std::fmt::Write as _;

use openssl::hash::{MessageDigest, hash};

use crate::error::AuthError;

/// Java `BigInteger(bytes).toString(16)` 等价实现：大端补码字节串 → 有符号十六进制字符串。
///
/// - 负数（首字节最高位为 1）输出带 `-` 前缀；
/// - 去掉前导零；空输入返回 `"0"`。
pub fn java_signed_hex(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return "0".to_string();
    }

    let negative = bytes[0] & 0x80 != 0;
    let mut value = bytes.to_vec();

    if negative {
        for byte in &mut value {
            *byte = !*byte;
        }
        for byte in value.iter_mut().rev() {
            let (next, overflow) = byte.overflowing_add(1);
            *byte = next;
            if !overflow {
                break;
            }
        }
    }

    let first_non_zero = value
        .iter()
        .position(|byte| *byte != 0)
        .unwrap_or(value.len() - 1);

    let mut hex = String::with_capacity((value.len() - first_non_zero) * 2);
    for byte in &value[first_non_zero..] {
        let _ = write!(hex, "{byte:02x}");
    }
    while hex.starts_with('0') && hex.len() > 1 {
        hex.remove(0);
    }

    if negative { format!("-{hex}") } else { hex }
}

/// Minecraft 会话哈希：`java_signed_hex(SHA1(server_id || shared_secret || public_key_der))`。
///
/// 服务端固定 `server_id = ""`（不做 IP 绑定）。
pub fn minecraft_server_hash(
    server_id: &str,
    shared_secret: &[u8],
    public_key_der: &[u8],
) -> String {
    let mut input =
        Vec::with_capacity(server_id.len() + shared_secret.len() + public_key_der.len());
    input.extend_from_slice(server_id.as_bytes());
    input.extend_from_slice(shared_secret);
    input.extend_from_slice(public_key_der);

    let digest = hash(MessageDigest::sha1(), &input).expect("SHA1 digest should be available");
    java_signed_hex(digest.as_ref())
}

/// 解析 Mojang 会话服务器返回的玩家 UUID：支持 32 位无连字符 hex 与带连字符形式。
pub fn parse_mojang_uuid(id: &str) -> Result<uuid::Uuid, AuthError> {
    if id.len() == 32 && id.is_ascii() {
        let hyphenated = format!(
            "{}-{}-{}-{}-{}",
            &id[0..8],
            &id[8..12],
            &id[12..16],
            &id[16..20],
            &id[20..32]
        );
        return uuid::Uuid::parse_str(&hyphenated)
            .map_err(|e| AuthError::Parse(format!("invalid mojang uuid `{id}`: {e}")));
    }

    uuid::Uuid::parse_str(id)
        .map_err(|e| AuthError::Parse(format!("invalid mojang uuid `{id}`: {e}")))
}

/// 生成 4 字节随机 verify token（使用 OpenSSL `rand_bytes`）。
pub fn random_verify_token() -> Vec<u8> {
    let mut token = vec![0_u8; 4];
    openssl::rand::rand_bytes(&mut token).expect("openssl rand_bytes should be available");
    token
}
