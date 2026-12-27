//! 外部事件桥的纯内存 `RemoteService` 替身：走真实 `EventBatch`/`ActionBatch` JSON 往返。

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use qexed_kernel::PluginId;
use qexed_plugin_api::{ActionBatch, DISPATCH_METHOD, EventBatch, ExternalAction};
use qexed_sdk_core::{CoreSdk, RemoteService};

type PlanFn = Box<dyn Fn(u64, &EventBatch) -> Vec<ExternalAction> + Send + Sync>;

pub struct MockRemoteService {
    latency_ms: u64,
    error_every: u64,
    calls: AtomicU64,
    errors: AtomicU64,
    events: AtomicU64,
    request_bytes: AtomicU64,
    response_bytes: AtomicU64,
    plan: PlanFn,
}

impl MockRemoteService {
    pub fn new(
        latency_ms: u64,
        error_every: u64,
        plan: impl Fn(u64, &EventBatch) -> Vec<ExternalAction> + Send + Sync + 'static,
    ) -> Arc<Self> {
        Arc::new(Self {
            latency_ms,
            error_every,
            calls: AtomicU64::new(0),
            errors: AtomicU64::new(0),
            events: AtomicU64::new(0),
            request_bytes: AtomicU64::new(0),
            response_bytes: AtomicU64::new(0),
            plan: Box::new(plan),
        })
    }

    pub fn register(self: &Arc<Self>, core: &CoreSdk, service_name: &str) -> bool {
        core.register_remote_service(
            &PluginId::new("bench.bridge"),
            service_name,
            Arc::new(Registered(self.clone())),
        )
        .is_ok()
    }

    pub fn calls(&self) -> u64 {
        self.calls.load(Ordering::Relaxed)
    }

    pub fn errors(&self) -> u64 {
        self.errors.load(Ordering::Relaxed)
    }

    pub fn events(&self) -> u64 {
        self.events.load(Ordering::Relaxed)
    }

    pub fn request_bytes(&self) -> u64 {
        self.request_bytes.load(Ordering::Relaxed)
    }

    pub fn response_bytes(&self) -> u64 {
        self.response_bytes.load(Ordering::Relaxed)
    }
}

/// 通过 `Arc<Self>` 注册时复用已创建的实例（避免二次包装造成统计分裂）。
struct Registered(Arc<MockRemoteService>);

impl RemoteService for Registered {
    fn call(&self, method: &str, payload: &[u8]) -> Result<Vec<u8>, String> {
        let svc = &self.0;
        if method != DISPATCH_METHOD {
            return Err(format!("mock bridge unexpected method `{method}`"));
        }
        let batch = EventBatch::from_json(payload)?;
        let call_no = svc.calls.fetch_add(1, Ordering::Relaxed) + 1;
        svc.events
            .fetch_add(batch.events.len() as u64, Ordering::Relaxed);
        svc.request_bytes
            .fetch_add(payload.len() as u64, Ordering::Relaxed);
        if svc.error_every > 0 && call_no.is_multiple_of(svc.error_every) {
            svc.errors.fetch_add(1, Ordering::Relaxed);
            return Err(format!("mock bridge injected failure at call {call_no}"));
        }
        if svc.latency_ms > 0 {
            thread::sleep(Duration::from_millis(svc.latency_ms));
        }
        let actions = (svc.plan)(call_no, &batch);
        let bytes = ActionBatch { actions }.to_json();
        svc.response_bytes
            .fetch_add(bytes.len() as u64, Ordering::Relaxed);
        Ok(bytes)
    }
}
