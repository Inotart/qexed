//! 外部进程插件（`runtime = "process"`）：通用区块源协议客户端与加载器。
//!
//! 宿主（MIT）不包含任何具体世界生成实现或第三方源码；任何语言/许可证的独立进程
//! 只要在插件目录放置 `plugin.toml` 与可执行文件，实现下面的帧协议即可作为区块源
//! 插件被自动发现、启用、禁用与回退，无需修改 `qexed` 本体代码。
//!
//! 清单示例：
//!
//! ```toml
//! id = "acme.worldgen"
//! version = "0.1.0"
//! api = "0.1"
//! runtime = "process"
//! entry = "acme-worldgen"          # 相对插件目录；也允许绝对路径
//!
//! [dependencies]
//! "qexed.world.vanilla" = "^0.1"
//!
//! [provides]
//! services = ["qexed.chunk_source"]
//! ```
//!
//! 协议 v1（整数均为 little-endian）：
//! - 帧 = `u32 body_len` + body（`body_len` 不含这 4 字节，上限 [`MAX_FRAME_BYTES`]）
//! - 请求 body = `u8 version` + `u32 seq` + `u8 op` + 请求负载
//! - 响应 body = `u8 version` + `u32 seq` + `u8 status` + 响应负载
//! - op：`1` Ping（空负载），`2` GenerateChunk（`i64 seed` + `u16 dim_len` +
//!   UTF-8 维度 + `i32 chunk_x` + `i32 chunk_z`，成功负载为 26.4.1 命名 NBT 字节），
//!   `3` Shutdown（空负载）
//! - 可选扩展 op（协议版本仍为 `1`，旧插件对未知 op 返回 `status = 1` 即视为不支持）：
//!   `4` Describe（空负载；成功负载 `u16 count + (u16 len + UTF-8 method)*`）、
//!   `5` Call（`u16 method_len + UTF-8 method + payload`；成功负载为原始响应字节）、
//!   `6` Notify（`u16 event_len + UTF-8 event + payload`；成功负载为空）
//! - 主动推送帧（plugin → host，连续时间任意时刻，与响应帧同构）：`version = 1` +
//!   `seq = 0` + `status = 255` + `u16 event_len` + UTF-8 事件名 + 负载；宿主在等待
//!   响应期间收到推送帧时先回调事件处理器（`ProcessChunkSource::set_event_handler`，
//!   `ProcessChunkPlugin` 会转发到内核冷事件总线 [`ProcessPluginEvent`]）再继续等待。
//! - status：`0` 成功，`1` 失败（负载为 UTF-8 错误信息），`255` 主动推送
//! - 单次请求受超时约束（默认 [`DEFAULT_TIMEOUT_MS`]，可用
//!   `ProcessChunkSource::with_timeout` 或环境变量 `QEXED_PROCESS_TIMEOUT_MS` 覆盖）；
//!   超时/异常退出后杀掉子进程并在下次调用时自动重启（方法列表缓存失效）
//! - stdin/stdout 只承载协议帧，日志/错误写 stderr；单连接串行处理并回显 `seq`
//!
//! 种子在每个 GenerateChunk 请求中携带；维度默认来自宿主环境变量
//! `QEXED_WORLD_SEED`（默认 `12345`）与 `QEXED_WORLD_DIMENSION`（默认
//! `minecraft:overworld`），`ChunkSource::generate_chunk_in` 会按请求维度覆盖后者。

use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard, RwLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use qexed_kernel::{
    ChunkSource, EngineMode, KernelError, Plugin, PluginContext, PluginManifest, PluginRuntime,
};
use qexed_sdk_core::{CoreSdk, RemoteService};

use crate::loader::{Discovery, LoadFailure, PluginCandidate, PluginLoader};

/// 进程区块源协议版本。
pub const PROTOCOL_VERSION: u8 = 1;
/// 单帧最大字节数。
pub const MAX_FRAME_BYTES: usize = 64 * 1024 * 1024;

/// Ping 操作码。
pub const OP_PING: u8 = 1;
/// GenerateChunk 操作码。
pub const OP_GENERATE: u8 = 2;
/// Shutdown 操作码。
pub const OP_SHUTDOWN: u8 = 3;
/// 可选扩展：能力/方法列表协商操作码。
pub const OP_DESCRIBE: u8 = 4;
/// 可选扩展：通用方法调用操作码。
pub const OP_CALL: u8 = 5;
/// 可选扩展：宿主 → 插件通知操作码。
pub const OP_NOTIFY: u8 = 6;

/// 成功状态码。
pub const STATUS_OK: u8 = 0;
/// 失败状态码。
pub const STATUS_ERROR: u8 = 1;
/// 主动推送事件帧的状态码（plugin → host 帧，仅出现在响应帧之外）。
pub const STATUS_PUSH: u8 = 255;

