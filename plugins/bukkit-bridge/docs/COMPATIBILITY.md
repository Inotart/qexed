# T3-0/T3-1 Bukkit/Paper JVM 子进程桥 MVP：覆盖矩阵与不兼容清单

> 状态：**T3-2/T3-3/T3-4 API 补齐，B1 ≥8/12、B2 ≥15/22 与 B3 ≥14/23 真实 jar 门禁均已通过**（B1：联合 9/12；B2：联合 15/22；B3：联合 14/23，`INCOMPATIBLE=3`）。
> 宿主已由 `crates/plugin/qexed_bukkit_bridge` opt-in 进程插件接入 `qexed.play.events` 并完成真实 JVM `dispatch` 端到端回合；B3 批次与 5 服全量切换未完成，**不声称解决完整 SI-1**；
> 明确不做同进程 JNI、不兼容 NMS（`net.minecraft.*` / `org.bukkit.craftbukkit.*`）。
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
| 基础对象 | `Location`/`World`/`Material`(最小枚举)/`GameMode`/`NamespacedKey`/`ChatColor`/`Player`/`OfflinePlayer`/`Block`/`EntityType`/`SpawnCategory`/`Advancement`/`GameRule` |
| 服务与跨插件加载 | `org.bukkit.plugin.ServicesManager`（接口）/`RegisteredServiceProvider`/`ServicePriority`/`Bukkit.getServicesManager()`；`PluginClassLoader` 兄弟插件类委派（跨插件 API 如 `com.qexed.pyrpc.api.EventCodec`、`com.qexed.database.api.DatabaseAPI`）；`PluginLoader.enable` 捕获 `Throwable` 隔离单 jar 崩溃 |
| 第三方运行库子集 | `org.slf4j.Logger`/`LoggerFactory`、`com.google.gson.{Gson,JsonObject,JsonElement,JsonParseException,reflect.TypeToken}`、`net.kyori.adventure.text.{Component,TextComponent}`、`io.netty.util.AttributeKey`/`io.netty.channel.{Channel,ChannelHandler,ChannelHandlerContext,ChannelFuture}`、`com.google.common.{base.Splitter,collect.*,io.ByteStreams,util.concurrent.ThreadFactoryBuilder}`、`com.mojang.authlib.{GameProfile,properties.*}`；白名单只读引入 `mysql-connector-j-9.2.0.jar` 与 `sqlite-jdbc-3.49.1.0.jar` |
| Folia/Paper 调度与事件 | `GlobalRegionScheduler`/`RegionScheduler`/`AsyncScheduler`/`ScheduledTask`、`BukkitTask`/`BukkitRunnable`、Paper 兼容签名（`JavaPlugin.getCommand(): PluginCommand`、`JavaPlugin.getConfig(): FileConfiguration`、`Messenger.registerIncomingPluginChannel(): PluginMessageListenerRegistration`、`BukkitScheduler.runTask*(): BukkitTask`、`YamlConfiguration.options()/isSet()/addDefault()`），`PlayerChangedWorldEvent`/`PlayerRespawnEvent`/`PlayerAdvancementDoneEvent`/`CreatureSpawnEvent`/`PreCreatureSpawnEvent`/`WorldLoadEvent`/`FurnaceExtractEvent`/`PluginDisableEvent` |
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

