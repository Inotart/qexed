# qexed.lobby.acl.native（MIT 大厅命令权限门 + 聊天格式/限流原生动态库插件）

MIT 自研、`runtime = "native"` 的 `cdylib` 插件，目标文件 Windows 为
`qexed_lobby_acl_native.dll`，Linux 为 `libqexed_lobby_acl_native.so`。仅依赖主仓 MIT
契约 `qexed_native_abi`、`qexed_plugin_api`、冻结的 `qexed_config` 1.0.0、`qexed_kernel`
（事件契约）与 `serde`/`serde_json`，配置由核心 `PluginConfigHost` 经
`PluginConfigRead` 事件提供（规范化 JSON），**不包含、
不链接、不复制任何 GPL v4 源码或 `plugins/v4-compat`**；独立 workspace，不改
`crates/**`、`plugins/lobby-native/**` 与根 `Cargo.toml`。

## 接入方式与单桥接边界

1. `cd plugins/lobby-acl-native && cargo build --offline --locked`
2. 将产出的动态库放到 `<QEXED_ROOT>/plugins/qexed.lobby.acl.native/`
   （与 `plugin.toml`、`config/permissions.toml`、`config/chat.toml` 同目录）。
3. 启动服务端时设置 `QEXED_PLAY_EVENT_SERVICE=qexed.lobby.acl.native`：
   - `NativeLoader` 校验 `qexed_native_abi_version() == 1` 与 `qexed_native_describe()`；
   - 因导出 `qexed_native_call`，内核在 `on_register` 中以插件 ID 注册 `RemoteService`；
   - `install_external_bridge` 通过 `CoreSdk::call_remote("qexed.lobby.acl.native", "dispatch", EventBatch JSON)`
     直接绑定本 DLL，**不经 GPL `v4-compat` 进程**。

> **全局单桥接约束**：`QEXED_PLAY_EVENT_SERVICE` 同时只能绑定一个 `dispatch` 服务
> （宿主 `external_bridge` 为全局单例）。本插件可与 `qexed.lobby.native` 作为
> **互斥/合并替代方案**：要么只启用本 DLL 并自行承接全部大厅事件，要么把本插件的
> 权限门与聊天模块合并进唯一 `dispatch` 服务；不能与本 DLL 之外的 `dispatch` 服务
> 同时启用，除非宿主支持多消费者事件扇出。运行中的 5 服与 `qexed.rpg1.compat`
> 等服务名需由主会话协调择一。

## 导出符号（T1 Native ABI v1）

必需：`qexed_native_abi_version`、`qexed_native_describe`、`qexed_native_create`、
`qexed_native_register`、`qexed_native_enable`、`qexed_native_disable`、
`qexed_native_unload`、`qexed_native_destroy`。
可选：`qexed_native_tick`（内核 `Phase::PreTick`，默认 50ms/20 TPS）、`qexed_native_call`。

`qexed_native_call` 方法：
- `dispatch`：`EventBatch::from_json` → `ActionBatch::to_json`；对两段式缓冲尺寸探测做
  一次性结果缓存，避免同一次调用重复派发事件。
- `ping` / `state`（运行诊断 JSON）/ `permissions`（按 `{"uuid","username"}` 查询解析结果）
  / `reload`（重新读取两份配置）。

日志一律经 `host_api.log`，配置经 `host_api.config_read("permissions.toml")` 与
`host_api.config_read("chat.toml")` 读取（能力 `"fs.read" = ["config/**"]`）；
**禁止 `println` 系宏**（clippy `disallowed_macros = "deny"`），**无任何 TCP/HTTP 连接**
（`Capabilities.net = false`），LF 换行，跨平台。

## 实现清单

