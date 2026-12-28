//! JVM 子进程客户端：按帧协议 v1 管理独立桥进程。
//!
//! - 子进程 `stdin`/`stdout` 仅承载帧，`stderr` 由独立读线程转为 `log::warn!`；
//! - 单在途请求串行，带超时；超时或异常退出后杀掉子进程，并在下次请求自动重启；
//! - 所有错误收敛为 `Result::Err(String)`，JVM 崩溃/OOM 不拖垮宿主；
//! - **不加载任何 JVM/JNI 库到宿主进程**。

use std::io::{BufRead, BufReader, BufWriter};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStderr, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard, RwLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::config::{BridgeLaunch, plugins_dir, resolve_launch};
use crate::protocol::{
    STATUS_PUSH, decode_method_list, decode_process_response, decode_push_event,
    encode_call_request, encode_describe_request, encode_notify_request, encode_ping_request,
    encode_shutdown_request, read_process_frame, write_process_frame,
};

/// 单次请求默认超时（30 s）。
pub const DEFAULT_TIMEOUT_MS: u64 = 30_000;
/// 覆盖单次请求超时的环境变量（毫秒）。
pub const DEFAULT_TIMEOUT_MS_ENV: &str = "QEXED_BUKKIT_BRIDGE_TIMEOUT_MS";

/// JVM 桥子进程配置。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JvmBridgeConfig {
    /// 启动方式（可执行文件 / `java -cp` / `java -jar`）。
    pub launch: BridgeLaunch,
    /// 插件 jar 目录（以 `--plugins` 传递）。
    pub plugins_dir: PathBuf,
    /// 追加的命令行参数（可执行文件模式下 `--plugins` 之前传入）。
    pub extra_args: Vec<String>,
}

impl JvmBridgeConfig {
    /// 按配置构造。
    #[must_use]
    pub fn new(launch: BridgeLaunch, plugins_dir: PathBuf) -> Self {
        Self {
            launch,
            plugins_dir,
            extra_args: Vec::new(),
        }
    }

    /// 从 `<QEXED_ROOT>` 解析启动配置。
    #[must_use]
    pub fn from_root(root: &Path) -> Self {
        Self::new(resolve_launch(root), plugins_dir(root))
    }

    fn apply_command(&self, command: &mut Command) {
        match &self.launch {
            BridgeLaunch::Executable(_) => {
                command.args(&self.extra_args);
            }
            BridgeLaunch::Java {
                classpath,
                main_class,
                extra_jvm_args,
                ..
            } => {
                match std::env::join_paths(classpath) {
                    Ok(paths) => {
                        command.arg("-cp").arg(paths);
                        command.args(extra_jvm_args);
                        command.arg(main_class);
                    }
                    Err(err) => {
                        log::warn!("qexed_bukkit_host invalid classpath: {err}");
                        command.arg("-cp").arg("");
                        command.args(extra_jvm_args);
                        command.arg(main_class);
                    }
                }
            }
            BridgeLaunch::JavaJar {
                extra_jvm_args,
                jar,
                ..
            } => {
                command.arg("-jar").arg(jar);
                command.args(extra_jvm_args);
            }
        }
        command.arg("--plugins").arg(&self.plugins_dir);
    }
}

/// 子进程主动推送事件的宿主回调（在调用方线程执行，不得回调同一 [`JvmBridgeProcess`]）。
pub type PushHandler = Arc<dyn Fn(&str, &[u8]) + Send + Sync>;

struct JvmProcessHandle {
    child: Child,
    stdin: BufWriter<ChildStdin>,
    frames: Receiver<Result<Vec<u8>, String>>,
    reader: Option<JoinHandle<()>>,
    stderr_reader: Option<JoinHandle<()>>,
}

fn spawn_stderr_logger(stderr: ChildStderr) -> Option<JoinHandle<()>> {
    std::thread::Builder::new()
        .name("qexed-bukkit-bridge-stderr".to_string())
        .spawn(move || {
            let reader = BufReader::new(stderr);
            for line in reader.lines().map_while(Result::ok) {
                log::warn!("qexed_bukkit_host stderr: {line}");
            }
        })
        .ok()
}

