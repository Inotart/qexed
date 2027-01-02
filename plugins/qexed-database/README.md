# qexed_database

非内置、可选的 MIT 原生动态库插件（T1 `qexed_native_abi` v1），为 qexed 提供**统一异步连接池核心**与**数据库后端扩展 SPI**。

主仓保持零数据库依赖：本插件不包含 `rusqlite` / `sqlx` / `mysql_async` / `mongodb` / `r2d2` 等任何具体驱动，只定义连接管理、任务调度、参数化数据安全入口与后端 ABI。具体驱动（如 `qexed_database_mysql`）作为独立插件实现并注册。

## 设计参考与许可边界

- 参考 `E:\code\qexed-v4-merge\crates\qexed\src\player_data\database.rs` 与 `crates\qexed\src\plugins\economy.rs` 中的**语义**：统一连接池、URL/最大最小连接数/获取与空闲超时配置、SQLite/MySQL/MongoDB/Redis 多引擎抽象、异步后台任务、玩家 JSON 数据 KV 存取与事务锁思路。
- **仅参考语义，未复制任何 GPL 源码**；本目录全部代码为 MIT 自研，遵循主仓插件运行时约定（`qexed_native_abi` v1、`qexed_plugin_api`、核心 `PluginConfigRead` 规范化 JSON 与 `PluginConfigSave`）。
- 插件运行时参照 `plugins/lobby-native` 与 `plugins/openai-api`：核心独占插件配置文件 I/O 与 TOML 解析，插件只用 `serde_json` 读取核心注入的规范化 JSON，**禁止 `toml`/`toml_edit`/`qexed_toml`，禁止 `println` 系宏**（日志一律经 `NativeHostApi.log`）。

## 统一连接池架构

```
宿主游戏 tick / Configuration
        │  qexed_native_call（仅解析 JSON + 入队，微秒级返回 request_id）
        ▼
 DatabaseRuntime（专用 OS 线程 "qexed-database-rt" + tokio multi_thread 2 workers）
        │  mpsc::channel(256) 有界队列；结果表 512 / 事件历史 128
        ▼
 spawn_blocking（隔离阻塞型驱动调用，不占用 tokio worker）
        │
        ▼
 DatabaseStore  ──▶  DatabasePool / ConnectionManager
                        ├─ Semaphore(max_connections) + acquire_timeout_secs
                        ├─ 空闲队列 + idle_timeout_secs 回收 + acquire 时 health_check
                        ├─ min_connections 预热 / open 时至少建立 1 条真实连接
                        └─ 断连失效重建；单条幂等操作有限重试（事务不自动重试）
        │
        ▼
 BackendRegistry ──▶ DatabaseBackend trait（Rust 扩展）
                 └─▶ DatabaseBackendV1 C ABI（跨动态库扩展）
                 └─▶ MemoryBackend（memory://，明确非持久化兜底）
```

- `DatabasePool` 与 `ConnectionManager`（dyn 兼容 trait）统一 `acquire` / `release` / `health_check` / `close`，错误类型统一为 `DatabaseError` 并暴露稳定错误码。
- **绝不伪造数据库连接**：`mysql://...` 等 scheme 无对应扩展后端时 `DatabasePool::open` 返回 `NoBackend`，插件安全降级为无池状态并在 `db_stats` 中给出 `last_config_error`；只有 `memory://` 会启用内存 KV 兜底。
- 结果获取：`db_call` 返回 `{"status":"queued","request_id":"db-N",...}`；通过 `db_poll`、`db_take`（消费并移除）或 `db_events`（批量事件帧）获取最终结果。两段式 ABI 长度探测由调用缓存保证不会重复提交。

### 配置（`config/database.toml`，由核心转为规范化 JSON 注入）

