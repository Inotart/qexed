//! JVM 子进程客户端：启动 OpenJDK 子进程并按帧协议 v1 风格通信。
//!
//! 与 `qexed_plugin::process` 的 `ProcessChunkSource` 同一套传输骨架，差异在于：
//! - 可执行文件是 `java` + `-cp <classpath>` + `<main class>` + `--plugins <dir>`；
//! - stdin/stdout 仅承载协议帧，子进程 stderr 直接继承宿主 stderr（日志不进帧流）；
//! - 单在途请求串行、带超时；超时/异常退出后杀掉子进程并在下次调用时自动重启；
//! - 崩溃不会传播到宿主：所有错误都收敛为 `Result::Err(String)`，并累计崩溃计数。

use std::io::{BufReader, BufWriter};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard, RwLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::bridge::{ActionBatch, DISPATCH_METHOD, EventBatch};
use crate::protocol::{
    STATUS_PUSH, decode_method_list, decode_process_response, decode_push_event, encode_call_request,
    encode_describe_request, encode_notify_request, encode_ping_request, encode_shutdown_request,
    read_process_frame, write_process_frame,
};

/// 单次进程请求默认超时（毫秒），可用 [`JvmBridgeProcess::with_timeout`] 覆盖。
pub const DEFAULT_TIMEOUT_MS: u64 = 30_000;
/// 覆盖 JVM 可执行文件路径的环境变量。
pub const ENV_JAVA: &str = "JAVA";
/// 覆盖插件目录的环境变量。
pub const ENV_PLUGINS_DIR: &str = "QEXED_BUKKIT_PLUGINS_DIR";
/// 默认 JVM 可执行文件（对齐本地 OpenJDK 25 安装；其他平台回退到 PATH 中的 `java`）。
#[cfg(windows)]
pub const DEFAULT_JAVA: &str = "C:\\Users\\12198\\.jdks\\openjdk-25.0.2\\bin\\java.exe";
#[cfg(not(windows))]
pub const DEFAULT_JAVA: &str = "java";

/// JVM 子进程启动配置。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JvmBridgeConfig {
    /// `java` 可执行文件路径。
    pub java: PathBuf,
    /// `-cp` 类路径条目（桥实现类目录 + 插件类目录；插件 jar 由 Java 侧自行扫描）。
    pub classpath: Vec<PathBuf>,
    /// 桥主类全限定名（例如 `qexed.bridge.Main`）。
    pub main_class: String,
    /// 插件根目录（含每个插件的 `plugin.yml`，由 Java 侧扫描加载）。
    pub plugins_dir: PathBuf,
    /// 追加的 JVM 参数（例如 `-Xmx256m`）。
    pub extra_jvm_args: Vec<String>,
}

impl JvmBridgeConfig {
    /// 从环境变量构造：`JAVA`（缺省 [`DEFAULT_JAVA`]）、`QEXED_BUKKIT_PLUGINS_DIR`
    /// （缺省 `./plugins`）。classpath/main_class 由调用方显式提供。
    #[must_use]
    pub fn from_env(classpath: Vec<PathBuf>, main_class: impl Into<String>) -> Self {
        let java = std::env::var(ENV_JAVA)
            .ok()
            .filter(|value| !value.trim().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(DEFAULT_JAVA));
        let plugins_dir = std::env::var(ENV_PLUGINS_DIR)
            .ok()
            .filter(|value| !value.trim().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("plugins"));
        Self {
            java,
            classpath,
            main_class: main_class.into(),
            plugins_dir,
            extra_jvm_args: Vec::new(),
        }
    }

    /// 追加 JVM 参数（例如内存上限 `-Xmx256m`）。
    #[must_use]
    pub fn with_jvm_args(mut self, args: impl IntoIterator<Item = String>) -> Self {
        self.extra_jvm_args.extend(args);
        self
    }
}

/// 子进程主动推送事件的宿主回调（在调用方线程执行，不得回调同一 [`JvmBridgeProcess`]）。
pub type PushHandler = Arc<dyn Fn(&str, &[u8]) + Send + Sync>;

struct JvmProcessHandle {
    child: Child,
    stdin: BufWriter<ChildStdin>,
    frames: Receiver<Result<Vec<u8>, String>>,
    reader: Option<JoinHandle<()>>,
}

