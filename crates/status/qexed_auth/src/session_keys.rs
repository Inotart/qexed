//! 26.4+ 登录会话密钥派生（X25519 + HKDF-SHA256 + AES-128-CFB8 分方向密钥/IV）。
//!
//! 派生规则与 ViaVersion `SessionKeys26_4.create` 逐字节一致（仅作规格参考）：
//!
//! 1. X25519 协商：`sharedSecret = X25519(ownPrivate, peerPublic)`；
//! 2. `prk = HMAC-SHA256(salt_i64_be || HKDF_SALT, sharedSecret)`；
//! 3. `expand(prk, info, len) = HMAC-SHA256(prk, info_utf8 || 0x01)[..len]`；
//! 4. `authParams = "a=" + serverName + ";b=" + clientName`，
//!    `connectionParams = authParams + ";protocol=" + protocolVersion`；
//! 5. 两个方向各自派生 AES-128 key：`a_to_b;`（server -> client）与 `b_to_a;`（client -> server）；
//! 6. `authenticationDigest = base32Hex(HMAC-SHA256(authenticationKey, serverDer || '+' || clientDer)[..25])`，
//!    共 40 个大写字符，作为 `hasJoined` 的 `serverId`；
//! 7. `integrityDigest = HMAC-SHA256(integrityKey, integrityData)`，客户端在登录 key 包中提交；
//! 8. IV 由 `java.util.Random(Arrays.hashCode(integrityDigest))` 依次 `nextBytes` 两个 16 字节数组得到
//!    （精确复刻 Java 的 `Arrays.hashCode(byte[])` 与 `Random`，不使用其它哈希近似）。
//!
//! 双方用同一组参数各自调用派生函数（服务端 [`derive_server_session`]、客户端
//! [`derive_client_session`]）会得到完全相同的 [`DerivedSession`]；两端的区别只有
//! `outbound/inbound` 使用哪个方向：服务端 outbound = `server_to_client_*`，
//! inbound = `client_to_server_*`，客户端相反。

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use hmac::{Hmac, KeyInit, Mac};
use pkcs8::der::asn1::{BitStringRef, ObjectIdentifier};
use pkcs8::der::{Decode, Encode};
use pkcs8::spki::{AlgorithmIdentifierRef, SubjectPublicKeyInfoRef};
use sha2::Sha256;
use x25519_dalek::{PublicKey as X25519PublicKey, StaticSecret};

use crate::error::AuthError;
use crate::util::SystemRng;

/// 服务端默认服务器名（`hasJoined` 之前会话派生使用的 `serverName`）。
pub const DEFAULT_SERVER_NAME: &str = "server";

/// HKDF 固定盐：Java `ByteBuffer.allocate(24).putLong(a).putLong(b).putLong(c)`（大端）：
/// `2c57d311d9daf287 73382f892c0a48fc 5e4ac355533c9a90`。
pub const HKDF_SALT: [u8; 24] = build_hkdf_salt();

const fn build_hkdf_salt() -> [u8; 24] {
    let first = 3_195_254_534_265_565_831_i64.to_be_bytes();
    let second = 8_302_438_179_253_405_948_i64.to_be_bytes();
    let third = 6_794_457_759_077_931_664_i64.to_be_bytes();
    let mut salt = [0_u8; 24];
    let mut i = 0;
    while i < 8 {
        salt[i] = first[i];
        salt[8 + i] = second[i];
        salt[16 + i] = third[i];
        i += 1;
    }
    salt
}

/// 字段分隔符 `'+'`。
const SEPARATOR: u8 = b'+';
/// base32hex 字符表（RFC 4648 扩展十六进制，Java 参考实现内置表）。
const BASE_32_HEX: &[u8; 32] = b"0123456789ABCDEFGHIJKLMNOPQRSTUV";
/// X25519 原始密钥 / 共享密钥长度（字节）。
const X25519_KEY_LENGTH: usize = 32;
/// X25519 算法 OID（1.3.101.110），用于 SPKI DER 编解码。
const X25519_OID: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.3.101.110");
/// AES-128 密钥 / IV 长度（字节）。
const AES_128_KEY_LENGTH: usize = 16;
/// `authenticationDigest` 的输入摘要截断长度（25 字节 -> 40 个 base32hex 字符）。
const AUTH_DIGEST_INPUT_LENGTH: usize = 25;

