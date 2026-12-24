//! 哈希与编码工具：Java 有符号 hex、MC 会话哈希、Mojang UUID 解析、随机 verify token。

use std::fmt::Write as _;

use sha1::{Digest, Sha1};

use crate::error::AuthError;

/// 适配系统 CSPRNG（`getrandom 0.2`）到 `rand_core 0.10`，供 RSA / X25519 使用。
pub(crate) struct SystemRng;

impl rand_core::TryRng for SystemRng {
    type Error = core::convert::Infallible;

    fn try_next_u32(&mut self) -> Result<u32, Self::Error> {
        let mut bytes = [0_u8; 4];
        getrandom::getrandom(&mut bytes).expect("system random should be available");
        Ok(u32::from_le_bytes(bytes))
    }

    fn try_next_u64(&mut self) -> Result<u64, Self::Error> {
        let mut bytes = [0_u8; 8];
        getrandom::getrandom(&mut bytes).expect("system random should be available");
        Ok(u64::from_le_bytes(bytes))
    }

    fn try_fill_bytes(&mut self, dst: &mut [u8]) -> Result<(), Self::Error> {
        getrandom::getrandom(dst).expect("system random should be available");
        Ok(())
    }
}

impl rand_core::TryCryptoRng for SystemRng {}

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

    let digest = Sha1::digest(&input);
    java_signed_hex(&digest)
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

/// 用系统 CSPRNG 填充 `dst`。
pub fn fill_random(dst: &mut [u8]) -> Result<(), AuthError> {
    getrandom::getrandom(dst)
        .map_err(|err| AuthError::Crypto(format!("system random failed: {err}")))
}

/// 用 X.509 SubjectPublicKeyInfo DER 公钥做 RSAES-PKCS1-v1_5 加密。
///
/// 与旧 OpenSSL 实现保持线格式兼容：输出长度为模数字节数（如 1024-bit 密钥 128 B），
/// 用于 Minecraft 1.7–1.20 登录阶段的 `shared_secret` / `verify_token` 加密。
pub fn rsa_pkcs1_encrypt_with_public_der(
    public_key_der: &[u8],
    data: &[u8],
) -> Result<Vec<u8>, AuthError> {
    use rsa::PublicKey;
    use rsa::pkcs8::DecodePublicKey;

    let public_key = PublicKey::from_public_key_der(public_key_der)
        .map_err(|err| AuthError::Crypto(format!("invalid RSA public key DER: {err}")))?;
    public_key
        .pkcs1v15_encrypt_with_rng(&mut SystemRng, data)
        .map_err(|err| AuthError::Crypto(format!("RSA PKCS1 encrypt failed: {err}")))
}

/// 生成 4 字节随机 verify token（使用系统 CSPRNG）。
pub fn random_verify_token() -> Vec<u8> {
    let mut token = vec![0_u8; 4];
    getrandom::getrandom(&mut token).expect("system random should be available");
    token
}