impl JvmProcessHandle {
    fn spawn(config: &JvmBridgeConfig) -> Result<Self, String> {
        let classpath = std::env::join_paths(&config.classpath)
            .map_err(|err| format!("invalid classpath: {err}"))?;
        let mut command = Command::new(&config.java);
        command
            .arg("-cp")
            .arg(classpath)
            .args(&config.extra_jvm_args)
            .arg(&config.main_class)
            .arg("--plugins")
            .arg(&config.plugins_dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit());
        let mut child = command.spawn().map_err(|err| {
            format!(
                "spawn `{} -cp ... {}`: {err}",
                config.java.display(),
                config.main_class
            )
        })?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| "JVM bridge has no stdin".to_string())?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "JVM bridge has no stdout".to_string())?;
        // 独立读线程：阻塞读 stdout 并送入通道，使请求可超时、可先处理主动推送帧。
        let (tx, frames) = mpsc::channel();
        let reader = std::thread::Builder::new()
            .name("qexed-bukkit-bridge-reader".to_string())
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
                            let _ = tx.send(Err("JVM bridge closed stdout".to_string()));
                            break;
                        }
                        Err(err) => {
                            let _ = tx.send(Err(format!("read response frame: {err}")));
                            break;
                        }
                    }
                }
            })
            .map_err(|err| format!("spawn JVM bridge reader thread: {err}"))?;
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
    ) -> Result<crate::protocol::ProcessResponse, String> {
        write_process_frame(&mut self.stdin, payload)
            .map_err(|err| format!("write request: {err}"))?;
        let deadline = Instant::now() + timeout;
        loop {
            let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
                return Err(format!(
                    "JVM bridge timed out after {} ms",
                    timeout.as_millis()
                ));
            };
            if remaining.is_zero() {
                return Err(format!(
                    "JVM bridge timed out after {} ms",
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
                        "JVM bridge timed out after {} ms",
                        timeout.as_millis()
                    ));
                }
                Err(RecvTimeoutError::Disconnected) => {
                    return Err("JVM bridge closed stdout".to_string());
                }
            }
        }
    }
}

impl Drop for JvmProcessHandle {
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
    process: Option<JvmProcessHandle>,
    next_seq: u32,
    methods: Option<Vec<String>>,
    /// 子进程崩溃/被杀/超时的累计次数（宿主可观测，不阻断宿主）。
    crash_count: u64,
    /// 最近一次失败原因（诊断用）。
    last_error: Option<String>,
}

impl ClientState {
    fn allocate_seq(&mut self) -> u32 {
        let seq = self.next_seq.wrapping_add(1);
        self.next_seq = seq;
        seq
    }
}

/// 外部 JVM 子进程客户端（串行化单在途请求；异常退出/超时后下次调用自动重启）。
pub struct JvmBridgeProcess {
    config: JvmBridgeConfig,
    timeout: Duration,
    state: Mutex<ClientState>,
    event_handler: RwLock<Option<PushHandler>>,
}

impl JvmBridgeProcess {
    /// 按配置创建客户端（子进程惰性启动，默认超时 [`DEFAULT_TIMEOUT_MS`]）。
    #[must_use]
    pub fn new(config: JvmBridgeConfig) -> Self {
        Self {
            config,
            timeout: Duration::from_millis(DEFAULT_TIMEOUT_MS),
            state: Mutex::new(ClientState::default()),
            event_handler: RwLock::new(None),
        }
    }

    /// 设置单次请求超时（超时后杀掉子进程并在下次调用时自动重启）。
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

    /// 配置。
    #[must_use]
    pub const fn config(&self) -> &JvmBridgeConfig {
        &self.config
    }

    /// 当前子进程 PID（供崩溃/被杀注入测试使用；未启动时返回 `None`）。
    #[must_use]
    pub fn child_id(&self) -> Option<u32> {
        self.state
            .lock()
            .ok()
            .and_then(|state| state.process.as_ref().map(|process| process.child.id()))
    }

    /// 子进程累计崩溃/超时次数（宿主观测指标，不阻断）。
    #[must_use]
    pub fn crash_count(&self) -> u64 {
        self.state
            .lock()
            .map(|state| state.crash_count)
            .unwrap_or_default()
    }

