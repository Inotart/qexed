//! 统一连接池核心：`ConnectionManager` + `DatabasePool`。
//!
//! - 统一 `acquire` / `release` / `health_check` / `close`，受 `Semaphore` 上限、
//!   `acquire_timeout_secs` 超时与 `idle_timeout_secs` 空闲回收约束。
//! - 所有池操作只在独立后台 tokio 运行时内执行；驱动的连接/健康检查调用
//!   经 `spawn_blocking` 隔离，不占用异步 worker，也不阻塞宿主游戏 tick。
//! - 不持有任何具体驱动：连接仅由注册成功的 [`DatabaseBackend`] 创建。

use std::future::Future;
use std::ops::{Deref, DerefMut};
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use tokio::sync::{OwnedSemaphorePermit, Semaphore, Notify};

use crate::config::{DatabaseConfig, redact_url, scheme_of};
use crate::error::DatabaseError;
use crate::memory::MemoryBackend;
use crate::spi::{BackendRegistry, DatabaseBackend, DatabaseConnection, MEMORY_BACKEND_NAME};

/// 连接池健康与统计快照（URL 已脱敏，不含任何凭据）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PoolHealth {
    pub backend: String,
    pub url: String,
    pub persistent: bool,
    pub max_connections: usize,
    pub min_connections: usize,
    pub active: usize,
    pub idle: usize,
    pub total: usize,
    pub acquired_total: u64,
    pub failed_total: u64,
    pub acquire_timeouts: u64,
    pub closed: bool,
}

/// 连接池管理契约（dyn 兼容，上层可通过该 trait 注入替身实现）。
pub trait ConnectionManager: Send + Sync {
    fn acquire(
        &self,
    ) -> Pin<Box<dyn Future<Output = Result<PooledConnection, DatabaseError>> + Send + '_>>;
    fn release(
        &self,
        conn: PooledConnection,
    ) -> Pin<Box<dyn Future<Output = Result<(), DatabaseError>> + Send + '_>>;
    fn health_check(
        &self,
    ) -> Pin<Box<dyn Future<Output = Result<PoolHealth, DatabaseError>> + Send + '_>>;
    fn close(&self) -> Pin<Box<dyn Future<Output = Result<(), DatabaseError>> + Send + '_>>;
}

struct IdleConnection {
    conn: Box<dyn DatabaseConnection>,
    idle_since: Instant,
}

pub(crate) struct PoolInner {
    config: DatabaseConfig,
    backend: Arc<dyn DatabaseBackend>,
    backend_name: String,
    persistent: bool,
    semaphore: Arc<Semaphore>,
    idle: Mutex<Vec<IdleConnection>>,
    notify: Notify,
    total: AtomicUsize,
    acquired_total: AtomicU64,
    failed_total: AtomicU64,
    acquire_timeouts: AtomicU64,
    closed: AtomicUsize, // 0 = open, 1 = closed
}

/// 统一连接池（可跨线程/跨异步任务共享）。
#[derive(Clone)]
pub struct DatabasePool {
    inner: Arc<PoolInner>,
}

impl std::fmt::Debug for DatabasePool {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DatabasePool")
            .field("backend", &self.inner.backend_name)
            .field("url", &redact_url(&self.inner.config.url))
            .field("max_connections", &self.inner.config.max_connections)
            .finish()
    }
}

/// 从池中借出的连接；`Drop` 或 [`Self::release`] 自动归还，[`Self::invalidate`] 销毁。
pub struct PooledConnection {
    pool: Arc<PoolInner>,
    /// 持有信号量许可直至连接归还/销毁（字段不显式读取，靠 Drop 归还）。
    _permit: OwnedSemaphorePermit,
    conn: Option<Box<dyn DatabaseConnection>>,
}

impl std::fmt::Debug for PooledConnection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PooledConnection")
            .field("backend", &self.pool.backend_name)
            .field("active", &self.conn.is_some())
            .finish()
    }
}

impl Deref for PooledConnection {
    type Target = dyn DatabaseConnection;

    fn deref(&self) -> &Self::Target {
        self.conn
            .as_ref()
            .expect("pooled connection is live")
            .as_ref()
    }
}

impl DerefMut for PooledConnection {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.conn
            .as_mut()
            .expect("pooled connection is live")
            .as_mut()
    }
}