impl JvmProcessHandle {
    fn spawn(config: &JvmBridgeConfig) -> Result<Self, String> {
        let mut command = Command::new(match &config.launch {
            BridgeLaunch::Executable(path) => path.clone(),
            BridgeLaunch::Java { java, .. } | BridgeLaunch::JavaJar { java, .. } => java.clone(),
        });
        config.apply_command(&mut command);
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = command.spawn().map_err(|err| {
            format!(
                "spawn `{}`: {err}",
                config.launch.describe()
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
        let stderr = child.stderr.take();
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
        let stderr_reader = stderr.and_then(spawn_stderr_logger);
        Ok(Self {
            child,
            stdin: BufWriter::new(stdin),
            frames,
            reader: Some(reader),
            stderr_reader,
        })
    }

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
                return Err(format!("JVM bridge timed out after {} ms", timeout.as_millis()));
            };
            if remaining.is_zero() {
                return Err(format!("JVM bridge timed out after {} ms", timeout.as_millis()));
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
                    return Err(format!("JVM bridge timed out after {} ms", timeout.as_millis()));
                }
                Err(RecvTimeoutError::Disconnected) => {
                    return Err("JVM bridge closed stdout".to_string());
                }
            }
        }
    }

    fn wait_exit(&mut self, timeout: Duration) {
        let deadline = Instant::now() + timeout;
        loop {
            match self.child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(10));
                }
                _ => {
                    let _ = self.child.kill();
                    let _ = self.child.wait();
                    break;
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
        if let Some(stderr_reader) = self.stderr_reader.take() {
            let _ = stderr_reader.join();
        }
    }
}

#[derive(Default)]
struct ClientState {
    process: Option<JvmProcessHandle>,
    next_seq: u32,
    methods: Option<Vec<String>>,
    /// 子进程崩溃/超时累计次数（宿主可观测，不阻断宿主）。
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

/// JVM 桥子进程客户端（串行化单在途请求；超时/崩溃后自动重启）。
pub struct JvmBridgeProcess {
    config: JvmBridgeConfig,
    timeout: Duration,
    state: Mutex<ClientState>,
    event_handler: RwLock<Option<PushHandler>>,
}

impl std::fmt::Debug for JvmBridgeProcess {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("JvmBridgeProcess")
            .field("config", &self.config)
            .field("timeout", &self.timeout)
            .finish_non_exhaustive()
    }
}

impl JvmBridgeProcess {
    /// 按配置创建客户端（子进程在首次请求时惰性启动）。
    #[must_use]
    pub fn new(config: JvmBridgeConfig) -> Self {
        let timeout = std::env::var(DEFAULT_TIMEOUT_MS_ENV)
            .ok()
            .and_then(|value| value.trim().parse::<u64>().ok())
            .filter(|value| *value > 0)
            .map(Duration::from_millis)
            .unwrap_or_else(|| Duration::from_millis(DEFAULT_TIMEOUT_MS));
        Self {
            config,
            timeout,
            state: Mutex::new(ClientState::default()),
            event_handler: RwLock::new(None),
        }
    }