/// X25519 会话密钥对（服务端与客户端通用）。
///
/// 私钥只在内部用于 X25519 协商；公钥以 X.509 SubjectPublicKeyInfo DER（44 字节）
/// 暴露，与 Java `PublicKey.getEncoded()` 的编码一致，也正是登录 key 包中传输的字节。
pub struct SessionKeyPair {
    private_key: StaticSecret,
    public_key_der: Vec<u8>,
}

impl SessionKeyPair {
    /// 生成新的随机 X25519 密钥对。
    pub fn generate() -> Result<Self, AuthError> {
        let private_key = StaticSecret::random_from_rng(&mut SystemRng);
        let public_key_der = encode_x25519_public_der(&X25519PublicKey::from(&private_key))?;
        Ok(Self {
            private_key,
            public_key_der,
        })
    }

    /// 从 32 字节 X25519 原始私钥导入密钥对（确定性密钥，主要用于测试/向量核对）。
    ///
    /// 与 RFC 7748 一致：传入的 32 字节是未 clamp 的私钥标量，派生时按
    /// X25519 规范 clamp。长度不为 32 返回 [`AuthError::KeyExchange`]。
    pub fn from_private_key_bytes(raw: &[u8]) -> Result<Self, AuthError> {
        if raw.len() != X25519_KEY_LENGTH {
            return Err(AuthError::KeyExchange(format!(
                "invalid X25519 private key length: {} (expected {X25519_KEY_LENGTH})",
                raw.len()
            )));
        }
        let raw: [u8; X25519_KEY_LENGTH] = raw
            .try_into()
            .map_err(|_| AuthError::KeyExchange("invalid X25519 private key".to_string()))?;
        let private_key = StaticSecret::from(raw);
        let public_key_der = encode_x25519_public_der(&X25519PublicKey::from(&private_key))?;
        Ok(Self {
            private_key,
            public_key_der,
        })
    }

    /// X.509 SubjectPublicKeyInfo DER 公钥（与 Java `publicKey.getEncoded()` 一致）。
    pub fn public_key_der(&self) -> &[u8] {
        &self.public_key_der
    }
}

/// 反向/客户端场景下更直观的别名，与 [`SessionKeyPair`] 完全等价。
pub type ServerKeyPair = SessionKeyPair;

impl std::fmt::Debug for SessionKeyPair {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SessionKeyPair")
            .field("public_key_der", &self.public_key_der.len())
            .finish_non_exhaustive()
    }
}

/// 一次 26.4+ 登录密钥交换派生出的全部会话材料。
///
/// 字段方向统一以「服务端 -> 客户端」「客户端 -> 服务端」命名，服务端与客户端
/// 派生出的字段值完全相同；两端安装到 `qexed_network::ConnectionState` 时方向相反。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DerivedSession {
    /// 服务端发给客户端的数据所用的 AES-128 密钥（`a_to_b`）。
    pub server_to_client_key: [u8; AES_128_KEY_LENGTH],
    /// 服务端发给客户端的数据所用的 AES-128-CFB8 IV。
    pub server_to_client_iv: [u8; AES_128_KEY_LENGTH],
    /// 客户端发给服务端的数据所用的 AES-128 密钥（`b_to_a`）。
    pub client_to_server_key: [u8; AES_128_KEY_LENGTH],
    /// 客户端发给服务端的数据所用的 AES-128-CFB8 IV。
    pub client_to_server_iv: [u8; AES_128_KEY_LENGTH],
    /// 32 字节完整性摘要：客户端在登录 key 包中提交的 `signature`，服务端比较。
    pub integrity_digest: [u8; 32],
    /// 40 字符大写 base32hex 摘要，作为 `hasJoined` 的 `serverId`。
    pub authentication_digest: String,
}

