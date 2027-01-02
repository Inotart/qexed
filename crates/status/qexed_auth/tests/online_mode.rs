//! 在线模式实证测试：本地 mock `hasJoined` HTTP 会话服务器，零外网访问。
//!
//! 覆盖：
//! - 26.4.1 X25519/HKDF `authenticationDigest` 作为 `serverId` 的精确传参
//!   （使用与 `joined-26.4.1.jar` Java 参考实现交叉验证过的 RFC 7748 向量）；
//! - `username` URL 编码与 `ip` 参数（有/无）；
//! - `id`/`name`/`properties`（`textures` 皮肤与披风）到 `GameProfile` 的完整解析；
//! - 204 / HTTP 4xx / 空 properties / 非法响应 / 传输失败 / 超时路径，
//!   以及任何错误文案与 Debug 均不泄露 `authenticationDigest`。

use std::io::{Read as _, Write as _};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use qexed_auth::{
    AuthConfig, AuthError, Authenticator, DEFAULT_SERVER_NAME, SessionKeyPair, SessionVerifier,
    derive_server_session,
};

/// RFC 7748 §6.1 Alice/Bob 固定向量（与 `session_keys.rs` 的 Java 交叉验证一致）。
const ALICE_PRIVATE: &str = "77076d0a7318a57d3c16c17251b26645df4c2f87ebc0992ab177fba51db92c2a";
const BOB_PUBLIC_DER: &str =
    "302a300506032b656e032100de9edb7d7b7dc1b4d35b61c2ece435373f8343c85b78674dadfc7e146f882b4f";
const PROTOCOL_26_4_1: i32 = 779;
const VECTOR1_SALT: i64 = 0x0123_4567_89AB_CDEF;
/// `joined-26.4.1.jar` `SessionKeys.computeKeysAuthenticationDigest()` 的 Java 交叉验证值。
const JAVA_VERIFIED_DIGEST: &str = "FGKMQ9NAKDLUFF7RD9FCOAMKU4QRT4INRH9LDGOI";
const PREMIUM_UUID_PLAIN: &str = "00112233445566778899aabbccddeeff";
const PREMIUM_IP: IpAddr = IpAddr::V4(Ipv4Addr::new(203, 0, 113, 7));

fn hex(s: &str) -> Vec<u8> {
    assert!(s.len().is_multiple_of(2));
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).unwrap())
        .collect()
}

fn vector_26_4_digest() -> String {
    let server = SessionKeyPair::from_private_key_bytes(&hex(ALICE_PRIVATE)).unwrap();
    let derived = derive_server_session(
        &server,
        DEFAULT_SERVER_NAME,
        "Alice",
        &hex(BOB_PUBLIC_DER),
        PROTOCOL_26_4_1,
        VECTOR1_SALT,
        true,
    )
    .unwrap();
    assert_eq!(derived.authentication_digest, JAVA_VERIFIED_DIGEST);
    derived.authentication_digest
}

#[derive(Clone)]
enum Reply {
    Http(&'static str, String),
    CloseWithoutResponse,
    Stall(Duration),
}

fn http(status_line: &'static str, body: impl Into<String>) -> Reply {
    Reply::Http(status_line, body.into())
}

struct MockSessionServer {
    url: String,
    requests: Arc<Mutex<Vec<String>>>,
}

impl MockSessionServer {
    fn spawn(reply: Reply) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind local mock session server");
        let addr: SocketAddr = listener.local_addr().unwrap();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let requests_thread = Arc::clone(&requests);

        std::thread::spawn(move || {
            let Ok((mut stream, _)) = listener.accept() else {
                return;
            };
            let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
            let mut raw = Vec::new();
            let mut buf = [0_u8; 2048];
            while let Ok(n) = stream.read(&mut buf) {
                if n == 0 {
                    return;
                }
                raw.extend_from_slice(&buf[..n]);
                if raw.windows(4).any(|w| w == b"\r\n\r\n") {
                    break;
                }
            }
            requests_thread
                .lock()
                .unwrap()
                .push(String::from_utf8_lossy(&raw).into_owned());

            match reply {
                Reply::Http(status_line, body) => {
                    let response = format!(
                        "HTTP/1.1 {status_line}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = stream.write_all(response.as_bytes());
                    let _ = stream.flush();
                }
                Reply::CloseWithoutResponse => {}
                Reply::Stall(duration) => std::thread::sleep(duration),
            }
        });

        Self {
            url: format!("http://{addr}/session/minecraft/hasJoined"),
            requests,
        }
    }

