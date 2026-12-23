//! 26.4+ 会话密钥派生集成测试：X25519 / HKDF-SHA256 / Java Random IV /
//! base32hex / 双向一致性 / 与 Java 参考实现交叉验证向量。

use std::net::IpAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use qexed_auth::session_keys::{
    create_salt, derive_client_session, derive_server_session, DerivedSession, ServerKeyPair,
    SessionKeyPair, DEFAULT_SERVER_NAME, HKDF_SALT,
};
use qexed_auth::{AuthError, Authenticator, SessionVerifier};
use qexed_packet::net_types::GameProfile;

struct TestRng;

impl rand_core::TryRng for TestRng {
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

impl rand_core::TryCryptoRng for TestRng {}

// ─────────────────────────── 固定向量工具 ───────────────────────────

fn hex(s: &str) -> Vec<u8> {
    assert!(s.len() % 2 == 0);
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).unwrap())
        .collect()
}

/// RFC 7748 §6.1 X25519 测试向量（Alice 作为服务端，Bob 作为客户端）。
const ALICE_PRIVATE: &str = "77076d0a7318a57d3c16c17251b26645df4c2f87ebc0992ab177fba51db92c2a";
const ALICE_PUBLIC_DER: &str = "302a300506032b656e0321008520f0098930a754748b7ddcb43ef75a0dbf3a0d26381af4eba4a98eaa9b4e6a";
const BOB_PRIVATE: &str = "5dab087e624a8a4b79e17f8b83800ee66f3bb1292618b6fd1c2f8b27ff88e0eb";
const BOB_PUBLIC_DER: &str = "302a300506032b656e032100de9edb7d7b7dc1b4d35b61c2ece435373f8343c85b78674dadfc7e146f882b4f";
// Java 侧交叉验证脚本（crypto264_java_check/SessionKeysCheck.java）以 RFC 7748 的
// X25519(Alice private, Bob public) = 4a5d9d5b...61742 作为 sharedSecret 输入，
// 因此下列期望向量同时校验了 Rust 侧 X25519 协商结果与 RFC 7748 一致。

const PROTOCOL_26_4_1: i32 = 779;
/// Java 交叉验证 vector1：salt = 0x0123456789ABCDEF，authenticate = true。
const VECTOR1_SALT: i64 = 0x0123_4567_89AB_CDEF;
/// Java 交叉验证 vector2：salt = -81985529216486895（0xFEDCBA9876543211），authenticate = false。
const VECTOR2_SALT: i64 = -81_985_529_216_486_895;

fn alice() -> SessionKeyPair {
    SessionKeyPair::from_private_key_bytes(&hex(ALICE_PRIVATE)).unwrap()
}

fn bob() -> SessionKeyPair {
    SessionKeyPair::from_private_key_bytes(&hex(BOB_PRIVATE)).unwrap()
}

fn assert_session_eq(actual: &DerivedSession, expected: &DerivedSession) {
    assert_eq!(actual.server_to_client_key, expected.server_to_client_key);
    assert_eq!(actual.server_to_client_iv, expected.server_to_client_iv);
    assert_eq!(actual.client_to_server_key, expected.client_to_server_key);
    assert_eq!(actual.client_to_server_iv, expected.client_to_server_iv);
    assert_eq!(actual.integrity_digest, expected.integrity_digest);
    assert_eq!(actual.authentication_digest, expected.authentication_digest);
}

fn assert_base32hex(s: &str) {
    assert_eq!(s.len(), 40, "authenticationDigest 必须是 40 字符: {s}");
    assert!(
        s.bytes()
            .all(|b| b.is_ascii_digit() || (b'A'..=b'V').contains(&b)),
        "非 base32hex 字符: {s}"
    );
}

// ─────────────────────────── X25519 / DER ───────────────────────────

#[test]
fn x25519_public_der_matches_rfc7748_keys() {
    let server = alice();
    let client = bob();
    assert_eq!(server.public_key_der(), hex(ALICE_PUBLIC_DER).as_slice());
    assert_eq!(client.public_key_der(), hex(BOB_PUBLIC_DER).as_slice());
    // 长度 44 字节（12 字节 SPKI 前缀 + 32 字节原始公钥）。
    assert_eq!(server.public_key_der().len(), 44);
    // 别名类型可用。
    let alias: ServerKeyPair = server;
    assert_eq!(alias.public_key_der(), hex(ALICE_PUBLIC_DER).as_slice());
}

