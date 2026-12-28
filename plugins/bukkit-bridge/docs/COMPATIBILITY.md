# T3-0/T3-1 Bukkit/Paper JVM 子进程桥 MVP：覆盖矩阵与不兼容清单

> 状态：**MVP 原型**，**不声称解决完整 SI-1**。本工作仅交付独立 workspace 的进程协议与最小 `org.bukkit.*` API 子集，
> 未接入宿主 `qexed_server` / `qexed_play_world`，未加载 B1 批次任何真实 Paper jar，B1 ≥8/12 门禁尚未验证。
> 设计基线：`.opencode/docs/t2-t3-plugin-runtime-plan.md` §3/§4.1–4.2、SI-1、`qexed_plugin::process` v1、`qexed_plugin_api::bridge`。

## 1. 架构与边界

```
qexed_bukkit_host (独立 Rust workspace, 零宿主依赖)
  │  u32 body_len LE + u8 version + u32 seq + u8 op + payload
  │  stdin/stdout 仅帧；stderr 日志；超时/崩溃检测 + 自动重启
  ▼
qexed.bridge.Main (OpenJDK 25 子进程，无 Maven/Gradle 外部依赖)
  ├─ 自写 org.bukkit.* 兼容层（不复制 Paper/CraftBukkit 源码）
  ├─ PluginClassLoader（每 jar 一个 URLClassLoader，父加载器=桥 API）
  └─ 自写 Java 测试插件集（qexed-bukkit-bridge-tests）
```

- 明确**不做同进程 JNI**、**不兼容 NMS**（`net.minecraft.*` / `org.bukkit.craftbukkit.*`）。
- 协议 v1：`OP_PING=1`、`OP_GENERATE=2`（不支持，返回 status 1）、`OP_SHUTDOWN=3`、`OP_DESCRIBE=4`、`OP_CALL=5`、`OP_NOTIFY=6`；status `0/1/255`（255 = `STATUS_PUSH` 主动推送）。
- `Call("dispatch")` 接收 `EventBatch` JSON 返回 `ActionBatch` JSON，与 `qexed_plugin_api::bridge` 的 serde 外部标签口径逐字段一致（含 `#[serde(default)]` 兼容旧 JSON）。

## 2. 已覆盖 API（MVP）

| 组 | 覆盖内容 |
|---|---|
| 生命周期 / 清单 | `plugin.yml` 子集解析：`name`/`main`/`version`/`api-version`/`load`/`depend`/`softdepend`/`loadbefore`/`commands`(aliases/usage/permission)/`permissions`(default)；依赖拓扑、缺失硬依赖与环检测；`JavaPlugin.onLoad/onEnable/onDisable`、`getDataFolder`、`getLogger()`（标准 JUL → stderr） |
| 事件 | `Event`/`Cancellable`/`EventHandler`/`EventPriority`/`ignoreCancelled`/`HandlerList`/`Listener`；`PlayerJoinEvent`、`PlayerQuitEvent`、`AsyncPlayerChatEvent`、`PlayerCommandPreprocessEvent`、`PlayerDeathEvent`、`PlayerMoveEvent`、`PlayerInteractEvent`、`BlockBreakEvent`、`BlockPlaceEvent`、`EntityDamageEvent`、`EntityDamageByEntityEvent`、`EntityDeathEvent`、`InventoryClickEvent`；`@EventHandler` 反射上报兴趣集，未订阅事件零回调 |
| 命令与权限 | `CommandExecutor`/`TabCompleter`/`CommandSender`/`ConsoleCommandSender`/`Command`；`plugin.yml` commands + aliases + `permission` default(true/false/op) |
| 调度器 | `BukkitScheduler::{runTask, runTaskLater, runTaskTimer, runTaskAsynchronously, runTaskLaterAsynchronously, runTaskTimerAsynchronously, cancelTask, cancelTasks, cancelAllTasks}`；`BukkitTask`；同步任务在桥线程、异步走 daemon 池，由 dispatch/notify("tick") 推进 tick |
| 配置 | `ConfigurationSection`/`MemorySection`/`FileConfiguration`/`YamlConfiguration` 子集：`getConfig`/`saveConfig`/`reloadConfig`/`saveDefaultConfig`、点路径读写、YAML 读写（自写解析/序列化，无 SnakeYAML） |
| 插件消息 | `PluginMessageListener`/`Messenger`：`registerIncomingPluginChannel`/`registerOutgoingPluginChannel`；`Notify("PluginMessage")` → 入站回调，`Player.sendPluginMessage` → `STATUS_PUSH("SendPluginMessage")` 出站 |
| 基础对象 | `Location`/`World`/`Material`(最小枚举)/`GameMode`/`NamespacedKey`/`ChatColor`/`Player`/`Block` |
| 协议/观测 | `Ping`/`Describe`/`Call`/`Notify`/`Shutdown`/`STATUS_PUSH`；`Call("plugins"|"commands"|"stats"|"subscriptions"|"push"|"kill")`；超时、异常退出、`crash_count` 与自动重启 |