| 模块 | 行为 | 事件 / 动作 |
|---|---|---|
| `src/config.rs` | 两份配置全部 `#[serde(default)]` 安全默认；权限默认 `allow_by_default = false`（fail-closed），聊天默认不广播 join/leave、限流 5 条/5 秒 | `host_api.config_read` |
| `src/permissions.rs` | 解析 `default_group`、`groups`、`users`、`allow_by_default`、`denied_message`、`op`；支持 `*`、`prefix.*`、`group.<名>` 与 `inherits` 递归继承（带环检测）、显式 `denied` 优先、OP 绕过；命令节点取 `root` 与 `root.sub` | `ExternalEvent::Command` → 拒绝 `SystemMessage` 短路 |
| `src/chat.rs` | `format` / `join` / `leave` 模板、消息长度上限、`rate_limit` 滑动窗口（按 `qexed_native_tick` 累加 `now_ms`） | `ExternalEvent::Chat` / `PlayerJoin` / `PlayerLeave` → `SystemMessage` 短路 |
| `src/placeholders.rs` | 单遍扫描渲染 9 个原生 token 及别名（`%player_name%`/`{player}`、`%player_uuid%`、`%player_language%`、`%player_dimension%`、`%online_players%`、`%max_players%`、`%lobby_online_servers%`/`{online_servers}`、`%lobby_total_servers%`/`{total_servers}`、`%lobby_servers%`/`{servers}`）、`%player_group%`、`%command%`、`%message%` 与两份配置合并的 `extra_tokens`；不递归展开替换值 | 拒绝文案、聊天与进出模板 |
| `src/dispatch.rs` | `EventBatch -> ActionBatch` 路由；`PlayerJoin` 初始化玩家权限组并刷新入服模板；`PlayerLeave` 清理玩家；其它事件仅维护在线快照 | 全套 18 个 `ExternalEvent` |
| `src/lib.rs` | 完整 ABI 符号、配置热重载、时钟推进与禁用/卸载清理 | 见上 |

### 权限短路与防提权

宿主 `pw/world/external_commands.rs:338` 先派发 `ExternalEvent::Command`，非空动作立即短路。
无权限命令返回一条带占位符渲染的 `SystemMessage`，普通玩家的 `/gamemode`、`/give`、
`/tp`、`/clear`、`/op`、`/stop` 等不会到达宿主内置命令执行器；允许的命令返回空动作交给宿主。
`denied` 沿继承链传播且优先于 `permissions`（含 `*`），仅 `op` 列表中的玩家绕过；
需要完全放行的高权组应避免继承 `default` 的 `denied` 列表（示例见 `config/permissions.toml`）。
客户端 `minecraft:commands` 树与 Tab 补全裁剪属于审计 **E4**，本插件只做执行期拦截，
不能从客户端隐藏 OP 命令。

### 聊天格式、限流与可见性边界（审计 E11）

宿主 `pw/world/combat.rs:638` 先派发 `ExternalEvent::Chat`，非空动作即短路默认
`<name> text` 全服广播。本插件返回格式化 `SystemMessage`；限流/超长返回空文本
`SystemMessage` 哨兵（非空动作短路默认广播，空文本不产生可见消息，即静默拒绝）。

> **仅事件玩家可见**：`ExternalAction::SystemMessage` 在宿主中只写入事件玩家的 `out`
> （`pw/world/external_meta.rs:13`），其它玩家收不到格式化聊天与 join/leave 消息；
> `pw/world/session.rs:517` 还丢弃 `PlayerLeave` 返回动作。要实现全服广播与真正的
> 零帧静默拒绝需宿主最小扩展 **E11**（`BroadcastMessage` 或允许 Chat/Join/Leave 动作广播，
> 并消费 `PlayerLeave` 动作）；富文本颜色另需扩 `component_rich`。因此 `chat.toml`
> 默认 `leave_enable = false`，避免产生无效动作。

## 验证

```bash
cd plugins/lobby-acl-native
cargo build --offline --locked
cargo clippy --all-targets --offline --locked -- -D warnings
cargo test --offline --locked
```

`tests/native_abi.rs` 通过 `libloading` 真实加载产出的动态库，断言 ABI 版本、`describe`、
双配置 `config_read`、注册/启用、`qexed_native_call("dispatch")` 对 `Command`（允许/拒绝/
继承/OP）、`Chat`（格式化/占位符/限流/超长）、`PlayerJoin`/`PlayerLeave` 的动作结果、
`qexed_native_tick`、禁用/卸载清理与 `reload`；全程无 TCP。

## 许可

MIT（`license = "MIT"`）。

## 待主会话验证

1. 在隔离环境实测 `QEXED_PLAY_EVENT_SERVICE=qexed.lobby.acl.native` 与宿主的
   `install_external_bridge` 绑定（当前仅通过 `libloading` 验证 ABI 与 dispatch，未触碰运行中的 5 服）。
2. 与 `qexed.lobby.native` / `qexed.rpg1.compat` 的单桥接取舍：由谁统一提供 `dispatch`，
   或将本插件的权限门/聊天模块合并进唯一 DLL。
3. 若需全服聊天与进出消息广播，安排宿主 E11 扩展并同步调整 `chat.toml`。
4. 若需按权限裁剪客户端命令树与 Tab 补全，安排宿主 E4 扩展。
