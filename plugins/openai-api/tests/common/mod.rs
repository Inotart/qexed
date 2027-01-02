//! 集成测试公共夹具：本地 mock HTTP server（不访问外网）与真实 cdylib ABI 宿主。
#![allow(dead_code)]

use std::ffi::c_void;
use std::net::{SocketAddr, TcpListener};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use tokio::io::{AsyncReadExt, AsyncWriteExt};

use libloading::Library;
use qexed_native_abi::{
    NATIVE_ABI_VERSION, NativeAbiVersionFn, NativeCallFn, NativeCreateFn, NativeDescribeFn,
    NativeDestroyFn, NativeHostApi, NativeLifecycleFn, call_output_two_phase, describe_strings,
};

pub const PLUGIN_ID: &str = "qexed.openai.api";
pub const CONFIG_NAME: &str = "openai";

static LOG_LINES: OnceLock<Mutex<Vec<String>>> = OnceLock::new();

fn log_lines() -> &'static Mutex<Vec<String>> {
    LOG_LINES.get_or_init(|| Mutex::new(Vec::new()))
}

pub fn captured_logs() -> Vec<String> {
    log_lines().lock().unwrap_or_else(|e| e.into_inner()).clone()
}

unsafe extern "C" fn host_log(_level: u8, ptr: *const u8, len: usize) {
    if ptr.is_null() || len == 0 {
        return;
    }
    let text = unsafe { std::str::from_utf8(std::slice::from_raw_parts(ptr, len)) }
        .unwrap_or_default()
        .to_string();
    log_lines()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(text);
}

#[derive(Debug, Clone)]
pub struct RecordedRequest {
    pub method: String,
    pub path: String,
    pub body: String,
    pub authorization: Option<String>,
}

#[derive(Debug, Clone)]
pub struct MockResponse {
    pub status: u16,
    pub body: String,
    pub delay: Duration,
}

impl MockResponse {
    pub fn ok(body: impl Into<String>) -> Self {
        Self {
            status: 200,
            body: body.into(),
            delay: Duration::ZERO,
        }
    }
}

