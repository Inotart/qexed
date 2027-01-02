//! 本地 mock HTTP server 真实往返测试：验证三协议、异步非阻塞、并发上限、超时与错误路径。
//! 全程不访问外网，仅连接 `127.0.0.1` 临时端口。

mod common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use common::{HostHarness, MockResponse, MockServer, RecordedRequest, captured_logs};
use serde_json::{Value, json};

fn chat_ok_response(text: &str) -> String {
    json!({
        "id": "chatcmpl-mock",
        "object": "chat.completion",
        "created": 1700000000,
        "model": "gpt-4o-mini",
        "choices": [{
            "index": 0,
            "message": {"role": "assistant", "content": text},
            "finish_reason": "stop"
        }]
    })
    .to_string()
}

fn responses_ok_response(text: &str) -> String {
    json!({
        "id": "resp-mock",
        "object": "response",
        "created_at": 1700000000,
        "model": "gpt-4o-mini",
        "status": "completed",
        "output": [{
            "type": "message",
            "id": "msg-mock",
            "role": "assistant",
            "status": "completed",
            "content": [{"type": "output_text", "text": text, "annotations": []}]
        }]
    })
    .to_string()
}

fn decisions_ok_response() -> String {
    json!({
        "model": "gpt-6-luna",
        "answers": [{
            "type": "predicate",
            "name": "is_safe",
            "probability": 0.97
        }],
        "usage": {
            "input_tokens": 10,
            "input_tokens_details": {"cached_tokens": 0},
            "output_tokens": 2,
            "output_tokens_details": {"reasoning_tokens": 0},
            "total_tokens": 12
        }
    })
    .to_string()
}

fn config_for(base_url: &str, key: &str, timeout_secs: u64, max_concurrent: usize) -> String {
    format!(
        r#"{{"api_base":"{base_url}","api_key":"{key}","model":"gpt-4o-mini","timeout_secs":{timeout_secs},"max_concurrent_requests":{max_concurrent}}}"#
    )
}

#[test]
fn chat_round_trip_against_local_mock_server() {
    let secret = "sk-chat-round-trip-key";
    let server = MockServer::start(|_| MockResponse::ok(chat_ok_response("你好，世界")));
    let host = HostHarness::new();
    host.inject_config(&config_for(&server.base_url, secret, 5, 2));

    let queued = host.call_json(
        "openai_request",
        json!({
            "protocol": "chat",
            "messages": [
                {"role": "system", "content": "Translate to Chinese"},
                {"role": "user", "content": "Hello, world"}
            ],
            "response_format": {
                "type": "json_schema",
                "json_schema": {
                    "name": "translation",
                    "schema": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"], "additionalProperties": false},
                    "strict": true
                }
            }
        }),
    );
    assert_eq!(queued["status"], "queued");
    assert_eq!(queued["protocol"], "chat");
    let id = queued["request_id"].as_str().unwrap().to_string();

    let frame = host.poll_until_done(&id, Duration::from_secs(5));
    assert_eq!(frame["status"], "completed", "frame={frame}");
    assert_eq!(frame["result"]["text"], "你好，世界");
    assert_eq!(frame["result"]["raw"]["id"], "chatcmpl-mock");
    assert_eq!(frame["error"], Value::Null);
    for key in ["protocol", "request_id", "status", "result", "error"] {
        assert!(frame.get(key).is_some(), "missing frame key {key}");
    }

    let records = server.records();
    assert_eq!(records.len(), 1);
    let req: RecordedRequest = records.into_iter().next().unwrap();
    assert_eq!(req.method, "POST");
    assert_eq!(req.path, "/v1/chat/completions");
    assert_eq!(req.authorization.as_deref(), Some(format!("Bearer {secret}").as_str()));
    let sent: Value = serde_json::from_str(&req.body).unwrap();
    assert_eq!(sent["model"], "gpt-4o-mini");
    assert_eq!(sent["messages"][1]["content"], "Hello, world");
    assert_eq!(sent["response_format"]["json_schema"]["strict"], true);

    assert!(!frame.to_string().contains(secret));
    for line in captured_logs() {
        assert!(!line.contains(secret), "api_key leaked in host log");
    }

    let taken = host.call_json("openai_take", json!({"request_id": id}));
    assert_eq!(taken["status"], "completed");
    let after = host.call_json("openai_poll", json!({"request_id": taken["request_id"]}));
    assert_eq!(after["status"], "error");
    assert_eq!(after["error"]["code"], "unknown_request");

    let events = host.call_json("openai_events", json!({}));
    assert!(events["events"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["status"] == "completed" && e["result"]["text"] == "你好，世界"));
}

