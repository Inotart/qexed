//! 可选 `qexed.database` 适配器接口（**不硬依赖 `qexed_database` crate**）。
//!
//! 接线点只有两个类型：
//! 1. [`DatabaseServiceDescriptor`]：数据库插件（或宿主桥接层）向
//!    `ServiceRegistry` 提供的服务标识，`id = "qexed.database"`；
//! 2. [`DatabasePermissionBridge`]：把本 crate 定义的请求/响应 JSON 转发给
//!    数据库插件的异步运行时的同步桥接 trait。
//!
//! 未安装 `qexed.database` 时，[`HybridPermissionStore`] 退化为
//! [`crate::store::MemoryPermissionStore`]，本插件独立工作且判定行为完全一致；
//! 数据库请求失败时告警并回退本地缓存，不会导致权限判定崩溃。

use std::sync::Arc;

use qexed_kernel::ServiceRegistry;
use serde::{Deserialize, Serialize};

use crate::config::PermissionConfigHandle;
use crate::store::{MemoryPermissionStore, PermissionStore, UserPermissionRecord};

/// 可选数据库插件 id。
pub const DATABASE_PLUGIN_ID: &str = "qexed.database";

/// 默认逻辑表名。
pub const DEFAULT_PERMISSION_TABLE: &str = "qexed_permissions";

/// 数据库权限操作。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DatabasePermissionOp {
    /// 加载玩家组与 allow/deny 节点覆盖。
    LoadUser,
    /// 保存（空记录即删除）玩家组与 allow/deny 节点覆盖。
    SaveUser,
}

/// 发往 `qexed.database` 的 JSON 请求。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DatabasePermissionRequest {
    /// 操作类型。
    pub op: DatabasePermissionOp,
    /// 逻辑表名。
    pub table: String,
    /// 规范化玩家键（用户名或 UUID，小写）。
    pub player: String,
    /// `SaveUser` 时写入的额外组。
    #[serde(default)]
    pub groups: Vec<String>,
    /// `SaveUser` 时写入的 allow 节点。
    #[serde(default)]
    pub allow: Vec<String>,
    /// `SaveUser` 时写入的 deny 节点。
    #[serde(default)]
    pub deny: Vec<String>,
}

impl DatabasePermissionRequest {
    /// 序列化为 JSON 文本。
    #[must_use]
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| "{}".to_string())
    }

    /// 从 JSON 文本解析。
    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(json)
    }
}

/// `qexed.database` 返回的 JSON 响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DatabasePermissionResponse {
    /// 操作是否成功。
    pub ok: bool,
    /// 失败原因（成功时为 `None`）。
    #[serde(default)]
    pub error: Option<String>,
    /// `LoadUser` 返回的额外组。
    #[serde(default)]
    pub groups: Vec<String>,
    /// `LoadUser` 返回的 allow 节点。
    #[serde(default)]
    pub allow: Vec<String>,
    /// `LoadUser` 返回的 deny 节点。
    #[serde(default)]
    pub deny: Vec<String>,
}

impl DatabasePermissionResponse {
    /// 构造成功响应（携带可选的玩家权限记录）。
    #[must_use]
    pub fn success(record: Option<UserPermissionRecord>) -> Self {
        match record {
            Some(record) => Self {
                ok: true,
                error: None,
                groups: record.groups,
                allow: record.allow,
                deny: record.deny,
            },
            None => Self {
                ok: true,
                error: None,
                groups: Vec::new(),
                allow: Vec::new(),
                deny: Vec::new(),
            },
        }
    }

    /// 构造失败响应。
    #[must_use]
    pub fn failure(message: impl Into<String>) -> Self {
        Self {
            ok: false,
            error: Some(message.into()),
            groups: Vec::new(),
            allow: Vec::new(),
            deny: Vec::new(),
        }
    }

    /// 序列化为 JSON 文本。
    #[must_use]
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| r#"{"ok":false}"#.to_string())
    }

    /// 从 JSON 文本解析。
    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(json)
    }

    /// 转换为玩家权限记录（空记录返回 `None`）。
    #[must_use]
    pub fn into_record(self, player: &str) -> Option<UserPermissionRecord> {
        let record = UserPermissionRecord {
            player: player.to_string(),
            groups: self.groups,
            allow: self.allow,
            deny: self.deny,
        }
        .normalized();
        if record.groups.is_empty() && record.allow.is_empty() && record.deny.is_empty() {
            None
        } else {
            Some(record)
        }
    }
}

/// `qexed.database` 服务标识（由数据库插件或宿主桥接层提供）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DatabaseServiceDescriptor {
    /// 服务插件 id，预期等于 [`DATABASE_PLUGIN_ID`]。
    pub id: String,
}

impl DatabaseServiceDescriptor {
    /// 构造 `qexed.database` 服务描述符。
    #[must_use]
    pub fn database() -> Self {
        Self {
            id: DATABASE_PLUGIN_ID.to_string(),
        }
    }

    /// 是否为 `qexed.database` 服务。
    #[must_use]
    pub fn is_database_service(&self) -> bool {
        self.id == DATABASE_PLUGIN_ID
    }
}

/// 数据库插件提供的同步桥接接口：由实现方把 JSON 请求投递到自己的异步运行时。
pub trait DatabasePermissionBridge: Send + Sync + 'static {
    /// 服务插件 id，默认 [`DATABASE_PLUGIN_ID`]。
    fn service_id(&self) -> &str {
        DATABASE_PLUGIN_ID
    }

    /// 执行单条 JSON 请求并返回 JSON 响应文本。
    fn execute_json(&self, request_json: &str) -> Result<String, String>;
}