/// 单次进程请求默认超时（毫秒），可用 [`ProcessChunkSource::with_timeout`] 覆盖。
pub const DEFAULT_TIMEOUT_MS: u64 = 30_000;
/// 进程请求超时环境变量（毫秒）；缺失、非法或 0 时使用 [`DEFAULT_TIMEOUT_MS`]。
pub const ENV_PROCESS_TIMEOUT: &str = "QEXED_PROCESS_TIMEOUT_MS";

/// 默认世界种子。
pub const DEFAULT_SEED: i64 = 12345;
/// 默认维度。
pub const DEFAULT_DIMENSION: &'static str = "minecraft:overworld";
/// 世界种子环境变量。
pub const ENV_SEED: &str = "QEXED_WORLD_SEED";
/// 维度环境变量。
pub const ENV_DIMENSION: &str = "QEXED_WORLD_DIMENSION";

/// 外部进程区块源配置。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessChunkConfig {
    /// 可执行文件路径（已解析为实际存在的文件）。
    pub binary: PathBuf,
    /// 传给外部进程的世界种子。
    pub seed: i64,
    /// 传给外部进程的维度 id。
    pub dimension: String,
}

impl ProcessChunkConfig {
    /// 从宿主环境变量读取种子与维度（`QEXED_WORLD_SEED` / `QEXED_WORLD_DIMENSION`）。
    #[must_use]
    pub fn from_env(binary: impl Into<PathBuf>) -> Self {
        let seed = std::env::var(ENV_SEED)
            .ok()
            .and_then(|value| value.trim().parse::<i64>().ok())
            .unwrap_or(DEFAULT_SEED);
        let dimension = std::env::var(ENV_DIMENSION)
            .ok()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| DEFAULT_DIMENSION.to_string());
        Self {
            binary: binary.into(),
            seed,
            dimension,
        }
    }
}

/// 协议响应。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessResponse {
    /// 对应的请求序号。
    pub seq: u32,
    /// 状态码（[`STATUS_OK`] 或 [`STATUS_ERROR`]）。
    pub status: u8,
    /// 响应负载。
    pub body: Vec<u8>,
}

impl ProcessResponse {
    /// 是否成功。
    #[must_use]
    pub const fn is_ok(&self) -> bool {
        self.status == STATUS_OK
    }
}

