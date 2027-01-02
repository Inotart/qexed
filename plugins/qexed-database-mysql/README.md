# qexed.database.mysql（MIT 可选 MySQL/MariaDB 后端原生插件）

非内置、可选 MIT 扩展插件，独立 workspace（`plugins/qexed-database-mysql/`），不修改主仓
根 `Cargo.toml`、`Cargo.lock`、`crates/**` 或其它插件。目标是为 `qexed_database` 的
`DatabaseBackend` SPI 提供 MySQL / MariaDB 后端：连接池、参数化 `query` / `execute`、
事务、JSON KV、健康检查与断连重连。

## 依赖选型与真实编译结果

| 候选 | 版本 | 许可 | 决策 |
|---|---|---|---|
| `mysql_async` | `0.36.2` | MIT OR Apache-2.0 | **采用**；离线缓存齐备，原生 Tokio 异步驱动，`Opts::from_url` 直接提供 `pool_min`/`pool_max`/`inactive_connection_ttl` 与 `ping()`，无需额外运行时宏；主仓 v4 亦使用同版本 |
| `sqlx` + `sqlx-mysql` | `0.8.6` | MIT OR Apache-2.0 | 未采用；依赖图更重（宏/核心/多驱动基础设施），本插件不需要编译期查询校验 |

`Cargo.toml` 使用 `mysql_async = { version = "0.36.2", default-features = false, features = ["minimal-rust"] }`
（`minimal-rust` = `flate2/rust_backend`，避开 `libz-sys` 的 C 工具链依赖）。
离线编译实测：`mysql_async 0.36.2` + `mysql_common 0.35.5` + `tokio 1.55.1` 等 143 个包全部由本地
cargo 缓存解析并成功编译，**无离线依赖缺项**。

## 与 `qexed_database` 的对接契约（已按已落盘 `DatabaseBackendV1` 对齐）

`plugins/qexed-database/` 已提供 `DatabaseBackend` / `DatabaseConnection` trait 与 C ABI v1
（`DatabaseBackendV1`）。本插件按其**真实 ABI** 实现（不链接 `qexed_database` rlib，避免重复导出其
`#[no_mangle]` 符号），契约标识 `qexed_database.backend.v1`：

- 插件 ID：`qexed.database.mysql`（与 `plugin.toml` 一致）
- T1 Native ABI v1：导出 `qexed_native_abi_version`、`qexed_native_describe`、
  `qexed_native_create` / `register` / `enable` / `disable` / `unload` / `destroy`、
  `qexed_native_on_config_read`（核心 `PluginConfigRead` 事件桥）、`qexed_native_call`
- 扩展后端注册：导出静态函数表 `QEXED_DATABASE_MYSQL_BACKEND_V1`（`abi_version = 1`、
  `struct_size = size_of::<DatabaseBackendV1>()`、`call = qexed_database_mysql_backend_v1_call`），
  并提供 `qexed_database_mysql_backend_v1()` 以值形式返回同一函数表；
  宿主 `qexed_database` 读取该静态表指针并传给其 `qexed_database_register_backend_v1`
- 描述符（`describe` 与 `qexed_native_call("register_backend")` 一致，字段与
  `qexed_database::spi::BackendDescriptor` 完全相同）：
  `{"name":"mysql","version":"0.1.0","schemes":["mysql","mariadb"],"persistent":true,
  "supports_transactions":true,"supports_parameterized_sql":true}`
- 所有跨边界数据为 UTF-8 JSON，遵循两段式缓冲约定并缓存探测结果，避免 `query` / `execute` /
  `begin` 等操作在探测与正式写入时被重复执行；失败返回脱敏 JSON 错误，不返回 `-1` 业务错误，不 panic

### V1 操作清单（`qexed_database_mysql_backend_v1_call`）

| op | 请求 | 成功响应 |
|---|---|---|
| `describe` | `{}` | `BackendDescriptor` JSON |
| `connect` | `{"url":"mysql://...","max_connections"?:8}` → 主动建立物理连接 | `{"connection_id":N}`；不可达返回 `{"error":{"code":"disconnected","message":"..."}}`，绝不伪造连接 |
| `health` | `{"connection_id":N}` → `ping()` | `{"ok":true}`；致命断连时移除该连接 |
| `query` | `{"connection_id":N,"sql":"...","params":[...]}`（只读） | `{"columns":[...],"rows":[[...],...]}`（与 `QueryResult` 一致） |
| `execute` | `{"connection_id":N,"sql":"...","params":[...]}` | `{"affected":N,"last_insert_id":"..." \| null}`（与 `ExecuteResult` 一致） |
| `begin` / `commit` / `rollback` | `{"connection_id":N}` | `{"ok":true}`（在同一物理连接上执行 `START TRANSACTION`/`COMMIT`/`ROLLBACK`） |
| `close` | `{"connection_id":N}` | `{"ok":true}` |

错误统一为 `{"error":{"code":"disconnected|busy|backend_error","message":"<已脱敏>"}}`。

### 独立 JSON 外观（`qexed_native_call`，供直接调用/验证）