/// 生成随机会话盐（对应 Java `SecureRandom.nextLong()`，任意有符号 64 位值）。
///
/// 使用系统 CSPRNG；若极少数情况下随机数失败，则退回
/// 系统时间 + 进程内计数混合，保证不会返回固定值。
pub fn create_salt() -> i64 {
    let mut bytes = [0_u8; 8];
    if getrandom::getrandom(&mut bytes).is_ok() {
        return i64::from_be_bytes(bytes);
    }

    static FALLBACK_COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos() as u64)
        .unwrap_or(0);
    let counter = FALLBACK_COUNTER.fetch_add(1, Ordering::Relaxed);
    let mixed = nanos ^ counter.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xA5A5_5A5A_C3C3_3C3C;
    mixed as i64
}

/// 服务端侧派生：`key_pair` 为服务端密钥对，`client_public_key_der` 为客户端公钥 DER。
#[allow(clippy::too_many_arguments)]
pub fn derive_server_session(
    key_pair: &SessionKeyPair,
    server_name: &str,
    client_name: &str,
    client_public_key_der: &[u8],
    protocol_version: i32,
    salt: i64,
    authenticate: bool,
) -> Result<DerivedSession, AuthError> {
    derive_session(
        true,
        key_pair,
        server_name,
        client_public_key_der,
        client_name,
        protocol_version,
        salt,
        authenticate,
    )
}

/// 客户端侧派生：`client_key_pair` 为客户端密钥对，`server_public_key_der` 为服务端公钥 DER。
///
/// 返回的 [`DerivedSession`] 字段方向与服务端 [`derive_server_session`] 一致，可直接比较；
/// 客户端安装到连接时 outbound 使用 `client_to_server_*`、inbound 使用 `server_to_client_*`。
#[allow(clippy::too_many_arguments)]
pub fn derive_client_session(
    client_key_pair: &SessionKeyPair,
    server_name: &str,
    client_name: &str,
    server_public_key_der: &[u8],
    protocol_version: i32,
    salt: i64,
    authenticate: bool,
) -> Result<DerivedSession, AuthError> {
    derive_session(
        false,
        client_key_pair,
        client_name,
        server_public_key_der,
        server_name,
        protocol_version,
        salt,
        authenticate,
    )
}