impl PooledConnection {
    /// 主动归还连接（等价于 `drop`，但可显式返回 `Result`）。
    pub fn release(mut self) -> Result<(), DatabaseError> {
        let Some(conn) = self.conn.take() else {
            return Ok(());
        };
        DatabasePool { inner: Arc::clone(&self.pool) }.return_connection(conn);
        Ok(())
    }

    /// 判定连接已失效：关闭物理连接、扣减总数且不归还空闲队列。
    pub fn invalidate(mut self) {
        if let Some(mut conn) = self.conn.take() {
            let _ = conn.close();
            self.pool.total.fetch_sub(1, Ordering::AcqRel);
            self.pool.failed_total.fetch_add(1, Ordering::Relaxed);
        }
        self.pool.notify.notify_one();
    }
}

impl Drop for PooledConnection {
    fn drop(&mut self) {
        if let Some(conn) = self.conn.take() {
            DatabasePool { inner: Arc::clone(&self.pool) }.return_connection(conn);
        }
    }
}

impl DatabasePool {
    /// 依据配置与后端注册表打开连接池；连接失败时返回明确错误，绝不伪造连接。
    pub async fn open(
        config: DatabaseConfig,
        registry: &BackendRegistry,
    ) -> Result<Self, DatabaseError> {
        let scheme = scheme_of(&config.url)
            .ok_or_else(|| DatabaseError::InvalidConfig("missing URL scheme".to_string()))?
            .to_ascii_lowercase();
        let (backend, backend_name, persistent) = match registry.resolve(
            &config.url,
            config.backend.as_deref(),
        ) {
            Some(backend) => {
                let desc = backend.descriptor();
                (backend, desc.name, desc.persistent)
            }
            None if config.backend.is_none() && scheme == MEMORY_BACKEND_NAME => {
                let backend: Arc<dyn DatabaseBackend> = Arc::new(MemoryBackend::new());
                (backend, MEMORY_BACKEND_NAME.to_string(), false)
            }
            None if config.backend.is_some() => {
                return Err(DatabaseError::UnknownBackend(
                    config.backend.clone().unwrap_or_default(),
                ));
            }
            None => return Err(DatabaseError::NoBackend { scheme }),
        };

        let semaphore = Arc::new(Semaphore::new(config.max_connections));
        let inner = Arc::new(PoolInner {
            config: config.clone(),
            backend,
            backend_name,
            persistent,
            semaphore,
            idle: Mutex::new(Vec::new()),
            notify: Notify::new(),
            total: AtomicUsize::new(0),
            acquired_total: AtomicU64::new(0),
            failed_total: AtomicU64::new(0),
            acquire_timeouts: AtomicU64::new(0),
            closed: AtomicUsize::new(0),
        });
        let pool = Self { inner };

        // 预建最小连接（至少 1 条），尽早暴露错误 URL/凭据，而不是伪造空闲连接。
        let initial = config.min_connections.max(1).min(config.max_connections);
        for _ in 0..initial {
            let conn = pool.connect_physical().await?;
            pool.push_idle(conn);
        }
        Ok(pool)
    }

    async fn connect_physical(&self) -> Result<Box<dyn DatabaseConnection>, DatabaseError> {
        let backend = Arc::clone(&self.inner.backend);
        let url = self.inner.config.url.clone();
        let joined = tokio::task::spawn_blocking(move || backend.connect(&url)).await;
        match joined {
            Ok(Ok(conn)) => {
                self.inner.total.fetch_add(1, Ordering::AcqRel);
                Ok(conn)
            }
            Ok(Err(err)) => {
                self.inner.failed_total.fetch_add(1, Ordering::Relaxed);
                Err(err)
            }
            Err(err) => Err(DatabaseError::Backend(format!("connect task failed: {err}"))),
        }
    }

    async fn health_of(&self, conn: &mut Box<dyn DatabaseConnection>) -> Result<(), DatabaseError> {
        let mut owned = std::mem::replace(conn, Box::new(NoopConnection));
        let backend_name = self.inner.backend_name.clone();
        let joined = tokio::task::spawn_blocking(move || {
            let result = owned.health_check();
            (owned, result)
        })
        .await;
        let result = match joined {
            Ok((returned, result)) => {
                *conn = returned;
                result
            }
            Err(err) => Err(DatabaseError::Backend(format!(
                "health task failed on `{backend_name}`: {err}"
            ))),
        };
        if result.is_err() {
            self.inner.failed_total.fetch_add(1, Ordering::Relaxed);
        }
        result
    }

