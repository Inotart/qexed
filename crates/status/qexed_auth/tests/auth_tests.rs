//! qexed_auth 集成测试：离线 UUID / Java signed hex / 会话哈希 / UUID 解析 /
//! RSA 登录密钥解密（真实 RSA-1024）/ Mock 会话校验 / 本地 HTTP 会话服务器分支。

use std::io::{Read as _, Write as _};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use qexed_auth::{
    AuthConfig, AuthError, Authenticator, MojangSessionVerifier, SessionVerifier, java_signed_hex,
    minecraft_server_hash, offline_profile, offline_uuid, parse_mojang_uuid, random_verify_token,
};
use qexed_packet::net_types::GameProfile;
use rsa::pkcs1v15::EncryptingKey;
use rsa::pkcs8::DecodePublicKey;
use rsa::traits::{PublicKeyParts, RandomizedEncryptor};
use rsa::PublicKey;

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

// ─────────────────────────── 离线 UUID / profile ───────────────────────────

#[test]
fn offline_uuid_matches_known_vector() {
    assert_eq!(
        offline_uuid("Steve").to_string(),
        "5627dd98-e6be-3c21-b8a8-e92344183641"
    );
    // 同一用户名确定；不同用户名不同。
    assert_eq!(offline_uuid("Steve"), offline_uuid("Steve"));
    assert_ne!(offline_uuid("Steve"), offline_uuid("Alex"));
    // 版本位 = 3，变体位 = RFC 4122。
    let bytes = *offline_uuid("Steve").as_bytes();
    assert_eq!(bytes[6] & 0xf0, 0x30);
    assert_eq!(bytes[8] & 0xc0, 0x80);
}

#[test]
fn offline_profile_has_uuid_username_and_no_properties() {
    let profile = offline_profile("Steve");
    assert_eq!(profile.uuid, offline_uuid("Steve"));
    assert_eq!(profile.username, "Steve");
    assert!(profile.properties.is_empty());
}

// ─────────────────────────── Java signed hex / server hash ───────────────────────────

#[test]
fn java_signed_hex_known_vectors() {
    assert_eq!(java_signed_hex(&[0, 0, 0x0f]), "f");
    assert_eq!(java_signed_hex(&[0xff; 20]), "-1");
    assert_eq!(java_signed_hex(&[0x80, 0, 0]), "-800000");
    assert_eq!(java_signed_hex(&[]), "0");
    assert_eq!(java_signed_hex(&[0]), "0");
    assert_eq!(java_signed_hex(&[0x7f]), "7f");
    assert_eq!(java_signed_hex(&[0x00, 0x01, 0x00]), "100");
    assert_eq!(java_signed_hex(&[0x01, 0x00]), "100");
}

#[test]
fn minecraft_server_hash_known_vectors() {
    // SHA1("") = da39a3ee5e6b4b0d3255bfef95601890afd80709 → 负数补码 hex
    assert_eq!(
        minecraft_server_hash("", &[], &[]),
        "-25c65c11a194b4f2cdaa40106a9fe76f5027f8f7"
    );
    // SHA1("" || [0u8;16] || b"qexed-test-key")
    assert_eq!(
        minecraft_server_hash("", &[0_u8; 16], b"qexed-test-key"),
        "-477ba651649f70e631c6db0ba3c9868e47e69aeb"
    );
    // server_id 参与哈希：非空 server_id 必须改变结果。
    assert_ne!(
        minecraft_server_hash("", &[0_u8; 16], b"key"),
        minecraft_server_hash("srv", &[0_u8; 16], b"key")
    );
}

// ─────────────────────────── UUID 解析 / 随机 token ───────────────────────────

#[test]
fn parse_mojang_uuid_accepts_plain_and_hyphenated() {
    let expected = uuid::Uuid::parse_str("00112233-4455-6677-8899-aabbccddeeff").unwrap();
    assert_eq!(
        parse_mojang_uuid("00112233445566778899aabbccddeeff").unwrap(),
        expected
    );
    assert_eq!(
        parse_mojang_uuid("00112233-4455-6677-8899-aabbccddeeff").unwrap(),
        expected
    );
    assert!(matches!(parse_mojang_uuid("not-a-uuid"), Err(AuthError::Parse(_))));
    assert!(matches!(parse_mojang_uuid("zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz"), Err(AuthError::Parse(_))));
    // 32 字节非 ASCII 不得 panic。
    assert!(parse_mojang_uuid("éééé").is_err());
}

#[test]
fn random_verify_token_is_four_bytes_and_randomized() {
    let mut any_nonzero = false;
    for _ in 0..16 {
        let token = random_verify_token();
        assert_eq!(token.len(), 4);
        if token.iter().any(|b| *b != 0) {
            any_nonzero = true;
        }
    }
    assert!(any_nonzero, "16 次随机 token 不应全为 0");
}