#[allow(clippy::too_many_arguments)]
fn derive_session(
    own_server_side: bool,
    own_key_pair: &SessionKeyPair,
    own_name: &str,
    peer_public_key_der: &[u8],
    peer_name: &str,
    protocol_version: i32,
    salt: i64,
    authenticate: bool,
) -> Result<DerivedSession, AuthError> {
    let peer_key = decode_x25519_public_key(peer_public_key_der)?;
    // 与 Java `key.getEncoded()` 一致：使用解析后重新编码的规范 SPKI DER。
    let peer_encoded = encode_x25519_public_der(&peer_key)?;
    let own_encoded = own_key_pair.public_key_der();

    let (server_key_der, client_key_der, server_name, client_name) = if own_server_side {
        (
            own_encoded.as_ref(),
            peer_encoded.as_slice(),
            own_name,
            peer_name,
        )
    } else {
        (
            peer_encoded.as_slice(),
            own_encoded.as_ref(),
            peer_name,
            own_name,
        )
    };

    let shared_secret = derive_shared_secret(&own_key_pair.private_key, &peer_key)?;

    let auth_params = format!("a={server_name};b={client_name}");
    let connection_params = format!("{auth_params};protocol={protocol_version}");

    // pseudoRandomKey = HMAC-SHA256(salt_i64_be || HKDF_SALT, sharedSecret)
    let mut salt_input = [0_u8; 8 + HKDF_SALT.len()];
    salt_input[..8].copy_from_slice(&salt.to_be_bytes());
    salt_input[8..].copy_from_slice(&HKDF_SALT);
    let pseudo_random_key = hmac_sha256(&salt_input, &shared_secret)?;

    let server_to_client_key =
        expand_array::<AES_128_KEY_LENGTH>(&pseudo_random_key, &format!("a_to_b;{connection_params}"))?;
    let client_to_server_key =
        expand_array::<AES_128_KEY_LENGTH>(&pseudo_random_key, &format!("b_to_a;{connection_params}"))?;
    let authentication_key =
        expand_array::<32>(&pseudo_random_key, &format!("authenticate;{auth_params}"))?;
    let integrity_key = expand_array::<32>(&pseudo_random_key, &format!("verify;{auth_params}"))?;

    // integrityData = i32_be(protocol) || '+' || i64_be(salt) || '+' || (authenticate ? 1 : 2) || '+'
    //                 || serverName || '+' || serverDer || '+' || clientName || '+' || clientDer
    let mut integrity_data = Vec::new();
    integrity_data.extend_from_slice(&protocol_version.to_be_bytes());
    integrity_data.push(SEPARATOR);
    integrity_data.extend_from_slice(&salt.to_be_bytes());
    integrity_data.push(SEPARATOR);
    integrity_data.push(if authenticate { 1 } else { 2 });
    integrity_data.push(SEPARATOR);
    write_peer(&mut integrity_data, server_name, server_key_der);
    integrity_data.push(SEPARATOR);
    write_peer(&mut integrity_data, client_name, client_key_der);
    let integrity_digest: [u8; 32] = hmac_sha256(&integrity_key, &integrity_data)?
        .try_into()
        .map_err(|_| AuthError::KeyExchange("unexpected HMAC-SHA256 digest length".to_string()))?;

    // authenticationDigest = base32Hex(HMAC-SHA256(authenticationKey, serverDer || '+' || clientDer)[..25])
    let mut auth_input = Vec::with_capacity(server_key_der.len() + 1 + client_key_der.len());
    auth_input.extend_from_slice(server_key_der);
    auth_input.push(SEPARATOR);
    auth_input.extend_from_slice(client_key_der);
    let authentication_mac = hmac_sha256(&authentication_key, &auth_input)?;
    let authentication_digest =
        base32_hex(&authentication_mac[..AUTH_DIGEST_INPUT_LENGTH])?;

    // IV：Java `new Random(Arrays.hashCode(integrityDigest))` 依次 nextBytes 两个 16 字节数组。
    let mut iv_random = JavaRandom::new(java_arrays_hash_code(&integrity_digest));
    let mut server_to_client_iv = [0_u8; AES_128_KEY_LENGTH];
    let mut client_to_server_iv = [0_u8; AES_128_KEY_LENGTH];
    iv_random.next_bytes(&mut server_to_client_iv);
    iv_random.next_bytes(&mut client_to_server_iv);

    Ok(DerivedSession {
        server_to_client_key,
        server_to_client_iv,
        client_to_server_key,
        client_to_server_iv,
        integrity_digest,
        authentication_digest,
    })
}

/// 解析并校验对端 X.509 SPKI DER 公钥必须是 X25519（与 Java `decodePublicKey` 一致）。
fn decode_x25519_public_key(encoded: &[u8]) -> Result<X25519PublicKey, AuthError> {
    let spki = SubjectPublicKeyInfoRef::from_der(encoded)
        .map_err(|err| AuthError::InvalidPublicKey(err.to_string()))?;
    if spki.algorithm.oid != X25519_OID || spki.algorithm.parameters.is_some() {
        return Err(AuthError::InvalidPublicKey(format!(
            "expected X25519 public key, got {}",
            spki.algorithm.oid
        )));
    }
    let raw = spki.subject_public_key.raw_bytes();
    if spki.subject_public_key.unused_bits() != 0 || raw.len() != X25519_KEY_LENGTH {
        return Err(AuthError::InvalidPublicKey(format!(
            "invalid X25519 public key length: {} (expected {X25519_KEY_LENGTH})",
            raw.len()
        )));
    }
    let mut bytes = [0_u8; X25519_KEY_LENGTH];
    bytes.copy_from_slice(raw);
    Ok(X25519PublicKey::from(bytes))
}

/// 将 X25519 原始公钥编码为 X.509 SubjectPublicKeyInfo DER（44 字节，与 Java `getEncoded()` 一致）。
fn encode_x25519_public_der(key: &X25519PublicKey) -> Result<Vec<u8>, AuthError> {
    let spki = SubjectPublicKeyInfoRef {
        algorithm: AlgorithmIdentifierRef {
            oid: X25519_OID,
            parameters: None,
        },
        subject_public_key: BitStringRef::new(0, key.as_bytes())
            .map_err(|err| AuthError::KeyExchange(err.to_string()))?,
    };
    spki.to_der()
        .map_err(|err| AuthError::KeyExchange(err.to_string()))
}

