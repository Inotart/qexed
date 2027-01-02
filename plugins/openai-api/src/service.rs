//! 独立 `tokio` 后台运行时与异步请求队列。
//!
//! 所有 HTTP 请求均运行于专用后台线程上的 `tokio` 运行时；`qexed_native_call`
//! 只做 JSON 解析、入队与结果查表，绝不等待网络、绝不阻塞游戏 tick 或 Configuration。

use std::collections::{BTreeMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_openai::Client;
use async_openai::config::OpenAIConfig;
use async_openai::error::OpenAIError;
use qexed_native_abi::{LOG_LEVEL_DEBUG, LOG_LEVEL_INFO, LOG_LEVEL_WARN, NativeHostApi, NativeHostLogFn};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::{Semaphore, mpsc};

use crate::config::{ConfigEventCache, OpenAiConfig as PluginConfig, QUEUE_CAPACITY, redact};
use crate::protocol::{
    Protocol, RequestSpec, ResponseFrame, chat_result, decisions_result, responses_result,
};

const EVENT_HISTORY_CAP: usize = 128;

/// 仅保留 `log` 函数指针的可跨线程句柄（`NativeHostApi` 因裸指针而非 `Send`）。
#[derive(Clone, Copy)]
struct HostLogger(Option<NativeHostLogFn>);

impl HostLogger {
    fn from_api(api: &NativeHostApi) -> Self {
        Self(api.log)
    }

    fn log(self, level: u8, text: &str) {
        if let Some(log_fn) = self.0 {
            unsafe { log_fn(level, text.as_ptr(), text.len()) };
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Stats {
    pub in_flight: usize,
    pub queued: usize,
    pub completed: usize,
    pub errors: usize,
    pub max_concurrent_requests: usize,
    pub config_loaded: bool,
    pub configured: bool,
}

impl Default for Stats {
    fn default() -> Self {
        Self {
            in_flight: 0,
            queued: 0,
            completed: 0,
            errors: 0,
            max_concurrent_requests: PluginConfig::default().max_concurrent_requests,
            config_loaded: false,
            configured: false,
        }
    }
}

struct ClientState {
    config: PluginConfig,
    client: Client<OpenAIConfig>,
    semaphore: Arc<Semaphore>,
}

pub struct Job {
    pub request_id: String,
    pub spec: RequestSpec,
    pub config: PluginConfig,
    pub timeout_secs: u64,
}

enum Command {
    Configure(PluginConfig),
    Job(Job),
    Shutdown,
}

#[derive(Deserialize)]
struct RequestIdQuery {
    request_id: String,
}

/// 插件服务实例：后台线程 + 有界队列 + 结果表（无网络等待的同步接口）。
pub struct OpenAiService {
    host_api: NativeHostApi,
    pub config_cache: ConfigEventCache,
    config: Mutex<PluginConfig>,
    config_loaded: AtomicBool,
    tx: mpsc::Sender<Command>,
    results: Arc<Mutex<BTreeMap<String, ResponseFrame>>>,
    events: Arc<Mutex<VecDeque<ResponseFrame>>>,
    stats: Arc<Mutex<Stats>>,
    next_id: AtomicU64,
    shutdown: Arc<AtomicBool>,
}

impl OpenAiService {
    pub fn new(host_api: NativeHostApi, id: &str) -> Self {
        let (tx, mut rx) = mpsc::channel::<Command>(QUEUE_CAPACITY);
        let results: Arc<Mutex<BTreeMap<String, ResponseFrame>>> =
            Arc::new(Mutex::new(BTreeMap::new()));
        let events = Arc::new(Mutex::new(VecDeque::new()));
        let stats = Arc::new(Mutex::new(Stats::default()));
        let shutdown = Arc::new(AtomicBool::new(false));

        let (tx_results, tx_events, tx_stats, tx_shutdown) =
            (Arc::clone(&results), Arc::clone(&events), Arc::clone(&stats), Arc::clone(&shutdown));
        let logger = HostLogger::from_api(&host_api);
        let spawned = std::thread::Builder::new()
            .name("qexed-openai-rt".to_string())
            .spawn(move || {
                let runtime = tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(2)
                    .enable_all()
                    .build();
                let Ok(runtime) = runtime else {
                    tx_shutdown.store(true, Ordering::Release);
                    return;
                };
                runtime.block_on(async move {
                    let mut state: Option<Arc<ClientState>> = None;
                    while let Some(cmd) = rx.recv().await {
                        match cmd {
                            Command::Configure(config) => {
                                if let Some(created) = build_client_state(&config) {
                                    state = Some(Arc::new(created));
                                }
                            }
                            Command::Job(job) => {
                                let current = state.clone();
                                let job_key = job.config.api_key.clone();
                                let (res, ev, st) =
                                    (Arc::clone(&tx_results), Arc::clone(&tx_events), Arc::clone(&tx_stats));
                                tokio::spawn(async move {
                                    let frame = execute_job(job, current, &st).await;
                                    let serialized = frame.to_vec();
                                    let safe = redact(&String::from_utf8_lossy(&serialized), &job_key);
                                    res.lock()
                                        .unwrap_or_else(|err| err.into_inner())
                                        .insert(frame.request_id.clone(), frame.clone());
                                    {
                                        let mut history = ev.lock().unwrap_or_else(|err| err.into_inner());
                                        if history.len() >= EVENT_HISTORY_CAP {
                                            history.pop_front();
                                        }
                                        history.push_back(frame);
                                    }
                                    logger.log(LOG_LEVEL_INFO, &safe);
                                });
                            }
                            Command::Shutdown => break,
                        }
                    }
                });
                runtime.shutdown_background();
                tx_shutdown.store(true, Ordering::Release);
            });

        if spawned.is_err() {
            shutdown.store(true, Ordering::Release);
        }

        Self {
            host_api,
            config_cache: ConfigEventCache::new(id),
            config: Mutex::new(PluginConfig::default()),
            config_loaded: AtomicBool::new(false),
            tx,
            results,
            events,
            stats,
            next_id: AtomicU64::new(1),
            shutdown,
        }
    }

    fn log(&self, level: u8, text: &str) {
        let key = self.config.lock().unwrap_or_else(|err| err.into_inner()).api_key.clone();
        let safe = redact(text, &key);
        unsafe { self.host_api.log(level, &safe) };
    }

    /// 应用核心 `PluginConfigRead` 注入的规范化 JSON 并重建后台客户端。
    pub fn apply_core_config_json(&self, json: &str) -> Result<(), String> {
        let config = PluginConfig::from_core_json(json)?;
        self.apply_config(config);
        Ok(())
    }

    pub fn apply_config(&self, config: PluginConfig) {
        *self.config.lock().unwrap_or_else(|err| err.into_inner()) = config.clone();
        self.config_loaded.store(true, Ordering::Release);
        {
            let mut stats = self.stats.lock().unwrap_or_else(|err| err.into_inner());
            stats.config_loaded = true;
            stats.configured = config.is_configured();
            stats.max_concurrent_requests = config.max_concurrent_requests;
        }
        if let Err(err) = self.tx.try_send(Command::Configure(config)) {
            self.log(LOG_LEVEL_WARN, &format!("[openai-api] configure rejected: {err}"));
        }
    }

    /// 提交异步请求，立即返回 `queued` 帧（含 `request_id`）。
    pub fn submit(&self, req_json: &[u8]) -> ResponseFrame {
        let spec: RequestSpec = match serde_json::from_slice(req_json) {
            Ok(spec) => spec,
            Err(err) => {
                return ResponseFrame::failed(
                    None,
                    "req-invalid",
                    "invalid_request",
                    format!("[openai-api] invalid openai_request JSON: {err}"),
                );
            }
        };
        let id = format!("req-{}", self.next_id.fetch_add(1, Ordering::Relaxed));
        let config = self.config.lock().unwrap_or_else(|err| err.into_inner()).clone();
        let timeout_secs = spec.timeout_secs.unwrap_or(config.timeout_secs).clamp(1, 600);
        let job = Job {
            request_id: id.clone(),
            spec: spec.clone(),
            config,
            timeout_secs,
        };

        self.results
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .insert(id.clone(), ResponseFrame::pending(Some(spec.protocol), &id));
        {
            let mut stats = self.stats.lock().unwrap_or_else(|err| err.into_inner());
            stats.queued += 1;
        }

        match self.tx.try_send(Command::Job(job)) {
            Ok(()) => {
                self.log(
                    LOG_LEVEL_DEBUG,
                    &format!(
                        "[openai-api] enqueued {} -> {}",
                        spec.protocol.as_str(),
                        spec.protocol.endpoint()
                    ),
                );
                ResponseFrame::queued(spec.protocol, id)
            }
            Err(err) => {
                self.results
                    .lock()
                    .unwrap_or_else(|err| err.into_inner())
                    .remove(&id);
                let mut stats = self.stats.lock().unwrap_or_else(|err| err.into_inner());
                stats.queued = stats.queued.saturating_sub(1);
                let (code, msg) = if matches!(err, mpsc::error::TrySendError::Closed(_)) {
                    ("shutdown", "[openai-api] background worker is not running")
                } else {
                    ("queue_full", "[openai-api] request queue is full")
                };
                ResponseFrame::failed(Some(spec.protocol), id, code, msg)
            }
        }
    }

    fn lookup(&self, req_json: &[u8], remove: bool) -> ResponseFrame {
        let query: RequestIdQuery = match serde_json::from_slice(req_json) {
            Ok(query) => query,
            Err(err) => {
                return ResponseFrame::failed(
                    None,
                    "req-invalid",
                    "invalid_request",
                    format!("[openai-api] invalid request_id JSON: {err}"),
                );
            }
        };
        let mut map = self.results.lock().unwrap_or_else(|err| err.into_inner());
        let found = if remove {
            map.remove(&query.request_id)
        } else {
            map.get(&query.request_id).cloned()
        };
        found.unwrap_or_else(|| {
            ResponseFrame::failed(
                None,
                query.request_id,
                "unknown_request",
                "[openai-api] unknown request_id",
            )
        })
    }

    pub fn poll(&self, req_json: &[u8]) -> ResponseFrame {
        self.lookup(req_json, false)
    }

    pub fn take(&self, req_json: &[u8]) -> ResponseFrame {
        self.lookup(req_json, true)
    }

    pub fn drain_events(&self) -> Value {
        let mut history = self.events.lock().unwrap_or_else(|err| err.into_inner());
        let frames: Vec<ResponseFrame> = history.drain(..).collect();
        json!({ "events": frames })
    }

    pub fn stats(&self) -> Value {
        let stats = *self.stats.lock().unwrap_or_else(|err| err.into_inner());
        json!({
            "config_loaded": stats.config_loaded,
            "configured": stats.configured,
            "max_concurrent_requests": stats.max_concurrent_requests,
            "in_flight": stats.in_flight,
            "queued": stats.queued,
            "completed": stats.completed,
            "errors": stats.errors,
        })
    }

    pub fn is_shutdown(&self) -> bool {
        self.shutdown.load(Ordering::Acquire)
    }

    /// 停止后台线程；正常情况在 1 秒内完成，避免 DLL 卸载时仍有活跃线程。
    pub fn shutdown(&self) {
        let _ = self.tx.try_send(Command::Shutdown);
        let deadline = std::time::Instant::now() + Duration::from_millis(1000);
        while !self.is_shutdown() && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

fn build_client_state(config: &PluginConfig) -> Option<ClientState> {
    let http = reqwest::Client::builder()
        .timeout(Duration::from_secs(config.timeout_secs))
        .build()
        .ok()?;
    let openai_config = OpenAIConfig::new()
        .with_api_base(&config.api_base)
        .with_api_key(&config.api_key);
    let client = Client::build(http, openai_config);
    Some(ClientState {
        config: config.clone(),
        client,
        semaphore: Arc::new(Semaphore::new(config.max_concurrent_requests)),
    })
}

struct InFlightGuard(Arc<Mutex<Stats>>);

impl Drop for InFlightGuard {
    fn drop(&mut self) {
        let mut st = self.0.lock().unwrap_or_else(|err| err.into_inner());
        st.in_flight = st.in_flight.saturating_sub(1);
    }
}

async fn execute_job(
    job: Job,
    state: Option<Arc<ClientState>>,
    stats: &Arc<Mutex<Stats>>,
) -> ResponseFrame {
    let Some(state) = state.filter(|_| job.config.is_configured()) else {
        {
            let mut st = stats.lock().unwrap_or_else(|err| err.into_inner());
            st.queued = st.queued.saturating_sub(1);
            st.errors += 1;
        }
        return ResponseFrame::failed(
            Some(job.spec.protocol),
            job.request_id,
            "not_configured",
            "[openai-api] core PluginConfigRead not injected or api_key empty; no HTTP request sent",
        );
    };

    let timeout = Duration::from_secs(job.timeout_secs);
    let result = tokio::time::timeout(timeout, async {
        let _permit = match state.semaphore.acquire().await {
            Ok(permit) => permit,
            Err(_) => {
                return Err(("shutdown", "[openai-api] service shutting down".to_string()));
            }
        };
        let _guard = InFlightGuard(Arc::clone(stats));
        {
            let mut st = stats.lock().unwrap_or_else(|err| err.into_inner());
            st.in_flight += 1;
        }
        let dispatch = async {
            match job.spec.protocol {
                Protocol::Chat => {
                    let req = job
                        .spec
                        .chat_request(&state.config.model)
                        .map_err(|msg| ("invalid_request", msg))?;
                    let resp = state
                        .client
                        .chat()
                        .create(req)
                        .await
                        .map_err(|err| classify_api_error(&err))?;
                    Ok(chat_result(&resp))
                }
                Protocol::Responses => {
                    let req = job
                        .spec
                        .responses_request(&state.config.model)
                        .map_err(|msg| ("invalid_request", msg))?;
                    let resp = state
                        .client
                        .responses()
                        .create(req)
                        .await
                        .map_err(|err| classify_api_error(&err))?;
                    Ok(responses_result(&resp))
                }
                Protocol::Decisions => {
                    let req = job
                        .spec
                        .decisions_request(&state.config.model)
                        .map_err(|msg| ("invalid_request", msg))?;
                    let resp = state
                        .client
                        .decisions()
                        .create(req)
                        .await
                        .map_err(|err| classify_api_error(&err))?;
                    Ok(decisions_result(&resp))
                }
            }
        };
        dispatch.await
    })
    .await;

    let mut st = stats.lock().unwrap_or_else(|err| err.into_inner());
    st.queued = st.queued.saturating_sub(1);
    match result {
        Ok(Ok(value)) => {
            st.completed += 1;
            ResponseFrame::completed(job.spec.protocol, job.request_id, value)
        }
        Ok(Err((code, message))) => {
            st.errors += 1;
            ResponseFrame::failed(
                Some(job.spec.protocol),
                job.request_id,
                code,
                redact(&message, &job.config.api_key),
            )
        }
        Err(_) => {
            st.errors += 1;
            ResponseFrame::failed(
                Some(job.spec.protocol),
                job.request_id,
                "timeout",
                format!("[openai-api] request timed out after {timeout:?}"),
            )
        }
    }
}

fn classify_api_error(err: &OpenAIError) -> (&'static str, String) {
    match err {
        OpenAIError::Reqwest(req_err) if req_err.is_timeout() => {
            ("timeout", format!("[openai-api] HTTP timeout: {req_err}"))
        }
        OpenAIError::InvalidArgument(msg) => ("invalid_request", format!("[openai-api] {msg}")),
        _ => ("http_error", format!("[openai-api] API error: {err}")),
    }
}