fn push_u16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn push_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn push_i32(out: &mut Vec<u8>, value: i32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn push_i64(out: &mut Vec<u8>, value: i64) {
    out.extend_from_slice(&value.to_le_bytes());
}

/// 编码 Ping 请求 body（不含帧长度前缀）。
#[must_use]
pub fn encode_ping_request(seq: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(6);
    out.push(PROTOCOL_VERSION);
    push_u32(&mut out, seq);
    out.push(OP_PING);
    out
}

/// 编码 GenerateChunk 请求 body（不含帧长度前缀）。
#[must_use]
pub fn encode_generate_request(
    seq: u32,
    seed: i64,
    dimension: &str,
    chunk_x: i32,
    chunk_z: i32,
) -> Vec<u8> {
    let bytes = dimension.as_bytes();
    let len = u16::try_from(bytes.len()).unwrap_or(u16::MAX);
    let mut out = Vec::with_capacity(6 + 8 + 2 + bytes.len() + 8);
    out.push(PROTOCOL_VERSION);
    push_u32(&mut out, seq);
    out.push(OP_GENERATE);
    push_i64(&mut out, seed);
    push_u16(&mut out, len);
    out.extend_from_slice(&bytes[..usize::from(len)]);
    push_i32(&mut out, chunk_x);
    push_i32(&mut out, chunk_z);
    out
}

/// 编码 Shutdown 请求 body（不含帧长度前缀）。
#[must_use]
pub fn encode_shutdown_request(seq: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(6);
    out.push(PROTOCOL_VERSION);
    push_u32(&mut out, seq);
    out.push(OP_SHUTDOWN);
    out
}

/// 编码 Describe 请求 body（不含帧长度前缀）。
#[must_use]
pub fn encode_describe_request(seq: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(6);
    out.push(PROTOCOL_VERSION);
    push_u32(&mut out, seq);
    out.push(OP_DESCRIBE);
    out
}

fn push_named_bytes(out: &mut Vec<u8>, name: &str, payload: &[u8]) {
    let bytes = name.as_bytes();
    let len = u16::try_from(bytes.len()).unwrap_or(u16::MAX);
    push_u16(out, len);
    out.extend_from_slice(&bytes[..usize::from(len)]);
    out.extend_from_slice(payload);
}

/// 编码 Call 请求 body（不含帧长度前缀）：`method` 为 UTF-8 方法名 + 原始负载。
#[must_use]
pub fn encode_call_request(seq: u32, method: &str, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(6 + 2 + method.len() + payload.len());
    out.push(PROTOCOL_VERSION);
    push_u32(&mut out, seq);
    out.push(OP_CALL);
    push_named_bytes(&mut out, method, payload);
    out
}

/// 编码 Notify 请求 body（不含帧长度前缀）：`event` 为 UTF-8 通知名 + 原始负载。
#[must_use]
pub fn encode_notify_request(seq: u32, event: &str, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(6 + 2 + event.len() + payload.len());
    out.push(PROTOCOL_VERSION);
    push_u32(&mut out, seq);
    out.push(OP_NOTIFY);
    push_named_bytes(&mut out, event, payload);
    out
}

/// 编码响应 body（不含帧长度前缀），供外部进程插件/测试使用。
#[must_use]
pub fn encode_process_response(seq: u32, status: u8, body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(6 + body.len());
    out.push(PROTOCOL_VERSION);
    push_u32(&mut out, seq);
    out.push(status);
    out.extend_from_slice(body);
    out
}

/// 解码 Describe 响应负载为方法名列表。
pub fn decode_method_list(payload: &[u8]) -> Result<Vec<String>, String> {
    if payload.len() < 2 {
        return Err("describe payload too short".to_string());
    }
    let count = usize::from(u16::from_le_bytes([payload[0], payload[1]]));
    let mut cursor = 2;
    let mut methods = Vec::with_capacity(count);
    for _ in 0..count {
        if payload.len() < cursor + 2 {
            return Err("describe method length truncated".to_string());
        }
        let len = usize::from(u16::from_le_bytes([
            payload[cursor],
            payload[cursor + 1],
        ]));
        cursor += 2;
        if payload.len() < cursor + len {
            return Err("describe method name truncated".to_string());
        }
        let name = std::str::from_utf8(&payload[cursor..cursor + len])
            .map_err(|err| format!("describe method is not utf-8: {err}"))?;
        methods.push(name.to_string());
        cursor += len;
    }
    if cursor != payload.len() {
        return Err("describe payload has trailing bytes".to_string());
    }
    Ok(methods)
}

/// 解码响应 body（不含帧长度前缀）。
pub fn decode_process_response(payload: &[u8]) -> Result<ProcessResponse, String> {
    if payload.len() < 6 {
        return Err(format!("response frame too short: {} bytes", payload.len()));
    }
    let version = payload[0];
    if version != PROTOCOL_VERSION {
        return Err(format!(
            "unsupported protocol version {version} (expected {PROTOCOL_VERSION})"
        ));
    }
    let seq = u32::from_le_bytes([payload[1], payload[2], payload[3], payload[4]]);
    let status = payload[5];
    Ok(ProcessResponse {
        seq,
        status,
        body: payload[6..].to_vec(),
    })
}

/// 编码一条插件 → 宿主的主动推送事件帧 body（不含帧长度前缀）。
///
/// 帧格式与响应帧同构，`seq = 0`、`status = STATUS_PUSH`，负载为
/// `u16 event_len + UTF-8 event + payload`。宿主在等待响应期间收到推送帧时先
/// 回调事件处理器再继续等待目标 `seq` 的响应；旧插件从不发送该状态码，保持兼容。
#[must_use]
pub fn encode_push_event(event: &str, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(6 + 2 + event.len() + payload.len());
    out.push(PROTOCOL_VERSION);
    push_u32(&mut out, 0);
    out.push(STATUS_PUSH);
    push_named_bytes(&mut out, event, payload);
    out
}

/// 解码推送事件帧为 `(event, payload)`；校验版本与 `STATUS_PUSH` 状态码。
pub fn decode_push_event(frame: &[u8]) -> Result<(String, Vec<u8>), String> {
    if frame.len() < 8 {
        return Err(format!("push frame too short: {} bytes", frame.len()));
    }
    if frame[0] != PROTOCOL_VERSION {
        return Err(format!(
            "unsupported protocol version {} (expected {PROTOCOL_VERSION})",
            frame[0]
        ));
    }
    if frame[5] != STATUS_PUSH {
        return Err(format!("push frame status {} is not {STATUS_PUSH}", frame[5]));
    }
    let body = &frame[6..];
    let len = usize::from(u16::from_le_bytes([body[0], body[1]]));
    if body.len() < 2 + len {
        return Err("push frame event name truncated".to_string());
    }
    let event = std::str::from_utf8(&body[2..2 + len])
        .map_err(|err| format!("push event is not utf-8: {err}"))?
        .to_string();
    Ok((event, body[2 + len..].to_vec()))
}

/// 进程插件主动推送到宿主的事件（经 `CoreSdk` 内核事件总线广播）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessPluginEvent {
    /// 来源进程插件的插件 id。
    pub plugin: String,
    /// 事件名（UTF-8）。
    pub event: String,
    /// 事件负载（双方约定）。
    pub payload: Vec<u8>,
}

impl qexed_kernel::Event for ProcessPluginEvent {}

/// 写入一个长度前缀帧并刷新。
pub fn write_process_frame<W: Write>(writer: &mut W, payload: &[u8]) -> io::Result<()> {
    let len = u32::try_from(payload.len())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "frame too large"))?;
    writer.write_all(&len.to_le_bytes())?;
    writer.write_all(payload)?;
    writer.flush()
}