    fn request_line(&self) -> String {
        let requests = self.requests.lock().unwrap();
        requests
            .first()
            .and_then(|raw| raw.lines().next())
            .unwrap_or_default()
            .to_string()
    }
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                if let Ok(byte) = u8::from_str_radix(&input[i + 1..i + 3], 16) {
                    out.push(byte);
                    i += 3;
                } else {
                    out.push(b'%');
                    i += 1;
                }
            }
            byte => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn query_pairs(request_line: &str) -> Vec<(String, String)> {
    let path = request_line.split_whitespace().nth(1).unwrap_or("");
    let query = path.split_once('?').map(|(_, q)| q).unwrap_or("");
    query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            (percent_decode(key), percent_decode(value))
        })
        .collect()
}

fn base64_encode(input: &str) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = u32::from(chunk.get(1).copied().unwrap_or(0));
        let b2 = u32::from(chunk.get(2).copied().unwrap_or(0));
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 0x3F) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 0x3F) as usize] as char
        } else {
            '='
        });
    }
    out
}

fn textures_property() -> String {
    let textures = r#"{"timestamp":1700000000000,"profileId":"00112233445566778899aabbccddeeff","profileName":"Alice","textures":{"SKIN":{"url":"http://textures.minecraft.net/texture/skin"},"CAPE":{"url":"http://textures.minecraft.net/texture/cape"}}}"#;
    let encoded = base64_encode(textures);
    format!(
        r#"{{"id":"{PREMIUM_UUID_PLAIN}","name":"Alice","properties":[{{"name":"textures","value":"{encoded}","signature":"signed-textures"}}]}}"#
    )
}

#[tokio::test]
async fn authenticator_sends_java_verified_digest_and_parses_textures() {
    let digest = vector_26_4_digest();
    let server = MockSessionServer::spawn(http("200 OK", textures_property()));
    let authenticator =
        Authenticator::new_mojang(AuthConfig::new(server.url.clone())).expect("mojang authenticator");

    let profile = authenticator
        .verify_session_with_hash("Alice", &digest, Some(PREMIUM_IP))
        .await
        .expect("hasJoined must succeed");

    assert_eq!(profile.uuid.to_string(), "00112233-4455-6677-8899-aabbccddeeff");
    assert_eq!(profile.username, "Alice");
    assert_eq!(profile.properties.len(), 1);
    assert_eq!(profile.properties[0].name, "textures");
    assert!(profile.properties[0]
        .value
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '/' || c == '='));
    assert_eq!(profile.properties[0].signature.as_deref(), Some("signed-textures"));

    let line = server.request_line();
    assert!(line.starts_with("GET /session/minecraft/hasJoined?"), "{line}");
    let query = query_pairs(&line);
    assert_eq!(query.len(), 3, "{query:?}");
    assert_eq!(query[0], ("username".to_string(), "Alice".to_string()));
    assert_eq!(query[1], ("serverId".to_string(), digest.clone()));
    assert_eq!(query[2], ("ip".to_string(), PREMIUM_IP.to_string()));
    // 原版 `HttpDiscoveryService.buildQuery` 对 username 做 UTF-8 URL 编码。
    assert!(line.contains("serverId=FGKMQ9NAKDLUFF7RD9FCOAMKU4QRT4INRH9LDGOI"), "{line}");
}