| 字段 | 默认值 | 说明 |
|---|---|---|
| `url` | `memory://` | `<scheme>://...`；无扩展后端时仅 `memory://` 可用 |
| `max_connections` | `8` | 连接池上限（1..=128） |
| `min_connections` | `0` | 启动时预热下限（不超过上限；实际至少预建 1 条真实连接） |
| `acquire_timeout_secs` | `5` | 获取连接超时（1..=600） |
| `idle_timeout_secs` | `300` | 空闲连接回收（1..=86400） |
| `max_retries` | `1` | 断连时单条幂等操作最大重试（0..=3） |
| `retry_delay_ms` | `20` | 重试间隔（0..=1000） |
| `backend` | `null` | 可选：显式指定后端名，优先于 URL scheme |
| `kv_table` | `qexed_kv` | KV 表名/集合名，仅允许 `[A-Za-z_][A-Za-z0-9_]*` |
| `api_key` | `""` | 可选凭据，仅驻留内存，绝不进入日志/错误/响应帧 |

配置持久化：Rust 侧提供 `qexed_database::config_save_event(&config)` 构造核心 `PluginConfigSave { plugin_id: "qexed.database", name: "database", content: <规范化 JSON> }`，由宿主事件桥交给核心落盘；插件自身不读写配置文件。

## `qexed_native_call` 方法契约

| 方法 | 请求 | 响应 |
|---|---|---|
| `ping` | `[]` | `pong` |
| `db_call` | `StoreOp` JSON | 立即返回 `queued` 帧（含 `request_id`）；非法请求返回 `req-invalid` 错误帧 |
| `db_poll` | `{"request_id":"db-N"}` | `queued` / `pending` / `completed` / `error` 帧（不移除） |
| `db_take` | `{"request_id":"db-N"}` | 同上，并移除结果表记录 |
| `db_events` | `[]` | 已完成帧的 JSON 数组（并清空事件队列） |
| `db_stats` | `[]` | 脱敏统计与池健康快照（含 `pool_ready`、`last_config_error`） |
| `db_health` | `[]` | 当前连接池健康快照（URL 已脱敏） |
| `db_backends` | `[]` | 已注册扩展后端描述符数组 |
| `db_reload` | `[]` | 用当前配置重建连接池（如后端晚于实例注册时调用） |

统一帧格式：`{"op":...,"request_id":"db-N","status":"...","result":...,"error":{"code","message"}}`。

### `DatabaseStore` JSON API（供上层插件）

- `{"op":"query","sql":"SELECT ... WHERE k = $1","params":["v"]}` → `{"columns":[...],"rows":[[...]]}`
- `{"op":"execute","sql":"UPDATE ... SET v = $1","params":[1]}` → `{"affected":n,"last_insert_id":...}`
- `{"op":"transaction","statements":[...]}` → `{"results":[...]}`；单连接 `begin` → 逐条执行 → `commit`，任一步失败即 `rollback`；禁止嵌套事务（1..=128 条）
- `{"op":"get_json","table":"qexed_kv","key":"..."}` → `{"key":"...","found":bool,"value":...}`
- `{"op":"set_json","table":"qexed_kv","key":"...","value":<任意 JSON>}` → `{"ok":true,"key":"..."}`（Upsert）
- `{"op":"delete_json","table":"qexed_kv","key":"..."}` → `{"ok":true,"deleted":bool}`

Rust 侧上层插件可直接依赖本 crate 的 `rlib` 调用 `DatabaseStore::query / execute / transaction / get_json / set_json / delete_json`；也可经宿主 `NativeHostApi.call_service` 调用 `qexed.database` 的 `db_call` / `db_poll` 服务。

### SQL 注入防护与凭据脱敏

- `query` / `execute` / `transaction` 的唯一入口是 `Statement { sql, params }`，`validate_statement` 拒绝堆叠语句（非末尾分号）、`--` / `/* */` 注释、未闭合引号与 NUL 字节；扩展后端**必须**把 `params` 通过驱动参数绑定 API 传入，禁止字符串拼接。
- `kv_*` 的表名经 `is_safe_identifier` 白名单校验，默认 KV SQL 由 `DatabaseConnection` 固定模板 + `placeholder(index)` 生成，key/value 仅作为参数传递。
- `DatabaseConfig` 手写 `Debug`；URL 用户密码、敏感查询参数（`api_key`/`password`/`token`/`secret` 等）、`api_key` 字段及任意文本中的 `Bearer <token>` / `key=value` 均经 `redact_text` / `redact_url` 抹除后才进入日志、错误帧、事件与统计。

## 后端扩展 SPI 契约（供 `qexed_database_mysql` 等实现）