/// 读取一个长度前缀帧；流在帧边界正常结束时返回 `None`。
pub fn read_process_frame<R: Read>(reader: &mut R) -> io::Result<Option<Vec<u8>>> {
    let mut len_bytes = [0u8; 4];
    match reader.read_exact(&mut len_bytes) {
        Ok(()) => {}
        Err(err) if err.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(err) => return Err(err),
    }
    let len = u32::from_le_bytes(len_bytes) as usize;
    if len > MAX_FRAME_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("frame length {len} exceeds limit {MAX_FRAME_BYTES}"),
        ));
    }
    let mut payload = vec![0u8; len];
    reader.read_exact(&mut payload)?;
    Ok(Some(payload))
}

struct ProcessHandle {
    child: Child,
    stdin: BufWriter<ChildStdin>,
    frames: Receiver<Result<Vec<u8>, String>>,
    reader: Option<JoinHandle<()>>,
}

impl ProcessHandle {
    fn spawn(binary: &Path) -> Result<Self, String> {
        let mut command = Command::new(binary);
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit());
        let mut child = command
            .spawn()
            .map_err(|err| format!("spawn `{}`: {err}", binary.display()))?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| "process plugin has no stdin".to_string())?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "process plugin has no stdout".to_string())?;
        // 独立读线程：阻塞读 stdout 并送入通道，使请求可超时、可先处理主动推送帧。
        let (tx, frames) = mpsc::channel();
        let reader = std::thread::Builder::new()
            .name("qexed-process-plugin-reader".to_string())
            .spawn(move || {
                let mut stdout = BufReader::new(stdout);
                loop {
                    match read_process_frame(&mut stdout) {
                        Ok(Some(frame)) => {
                            if tx.send(Ok(frame)).is_err() {
                                break;
                            }
                        }
                        Ok(None) => {
                            let _ = tx.send(Err("process plugin closed stdout".to_string()));
                            break;
                        }
                        Err(err) => {
                            let _ =
                                tx.send(Err(format!("read response frame: {err}")));
                            break;
                        }
                    }
                }
            })
            .map_err(|err| format!("spawn process reader thread: {err}"))?;
        Ok(Self {
            child,
            stdin: BufWriter::new(stdin),
            frames,
            reader: Some(reader),
        })
    }

    /// 发送请求并等待匹配 `seq` 的响应；期间收到的主动推送帧追加到 `pushes`。
    fn request(
        &mut self,
        seq: u32,
        payload: &[u8],
        timeout: Duration,
        pushes: &mut Vec<(String, Vec<u8>)>,
    ) -> Result<ProcessResponse, String> {
        write_process_frame(&mut self.stdin, payload)
            .map_err(|err| format!("write request: {err}"))?;
        let deadline = Instant::now() + timeout;
        loop {
            let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
                return Err(format!(
                    "process plugin timed out after {} ms",
                    timeout.as_millis()
                ));
            };
            if remaining.is_zero() {
                return Err(format!(
                    "process plugin timed out after {} ms",
                    timeout.as_millis()
                ));
            }
            match self.frames.recv_timeout(remaining) {
                Ok(Ok(frame)) => {
                    if frame.len() >= 6 && frame[5] == STATUS_PUSH {
                        let (event, event_payload) = decode_push_event(&frame)?;
                        pushes.push((event, event_payload));
                        continue;
                    }
                    let response = decode_process_response(&frame)?;
                    if response.seq != seq {
                        return Err(format!(
                            "response seq mismatch: expected {seq}, got {}",
                            response.seq
                        ));
                    }
                    return Ok(response);
                }
                Ok(Err(err)) => return Err(err),
                Err(RecvTimeoutError::Timeout) => {
                    return Err(format!(
                        "process plugin timed out after {} ms",
                        timeout.as_millis()
                    ));
                }
                Err(RecvTimeoutError::Disconnected) => {
                    return Err("process plugin closed stdout".to_string());
                }
            }
        }
    }
}

impl Drop for ProcessHandle {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

#[derive(Default)]
struct ClientState {
    process: Option<ProcessHandle>,
    next_seq: u32,
    methods: Option<Vec<String>>,
}

impl ClientState {
    fn allocate_seq(&mut self) -> u32 {
        let seq = self.next_seq.wrapping_add(1);
        self.next_seq = seq;
        seq
    }
}

/// 进程主动推送事件的宿主回调（在调用方线程上执行，不得回调同一 [`ProcessChunkSource`]）。
pub type ProcessEventHandler = Arc<dyn Fn(&str, &[u8]) + Send + Sync>;

/// 外部进程客户端（串行化单在途请求；子进程异常退出/超时后下次调用自动重启）。
pub struct ProcessChunkSource {
    config: ProcessChunkConfig,
    timeout: Duration,
    state: Mutex<ClientState>,
    event_handler: RwLock<Option<ProcessEventHandler>>,
}

impl ProcessChunkSource {
    /// 按配置创建客户端（子进程在首次请求时惰性启动，默认超时 [`DEFAULT_TIMEOUT_MS`]）。
    #[must_use]
    pub fn new(config: ProcessChunkConfig) -> Self {
        Self {
            config,
            timeout: Duration::from_millis(DEFAULT_TIMEOUT_MS),
            state: Mutex::new(ClientState::default()),
            event_handler: RwLock::new(None),
        }
    }

