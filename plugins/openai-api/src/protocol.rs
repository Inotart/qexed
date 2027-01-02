//! 统一请求/响应契约与 `async-openai 0.43.0` 真实类型构造。
//!
//! 三种协议均直接对应 `async-openai 0.43.0` 已实现的端点：
//! - `chat`        → `Client::chat().create()` → `POST /chat/completions`
//! - `responses`   → `Client::responses().create()` → `POST /responses`
//! - `decisions`   → `Client::decisions().create()` → `POST /decisions`
//!
//! 请求体中的业务字段（如 `messages` / `input` / `questions` / `response_format` / `text`）
//! 直接反序列化为库内请求结构体字段，不虚构库不存在的 API。

use async_openai::types::chat::{CreateChatCompletionRequest, CreateChatCompletionResponse};
use async_openai::types::decisions::{DecisionRequest, DecisionResponse};
use async_openai::types::responses::{
    CreateResponse, OutputItem, OutputMessageContent, Response,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

/// 支持的三种协议（与 `async-openai 0.43.0` 端点一一对应）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Protocol {
    Chat,
    Responses,
    Decisions,
}

impl Protocol {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Chat => "chat",
            Self::Responses => "responses",
            Self::Decisions => "decisions",
        }
    }

    /// 库实际发送的 HTTP 路径（用于诊断与文档，非手工 HTTP 调用）。
    pub const fn endpoint(self) -> &'static str {
        match self {
            Self::Chat => "/chat/completions",
            Self::Responses => "/responses",
            Self::Decisions => "/decisions",
        }
    }
}

/// 异步请求生命周期状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Queued,
    Pending,
    Completed,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorFrame {
    pub code: String,
    pub message: String,
}

impl ErrorFrame {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }
}

/// 统一响应帧：始终包含 `protocol`、`request_id`、`status`、`result`、`error`。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResponseFrame {
    pub protocol: Option<Protocol>,
    pub request_id: String,
    pub status: Status,
    pub result: Option<Value>,
    pub error: Option<ErrorFrame>,
}

impl ResponseFrame {
    pub fn queued(protocol: Protocol, request_id: impl Into<String>) -> Self {
        Self {
            protocol: Some(protocol),
            request_id: request_id.into(),
            status: Status::Queued,
            result: None,
            error: None,
        }
    }

    pub fn pending(protocol: Option<Protocol>, request_id: impl Into<String>) -> Self {
        Self {
            protocol,
            request_id: request_id.into(),
            status: Status::Pending,
            result: None,
            error: None,
        }
    }

    pub fn completed(protocol: Protocol, request_id: impl Into<String>, result: Value) -> Self {
        Self {
            protocol: Some(protocol),
            request_id: request_id.into(),
            status: Status::Completed,
            result: Some(result),
            error: None,
        }
    }

    pub fn failed(
        protocol: Option<Protocol>,
        request_id: impl Into<String>,
        code: &str,
        message: impl Into<String>,
    ) -> Self {
        Self {
            protocol,
            request_id: request_id.into(),
            status: Status::Error,
            result: None,
            error: Some(ErrorFrame::new(code, message)),
        }
    }

    pub fn to_vec(&self) -> Vec<u8> {
        serde_json::to_vec(self).unwrap_or_else(|_| b"{}".to_vec())
    }
}

/// `openai_request` 的入参：业务字段由 `body` 扁平收集，直接交给库类型反序列化。
#[derive(Debug, Clone, Deserialize)]
pub struct RequestSpec {
    pub protocol: Protocol,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub timeout_secs: Option<u64>,
    #[serde(default, flatten)]
    pub body: Map<String, Value>,
}

impl RequestSpec {
    fn request_body(&self, default_model: &str) -> Map<String, Value> {
        let mut body = self.body.clone();
        let model = self
            .model
            .clone()
            .filter(|m| !m.trim().is_empty())
            .unwrap_or_else(|| default_model.to_string());
        body.insert("model".to_string(), Value::String(model));
        body
    }

    /// 构造 `CreateChatCompletionRequest`（对应 `/chat/completions`）。
    pub fn chat_request(&self, default_model: &str) -> Result<CreateChatCompletionRequest, String> {
        serde_json::from_value(Value::Object(self.request_body(default_model)))
            .map_err(|err| format!("[openai-api] invalid chat request body: {err}"))
    }

    /// 构造 `CreateResponse`（对应 `/responses`）。
    pub fn responses_request(&self, default_model: &str) -> Result<CreateResponse, String> {
        serde_json::from_value(Value::Object(self.request_body(default_model)))
            .map_err(|err| format!("[openai-api] invalid responses request body: {err}"))
    }

    /// 构造 `DecisionRequest`（对应 `/decisions`）。
    pub fn decisions_request(&self, default_model: &str) -> Result<DecisionRequest, String> {
        serde_json::from_value(Value::Object(self.request_body(default_model)))
            .map_err(|err| format!("[openai-api] invalid decisions request body: {err}"))
    }
}

