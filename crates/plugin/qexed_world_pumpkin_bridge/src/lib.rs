//! `qexed_world_pumpkin_bridge`：MIT 侧可选世界生成桥接插件。
//!
//! 本 crate 只实现 [`qexed_kernel::ChunkSource`] 与一个独立的二进制帧协议客户端，
//! 不包含任何 Pumpkin 源码、头文件或内部结构。真正的世界生成由独立进程
//! `qexed-pumpkin-worldgen`（GPL-3.0）提供，两者仅通过 stdin/stdout 上的
//! 长度前缀帧交换 26.4.1 命名 NBT 字节。
//!
//! 启用条件：
//! - [`BridgeConfig::from_env`] 仅当 `QEXED_PUMPKIN_WORLDGEN_BIN` 非空时返回配置，
//!   `qexed_server` 据此可选注册本插件；未设置时默认原版引擎与插件列表完全不变。
//! - 种子/维度优先读取 `QEXED_PUMPKIN_WORLDGEN_SEED` / `QEXED_PUMPKIN_WORLDGEN_DIMENSION`，
//!   其次沿用 `QEXED_WORLD_SEED` / `QEXED_WORLD_DIMENSION`，默认 `12345` / `minecraft:overworld`。
//!
//! 生命周期：
//! - 插件清单依赖 `qexed.world.vanilla`，注册时通过 `CoreSdk::switch_chunk`
//!   把主区块引擎切到本桥接器（`EngineMode::Optimized`），原版仍作为回退引擎；
//! - `on_cleanup` 调用 `CoreSdk::remove_plugin` 自动回退到原版并优雅关闭子进程；
//! - 不重复 `ctx.provide::<dyn ChunkSource>()`（原版已提供，重复会 `ServiceAlreadyProvided`）。
//!
//! 协议（与 GPL 服务端 `qexed-pumpkin-worldgen` 的文档一致，整数均为 little-endian）：
//! - 帧 = `u32 body_len` + body（`body_len` 不含这 4 字节，上限 [`MAX_FRAME_BYTES`]）
//! - 请求 body = `u8 version` + `u32 seq` + `u8 op` + 请求负载
//! - 响应 body = `u8 version` + `u32 seq` + `u8 status` + 响应负载
//! - op：`1` Ping（空负载），`2` GenerateChunk（`i64 seed` + `u16 dim_len` + UTF-8 维度 +
//!   `i32 chunk_x` + `i32 chunk_z`，成功负载为 NBT 字节），`3` Shutdown（空负载）
//! - status：`0` 成功，`1` 失败（负载为 UTF-8 错误信息）

use std::io::{self, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Arc, Mutex, MutexGuard};

use qexed_kernel::{ChunkSource, EngineMode, KernelError, Plugin, PluginContext, PluginManifest};
use qexed_sdk_core::CoreSdk;

/// 协议版本。
pub const PROTOCOL_VERSION: u8 = 1;
/// 单帧最大字节数。
pub const MAX_FRAME_BYTES: usize = 64 * 1024 * 1024;

/// Ping 操作码。
pub const OP_PING: u8 = 1;
/// GenerateChunk 操作码。
pub const OP_GENERATE: u8 = 2;
/// Shutdown 操作码。
pub const OP_SHUTDOWN: u8 = 3;

/// 成功状态码。
pub const STATUS_OK: u8 = 0;
/// 失败状态码。
pub const STATUS_ERROR: u8 = 1;

/// 默认世界种子（与 `qexed-world` 及默认原版插件一致）。
pub const DEFAULT_SEED: i64 = 12345;
/// 默认维度。
pub const DEFAULT_DIMENSION: &'static str = "minecraft:overworld";
/// 启用本桥接插件所需的环境变量：GPL 世界生成服务二进制路径。
pub const ENV_BIN: &str = "QEXED_PUMPKIN_WORLDGEN_BIN";
/// 仅本桥接器使用的种子覆盖。
pub const ENV_SEED: &str = "QEXED_PUMPKIN_WORLDGEN_SEED";
/// 仅本桥接器使用的维度覆盖。
pub const ENV_DIMENSION: &str = "QEXED_PUMPKIN_WORLDGEN_DIMENSION";
const ENV_WORLD_SEED: &str = "QEXED_WORLD_SEED";
const ENV_WORLD_DIMENSION: &str = "QEXED_WORLD_DIMENSION";

/// 桥接配置。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BridgeConfig {
    /// `qexed-pumpkin-worldgen` 可执行文件路径。
    pub binary: PathBuf,
    /// 传给 GPL 服务的世界种子。
    pub seed: i64,
    /// 传给 GPL 服务的维度 id（完整 `minecraft:` 前缀）。
    pub dimension: String,
}

impl BridgeConfig {
    /// 显式创建配置。
    #[must_use]
    pub fn new(binary: impl Into<PathBuf>, seed: i64, dimension: impl Into<String>) -> Self {
        Self {
            binary: binary.into(),
            seed,
            dimension: dimension.into(),
        }
    }