pub struct MockServer {
    pub base_url: String,
    pub addr: SocketAddr,
    records: Arc<Mutex<Vec<RecordedRequest>>>,
    active: Arc<AtomicUsize>,
    max_active: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl MockServer {
    pub fn start<F>(handler: F) -> Self
    where
        F: Fn(&RecordedRequest) -> MockResponse + Send + Sync + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind local mock server");
        listener.set_nonblocking(true).expect("set nonblocking");
        let addr = listener.local_addr().expect("local addr");
        let records = Arc::new(Mutex::new(Vec::new()));
        let active = Arc::new(AtomicUsize::new(0));
        let max_active = Arc::new(AtomicUsize::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let handler = Arc::new(handler);
        let (rec, act, max, stp) = (
            Arc::clone(&records),
            Arc::clone(&active),
            Arc::clone(&max_active),
            Arc::clone(&stop),
        );
        let thread = std::thread::Builder::new()
            .name("qexed-openai-mock-http".into())
            .spawn(move || {
                let rt = tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(4)
                    .enable_all()
                    .build()
                    .expect("tokio runtime for mock");
                rt.block_on(async move {
                    let listener = tokio::net::TcpListener::from_std(listener).expect("tokio listener");
                    while !stp.load(Ordering::Acquire) {
                        let accepted =
                            tokio::time::timeout(Duration::from_millis(50), listener.accept()).await;
                        let Ok(Ok((stream, _))) = accepted else {
                            continue;
                        };
                        let (rec, act, max, handler) =
                            (Arc::clone(&rec), Arc::clone(&act), Arc::clone(&max), Arc::clone(&handler));
                        tokio::spawn(async move {
                            let now = act.fetch_add(1, Ordering::AcqRel) + 1;
                            max.fetch_max(now, Ordering::AcqRel);
                            let _guard = ActiveGuard(act);
                            let mut stream = stream;
                            if let Some(record) = read_request(&mut stream).await {
                                let response = handler(&record);
                                if !response.delay.is_zero() {
                                    tokio::time::sleep(response.delay).await;
                                }
                                rec.lock()
                                    .unwrap_or_else(|e| e.into_inner())
                                    .push(record);
                                let _ = write_response(&mut stream, response).await;
                            }
                        });
                    }
                });
                rt.shutdown_background();
            })
            .expect("spawn mock server thread");

        Self {
            base_url: format!("http://127.0.0.1:{}/v1", addr.port()),
            addr,
            records,
            active,
            max_active,
            stop,
            thread: Some(thread),
        }
    }

    pub fn records(&self) -> Vec<RecordedRequest> {
        self.records.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn max_active(&self) -> usize {
        self.max_active.load(Ordering::Acquire)
    }

    pub fn active(&self) -> usize {
        self.active.load(Ordering::Acquire)
    }
}

impl Drop for MockServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct ActiveGuard(Arc<AtomicUsize>);

impl Drop for ActiveGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

async fn read_request(stream: &mut tokio::net::TcpStream) -> Option<RecordedRequest> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let header_end = loop {
        let read = tokio::time::timeout(Duration::from_secs(5), stream.read(&mut chunk))
            .await
            .ok()?
            .ok()?;
        if read == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..read]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos + 4;
        }
        if buf.len() > 1024 * 1024 {
            return None;
        }
    };
    let headers = String::from_utf8_lossy(&buf[..header_end]).to_string();
    let mut lines = headers.lines();
    let request_line = lines.next()?;
    let mut parts = request_line.split_whitespace();
    let method = parts.next()?.to_string();
    let path = parts.next()?.to_string();
    let mut content_length = 0usize;
    let mut authorization = None;
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            if name.eq_ignore_ascii_case("content-length") {
                content_length = value.trim().parse().unwrap_or(0);
            } else if name.eq_ignore_ascii_case("authorization") {
                authorization = Some(value.trim().to_string());
            }
        }
    }
    while buf.len() - header_end < content_length {
        let read = tokio::time::timeout(Duration::from_secs(5), stream.read(&mut chunk))
            .await
            .ok()?
            .ok()?;
        if read == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..read]);
    }
    let body = String::from_utf8_lossy(&buf[header_end..header_end + content_length]).to_string();
    Some(RecordedRequest {
        method,
        path,
        body,
        authorization,
    })
}

async fn write_response(
    stream: &mut tokio::net::TcpStream,
    response: MockResponse,
) -> std::io::Result<()> {
    let reason = if response.status == 200 {
        "OK"
    } else if response.status == 500 {
        "Internal Server Error"
    } else {
        "Error"
    };
    let header = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        response.status,
        reason,
        response.body.len()
    );
    stream.write_all(header.as_bytes()).await?;
    stream.write_all(response.body.as_bytes()).await?;
    stream.flush().await
}

fn library_path() -> PathBuf {
    let file = format!(
        "{}qexed_openai_api{}",
        std::env::consts::DLL_PREFIX,
        std::env::consts::DLL_SUFFIX
    );
    let mut dirs = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(deps) = exe.parent()
        && let Some(target_debug) = deps.parent()
    {
        dirs.push(target_debug.to_path_buf());
        if let Some(target) = target_debug.parent() {
            dirs.push(target.join("release"));
        }
    }
    if let Ok(target) = std::env::var("CARGO_TARGET_DIR") {
        dirs.push(PathBuf::from(target).join("debug"));
    }
    dirs.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/debug"));
    for dir in dirs {
        let candidate = dir.join(&file);
        if candidate.is_file() {
            return candidate;
        }
    }
    panic!("compiled cdylib not found: {file}");
}