/// X25519 共享密钥派生（按 RFC 7748 clamp 私钥标量，并拒绝全零共享密钥）。
fn derive_shared_secret(
    own_private: &StaticSecret,
    peer_public: &X25519PublicKey,
) -> Result<Vec<u8>, AuthError> {
    let secret = own_private.diffie_hellman(peer_public);
    if !secret.was_contributory() {
        return Err(AuthError::KeyExchange(
            "X25519 shared secret is all zeros".to_string(),
        ));
    }
    Ok(secret.to_bytes().to_vec())
}

/// HMAC-SHA256（等价 Java `Mac.getInstance("HmacSHA256")`）。
fn hmac_sha256(key: &[u8], data: &[u8]) -> Result<Vec<u8>, AuthError> {
    let mut mac = Hmac::<Sha256>::new_from_slice(key)
        .map_err(|err| AuthError::KeyExchange(err.to_string()))?;
    mac.update(data);
    Ok(mac.finalize().into_bytes().to_vec())
}

/// 对应 Java `expand(prk, info, length)`：单块 HKDF-Expand `HMAC-SHA256(prk, info || 0x01)` 截断。
fn expand_array<const N: usize>(prk: &[u8], info: &str) -> Result<[u8; N], AuthError> {
    let mut input = Vec::with_capacity(info.len() + 1);
    input.extend_from_slice(info.as_bytes());
    input.push(1);
    let digest = hmac_sha256(prk, &input)?;
    if digest.len() < N {
        return Err(AuthError::KeyExchange(format!(
            "HKDF expand length {N} exceeds HMAC-SHA256 output length {}",
            digest.len()
        )));
    }
    digest[..N]
        .try_into()
        .map_err(|_| AuthError::KeyExchange("invalid derived key length".to_string()))
}

fn write_peer(output: &mut Vec<u8>, name: &str, encoded_key: &[u8]) {
    output.extend_from_slice(name.as_bytes());
    output.push(SEPARATOR);
    output.extend_from_slice(encoded_key);
}

/// Java `SessionKeys26_4.base32Hex`：每 5 字节按大端拼成 40 bit，输出 8 个 5-bit 字符。
fn base32_hex(data: &[u8]) -> Result<String, AuthError> {
    if data.len() % 5 != 0 {
        return Err(AuthError::KeyExchange(format!(
            "base32hex input length must be a multiple of 5, got {}",
            data.len()
        )));
    }
    let mut output = String::with_capacity(data.len() / 5 * 8);
    for chunk in data.chunks_exact(5) {
        let mut buffer = 0_u64;
        for &byte in chunk {
            buffer = (buffer << 8) | u64::from(byte);
        }
        for shift in (0..8).rev() {
            let index = ((buffer >> (shift * 5)) & 0x1F) as usize;
            output.push(BASE_32_HEX[index] as char);
        }
    }
    Ok(output)
}

/// 精确复刻 Java `Arrays.hashCode(byte[])`：
/// `int result = 1; for (byte element : a) result = 31 * result + element;`（有符号 byte，i32 回绕）。
fn java_arrays_hash_code(bytes: &[u8]) -> i32 {
    let mut result = 1_i32;
    for &byte in bytes {
        result = result
            .wrapping_mul(31)
            .wrapping_add(i32::from(byte as i8));
    }
    result
}

/// 精确复刻 `java.util.Random`（48-bit LCG）的 `next` / `nextInt` / `nextBytes`。
#[derive(Debug, Clone)]
struct JavaRandom {
    seed: u64,
}

impl JavaRandom {
    const MULTIPLIER: u64 = 0x5_DEEC_E66D;
    const ADDEND: u64 = 0xB;
    const MASK: u64 = (1_u64 << 48) - 1;

    /// `new Random(seed)`：`this.seed = (seed ^ 0x5DEECE66DL) & ((1L << 48) - 1)`。
    fn new(seed: i32) -> Self {
        // Java 中 seed 为 int，异或前符号扩展成 long；`as i64 as u64` 保持同一 64 位位型。
        let seed = seed as i64 as u64;
        Self {
            seed: (seed ^ Self::MULTIPLIER) & Self::MASK,
        }
    }