    /// 从环境变量读取配置；未设置 `QEXED_PUMPKIN_WORLDGEN_BIN` 时返回 `None`。
    #[must_use]
    pub fn from_env() -> Option<Self> {
        let raw = std::env::var(ENV_BIN).ok()?;
        let raw = raw.trim();
        if raw.is_empty() {
            return None;
        }
        let binary = PathBuf::from(raw);
        let seed = std::env::var(ENV_SEED)
            .ok()
            .and_then(|value| value.trim().parse::<i64>().ok())
            .or_else(|| {
                std::env::var(ENV_WORLD_SEED)
                    .ok()
                    .and_then(|value| value.trim().parse::<i64>().ok())
            })
            .unwrap_or(DEFAULT_SEED);
        let dimension = std::env::var(ENV_DIMENSION)
            .ok()
            .filter(|value| !value.trim().is_empty())
            .or_else(|| {
                std::env::var(ENV_WORLD_DIMENSION)
                    .ok()
                    .filter(|value| !value.trim().is_empty())
            })
            .unwrap_or_else(|| DEFAULT_DIMENSION.to_string());
        Some(Self {
            binary,
            seed,
            dimension,
        })
    }
}

/// 协议响应。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Response {
    /// 对应的请求序号。
    pub seq: u32,
    /// 状态码（[`STATUS_OK`] 或 [`STATUS_ERROR`]）。
    pub status: u8,
    /// 响应负载。
    pub body: Vec<u8>,
}

impl Response {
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

/// 解码响应 body（不含帧长度前缀）。
pub fn decode_response(payload: &[u8]) -> Result<Response, String> {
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
    Ok(Response {
        seq,
        status,
        body: payload[6..].to_vec(),
    })
}

/// 写入一个长度前缀帧并刷新。
pub fn write_frame<W: Write>(writer: &mut W, payload: &[u8]) -> io::Result<()> {
    let len = u32::try_from(payload.len())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "frame too large"))?;
    writer.write_all(&len.to_le_bytes())?;
    writer.write_all(payload)?;
    writer.flush()
}

/// 读取一个长度前缀帧；流在帧边界正常结束时返回 `None`。
pub fn read_frame<R: Read>(reader: &mut R) -> io::Result<Option<Vec<u8>>> {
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

struct BridgeProcess {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

impl BridgeProcess {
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
            .ok_or_else(|| "pumpkin worldgen process has no stdin".to_string())?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "pumpkin worldgen process has no stdout".to_string())?;
        Ok(Self {
            child,
            stdin,
            stdout: BufReader::new(stdout),
        })
    }

    fn request(&mut self, seq: u32, payload: &[u8]) -> Result<Response, String> {
        write_frame(&mut self.stdin, payload).map_err(|err| format!("write request: {err}"))?;
        let frame = read_frame(&mut self.stdout)
            .map_err(|err| format!("read response frame: {err}"))?
            .ok_or_else(|| "pumpkin worldgen process closed stdout".to_string())?;
        let response = decode_response(&frame)?;
        if response.seq != seq {
            return Err(format!(
                "response seq mismatch: expected {seq}, got {}",
                response.seq
            ));
        }
        Ok(response)
    }
}

impl Drop for BridgeProcess {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[derive(Default)]
struct ClientState {
    process: Option<BridgeProcess>,
    next_seq: u32,
}

impl ClientState {
    fn allocate_seq(&mut self) -> u32 {
        let seq = self.next_seq.wrapping_add(1);
        self.next_seq = seq;
        seq
    }
}

/// `qexed-pumpkin-worldgen` 进程客户端（串行化单在途请求，崩溃后下次调用自动重启）。
pub struct PumpkinBridgeClient {
    binary: PathBuf,
    state: Mutex<ClientState>,
}

impl PumpkinBridgeClient {
    /// 创建客户端（子进程在首次请求时惰性启动）。
    #[must_use]
    pub fn new(binary: impl Into<PathBuf>) -> Self {
        Self {
            binary: binary.into(),
            state: Mutex::new(ClientState::default()),
        }
    }

    fn lock_state(&self) -> MutexGuard<'_, ClientState> {
        self.state.lock().unwrap_or_else(|err| err.into_inner())
    }

    fn send(&self, build: impl Fn(u32) -> Vec<u8>) -> Result<Response, String> {
        let mut state = self.lock_state();
        let seq = state.allocate_seq();
        let payload = build(seq);
        let mut retried = false;
        loop {
            let spawned_now = state.process.is_none();
            if spawned_now {
                state.process = Some(BridgeProcess::spawn(&self.binary)?);
            }
            let result = match state.process.as_mut() {
                Some(process) => process.request(seq, &payload),
                None => Err("pumpkin worldgen process missing".to_string()),
            };
            match result {
                Ok(response) => return Ok(response),
                Err(err) => {
                    // 丢弃并杀量子进程；若它此前已存活，可能是崩溃/异常退出，重试一次。
                    state.process = None;
                    if spawned_now || retried {
                        return Err(err);
                    }
                    retried = true;
                }
            }
        }
    }

