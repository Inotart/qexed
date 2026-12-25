//! 远程/跨进程插件服务调用：`RemoteService` 通用契约与宿主路由。
//!
//! 调用是冷路径接口（按名称 + 方法字符串路由，按请求/响应字节负载传输），
//! 适用于外部进程插件、存档/数据库插件、外部系统查询等粗粒度能力；
//! **禁止**用于逐实体/逐方块/每 tick 的热路径——热路径使用进程内批量 ABI
//! 与 `RawId` 稠密表（见模块文档与设计文档 §5.6/§20）。

use std::sync::Arc;

use qexed_kernel::PluginId;

/// 插件远程服务契约（方法调用 + 通知）。
pub trait RemoteService: Send + Sync {
    /// 调用命名方法；`payload` 为调用方自定义的字节负载。
    fn call(&self, method: &str, payload: &[u8]) -> Result<Vec<u8>, String>;

    /// 推送一条命名通知（宿主/插件 → 远程服务）；默认不支持。
    fn notify(&self, event: &str, payload: &[u8]) -> Result<(), String> {
        let _ = (event, payload);
        Err("remote service does not support notify".to_string())
    }

    /// 可用方法列表；未知/不支持时返回空列表。
    fn methods(&self) -> Vec<String> {
        Vec::new()
    }
}

/// 宿主登记的一条远程服务。
#[derive(Clone)]
pub(crate) struct RegisteredRemote {
    pub(crate) owner: PluginId,
    pub(crate) name: String,
    pub(crate) service: Arc<dyn RemoteService>,
}

/// 远程服务路由表（`CoreSdk` 内部持有）。
#[derive(Default)]
pub(crate) struct RemoteHub {
    entries: Vec<RegisteredRemote>,
}

impl RemoteHub {
    pub(crate) fn register(
        &mut self,
        owner: PluginId,
        name: &str,
        service: Arc<dyn RemoteService>,
    ) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("remote service name must not be empty".to_string());
        }
        if self.entries.iter().any(|entry| entry.name == name) {
            return Err(format!("remote service `{name}` is already registered"));
        }
        self.entries.push(RegisteredRemote {
            owner,
            name: name.to_string(),
            service,
        });
        Ok(())
    }

    pub(crate) fn unregister(&mut self, name: &str) -> bool {
        let before = self.entries.len();
        self.entries.retain(|entry| entry.name != name);
        self.entries.len() != before
    }

    pub(crate) fn remove_plugin(&mut self, plugin: &PluginId) -> usize {
        let before = self.entries.len();
        self.entries.retain(|entry| &entry.owner != plugin);
        before - self.entries.len()
    }

    pub(crate) fn clear(&mut self) {
        self.entries.clear();
    }

    pub(crate) fn names(&self) -> Vec<String> {
        self.entries.iter().map(|entry| entry.name.clone()).collect()
    }

    pub(crate) fn find(&self, name: &str) -> Option<Arc<dyn RemoteService>> {
        self.entries
            .iter()
            .find(|entry| entry.name == name)
            .map(|entry| entry.service.clone())
    }
}
