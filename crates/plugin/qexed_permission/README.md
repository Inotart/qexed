# `qexed_permission`（默认内置权限插件，MIT）

- 插件 ID：`qexed.permission`
- 运行时：`runtime = "static"`
- 清单：`crates/plugin/qexed_permission/plugin.toml`（经 `include_str!` 内嵌，声明服务 `qexed:permission`）
- 示例配置：`crates/plugin/qexed_permission/config/permissions.toml`（仅 schema 文档；配置文件 I/O 与 TOML 解析由核心独占，插件仅经 `PluginConfigRead` 消费规范化 JSON、`PluginConfigSave` 请求保存）

本插件**默认与原版 Minecraft Java Edition 权限一致**：无精细配置时只按 OP level 0..4 门控命令，`ops.json` 的读写由核心/宿主提供（插件定义 `PermissionStore` trait + 内存默认实现，不直接读文件）。声明精细配置后启用类 LuckPerms 的组/节点模型；第三方插件可通过 `PermissionHook` 顶替默认实现；`qexed.database` 服务为**可选**依赖，无数据库插件时独立工作。

---

## 1. 原版权限级别表（Minecraft Wiki 核对）

依据 [Permission level](https://minecraft.wiki/w/Permission_level) 与 [Command#Permission_levels](https://minecraft.wiki/w/Command#Permission_levels)（当前 Wiki 命令表位于 [Commands](https://minecraft.wiki/w/Commands) 的 Java Edition 列表）。等级**累积**：等级 *n* 包含所有 *< n* 的能力。

| OP level | Wiki 称谓 | 能力 / 命令范围 | 代表命令（默认门控） |
| --- | --- | --- | --- |
| `0` | Operator（基础） | 无 OP 时所有玩家均为 level 0；仅 level 0 命令；可开启调试 TPS 图、查看命令方块输出 | `help`、`list`、`me`、`msg`/`tell`/`w`、`teammsg`/`tm`、`trigger`；qexed 扩展 `plugins`、`spawn`、`tps`、`version`、`seed`（见下方差异说明） |
| `1` | Moderator | 可绕过出生点保护（**不解锁任何新命令**） | 无新增命令（`bypasses_spawn_protection(1) == true`） |
| `2` | Gamemaster | 更多游戏命令；命令方块、Test Block GUI、F3+I 复制 NBT、F3+F4 切换游戏模式、目标选择器 | `gamemode`、`tp`/`teleport`、`give`、`time`、`clear`、`xp`/`experience`、`say`、`reload`、`setblock`、`fill`、`summon`、`scoreboard` 等 |
| `3` | Admin | 多人管理命令 | `op`、`deop`、`ban`、`ban-ip`、`banlist`、`pardon`、`kick`、`whitelist`、`tick`、`debug`、`setidletimeout`、`transfer`；qexed 扩展 `dimension` |
| `4` | Owner | 全部服务器管理命令 | `stop`、`save-all`、`save-off`、`save-on`、`perf`、`jfr`、`publish`、`unpublish` |

### 默认表与 Wiki 的差异（可配置修正）

| 命令 | 本插件默认 | Wiki（多人 Java） | 说明 |
| --- | --- | --- | --- |
| `plugins`、`spawn`、`tps` | `0` | 原版无此命令 | qexed 内建信息/传送命令，按任务约定置于 level 0 |
| `version`、`seed` | `0` | `2`（单人 `0`） | qexed 默认视为公开信息，按任务约定置于 level 0；若要严格对齐 Wiki 多人原版，在 `command_levels` 设 `version = 2`、`seed = 2` |
| `dimension` | `3` | 原版无此命令 | qexed 维度管理扩展，按世界/多人管理置于 level 3 |
| `reload` | `2` | `2` | 按 Wiki 核对后采用 level 2（而非粗略归入 3/4） |

- 未收录在命令表中的命令默认要求 level `2`（fail-closed），避免非 OP 执行未知管理命令。
- `OpEntry` 与 `ops.json` 字段兼容：`uuid`、`name`、`level`（缺省 `4`）、`bypassesPlayerLimit`；读入 level > 4 时夹取到 4，非 OP 等价 level 0。
- `PermissionStore::set_op(player, Some(level))` / `None` 用于宿主把 `ops.json` 变更同步进插件；插件自身不写 `ops.json`。
- level 1 能力辅助：`bypasses_spawn_protection(level)`、`can_use_command_blocks(level)`。

---

## 2. 精细权限模式（配置声明后启用）

无配置文件 / 空配置 → 保持上节原版语义。当核心推送的 `permissions.toml` 含 `enable = true`，或声明了任意 `[groups.*]` / `[users.*]` 时，自动切换到精细权限模式；`PluginConfigRead` 热更新立即生效，非法 JSON 告警并保留先前配置（初始即原版默认）。

### Schema（`plugins/qexed.permission/config/permissions.toml` 经核心转为规范化 JSON）

| 顶层字段 | 默认 | 语义 |
| --- | --- | --- |
| `enable` | `false` | 显式开启精细权限模式；声明组/用户也会自动开启 |
| `default_group` | `"default"` | 未显式分组玩家的根组；空值安全回退 `"default"` |
| `allow_by_default` | `false` | 未命中任何节点时的兜底结果（默认 fail-closed） |
| `op_bypasses_deny` | `false` | 为 `true` 时 level 4 OP 可绕过显式 deny；默认**显式 deny 优先** |
| `denied_message` | `` "You do not have permission to run `{command}`" `` | 拒绝文案模板；支持 `{player}`、`{command}`、`{node}`、`{group}`、`{required_level}`、`{op_level}` |
| `[groups.<name>]` | `{}` | `permissions`（allow 节点）、`denied`（deny 节点）、`inherits`（父组列表） |
| `[users.<key>]` | `{}` | 键为玩家名或 UUID（大小写不敏感）；`group`（主组）、`groups`（附加组）、`permissions`、`denied` |
| `[command_levels]` | `{}` | 命令根名 → OP level `0..4`（越界夹取）；覆盖原版表与原版模式门控 |
| `[command_nodes]` | `{}` | 命令/子命令 → 权限节点映射，如 `lobby = "lobby.use"`、`"lobby.status" = "lobby.status"` |
| `[database]` | 省略 | `enabled: Option<bool>`（省略＝检测到 `qexed.database` 即启用，`false` 强制内存）、`table`（默认 `"qexed_permissions"`） |

### 节点与继承语义

1. **命令解析**：`/gamemode creative` → 根 `gamemode`，节点 `gamemode.creative`；`/gamemode` → 根与节点均为 `gamemode`。先按 `command_nodes` 精确映射完整节点或根，再做权限匹配；匹配时同时检查完整节点与根，保证 `lobby.use` 允许 `/lobby status` 一类用法。
2. **通配**：`*` 匹配一切；`prefix.*` 匹配 `prefix` 本身及 `prefix.<任意子层级>`（如 `gamemode.*` 匹配 `gamemode`、`gamemode.creative`，不匹配 `gamemodex`）；其余为精确匹配（大小写不敏感、`trim` 规范化）。
3. **继承链**：`inherits` 与 `permissions` 中的 `group.<名>` 均触发递归继承（参考 v4 语义，独立 MIT 实现）。DFS 带环检测：遇到回边时 `log::warn!` 并安全忽略该边，不会死循环；`validate_inheritance_cycles(&config)` 可返回全部检测到的环用于诊断。`denied` 沿继承链向下传播。
4. **优先级**：显式 `deny`（组链 + 玩家覆盖） > 显式 `allow` > `allow_by_default`；`op_bypasses_deny = true` 且 level 4 OP 时 `OpBypass` 优先。
5. **玩家覆盖**：配置 `[users.<key>]` 为静态覆盖；`PermissionStore::save_user` 写入动态覆盖（可来自 `qexed.database`），两者合并后应用；动态记录加载失败仅告警并回退配置，不崩溃。
6. **拒绝文案**：`PermissionDecision.message` 在允许时为空串，拒绝时为渲染后的 `denied_message`。

示例：

```toml
enable = true
default_group = "default"
allow_by_default = false
denied_message = "你没有权限执行 `{command}`（组：{group}）"

[command_levels]
version = 2
seed = 2

[command_nodes]
lobby = "lobby.use"
"lobby.status" = "lobby.status"

[groups.default]
permissions = ["help", "list", "plugins", "spawn", "version", "seed", "tps"]
denied = []
inherits = []

[groups.vip]
permissions = ["group.default", "gamemode.*", "tp", "give"]
denied = ["gamemode.spectator"]
inherits = ["default"]

[groups.admin]
permissions = ["*"]
denied = ["stop"]
inherits = []

[users.Steve]
group = "vip"
permissions = ["time"]
denied = ["op"]
```

---

## 3. 顶替语义（`PermissionHook` / `PermissionRegistry`）

- `QexedPermissionPlugin::on_register` 通过 `ctx.provide` 提供 `PermissionRegistry`（服务名 `qexed:permission`），并以 `register_default("qexed.permission", DefaultPermissionHook)` 注册**默认/兜底**实现；若宿主已提供 `PermissionRegistry` 或 `PermissionStore`，插件直接复用。
- 第三方插件实现 `PermissionHook`（所有方法均有原版默认实现，只需覆写关心的部分），在 `on_register` 调用 `PermissionRegistry::install(ctx, hook)` 或 `register` / `register_with_priority` 即**短路顶替**默认实现；优先级数值越大越优先，同优先级后注册优先。
- 第三方插件禁用/卸载时 `on_cleanup` 自动 `unregister`，默认实现无需重启即恢复；若注册表完全清空，仍有内核级原版 level 0..4 兜底，判定永不为空。
- 控制台命令默认由 `check_console` 放行（与 v4 一致）。

---

## 4. 可选数据库接线点（`qexed.database`，不硬依赖）

本 crate **不依赖 `qexed_database` crate**，只定义 `DatabaseServiceDescriptor`、`DatabasePermissionBridge` trait 与请求/响应 JSON（`DatabasePermissionRequest` / `DatabasePermissionResponse`）。`qexed.database` 插件或宿主桥接层只需向 `ServiceRegistry` 提供两个服务：

```rust
use std::sync::Arc;
use qexed_kernel::ServiceRegistry;
use qexed_permission::{DatabaseServiceDescriptor, DatabasePermissionBridge, detect_database_bridge};

services.provide(Arc::new(DatabaseServiceDescriptor::database()))?;
services.provide(my_bridge as Arc<dyn DatabasePermissionBridge>)?;
let bridge = detect_database_bridge(&services); // Some(...) 时启用持久化
```

桥接 trait：

```rust
pub trait DatabasePermissionBridge: Send + Sync + 'static {
    fn service_id(&self) -> &str { "qexed.database" }
    fn execute_json(&self, request_json: &str) -> Result<String, String>;
}
```

请求/响应 JSON 示例：

```json
// SaveUser
{"op":"save_user","table":"qexed_permissions","player":"steve","groups":["vip"],"allow":["tp"],"deny":["stop"]}
// LoadUser 响应
{"ok":true,"groups":["vip"],"allow":["tp"],"deny":["stop"]}
// 失败响应
{"ok":false,"error":"connection lost"}
```

- `HybridPermissionStore` 在检测到 `qexed.database` 服务且配置未设 `database.enabled = false` 时，将玩家权限组/节点覆盖持久化到数据库，并保留内存缓存；请求失败或响应非法时记录 `log::warn!` 并回退内存缓存，行为与纯内存路径完全一致。
- OP level 与 `ops.json` 的读写仍由核心/宿主通过 `PermissionStore` 提供，不由本插件直接访问文件。
- **无数据库插件时独立工作**：`detect_database_bridge` 返回 `None`，`HybridPermissionStore` 退化为 `MemoryPermissionStore`（`backend_name() == "memory"`），原版与精细权限判定完全一致。

---

## 5. 限制

- **不实现完整 LuckPerms 命令/API**：不提供 `/lp` 系列管理命令、权重/过期时间/上下文/服务器上下文/元数据存储；动态权限覆盖通过 `PermissionStore::save_user` 与配置 `[users.*]` 表达。
- **不做网络同步**：权限判定为单进程内存态；多实例部署时由宿主/数据库插件自行同步数据源，本插件不广播权限变更。
- **不直接读写 `ops.json` 或插件配置文件**：配置经核心 `PluginConfigRead` / `PluginConfigSave` 事件；OP 数据经注入的 `PermissionStore`。
- **不依赖任何 TOML 解析库**：严格遵守插件新规（禁 `toml` / `toml_edit` / `qexed_toml`）。
- **禁止 println 系宏**：仅使用 `log::warn!` 等日志宏。

---

## 6. 验证

```bash
cargo test -p qexed_permission --offline
cargo clippy -p qexed_permission --all-targets --offline -- -D warnings
```

`tests/permission.rs` 覆盖 19 项：Wiki OP level 0..4 门控、非 OP level 0、组继承与环检测、显式 deny 优先、通配节点、玩家覆盖、命令节点/级别映射、顶替/恢复与优先级、拒绝文案占位符、配置事件热更新与保存、可选数据库有无两路径与失败降级、非法配置安全降级、控制台放行及 `PluginManager` 生命周期清理。