    /// 设置单次请求超时（超时后杀掉子进程并在下次调用时自动重启）。
    /// 传入 `Duration::ZERO` 按 1ms 计，避免永久阻塞。
    #[must_use]
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout.max(Duration::from_millis(1));
        self
    }

    /// 当前单次请求超时。
    #[must_use]
    pub fn timeout(&self) -> Duration {
        self.timeout
    }

    /// 注册插件主动推送事件处理器（收到 `STATUS_PUSH` 帧时在调用方线程调用）。
    pub fn set_event_handler<F>(&self, handler: F)
    where
        F: Fn(&str, &[u8]) + Send + Sync + 'static,
    {
        if let Ok(mut guard) = self.event_handler.write() {
            *guard = Some(Arc::new(handler));
        }
    }

    /// 清除插件主动推送事件处理器。
    pub fn clear_event_handler(&self) {
        if let Ok(mut guard) = self.event_handler.write() {
            *guard = None;
        }
    }

    /// 配置。
    #[must_use]
    pub const fn config(&self) -> &ProcessChunkConfig {
        &self.config
    }

    fn lock_state(&self) -> MutexGuard<'_, ClientState> {
        self.state.lock().unwrap_or_else(|err| err.into_inner())
    }

    fn dispatch_pushes(&self, pushes: Vec<(String, Vec<u8>)>) {
        if pushes.is_empty() {
            return;
        }
        let handler = self
            .event_handler
            .read()
            .ok()
            .and_then(|guard| guard.clone());
        if let Some(handler) = handler {
            for (event, payload) in &pushes {
                handler(event, payload);
            }
        }
    }

    fn send(&self, build: impl Fn(u32) -> Vec<u8>) -> Result<ProcessResponse, String> {
        let mut pushes = Vec::new();
        let result = self.send_inner(build, &mut pushes);
        // 推送事件在释放客户端状态锁之后分发，避免处理器回调导致死锁。
        self.dispatch_pushes(pushes);
        result
    }

    fn send_inner(
        &self,
        build: impl Fn(u32) -> Vec<u8>,
        pushes: &mut Vec<(String, Vec<u8>)>,
    ) -> Result<ProcessResponse, String> {
        let mut state = self.lock_state();
        let seq = state.allocate_seq();
        let payload = build(seq);
        let timeout = self.timeout;
        let mut retried = false;
        loop {
            let spawned_now = state.process.is_none();
            if spawned_now {
                state.process = Some(ProcessHandle::spawn(&self.config.binary)?);
            }
            let result = match state.process.as_mut() {
                Some(process) => process.request(seq, &payload, timeout, pushes),
                None => Err("process plugin handle missing".to_string()),
            };
            match result {
                Ok(response) => return Ok(response),
                Err(err) => {
                    state.process = None;
                    state.methods = None;
                    if spawned_now || retried {
                        return Err(err);
                    }
                    retried = true;
                }
            }
        }
    }

    /// 健康检查（按需启动子进程）。
    pub fn ping(&self) -> Result<(), String> {
        let response = self.send(encode_ping_request)?;
        if response.is_ok() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&response.body).into_owned())
        }
    }

    /// 优雅关闭子进程（若已启动）；重复调用安全。
    pub fn shutdown(&self) {
        let mut state = self.lock_state();
        let Some(mut process) = state.process.take() else {
            return;
        };
        let seq = state.allocate_seq();
        let payload = encode_shutdown_request(seq);
        let mut pushes = Vec::new();
        let shutdown_timeout = self.timeout.min(Duration::from_secs(2));
        let _ = process.request(seq, &payload, shutdown_timeout, &mut pushes);
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            match process.child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(10));
                }
                _ => {
                    let _ = process.child.kill();
                    let _ = process.child.wait();
                    break;
                }
            }
        }
        drop(process);
        drop(state);
        self.dispatch_pushes(pushes);
    }

    fn generate_in(&self, dimension: &str, x: i32, z: i32) -> Result<Vec<u8>, String> {
        let response = self.send(|seq| {
            encode_generate_request(seq, self.config.seed, dimension, x, z)
        })?;
        Self::resolve_body(response, &format!("chunk ({x}, {z})"))
    }

    fn resolve_body(response: ProcessResponse, context: &str) -> Result<Vec<u8>, String> {
        if response.is_ok() {
            Ok(response.body)
        } else {
            let message = String::from_utf8_lossy(&response.body).into_owned();
            Err(if message.is_empty() {
                format!("process plugin failed for {context}")
            } else {
                message
            })
        }
    }

    /// 协商远程服务提供的方法列表（扩展 op `Describe`；结果缓存，进程重启后失效）。
    ///
    /// 旧版（仅 v1 基础 op）进程对未知 op 返回 `status = 1`，此时返回错误表示不支持。
    pub fn describe(&self) -> Result<Vec<String>, String> {
        {
            let state = self.lock_state();
            if let Some(methods) = &state.methods {
                return Ok(methods.clone());
            }
        }
        let response = self.send(encode_describe_request)?;
        let body = Self::resolve_body(response, "describe")?;
        let methods = decode_method_list(&body)?;
        self.lock_state().methods = Some(methods.clone());
        Ok(methods)
    }

    /// 调用扩展方法（op `Call`）：`method` 为 UTF-8 名称，`payload` 由双方约定；
    /// 成功返回原始响应字节，失败返回进程给出的错误文本或状态错误。
    ///
    /// 冷路径接口（一次往返），不得用于逐实体/逐方块热路径。
    pub fn call(&self, method: &str, payload: &[u8]) -> Result<Vec<u8>, String> {
        let response = self.send(|seq| encode_call_request(seq, method, payload))?;
        Self::resolve_body(response, &format!("call `{method}`"))
    }

    /// 向进程推送一条命名通知（op `Notify`，一次往返确认）。
    pub fn notify(&self, event: &str, payload: &[u8]) -> Result<(), String> {
        let response = self.send(|seq| encode_notify_request(seq, event, payload))?;
        Self::resolve_body(response, &format!("notify `{event}`")).map(|_| ())
    }
}