// ─────────────────────────── Authenticator: RSA 解密 ───────────────────────────

struct MockVerifier {
    expected_username: String,
    expected_hash: Option<String>,
    profile: GameProfile,
    fail: bool,
    calls: AtomicUsize,
    seen: Mutex<Vec<(String, String, Option<IpAddr>)>>,
}

impl MockVerifier {
    fn new(expected_username: &str, expected_hash: Option<String>, profile: GameProfile) -> Self {
        Self {
            expected_username: expected_username.to_string(),
            expected_hash,
            profile,
            fail: false,
            calls: AtomicUsize::new(0),
            seen: Mutex::new(Vec::new()),
        }
    }

    fn failing() -> Self {
        Self {
            expected_username: String::new(),
            expected_hash: None,
            profile: GameProfile::default(),
            fail: true,
            calls: AtomicUsize::new(0),
            seen: Mutex::new(Vec::new()),
        }
    }
}

impl SessionVerifier for MockVerifier {
    fn verify<'a>(
        &'a self,
        username: &'a str,
        server_hash: &'a str,
        remote_ip: Option<IpAddr>,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<
                    Output = Result<GameProfile, AuthError>,
                > + Send
                + 'a,
        >,
    > {
        Box::pin(async move {
            self.calls.fetch_add(1, Ordering::SeqCst);
            self.seen
                .lock()
                .unwrap()
                .push((username.to_string(), server_hash.to_string(), remote_ip));

            if self.fail {
                return Err(AuthError::SessionNotConfirmed(username.to_string()));
            }
            if username != self.expected_username {
                return Err(AuthError::SessionNotConfirmed(username.to_string()));
            }
            if let Some(expected) = &self.expected_hash {
                if expected != server_hash {
                    return Err(AuthError::Parse(format!(
                        "unexpected server hash: {server_hash}"
                    )));
                }
            }
            Ok(self.profile.clone())
        })
    }
}

fn encrypt_with_public_der(public_key_der: &[u8], data: &[u8]) -> Vec<u8> {
    let public_key = PublicKey::from_public_key_der(public_key_der).expect("valid DER public key");
    assert_eq!(public_key.size(), 128);
    EncryptingKey::new(public_key)
        .encrypt_with_rng(&mut TestRng, data)
        .expect("PKCS1 public encrypt")
}

fn assert_send_sync<T: Send + Sync>() {}

#[test]
fn authenticator_is_send_sync_and_exposes_der_public_key() {
    assert_send_sync::<Authenticator>();
    assert_send_sync::<Arc<Authenticator>>();

    let auth = Authenticator::new_with_verifier(Arc::new(MockVerifier::failing())).unwrap();
    let der = auth.public_key_der();
    assert!(!der.is_empty());
    // DER 必须能被解析回 RSA 公钥（1024-bit）。
    let public_key = PublicKey::from_public_key_der(der).expect("public_key_der must be valid DER");
    assert_eq!(public_key.size(), 128);
}

#[test]
fn decrypt_login_key_roundtrips_and_validates() {
    let auth = Authenticator::new_with_verifier(Arc::new(MockVerifier::failing())).unwrap();
    let der = auth.public_key_der().to_vec();

    let secret = [0x42_u8; 16];
    let token = [1_u8, 2, 3, 4];
    let enc_secret = encrypt_with_public_der(&der, &secret);
    let enc_token = encrypt_with_public_der(&der, &token);

    // 正常路径。
    let decrypted = auth.decrypt_login_key(&enc_secret, &enc_token, &token).unwrap();
    assert_eq!(decrypted, secret);

    // verify token 不匹配。
    let err = auth
        .decrypt_login_key(&enc_secret, &enc_token, &[9, 9, 9, 9])
        .unwrap_err();
    assert!(matches!(err, AuthError::VerifyTokenMismatch), "got {err:?}");

    // shared secret 长度不是 16。
    let short_secret = [0x42_u8; 15];
    let enc_short = encrypt_with_public_der(&der, &short_secret);
    let err = auth.decrypt_login_key(&enc_short, &enc_token, &token).unwrap_err();
    assert!(
        matches!(err, AuthError::InvalidSecretLength(15)),
        "got {err:?}"
    );

    // 非法密文必须失败。注意 PKCS#1 v1.5 implicit rejection：
    // 非法 padding 不一定返回 InvalidKey，而是得到伪随机明文（表现为 token 不匹配或长度非法）。
    let garbage = vec![0xAA_u8; 16];
    let err = auth.decrypt_login_key(&garbage, &enc_token, &token).unwrap_err();
    assert!(
        matches!(
            err,
            AuthError::InvalidKey(_)
                | AuthError::InvalidSecretLength(_)
                | AuthError::VerifyTokenMismatch
        ),
        "got {err:?}"
    );
    let err = auth.decrypt_login_key(&enc_secret, &garbage, &token).unwrap_err();
    assert!(
        matches!(
            err,
            AuthError::InvalidKey(_)
                | AuthError::InvalidSecretLength(_)
                | AuthError::VerifyTokenMismatch
        ),
        "got {err:?}"
    );
    // 长度不足模长的密文同样不得成功解出 16 字节 secret。
    let err = auth.decrypt_login_key(&[0xAA_u8; 8], &enc_token, &token).unwrap_err();
    assert!(
        matches!(
            err,
            AuthError::InvalidKey(_)
                | AuthError::InvalidSecretLength(_)
                | AuthError::VerifyTokenMismatch
        ),
        "got {err:?}"
    );
}