    /// `next(bits)`：`nextseed = (oldseed * 0x5DEECE66DL + 0xBL) & ((1L << 48) - 1)`，
    /// 返回 `(int) (nextseed >>> (48 - bits))`。
    fn next(&mut self, bits: u32) -> i32 {
        self.seed = self
            .seed
            .wrapping_mul(Self::MULTIPLIER)
            .wrapping_add(Self::ADDEND)
            & Self::MASK;
        (self.seed >> (48 - bits)) as i32
    }

    fn next_int(&mut self) -> i32 {
        self.next(32)
    }

    /// `nextBytes`：每次 `nextInt()` 按小端填最多 4 字节（`rnd >>= 8` 算术右移，只取低 8 位）。
    fn next_bytes(&mut self, bytes: &mut [u8]) {
        let mut index = 0;
        while index < bytes.len() {
            let mut rnd = self.next_int();
            let count = (bytes.len() - index).min(4);
            for _ in 0..count {
                bytes[index] = (rnd & 0xFF) as u8;
                index += 1;
                rnd >>= 8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        assert!(s.len() % 2 == 0);
        (0..s.len() / 2)
            .map(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn hkdf_salt_matches_java_bytebuffer_big_endian() {
        assert_eq!(
            hex("2c57d311d9daf28773382f892c0a48fc5e4ac355533c9a90").as_slice(),
            HKDF_SALT
        );
    }

    #[test]
    fn java_random_matches_jdk8_reference_vectors() {
        // 向量由本机 JDK 8 `java.util.Random` 实跑得到（见 crypto264_java_check/SessionKeysCheck.java）。
        let mut r0 = JavaRandom::new(0);
        assert_eq!(r0.next_int(), -1_155_484_576);

        let mut r42 = JavaRandom::new(42);
        let mut bytes16 = [0_u8; 16];
        r42.next_bytes(&mut bytes16);
        assert_eq!(hex("359d41baf78afe0de1bbe7ae28c0450c").as_slice(), bytes16);

        let mut rm1 = JavaRandom::new(-1);
        let mut bytes32 = [0_u8; 32];
        rm1.next_bytes(&mut bytes32);
        assert_eq!(
            hex("b36cd944c3228770172024039eff4b8c695e7ea94cbbcd999ab39b6a0cc53766").as_slice(),
            bytes32
        );

        let hash = java_arrays_hash_code(&[0x01, 0x80, 0xff, 0x7f, 0xfe]);
        assert_eq!(hash, 25_742_398);
        let mut r_hash = JavaRandom::new(hash);
        let mut bytes_hash = [0_u8; 16];
        r_hash.next_bytes(&mut bytes_hash);
        assert_eq!(
            hex("301adee90a59155cc5e4481864509760").as_slice(),
            bytes_hash
        );
    }

    #[test]
    fn java_arrays_hash_code_handles_signed_bytes_and_wrapping() {
        // Java: int result = 1; for (byte b : a) result = 31 * result + b;
        assert_eq!(java_arrays_hash_code(&[]), 1);
        assert_eq!(java_arrays_hash_code(&[0x7f]), 31 + 127);
        assert_eq!(java_arrays_hash_code(&[0x80]), 31 - 128);
        assert_eq!(java_arrays_hash_code(&[0xff]), 31 - 1);
        assert_eq!(java_arrays_hash_code(&[0xff; 32]), {
            let mut result = 1_i32;
            for _ in 0..32 {
                result = result.wrapping_mul(31).wrapping_sub(1);
            }
            result
        });
    }

    #[test]
    fn base32_hex_matches_java_loop() {
        assert_eq!(base32_hex(&[0; 5]).unwrap(), "00000000");
        assert_eq!(
            base32_hex(&[0xff, 0xff, 0xff, 0xff, 0xff]).unwrap(),
            "VVVVVVVV"
        );
        assert_eq!(
            base32_hex(&[0x00, 0x01, 0x02, 0x03, 0x04]).unwrap(),
            "000G40O4"
        );
        assert_eq!(
            base32_hex(&[0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09]).unwrap(),
            "000G40O40K30E209"
        );
        assert!(base32_hex(&[0; 4]).is_err());
    }
}