#[test]
fn generated_keypairs_derive_identical_sessions_on_both_sides() {
    let server_pair = SessionKeyPair::generate().unwrap();
    let client_pair = SessionKeyPair::generate().unwrap();
    assert_eq!(server_pair.public_key_der().len(), 44);
    assert_eq!(client_pair.public_key_der().len(), 44);
    assert_ne!(server_pair.public_key_der(), client_pair.public_key_der());

    let salt = create_salt();
    let server_view = derive_server_session(
        &server_pair,
        DEFAULT_SERVER_NAME,
        "Alice",
        client_pair.public_key_der(),
        PROTOCOL_26_4_1,
        salt,
        true,
    )
    .unwrap();
    let client_view = derive_client_session(
        &client_pair,
        DEFAULT_SERVER_NAME,
        "Alice",
        server_pair.public_key_der(),
        PROTOCOL_26_4_1,
        salt,
        true,
    )
    .unwrap();

    assert_session_eq(&server_view, &client_view);
    assert_base32hex(&server_view.authentication_digest);
    // 方向密钥通常互不相同（独立 HKDF info）。
    assert_ne!(server_view.server_to_client_key, server_view.client_to_server_key);
    assert_ne!(server_view.server_to_client_iv, server_view.client_to_server_iv);

    // 同样的固定密钥对重复派生必须完全可复现。
    let server_again = derive_server_session(
        &alice(),
        "server",
        "Alice",
        bob().public_key_der(),
        PROTOCOL_26_4_1,
        VECTOR1_SALT,
        true,
    )
    .unwrap();
    let client_again = derive_client_session(
        &bob(),
        "server",
        "Alice",
        alice().public_key_der(),
        PROTOCOL_26_4_1,
        VECTOR1_SALT,
        true,
    )
    .unwrap();
    assert_session_eq(&server_again, &client_again);
}

// ─────────────────────────── Java 参考实现交叉验证 ───────────────────────────

#[test]
fn vector1_server_side_matches_java_reference() {
    let session = derive_server_session(
        &alice(),
        "server",
        "Alice",
        &hex(BOB_PUBLIC_DER),
        PROTOCOL_26_4_1,
        VECTOR1_SALT,
        true,
    )
    .unwrap();

    assert_eq!(
        session.server_to_client_key,
        hex("08522f9f42234ab95a76a71899ecbfc7").as_slice()
    );
    assert_eq!(
        session.client_to_server_key,
        hex("f302b20f244b2e533a15a034a391268e").as_slice()
    );
    assert_eq!(
        session.server_to_client_iv,
        hex("8b9362305d9746b59096c35eeb0bad93").as_slice()
    );
    assert_eq!(
        session.client_to_server_iv,
        hex("2e8bdde2ead83356d5825174f2830963").as_slice()
    );
    assert_eq!(
        session.integrity_digest,
        hex("70efebb14bd7f35c22944045e5c29c9db40e0d98bfd145e6540436e72d20efd4").as_slice()
    );
    assert_eq!(
        session.authentication_digest,
        "FGKMQ9NAKDLUFF7RD9FCOAMKU4QRT4INRH9LDGOI"
    );
    assert_base32hex(&session.authentication_digest);
}

#[test]
fn vector1_client_side_matches_java_reference_and_server_side() {
    let server_session = derive_server_session(
        &alice(),
        "server",
        "Alice",
        &hex(BOB_PUBLIC_DER),
        PROTOCOL_26_4_1,
        VECTOR1_SALT,
        true,
    )
    .unwrap();
    let client_session = derive_client_session(
        &bob(),
        "server",
        "Alice",
        &hex(ALICE_PUBLIC_DER),
        PROTOCOL_26_4_1,
        VECTOR1_SALT,
        true,
    )
    .unwrap();

    assert_session_eq(&client_session, &server_session);
    // 客户端提交到登录 key 包的 signature 就是服务端计算的 integrity_digest。
    assert_eq!(
        client_session.integrity_digest,
        hex("70efebb14bd7f35c22944045e5c29c9db40e0d98bfd145e6540436e72d20efd4").as_slice()
    );
}

