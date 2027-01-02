# qexed.lobby.native（MIT 大厅原生动态库插件）

MIT 自研、`runtime = "native"` 的 `cdylib` 大厅插件，目标文件 Windows 为
`qexed_lobby_native.dll`，Linux 为 `libqexed_lobby_native.so`。仅依赖主仓 MIT 契约
`qexed_native_abi`、`qexed_plugin_api`、冻结的 `qexed_config` 1.0.0、`qexed_kernel`（事件契约）
与 `serde`/`serde_json`，配置由核心 `PluginConfigHost` 经 `PluginConfigRead` 事件提供
（规范化 JSON），**不包含、不链接、
不复制任何 GPL v4 源码或 `plugins/v4-compat`**；独立 workspace，不改 `crates/**` 与根 `Cargo.toml`。

## 接入方式

1. `cd plugins/lobby-native && cargo build --offline --locked`
2. 将产出的动态库放到 `<QEXED_ROOT>/plugins/qexed.lobby.native/`（与 `plugin.toml`、`config/lobby.toml` 同目录）。
3. 启动服务端时设置 `QEXED_PLAY_EVENT_SERVICE=qexed.lobby.native`：
   - `NativeLoader` 校验 `qexed_native_abi_version() == 1` 与 `qexed_native_describe()`；
   - 因导出 `qexed_native_call`，内核在 `on_register` 中以插件 ID 注册 `RemoteService`；
   - `install_external_bridge` 通过 `CoreSdk::call_remote("qexed.lobby.native", "dispatch", EventBatch JSON)`
     直接绑定本 DLL，**不经 GPL `v4-compat` 进程**。
   - 注意：全局外部桥接只有一条，不能与其它 `dispatch` 服务同时启用；与 `qexed.rpg1.compat`
     等需择一或等待宿主多播支持。

## 导出符号（T1 Native ABI v1）

必需：`qexed_native_abi_version`、`qexed_native_describe`、`qexed_native_create`、
`qexed_native_register`、`qexed_native_enable`、`qexed_native_disable`、
`qexed_native_unload`、`qexed_native_destroy`。
可选：`qexed_native_tick`（内核 `Phase::PreTick`，默认 50ms）、`qexed_native_call`。

`qexed_native_call` 方法：
- `dispatch`：解析 `EventBatch::from_json` → 返回 `ActionBatch::to_json`；对两段式缓冲
  尺寸探测做一次性结果缓存，避免同一次调用重复派发事件。
- `ping` / `state`（运行诊断 JSON）/ `reload`（重新读取配置）。

日志一律经 `host_api.log`，配置经 `host_api.config_read("lobby.toml")` 读取
（能力 `"fs.read" = ["config/**"]`）；**禁止 `println` 系宏**，**无任何 TCP/HTTP 连接**
（`Capabilities.net = false`）。

## 已实现功能（现有 ABI 已够）

| 功能 | 事件 / 动作 |
|---|---|
| `/lobby`、`/lobby status`、`/lobby refresh`、`/server [id|显示名|别名]` | `Command` → `SystemMessage`、`OpenMenu`、`ProxyConnect`、HUD 刷新；无关命令不拦截 |
| 入服兜底大厅路由 | `PlayerJoin` + `fallback.enable` + `default_lobby`，仅非大厅维度触发 `ProxyConnect`；权威首服路由仍属 Velocity |
| 大厅世界保护 | `RegisterEditRegion` 覆盖 `guard.regions`；`PlayerMove` 离开保护区域时按配置提示 |
| 大厅菜单 / 导航 | `/lobby` 触发 `status_menu.menu_id` 的 `OpenMenu`（静态菜单由宿主 `qexed_menus.toml` 提供） |
| `bungeecord:main` GetServers / ServerName | `PluginMessage` → `SendPluginMessage`（Java `writeUTF` 语义）定向回显；E5 落地后消费代理 `GetServers` 响应 |
| `ProxyConnect` 预检 | 服务器名合法性、已知服务器与状态、同服、代理开关；失败仅回 `SystemMessage` |
| BossBar 重发式刷新与周期公告 | `qexed_native_tick` → 每玩家待发队列 → 下一次 `dispatch` 刷出 `BossBar`、`SetActionBar`、`SetTitleFull`；占位符仅渲染插件自身输出 |
| NPC / 实体交互与传送 | `PlayerJoin` 按 key `EntityUpsert`（内存态重建）；`NpcInteract` 按 key + action 路由 `SystemMessage`/`ProxyConnect`/`Teleport`/`OpenMenu` |