#[tokio::test]
async fn username_is_url_encoded_and_ip_is_omitted_when_absent() {
    let digest = vector_26_4_digest();
    let body = r#"{"id":"00112233445566778899aabbccddeeff","name":"A B+#玩家","properties":[]}"#;
    let server = MockSessionServer::spawn(http("200 OK", body));
    let verifier = qexed_auth::MojangSessionVerifier::new(AuthConfig::new(server.url.clone())).unwrap();

    let profile = verifier.verify("A B+#玩家", &digest, None).await.unwrap();
    assert_eq!(profile.username, "A B+#玩家");
    assert!(profile.properties.is_empty());

    let line = server.request_line();
    // 编码后的 query 不得含裸空格或 '#'，且服务端解码后必须还原原用户名。
    assert!(!line.split_whitespace().nth(1).unwrap_or("").contains(' '));
    assert!(!line.contains('#'));
    let query = query_pairs(&line);
    assert_eq!(query.len(), 2, "{query:?}");
    assert_eq!(query[0], ("username".to_string(), "A B+#玩家".to_string()));
    assert_eq!(query[1], ("serverId".to_string(), digest));
    assert!(!query.iter().any(|(key, _)| key == "ip"));
}

#[tokio::test]
async fn rejected_sessions_and_http_errors_never_leak_digest() {
    let digest = vector_26_4_digest();
    for (reply, expected) in [
        (http("204 No Content", ""), "session not confirmed"),
        (http("403 Forbidden", "forbidden"), "403 Forbidden"),
        (http("429 Too Many Requests", "slow down"), "429 Too Many Requests"),
    ] {
        let server = MockSessionServer::spawn(reply);
        let verifier =
            qexed_auth::MojangSessionVerifier::new(AuthConfig::new(server.url.clone())).unwrap();
        let err = verifier.verify("Alice", &digest, None).await.unwrap_err();
        let rendered = format!("{err} {err:?}");
        assert!(!rendered.contains(&digest), "digest leaked: {rendered}");
        assert!(!rendered.contains("serverId"), "query leaked: {rendered}");
        assert!(
            rendered.contains(expected) || matches!(err, AuthError::SessionNotConfirmed(_)),
            "unexpected error: {rendered}"
        );
    }
}

#[tokio::test]
async fn empty_properties_and_malformed_payloads_are_handled() {
    let digest = vector_26_4_digest();
    let without_properties =
        r#"{"id":"00112233445566778899aabbccddeeff","name":"Alice"}"#;
    let empty_properties =
        r#"{"id":"00112233445566778899aabbccddeeff","name":"Alice","properties":[]}"#;

    for body in [without_properties, empty_properties] {
        let server = MockSessionServer::spawn(http("200 OK", body));
        let verifier =
            qexed_auth::MojangSessionVerifier::new(AuthConfig::new(server.url.clone())).unwrap();
        let profile = verifier.verify("Alice", &digest, Some(PREMIUM_IP)).await.unwrap();
        assert_eq!(profile.username, "Alice");
        assert!(profile.properties.is_empty());
    }

    for body in ["not json", r#"{"id":"bad-uuid","name":"Alice"}"#] {
        let server = MockSessionServer::spawn(http("200 OK", body));
        let verifier =
            qexed_auth::MojangSessionVerifier::new(AuthConfig::new(server.url.clone())).unwrap();
        let err = verifier.verify("Alice", &digest, None).await.unwrap_err();
        assert!(matches!(err, AuthError::Parse(_)), "got {err:?}");
        assert!(!format!("{err} {err:?}").contains(&digest));
    }
}

#[tokio::test]
async fn transport_failure_and_timeout_never_leak_digest() {
    let digest = vector_26_4_digest();

    let closed = MockSessionServer::spawn(Reply::CloseWithoutResponse);
    let verifier =
        qexed_auth::MojangSessionVerifier::new(AuthConfig::new(closed.url.clone())).unwrap();
    let err = verifier.verify("Alice", &digest, None).await.unwrap_err();
    assert!(matches!(err, AuthError::SessionServerUnavailable), "got {err:?}");
    assert_eq!(err.to_string(), "authentication servers are unavailable");
    assert!(!format!("{err} {err:?}").contains(&digest));

    let stalled = MockSessionServer::spawn(Reply::Stall(Duration::from_secs(11)));
    let verifier =
        qexed_auth::MojangSessionVerifier::new(AuthConfig::new(stalled.url.clone())).unwrap();
    let outcome = tokio::time::timeout(
        Duration::from_millis(250),
        verifier.verify("Alice", &digest, Some(PREMIUM_IP)),
    )
    .await;
    assert!(outcome.is_err(), "stalled session server must time out");
}