    /// 覆盖单次请求超时。
    #[must_use]
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout.max(Duration::from_millis(1));
        self
    }

    /// 当前单次请求超时。
    #[must_use]
    pub const fn timeout(&self) -> Duration {
        self.timeout
    }

    /// 配置。
    #[must_use]
    pub const fn config(&self) -> &JvmBridgeConfig {
        &self.config
    }

    /// 当前子进程 PID（未启动时返回 `None`）。
    #[must_use]
    pub fn child_id(&self) -> Option<u32> {
        self.state
            .lock()
            .ok()
            .and_then(|state| state.process.as_ref().map(|process| process.child.id()))
    }

    /// 子进程累计崩溃/超时次数。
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

    /// 注册 `STATUS_PUSH` 推送事件处理器。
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

    /// 主动健康检查：发现已退出的子进程时立即回收并累计崩溃计数。
    #[must_use]
    pub fn check_health(&self) -> bool {
        let mut state = self.lock_state();
        let Some(process) = state.process.as_mut() else {
            return true;
        };
        match process.child.try_wait() {
            Ok(None) => true,
            Ok(Some(status)) => {
                state.process = None;
                state.methods = None;
                state.crash_count += 1;
                state.last_error = Some(format!("JVM bridge exited with {status}"));
                log::warn!("qexed_bukkit_host JVM bridge exited: {status}; will restart on demand");
                false
            }
            Err(err) => {
                state.process = None;
                state.methods = None;
                state.crash_count += 1;
                state.last_error = Some(format!("JVM bridge wait failed: {err}"));
                false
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
                match JvmProcessHandle::spawn(&self.config) {
                    Ok(handle) => state.process = Some(handle),
                    Err(err) => {
                        state.last_error = Some(err.clone());
                        log::warn!("qexed_bukkit_host bridge spawn failed: {err}");
                        return Err(err);
                    }
                }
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
                    log::warn!("qexed_bukkit_host bridge request failed: {err}");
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
        state.methods = None;
        let seq = state.allocate_seq();
        let payload = encode_shutdown_request(seq);
        let mut pushes = Vec::new();
        let shutdown_timeout = self.timeout.min(Duration::from_secs(2));
        if let Err(err) = process.request(seq, &payload, shutdown_timeout, &mut pushes) {
            log::debug!("qexed_bukkit_host shutdown frame failed: {err}");
        }
        process.wait_exit(Duration::from_secs(2));
        drop(process);
        drop(state);
        self.dispatch_pushes(pushes);
    }

    /// 重启子进程（用于 `notify("reload")`）：先 Shutdown，下次请求惰性重启。
    pub fn restart(&self) {
        self.shutdown();
    }

    /// 协商桥提供的方法列表（op `Describe`；结果缓存，进程重启后失效）。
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

    /// 调用扩展方法（op `Call`）。
    pub fn call(&self, method: &str, payload: &[u8]) -> Result<Vec<u8>, String> {
        self.send(|seq| encode_call_request(seq, method, payload))
    }

    /// 向进程推送命名通知（op `Notify`，一次往返确认）。
    pub fn notify(&self, event: &str, payload: &[u8]) -> Result<(), String> {
        self.send(|seq| encode_notify_request(seq, event, payload))
            .map(|_| ())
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
    use crate::config::DEFAULT_MAIN_CLASS;

    #[test]
    fn config_from_root_builds_java_launch() {
        let config = JvmBridgeConfig::from_root(Path::new("D:/nonexistent-qexed"));
        match config.launch {
            BridgeLaunch::Java {
                classpath,
                main_class,
                ..
            } => {
                assert_eq!(main_class, DEFAULT_MAIN_CLASS);
                assert_eq!(
                    classpath,
                    [PathBuf::from("D:/nonexistent-qexed/plugins/bukkit-bridge/build/classes")]
                );
            }
            other => panic!("unexpected launch: {other:?}"),
        }
        assert_eq!(
            config.plugins_dir,
            PathBuf::from("D:/nonexistent-qexed/plugins/bukkit-bridge/plugins")
        );
    }

    #[test]
    fn missing_jvm_returns_error_without_panicking() {
        let config = JvmBridgeConfig::new(
            BridgeLaunch::Executable(PathBuf::from("D:/nonexistent-qexed/bridge.exe")),
            PathBuf::from("D:/nonexistent-qexed/plugins"),
        );
        let process = JvmBridgeProcess::new(config).with_timeout(Duration::from_millis(200));
        assert!(process.ping().is_err());
        assert!(process.last_error().is_some());
        assert!(process.check_health());
        assert_eq!(process.child_id(), None);
        process.shutdown();
    }
}