#[test]
fn vector2_unauthenticated_negative_salt_matches_java_reference() {
    // authenticate = false 时 integrityData 中的标志字节为 2，salt 为负值按 i64 大端补码编码。
    let server_session = derive_server_session(
        &alice(),
        "server",
        "Alice",
        &hex(BOB_PUBLIC_DER),
        PROTOCOL_26_4_1,
        VECTOR2_SALT,
        false,
    )
    .unwrap();

    assert_eq!(
        server_session.server_to_client_key,
        hex("6d923ec18062f397638e9c066610b294").as_slice()
    );
    assert_eq!(
        server_session.client_to_server_key,
        hex("f8c8aca7806bc1850c41ef4ce89bf1f1").as_slice()
    );
    assert_eq!(
        server_session.server_to_client_iv,
        hex("e7366f4db1d94bb2d9fd9a3ee110530f").as_slice()
    );
    assert_eq!(
        server_session.client_to_server_iv,
        hex("8d0b5e54a4ae58e837de76025fb82d64").as_slice()
    );
    assert_eq!(
        server_session.integrity_digest,
        hex("ae40b3ed53ce8da367cd9b5ca7cb00128243e9ea9f3b3afcf7bd0882537b9038").as_slice()
    );
    assert_eq!(
        server_session.authentication_digest,
        "2M63Q1AGLS5UHINHNO13NB4P6L3VBGM1OK65J97D"
    );
    assert_base32hex(&server_session.authentication_digest);

    let client_session = derive_client_session(
        &bob(),
        "server",
        "Alice",
        &hex(ALICE_PUBLIC_DER),
        PROTOCOL_26_4_1,
        VECTOR2_SALT,
        false,
    )
    .unwrap();
    assert_session_eq(&client_session, &server_session);
}

// ─────────────────────────── 参数敏感性 / 摘要 ───────────────────────────

#[test]
fn session_material_depends_on_each_parameter() {
    let base = derive_server_session(
        &alice(),
        "server",
        "Alice",
        &hex(BOB_PUBLIC_DER),
        PROTOCOL_26_4_1,
        VECTOR1_SALT,
        true,
    )
    .unwrap();

    // authenticate 只影响 integrityDigest；AES key 与 authenticationDigest 与之无关，
    // 但 IV 由 integrityDigest 派生，因此也会随之改变。
    let unauth = derive_server_session(
        &alice(),
        "server",
        "Alice",
        &hex(BOB_PUBLIC_DER),
        PROTOCOL_26_4_1,
        VECTOR1_SALT,
        false,
    )
    .unwrap();
    assert_eq!(unauth.server_to_client_key, base.server_to_client_key);
    assert_eq!(unauth.client_to_server_key, base.client_to_server_key);
    assert_eq!(unauth.authentication_digest, base.authentication_digest);
    assert_ne!(unauth.integrity_digest, base.integrity_digest);
    assert_ne!(unauth.server_to_client_iv, base.server_to_client_iv);
    assert_ne!(unauth.client_to_server_iv, base.client_to_server_iv);

    // salt / protocol / serverName / clientName 变化都会改变密钥与摘要。
    let other_salt = derive_server_session(
        &alice(),
        "server",
        "Alice",
        &hex(BOB_PUBLIC_DER),
        PROTOCOL_26_4_1,
        VECTOR1_SALT.wrapping_add(1),
        true,
    )
    .unwrap();
    assert_ne!(other_salt.server_to_client_key, base.server_to_client_key);
    assert_ne!(other_salt.integrity_digest, base.integrity_digest);
    assert_ne!(
        other_salt.authentication_digest,
        base.authentication_digest
    );

    let other_protocol = derive_server_session(
        &alice(),
        "server",
        "Alice",
        &hex(BOB_PUBLIC_DER),
        PROTOCOL_26_4_1 + 1,
        VECTOR1_SALT,
        true,
    )
    .unwrap();
    assert_ne!(
        other_protocol.server_to_client_key,
        base.server_to_client_key
    );
    assert_ne!(other_protocol.integrity_digest, base.integrity_digest);

    let other_server_name = derive_server_session(
        &alice(),
        "lobby",
        "Alice",
        &hex(BOB_PUBLIC_DER),
        PROTOCOL_26_4_1,
        VECTOR1_SALT,
        true,
    )
    .unwrap();
    assert_ne!(
        other_server_name.server_to_client_key,
        base.server_to_client_key
    );

    let other_client_name = derive_server_session(
        &alice(),
        "server",
        "Bob",
        &hex(BOB_PUBLIC_DER),
        PROTOCOL_26_4_1,
        VECTOR1_SALT,
        true,
    )
    .unwrap();
    assert_ne!(
        other_client_name.server_to_client_key,
        base.server_to_client_key
    );
    // 名称参与 authenticationDigest 的输入哈希。
    assert_ne!(
        other_client_name.authentication_digest,
        base.authentication_digest
    );

    // 交换两端公钥（错误的 peer key）会得出不同的共享密钥与结果。
    let swapped = derive_server_session(
        &alice(),
        "server",
        "Alice",
        &hex(ALICE_PUBLIC_DER),
        PROTOCOL_26_4_1,
        VECTOR1_SALT,
        true,
    )
    .unwrap();
    assert_ne!(swapped.server_to_client_key, base.server_to_client_key);
}