/// 服务表中是否存在 `qexed.database` 服务。
#[must_use]
pub fn database_service_detected(services: &ServiceRegistry) -> bool {
    services
        .get::<DatabaseServiceDescriptor>()
        .is_some_and(|descriptor| descriptor.is_database_service())
        || services
            .get::<dyn DatabasePermissionBridge>()
            .is_some_and(|bridge| bridge.service_id() == DATABASE_PLUGIN_ID)
}

/// 检测 `qexed.database` 服务并返回可用的 JSON 桥接。
#[must_use]
pub fn detect_database_bridge(
    services: &ServiceRegistry,
) -> Option<Arc<dyn DatabasePermissionBridge>> {
    let descriptor_ok = services
        .get::<DatabaseServiceDescriptor>()
        .is_some_and(|descriptor| descriptor.is_database_service());
    let bridge = services.get::<dyn DatabasePermissionBridge>()?;
    (descriptor_ok || bridge.service_id() == DATABASE_PLUGIN_ID).then_some(bridge)
}

/// 权限存储适配器：无数据库时与 [`MemoryPermissionStore`] 行为完全一致；
/// 检测到 `qexed.database` 服务且未显式禁用时，将玩家组/节点覆盖持久化到数据库，
/// 同时保留内存缓存用于降级。
pub struct HybridPermissionStore {
    memory: MemoryPermissionStore,
    bridge: Option<Arc<dyn DatabasePermissionBridge>>,
    config: PermissionConfigHandle,
}

impl std::fmt::Debug for HybridPermissionStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HybridPermissionStore")
            .field("bridge", &self.bridge.is_some())
            .field("database_active", &self.database_active())
            .finish_non_exhaustive()
    }
}

impl HybridPermissionStore {
    /// 用共享配置句柄与可选数据库桥接构造存储。
    #[must_use]
    pub fn new(
        config: PermissionConfigHandle,
        bridge: Option<Arc<dyn DatabasePermissionBridge>>,
    ) -> Self {
        Self {
            memory: MemoryPermissionStore::new(),
            bridge,
            config,
        }
    }

    /// 当前是否启用数据库持久化（服务存在且配置未显式关闭）。
    #[must_use]
    pub fn database_active(&self) -> bool {
        let Some(bridge) = &self.bridge else {
            return false;
        };
        if bridge.service_id() != DATABASE_PLUGIN_ID {
            return false;
        }
        self.config
            .read()
            .unwrap_or_else(|err| err.into_inner())
            .database
            .enabled
            .unwrap_or(true)
    }

    fn table_name(&self) -> String {
        self.config
            .read()
            .unwrap_or_else(|err| err.into_inner())
            .database
            .table_name()
            .to_string()
    }

    fn call_bridge(
        &self,
        request: &DatabasePermissionRequest,
    ) -> Option<DatabasePermissionResponse> {
        let bridge = self.bridge.as_ref()?;
        let json = request.to_json();
        match bridge.execute_json(&json) {
            Ok(text) => match DatabasePermissionResponse::from_json(&text) {
                Ok(response) => Some(response),
                Err(err) => {
                    log::warn!(target: "qexed_permission", "invalid qexed.database response JSON: {err}; falling back to memory");
                    None
                }
            },
            Err(err) => {
                log::warn!(target: "qexed_permission", "qexed.database request failed: {err}; falling back to memory");
                None
            }
        }
    }
}

impl PermissionStore for HybridPermissionStore {
    fn op_entry(&self, player: &str) -> Option<crate::levels::OpEntry> {
        self.memory.op_entry(player)
    }

    fn set_op(&self, player: &str, level: Option<u8>) -> Result<(), String> {
        self.memory.set_op(player, level)
    }

    fn op_entries(&self) -> Vec<crate::levels::OpEntry> {
        self.memory.op_entries()
    }

    fn load_user(&self, player: &str) -> Result<Option<UserPermissionRecord>, String> {
        let key = player.trim().to_ascii_lowercase();
        if self.database_active() {
            let request = DatabasePermissionRequest {
                op: DatabasePermissionOp::LoadUser,
                table: self.table_name(),
                player: key.clone(),
                groups: Vec::new(),
                allow: Vec::new(),
                deny: Vec::new(),
            };
            if let Some(response) = self.call_bridge(&request) {
                if response.ok {
                    let record = response.into_record(&key);
                    self.memory.save_user(record.clone().unwrap_or_else(|| {
                        UserPermissionRecord {
                            player: key.clone(),
                            ..UserPermissionRecord::default()
                        }
                    }))?;
                    return Ok(record);
                }
                log::warn!(
                    target: "qexed_permission",
                    "qexed.database load_user rejected: {:?}; falling back to memory",
                    response.error
                );
            }
        }
        self.memory.load_user(&key)
    }

    fn save_user(&self, record: UserPermissionRecord) -> Result<(), String> {
        let record = record.normalized();
        self.memory.save_user(record.clone())?;
        if self.database_active() {
            let request = DatabasePermissionRequest {
                op: DatabasePermissionOp::SaveUser,
                table: self.table_name(),
                player: record.player.clone(),
                groups: record.groups.clone(),
                allow: record.allow.clone(),
                deny: record.deny.clone(),
            };
            if let Some(response) = self.call_bridge(&request)
                && !response.ok
            {
                log::warn!(
                    target: "qexed_permission",
                    "qexed.database save_user rejected: {:?}; keeping memory cache",
                    response.error
                );
            }
        }
        Ok(())
    }

    fn backend_name(&self) -> &'static str {
        if self.database_active() {
            "qexed.database"
        } else {
            "memory"
        }
    }
}