### B1 ≥8/12 真实 jar 门禁实测（T3-2 后）
- 只读复制 `E:\浅屿闲游\server\{lobby,rpg1,dungeon,contract,bossgame}\plugins\` 中的 12 个 B1 jar 到临时目录，绝不写入 5 服目录、绝不启停 5 服。
- 单 jar 隔离：`VERIFIED=6`（`QexedJoinShield`、`database`、`no_advancement`、`nospawn`、`pyrpc`、`PlaceholderAPI`），`DEGRADED=3`（`Limiter`、`QexedZeroAuth`、`queue_bridge` 仅因隔离缺硬依赖 `pyrpc`/`database`），`INCOMPATIBLE=3`。
- 12 jar 批量：联合 `VERIFIED=9/12`（`QexedZeroAuth`、`queue_bridge`、`sync` 在批量中成功启用，Describe + 最小 `PlayerJoin`/`Command` 事件批 `dispatch_ok=true`），高于 B1 门禁 ≥8/12。
- 仍不兼容：`LuckPerms`（自定义 `luckperms-bukkit.jarinjar` 加载器与 bootstrap logger，需独立服务桥/等价实现）、`floodgate`（需 `net.minecraft.server.MinecraftServer` NMS 与 Guice 注入器，按 D1 明确拒绝 NMS）；真实 `qexed_play_world` 事件/动作双向接线已由 `qexed_bukkit_bridge` opt-in 进程插件提供（见其 README），B2/B3 仍待后续里程碑。

### B2 ≥15/22 真实 jar 门禁已通过（T3-3 API 补齐后）
- `tests/b2_gate.rs` 只读复制 B2 22 个代表 jar 到临时目录；批量阶段与 B1 12 个基础 jar 同目录 stage，模拟 5 服真实部署与兄弟插件委派，**绝不写 5 服目录、绝不启停 5 服**。
- 实测演进：基线 `COMBINED_VERIFIED=1/22` → 补齐跨插件 API 与 Bukkit/Adventure/Geyser 子集后 `VERIFIED=13 DEGRADED=9 INCOMPATIBLE=0 COMBINED_VERIFIED=15/22 ≥ 15`（`MIN_VERIFIED=15`）。DEGRADED 9 个均仅因隔离环境缺 `pyrpc`/`database`/`QexedChat`/`QexedCore`/`task` 等硬依赖，批量阶段已按兄弟插件委派解析。
- 补齐范围：跨插件 `com.qexed.{database.api, pyrpc.api, entitylevel.api}`；Bukkit `Chunk`/`World.getLoadedChunks`/`Recipe`/`ItemStack`/`ItemMeta`/`Projectile`/`Item`/`Inventory`/`PotionEffect`/`Enchantment`/`Vector`/`HandlerList.unregisterAll(Plugin)`/`MemorySection` 配置重载与 14 个事件；Adventure `HoverEventSource`/`TextReplacementConfig`/`LegacyComponentSerializer`；Geyser Cumulus `Form`/`ModalForm`；GsonBuilder；并修复 `BridgeServer.unregisterPlugin` 对不可变集合调用 `removeIf` 的桥自身缺陷。
- 仍待：B3 批次已达标（见下）、真实 5 服全量切换与 SI-1 解除，以及客户端实机验证（SI-2）。

### B3 ≥14/23 真实 jar 门禁已通过（T3-4 API 补齐后）
- `tests/b3_gate.rs` 只读复制 B3 23 个代表 jar（含 `?` 占位对应的 `QexedElement-1.0.0.jar`、`npc` 与 `qexed-bossgame`），批量阶段与 B1+B2 共 34 个基础 jar 同目录 stage（模拟 5 服 57 插件部署），**绝不写 5 服目录、绝不启停 5 服**。
- 实测演进：基线 `COMBINED_VERIFIED=3/23` → `VERIFIED=11 DEGRADED=9 INCOMPATIBLE=3 COMBINED_VERIFIED=14/23 ≥ 14`（`MIN_VERIFIED=14`）。DEGRADED 9 个均仅因隔离缺硬依赖，批量已解析。
- 补齐范围：BossBar、Adventure `TextColor`、`Bukkit.getOnlinePlayers`/`NamespacedKey.fromString`/`ChatColor.translateAlternateColorCodes`/`JavaPlugin.saveResource`/`CommandSender.sendMessage(Component)`/`Plugin.getConfig`、`ConfigurationSection.getMapList`、Guava `HashMultimap`/`Multimap`/`CacheBuilder`、Log4j2 facade、`Sound`/`BlockFace`/`EquipmentSlot`/`BlockData`/`ArmorStand`/`Arrow`/`ProjectileSource`/`InventoryHolder`、Geyser Cumulus `SimpleFormResponse` 与 14 个 Bukkit/Paper 事件。
- 剩余 3 个 INCOMPATIBLE（按 D1 边界）：`QexedElement`（`paper-plugin.yml` 专有 bootstrap，当前仅解析 `plugin.yml`）、`Dominion`（自定义 jar-in-jar 与跨插件加载器约束冲突 + NMS 分支）、`WorldEdit`（重度 Guava 内部 API 与 NMS 分支）。真实客户端行为与 5 服切换仍待实机验收，**不声称解决 SI-1**。