impl RemoteService for ProcessChunkSource {
    fn call(&self, method: &str, payload: &[u8]) -> Result<Vec<u8>, String> {
        ProcessChunkSource::call(self, method, payload)
    }

    fn notify(&self, event: &str, payload: &[u8]) -> Result<(), String> {
        ProcessChunkSource::notify(self, event, payload)
    }

    fn methods(&self) -> Vec<String> {
        self.describe().unwrap_or_default()
    }
}

impl ChunkSource for ProcessChunkSource {
    /// 旧接口：使用配置的默认维度（`QEXED_WORLD_DIMENSION`）。
    fn generate_chunk(&self, x: i32, z: i32) -> Result<Vec<u8>, String> {
        self.generate_in(&self.config.dimension, x, z)
    }

    /// 多世界接口：每个 GenerateChunk 请求携带调用方指定的维度。
    fn generate_chunk_in(&self, dimension: &str, x: i32, z: i32) -> Result<Vec<u8>, String> {
        self.generate_in(dimension, x, z)
    }
}

/// `runtime = "process"` 插件实现的 [`Plugin`]：把外部进程注册为主区块源。
pub struct ProcessChunkPlugin {
    source: Arc<ProcessChunkSource>,
}

impl ProcessChunkPlugin {
    /// 按配置创建插件实例（默认请求超时 [`DEFAULT_TIMEOUT_MS`]）。
    #[must_use]
    pub fn new(config: ProcessChunkConfig) -> Self {
        Self {
            source: Arc::new(ProcessChunkSource::new(config)),
        }
    }

    /// 按配置与请求超时创建插件实例。
    #[must_use]
    pub fn with_timeout(config: ProcessChunkConfig, timeout: Duration) -> Self {
        Self {
            source: Arc::new(ProcessChunkSource::new(config).with_timeout(timeout)),
        }
    }

    /// 共享区块源句柄（供测试/健康检查）。
    #[must_use]
    pub fn source(&self) -> Arc<ProcessChunkSource> {
        self.source.clone()
    }
}

impl Plugin for ProcessChunkPlugin {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        let id = ctx.id().clone();
        let core = ctx.require::<CoreSdk>()?;
        // 先做健康检查：进程无法启动/协议不匹配时不替换主引擎。
        self.source.ping().map_err(|err| {
            KernelError::Plugin(format!("process plugin `{id}` ping failed: {err}"))
        })?;

        let source: Arc<dyn ChunkSource> = self.source.clone();
        // 以插件 id 为名称登记远程服务，供其他插件经 `CoreSdk::call_remote` 调用扩展方法。
        let remote: Arc<dyn RemoteService> = self.source.clone();
        core.register_remote_service(&id, id.to_string(), remote)?;
        // 插件主动推送事件（`STATUS_PUSH` 帧）转发到内核冷事件总线。
        let events = ctx.events().clone();
        let plugin_id = id.as_str().to_string();
        self.source.set_event_handler(move |event, payload| {
            let mut pushed = ProcessPluginEvent {
                plugin: plugin_id.clone(),
                event: event.to_string(),
                payload: payload.to_vec(),
            };
            events.publish(&mut pushed);
        });
        // 仅切换主引擎；原版等插件提供的回退引擎保持不变，禁用时自动回退。
        core.switch_chunk(&id, source, EngineMode::Optimized);

        let cleanup_core = core;
        let cleanup_source = self.source.clone();
        ctx.on_cleanup(move || {
            cleanup_core.remove_plugin(&id);
            cleanup_source.shutdown();
        });
        Ok(())
    }
}

/// `runtime = "process"` 插件实现的 [`Plugin`]：仅注册远程服务，不切换主区块源。
///
/// 适用于外部事件/数据库/AI 等进程插件：宿主经 `CoreSdk::call_remote` 以粗粒度、
/// 带超时方式调用，不接管区块引擎，默认原版链路零变化。
pub struct ProcessRemotePlugin {
    source: Arc<ProcessChunkSource>,
    services: Vec<String>,
}