### 1. Rust trait SPI（同进程链接时）

实现 `DatabaseBackend`（`descriptor` + `supports_url` + `connect`）与 `DatabaseConnection`（`health_check` / `query` / `execute` / `begin` / `commit` / `rollback` / `close`，可选 `placeholder` 与 `kv_get`/`kv_set`/`kv_delete` 覆盖），再调用 `BackendRegistry::register(Arc::new(MyBackend))`。同名注册会**顶替**旧后端并返回旧描述符；`unregister(name)` 卸载。

### 2. C ABI v1（独立 cdylib 时）

导出静态 `DatabaseBackendV1`：

```rust
#[repr(C)]
pub struct DatabaseBackendV1 {
    pub abi_version: u32,                 // 必须等于 BACKEND_ABI_VERSION (1)
    pub struct_size: u32,                 // size_of::<DatabaseBackendV1>()
    pub call: Option<DatabaseBackendCallFn>,
}
pub type DatabaseBackendCallFn = unsafe extern "C" fn(
    op_ptr: *const u8, op_len: usize,
    req_ptr: *const u8, req_len: usize,
    out_ptr: *mut u8, out_cap: usize,
) -> i64;
```

输出遵循两段式约定（`(null, 0)` 返回所需长度；写入成功返回字节数；`-1` 错误；`-2` 缓冲不足）。支持的操作与 JSON 载荷：

| op | 请求 JSON | 响应 JSON |
|---|---|---|
| `describe` | `{}` | `BackendDescriptor`（`name`/`version`/`schemes`/`persistent`/`supports_transactions`/`supports_parameterized_sql`） |
| `connect` | `{"url":"..."}` | `{"connection_id":1}` |
| `health` | `{"connection_id":1}` | `{"ok":true}` |
| `query` | `{"connection_id":1,"sql":"...","params":[...]}` | `{"columns":["..."],"rows":[[...]]}` |
| `execute` | 同上 | `{"affected":1,"last_insert_id":null}` |
| `begin` / `commit` / `rollback` / `close` | `{"connection_id":1}` | `{"ok":true}` |
| 任意失败 | — | `{"error":{"code":"disconnected\|busy\|backend_error","message":"<已脱敏>"}}` |

注册入口：`qexed_database_register_backend_v1(*const DatabaseBackendV1) -> i32`（`0` 成功，`-1` 失败；同名顶替）；卸载入口：`qexed_database_unregister_backend(name_ptr, name_len) -> i32`。注册后调用 `db_reload`（或重新注入核心配置）使当前池切换到新后端。后端实现需在连接/查询中自行管理 `connection_id` 并在 `close` 时释放。

## 与 `qexed_permission` 的可选依赖说明

`qexed_permission` 可将本插件作为**可选依赖**：

- 推荐经服务调用：通过 `NativeHostApi.call_service` 调用 `qexed.database` 的 `db_call` / `db_take`，使用 `get_json` / `set_json` 与 `table = "qexed_permission"`（或带玩家 UUID 的 key，如 `perm:<uuid>`）。
- 若本插件未安装，`qexed_permission` 应安全降级为本地内存权限缓存/只读默认策略，**不得**假定存在数据库。
- 若本插件已安装但未配置扩展后端（`memory://`），写入仅在当前进程有效，重启即丢失；`db_stats.persistent == false` 可用于提示管理员安装并配置持久化后端（如 `qexed_database_mysql`）。
- 权限数据属于玩家数据，配合 `qexed_permission` 的写入建议使用事务（多键原子更新）与参数化入口。

## 构建、测试与验收

```powershell
cd plugins/qexed-database
cargo build --offline
cargo test --offline          # 集成测试会加载构建产出的 cdylib，先执行 cargo build
cargo clippy --all-targets --offline -- -D warnings
```

测试覆盖（19 项）：配置解析/钳制/事件过滤、连接池上限与获取超时、异步提交不阻塞宿主、内存 KV 读写与事务提交/回滚/互斥、后端注册/顶替/卸载与 `NoBackend` 安全降级、SQL 注入守卫与参数绑定、断连有限重试与事务不重试、`qexed_native_call` 请求/轮询/事件契约、C ABI v1 后端注册与顶替、错误路径与凭据脱敏。
