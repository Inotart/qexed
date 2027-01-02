//! 独立后台 `tokio` 运行时与异步请求队列。
//!
//! `qexed_native_call` 只做 JSON 解析与入队，立即返回含 `request_id` 的 `queued`
//! 帧；真正的连接获取、查询与事务全部在专用线程上的后台运行时执行，
//! 结果通过 `db_poll` / `db_take` / `db_events` 获取，绝不阻塞游戏 tick。

use std::collections::{BTreeMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use qexed_native_abi::{LOG_LEVEL_INFO, LOG_LEVEL_WARN, NativeHostApi, NativeHostLogFn};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::mpsc;

use crate::config::{ConfigEventCache, DatabaseConfig};
use crate::error::DatabaseError;
use crate::pool::{DatabasePool, PoolHealth};
use crate::spi::BackendRegistry;
use crate::store::{ResponseFrame, Status, StoreOp, sanitize_error};

const QUEUE_CAPACITY: usize = 256;
const RESULT_CAP: usize = 512;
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

#[derive(Debug, Clone, Copy, Default)]
pub struct Stats {
    pub config_loaded: bool,
    pub queued: usize,
    pub completed: usize,
    pub errors: usize,
    pub max_connections: usize,
}

struct Job {
    request_id: String,
    op: StoreOp,
}

enum Command {
    Configure(DatabaseConfig),
    Submit(Job),
    Shutdown,
}

#[derive(Deserialize)]
struct RequestIdQuery {
    request_id: String,
}

/// 插件服务实例：后台线程 + 有界队列 + 结果表（无阻塞等待的同步接口）。
pub struct DatabaseRuntime {
    host_api: NativeHostApi,
    pub config_cache: ConfigEventCache,
    config: Mutex<DatabaseConfig>,
    config_loaded: AtomicBool,
    registry: BackendRegistry,
    pool: Arc<Mutex<Option<Arc<DatabasePool>>>>,
    config_error: Arc<Mutex<Option<DatabaseError>>>,
    tx: mpsc::Sender<Command>,
    results: Arc<Mutex<BTreeMap<String, ResponseFrame>>>,
    events: Arc<Mutex<VecDeque<ResponseFrame>>>,
    stats: Arc<Mutex<Stats>>,
    next_id: AtomicU64,
    shutdown: Arc<AtomicBool>,
    /// 后台线程句柄；`destroy` 时必须等待其退出，避免 DLL 卸载后仍回调宿主。
    thread: Mutex<Option<std::thread::JoinHandle<()>>>,
}

impl DatabaseRuntime {
    #[must_use]
    pub fn new(host_api: NativeHostApi, id: &str, registry: BackendRegistry) -> Self {
        let (tx, mut rx) = mpsc::channel::<Command>(QUEUE_CAPACITY);
        let results: Arc<Mutex<BTreeMap<String, ResponseFrame>>> =
            Arc::new(Mutex::new(BTreeMap::new()));
        let events = Arc::new(Mutex::new(VecDeque::new()));
        let stats = Arc::new(Mutex::new(Stats::default()));
        let shutdown = Arc::new(AtomicBool::new(false));
        let pool: Arc<Mutex<Option<Arc<DatabasePool>>>> = Arc::new(Mutex::new(None));
        let config_error: Arc<Mutex<Option<DatabaseError>>> = Arc::new(Mutex::new(None));

        let (tx_results, tx_events, tx_stats, tx_shutdown, tx_pool, tx_config_error) = (
            Arc::clone(&results),
            Arc::clone(&events),
            Arc::clone(&stats),
            Arc::clone(&shutdown),
            Arc::clone(&pool),
            Arc::clone(&config_error),
        );
        let logger = HostLogger::from_api(&host_api);
        let rt_registry = registry.clone();
        let spawned = std::thread::Builder::new()
            .name("qexed-database-rt".to_string())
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
                    while let Some(cmd) = rx.recv().await {
                        match cmd {
                            Command::Configure(config) => {
                                let safe_url = crate::config::redact_url(&config.url);
                                match DatabasePool::open(config.clone(), &rt_registry).await {
                                    Ok(opened) => {
                                        *tx_config_error
                                            .lock()
                                            .unwrap_or_else(|e| e.into_inner()) = None;
                                        *tx_pool.lock().unwrap_or_else(|e| e.into_inner()) =
                                            Some(Arc::new(opened));
                                        logger.log(
                                            LOG_LEVEL_INFO,
                                            &format!("[database] pool opened ({safe_url})"),
                                        );
                                    }
                                    Err(err) => {
                                        let safe = sanitize_error(&err, &config);
                                        *tx_config_error
                                            .lock()
                                            .unwrap_or_else(|e| e.into_inner()) = Some(safe.clone());
                                        *tx_pool.lock().unwrap_or_else(|e| e.into_inner()) = None;
                                        logger.log(
                                            LOG_LEVEL_WARN,
                                            &format!("[database] pool unavailable: {safe}; using safe degradation"),
                                        );
                                    }
                                }
                            }
                            Command::Submit(job) => {
                                let current = tx_pool
                                    .lock()
                                    .unwrap_or_else(|e| e.into_inner())
                                    .clone();
                                let cfg_error = tx_config_error
                                    .lock()
                                    .unwrap_or_else(|e| e.into_inner())
                                    .clone();
                                let (res, ev, st) = (
                                    Arc::clone(&tx_results),
                                    Arc::clone(&tx_events),
                                    Arc::clone(&tx_stats),
                                );
                                let log = logger;
                                tokio::spawn(async move {
                                    let frame = execute_job(job, current, cfg_error).await;
                                    let status = frame.status;
                                    let serialized = frame.to_vec();
                                    let safe = String::from_utf8_lossy(&serialized).to_string();
                                    {
                                        let mut map = res.lock().unwrap_or_else(|e| e.into_inner());
                                        if map.len() >= RESULT_CAP
                                            && let Some(oldest) =
                                                map.first_key_value().map(|(k, _)| k.clone())
                                        {
                                            map.remove(&oldest);
                                        }
                                        map.insert(frame.request_id.clone(), frame.clone());
                                    }
                                    {
                                        let mut history = ev.lock().unwrap_or_else(|e| e.into_inner());
                                        if history.len() >= EVENT_HISTORY_CAP {
                                            history.pop_front();
                                        }
                                        history.push_back(frame);
                                    }
                                    {
                                        let mut statistics =
                                            st.lock().unwrap_or_else(|e| e.into_inner());
                                        statistics.queued = statistics.queued.saturating_sub(1);
                                        match status {
                                            Status::Completed => statistics.completed += 1,
                                            Status::Error => statistics.errors += 1,
                                            Status::Queued | Status::Pending => {}
                                        }
                                    }
                                    log.log(LOG_LEVEL_INFO, &safe);
                                });
                            }
                            Command::Shutdown => {
                                let taken = tx_pool.lock().unwrap_or_else(|e| e.into_inner()).take();
                                if let Some(p) = taken {
                                    let _ = p.close().await;
                                }
                                break;
                            }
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
            config: Mutex::new(DatabaseConfig::default()),
            config_loaded: AtomicBool::new(false),
            registry,
            pool,
            config_error,
            tx,
            results,
            events,
            stats,
            next_id: AtomicU64::new(1),
            shutdown,
            thread: Mutex::new(spawned.ok()),
        }
    }

    fn log(&self, level: u8, text: &str) {
        let safe = self.config.lock().unwrap_or_else(|e| e.into_inner()).redact(text);
        unsafe { self.host_api.log(level, &safe) };
    }

    /// 应用核心 `PluginConfigRead` 注入的规范化 JSON，并重建后台连接池。
    pub fn apply_core_config_json(&self, json: &str) -> Result<(), DatabaseError> {
        let config = DatabaseConfig::from_core_json(json)?;
        self.apply_config(config);
        Ok(())
    }

    pub fn apply_config(&self, config: DatabaseConfig) {
        *self.config.lock().unwrap_or_else(|e| e.into_inner()) = config.clone();
        self.config_loaded.store(true, Ordering::Release);
        {
            let mut stats = self.stats.lock().unwrap_or_else(|e| e.into_inner());
            stats.config_loaded = true;
            stats.max_connections = config.max_connections;
        }
        if let Err(err) = self.tx.try_send(Command::Configure(config)) {
            self.log(LOG_LEVEL_WARN, &format!("[database] configure rejected: {err}"));
        }
    }

    #[must_use]
    pub fn is_config_loaded(&self) -> bool {
        self.config_loaded.load(Ordering::Acquire)
    }

    #[must_use]
    pub fn last_config_error(&self) -> Option<DatabaseError> {
        self.config_error
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    #[must_use]
    pub fn registry(&self) -> &BackendRegistry {
        &self.registry
    }

    #[must_use]
    pub fn config(&self) -> DatabaseConfig {
        self.config.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// 提交异步操作，立即返回 `queued` 帧（含 `request_id`）。
    #[must_use]
    pub fn submit(&self, req_json: &[u8]) -> ResponseFrame {
        let op: StoreOp = match serde_json::from_slice(req_json) {
            Ok(op) => op,
            Err(err) => {
                return ResponseFrame::failed(
                    "req-invalid",
                    &DatabaseError::InvalidRequest(format!("invalid db_call JSON: {err}")),
                );
            }
        };
        if let Err(err) = op.validate() {
            return ResponseFrame::failed("req-invalid", &err);
        }
        let id = format!("db-{}", self.next_id.fetch_add(1, Ordering::Relaxed));
        match self.tx.try_send(Command::Submit(Job {
            request_id: id.clone(),
            op,
        })) {
            Ok(()) => {
                self.stats.lock().unwrap_or_else(|e| e.into_inner()).queued += 1;
                ResponseFrame::queued("db_call", id)
            }
            Err(mpsc::error::TrySendError::Full(_)) => {
                ResponseFrame::failed(id, &DatabaseError::QueueFull)
            }
            Err(mpsc::error::TrySendError::Closed(_)) => {
                ResponseFrame::failed(id, &DatabaseError::PoolClosed)
            }
        }
    }

    /// 查询请求状态；`consume == true` 时同时移除结果表记录。
    #[must_use]
    pub fn poll(&self, req_json: &[u8], consume: bool) -> ResponseFrame {
        let query: RequestIdQuery = match serde_json::from_slice(req_json) {
            Ok(q) => q,
            Err(_) => {
                return ResponseFrame::failed(
                    "req-invalid",
                    &DatabaseError::InvalidRequest("poll requires {\"request_id\": \"...\"}".into()),
                );
            }
        };
        let mut map = self.results.lock().unwrap_or_else(|e| e.into_inner());
        let frame = if consume {
            map.remove(&query.request_id)
        } else {
            map.get(&query.request_id).cloned()
        };
        match frame {
            Some(mut out) => {
                if consume {
                    out.op = None;
                }
                out
            }
            None => ResponseFrame::pending(query.request_id),
        }
    }

    /// 读取并清空事件队列（返回 JSON 数组字节）。
    #[must_use]
    pub fn drain_events(&self) -> Vec<u8> {
        let events = std::mem::take(&mut *self.events.lock().unwrap_or_else(|e| e.into_inner()));
        serde_json::to_vec(&events).unwrap_or_else(|_| b"[]".to_vec())
    }

    /// 脱敏后的统计与连接池健康快照。
    #[must_use]
    pub fn stats_json(&self) -> Vec<u8> {
        let cfg = self.config();
        let stats = *self.stats.lock().unwrap_or_else(|e| e.into_inner());
        let health: Option<PoolHealth> = self
            .pool
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map(|p| p.health_snapshot());
        let value = json!({
            "config_loaded": stats.config_loaded,
            "backend": health.as_ref().map(|h| h.backend.clone()),
            "url": crate::config::redact_url(&cfg.url),
            "persistent": health.as_ref().map(|h| h.persistent),
            "max_connections": stats.max_connections,
            "queued": stats.queued,
            "completed": stats.completed,
            "errors": stats.errors,
            "health": health,
            "pool_ready": health.is_some(),
            "last_config_error": self.last_config_error().map(|err| err.to_string()),
            "registered_backends": self.registry.names(),
        });
        serde_json::to_vec(&value).unwrap_or_else(|_| b"{}".to_vec())
    }

    #[must_use]
    pub fn backends_json(&self) -> Vec<u8> {
        serde_json::to_vec(&self.registry.descriptors()).unwrap_or_else(|_| b"[]".to_vec())
    }

    /// 当前池句柄（供宿主诊断或 Rust 侧可选依赖插件复用）。
    #[must_use]
    pub fn pool(&self) -> Option<Arc<DatabasePool>> {
        self.pool.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// 停止后台运行时并等待线程退出（由 `qexed_native_destroy` 调用，防止 DLL 卸载时回调）。
    pub fn shutdown(&self) {
        let _ = self.tx.blocking_send(Command::Shutdown);
        self.shutdown.store(true, Ordering::Release);
        let handle = self
            .thread
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        if let Some(handle) = handle {
            let _ = handle.join();
        }
    }
}

async fn execute_job(
    job: Job,
    pool: Option<Arc<DatabasePool>>,
    config_error: Option<DatabaseError>,
) -> ResponseFrame {
    let cfg = pool.as_ref().map(|p| p.config().clone()).unwrap_or_default();
    let result = match pool {
        Some(p) => crate::store::DatabaseStore::new(p).request(job.op).await,
        None => Err(config_error.unwrap_or(DatabaseError::PoolClosed)),
    };
    let safe_err = result.as_ref().err().map(|err| sanitize_error(err, &cfg));
    match result {
        Ok(value) => {
            let text = serde_json::to_string(&value).unwrap_or_default();
            let redacted = cfg.redact(&text);
            let safe_value: Value = serde_json::from_str(&redacted).unwrap_or(Value::Null);
            ResponseFrame::completed(job.request_id, safe_value)
        }
        Err(_) => ResponseFrame::failed(
            job.request_id,
            &safe_err.unwrap_or(DatabaseError::Backend("unknown error".into())),
        ),
    }
}