#[test]
fn responses_and_decisions_round_trip_against_local_mock_server() {
    let secret = "sk-multi-protocol-key";
    let server = MockServer::start(|record| match record.path.as_str() {
        "/v1/responses" => MockResponse::ok(responses_ok_response("响应文本")),
        "/v1/decisions" => MockResponse::ok(decisions_ok_response()),
        _ => MockResponse {
            status: 404,
            body: r#"{"error":{"message":"not found"}}"#.to_string(),
            delay: Duration::ZERO,
        },
    });
    let host = HostHarness::new();
    host.inject_config(&config_for(&server.base_url, secret, 5, 2));

    let responses_req = host.call_json(
        "openai_request",
        json!({
            "protocol": "responses",
            "input": "解释结构化输出",
            "instructions": "简短回答",
            "text": {"format": {"type": "json_object"}}
        }),
    );
    let responses_frame = host.poll_until_done(responses_req["request_id"].as_str().unwrap(), Duration::from_secs(5));
    assert_eq!(responses_frame["status"], "completed", "frame={responses_frame}");
    assert_eq!(responses_frame["result"]["text"], "响应文本");

    let decisions_req = host.call_json(
        "openai_request",
        json!({
            "protocol": "decisions",
            "model": "gpt-6-luna",
            "input": "玩家请求传送到出生点",
            "questions": [{
                "type": "predicate",
                "name": "is_safe",
                "instructions": "这是安全的请求吗？"
            }]
        }),
    );
    let decisions_frame = host.poll_until_done(decisions_req["request_id"].as_str().unwrap(), Duration::from_secs(5));
    assert_eq!(decisions_frame["status"], "completed", "frame={decisions_frame}");
    assert_eq!(decisions_frame["result"]["answers"][0]["type"], "predicate");
    assert_eq!(decisions_frame["result"]["answers"][0]["probability"], 0.97);

    let records = server.records();
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].path, "/v1/responses");
    assert_eq!(records[1].path, "/v1/decisions");
    let responses_body: Value = serde_json::from_str(&records[0].body).unwrap();
    assert_eq!(responses_body["input"], "解释结构化输出");
    assert_eq!(responses_body["text"]["format"]["type"], "json_object");
    let decisions_body: Value = serde_json::from_str(&records[1].body).unwrap();
    assert_eq!(decisions_body["model"], "gpt-6-luna");
    assert_eq!(decisions_body["questions"][0]["name"], "is_safe");
    assert!(!decisions_frame.to_string().contains(secret));
}

#[test]
fn submit_is_non_blocking_and_respects_concurrency_limit() {
    let secret = "sk-concurrency-key";
    let server = MockServer::start(|_| MockResponse {
        status: 200,
        body: chat_ok_response("ok"),
        delay: Duration::from_millis(150),
    });
    let host = HostHarness::new();
    host.inject_config(&config_for(&server.base_url, secret, 10, 2));

    let start = Instant::now();
    let mut ids = Vec::new();
    for i in 0..6 {
        let queued = host.call_json(
            "openai_request",
            json!({"protocol": "chat", "messages": [{"role": "user", "content": format!("m{i}")}]}),
        );
        assert_eq!(queued["status"], "queued");
        ids.push(queued["request_id"].as_str().unwrap().to_string());
    }
    let submit_elapsed = start.elapsed();
    assert!(
        submit_elapsed < Duration::from_millis(100),
        "submit blocked for {submit_elapsed:?}; expected immediate enqueue"
    );

    for id in &ids {
        let frame = host.poll_until_done(id, Duration::from_secs(10));
        assert_eq!(frame["status"], "completed", "frame={frame}");
    }
    let stats = host.call_json("openai_stats", json!({}));
    assert_eq!(stats["max_concurrent_requests"], 2);
    assert_eq!(stats["completed"], 6);
    assert_eq!(stats["in_flight"], 0);
    assert_eq!(stats["queued"], 0);
    assert!(server.max_active() <= 2, "observed {} concurrent HTTP requests", server.max_active());
    assert!(server.max_active() >= 1);
}

#[test]
fn timeout_and_http_error_paths() {
    let secret = "sk-error-path-key";
    let server = Arc::new(MockServer::start(|record| {
        if record.path.ends_with("/chat/completions") {
            MockResponse {
                status: 500,
                body: r#"{"error":{"message":"simulated upstream failure","type":"server_error"}}"#.to_string(),
                delay: Duration::ZERO,
            }
        } else {
            MockResponse {
                status: 200,
                body: responses_ok_response("unused"),
                delay: Duration::from_millis(1500),
            }
        }
    }));
    let host = HostHarness::new();
    host.inject_config(&config_for(&server.base_url, secret, 1, 2));

    let chat_req = host.call_json(
        "openai_request",
        json!({"protocol": "chat", "messages": [{"role": "user", "content": "fail"}]}),
    );
    let chat_frame = host.poll_until_done(chat_req["request_id"].as_str().unwrap(), Duration::from_secs(5));
    assert_eq!(chat_frame["status"], "error");
    assert_eq!(chat_frame["error"]["code"], "http_error");

    let slow_req = host.call_json(
        "openai_request",
        json!({"protocol": "responses", "input": "slow"}),
    );
    let slow_frame = host.poll_until_done(slow_req["request_id"].as_str().unwrap(), Duration::from_secs(5));
    assert_eq!(slow_frame["status"], "error");
    assert_eq!(slow_frame["error"]["code"], "timeout", "frame={slow_frame}");

    let stats = host.call_json("openai_stats", json!({}));
    assert_eq!(stats["errors"], 2);
    assert_eq!(stats["in_flight"], 0);
    assert!(!chat_frame.to_string().contains(secret));
    assert!(!slow_frame.to_string().contains(secret));
    drop(server);
}
