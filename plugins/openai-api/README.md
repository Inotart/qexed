# `qexed_openai_api`（可选、非内置 MIT 插件）

插件 ID：`qexed.openai.api` · 运行时：`native`（T1 `qexed_native_abi` v1 `cdylib`）· 许可：MIT

本插件封装离线已有的 `async-openai 0.43.0`（MIT），通过**专用后台 `tokio` 运行时**异步执行
`chat` / `responses` / `decisions` 三类请求，所有 `qexed_native_call` 调用只做 JSON 解析、
入队与结果查表，**不阻塞调用方、游戏 tick 或 Configuration**（插件不导出 `qexed_native_tick`）。

## 可选依赖语义（重要）

- **`qexed_code_of_conduct` 可在无本插件时独立工作**：它不依赖 `qexed.openai.api`，
  未安装或未启用本插件时其原有行为完全不变。
- **只有安装本插件并启用 AI 翻译配置后才会调用本插件**：配置注入由核心
  `PluginConfigRead` 完成，插件自身不读文件、不主动发起外网请求；在收到有效配置前，
  所有 `openai_request` 都在后台以 `not_configured` 错误结束，不发任何 HTTP。
- 本插件是**可选能力提供者**，不是内置组件，也不参与 `EventBatch` / `ActionBatch` 派发。

## 发现与服务注册

1. 将本目录放到 `plugins/openai-api/`（或按宿主插件目录约定安装），`plugin.toml` 声明
   `id = "qexed.openai.api"`、`runtime = "native"`、`entry = "qexed_openai_api"`、
   `provides = ["qexed.openai.api"]`、`capabilities.net = true`。
2. 宿主 `NativeLoader` 校验 `qexed_native_abi_version() == 1` 与
   `qexed_native_describe()` 的 ID/版本后，以插件 ID `qexed.openai.api` 注册
   `RemoteService`（把 `qexed_native_call` 映射为远程方法调用）。
3. 消费方发现方式：
   - `CoreSdk::registered_remote_services()` / `CoreSdk::remote_service("qexed.openai.api")`
     / `CoreSdk::call_remote("qexed.openai.api", "openai_request", payload)`；
   - 宿主函数表 `NativeHostApi.call_service`（`service = "qexed.openai.api"`）；
   - `qexed_dylib_host::DylibPlugin::call(method, payload)`；
   - `QEXED_PLAY_EVENT_SERVICE` / `QEXED_PLAY_EVENT_SERVICES` 是 **EventBatch 桥接**
     环境变量，要求目标服务提供 `dispatch` 方法。**本插件不提供 `dispatch`，不要把它
     设为 `QEXED_PLAY_EVENT_SERVICE`**；该变量指向的桥接插件可与本插件同时启用，
     并可在已注册服务列表中看到 `qexed.openai.api` 与桥接服务并存。
4. 核心配置事件桥：宿主在发布 `PluginConfigRead` 时调用可选导出符号
   `qexed_native_on_config_read(handle, plugin_id, name, content, error)`，
   把 `config/openai.toml` 的规范化 JSON 注入本插件；插件按 `plugin_id` 严格过滤，
   解析失败时保留原配置并安全降级。

## 配置（核心解析 TOML → 注入规范化 JSON）

`config/openai.toml` 字段（均由核心负责解析，本插件只用 `serde_json`）：

| 字段 | 默认值 | 说明 |
|---|---|---|
| `api_base` | `https://api.openai.com/v1` | API 基址，尾部 `/` 自动去除 |
| `api_key` | `""` | 仅存内存与 HTTP `Authorization` 头；为空时拒绝请求 |
| `model` | `gpt-4o-mini` | 默认模型，可被单次请求 `model` 覆盖 |
| `timeout_secs` | `30` | 单次请求超时（含排队等待），钳制到 `1..=600` |
| `max_concurrent_requests` | `4` | 并发 HTTP 上限，钳制到 `1..=64` |

示例规范化 JSON：

```json
{
  "api_base": "http://127.0.0.1:8080/v1",
  "api_key": "sk-...",
  "model": "gpt-4o-mini",
  "timeout_secs": 30,
  "max_concurrent_requests": 4
}
```

`api_key` 不出现在任何输出帧、统计帧或 `host_api.log` 日志中；`OpenAiConfig` 的 `Debug`
实现将其固定输出为 `[REDACTED]`，错误文本还会经过 `redact()` 二次脱敏。

## 三协议真实支持情况（`async-openai 0.43.0` 源码核对）

| 协议 | 库 API | 实际 HTTP 端点 | 真实依据与限制 |
|---|---|---|---|
| `chat` | `Client::chat().create(CreateChatCompletionRequest)` | `POST /chat/completions` | `async-openai-0.43.0/src/chat.rs`；支持 `messages`、`response_format.json_schema`（Structured Outputs）等 |
| `responses` | `Client::responses().create(CreateResponse)` | `POST /responses` | `src/responses/responses_.rs`；支持 `input`、`instructions`、`text.format`（`json_schema` / `json_object`） |
| `decisions` | `Client::decisions().create(DecisionRequest)` | `POST /decisions` | `src/decisions.rs` + `src/types/decisions.rs`；`0.43.0` **确实提供 Decisions API**，包含 `predicate` / `choice` / `score` 三类 `questions` 与有序 `answers`。库内文档注明「Only `gpt-6-luna` is supported」，非该模型的服务端可能拒绝此端点；如需结构化输出但不使用 Decisions，可改用 `chat` 的 `response_format.json_schema` 或 `responses` 的 `text.format.json_schema` |