#[tokio::test]
async fn verify_session_passes_expected_hash_to_verifier() {
    let secret = [0x24_u8; 16];
    // 需要一个临时 authenticator 取 hash；先把 verifier 塞进去，再算期望值。
    let profile = GameProfile {
        uuid: uuid::Uuid::parse_str("00112233-4455-6677-8899-aabbccddeeff").unwrap(),
        username: "Alice".to_string(),
        properties: Vec::new(),
    };
    // 第一次构造仅用于拿到 public_key_der 计算期望 hash —— 但每次构造密钥不同，
    // 所以改用「不校验 hash 的 mock」拿到 authenticator 后再检查 seen 中的 hash
    // 与公开函数对同一 der 的计算结果一致。
    let verifier = Arc::new(MockVerifier::new("Alice", None, profile.clone()));
    let auth = Authenticator::new_with_verifier(verifier.clone()).unwrap();

    let ip = IpAddr::V4(Ipv4Addr::new(203, 0, 113, 7));
    let got = auth.verify_session("Alice", &secret, Some(ip)).await.unwrap();
    assert_eq!(got, profile);
    assert_eq!(verifier.calls.load(Ordering::SeqCst), 1);

    let expected_hash = minecraft_server_hash("", &secret, auth.public_key_der());
    let seen = verifier.seen.lock().unwrap().clone();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].0, "Alice");
    assert_eq!(seen[0].1, expected_hash);
    assert_eq!(seen[0].2, Some(ip));
}

#[tokio::test]
async fn verify_session_rejects_hash_mismatch_and_propagates_failure() {
    let verifier = Arc::new(MockVerifier::new(
        "Alice",
        Some("definitely-not-the-hash".to_string()),
        GameProfile::default(),
    ));
    let auth = Authenticator::new_with_verifier(verifier).unwrap();
    let err = auth
        .verify_session("Alice", &[0x11_u8; 16], None)
        .await
        .unwrap_err();
    assert!(matches!(err, AuthError::Parse(_)), "got {err:?}");

    let failing = Arc::new(MockVerifier::failing());
    let auth = Authenticator::new_with_verifier(failing).unwrap();
    let err = auth
        .verify_session("Bob", &[0x11_u8; 16], None)
        .await
        .unwrap_err();
    match err {
        AuthError::SessionNotConfirmed(name) => assert_eq!(name, "Bob"),
        other => panic!("expected SessionNotConfirmed, got {other:?}"),
    }
}

#[test]
fn auth_config_default_points_to_mojang_session_server() {
    let config = AuthConfig::default();
    assert_eq!(
        config.session_server_url,
        "https://sessionserver.mojang.com/session/minecraft/hasJoined"
    );
    let custom = AuthConfig::new("http://127.0.0.1:1/session");
    assert_eq!(custom.session_server_url, "http://127.0.0.1:1/session");
    // 构造真实 verifier / authenticator 不访问网络。
    let verifier = MojangSessionVerifier::new(config.clone()).unwrap();
    assert_eq!(verifier.session_server_url(), config.session_server_url);
    let authenticator = Authenticator::new_mojang(config).unwrap();
    assert!(!authenticator.public_key_der().is_empty());
}

// ─────────────────────────── 本地 HTTP 会话服务器 ───────────────────────────

struct LocalServer {
    url: String,
    request: Arc<Mutex<String>>,
}

