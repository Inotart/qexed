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
//! - status：`0` 成功，`1` 失败（负载为 UTF-8 错误信息）
//! - stdin/stdout 只承载协议帧，日志/错误写 stderr；单连接串行处理并回显 `seq`
//!
//! 种子在每个 GenerateChunk 请求中携带；维度默认来自宿主环境变量
//! `QEXED_WORLD_SEED`（默认 `12345`）与 `QEXED_WORLD_DIMENSION`（默认
//! `minecraft:overworld`），`ChunkSource::generate_chunk_in` 会按请求维度覆盖后者。

use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use qexed_kernel::{
    ChunkSource, EngineMode, KernelError, Plugin, PluginContext, PluginManifest, PluginRuntime,
};
use qexed_sdk_core::CoreSdk;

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

/// 成功状态码。
pub const STATUS_OK: u8 = 0;
/// 失败状态码。
pub const STATUS_ERROR: u8 = 1;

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
    stdout: BufReader<ChildStdout>,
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
        Ok(Self {
            child,
            stdin: BufWriter::new(stdin),
            stdout: BufReader::new(stdout),
        })
    }

    fn request(&mut self, seq: u32, payload: &[u8]) -> Result<ProcessResponse, String> {
        write_process_frame(&mut self.stdin, payload)
            .map_err(|err| format!("write request: {err}"))?;
        let frame = read_process_frame(&mut self.stdout)
            .map_err(|err| format!("read response frame: {err}"))?
            .ok_or_else(|| "process plugin closed stdout".to_string())?;
        let response = decode_process_response(&frame)?;
        if response.seq != seq {
            return Err(format!(
                "response seq mismatch: expected {seq}, got {}",
                response.seq
            ));
        }
        Ok(response)
    }
}

impl Drop for ProcessHandle {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[derive(Default)]
struct ClientState {
    process: Option<ProcessHandle>,
    next_seq: u32,
}

impl ClientState {
    fn allocate_seq(&mut self) -> u32 {
        let seq = self.next_seq.wrapping_add(1);
        self.next_seq = seq;
        seq
    }
}

/// 外部进程客户端（串行化单在途请求；子进程异常退出后下次调用自动重启）。
pub struct ProcessChunkSource {
    config: ProcessChunkConfig,
    state: Mutex<ClientState>,
}

impl ProcessChunkSource {
    /// 按配置创建客户端（子进程在首次请求时惰性启动）。
    #[must_use]
    pub fn new(config: ProcessChunkConfig) -> Self {
        Self {
            config,
            state: Mutex::new(ClientState::default()),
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

    fn send(&self, build: impl Fn(u32) -> Vec<u8>) -> Result<ProcessResponse, String> {
        let mut state = self.lock_state();
        let seq = state.allocate_seq();
        let payload = build(seq);
        let mut retried = false;
        loop {
            let spawned_now = state.process.is_none();
            if spawned_now {
                state.process = Some(ProcessHandle::spawn(&self.config.binary)?);
            }
            let result = match state.process.as_mut() {
                Some(process) => process.request(seq, &payload),
                None => Err("process plugin handle missing".to_string()),
            };
            match result {
                Ok(response) => return Ok(response),
                Err(err) => {
                    state.process = None;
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
    }

    fn generate_in(&self, dimension: &str, x: i32, z: i32) -> Result<Vec<u8>, String> {
        let response = self.send(|seq| {
            encode_generate_request(seq, self.config.seed, dimension, x, z)
        })?;
        if response.is_ok() {
            Ok(response.body)
        } else {
            let message = String::from_utf8_lossy(&response.body).into_owned();
            Err(if message.is_empty() {
                format!("process plugin failed for chunk ({x}, {z})")
            } else {
                message
            })
        }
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
    /// 按配置创建插件实例。
    #[must_use]
    pub fn new(config: ProcessChunkConfig) -> Self {
        Self {
            source: Arc::new(ProcessChunkSource::new(config)),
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
        // 仅切换主引擎；原版等插件提供的回退引擎保持不变，禁用时自动回退。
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
        if value.trim().trim_matches('"').trim_matches('\'').trim() == "process" {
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
        Ok(Box::new(ProcessChunkPlugin::new(config)))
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