请求体业务字段直接反序列化为上述库内结构体字段，**不虚构库 API**；响应提取文本/答案后，
连同完整库响应 `raw` 一起写入统一结果帧。

## ABI 契约（T1 Native ABI v1）

必需符号：`qexed_native_abi_version`、`qexed_native_describe`、`qexed_native_create`、
`qexed_native_register`、`qexed_native_enable`、`qexed_native_disable`、
`qexed_native_unload`、`qexed_native_destroy`。
可选扩展符号：`qexed_native_on_config_read`。
不导出 `qexed_native_tick`。所有带 `(out_ptr, out_cap)` 的调用遵循两段式缓冲约定，
插件侧对探测与写入做同请求缓存，避免重复入队。

### 提交请求：`qexed_native_call(handle, "openai_request", req_json, out)`

```json
{
  "protocol": "chat",
  "messages": [{"role": "system", "content": "简短回答"}, {"role": "user", "content": "你好"}],
  "model": "gpt-4o-mini",
  "timeout_secs": 10,
  "response_format": {
    "type": "json_schema",
    "json_schema": {
      "name": "answer",
      "schema": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"], "additionalProperties": false},
      "strict": true
    }
  }
}
```

`protocol` 可取 `"chat"` / `"responses"` / `"decisions"`；`model`、`timeout_secs` 为可选单次覆盖；
其余业务字段与对应库结构体字段一致（如 `responses` 用 `input` / `instructions` / `text`，
`decisions` 用 `input` / `questions`）。提交后立即返回 `queued` 帧：

```json
{
  "protocol": "chat",
  "request_id": "req-1",
  "status": "queued",
  "result": null,
  "error": null
}
```

### 统一帧格式

所有 `openai_*` 响应帧始终包含 5 个字段：`protocol`（可为 `null`）、`request_id`、`status`、
`result`、`error`。`status` ∈ `queued` | `pending` | `completed` | `error`；
`error` 形如 `{"code": "...", "message": "..."}`。

错误码：`invalid_request`、`not_configured`、`queue_full`、`shutdown`、`disabled`、
`unknown_request`、`timeout`、`http_error`。

### 获取结果

- `openai_poll`：`{"request_id": "req-1"}` → 返回当前帧（`pending` / `completed` / `error`），不删除。
- `openai_take`：`{"request_id": "req-1"}` → 返回并删除已存帧（避免结果表增长）。
- `openai_events`：`{}` → 返回 `{"events":[...]}` 并清空最近完成/错误帧（容量上限 128），
  可作为事件式获取通道；同时每个完成帧都会经 `host_api.log(LOG_LEVEL_INFO, "[openai-api] ...")`
  输出脱敏 JSON 行，宿主可捕获该日志作为 `openai_result` 事件源。
- `openai_stats` / `health`：返回 `config_loaded`、`configured`、`max_concurrent_requests`、
  `in_flight`、`queued`、`completed`、`errors`（不含密钥）。
- `ping`：`"pong"`。

结果帧示例：

```json
{
  "protocol": "chat",
  "request_id": "req-1",
  "status": "completed",
  "result": {"text": "你好，世界", "raw": {"id": "chatcmpl-...", "choices": []}},
  "error": null
}
```

## 构建与验证（独立 workspace）

```powershell
cd plugins/openai-api
cargo build --offline
cargo test --offline
cargo clippy --all-targets --offline -- -D warnings
```

离线缓存核对：`async-openai 0.43.0`、`async-openai-macros 0.3.0` 与 `_api` 依赖链
（含 `reqwest 0.13.5`、`derive_builder 0.20.2`、`secrecy 0.10.3`、`tokio 1.55.1` 等，
共 211 个包）全部在 `C:\Users\12198\.cargo\registry\cache` 中可用，无缺失依赖。

测试共 18 项：配置 JSON 解析/缺省/脱敏、核心事件过滤、三协议请求体对照 `async-openai` 类型、
统一帧契约、ABI 导出与安全降级、API key 脱敏，以及本地 `127.0.0.1` mock HTTP server 的
真实 `chat` / `responses` / `decisions` 往返、异步非阻塞与并发上限、超时与 HTTP 错误路径。
全程无 `println` 系宏（由 `clippy.toml` 的 `disallowed-macros` 强制）。

## 待主会话验证

- 将 `plugins/openai-api` 接入主会话的插件发现/加载流程，确认 `PluginConfigRead` 事件桥
  在实际宿主中把 `config/openai.toml` 注入 `qexed.openai.api`；
- 由 `qexed_code_of_conduct` 在启用 AI 翻译配置后按上述 ABI 契约完成真实联调；
- 在真实服务端（非 mock）验证目标端点与模型的可用性，特别是 Decisions 端点对 `gpt-6-luna` 的要求。