默认配置全部保守（不主动跨服、不刷屏、不注册编辑区域、不生成 NPC），详见 `config/lobby.toml`。

## 宿主 ABI 不足项（审计 E1–E11）与安全降级

不改动 `crates/**`，以下能力按现有 ABI 降级实现或明确不可用：

| 编号 | 缺口 | 本插件降级 / 状态 |
|---|---|---|
| E1 | `ExternalEvent::UseItem` | 无导航物品右键事件；`/lobby` 通过命令树入口与静态菜单进入 |
| E2 | `ExternalAction::SetInventorySlot` + `custom_data` | 不下发导航物品、不写 PDC 防伪标记；不操作热键栏 |
| E3a | 宿主执行 `Menus::hotbar_items`/`fixed_slots_only` | 仅靠 `RegisterEditRegion` 保护世界；热键栏固定槽保护需宿主落实 |
| E3b | `ContainerClick` 前置取消 + `window_id`/`active_menu` | 不做动态锁槽与前置拦截 |
| E4 | 命令树/权限注入 | 仅在执行期拦截 `Command`；客户端 `minecraft:commands` 仍无 `/lobby` 节点，Tab 补全与按权限裁剪不可用 |
| E5 | 代理入站状态透传 | `bungeecord:main` 被宿主白名单接管；仅 `status_channel` 自定义文本/JSON 与 E5 后的代理响应可更新状态表，不做主动 TCP 探测 |
| E6 | `OpenDynamicMenu`/`RefreshOpenMenu` | 只支持静态 `OpenMenu(menu_id)`，无状态图标与打开中刷新 |
| E7 | 统一 `Placeholders` 渲染 | `placeholders.rs` 仅渲染插件自身 `SystemMessage`/`BossBar`/`ActionBar`/`Title` 文本，不渲染宿主静态菜单与侧栏 |
| E8 | BossBar 增量包 / flags / 每玩家可见性 | 重发 ADD 包（`flags=0`）刷新标题与进度，存在闪烁；无 flags 与持久每玩家隐藏 |
| E9 | `SetSidebar`/`ClearSidebar` | 侧栏计分板不可用 |
| E10 | `ProxyConnectResult` 回执 | 仅做发送前预检，无代理结果回执与代理模式真值检测（`preflight.require_proxy` 仅检查 `proxy_server_id` 是否配置） |
| E11 | `BroadcastMessage` + `PlayerLeave` 消费动作 | 公告/消息只回事件玩家，无全服 `SystemChat` 广播与 join/leave 模板 |

此外，实体为宿主内存态（重连/重启由 `PlayerJoin` 重新 `EntityUpsert`）；
`qexed_native_tick` 采用 `delta_ms` 累加而非墙钟时间，不假设与 PlayWorld 的 40ms tick 同拍。

## 验证

```bash
cd plugins/lobby-native
cargo build --offline --locked
cargo clippy --all-targets --offline --locked -- -D warnings
cargo test --offline --locked
```

`tests/native_abi.rs` 通过 `libloading` 真实加载编译产出的动态库，断言 ABI 版本、`describe`、
`config_read`、注册/启用、`qexed_native_call("dispatch")` 对 `Command`/`PlayerJoin`/
`PluginMessage`/`NpcInteract` 的 `ActionBatch`、`qexed_native_tick` 周期刷新与禁用/卸载清理；
全程无 TCP。

## 许可

MIT（`license = "MIT"`）。