// ─────────────────────────── 错误路径 ───────────────────────────

#[test]
fn peer_public_key_must_be_x25519_spki_der() {
    let server = alice();

    // 空 / 截断 / 垃圾字节。
    for bad in [
        Vec::new(),
        ALICE_PUBLIC_DER.as_bytes().to_vec(),
        hex("302a300506032b656e032100"),
        hex("00"),
    ] {
        let err = derive_server_session(
            &server,
            "server",
            "Alice",
            &bad,
            PROTOCOL_26_4_1,
            VECTOR1_SALT,
            true,
        )
        .unwrap_err();
        assert!(
            matches!(err, AuthError::InvalidPublicKey(_)),
            "expected InvalidPublicKey, got {err:?}"
        );
    }

    // 其它算法公钥（Ed25519，SPKI OID 1.3.101.112）必须被拒绝。
    let ed_der = hex(concat!(
        "302a300506032b6570032100d75a980182b10ab7d54bfed3c964073a",
        "0ee172f3daa62325af021a68f707511a",
    ));
    let err = derive_server_session(
        &server,
        "server",
        "Alice",
        &ed_der,
        PROTOCOL_26_4_1,
        VECTOR1_SALT,
        true,
    )
    .unwrap_err();
    assert!(
        matches!(err, AuthError::InvalidPublicKey(_)),
        "expected InvalidPublicKey, got {err:?}"
    );

    // RSA 公钥同样必须被拒绝。
    let rsa_key = rsa::PrivateKey::new(&mut TestRng, 1024).unwrap();
    let rsa_der = rsa::pkcs8::EncodePublicKey::to_public_key_der(&rsa_key.to_public_key())
        .unwrap()
        .as_bytes()
        .to_vec();
    let err = derive_server_session(
        &server,
        "server",
        "Alice",
        &rsa_der,
        PROTOCOL_26_4_1,
        VECTOR1_SALT,
        true,
    )
    .unwrap_err();
    assert!(
        matches!(err, AuthError::InvalidPublicKey(_)),
        "expected InvalidPublicKey, got {err:?}"
    );

    // 客户端侧派生同样校验服务端公钥。
    let err = derive_client_session(
        &bob(),
        "server",
        "Alice",
        &ed_der,
        PROTOCOL_26_4_1,
        VECTOR1_SALT,
        true,
    )
    .unwrap_err();
    assert!(matches!(err, AuthError::InvalidPublicKey(_)));

    // 原始私钥长度非法。
    for bad_len in [0usize, 31, 33] {
        let err = SessionKeyPair::from_private_key_bytes(&vec![0u8; bad_len]).unwrap_err();
        assert!(matches!(err, AuthError::KeyExchange(_)), "got {err:?}");
    }
}

// ─────────────────────────── 盐 / 常量 ───────────────────────────

#[test]
fn create_salt_is_random_i64() {
    let mut salts = std::collections::BTreeSet::new();
    for _ in 0..32 {
        salts.insert(create_salt());
    }
    assert!(
        salts.len() > 1,
        "create_salt 必须随机，不能返回固定值: {salts:?}"
    );
    assert!(
        salts.iter().any(|salt| *salt != 0),
        "create_salt 不应全为 0"
    );
}

#[test]
fn constants_match_java_reference() {
    assert_eq!(DEFAULT_SERVER_NAME, "server");
    assert_eq!(
        HKDF_SALT,
        hex("2c57d311d9daf28773382f892c0a48fc5e4ac355533c9a90").as_slice()
    );
}

// ─────────────────────────── verify_session_with_hash ───────────────────────────

struct RecordingVerifier {
    expected_username: String,
    expected_hash: Option<String>,
    profile: GameProfile,
    fail: bool,
    calls: AtomicUsize,
    seen: Mutex<Vec<(String, String, Option<IpAddr>)>>,
}