    /// 健康检查。
    pub fn ping(&self) -> Result<(), String> {
        let response = self.send(encode_ping_request)?;
        if response.is_ok() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&response.body).into_owned())
        }
    }

    /// 生成一个区块的 26.4.1 命名 NBT 字节。
    pub fn generate_chunk(
        &self,
        seed: i64,
        dimension: &str,
        chunk_x: i32,
        chunk_z: i32,
    ) -> Result<Vec<u8>, String> {
        let response =
            self.send(|seq| encode_generate_request(seq, seed, dimension, chunk_x, chunk_z))?;
        if response.is_ok() {
            Ok(response.body)
        } else {
            let message = String::from_utf8_lossy(&response.body).into_owned();
            Err(if message.is_empty() {
                format!("pumpkin worldgen failed for chunk ({chunk_x}, {chunk_z})")
            } else {
                message
            })
        }
    }

    /// 优雅关闭子进程（若已启动）。重复调用安全。
    pub fn shutdown(&self) {
        use std::time::{Duration, Instant};

        let mut state = self.lock_state();
        let Some(mut process) = state.process.take() else {
            return;
        };
        let seq = state.allocate_seq();
        let payload = encode_shutdown_request(seq);
        // 即使请求/响应失败也继续清理子进程（Drop 会 kill + wait）。
        let _ = process.request(seq, &payload);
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
        // Drop 再次 kill/wait 是空操作。
    }
}

/// 将 GPL 世界生成服务包装为内核 [`ChunkSource`]。
pub struct PumpkinBridgeChunkSource {
    config: BridgeConfig,
    client: PumpkinBridgeClient,
}

impl PumpkinBridgeChunkSource {
    /// 按配置创建区块源。
    #[must_use]
    pub fn new(config: BridgeConfig) -> Self {
        let client = PumpkinBridgeClient::new(config.binary.clone());
        Self { config, client }
    }

    /// 配置。
    #[must_use]
    pub const fn config(&self) -> &BridgeConfig {
        &self.config
    }

    /// 健康检查（按需启动子进程）。
    pub fn ping(&self) -> Result<(), String> {
        self.client.ping()
    }

    /// 关闭子进程。
    pub fn shutdown(&self) {
        self.client.shutdown();
    }
}

impl ChunkSource for PumpkinBridgeChunkSource {
    fn generate_chunk(&self, x: i32, z: i32) -> Result<Vec<u8>, String> {
        self.client
            .generate_chunk(self.config.seed, &self.config.dimension, x, z)
    }
}

/// 可选世界生成桥接插件（`qexed.world.pumpkin_bridge`）。
pub struct PumpkinWorldgenBridgePlugin {
    source: Arc<PumpkinBridgeChunkSource>,
}

impl PumpkinWorldgenBridgePlugin {
    /// 插件 id。
    pub const ID: &'static str = "qexed.world.pumpkin_bridge";

    /// 内嵌清单（来自本 crate 的 `plugin.toml`）。
    ///
    /// # Panics
    /// 内嵌清单在编译期固定，若无效属于编程错误。
    #[must_use]
    pub fn manifest() -> PluginManifest {
        PluginManifest::parse_toml(include_str!("../plugin.toml"))
            .expect("embedded pumpkin bridge plugin manifest is valid")
    }

    /// 按显式配置创建插件实例。
    #[must_use]
    pub fn new(config: BridgeConfig) -> Self {
        Self {
            source: Arc::new(PumpkinBridgeChunkSource::new(config)),
        }
    }

    /// 按环境变量创建插件实例；未配置 `QEXED_PUMPKIN_WORLDGEN_BIN` 时返回 `None`。
    #[must_use]
    pub fn from_env() -> Option<Self> {
        BridgeConfig::from_env().map(Self::new)
    }

    /// 共享区块源句柄（供测试观测/健康检查）。
    #[must_use]
    pub fn source(&self) -> Arc<PumpkinBridgeChunkSource> {
        self.source.clone()
    }
}

impl Plugin for PumpkinWorldgenBridgePlugin {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        let id = ctx.id().clone();
        let core = ctx.require::<CoreSdk>()?;
        let source: Arc<dyn ChunkSource> = self.source.clone();

        // 仅切换主引擎；原版插件提供的回退引擎保持不变，卸载时自动回退到原版。
        core.switch_chunk(&id, source, EngineMode::Optimized);

        let cleanup_id = id;
        let cleanup_core = core;
        let cleanup_source = self.source.clone();
        ctx.on_cleanup(move || {
            cleanup_core.remove_plugin(&cleanup_id);
            cleanup_source.shutdown();
        });
        Ok(())
    }
}