    fn push_idle(&self, conn: Box<dyn DatabaseConnection>) {
        self.inner
            .idle
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(IdleConnection {
                conn,
                idle_since: Instant::now(),
            });
        self.inner.notify.notify_one();
    }

    fn pop_idle(&self, idle_timeout: Duration) -> Option<Box<dyn DatabaseConnection>> {
        let mut idle = self.inner.idle.lock().unwrap_or_else(|e| e.into_inner());
        while let Some(entry) = idle.pop() {
            if entry.idle_since.elapsed() > idle_timeout {
                let mut conn = entry.conn;
                let _ = conn.close();
                self.inner.total.fetch_sub(1, Ordering::AcqRel);
                self.inner.failed_total.fetch_add(1, Ordering::Relaxed);
                continue;
            }
            return Some(entry.conn);
        }
        None
    }

    fn return_connection(&self, conn: Box<dyn DatabaseConnection>) {
        if self.inner.closed.load(Ordering::Acquire) != 0
            || self.inner.idle.lock().unwrap_or_else(|e| e.into_inner()).len()
                >= self.inner.config.max_connections
        {
            let mut conn = conn;
            let _ = conn.close();
            self.inner.total.fetch_sub(1, Ordering::AcqRel);
            return;
        }
        self.push_idle(conn);
    }

    /// 按配置超时获取一条健康连接。
    pub async fn acquire(&self) -> Result<PooledConnection, DatabaseError> {
        if self.inner.closed.load(Ordering::Acquire) != 0 {
            return Err(DatabaseError::PoolClosed);
        }
        let timeout = Duration::from_secs(self.inner.config.acquire_timeout_secs);
        let deadline = Instant::now() + timeout;
        let permit = match tokio::time::timeout(
            timeout,
            Arc::clone(&self.inner.semaphore).acquire_owned(),
        )
        .await
        {
            Ok(Ok(permit)) => permit,
            Ok(Err(_)) => return Err(DatabaseError::PoolClosed),
            Err(_) => {
                self.inner.acquire_timeouts.fetch_add(1, Ordering::Relaxed);
                return Err(DatabaseError::AcquireTimeout {
                    secs: self.inner.config.acquire_timeout_secs,
                });
            }
        };

        let idle_timeout = Duration::from_secs(self.inner.config.idle_timeout_secs);
        loop {
            if self.inner.closed.load(Ordering::Acquire) != 0 {
                return Err(DatabaseError::PoolClosed);
            }
            if let Some(mut conn) = self.pop_idle(idle_timeout) {
                if self.health_of(&mut conn).await.is_ok() {
                    self.inner.acquired_total.fetch_add(1, Ordering::Relaxed);
                    return Ok(PooledConnection {
                        pool: Arc::clone(&self.inner),
                        _permit: permit,
                        conn: Some(conn),
                    });
                }
                let _ = conn.close();
                self.inner.total.fetch_sub(1, Ordering::AcqRel);
                continue;
            }
            if self.inner.total.load(Ordering::Acquire) < self.inner.config.max_connections {
                match self.connect_physical().await {
                    Ok(conn) => {
                        self.inner.acquired_total.fetch_add(1, Ordering::Relaxed);
                        return Ok(PooledConnection {
                            pool: Arc::clone(&self.inner),
                            _permit: permit,
                            conn: Some(conn),
                        });
                    }
                    Err(err) if err.is_transient() => {
                        tokio::time::sleep(Duration::from_millis(
                            self.inner.config.retry_delay_ms,
                        ))
                        .await;
                    }
                    Err(err) => return Err(err),
                }
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                self.inner.acquire_timeouts.fetch_add(1, Ordering::Relaxed);
                return Err(DatabaseError::AcquireTimeout {
                    secs: self.inner.config.acquire_timeout_secs,
                });
            }
            match tokio::time::timeout(remaining, self.inner.notify.notified()).await {
                Ok(()) => {}
                Err(_) => {
                    self.inner.acquire_timeouts.fetch_add(1, Ordering::Relaxed);
                    return Err(DatabaseError::AcquireTimeout {
                        secs: self.inner.config.acquire_timeout_secs,
                    });
                }
            }
        }
    }