## 3. 明确未覆盖 / 不兼容（不得据此声称 SI-1 已解决）

- **NMS 与内部实现**：`net.minecraft.*`、`org.bukkit.craftbukkit.*`、CraftBukkit 字段/NMS 反射、字节码注入/Mixin、同进程 native jar（如 `Dominion/versions/v26_3` 的 `NMSDialogFactoryImpl`、`PistonGuard` NMS 分支）。
- **经济与服务注册**：Vault `net.milkbowl.vault.economy.Economy`、`ServicesManager`/`ServicePriority`、PlaceholderAPI `PlaceholderExpansion` 与 `%xxx%` 格式化（T3-3）。
- **持久化与容器**：`PersistentDataContainer`(PDC)、`ItemStack`/`ItemMeta`/`CustomModelData`/附魔/药水、`Inventory`/`InventoryView`/配方/铁砧/熔炉（T3-2）。
- **世界与实体权威**：`BlockState`/`BlockData`/`Chunk` 读写、真实 `World` 查询、`Entity`/`LivingEntity` 完整属性与 `AttributeInstance`、`ArmorStand`/`ItemDisplay`/`TextDisplay`/`BlockDisplay`、刷怪/弹射物/寻路（T3-2/T3-4）。
- **HUD 与表现**：Adventure `Component`、`Title`/`ActionBar`/`BossBar`/`Scoreboard`/`Sidebar`/`TabList`/`PlaySound`/`Advancement`、基岩表单与 Floodgate API（T3-3）。
- **存储/跨服/领地**：数据库连接池、跨服 pub-sub、DominionAPI/WorldEdit 等价、Folia `RegionScheduler`/区域所有权（T3-4）。
- **高级事件**：`PlayerTick`/`PlayerMove` 热事件默认不逐实体派发；`MiningSpeed`/`BlockDrops`/`BlockStep`/`UseItemOn`/`NpcInteract` 尚未映射到完整 Bukkit 语义；未做每插件看门狗预算与 `-Xmx` 之外的资源限额。
- **宿主集成**：尚未新增 `qexed_bukkit_host` 到宿主 `crates/plugin/`，未对接 `qexed_play_world::external_bridge` 与 `EventBatch v2`，未加载任何真实 B1 生产 jar。

## 4. 构建与验证

```powershell
# 编译 Java 桥（仅 javac，无 Maven/Gradle）
.\plugins\bukkit-bridge\build.ps1
# 编译并打包 3 个自写测试插件
.\qexed-bukkit-bridge-tests\build.ps1
# Rust 宿主 workspace 检查/测试/Clippy
cargo check --manifest-path plugins/bukkit-bridge/Cargo.toml --all-targets
cargo test   --manifest-path plugins/bukkit-bridge/Cargo.toml --all-targets
cargo clippy --manifest-path plugins/bukkit-bridge/Cargo.toml --all-targets -- -D clippy::disallowed_macros
# 只读确认宿主依赖面无新增
cargo tree -p qexed_server
```

`JAVA` 环境变量可覆盖默认 `C:\Users\12198\.jdks\openjdk-25.0.2\bin\java.exe`；无 JDK 或 Java 产物缺失时集成测试优雅跳过并输出 `SKIP:` 原因。