pub struct HostHarness {
    _library: Library,
    handle: *mut c_void,
    call: NativeCallFn,
    _destroy: NativeDestroyFn,
    on_config_read: unsafe extern "C" fn(
        *mut c_void,
        *const u8,
        usize,
        *const u8,
        usize,
        *const u8,
        usize,
        *const u8,
        usize,
    ) -> i32,
}

impl HostHarness {
    pub fn new() -> Self {
        unsafe {
            let library = Library::new(library_path()).expect("load compiled cdylib");
            fn sym<T: Copy>(library: &Library, name: &str) -> T {
                *unsafe { library.get::<T>(name.as_bytes()) }
                    .unwrap_or_else(|err| panic!("missing symbol `{name}`: {err}"))
            }
            let abi_version: NativeAbiVersionFn = sym(&library, "qexed_native_abi_version");
            let describe: NativeDescribeFn = sym(&library, "qexed_native_describe");
            let create: NativeCreateFn = sym(&library, "qexed_native_create");
            let register: NativeLifecycleFn = sym(&library, "qexed_native_register");
            let enable: NativeLifecycleFn = sym(&library, "qexed_native_enable");
            let call: NativeCallFn = sym(&library, "qexed_native_call");
            let destroy: NativeDestroyFn = sym(&library, "qexed_native_destroy");
            let on_config_read = sym(&library, "qexed_native_on_config_read");
            assert_eq!(abi_version(), NATIVE_ABI_VERSION);
            assert_eq!(
                describe_strings(&describe()),
                Some((PLUGIN_ID, "0.1.0"))
            );

            let mut api = NativeHostApi::new(std::ptr::null_mut());
            api.log = Some(host_log);
            let handle = create(&api);
            assert!(!handle.is_null(), "create must return active handle");
            assert_eq!(register(handle), 0);
            assert_eq!(enable(handle), 0);
            Self {
                _library: library,
                handle,
                call,
                on_config_read,
                _destroy: destroy,
            }
        }
    }

    pub fn inject_config(&self, content: &str) {
        let plugin_id = PLUGIN_ID.as_bytes();
        let name = CONFIG_NAME.as_bytes();
        let content = content.as_bytes();
        let rc = unsafe {
            (self.on_config_read)(
                self.handle,
                plugin_id.as_ptr(),
                plugin_id.len(),
                name.as_ptr(),
                name.len(),
                content.as_ptr(),
                content.len(),
                std::ptr::null(),
                0,
            )
        };
        assert_eq!(rc, 0, "on_config_read must accept valid core event");
    }

    pub fn call(&self, method: &str, req: &[u8]) -> Vec<u8> {
        let result = unsafe {
            call_output_two_phase(|out, cap| {
                (self.call)(
                    self.handle,
                    method.as_ptr(),
                    method.len(),
                    req.as_ptr(),
                    req.len(),
                    out,
                    cap,
                )
            })
        };
        result.unwrap_or_else(|code| panic!("qexed_native_call({method}) failed: {code}"))
    }

    pub fn call_json(&self, method: &str, req: serde_json::Value) -> serde_json::Value {
        let bytes = self.call(method, &serde_json::to_vec(&req).unwrap());
        serde_json::from_slice(&bytes).unwrap_or_else(|err| {
            panic!("invalid JSON from {method}: {err}; raw={}", String::from_utf8_lossy(&bytes))
        })
    }

    pub fn poll_until_done(&self, request_id: &str, timeout: Duration) -> serde_json::Value {
        let deadline = Instant::now() + timeout;
        loop {
            let frame = self.call_json("openai_poll", serde_json::json!({"request_id": request_id}));
            let status = frame["status"].as_str().unwrap_or_default();
            if status == "completed" || status == "error" {
                return frame;
            }
            assert!(Instant::now() < deadline, "request {request_id} did not finish in {timeout:?}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Drop for HostHarness {
    fn drop(&mut self) {
        unsafe { (self._destroy)(self.handle) };
    }
}