impl ProcessRemotePlugin {
    /// 按配置与对外暴露的服务名创建插件实例。
    #[must_use]
    pub fn with_services(
        config: ProcessChunkConfig,
        timeout: Duration,
        services: Vec<String>,
    ) -> Self {
        Self {
            source: Arc::new(ProcessChunkSource::new(config).with_timeout(timeout)),
            services,
        }
    }

    /// 共享进程源句柄（供健康检查/测试）。
    #[must_use]
    pub fn source(&self) -> Arc<ProcessChunkSource> {
        self.source.clone()
    }
}

impl Plugin for ProcessRemotePlugin {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        let id = ctx.id().clone();
        let core = ctx.require::<CoreSdk>()?;
        // 先做健康检查：子进程不可用时不允许注册远程服务。
        self.source.ping().map_err(|err| {
            KernelError::Plugin(format!("process plugin `{id}` ping failed: {err}"))
        })?;
        let remote: Arc<dyn RemoteService> = self.source.clone();
        core.register_remote_service(&id, id.to_string(), remote.clone())?;
        let mut registered = vec![id.to_string()];
        for name in &self.services {
            if name.trim().is_empty() || registered.iter().any(|existing| existing == name) {
                continue;
            }
            core.register_remote_service(&id, name.clone(), remote.clone())?;
            registered.push(name.clone());
        }
        let events = ctx.events().clone();
        let plugin_id = id.as_str().to_string();
        self.source.set_event_handler(move |event, payload| {
            let mut pushed = ProcessPluginEvent {
                plugin: plugin_id.clone(),
                event: event.to_string(),
                payload: payload.to_vec(),
            };
            events.publish(&mut pushed);
        });
        let cleanup_id = id;
        let cleanup_core = core;
        let cleanup_source = self.source.clone();
        ctx.on_cleanup(move || {
            for name in registered {
                cleanup_core.unregister_remote_service(&name);
            }
            cleanup_source.shutdown();
        });
        Ok(())
    }
}

/// `runtime = "process"` 插件加载器。
#[derive(Debug, Default)]
pub struct ProcessLoader;

impl ProcessLoader {
    /// 创建加载器。
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

/// 粗略判断原始 TOML 是否声明了 `runtime = "process"`，避免与其他加载器重复报错。
pub(crate) fn raw_declares_process(text: &str) -> bool {
    raw_declares_runtime(text, "process")
}

/// 粗略判断原始 TOML 是否声明了指定 `runtime`，供各加载器去重错误报告。
pub(crate) fn raw_declares_runtime(text: &str, runtime: &str) -> bool {
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if key.trim() != "runtime" {
            continue;
        }
        if value.trim().trim_matches('"').trim_matches('\'').trim() == runtime {
            return true;
        }
    }
    false
}

fn resolve_entry(dir: &Path, entry: &str) -> PathBuf {
    let entry_path = Path::new(entry.trim());
    let candidate = if entry_path.is_absolute() {
        entry_path.to_path_buf()
    } else {
        dir.join(entry_path)
    };
    if candidate.is_file() {
        return candidate;
    }
    let suffix = std::env::consts::EXE_SUFFIX;
    if !suffix.is_empty() && !entry_path.extension().is_some_and(|ext| ext == "exe") {
        let with_suffix = candidate.with_file_name(format!(
            "{}{suffix}",
            candidate
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default()
        ));
        if with_suffix.is_file() {
            return with_suffix;
        }
    }
    candidate
}

impl PluginLoader for ProcessLoader {
    fn runtime(&self) -> PluginRuntime {
        PluginRuntime::Process
    }

    fn discover(&self, plugins_dir: &Path) -> Discovery {
        let mut discovery = Discovery::default();
        let read_dir = match std::fs::read_dir(plugins_dir) {
            Ok(read_dir) => read_dir,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return discovery,
            Err(err) => {
                discovery.failures.push(
                    LoadFailure::new(format!("cannot read plugins directory: {err}"))
                        .with_path(plugins_dir),
                );
                return discovery;
            }
        };
        let mut dirs: Vec<PathBuf> = read_dir
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| path.is_dir())
            .collect();
        dirs.sort();