    /// 最近一次失败原因（诊断用）。
    #[must_use]
    pub fn last_error(&self) -> Option<String> {
        self.state
            .lock()
            .ok()
            .and_then(|state| state.last_error.clone())
    }

    /// 注册插件主动推送事件处理器（收到 `STATUS_PUSH` 帧时在调用方线程调用）。
    pub fn set_push_handler<F>(&self, handler: F)
    where
        F: Fn(&str, &[u8]) + Send + Sync + 'static,
    {
        if let Ok(mut guard) = self.event_handler.write() {
            *guard = Some(Arc::new(handler));
        }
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

    fn send(&self, build: impl Fn(u32) -> Vec<u8>) -> Result<Vec<u8>, String> {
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
    ) -> Result<Vec<u8>, String> {
        let mut state = self.lock_state();
        let seq = state.allocate_seq();
        let payload = build(seq);
        let timeout = self.timeout;
        let mut retried = false;
        loop {
            let spawned_now = state.process.is_none();
            if spawned_now {
                state.process = Some(JvmProcessHandle::spawn(&self.config)?);
            }
            let result = match state.process.as_mut() {
                Some(process) => process.request(seq, &payload, timeout, pushes),
                None => Err("JVM bridge handle missing".to_string()),
            };
            match result {
                Ok(response) => {
                    if response.is_ok() {
                        return Ok(response.body);
                    }
                    return Err(String::from_utf8_lossy(&response.body).into_owned());
                }
                Err(err) => {
                    state.process = None;
                    state.methods = None;
                    state.crash_count += 1;
                    state.last_error = Some(err.clone());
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
        self.send(encode_ping_request).map(|_| ())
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

    /// 协商桥提供的远程方法列表（op `Describe`；结果缓存，进程重启后失效）。
    pub fn describe(&self) -> Result<Vec<String>, String> {
        {
            let state = self.lock_state();
            if let Some(methods) = &state.methods {
                return Ok(methods.clone());
            }
        }
        let body = self.send(encode_describe_request)?;
        let methods = decode_method_list(&body)?;
        self.lock_state().methods = Some(methods.clone());
        Ok(methods)
    }

    /// 调用扩展方法（op `Call`）：`method` 为 UTF-8 名称，`payload` 由双方约定。
    pub fn call(&self, method: &str, payload: &[u8]) -> Result<Vec<u8>, String> {
        self.send(|seq| encode_call_request(seq, method, payload))
    }

    /// 向进程推送一条命名通知（op `Notify`，一次往返确认）。
    pub fn notify(&self, event: &str, payload: &[u8]) -> Result<(), String> {
        self.send(|seq| encode_notify_request(seq, event, payload))
            .map(|_| ())
    }

    /// 便捷方法：把宿主 `EventBatch` 派发给 Java 桥，返回 `ActionBatch`。
    ///
    /// 与 `qexed_plugin_api::bridge` 的 `dispatch` 语义一致（`EventBatch` JSON →
    /// `ActionBatch` JSON）。
    pub fn dispatch(&self, batch: &EventBatch) -> Result<ActionBatch, String> {
        let payload = batch.to_json();
        let bytes = self.call(DISPATCH_METHOD, &payload)?;
        ActionBatch::from_json(&bytes)
    }
}

impl Drop for JvmBridgeProcess {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_from_env_uses_env_java() {
        // 不污染真实环境：临时注入 JAVA 后清理。
        let previous = std::env::var(ENV_JAVA).ok();
        // SAFETY: 单线程测试中安全。
        unsafe { std::env::set_var(ENV_JAVA, "C:/fake/java.exe") };
        let config = JvmBridgeConfig::from_env(Vec::new(), "qexed.bridge.Main");
        assert_eq!(config.java, PathBuf::from("C:/fake/java.exe"));
        match previous {
            Some(value) => unsafe { std::env::set_var(ENV_JAVA, value) },
            None => unsafe { std::env::remove_var(ENV_JAVA) },
        }
    }

    #[test]
    fn with_jvm_args_appends() {
        let config = JvmBridgeConfig::from_env(Vec::new(), "qexed.bridge.Main")
            .with_jvm_args(["-Xmx256m".to_string()]);
        assert_eq!(config.extra_jvm_args, ["-Xmx256m"]);
    }
}