/// 启动一个只应答一次请求的本地 HTTP 服务器（测试结束由进程回收线程）。
fn spawn_local_server(status_line: &'static str, body: &'static str) -> LocalServer {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind local http server");
    let addr: SocketAddr = listener.local_addr().unwrap();
    let request = Arc::new(Mutex::new(String::new()));
    let request_clone = request.clone();

    std::thread::spawn(move || {
        let Ok((mut stream, _)) = listener.accept() else {
            return;
        };
        let mut raw = Vec::new();
        let mut buf = [0_u8; 1024];
        loop {
            match stream.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    raw.extend_from_slice(&buf[..n]);
                    if raw.windows(4).any(|w| w == b"\r\n\r\n") {
                        break;
                    }
                }
            }
        }
        *request_clone.lock().unwrap() = String::from_utf8_lossy(&raw).to_string();

        let response = format!(
            "HTTP/1.1 {status_line}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let _ = stream.write_all(response.as_bytes());
        let _ = stream.flush();
    });

    LocalServer {
        url: format!("http://{addr}/session/minecraft/hasJoined"),
        request,
    }
}

async fn verify_against(
    status_line: &'static str,
    body: &'static str,
) -> (Result<GameProfile, AuthError>, String) {
    let server = spawn_local_server(status_line, body);
    let verifier = MojangSessionVerifier::new(AuthConfig::new(server.url.clone())).unwrap();
    let ip = Some(IpAddr::V4(Ipv4Addr::new(198, 51, 100, 9)));
    let result = verifier.verify("Alice", "-1234abcd", ip).await;
    let request = server.request.lock().unwrap().clone();
    (result, request)
}

#[tokio::test]
async fn mojang_verifier_parses_200_profile_and_sends_query() {
    let body = r#"{"id":"00112233445566778899aabbccddeeff","name":"Alice","properties":[{"name":"textures","value":"abc","signature":"sig"}]}"#;
    let (result, request) = verify_against("200 OK", body).await;

    let profile = result.expect("200 response must parse");
    assert_eq!(
        profile.uuid.to_string(),
        "00112233-4455-6677-8899-aabbccddeeff"
    );
    assert_eq!(profile.username, "Alice");
    assert_eq!(profile.properties.len(), 1);
    assert_eq!(profile.properties[0].name, "textures");
    assert_eq!(profile.properties[0].value, "abc");
    assert_eq!(profile.properties[0].signature.as_deref(), Some("sig"));

    let first_line = request.lines().next().unwrap_or_default();
    assert!(first_line.starts_with("GET /session/minecraft/hasJoined?"), "{first_line}");
    assert!(first_line.contains("username=Alice"), "{first_line}");
    assert!(first_line.contains("serverId="), "{first_line}");
    assert!(
        first_line.contains("serverId=-1234abcd") || first_line.contains("serverId=%2D1234abcd"),
        "{first_line}"
    );
    assert!(first_line.contains("ip=198.51.100.9"), "{first_line}");
}

#[tokio::test]
async fn mojang_verifier_handles_missing_signature_and_no_ip() {
    let body = r#"{"id":"00112233-4455-6677-8899-aabbccddeeff","name":"Bob","properties":[{"name":"textures","value":"v"}]}"#;
    let server = spawn_local_server("200 OK", body);
    let verifier = MojangSessionVerifier::new(AuthConfig::new(server.url.clone())).unwrap();
    let profile = verifier.verify("Bob", "abcd", None).await.unwrap();
    assert_eq!(profile.uuid.to_string(), "00112233-4455-6677-8899-aabbccddeeff");
    assert_eq!(profile.properties[0].signature, None);
    let request = server.request.lock().unwrap().clone();
    let first_line = request.lines().next().unwrap_or_default();
    assert!(first_line.contains("username=Bob"), "{first_line}");
    assert!(!first_line.contains("ip="), "{first_line}");
}

#[tokio::test]
async fn mojang_verifier_maps_204_to_session_not_confirmed() {
    let (result, _) = verify_against("204 No Content", "").await;
    match result {
        Err(AuthError::SessionNotConfirmed(name)) => assert_eq!(name, "Alice"),
        other => panic!("expected SessionNotConfirmed, got {other:?}"),
    }
}

#[tokio::test]
async fn mojang_verifier_maps_non_2xx_to_status_error() {
    let (result, _) = verify_against("500 Internal Server Error", "boom").await;
    match result {
        Err(AuthError::SessionServerStatus(status)) => {
            assert_eq!(status, reqwest::StatusCode::INTERNAL_SERVER_ERROR);
        }
        other => panic!("expected SessionServerStatus, got {other:?}"),
    }
}

#[tokio::test]
async fn mojang_verifier_maps_invalid_json_to_parse_error() {
    let (result, _) = verify_against("200 OK", "not json").await;
    assert!(matches!(result, Err(AuthError::Parse(_))), "got {result:?}");
}