        for dir in dirs {
            let manifest_path = dir.join("plugin.toml");
            if !manifest_path.is_file() {
                continue;
            }
            let text = match std::fs::read_to_string(&manifest_path) {
                Ok(text) => text,
                Err(err) => {
                    discovery.failures.push(
                        LoadFailure::new(format!("cannot read manifest: {err}"))
                            .with_path(&manifest_path),
                    );
                    continue;
                }
            };
            if !raw_declares_process(&text) {
                continue;
            }
            let manifest = match PluginManifest::parse_toml(&text) {
                Ok(manifest) => manifest,
                Err(err) => {
                    discovery
                        .failures
                        .push(LoadFailure::new(err.to_string()).with_path(&manifest_path));
                    continue;
                }
            };
            if manifest.runtime != PluginRuntime::Process {
                continue;
            }
            discovery.candidates.push(PluginCandidate {
                manifest,
                dir: Some(dir),
                source: crate::loader::PluginSource::Directory,
            });
        }
        discovery
    }

    fn load(&self, candidate: &PluginCandidate) -> Result<Box<dyn Plugin>, KernelError> {
        let dir = candidate.dir.as_deref().ok_or_else(|| {
            KernelError::Loader(format!(
                "process plugin `{}` has no directory",
                candidate.manifest.id
            ))
        })?;
        let entry =
            candidate.manifest.entry.as_deref().ok_or_else(|| {
                KernelError::InvalidManifest("process plugin missing entry".into())
            })?;
        let binary = resolve_entry(dir, entry);
        if !binary.is_file() {
            return Err(KernelError::Loader(format!(
                "process plugin `{}` command not found: {}",
                candidate.manifest.id,
                binary.display()
            )));
        }
        let config = ProcessChunkConfig::from_env(binary);
        let timeout = std::env::var(ENV_PROCESS_TIMEOUT)
            .ok()
            .and_then(|value| value.trim().parse::<u64>().ok())
            .filter(|value| *value > 0)
            .map(Duration::from_millis)
            .unwrap_or_else(|| Duration::from_millis(DEFAULT_TIMEOUT_MS));
        // 未声明 provides.services 的旧清单保持「区块源」语义（协议 v1 向后兼容）；
        // 声明了服务名且不含 `qexed.chunk_source` 的清单按纯远程服务插件加载。
        let services = &candidate.manifest.provides.services;
        if !services.is_empty() && !services.iter().any(|s| s == "qexed.chunk_source") {
            return Ok(Box::new(ProcessRemotePlugin::with_services(
                config,
                timeout,
                services.clone(),
            )));
        }
        Ok(Box::new(ProcessChunkPlugin::with_timeout(config, timeout)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn protocol_requests_and_responses_match_documented_layout() {
        assert_eq!(
            encode_ping_request(7),
            vec![PROTOCOL_VERSION, 7, 0, 0, 0, 1]
        );
        assert_eq!(
            encode_shutdown_request(8),
            vec![PROTOCOL_VERSION, 8, 0, 0, 0, 3]
        );

        let generate = encode_generate_request(9, -2, "minecraft:overworld", -3, 16);
        assert_eq!(generate[0], PROTOCOL_VERSION);
        assert_eq!(
            u32::from_le_bytes([generate[1], generate[2], generate[3], generate[4]]),
            9
        );
        assert_eq!(generate[5], 2);
        assert_eq!(i64::from_le_bytes(generate[6..14].try_into().unwrap()), -2);
        let len = usize::from(u16::from_le_bytes([generate[14], generate[15]]));
        assert_eq!(&generate[16..16 + len], b"minecraft:overworld");
        let tail = &generate[16 + len..];
        assert_eq!(i32::from_le_bytes(tail[0..4].try_into().unwrap()), -3);
        assert_eq!(i32::from_le_bytes(tail[4..8].try_into().unwrap()), 16);
        assert_eq!(tail.len(), 8);

        let response = [PROTOCOL_VERSION, 9, 0, 0, 0, 0, b'o', b'k'];
        let decoded = decode_process_response(&response).expect("decode response");
        assert_eq!(decoded.seq, 9);
        assert!(decoded.is_ok());
        assert_eq!(decoded.body, b"ok");

        let error = [PROTOCOL_VERSION, 1, 0, 0, 0, 1, b'b', b'a', b'd'];
        let decoded = decode_process_response(&error).expect("decode error response");
        assert!(!decoded.is_ok());
        assert_eq!(decoded.body, b"bad");

        let mut bad_version = response;
        bad_version[0] = 99;
        assert!(decode_process_response(&bad_version).is_err());
        assert!(decode_process_response(&[1, 2, 3]).is_err());
    }

    #[test]
    fn frames_round_trip_and_reject_oversized_length() {
        let mut buffer = Vec::new();
        write_process_frame(&mut buffer, b"hello").expect("write frame");
        write_process_frame(&mut buffer, b"world").expect("write frame");
        let mut cursor = Cursor::new(buffer);
        assert_eq!(read_process_frame(&mut cursor).unwrap().unwrap(), b"hello");
        assert_eq!(read_process_frame(&mut cursor).unwrap().unwrap(), b"world");
        assert!(read_process_frame(&mut cursor).unwrap().is_none());

        let oversized = ((MAX_FRAME_BYTES as u32) + 1).to_le_bytes();
        let mut cursor = Cursor::new(oversized.to_vec());
        assert!(read_process_frame(&mut cursor).is_err());
    }

    #[test]
    fn raw_process_detection_skips_static_and_wasm_manifests() {
        assert!(raw_declares_process("runtime = \"process\"\nentry = \"x\""));
        assert!(raw_declares_process("runtime='process'"));
        assert!(!raw_declares_process("runtime = \"static\""));
        assert!(!raw_declares_process(
            "# runtime = \"process\"\nruntime = \"wasm\""
        ));
    }
}