impl RecordingVerifier {
    fn new(expected_username: &str, expected_hash: Option<&str>, profile: GameProfile) -> Self {
        Self {
            expected_username: expected_username.to_string(),
            expected_hash: expected_hash.map(str::to_string),
            profile,
            fail: false,
            calls: AtomicUsize::new(0),
            seen: Mutex::new(Vec::new()),
        }
    }

    fn failing(username: &str) -> Self {
        Self {
            expected_username: username.to_string(),
            expected_hash: None,
            profile: GameProfile::default(),
            fail: true,
            calls: AtomicUsize::new(0),
            seen: Mutex::new(Vec::new()),
        }
    }
}

impl SessionVerifier for RecordingVerifier {
    fn verify<'a>(
        &'a self,
        username: &'a str,
        server_hash: &'a str,
        remote_ip: Option<IpAddr>,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = Result<GameProfile, AuthError>> + Send + 'a>,
    > {
        Box::pin(async move {
            self.calls.fetch_add(1, Ordering::SeqCst);
            self.seen.lock().unwrap().push((
                username.to_string(),
                server_hash.to_string(),
                remote_ip,
            ));
            if self.fail || username != self.expected_username {
                return Err(AuthError::SessionNotConfirmed(username.to_string()));
            }
            if let Some(expected) = &self.expected_hash {
                if expected != server_hash {
                    return Err(AuthError::SessionNotConfirmed(username.to_string()));
                }
            }
            Ok(self.profile.clone())
        })
    }
}

#[tokio::test]
async fn verify_session_with_hash_forwards_hash_and_returns_profile() {
    // 用真实派生出的 authenticationDigest 作为 26.4 hasJoined 的 serverId。
    let session = derive_server_session(
        &alice(),
        "server",
        "Alice",
        &hex(BOB_PUBLIC_DER),
        PROTOCOL_26_4_1,
        VECTOR1_SALT,
        true,
    )
    .unwrap();
    let digest = session.authentication_digest.clone();

    let profile = GameProfile {
        uuid: uuid::Uuid::parse_str("00112233-4455-6677-8899-aabbccddeeff").unwrap(),
        username: "Alice".to_string(),
        properties: Vec::new(),
    };
    let verifier = Arc::new(RecordingVerifier::new(
        "Alice",
        Some(&digest),
        profile.clone(),
    ));
    let authenticator = Authenticator::new_with_verifier(verifier.clone()).unwrap();
    let ip: IpAddr = "203.0.113.7".parse().unwrap();

    let got = authenticator
        .verify_session_with_hash("Alice", &digest, Some(ip))
        .await
        .unwrap();
    assert_eq!(got, profile);
    assert_eq!(verifier.calls.load(Ordering::SeqCst), 1);
    let seen = verifier.seen.lock().unwrap().clone();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].0, "Alice");
    assert_eq!(seen[0].1, digest);
    assert_eq!(seen[0].2, Some(ip));
}

#[tokio::test]
async fn verify_session_with_hash_propagates_failures() {
    let session = derive_server_session(
        &alice(),
        "server",
        "Alice",
        &hex(BOB_PUBLIC_DER),
        PROTOCOL_26_4_1,
        VECTOR1_SALT,
        true,
    )
    .unwrap();

    // hash 不匹配 -> SessionNotConfirmed（mock 语义）。
    let verifier = Arc::new(RecordingVerifier::new(
        "Alice",
        Some("EXPECTED-DIGEST"),
        GameProfile::default(),
    ));
    let authenticator = Authenticator::new_with_verifier(verifier.clone()).unwrap();
    let err = authenticator
        .verify_session_with_hash("Alice", &session.authentication_digest, None)
        .await
        .unwrap_err();
    assert!(
        matches!(err, AuthError::SessionNotConfirmed(ref name) if name == "Alice"),
        "got {err:?}"
    );
    // 失败路径仍已调用一次 verifier，并原样传递 hash。
    assert_eq!(verifier.calls.load(Ordering::SeqCst), 1);
    assert_eq!(
        verifier.seen.lock().unwrap()[0].1,
        session.authentication_digest
    );

    // verifier 明确返回 SessionNotConfirmed。
    let failing = Arc::new(RecordingVerifier::failing("Bob"));
    let authenticator = Authenticator::new_with_verifier(failing.clone()).unwrap();
    let err = authenticator
        .verify_session_with_hash("Bob", "ANY", None)
        .await
        .unwrap_err();
    assert!(
        matches!(err, AuthError::SessionNotConfirmed(ref name) if name == "Bob"),
        "got {err:?}"
    );
    assert_eq!(failing.calls.load(Ordering::SeqCst), 1);
}