/// 从 Chat Completions 响应中提取首个候选文本。
pub fn chat_result(resp: &CreateChatCompletionResponse) -> Value {
    let text = resp
        .choices
        .first()
        .and_then(|choice| choice.message.content.clone())
        .unwrap_or_default();
    json!({ "text": text, "raw": resp })
}

/// 从 Responses API 响应中提取所有 `output_text` 内容并拼接。
pub fn responses_result(resp: &Response) -> Value {
    let mut parts = Vec::new();
    for item in &resp.output {
        if let OutputItem::Message(message) = item {
            for content in &message.content {
                if let OutputMessageContent::OutputText(text) = content {
                    parts.push(text.text.as_str());
                }
            }
        }
    }
    json!({ "text": parts.join(""), "raw": resp })
}

/// Decisions API 返回有序 `answers`（predicate/choice/score/refusal），直接序列化为 JSON。
pub fn decisions_result(resp: &DecisionResponse) -> Value {
    json!({ "answers": resp.answers, "raw": resp })
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_openai::types::chat::{ResponseFormat, ResponseFormatJsonSchema};

    #[test]
    fn chat_request_body_matches_async_openai_types() {
        let spec: RequestSpec = serde_json::from_value(json!({
            "protocol": "chat",
            "messages": [
                {"role": "system", "content": "be concise"},
                {"role": "user", "content": "hello"}
            ],
            "response_format": {
                "type": "json_schema",
                "json_schema": {
                    "name": "translation",
                    "schema": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"], "additionalProperties": false},
                    "strict": true
                }
            }
        }))
        .unwrap();
        let req = spec.chat_request("fallback-model").unwrap();
        assert_eq!(req.model, "fallback-model");
        assert_eq!(req.messages.len(), 2);
        assert_eq!(
            req.response_format,
            Some(ResponseFormat::JsonSchema {
                json_schema: ResponseFormatJsonSchema {
                    description: None,
                    name: "translation".to_string(),
                    schema: json!({
                        "type": "object",
                        "properties": {"text": {"type": "string"}},
                        "required": ["text"],
                        "additionalProperties": false
                    }),
                    strict: Some(true),
                }
            })
        );
        assert_eq!(spec.chat_request("fallback-model"), Ok(req.clone()));
        let serialized = serde_json::to_value(&req).unwrap();
        assert_eq!(serialized["model"], "fallback-model");
        assert_eq!(serialized["messages"][1]["content"], "hello");
        let override_spec: RequestSpec = serde_json::from_value(json!({
            "protocol": "chat",
            "model": "override-model",
            "messages": [{"role": "user", "content": "hi"}]
        }))
        .unwrap();
        assert_eq!(override_spec.chat_request("fallback-model").unwrap().model, "override-model");
        assert_eq!(Protocol::Chat.endpoint(), "/chat/completions");
    }

    #[test]
    fn responses_request_body_matches_async_openai_types() {
        let spec: RequestSpec = serde_json::from_value(json!({
            "protocol": "responses",
            "model": "gpt-6-astra",
            "input": "translate hello",
            "instructions": "output JSON only",
            "text": {"format": {"type": "json_object"}}
        }))
        .unwrap();
        let req = spec.responses_request("fallback-model").unwrap();
        assert_eq!(req.model.as_deref(), Some("gpt-6-astra"));
        assert_eq!(req.input, async_openai::types::responses::InputParam::Text("translate hello".into()));
        assert_eq!(req.instructions.as_deref(), Some("output JSON only"));
        assert_eq!(Protocol::Responses.endpoint(), "/responses");
    }

    #[test]
    fn decisions_request_body_matches_async_openai_types() {
        let spec: RequestSpec = serde_json::from_value(json!({
            "protocol": "decisions",
            "model": "gpt-6-luna",
            "input": "玩家请求传送到出生点",
            "questions": [
                {"type": "predicate", "name": "is_safe", "instructions": "这是安全的管理请求吗？"},
                {"type": "choice", "name": "intent", "instructions": "分类意图", "choices": [{"value": "teleport"}, {"value": "chat"}]}
            ]
        }))
        .unwrap();
        let req = spec.decisions_request("fallback-model").unwrap();
        assert_eq!(req.model, "gpt-6-luna");
        assert_eq!(req.questions.len(), 2);
        assert_eq!(req.input, async_openai::types::decisions::DecisionInput::Text("玩家请求传送到出生点".into()));
        assert_eq!(Protocol::Decisions.endpoint(), "/decisions");
    }

    #[test]
    fn response_frame_always_contains_contract_fields() {
        let frame = ResponseFrame::queued(Protocol::Chat, "req-1");
        let value = serde_json::to_value(&frame).unwrap();
        for key in ["protocol", "request_id", "status", "result", "error"] {
            assert!(value.get(key).is_some(), "missing key {key}");
        }
        assert_eq!(value["status"], "queued");
    }
}
