//! 真实加载 cdylib 验证 T1 Native ABI v1 契约、安全降级与密钥脱敏（不访问网络）。

mod common;

use common::{HostHarness, PLUGIN_ID, captured_logs};
use qexed_native_abi::NATIVE_ABI_VERSION;
use serde_json::json;

#[test]
fn abi_contract_and_ping_health() {
    let host = HostHarness::new();
    assert_eq!(host.call("ping", b""), b"pong");
    let health = host.call_json("health", json!({}));
    assert_eq!(health["config_loaded"], false);
    assert_eq!(health["configured"], false);
    assert_eq!(health["max_concurrent_requests"], 4);
    assert_eq!(NATIVE_ABI_VERSION, 1);
    assert_eq!(PLUGIN_ID, "qexed.openai.api");
}

#[test]
fn safe_degradation_without_core_config_event() {
    let host = HostHarness::new();
    let queued = host.call_json(
        "openai_request",
        json!({"protocol": "chat", "messages": [{"role": "user", "content": "hello"}]}),
    );
    // 提交本身异步入队，不阻塞；后台发现未配置即给出 not_configured 错误，不发 HTTP。
    assert_eq!(queued["status"], "queued");
    let request_id = queued["request_id"].as_str().unwrap().to_string();
    let frame = host.poll_until_done(&request_id, std::time::Duration::from_secs(3));
    assert_eq!(frame["status"], "error");
    assert_eq!(frame["error"]["code"], "not_configured");
    assert_eq!(frame["result"], json!(null));
    for key in ["protocol", "request_id", "status", "result", "error"] {
        assert!(frame.get(key).is_some(), "missing frame key {key}");
    }
}

#[test]
fn invalid_protocol_and_invalid_json_return_structured_error() {
    let host = HostHarness::new();
    let bad_json = host.call_json("openai_request", json!({"protocol": "unknown"}));
    assert_eq!(bad_json["status"], "error");
    assert_eq!(bad_json["error"]["code"], "invalid_request");
    assert_eq!(bad_json["request_id"], "req-invalid");

    let bad_body = host.call_json(
        "openai_request",
        json!({"protocol": "chat", "messages": "not-an-array"}),
    );
    assert_eq!(bad_body["status"], "queued");
    let frame = host.poll_until_done(
        bad_body["request_id"].as_str().unwrap(),
        std::time::Duration::from_secs(3),
    );
    assert_eq!(frame["status"], "error");
    assert_eq!(frame["error"]["code"], "not_configured");

    let unknown = host.call_json("openai_poll", json!({"request_id": "req-does-not-exist"}));
    assert_eq!(unknown["status"], "error");
    assert_eq!(unknown["error"]["code"], "unknown_request");
}

#[test]
fn api_key_never_appears_in_output_or_logs() {
    let secret = "sk-NEVER-LOG-THIS-9f8e7d";
    let host = HostHarness::new();
    // 指向不可达本地端口，触发 HTTP 错误路径以测试错误文本脱敏。
    host.inject_config(&format!(
        r#"{{"api_base":"http://127.0.0.1:1/v1","api_key":"{secret}","model":"gpt-4o-mini","timeout_secs":2,"max_concurrent_requests":1}}"#
    ));
    let queued = host.call_json(
        "openai_request",
        json!({"protocol": "chat", "messages": [{"role": "user", "content": "hi"}]}),
    );
    let frame = host.poll_until_done(
        queued["request_id"].as_str().unwrap(),
        std::time::Duration::from_secs(5),
    );
    assert_eq!(frame["status"], "error");
    assert!(!frame.to_string().contains(secret));
    assert!(!host.call("openai_stats", b"").windows(secret.len()).any(|w| w == secret.as_bytes()));
    for line in captured_logs() {
        assert!(!line.contains(secret), "api_key leaked in host log: {line}");
    }
}