    /// 归还连接（与 `PooledConnection::release` 等价）。
    pub async fn release(&self, conn: PooledConnection) -> Result<(), DatabaseError> {
        conn.release()
    }

    /// 只读健康快照（不占用物理连接，URL 已脱敏）。
    #[must_use]
    pub fn health_snapshot(&self) -> PoolHealth {
        let idle = self.inner.idle.lock().unwrap_or_else(|e| e.into_inner()).len();
        let total = self.inner.total.load(Ordering::Acquire);
        PoolHealth {
            backend: self.inner.backend_name.clone(),
            url: redact_url(&self.inner.config.url),
            persistent: self.inner.persistent,
            max_connections: self.inner.config.max_connections,
            min_connections: self.inner.config.min_connections,
            active: total.saturating_sub(idle),
            idle,
            total,
            acquired_total: self.inner.acquired_total.load(Ordering::Relaxed),
            failed_total: self.inner.failed_total.load(Ordering::Relaxed),
            acquire_timeouts: self.inner.acquire_timeouts.load(Ordering::Relaxed),
            closed: self.inner.closed.load(Ordering::Acquire) != 0,
        }
    }

    /// 关闭池并释放所有空闲物理连接；已借出的连接在归还时直接关闭。
    pub async fn close(&self) -> Result<(), DatabaseError> {
        self.inner.closed.store(1, Ordering::Release);
        let idle = std::mem::take(&mut *self.inner.idle.lock().unwrap_or_else(|e| e.into_inner()));
        for entry in idle {
            let mut conn = entry.conn;
            let _ = conn.close();
            self.inner.total.fetch_sub(1, Ordering::AcqRel);
        }
        self.inner.notify.notify_waiters();
        Ok(())
    }

    #[must_use]
    pub fn config(&self) -> &DatabaseConfig {
        &self.inner.config
    }
}

impl ConnectionManager for DatabasePool {
    fn acquire(
        &self,
    ) -> Pin<Box<dyn Future<Output = Result<PooledConnection, DatabaseError>> + Send + '_>> {
        Box::pin(DatabasePool::acquire(self))
    }

    fn release(
        &self,
        conn: PooledConnection,
    ) -> Pin<Box<dyn Future<Output = Result<(), DatabaseError>> + Send + '_>> {
        Box::pin(DatabasePool::release(self, conn))
    }

    fn health_check(
        &self,
    ) -> Pin<Box<dyn Future<Output = Result<PoolHealth, DatabaseError>> + Send + '_>> {
        Box::pin(async move {
            if self.inner.closed.load(Ordering::Acquire) != 0 {
                return Err(DatabaseError::PoolClosed);
            }
            Ok(self.health_snapshot())
        })
    }

    fn close(&self) -> Pin<Box<dyn Future<Output = Result<(), DatabaseError>> + Send + '_>> {
        Box::pin(DatabasePool::close(self))
    }
}

/// `health_of` 替换占位用空连接（不会返回给调用方）。
struct NoopConnection;

impl DatabaseConnection for NoopConnection {
    fn health_check(&mut self) -> Result<(), DatabaseError> {
        Err(DatabaseError::PoolClosed)
    }
    fn query(&mut self, _stmt: &crate::spi::Statement) -> Result<crate::spi::QueryResult, DatabaseError> {
        Err(DatabaseError::PoolClosed)
    }
    fn execute(&mut self, _stmt: &crate::spi::Statement) -> Result<crate::spi::ExecuteResult, DatabaseError> {
        Err(DatabaseError::PoolClosed)
    }
    fn begin(&mut self) -> Result<(), DatabaseError> {
        Err(DatabaseError::PoolClosed)
    }
    fn commit(&mut self) -> Result<(), DatabaseError> {
        Err(DatabaseError::PoolClosed)
    }
    fn rollback(&mut self) -> Result<(), DatabaseError> {
        Err(DatabaseError::PoolClosed)
    }
    fn close(&mut self) -> Result<(), DatabaseError> {
        Ok(())
    }
}