除 V1 op 外，`qexed_native_call` 另提供面向完整连接池与事务的便捷方法：
`register_backend`、`connect`、`disconnect`、`health`、`query`、`execute`、`transaction`、
`get_json`、`set_json`、`state`、`ping`、`reload`。其中 `query`/`execute` 返回按列名组织的
`rows`（对象数组），`transaction` 接收 `statements` 数组并执行事务提交/回滚。

### 请求示例

```json
{"sql": "SELECT id, name FROM players WHERE name = ? AND score > ?", "params": ["' OR 1=1 --", 100]}
{"statements": [{"sql": "INSERT INTO t (a) VALUES (?)", "params": [1]}, {"sql": "DELETE FROM t WHERE a = ?", "params": [2]}]}
{"namespace": "player", "key": "uuid-123", "value": {"inventory": [1, 2, 3]}}
```

参数一律通过 prepared statement 的位置 `?` 绑定；`query` 禁止写语句；多语句、参数个数不匹配、
NUL 字节、未闭合字面量均被拒绝；`kv_table` 仅允许 `[A-Za-z_][A-Za-z0-9_]*`。

## 配置示例

核心独占配置文件 I/O 与 TOML 解析，经 `PluginConfigRead` 把规范化 JSON 注入插件
（事件 `name = "database_mysql"`）；亦支持 `host_api.config_read`。示例文件见
`config/database_mysql.json`：

```json
{
  "url": "mysql://qexed:change-me@127.0.0.1:3306/qexed",
  "max_connections": 8,
  "acquire_timeout_secs": 5,
  "kv_table": "qexed_kv",
  "max_rows": 1000
}
```

- `mariadb://` 自动归一化为 `mysql://`；`max_connections` 覆盖 URL 中的 `pool_max`，
  并固定 `pool_min=0`、`inactive_connection_ttl=300`，与 `qexed_database` 的
  `max_connections` / `acquire_timeout_secs` 语义对齐。
- JSON KV DDL（首次 `get_json`/`set_json` 时执行）：
  ```sql
  CREATE TABLE IF NOT EXISTS `qexed_kv` (
    namespace VARCHAR(191) NOT NULL,
    `key` VARCHAR(191) NOT NULL,
    value JSON NOT NULL,
    PRIMARY KEY (namespace, `key`)
  ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4
  ```
  `key` 为 MySQL 保留字故使用反引号；VARCHAR(191) 兼容 utf8mb4 索引长度限制。
  写入使用 `INSERT ... ON DUPLICATE KEY UPDATE value = ?`，兼容 MySQL 5.7/8.x 与 MariaDB 10.2+。

## 异步、安全与重连

- `MysqlBackend` 持有独立 `tokio` 多线程 runtime（2 worker），`qexed_native_call` 在该 runtime 上
  `block_on`，所有 MySQL I/O 不阻塞宿主游戏线程；若在已有 tokio runtime 内同步调用，
  返回 `RUNTIME_REENTRANCY` 而非 panic，异步集成可直接调用 `MysqlBackend::call_async`。
- `redact` 模块对 URL userinfo（`***:***@`）、敏感查询参数、`password=...` / `"password": "..."`
  做文本脱敏；所有 `host_api.log`、错误响应、`state` 诊断均经过脱敏，凭据只存在于进程内存中的
  `mysql_async::Opts`。
- 连接健康检查：`conn.ping()`；`mysql_async::Error::is_fatal()`（IO/驱动/URL）或超时即失效当前池，
  下一次操作按最新配置重建，实现断连重连；非致命服务端 SQL 错误（如语法/约束冲突）不销毁池。
- 禁止 `println` 系宏（`clippy.toml` + `[lints.clippy] disallowed_macros = "deny"`），全仓 LF。

## 验证与真实联调边界

```bash
cd plugins/qexed-database-mysql
cargo build --offline
cargo test --offline
cargo clippy --all-targets --offline -- -D warnings
```

实测结果：`cargo build --offline` 通过；`cargo test --offline` 共 11 项（1 单元 + 10 集成）全部通过；
`cargo clippy --all-targets --offline -- -D warnings` 零警告通过。

测试覆盖：URL scheme 校验与连接池约束、参数化查询构造与 SQL 注入防护、JSON KV DDL 与序列化、
凭据脱敏（URL / JSON / 错误文本 / `state`）、不可达 MySQL 的超时与结构化错误路径、
T1 ABI 契约回归、`DatabaseBackendV1` 函数表与 op 错误路径回归（describe/connect/health/query/
execute/begin/commit/rollback/close）、`qexed_native_call` 两段式缓冲、`PluginConfigRead` 事件过滤、
runtime 重入保护与请求校验。

**真实 DB 联调边界**：本机 `127.0.0.1:3306` 未监听且未安装/启动 MySQL 服务，本次**未做真实 MySQL
握手、SQL 执行或事务提交联调**；相关路径仅通过不可达端口的错误分支与静态构造验证。
未启停任何服务端进程，未触碰运行中的 5 服与用户游戏窗口。后续需在有 MySQL/MariaDB 实例的环境
按上文配置示例进行端到端联调，并核对宿主加载 `QEXED_DATABASE_MYSQL_BACKEND_V1` 的接线。

## 许可

MIT（`license = "MIT"`）；依赖 `mysql_async` 为 MIT OR Apache-2.0。
