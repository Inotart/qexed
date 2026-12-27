# 浅屿闲游 rpg1 首批插件移植规格：Java 行为 → qexed 宿主 API 映射与数据迁移（M33/M35 输入）

> 文档状态：只读分析产出（对应 `.opencode/todo.md` S33.3.1 / T35.1 输入；新建文档，不改代码）。
> 日期：2026-12-27。约束：不引入 Bukkit/Paper JVM 桥；目标运行时为 qexed 原生插件体系（Rust T0/T1 / Process 插件 / v4-compat WASM 插件）；所有测试在 Docker/隔离环境执行，不触碰 5 服与用户游戏。
> 范围：首批 5 个核心插件 `entity_level`、`entity_model`、`hudinfo`、`level_stats`、`nameplate`，以及依赖/配套 `spawn_level`、`join_shield`、`no_advancement`、`pyrpc` 通道；并给出数据迁移、宿主 API 缺口与按依赖排序的交付清单。
> 证据约定：`文件名:行号` 或 `文件名#方法`；配置键写作 `a.b.c`；不确定处标注「待核实」。
> 基线时间：2026-12-27（r1 工作树含 M33 第一批 PlayerAttack/BlockBreak/PlayerDeath/EntityAttackResult/受管实体 health，以及 Workstream A 的 MiningSpeed/BlockDrops）。
> 章节导航：§0 公共事实与 r1 基线 → §1–§5 核心 5 插件 → §6 宿主能力缺口汇总（5 插件）→ §7–§10 依赖插件与 pyrpc 通道（见文末续篇）→ §11 数据迁移 → §12 交付清单与并行性 → §13 风险/待核实/下一步。

---

## 0. 跨插件公共事实与关键差异（先读）

### 0.1 源码树与 rpg1 部署物不一致（必须注意）

| 项 | 事实 | 证据 |
|---|---|---|
| `level_stats` 源码 ≠ 部署 jar | 部署的 `server/rpg1/plugins/LevelStats-1.1.0.jar` 中 `LevelStatsPlugin.class` 含 `player.enabled`、`bow.fix-stuck-arrow`、`bow.speed-base` 键与 `onShootBow(EntityShootBowEvent)` 方法、字段 `playerEnabled`/`fixStuckArrow`/`arrowSpeedBase`；源码树 `LevelStatsPlugin.java` 完全没有这些；源码 `core/build/libs/core-1.0.0.jar` 也没有 | 常量池扫描 `LevelStats-1.1.0.jar!com/qexed/levelstats/LevelStatsPlugin.class`；`LevelStatsPlugin.java:102-171, 393-526` |
| `level_stats` 源码资源 `config.yml` 旧于 Java 代码 | 源码 `core/src/main/resources/config.yml` 缺 `player.enabled`、`mob.health-mode/attack-mode/scale/dummy/profiles/armor-enabled`、`mob.attribute-max-health-cap`、`bow.speed-base`；但源码 Java 已读取其中大部分（默认值兜底） | `core/src/main/resources/config.yml:1-145` vs `LevelStatsPlugin.java:129-171, 219-359` |
| rpg1 `level_stats/config.yml` 与部署 jar 同步 | 含 `player.enabled: false`（注释：属性改由 Limiter 的 RPG 曲线统一管理，单写方；本插件只管怪物数值/饥饿池/弓箭）、`mob.health-mode: scale`、`mob.attack-mode: scale`、`mob.scale.*`、`bow.fix-stuck-arrow: false`、`exp.per-level: 0.11`、`exp.max-multiplier: 12.0` 等 | `server/rpg1/plugins/level_stats/config.yml:7-163` |
| `nameplate` 在 rpg1 未启用 | rpg1 只有 `Nameplate-1.0.0.jar.disabled`（31532B，早于源码，缺 `hide-vanilla-name` 等）和 `plugins/nameplate/config.yml` | `Get-ChildItem server/rpg1/plugins`；`Nameplate-1.0.0.jar.disabled` 常量池 |
| `entity_level` plugin.yml 占位符未展开 | 源码与 `core/build/resources/main/plugin.yml` 中仍是 `description: ${description}`、`version: '${version}'`（构建脚本无 `processResources expand`）；版本号取 `gradle.properties: version=1.0.0` | `entity_level/core/src/main/resources/plugin.yml:2-4`、`core/build/resources/main/plugin.yml`、`core/build.gradle.kts` |
| 其它 4 个配置一致 | `entity_model`、`hudinfo`（rpg1 文案不同）、`nameplate` 的 rpg1 config 与源码资源键集合一致；`entity_level` 完全一致 | 逐文件对比见各节 |

> 结论：`level_stats` 移植应以 **rpg1 `config.yml` + 部署 jar 行为** 为准；`player.enabled=false` 的精确分支（推测 `refresh()` 跳过玩家属性或整段跳过）「待核实」（建议用 `javap -c` 对部署 jar 确认，本次只读约束未执行）。

### 0.2 pyrpc 客户端协议（`floodgate:netease`）实测线格式

| 项 | 规格 | 证据 |
|---|---|---|
| 通道名 | `floodgate:netease`（`Pyrpc.CHANNEL`，注册 incoming+outgoing） | `pyrpc-plugin/.../Pyrpc.java:9,35-39` |
| 出站方法 | `ModEventS2C`；`EventCodec.encode` 生成 `[mod, system, event, payload]` 4 元数组 | `PyrpcSender.java:18-44`、`EventCodec.java:31-39` |
| 出站编码 | MessagePack 顶层数组 `["ModEventS2C", [mod, system, event, payload], nil]`；`compress=true` 恒走 **gzip**（`GZIPOutputStream`，magic `1f 8b`），无阈值判断 | `PyrpcSender.java:28-38`、`PyrpcCompression.java:36-43` |
| 入站解码 | `PyrpcMessageListener`：若 `isZlibCompressed`（zlib 头 `(cmf*256+flg)%31==0 && cmf&0x0f==8`）则 `Inflater` 解压，否则原样；再 MessagePack 解 `PyrpcMessage.fromValue`（数组或 map 两种根） | `PyrpcMessageListener.java:13-15`、`PyrpcCompression.java:11-34`、`PyrpcMessage.java:33-125` |
| 注意 | 出站 gzip、入站仅识别 zlib/raw，二者不对称；移植时解码端应同时容忍 gzip 与 zlib | 同上 |
| 下发对象 | `PyrpcSender.send(player, codec, value)` 只发给单个玩家；`hudinfo` 永远单发本人；`nameplate` 的 `set`/`remove` 同世界 48 格广播，`cast`/`cast_end` 发 `getTrackedBy()` 玩家（实体为玩家时补发本人） | `PyrpcSender.java:18`、`HudInfoService.java:81,103`、`NameplateService.java:190-214` |
| 事件分发 | 客户端按 `payload["event"]` 分发（`qexed_hudinfo` / `qexed_nameplate`） | `HudInfoEventCodec.java:9-19`、`NameplateCodec.java:8-15` |

### 0.3 `qexed:entity_meta` 通道（Geyser 侧真实协议）

| 项 | 规格 | 证据 |
|---|---|---|
| 通道 | `qexed:entity_meta`（Paper 出站插件消息 → Velocity/Geyser；Geyser 在 `GeyserVelocityPlugin` 注册 `qexed:entity_meta` 并转 `QexedEntityMeta.handle`） | `Geyser-1.21.130/ENTITY_META.md:35-37,85`、`GeyserVelocityPlugin.java:86,220` |
| 载荷 | UTF-8 纯文本，多行 `\n`；单行新格式 `uuid\|level\|name\|hide`（4 段）；旧格式 `uuid\|level\|hp\|maxHp\|name\|hide`（6 段）仍可解析但 **hp/maxHp 被忽略** | `ENTITY_META.md:39-54`、`QexedEntityMeta.java:152-174` |
| 解析规则 | `p.length>=6` → `name=p[4]`, `hide=isTrue(p[5])`；否则 `name=p[2]`, `hide=isTrue(p[3])`；`hide` 接受 `true`/`1`（大小写不敏感）；`level` 非数字→0 | `QexedEntityMeta.java:152-189` |
| 缓存 | `ConcurrentHashMap<UUID,Meta>`，上限 4096，满时按 `updatedAt` 淘汰最旧 1/4；收到后立即 `notifyRefresh(uuid)` 让所有会话重走 `setNametag` | `QexedEntityMeta.java:31-34,171-177,212-219` |
| 名字组装 | `[lv.<level>] <name> <hp>/<maxHp>`；血量取实体自身 Java 属性（`health`/`maxHealth`），不再由通道提供；整数不带小数点，非整数一位小数 | `QexedEntityMeta.java:52-126,239-243`、`ENTITY_META.md:56-64,90-96` |
| 默认/回退 | 未收到通道数据：`compose(uuid)` 返回空串；`compose(uuid, fallback, true)` 用等级 1、20/20；`hide=true` → 空串；`level<=0 && !useDefaults` → 仅返回 fallback 名（不拼等级） | `QexedEntityMeta.java:76-126` |
| customName 语义 | `@cet_xxx`（无尾 `@`）→ 切模型 + 名字全由 `QexedEntityMeta.compose(uuid)` 组装；`@cet_xxx@Npc` → 切模型且不显示文字；`@cet_xxx@Npc@我跑路了` → 只显示「我跑路了」；`@Npc`/`@Npc@文字` 同理；普通名字 `xxx` 包装 `[lv.1] xxx 20/20`；未设 customName 用实体类型中文名；掉落物 `物品 x数量` | `ENTITY_META.md:5-21` |
| 隐藏名单 | 代理配置 `plugins/Geyser-Velocity/qexed_entity_name.json` 的 `hide` 列表（默认船/矿车/展示框/盔甲架/经验球/投掷物等），重启代理生效 | `ENTITY_META.md:98-113` |
| 发送方现状 | `entity_level` 发 `uuid\|level\|\|false`（恰 4 段，name 空、hide=false）；`nameplate` AutoNameService 发 6 段 `uuid\|level\|hp\|max\|name\|false`（hp/max 会被 Geyser 忽略） | `EntityLevelPlugin.java:113-124`、`AutoNameService.java:323-337` |

### 0.4 r1 宿主基线速览（移植的出发点）

| 维度 | 现状 | 证据 |
|---|---|---|
| `ExternalEvent` | 17 个变体：PlayerJoin/Leave/Tick/Move、Chat、Command、BlockBreak、BlockPlace、ContainerClick/Close、PlayerDeath、PlayerAttack、BlockStep、UseItemOn、NpcInteract、MiningSpeed、BlockDrops；**无**实体生成/死亡/等级变化/伤害/饥饿/进食/射箭/传送/重生/切维度/追踪/自定义载荷 | `qexed_plugin_api/src/bridge.rs:41-173` |
| `ExternalAction` | 22 个变体：SystemMessage、Teleport、GiveItem、ResetInventory、Velocity、DamagePlayer、SetTitle（退化为 `system_msg`）、OpenMenu、SetBlock、BreakBlock、RegisterEditRegion、BossBar、RemoveBossBar、SetPlayersVisible、Transfer、ProxyConnect、EntityUpsert/Move/Remove、EntityAttackResult、MiningSpeedResult、BlockDropsResult；**无**实体/玩家 KV、属性、血量上限、动作栏/标题真包、插件消息、实体改名/可见性、死亡掉落/经验 | `bridge.rs:203-324`、`world.rs:3060-3384` |
| 受管实体 | `EntityRecord{entity_id,uuid,key,dimension,entity_type,x,y,z,yaw,pitch,display_name,main_hand_event,off_hand_event,attack_event,health}`；`health` 默认 20.0，仅被 `EntityAttackResult` 扣减，≤0 移除并广播 remove_entities；无 max_health/攻击/护甲/等级/模型/可见性/KV；只有 `add_entity` + `set_entity_data`（index 2 自定义名 + index 3 恒 true） | `world.rs:94-112,3231-3266,3338-3411,3413-3465`、`codec.rs:930-942` |
| 玩家生存 | `SurvivalState{health,food,saturation,exhaustion,dead,fall_start_y,regen_ticks,starve_ticks,void_ticks}`；`MAX_HEALTH=20.0` 常量、`MAX_FOOD=20`；无属性（MAX_HEALTH/ATTACK_DAMAGE/ARMOR）；无进食/消耗流程、无弹射物/弓箭系统 | `player.rs:20-29,405-532`；`world.rs`/`player.rs` 全文 grep 无 consume/eat/projectile/arrow/bow |
| 玩家持久化 | `<save>/playerdata/<uuid>.dat` gzip 命名 NBT：`DataVersion,Dimension,Pos,Yaw,Pitch,GameMode,Selected,Health,Food,Saturation,XpProgress,XpLevel,XpTotal,Inventory`；**无 PDC 等价物** | `player.rs:797-840,843-948` |
| 命令 | `PlayWorld::execute_command_for` 先派发 `ExternalEvent::Command`，有非空 actions 就返回；否则走内置 `commands::parse`（help/list/version/plugins/seed/spawn/gamemode/tp/give/time/kill/clear/xp/dimension/server）；无服务端命令注册接入 play 聊天 | `world.rs:3471-3483`、`commands.rs:6-31` |
| v4-compat 命令 | 只执行 WASM 插件 `PluginEvent::Commands` 声明的 `PluginCommandDefinition{name,description_key}`（**无别名/权限/usage**）；`CommandExecute` 只带 `PlayerPayloadOwned` 无 op/权限字段 | `plugins/v4-compat/src/plugins/mod.rs:701-745`、`payload.rs:623-643`、`bridge.rs:688-710` |
| 占位符 | r1 `qexed_play_world` 无 `format_placeholders` 调用；`placeholders.rs` 只有 9 个原生占位符文档 | `placeholders.rs:29-111`、`rpg-plugin-capabilities.md:142` |
| 客户端出站包 | codec 已有：`system_chat`、`set_action_bar_text`（helper 未被 world 使用）、`custom_payload`（仅 bungeecord:main）、`boss_event`（add/remove）、`set_entity_data`、`set_health`、`add_entity`、`remove_entities`、`teleport_entity`、`set_experience`、`set_time`、`game_event`、`open_screen` 等；**无** title/subtitle 包、**无** `update_attributes` 包、**无** inbound custom_payload 处理（`SERVERBOUND_CUSTOM_PAYLOAD=22` 常量与 `parse_custom_payload` 已存在，但 `handle_inbound_for` 未匹配 id 22） | `codec.rs:16-74,466-478`、`world.rs:1155-1193` |
| 依赖可用性 | `qexed_play_world` 已有 `flate2`、`serde_json`、`serde`；workspace 无 `rmp-serde`/msgpack；`qexed_v4_compat` 有 `serde_json`/`postcard` | `crates/status/qexed_play_world/Cargo.toml`、`Cargo.toml`、`plugins/v4-compat/Cargo.toml` |
| M33 第一批已覆盖 | 完整 `PlayerAttack`（目标 id/uuid/type/武器/伤害/击退/火焰 → `PlayerAttackQuery` → `PlayerAttackResponse{cancel,damage,knockback,fire_ticks,actions}` → `EntityAttackResult`）、受管实体运行时血量/死亡移除、`BlockBreak`、`BlockPlace`、`PlayerDeath`、`ContainerClick/Close`、`BlockStep`、`UseItemOn`、`NpcInteract`、`Chat`、`Command`、`PlayerMove`、`PlayerTick` | `world.rs:2664-2717,1505-1704,1467-1479`、`v4-compat/src/bridge.rs:351-686`、`todo.md:381-382` |
| Workstream A 已覆盖 | `MiningSpeed`（宿主派发→`MiningSpeedResult{speed}`→`PendingDig::with_required`）、`BlockDrops`（宿主派发→`BlockDropsResult{cancel,items,break_positions}`→替换/追加掉落） | `bridge.rs:129-172,310-323`、`world.rs:1730-1800,1588-1704`、`v4-compat/src/bridge.rs:592-684` |

---

## 1. `entity_level`

### A. 原 Java 行为规格

#### A.1 `plugin.yml`

| 键 | 值 | 证据 |
|---|---|---|
| name | `entity_level` | `entity_level/core/src/main/resources/plugin.yml:1` |
| description / prefix / version | `${description}`（未展开）/ `Level` / `${version}`（未展开，gradle 版本 1.0.0） | 同上 `:2-4`、`gradle.properties` |
| main | `com.qexed.entitylevel.EntityLevelPlugin` | `:6` |
| api-version / load | `26.3` / `POSTWORLD` | `:7-8` |
| authors / website | `我跑路了` / `https://qyxy.qexed.com` | `:10-11` |
| depend / softdepend | 无 | `:1-23` |
| commands | `entitylevel`：description `实体等级管理`，usage `/entitylevel get\|set <等级>\|add <数量>\|reload`，aliases `[elevel, lv]`，permission `entitylevel.admin`，permission-message `你没有权限` | `:13-19` |
| permissions | `entitylevel.admin: default: op` | `:21-23` |

#### A.2 配置键与默认值

| 键 | 默认值 | 语义 | rpg1 实际 | 证据 |
|---|---|---|---|---|
| `default-level` | `1`（读取时 `Math.max(1, ...)`） | 未显式设置且无 override 时的等级 | 1（同源码） | `config.yml:7`、`EntityLevelPlugin.java:59` |
| `overrides` | `{}` | 按实体类型给默认等级；键可为 `minecraft:zombie` 或小写简单名 `zombie`；值必须为 int（`isInt`） | `{}`（同源码） | `config.yml:11-14`、`EntityLevelPlugin.java:85-93` |
| `persist-players` | `true` | 玩家等级写入玩家 PDC | true（同源码） | `config.yml:17`、`:60` |

- 热加载：支持。`/entitylevel reload` → `reload()` → `reloadConfig()` + 重读 `default-level`、`persist-players`（`overrides` 每次 `getLevel` 实时读 `getConfig()`，重载后自动生效）。
- 无数据库/文件/额外状态；状态仅内存 `ConcurrentHashMap<UUID,Integer> levels` + 玩家 PDC。

#### A.3 命令

| 子命令 | 参数 | 行为/输出 | 证据 |
|---|---|---|---|
| （无参数） | — | `§6[Level] §f/entitylevel get\|set <等级>\|add <数量>\|reload  （默认作用于最近的生物）` | `EntityLevelPlugin.java:164-167` |
| `reload` | — | 重新加载配置；`§6[Level] §f已重载，default=<n>`；**任意发送者（含控制台）可用** | `:168-172` |
| `get` | — | `§6[Level] §f<实体名> = <等级>` | `:188` |
| `set` | `<等级>` | 缺参：`§c用法: /entitylevel set <等级>`；`setLevel(target, Integer.parseInt(args[1]))`（非法数字未捕获，会抛异常）；输出 `§6[Level] §f<实体名> -> <等级>` | `:189-193` |
| `add` | `<数量>` | 缺参：`§c用法: /entitylevel add <数量>`；`addLevel`；输出同上 | `:194-198` |
| 其它 | — | `§c未知子命令` | `:199` |

- 目标选择：玩家发送者 → `p.getNearbyEntities(10,10,10)` 中最近的 `LivingEntity`（`best` 初值 `64*64`，即 64 格内，距离平方严格小于）；找不到则用玩家自己；控制台/非玩家且无目标 → `§c找不到目标实体`。
- 权限：Bukkit 在命令入口按 `entitylevel.admin`（默认 op）拦截；命令内无额外校验。
- Tab 补全：无（未实现 `TabCompleter`）。

#### A.4 事件监听器（默认 priority=NORMAL，ignoreCancelled=false）

| 事件 | 处理逻辑 | 证据 |
|---|---|---|
| `EntitySpawnEvent` | `pushMeta(entity, getLevel(entity))`：向**所有在线玩家**逐个 `sendPluginMessage(this, "qexed:entity_meta", payload)`；payload = `uuid + "\|" + level + "\|\|false"`（UTF-8，恰 4 段） | `EntityLevelPlugin.java:128-132,113-125` |
| `EntityDeathEvent` | `levels.remove(entity.getUniqueId())`（玩家/生物死亡清内存；不删 PDC） | `:150-153` |
| `PlayerQuitEvent` | `levels.remove(player.getUniqueId())` | `:155-158` |

- 注册：`onEnable` 中 `registerEvents(this, this)`；`registerOutgoingPluginChannel(this, "qexed:entity_meta")`（异常吞掉）。
- 主动触发：`setLevel` 成功后同步 `callEvent(new EntityLevelChangeEvent(e, old, nv))`（异常吞掉）并 `pushMeta(e, nv)`。`clearLevel` **不**触发事件、**不**推送 meta。

#### A.5 持久化

| 存储 | 位置 | 类型 | 写入时机 | 证据 |
|---|---|---|---|---|
| 内存 | `levels: ConcurrentHashMap<UUID,Integer>` | int | `setLevel`；`getLevel` 从 PDC 读回时回填 | `:36,70-83,96-110` |
| 玩家 PDC | `new NamespacedKey(this, "entity_level")` → 实际 namespace=`entity_level`、key=`entity_level` | `PersistentDataType.INTEGER` | `setLevel` 且 `persist-players && entity instanceof Player`；`clearLevel` 对玩家 `remove` | `:74-76,101-104,141-146` |
| 实体（非玩家） | 仅内存 | — | 死亡/退出清理 | `:150-158` |

- `getLevel(e)`：先查内存；若为玩家且 `persist-players` 且 PDC 值 `>0` → 回填内存并返回；否则 `overrideFor(e, defaultLevel)`。
- `hasLevel(e)`：只判断内存 `levels.containsKey(uuid)`（**不查 PDC**；未调用过 `getLevel` 的玩家即使 PDC 有值也返回 false）。
- `setLevel(e, level)`：`nv = level<=0 ? defaultLevel : level`；`old=getLevel(e)`；`old==nv` 直接 return（不写 PDC、不发事件、不推 meta）；写内存 → 玩家写 PDC → 发 `EntityLevelChangeEvent` → `pushMeta`。
- `addLevel(e, delta)`：`nv = Math.max(1, getLevel(e)+delta)` 后 `setLevel(e,nv)`，返回 `nv`（若 `nv==old` 则内部直接返回，无事件/无 meta）。
- `clearLevel(e)`：内存 remove；玩家 PDC remove。

#### A.6 数值规则

- 默认等级 = `default-level`（下限 1）。
- override 查找：`e.getType().getKey().toString()`（如 `minecraft:zombie`）→ `overrides` 是 int 则取；否则 `e.getType().name().toLowerCase()`（如 `zombie`）是 int 则取；否则 `default-level`。
- 缩放/属性：本插件**不做**任何属性计算，只提供等级变量与变化事件（由 `level_stats` 等监听）。

#### A.7 公开 API 与交互

```java
public interface EntityLevelAPI {
    static EntityLevelAPI get();              // Bukkit ServicesManager 取 provider，无则 null
    int getDefaultLevel();
    int getLevel(Entity entity);              // 未设置返回默认/override
    void setLevel(Entity entity, int level);  // <=0 视为默认
    int addLevel(Entity entity, int delta);   // 返回新等级（下限 1）
    boolean hasLevel(Entity entity);          // 是否显式设置过（仅内存）
    void clearLevel(Entity entity);           // 回到默认（清内存+玩家PDC）
}
```

- `EntityLevelChangeEvent extends Event`：字段 `entity`、`oldLevel`、`newLevel`；getter `getEntity()/getOldLevel()/getNewLevel()`；无取消。
- 服务注册：`ServicesManager.register(EntityLevelAPI.class, this, this, ServicePriority.Normal)`。
- 下游消费者（源码 grep）：`level_stats`（等级→属性/掉落/经验、监听 `EntityLevelChangeEvent`）、`mob_stack`（`MobStackPlugin`/`StackManager` 取等级显示/堆叠）、`nameplate`（`AutoNameService` 自动改名等级）、`spawn_level`（`LevelSource`/`SpawnLevelPlugin`）、`qexed-scene`/`qexed-spawner`/`qexed-dungeon`/`qexed-bossgame`/`qexed-story`/`daoshi`/`wraith`。
- Geyser 联动：`qexed:entity_meta` 4 段载荷 → `QexedEntityMeta` 缓存等级，供 `@cet_xxx` 实体名字组装 `[lv.<level>]`（见 0.3）。

### B. qexed 移植映射

#### B.1 建议实现形态与依赖顺序

- **建议：宿主内置数据模型（`qexed_play_world` 的 `EntityRecord`/`PlayerSession` 扩展）＋ 轻量 v4-compat WASM 插件（命令/配置/override 表/事件转发）**；或作为 T0/T1 原生插件直接挂在宿主。
- 理由：等级是 `level_stats`、`nameplate`、`mob_stack`、`spawn_level` 等多插件同步读取的共享状态；纯 WASM 插件之间只能通过 `PluginEvent::ApiCall`/服务互调，且事件批次是冷路径；放进宿主可在每次事件快照里直接带 `level`，避免额外跨进程往返。
- 依赖顺序：**第 1 位**（先做实体/玩家命名空间 KV + `EntitySpawn`/`EntityDeath`/`EntityLevelChange` + `SendPluginMessage`）。若只想最小实现，可先做宿主 KV 与事件，不单独做命令插件。

#### B.2 需要订阅的宿主事件

| 需求 | 现有可用 | 需新增（建议结构） |
|---|---|---|
| 受管实体生成 | 无（`EntityUpsert` 是动作，不回调事件） | `ExternalEvent::EntitySpawn { entity: ExternalEntity, cause: String }`（受管实体 upsert 成功后派发；`cause="managed"`；将来自然刷怪 `"natural"`） |
| 实体死亡/清理 | 无（仅受管实体 health≤0 内部移除） | `ExternalEvent::EntityDeath { entity, killer, drops, dropped_exp }` + `ExternalEvent::EntityDespawn { entity, reason }` |
| 玩家加入/离开 | ✅ `PlayerJoin` / `PlayerLeave` | —（玩家等级从 `QexedPdc` 读入，宿主事件快照可带 `pdc` 或提供查询） |
| 等级变化 | 无 | `ExternalEvent::EntityLevelChange { entity: ExternalEntity, old_level: i32, new_level: i32 }`（若等级由宿主维护则宿主直接触发；若由插件写入则 `SetEntityLevel` 后宿主补发） |
| 玩家退出清内存 | ✅ `PlayerLeave` | — |

建议的 `ExternalEntity`（新公共结构）：

```rust
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExternalEntity {
    pub entity_id: i32,          // 受管实体为 entity_id_for_key(key)，玩家为 ExternalPlayer.entity_id
    pub uuid: String,            // 受管实体为 UUID 字符串（由 stable_uuid_bytes(key) 格式化）
    pub key: String,             // 受管实体 key；玩家为空
    pub entity_type: String,     // "minecraft:zombie"
    pub dimension: String,
    pub x: f64, pub y: f64, pub z: f64,
    pub yaw: f32, pub pitch: f32,
    #[serde(default)] pub display_name: String,
    #[serde(default)] pub custom_name_visible: bool,
    #[serde(default)] pub model_id: String,   // entity_model 用
    #[serde(default)] pub level: i32,         // 宿主维护的等级（默认 1）
    #[serde(default)] pub health: f32,
    #[serde(default)] pub max_health: f32,
    #[serde(default)] pub attack_damage: f32,
    #[serde(default)] pub armor: f32,
    #[serde(default)] pub is_player: bool,
    #[serde(default)] pub kv: std::collections::BTreeMap<String, KvValue>, // "ns:key" -> 值
}
```

#### B.3 需要调用的宿主动作/查询

| 需求 | 现有可用 | 需新增（建议变体名 + 字段） |
|---|---|---|
| 设置实体等级 | 无 | `ExternalAction::SetEntityLevel { entity_uuid: String, level: i32 }`（或 `EntityKvSet{ namespace:"entity_level", key:"entity_level", value: Int(level) }`；建议一等动作，宿主同步更新 `EntityRecord.level` 并广播 meta） |
| 玩家等级持久化 | 无 | `ExternalAction::PlayerKvSet { player_uuid: String, namespace: String, key: String, value: KvValue }` / `PlayerKvRemove`；或由 `SetEntityLevel` 对玩家自动落 `QexedPdc` |
| 推送 `qexed:entity_meta` | 无 | `ExternalAction::SendPluginMessage { target: MessageTarget, channel: String, data: Vec<u8> }`，`MessageTarget::All` 或 `Nearby`/`Self`；entity_level 用 `target=All, channel="qexed:entity_meta", data=format!("{uuid}|{level}||false").into_bytes()` |
| 读取等级/override | 无查询 | 宿主事件快照带 `level`；命令 `/entitylevel get` 需要目标实体：由 `Command` 事件附带附近实体列表，或新增 `ExternalEvent::EntityQuery { request_id, player, radius, kinds }` → `ExternalAction::EntityQueryResult { request_id, entities }`（响应式，参考 `MiningSpeedResult` 模式） |
| 触发等级变化事件 | 无 | 宿主在等级变化时派发 `EntityLevelChange` 事件；若插件自己 `SetEntityLevel`，宿主落地后补发 |

> 已覆盖提示：M33 第一批只覆盖了受管实体的 `health` 扣减与死亡移除，**没有**等级/KV/元数据广播；Workstream A 与此无关。不要重复造 `EntityAttackResult` 的受管实体 health 逻辑。

#### B.4 数据模型与持久化

- 宿主 `EntityRecord` 新增：`level: i32`（默认 1）、`max_health/attack_damage/armor: f32`、`model_id: String`、`custom_name_visible: bool`、`kv: BTreeMap<(String,String), KvValue>`；`ExternalEntity` 序列化时扁平化为 `"ns:key"`。
- 玩家 PDC 等价物：在 `player_data_to_nbt` 增加顶层 `QexedPdc` 复合标签（`namespace:key -> Tag::Int/Float/String/ByteArray`）；`apply_player_data` 读取并保留未知键；`player.rs:797-948` 现有 `Health` 读入会 clamp 到 `MAX_HEALTH`（20），移植 `level_stats` 时必须同步改最大生命上限，否则高血量会被截断（见第 4 节）。
- 玩家等级键建议保留原语义：`QexedPdc["entity_level:entity_level"] = Int(level)`（或简化为 `QexedPdc["entity_level"]`）；仅 `persist-players && value>0` 时读回。
- 不需要数据库；实体等级对受管实体可随 upsert 重建，若需跨重启保留可放插件结构化存储 SQLite（`plugins/v4-compat/src/plugins/structured_storage.rs` 已有 `plugin_structured_storage(plugin,key,value BLOB)`）。
- `overrideFor` 的 `minecraft:zombie` / `zombie` 双键查找、`default-level` 下限 1、`setLevel<=0→默认`、`addLevel` 下限 1 原样保留。

#### B.5 客户端通道

- 仅出站 `qexed:entity_meta`（非 MessagePack，纯 UTF-8 文本），复用 0.3 规格；宿主 `custom_payload_payload("qexed:entity_meta", bytes)` 已有（`codec.rs:466-471`）。
- 下发对象：`All`（原 Java 向所有在线玩家逐个发；r1 可按维度/可见性过滤，但为保持兼容先 All）。去重：原版 `EntitySpawnEvent` 每次都发、`setLevel` 每次发，无去重（nameplate 才有 `lastMeta` 去重）。

#### B.6 命令/权限接入

- 原命令：`/entitylevel`（别名 `elevel`、`lv`），权限节点 `entitylevel.admin` 默认 op。
- r1 路径：v4-compat WASM 插件通过 `PluginEvent::Commands` + `CommandExecute` 接入聊天命令（`world.rs:3471-3482` → `v4-compat/src/bridge.rs:688-710`）；**缺口**：`PluginCommandDefinition` 无 aliases/permission/usage（`payload.rs:623-628`），`PluginCommandQuery` 无 op/权限信息，别名 `elevel/lv` 与 `op` 校验目前无法表达；控制台发送者也无法到达插件（`Command` 事件只带 `ExternalPlayer`）。
- 建议扩展（通用，5 个插件都受益）：`PluginCommandDefinition { name, description_key, aliases: Vec<String>, usage: String, permission: String, permission_default: String }`；`PluginCommandQuery` 增加 `is_op: bool` / `permissions: Vec<String>` 或宿主先做权限判定；或由宿主 `commands.rs` 内置这些管理命令。控制台 `reload` 可另经 `CoreSdk::register_server_command` 注册（只覆盖 RCON/控制台，不覆盖玩家聊天，`server_command.rs:1-7`）。

#### B.7 测试与验收（不依赖 NetEase 客户端）

- 单测（`qexed_play_world` `host_tests` 风格，参考 `world.rs:4238-4451`）：
  1. `EntityUpsert`（level 默认 1）→ `EntitySpawn` 事件 → 测试 handler 返回 `SendPluginMessage{All,"qexed:entity_meta",b"<uuid>|1||false"}` → 断言出站 `PACKET_CUSTOM_PAYLOAD` 的 `parse_custom_payload` 通道与字节完全一致；
  2. `SetEntityLevel{5}` → 断言 `EntityRecord.level==5`、再次 `SendPluginMessage` 载荷 `|5||false`、并派发 `EntityLevelChange{old:1,new:5}`；
  3. `overrideFor` 纯函数测试：`minecraft:zombie` 命中、`zombie` 命中、未命中回落默认、`default-level=0` 被夹到 1；
  4. 玩家 NBT：`QexedPdc` 写入 `entity_level:entity_level=7` → `save_player_data`/`load_player_data` 往返恢复；`Health` 不被 clamp 到 20（配合属性扩展）。
- 协议注入：直接构造 `PACKET_CUSTOM_PAYLOAD` 断言；无需游戏客户端。
- Docker 命令示例（不在此执行）：`cargo test -p qexed_plugin_api -p qexed_play_world --locked`。

#### B.8 已覆盖/不重复

- 不重复 M33 第一批：`PlayerAttack`/`EntityAttackResult`/受管实体 health 扣减/死亡移除广播已有；本插件只在实体生成/等级变化时补 `EntitySpawn`/`EntityLevelChange` 与 meta 广播。
- 不涉及 Workstream A（MiningSpeed/BlockDrops）。

---

## 2. `entity_model`

### A. 原 Java 行为规格

#### A.1 `plugin.yml`

| 键 | 值 | 证据 |
|---|---|---|
| name / description / prefix / version | `entity_model` / `实体模型/名牌统一入口` / `Model` / `1.0.0` | `entity_model/core/src/main/resources/plugin.yml:1-4` |
| main | `com.qexed.entitymodel.EntityModelPlugin` | `:6` |
| api-version / load | `26.3` / `POSTWORLD` | `:7-8` |
| authors / website | `我跑路了` / `https://qyxy.qexed.com` | `:10-11` |
| depend / softdepend | 无 | `:1-23` |
| commands | `entitymodel`：description `实体模型/名牌管理`，usage `/entitymodel set <qexed:xxx> \| clear \| info`，aliases `[emodel, em]`，permission `entitymodel.admin`，permission-message `你没有权限` | `:13-19` |
| permissions | `entitymodel.admin: default: op` | `:21-23` |

#### A.2 配置键与默认值

| 键 | 默认值 | 语义 | rpg1 实际 | 证据 |
|---|---|---|---|---|
| `cet.prefix` | `@cet_` | 换皮标记前缀 | 同默认 | `config.yml:10-12`、`EntityModelPlugin.java:56` |
| `cet.separator` | `@` | 前缀与显示文本分隔符 | 同默认 | `config.yml:13-14`、`:57` |
| `manage-visible` | `true` | 是否由本插件统一设置 `setCustomNameVisible` | true | `config.yml:17`、`:58` |
| `default-visible` | `false` | 注释称「没有显示文本时是否显示名牌」，但 `apply()` 实际未使用（见 A.6） | false | `config.yml:19-20`、`:59,101-117` |
| `names` | `{}` | 中文名覆盖表（键转小写；写入 `EntityNames` 静态表） | `{}` | `config.yml:23`、`:61-67` |

- 热加载：支持（`/entitymodel reload` → `reload()` 重读上述 5 项并重建 `EntityNames` 覆盖；注意 `EntityNames.override` 只 `put` 不清理旧覆盖，反复 reload 删除某键后旧覆盖仍残留——源码行为）。
- 持久化：无（`models: ConcurrentHashMap<UUID,Model>` 仅内存；实体 customName 本身随实体/区块存档，但 `Model` 状态不落盘，重启后靠 `getModel/getDisplay` 从 customName 反推）。

#### A.3 命令

| 子命令 | 行为/输出 | 证据 |
|---|---|---|
| 非玩家发送者 | `§c只能玩家使用` | `EntityModelPlugin.java:245` |
| 无参数 | `§6[Model] §f/entitymodel set <qexed:xxx> \| clear \| info \| adopt \| reload` | `:246-249` |
| `reload` | `reload()`；`§6[Model] §f已重载`（不要求附近有实体） | `:252` |
| `set <qexed:xxx>` | 无目标：`§c附近没有实体`；缺参：`§c用法: /entitymodel set <qexed:xxx>`；`setModel(t,args[1])`；输出 `§6[Model] §f<类型> -> <composeName>` | `:253-258` |
| `clear` | 无目标报错；`setModel(t,null)`；`§6[Model] §f已清除模型，名字: <composeName>` | `:259-263` |
| `adopt` | 无目标报错；`adopt(t)`；`sendAdopted` | `:264-268` |
| `info` | 无目标报错；`adopt(t)` 后 `sendAdopted` | `:269-273` |
| 其它 | `§c未知子命令` | `:274` |
| `sendAdopted` 输出 | 4 行：`类型=<type>`、`实体名=<raw customName 或 null>`、`模型=<getModel> 显示=<getDisplay>`、`组合=<composeName> visible=<isCustomNameVisible>` | `:279-285` |

- 目标选择 `nearest(p)`：`p.getNearbyEntities(12,12,12)` 中最近的 `LivingEntity`，`bd=64`（即距离平方 <64，约 8 格内），否则 null。
- 权限：Bukkit 入口按 `entitymodel.admin`（默认 op）拦截；命令内无额外校验。
- Tab 补全：无。

#### A.4 事件监听器（默认 priority，ignoreCancelled=false）

| 事件 | 处理 | 证据 |
|---|---|---|
| `EntityDeathEvent` | `models.remove(entity.getUniqueId())` | `:227` |
| `PlayerQuitEvent` | `models.remove(player.getUniqueId())` | `:228` |

#### A.5 `@cet_` 编码规则（核心）

- `shortKey(modelId)`：trim；空→`""`；取第一个 `:` 之后一段（`qexed:zombie`→`zombie`；无冒号原样返回）。
- `composeName(e)`：`shortKey(modelId)` 为空 → 仅 `body`（display，null 视空串）；否则 `prefix + shortKey + separator + body`，默认即 `@cet_<短名>@<显示文本>`。
- `split(name)`：先 `stripColors`（循环去掉**开头连续**的 `§x` 两字符对）；不以 `prefix` 开头 → `{"", t}`；在 `prefix.length()` 之后找 `separator`，找不到 → `{"", t}`；否则返回 `{前缀含分隔符, 其后文本}`。
- `apply(e)`（`setDisplay`/`set` 调用）：
  - `name = shortKey 为空 ? body : prefix+shortKey+separator+body`；
  - `name` 非空时 `e.customName(LegacyComponentSerializer.legacyAmpersand().deserialize(name))`（支持 `&` 颜色码；注意 `§` 码不转换）；
  - `manageVisible` 为真时：`vis = m.visible != null ? m.visible : (!body.isEmpty() && (m.visible==null ? true : defaultVisible))` → 化简即 `m.visible != null ? m.visible : !body.isEmpty()`（**`defaultVisible` 实际不参与**）；
  - `setCustomNameVisible(body.isEmpty() ? (m.visible != null && m.visible) : vis)`。
- `setModel(e, modelId)`（姿态切换只改传输前缀，沿用已有文本/可见性）：
  - `m.modelId = blank ? null : trim`；`old = split(e.getCustomName())`；`m.display = old[1]`；
  - `marker = shortKey 为空 ? "" : prefix+shortKey+separator`；`marker.equals(old[0])` 直接 return；
  - `rendered = e.customName()`（Adventure Component）；`old[0]` 为空：`rendered==null ? text(marker) : text(marker)+rendered`；`marker` 空且 `old[1]` 空：`null`；否则 `rendered.replaceText(matchLiteral(old[0]).once().replacement(marker))`，若 `updated.equals(rendered)` 走旧存档兜底：`legacySection().deserialize(marker + 前导§颜色 + old[1])`；最后 `e.customName(updated)`。
- `getModel(e)`：内存 `modelId` 非空优先；否则从 customName `split` 出前缀 → `"qexed:" + 短名`（反推缺命名空间补 `qexed:`）；无前缀返回 null。
- `getDisplay(e)`：内存 `display` 非空优先；否则 `split(customName)[1]`。
- `adopt(e)`：`raw=customName`；有前缀 → `modelId = 短名空 ? null : "qexed:"+短名`，`display=sp[1]`；无前缀 → `display=sp[1]`。
- `setDisplayVisible(v)`：`state.visible=v`；`manageVisible && e.isCustomNameVisible()!=v` → `setCustomNameVisible(v)`；`isDisplayVisible` 直接返回 `e.isCustomNameVisible()`（不读 state）。
- `setDisplay(text)`：`m.modelId==null` 时先 `getModel(e)` 反推；`m.display = text ?? ""`；`apply(e)`。
- `set(modelId,text)`：直接设置两者并 `apply(e)`（不改 visible）。
- `forget(e)`：`models.remove(uuid)`。
- `zhName(Entity/EntityType/Material)` → `EntityNames.of(...)`。

#### A.6 `EntityNames` 中文名表

- 内置静态 `HashMap<String,String> ZH` 共 **96 条**：生物/实体 71 条（`zombie`…`experience_orb`，含 `item`→`掉落物`、`armor_stand`→`盔甲架`、`item_frame`、`painting`）+ 常用物品 25 条（`dirt`…`gunpowder`），`EntityNames.java:23-122`。
- `of(EntityType)`：key = `type.getKey().getKey().toLowerCase()`；查表；未命中时若匹配 `_v\d+$` 去掉后缀再查（如 `villager_v2`→`villager`）；仍无 → `key.replace('_',' ')`。
- `of(Entity)`：`Item` 用其 `ItemStack.getType()` 查物品名，其余按实体类型。
- `of(Material)`：key 同法查表；无 `_v` 回退；无则 `replace('_',' ')`。
- `override(extra)`：逐项 `ZH.put(key.toLowerCase(), value)`（仅增改，不清除）。

#### A.7 公开 API 与交互

```java
public interface EntityModelAPI {
    static EntityModelAPI get();
    void setModel(Entity entity, String modelId);   // null/空清除标记
    String getModel(Entity entity);                 // 无则 null
    boolean hasModel(Entity entity);
    void setDisplay(Entity entity, String text);    // 自动保留/移除模型前缀
    String getDisplay(Entity entity);               // 已去前缀
    void set(Entity entity, String modelId, String text);
    void setDisplayVisible(Entity entity, boolean visible);
    boolean isDisplayVisible(Entity entity);
    String composeName(Entity entity);
    void adopt(Entity entity);
    void forget(Entity entity);
    String zhName(Entity entity);
    String zhName(EntityType type);
    String zhName(Material material);
}
```

`NumStyle`（`api/.../NumStyle.java`）：

- `NumStyle.apply(s, style)`：`normal`/空 → 原样；仅对 `'0'..'9'` 逐字符替换，其它字符原样：
  - `fullwidth`：`\uFF10 + d`（０-９）
  - `circled`：`\u2460 + (d==0 ? 9 : d-1)`（①-⑩，0→⑩）
  - `superscript`：`"⁰¹²³⁴⁵⁶⁷⁸⁹".charAt(d)`
  - `zero-as-o`：`d==0 ? 'O' : c`
  - 其它 style → 原样。
- 下游消费者（源码 grep）：`nameplate`（`AutoNameService` 调 `NumStyle.apply`，当前源码里实际只用于死代码 `formatItem`）、`level_stats`（`customModel` 取 `models.getModel`）、`mob_stack`（`StackManager`）、`holy_guard`、`npc`、`qexed-scene`/`qexed-vending`/`qexed-rpg-encounter`/`qexed-dungeon`/`qexed-bossgame`/`daoshi`/`wraith`/`s2-mobs` 等。
- Geyser 联动：`@cet_<短名>@...` 由 Geyser `Entity.setNametag` 解析切自定义模型（`ENTITY_META.md:5-21`）。

### B. qexed 移植映射

#### B.1 建议实现形态与依赖顺序

- **建议：v4-compat WASM 插件**（逻辑纯字符串/状态机，无高频数值），依赖宿主「实体自定义名 + 可见性」动作与 `qexed:entity_meta` 辅助；`composeName/shortKey/split/stripColors/NumStyle` 作为纯函数库随插件（或放 `qexed_plugin_api` 公共工具供 nameplate/level_stats 复用）。
- 若追求 `nameplate`/`level_stats` 零跨进程调用，可把「实体展示状态（model_id/display/visible）」下沉到宿主 `EntityRecord` 字段，WASM 插件只做命令/配置与名字编码。
- 依赖顺序：**第 2 位**（需要宿主实体改名/可见性动作；与 `entity_level` 可并行开发，但 `level_stats`/`nameplate` 依赖它）。

#### B.2 需要订阅的宿主事件

| 需求 | 现有可用 | 需新增 |
|---|---|---|
| 实体死亡/玩家退出清理 `models` | 无（仅玩家 `PlayerLeave`） | `EntityDeath`/`EntityDespawn`（见第 1 节）；玩家离开用 ✅ `PlayerLeave` |
| 可选：实体生成时 adopt 已有 `@cet_` 名 | 无 | `EntitySpawn`（可复用第 1 节） |
| 命令 `/entitymodel` | ✅ `Command`（但需附近实体列表） | `Command` 事件附带 `nearby_entities: Vec<ExternalEntity>` 或 `EntityQuery`（见第 1 节） |

#### B.3 需要调用的宿主动作/查询

| 需求 | 现有可用 | 需新增（建议变体名 + 字段） |
|---|---|---|
| 设置实体自定义名（Component/legacy）与可见性 | 仅 `EntityUpsert.display_name`（创建时，且可见性恒 true，无运行时更新） | `ExternalAction::SetEntityDisplay { entity_uuid: String, name: Option<String>, visible: Option<bool> }`；宿主更新 `EntityRecord.display_name/custom_name_visible`，并发送 `set_entity_data`（index 2 OPTIONAL_COMPONENT + index 3 BOOLEAN）；`name=None` 表示清除自定义名（发送空/absent optional）；需扩展 `codec::entity_custom_name_payload(entity_id, name: Option<&str>, visible: bool)` |
| 读取实体当前 customName / visible | 事件快照可带 `display_name/custom_name_visible`；`EntityRecord` 已有 `display_name` | 查询走 `EntityQuery` 或 `ExternalEntity` 字段；`adopt/info` 需要「原始 customName」字段（建议 `raw_custom_name: Option<String>`） |
| 对玩家实体设置模型/名牌 | 无 | 玩家自定义名不在实体数据包（Java 玩家名走 `player_info_update`/队伍）；rpg1 中该 API 主要作用于生物/NPC，玩家场景「标记待核实/暂不支持」，如需支持需 `SetPlayerDisplayName` 动作并扩展 `player_info_update` 编码 |
| 中文名表 | 无 | 插件内置 96 条 + `names` 覆盖；`EntityNames` 纯函数移植即可，无需宿主 |

> 已覆盖提示：M33 第一批的 `EntityUpsert.display_name` 只在创建/替换时写一次且可见性恒 true；本插件需要**运行时**改名与可见性切换，不能直接复用，但可复用 `entity_add_frames`/`entity_custom_name_payload` 的编码路径。

#### B.4 数据模型与持久化

- 插件内存 `HashMap<uuid, Model{model_id: Option<String>, display: Option<String>, visible: Option<bool>}>`；与原版一致不落盘。
- 实体改名结果写入宿主 `EntityRecord.display_name`（随受管实体记录存活；r1 无世界实体存档，重启由插件重新 upsert/改名）。
- 若把 `model_id` 落宿主 `EntityRecord.model_id`，`level_stats.customModel` 与 `nameplate` 可直接读，无需再解析 customName。
- `EntityNames` 覆盖：`names` 配置读入后 `put` 小写键；移植时建议每次 reload 重建表（修正原版只增不清的残留行为，或标注与原版一致）。

#### B.5 客户端通道

- 不直接发 pyrpc；只改实体 customName。若实体名以 `@cet_<短名>@<文本>` 写入，Geyser `QexedEntityMeta` 按 0.3 规则解析；对纯 Java 779 客户端则原样显示该字符串（r1 原生客户端没有 Geyser 的 `@cet_` 语义，需代理/Geyser 才生效——「待核实」r1 部署拓扑）。
- 需扩展 `entity_custom_name_payload` 支持 `visible=false`（当前 index 3 恒 `0x01`，`codec.rs:931-942`）。

#### B.6 命令/权限接入

- 同第 1 节 B.6：`/entitymodel` 别名 `emodel/em`、权限 `entitymodel.admin` 默认 op；WASM `PluginCommandDefinition` 缺别名/权限字段；命令需玩家上下文（`Command` 事件已有 `ExternalPlayer`）与附近 `LivingEntity` 列表（`nearest` 12³ 范围、距离平方<64）。

#### B.7 测试与验收

- 纯函数单测：`shortKey("qexed:zombie")=="zombie"`、`shortKey("zombie")=="zombie"`、`shortKey("")==""`；`composeName` 无模型/有模型/空文本；`split` 对 `§a@cet_x@文本`、无前缀、无分隔符；`NumStyle` 5 种 style 与非法 style；`EntityNames` `_v2` 回退与覆盖。
- 宿主测试：`SetEntityDisplay{name:Some("@cet_zombie@[Lv.5]僵尸"),visible:Some(true)}` → 断言出站 `set_entity_data` 载荷含 index 2/3 正确；`visible:false` 时 index 3=`0x00`。
- 命令测试：模拟 `Command{command:"entitymodel info"}` → 断言 `SystemMessage` 文本行（`类型=...`、`组合=...`）。
- Docker 命令示例：`cargo test -p qexed_play_world -p qexed_v4_compat --locked`。

#### B.8 已覆盖/不重复

- 不重复 M33 第一批：`EntityUpsert`/`EntityRemove` 已有；本插件补 `SetEntityDisplay`（运行时改名+可见性）与纯函数库。
- 与 Workstream A 无关。

---

## 3. `hudinfo`

### A. 原 Java 行为规格

#### A.1 `plugin.yml`

| 键 | 值 | 证据 |
|---|---|---|
| name / description / prefix / version | `hudinfo` / `${description}`（构建展开为 `hudinfo`）/ `HudInfo` / `${version}`（展开为 `1.0.0`） | `hudinfo/core/src/main/resources/plugin.yml:1-4`、`core/build/resources/main/plugin.yml` |
| main | `com.qexed.hudinfo.HudInfoPlugin` | `:6` |
| depend | `[ pyrpc ]` | `:7` |
| api-version / load | `26.3` / `POSTWORLD` | `:8-9` |
| authors / website | `我跑路了` / `https://qyxy.qexed.com` | `:11-12` |
| commands | `hudinfo`：description `左下角位置/玩法显示控制`，usage `/hudinfo reset \| pos <on\|off> \| gameplay <文本\|off>`，aliases `[ hi ]`；**无 permission** | `:14-18` |
| permissions | 无（无节点声明；Bukkit 默认所有玩家可用） | `:1-18` |

#### A.2 配置键与默认值

| 键 | 源码资源默认 | 代码 `addDefault` | rpg1 实际 | 语义 | 证据 |
|---|---|---|---|---|---|
| `position.visible` | `true`（注释「测试服：显示坐标」） | `false` | `true` | 左下角位置显隐（位置文本由客户端/引擎提供，插件只控显隐） | `config.yml:3-4`、`HudInfoPlugin.java:31,92` |
| `gameplay.visible` | `true` | `false` | `true` | 玩法文本显隐 | `config.yml:6-7`、`:32,93` |
| `gameplay.text` | `"测试-限制器"` | `""` | `"§a[阶段1] §f悬浮乐岛"` | 玩法文本（支持 § 颜色码，原样透传客户端） | `config.yml:8`、`:33,94`、`server/rpg1/plugins/hudinfo/config.yml:4-6` |
| `refresh-seconds` | `5` | —（`getLong("refresh-seconds",5)`，`Math.max(0L,...)`） | `5` | 自愈重推周期（秒）；`0` = 关闭 | `config.yml:12`、`:47-55` |

- `onEnable` 流程：`saveDefaultConfig()` → `addDefault` 三项 → `options().copyDefaults(true)` → `saveConfig()`（把缺省键写回磁盘）→ 注册 `HudInfoAPI` → 注册事件 → 绑定命令/补全 → 若 `refresh-seconds>0` 以 `refresh*20` tick 周期对所有在线玩家 `applyConfig(p)`（`runAtFixedRate`，初始延迟=周期）。
- 热加载：`/hudinfo reload` → `reloadConfig()` + 只对**执行命令的玩家** `applyConfig(p)`（`HudInfoPlugin.java:60-63`、`HudInfoCommand.java:37-40`）；但周期性 `applyConfig` 会在下一个周期对所有在线玩家覆盖为最新配置。

#### A.3 命令（`HudInfoCommand`）

| 子命令 | 行为/输出 | 证据 |
|---|---|---|
| 非玩家 | `§c只能由玩家执行` | `HudInfoCommand.java:28-31` |
| 无参数 / 未知 | `§6[HudInfo] §f/hudinfo reset \| pos <on\|off> \| gameplay <文本\|off>` | `:32-35,68` |
| `reload` | `plugin.reloadConfigAndApply(p)`；`§6[HudInfo] §f配置已重载并应用` | `:37-40` |
| `reset` | `service.reset(p)`；`§6[HudInfo] §f已重置：位置与玩法均隐藏` | `:41-44` |
| `pos <on\|off>` | 缺参：`§c用法: /hudinfo pos <on\|off>`；`on = arg.equalsIgnoreCase("on") \|\| arg.equals("1")`（其余均视为 off）；`setPositionVisible(p,on)`；`§6[HudInfo] §f位置显示: §a开` / `§7关` | `:45-53` |
| `gameplay\|gp <文本\|off>` | 缺参：`§c用法: /hudinfo gameplay <文本\|off>`；`off`（忽略大小写）→ `setGameplayVisible(p,false)` + `§6[HudInfo] §f玩法显示: §7关`；否则 `String.join(" ", args[1..])` → `setGameplay(p,text)` + `§6[HudInfo] §f玩法: §e<text>` | `:54-67` |

- Tab 补全（`onTabComplete`）：`args.length==1` 按前缀补 `reset/pos/gameplay/reload`；`args.length==2`：`pos` → `on`,`off`；`gameplay` → `off`（`gp` 不在补全列表）；`HudInfoCommand.java:74-89`。
- 权限：无（命令与子命令均无校验）。

#### A.4 事件监听器（全部默认 priority、ignoreCancelled=false，经 `GlobalRegionScheduler` 延迟）

| 事件 | 延迟 | 处理 | 证据 |
|---|---|---|---|
| `PlayerJoinEvent` | 20 tick | `pushReset(p)` → `applyConfig(p)`（先发 reset 隐藏，再套 config 默认值） | `HudInfoPlugin.java:72-81` |
| `PlayerJoinEvent` | 60 tick | `applyConfig(p)`（保险：Spawn 等插件反复传送导致客户端重置 HUD） | `:84-87` |
| `PlayerChangedWorldEvent` | 10 tick | `pushReset(p)` → `applyConfig(p)`（切维度先清再补） | `:100-109` |
| `PlayerTeleportEvent` | 5 tick | `applyConfig(p)`（**不检查** `e.isCancelled()`） | `:111-115` |
| `PlayerRespawnEvent` | 20 tick | `applyConfig(p)` | `:117-121` |
| `PlayerQuitEvent` | 同步 | `pushReset(p)` → `service.clear(uuid)`（清状态） | `:123-128` |
| 周期任务 | 每 `refresh-seconds*20` tick | 对所有在线玩家 `applyConfig(p)`（自愈重推，覆盖 API 设置的状态） | `:47-55` |

- 每个回调都检查 `p.isOnline()`（除 Quit）。

#### A.5 状态机（`HudInfoService`）

- 每玩家 `State{boolean posVisible; boolean gameplayVisible; String gameplay=""}`，`ConcurrentHashMap<UUID,State>`，仅内存、不持久化；`clear(uuid)` 移除。
- 操作：
  - `setPositionVisible(p,v)`：`posVisible=v`；`push(p)`。
  - `setGameplay(p,text)`：`gameplay = text==null ? "" : text`；`gameplayVisible = !gameplay.isEmpty()`；`push(p)`。
  - `setGameplayVisible(p,v)`：`gameplayVisible=v`；`push(p)`（不改文本）。
  - `reset(p)`：三项清空（`false,false,""`）；`push(p)`（**不带 reset 标记**，仅普通推送）。
  - `applyState(p,posVisible,gameplayVisible,gameplay)`：一次性设置；`gameplay = gameplay==null ? "" : gameplay`；`gameplayVisible = gameplayVisible && !gameplay.isEmpty()`；只推一次 `push(p)`。
  - `clear(uuid)`：移除状态。
  - `pushReset(p)`：先把 state 清成 `false,false,""`；再发送带 `reset=true` 的载荷。
- `applyConfig(p)`：读 config 三个键后 `service.applyState(p, pos, gpVisible, gpText)`，并记日志 `[hudinfo] 应用配置 -> <name> pos=... gameplay=... text=...`。

#### A.6 客户端协议（`qexed_hudinfo`）

- Codec：`HudInfoEventCodec extends EventCodec<Map<String,Object>>`，`super("qexed","uiClient","qexed_hudinfo")`；`encodePayload` 原样返回 Map；`decodePayload` 把任意 Map 的 key 转 String（`HudInfoEventCodec.java:13-36`）。
- 发送：`PyrpcProvider.get().send(p, HudInfoEventCodec.INSTANCE, data)`；`PyrpcProvider` 未加载抛 `IllegalStateException` 被静默忽略；其它异常打 warning。
- 线格式（见 0.2）：`gzip(MessagePack(["ModEventS2C", ["qexed","uiClient","qexed_hudinfo", payloadMap], nil]))` 走 `floodgate:netease`。
- 普通 `push` 载荷字段：

| 字段 | 类型 | 值 |
|---|---|---|
| `event` | string | `"qexed_hudinfo"` |
| `pos_visible` | bool | `state.posVisible` |
| `gameplay_visible` | bool | `state.gameplayVisible` |
| `gameplay` | string | `state.gameplay`（可为空串） |

- `pushReset` 载荷字段：`event="qexed_hudinfo"`、`reset=true`、`pos_visible=false`、`gameplay_visible=false`、`gameplay=""`。
- 去重/节流：**无**（每次 API/命令/周期/事件调用都直接发送；周期 5s 会重复发相同内容）；下发对象恒为单个玩家。
- 日志：每次 `push` 打 `[hudinfo] push -> <name> pos=... gameplay=... text=...`；`pushReset` 打 `[hudinfo] reset -> <name>`。

#### A.7 公开 API 与交互

```java
public interface HudInfoAPI {
    void setPositionVisible(Player player, boolean visible);
    void setGameplay(Player player, String text);       // 空文本自动隐藏
    void setGameplayVisible(Player player, boolean visible);
    void reset(Player player);                          // 两个都隐藏、文案清空（普通 push）
    void push(Player player);                           // 按当前状态重推一次
}
```

- 服务注册：`ServicesManager.register(HudInfoAPI.class, this, this, ServicePriority.Normal)`。
- 下游消费者（源码 grep）：`qexed-rpg-encounter` 的 `Watchtower.java`（调用 `HudInfoAPI` 显示玩法文本）。
- 客户端实现约定：`client.py: ListenForEvent('qexed','uiClient','qexed_hudinfo',...)`，按 `payload["event"]` 分发（`HudInfoEventCodec.java:8-12`）。

### B. qexed 移植映射

#### B.1 建议实现形态与依赖顺序

- **建议：v4-compat WASM 插件**（纯状态机 + 定时推送 + 命令），依赖宿主：出站插件消息动作、Join/Leave/Respawn/Teleport/Dimension 事件、tick/定时器、玩家 KV（可选，原版不持久化）。
- 若不想让 WASM 侧处理 MessagePack/gzip：在宿主或 v4-compat 原生侧提供 `qexed_pyrpc` 编码服务（`SendPyrpcEvent { target, mod, system, event, payload_json }` 或共享 crate），插件只传 `serde_json::Value`；推荐把 gzip+MessagePack 编码放 **v4-compat 原生桥**（可加 `flate2`/`rmp-serde`，见 6.3）或宿主 `qexed_play_world`（已有 `flate2`，需加 msgpack 编码器），插件无感知。
- 依赖顺序：**第 3 位**（依赖 custom_payload 出站 + 玩家生命周期事件；可与 entity_level/entity_model 并行）。

#### B.2 需要订阅的宿主事件

| 需求 | 现有可用 | 需新增（建议结构） |
|---|---|---|
| 进服（20t/60t 延迟） | ✅ `PlayerJoin` | —（延迟由插件基于 `PlayerTick.tick` 计数或宿主提供 `after_ticks` 调度；见下） |
| 退服 | ✅ `PlayerLeave` | — |
| 重生 | 无 | `ExternalEvent::PlayerRespawn { player: ExternalPlayer }`（`respawn_for` 内部调用 `spawn_frames_with` 处派发，`world.rs:2879-2910`） |
| 传送 | 无 | `ExternalEvent::PlayerTeleport { player: ExternalPlayer, from: ExternalPose, to: ExternalPose, dimension_changed: bool }`（`teleport_for`、`switch_dimension_at_for`、`switch_dimension_for` 内派发；注意避免与内部传送死循环，可只在 `ExternalAction::Teleport`/命令/跨维度后派发） |
| 切维度 | 无（可归入 Teleport 的 `dimension_changed=true`，或单列 `PlayerChangedDimension`） | 建议单列 `PlayerChangedDimension { player, from_dimension, to_dimension }`，更贴近 `PlayerChangedWorldEvent` |
| 周期重推（5s） | ✅ `PlayerTick { tick, player }` 每 tick 派发（`world.rs:1285-1290`） | 可选新增 `ExternalEvent::ServerTick { tick: u64 }`（每 tick 一次，而非每玩家一次）或宿主定时器；若沿用 `PlayerTick`，插件按 `tick % (refresh*20) == 0` 触发，但每玩家每 tick 都有跨进程开销（见 6.4 性能注意） |

#### B.3 需要调用的宿主动作/查询

| 需求 | 现有可用 | 需新增（建议变体名 + 字段） |
|---|---|---|
| 向玩家发 `floodgate:netease` | 无（`custom_payload_payload` 编码已有，但只用于 bungeecord） | `ExternalAction::SendPluginMessage { target: MessageTarget, channel: String, data: Vec<u8> }`；`MessageTarget`：`Self`（当前事件玩家）、`Player{uuid}`、`All`、`Nearby{dimension,x,y,z,radius}`；hudinfo 用 `Self` |
| 可选：直接发 pyrpc 事件（宿主侧编码） | 无 | 方案 A：`SendPluginMessage` 由插件带已编码字节；方案 B：`SendPyrpcEvent { target: MessageTarget, mod: String, system: String, event: String, payload: serde_json::Value }`（宿主/桥负责 gzip+MessagePack） |
| 读取/写入玩家 HUD 状态 | 不需要宿主（插件内存）；若希望跨服/重连保留可放 `PlayerKv` | `PlayerKvSet/PlayerKvRemove`（通用扩展，见第 1 节） |

> 已覆盖提示：M33 第一批无插件消息动作；Workstream A 无关。注意 `ExternalAction::SetTitle` 目前退化为 `system_msg`，与 hudinfo 无关（hudinfo 走客户端 ModSDK 左下角 UI，不是原版 actionbar/title）。

#### B.4 数据模型与持久化

- 插件内存 `HashMap<uuid, State{pos_visible: bool, gameplay_visible: bool, gameplay: String}>`；`PlayerLeave` 时先 `pushReset` 再移除；不落盘（与原版一致）。
- 配置：rpg1 YAML 3 个键；移植建议保留键名与默认值（rpg1：`position.visible=true`、`gameplay.visible=true`、`gameplay.text="§a[阶段1] §f悬浮乐岛"`、`refresh-seconds=5`）；注意 `applyState` 的 `gameplay_visible && !gameplay.is_empty()` 语义与 `setGameplay` 自动显隐语义要逐条保留。
- 注意原版「周期重推覆盖 API 状态」行为：`refresh-seconds>0` 时每周期都会把 `config` 值覆盖到所有在线玩家（API 设置的临时文本 5s 内被冲掉）；移植时若希望 API 设置持久，应改为「仅重推当前 state」而不是「重新 applyConfig」——这是原版实现的一个副作用，建议在规格里标注并按需决策（默认保持原版行为或修正并记录）。

#### B.5 客户端通道

- 出站 `floodgate:netease`（`ModEventS2C` gzip+MessagePack，见 0.2、A.6）；单玩家；无去重/节流；`reset=true` 载荷只用于 `pushReset`（Join/ChangedWorld/Quit 及 `reset` 以外的 `pushReset` 调用）。
- 编码位置建议：`qexed_play_world` 只透传 `SendPluginMessage` 原始字节；`qexed_pyrpc` 编码器（MessagePack+gzip）放 v4-compat 原生桥或共享 crate，WASM 插件通过 `SendPyrpcEvent` 或原生 helper 生成字节。原因：WASM 插件仓库为 `wasm32` 目标，新增 `rmp-serde`/`flate2` 可行但增大体积；放原生桥可被后续 ~90 个 `qexed_*` 事件复用（`rpg-plugin-capabilities.md:185`）。

#### B.6 命令/权限接入

- `/hudinfo`（别名 `hi`），无权限节点（默认所有玩家）；子命令 `reset|pos|gameplay|gp|reload`；Tab 补全见 A.3。
- r1 WASM 命令路径同第 1 节 B.6：`PluginCommandDefinition` 不支持 aliases（`hi` 缺失）与 usage/tab 补全；`CommandExecute` 的 `argument` 是整串（`mod.rs:723-744` 把 `parts[1..]` trim 后传入，插件自行 `split_whitespace`）。Tab 补全在 r1 无对应机制（缺口，需宿主/代理支持命令树或插件声明补全）。
- 该命令仅玩家可用（`Command` 事件天然带玩家），无需控制台支持。

#### B.7 测试与验收

- 纯逻辑单测：`applyState`（gameplay 空串强制隐藏）、`setGameplay("")` 自动隐藏、`setGameplayVisible(false)` 保留文本、`reset` 三项清空、`pushReset` 载荷含 `reset=true`。
- 协议金样测试：对固定 state 编码 `qexed_hudinfo` 载荷，断言：
  - 顶层 MessagePack 数组长度 3，`[0]=="ModEventS2C"`，`[1][0..3]==["qexed","uiClient","qexed_hudinfo"]`，`[1][3]` 为 map 且字段/类型完全匹配；`[2]` 为 nil；
  - 外层 gzip magic `1f 8b`，解压后与未压缩 MessagePack 字节一致；
  - `pushReset` 载荷额外含 `reset=true`。
- 宿主帧注入测试：`SendPluginMessage{Self,"floodgate:netease",bytes}` → 断言出站帧 `PACKET_CUSTOM_PAYLOAD`，`parse_custom_payload` 得到通道与原始字节。
- 定时/事件测试：模拟 `PlayerJoin` 后 tick 20/60 次触发两次动作；`PlayerLeave` 触发 reset；`refresh-seconds=0` 不启动周期。
- Docker 命令示例：`cargo test -p qexed_plugin_api -p qexed_play_world -p qexed_v4_compat --locked`（不触碰 5 服/桌面）。

#### B.8 已覆盖/不重复

- 不重复 M33 第一批：`PlayerJoin`/`PlayerLeave` 已派发；本插件新增的是 `PlayerRespawn`/`PlayerTeleport`/`PlayerChangedDimension`、`SendPluginMessage`、定时/周期触发与 pyrpc 编码。
- 与 Workstream A 无关。

---

## 4. `level_stats`

### A. 原 Java 行为规格

#### A.1 `plugin.yml`

| 键 | 值 | 证据 |
|---|---|---|
| name / description / prefix / version | `level_stats` / `等级属性（怪物数值缩放；玩家属性可交由 Limiter 单独管理）` / `LStats` / `1.1.0`（字面量） | `level_stats/core/src/main/resources/plugin.yml:1-4` |
| main | `com.qexed.levelstats.LevelStatsPlugin` | `:6` |
| api-version / load | `26.3` / `POSTWORLD` | `:7-8` |
| authors / website | `我跑路了` / `https://qyxy.qexed.com` | `:10-11` |
| softdepend | `[ entity_level, entity_model ]`（另运行时反射/软依赖 `mob_stack`、`Limiter` 编译期依赖） | `:13`、`core/build.gradle.kts` |
| commands | `levelstats`：description `等级属性`，usage `/levelstats reload\|info`，aliases `[ lstats ]`，permission `levelstats.admin`，permission-message `你没有权限` | `:15-21` |
| permissions | `levelstats.admin: default: op` | `:23-25` |

#### A.2 配置键与默认值（代码默认值 vs 源码资源 vs rpg1）

| 键 | 代码默认（`LevelStatsPlugin.java`） | 源码资源 `config.yml` | rpg1 实际 `config.yml` | 说明 |
|---|---|---|---|---|
| `player.enabled` | **仅部署 jar 读取**（源码无）；推测默认 true | 无此键 | `false` | rpg1 由 Limiter 单写玩家属性；精确分支待核实 |
| `player.max-health.base/per-level/max` | 20.0 / 2.0 / 200.0 | 同 | 同 | 玩家生命上限公式 |
| `player.attack-damage.base/per-level/max` | 1.0 / 0.5 / 50.0 | 同 | 同 | 玩家攻击力属性公式 |
| `player.hunger.base/per-level/max` | 20 / 1 / 40 | 同 | 同 | 虚拟饥饿池上限 |
| `bow.enabled` | true | true | true | 弓箭伤害补偿开关 |
| `bow.use-attack-attribute` | true | true | true | 用 ATTACK_DAMAGE 属性计算加成 |
| `bow.base-attack` | 1.0 | 1.0 | 1.0 | 视为武器基础、不加到箭上的部分 |
| `bow.fix-stuck-arrow` | **仅部署 jar 读取**（源码无，默认 false） | false（仅注释） | false | 零速箭补速度修复 |
| `bow.speed-base` | **仅部署 jar 读取**（源码无，默认 3.0） | 无 | 无（走默认 3.0） | 满蓄力初速度 |
| `mob.enabled` | true | true | true | 怪物属性总开关 |
| `mob.use-player-formula` | true | true | true | 非 scale 模式下复用 player.* 公式 |
| `mob.health-mode` | `"scale"` | 无 | `scale` | `scale`=原版基础×倍率；否则走 base/per/max 公式 |
| `mob.attack-mode` | `"scale"` | 无 | `scale` | 同上（攻击） |
| `mob.scale.max-health.per-level/max-multiplier` | 0.15 / 8.0 | 无 | 0.11 / 12.0 | 普通怪血量倍率 |
| `mob.scale.attack-damage.per-level/max-multiplier` | 0.10 / 5.0 | 无 | 0.045 / 5.0 | 普通怪攻击倍率 |
| `mob.scale.armor.per-level/max-bonus` | 0.25 / 12.0（读取时 `Math.max(0,...)`） | 无 | 0.11 / 12.0 | 敌人护甲加成（`applyEnemyArmor`） |
| `mob.armor-enabled` | true（`getBoolean(...,true)`） | 无 | 无（默认 true） | 关闭时护甲写 0 |
| `mob.max-health.base/per-level/max` | 回退到 `hpBase/hpPer/hpMax`（20/2/200） | 20.0/2.0/200.0 | 20.0/2.0/200.0 | 仅非 scale 且 `use-player-formula=false` 时用 |
| `mob.attack-damage.base/per-level/max` | 回退到 `atkBase/atkPer/atkMax`（1/0.5/50） | 1.0/0.5/50.0 | 同 | 同上 |
| `mob.ignore-types` | 空 | `[ARMOR_STAND, ITEM_FRAME]` | 同 | 大写比较 `type.name()` |
| `mob.dummy.max-health` / `mob.dummy.armor` | 99999.0 / 0.0 | 99999 / 0 | 同 | PDC `qexed:dummy` 训练假人写死 |
| `mob.custom.scale.max-health.per-level/max-multiplier` | 回退到 `mobHpPerMult`/`mobHpMaxMult` | 0.15 / 8.0 | 0.15 / 12.0 | 自定义模型怪血量成长（`grow`） |
| `mob.custom.scale.attack-damage.per-level/max-multiplier` | 回退到 `mobAtkPerMult`/`mobAtkMaxMult` | 0.10 / 5.0 | 0.045 / 5.0 | 自定义模型怪攻击成长 |
| `mob.custom.scale.armor.per-level/max-bonus` | 源码 `applyCustomMob` 实际用全局 `mobArmorPerLevel/mobArmorMaxBonus`（未读 `mob.custom.scale.armor.*`） | 0.25 / 12.0（配置存在但未被读取） | 0.15 / 12.0（同上未读，实际走 `mob.scale.armor`=0.11/12.0） | **源码行为**：自定义怪护甲也走 `mob.scale.armor` |
| `mob.custom.profiles.<model>.health/damage/armor` | 缺省回退实体类型默认属性（MAX_HEALTH 20 / ATTACK_DAMAGE 2 / ARMOR 0） | 5 个 profile | 5 个 profile（同源码） | 仅 `customModel` 非空时用 |
| `mob.attribute-max-health-cap` | 100000.0（仅 `onEnable` 反射读一次） | 无 | 无（默认 100000） | 解除原版 MAX_HEALTH 1024 上限（NMS `RangedAttribute.maxValue`） |
| `exp.enabled` | true | true | true | 击杀经验缩放开关 |
| `exp.base-multiplier` | 1.0 | 1.0 | 1.0 | 倍率基数 |
| `exp.per-level` | 0.08 | 0.08 | 0.11 | 每级增量 |
| `exp.max-multiplier` | 30.0 | 30.0 | 12.0 | 倍率上限 |
| `exp.ignore-types` | 空 | `[ARMOR_STAND]` | `[ARMOR_STAND]` | 大写比较 |
| `loot.enabled` | false | false | false | 掉落表总开关 |
| `loot.clear-vanilla` | true | true | true | 命中段落是否清原版掉落 |
| `loot.multiply-by-stack` | true | true | true | 聚合体按层数倍增 |
| `loot.tables` | `[]` | `[]`（含注释示例） | `[]` | 等级段落列表 |

- `mob.custom.profiles` rpg1 实际：`holy_guard{health:500,damage:14}`、`zombie_shieldbearer{health:20}`、`drowned_mortar{health:20}`、`zombie_swordsman{health:20}`、`vindicator_lance_charger{health:30}`（`server/rpg1/plugins/level_stats/config.yml:79-90`）。
- 热加载：`/levelstats reload` → `reload()` 重读全部键（含 `LootTable.reload()`），清空 `origHp/origAtk` 缓存，并 `refreshLoadedCustomMobs()`；`mob.attribute-max-health-cap` 只在 `onEnable` 读，reload 不重设。
- 持久化：无数据库/文件；玩家 PDC 键 `new NamespacedKey(this, "hunger_pool")`（namespace=`level_stats`，key=`hunger_pool`，INTEGER）；实体 PDC 键见 A.5。

#### A.3 命令

| 子命令 | 行为/输出 | 证据 |
|---|---|---|
| `reload` | `reload()` + `refreshLoadedCustomMobs()`；`§6[LStats] §f已重载`；**任意发送者可用** | `LevelStatsPlugin.java:551-557` |
| （非玩家且非 reload） | `§c只能玩家使用` | `:558-561` |
| 无参/`info`/其它 | 玩家：依次输出 `§6[LStats] §f等级=<lv>`、`§7 生命上限=<maxHealth> 攻击力=<attackDamage>`、`§7 饥饿上限=<maxHunger> (原版20 + 虚拟池 <pool>)`、`§7 食物=<food>/20` | `:562-568` |

- 无 Tab 补全；命令内无额外权限校验（Bukkit 入口按 `levelstats.admin` 默认 op 拦截）。

#### A.4 事件监听器（逐个）

| 事件 | priority / ignoreCancelled | 处理逻辑 | 证据 |
|---|---|---|---|
| `EntitiesLoadEvent` | 默认 / false | 复制 `event.getEntities()`；延迟 2 tick 对每个实体 `refreshLoadedCustomMob(entity)` | `:374-380` |
| `PlayerJoinEvent` | 默认 / false | 延迟 20 tick `refresh(player)` | `:393-397` |
| `CreatureSpawnEvent` | `MONITOR` / false | 延迟 2 tick `applyMob(entity)`（等级由 spawn_level 在 HIGH 写好） | `:399-404` |
| `EntityLevelChangeEvent` | 默认 / false | 实体非玩家：延迟 1 tick `applyMob(entity)`；玩家：延迟 1 tick `refresh(player)` | `:406-417` |
| `FoodLevelChangeEvent` | `HIGH` / false | 仅玩家：`lv=levelOf(p)`；`bonus=maxHunger(lv)-20`；`bonus<=0` return；`target=e.getFoodLevel()`；`target >= p.getFoodLevel()` return（只处理下降）；`target >= 20` return；`pool=getPool(p)`；`pool<=0` return；`setPool(pool-1)`；`e.setFoodLevel(20)`（用池子顶住这一格） | `:423-437` |
| `PlayerItemConsumeEvent` | 默认 / false | 玩家：`lv`；`bonus=maxHunger(lv)-20`；`bonus<=0` return；`p.getFoodLevel() < 20` return；`pool=getPool(p)`；`pool < bonus` → `setPool(pool+1)`（吃饱时每消耗一次 +1，上限 bonus；不检查物品是否食物） | `:440-449` |
| `EntityShootBowEvent`（**仅部署 jar**） | 待核实（源码无） | 推测：`fixStuckArrow` 开启时若箭初速≈0，用朝向 + `bow.speed-base`(3.0)×力度补速度（延迟/实体线程执行，见 `lambda$onShootBow$0(Projectile,Player,float,ScheduledTask)`） | 部署 jar 常量池；`config.yml:39-43` 注释；**待核实** |
| `EntityDeathEvent` `onDeathLoot` | `HIGHEST` / `ignoreCancelled=true` | `lootTable==null` return；`Player` return；`lv=levelOfEntity(le)`；`band=lootTable.bandFor(lv)`；`band==null` return（完全不动原版掉落）；`stack=1`，若 `MobStackAPI` 服务存在则 `max(1,getCount(le))`；`clearVanilla` → `e.getDrops().clear()`；`e.getDrops().addAll(lootTable.roll(band, stack))` | `:458-478` |
| `EntityDeathEvent` `onDeathExp` | `HIGH` / `ignoreCancelled=true` | `!expEnabled` return；`Player` return；`expIgnore` 含 `type.name()` return；`baseExp=e.getDroppedExp()`；`<=0` return；`lv<=1` return；`mult=min(expMaxMult, expBaseMult + expPerLevel*(lv-1))`；`mult<=1.0` return；`scaled=round(baseExp*mult)`；`e.setDroppedExp(scaled)` | `:491-509` |
| `EntityDamageByEntityEvent` `onArrowDamage` | `HIGH` / `ignoreCancelled=true` | `!bowEnabled \|\| !bowUseAttr` return；`damager` 必须 `Projectile`；`proj.getShooter()` 必须 `Player`；取 `ATTACK_DAMAGE` 属性；`bonus=max(0, atk.getValue()-bowBaseAttack)`；`bonus<=0` return；`e.setDamage(e.getDamage()+bonus)` | `:512-526` |

- `onEnable` 周期任务：延迟 20 tick 起每 20 tick（1s）：重新解析 `EntityLevelAPI` 服务；对所有在线玩家 `refresh(p)`（升级/插件改属性后自动跟上）。
- 延迟 30 tick 执行 `refreshLoadedCustomMobs()`。
- 部署 jar 额外有 `onShootBow(EntityShootBowEvent)`（源码无）。

#### A.5 持久化（PDC / NamespacedKey）

| 键 | 原文 | 类型 | 写入时机 | 证据 |
|---|---|---|---|---|
| 玩家饥饿池 | `new NamespacedKey(this, "hunger_pool")` → namespace=`level_stats`、key=`hunger_pool` | `INTEGER`（`setPool` 写 `Math.max(0,v)`） | `FoodLevelChangeEvent` 消耗 -1；`PlayerItemConsumeEvent` 吃饱 +1（≤bonus） | `LevelStatsPlugin.java:106,423-449,530-546` |
| 自定义怪等级 | `new NamespacedKey("qexed","custom_mob_level")` | `INTEGER` | `applyCustomMob` 末尾写 `level` | `:43,333,369-370` |
| 守卫标记（读） | `new NamespacedKey("qexed","guard")` | `STRING`，值 `"guard"` | 其它插件写；`customModel` 识别为 `holy_guard`；`applyEnemyArmor` 对 guard 也生效 | `:42,308,345-346` |
| 训练假人标记（读） | `new NamespacedKey("qexed","dummy")` | `STRING`（存在即真） | `QexedScene` 生成 | `:228-237` |
| 受管怪保护（读） | `new NamespacedKey("qexed","managed-mob-stats")` | `BYTE`（存在即跳过 `applyMob`） | 其它插件（如 Limiter/战斗插件）写入 | `:224-225,342` |

- 无数据库/文件持久化；`origHp`/`origAtk` 为 `EnumMap<EntityType,Double>` 内存缓存（首次见该类型时从 `type.getDefaultAttributes()` 取原版基础值，reload 清空）。

#### A.6 数值公式（完整）

**玩家（`LevelStatsAPI` / `refresh`）**

- `maxHealth(lv) = min(player.max-health.max, base + per-level * (lv - 1))`，默认 `min(200, 20 + 2*(lv-1))`；`lv` 来自 `EntityLevelAPI.getLevel(p)`（缺失/异常按 1）。
- `maxHunger(lv) = min(player.hunger.max, base + per-level * (lv - 1))`，默认 `min(40, 20 + 1*(lv-1))`（int）。
- `attackDamage(lv) = min(player.attack-damage.max, base + per-level * (lv - 1))`，默认 `min(50, 1 + 0.5*(lv-1))`。
- `refresh(p)`（源码版；部署 jar 受 `player.enabled` 控制，精确跳过范围待核实）：
  - `MAX_HEALTH` 属性：`want=maxHealth(lv)`；若 `|hp.getBaseValue()-want| > 1e-6`：`ratio = hp.getValue() / max(1e-6, hp.getBaseValue())`；`hp.setBaseValue(want)`；`p.setHealth(min(want, max(1.0, want * min(1.0, ratio))))`（保持血量比例，最低 1）。
  - `ATTACK_DAMAGE` 属性：`want=attackDamage(lv)`；差 >1e-6 时 `setBaseValue(want)`。
- 虚拟饥饿池（原版饥饿条固定 20 格）：
  - 池上限 `bonus = maxHunger(lv) - 20`；`bonus<=0` 时事件直接跳过。
  - 掉饥饿（`FoodLevelChangeEvent`）：仅当食物下降且目标 `<20` 且池 `>0`：池 -1，食物强制设为 20。
  - 吃饱进食（`PlayerItemConsumeEvent`）：仅当 `food >= 20` 且池 `< bonus`：池 +1。
  - 池存 PDC `level_stats:hunger_pool`；无自动恢复/衰减。

**弓箭**

- `bonus = max(0, attacker.ATTACK_DAMAGE.getValue() - bow.base-attack)`；`bonus>0` 时 `event.damage += bonus`；要求 `bow.enabled && bow.use-attack-attribute`、弹射物、射手为玩家。
- `fix-stuck-arrow`（部署 jar）：零速箭按朝向 + `bow.speed-base`（默认 3.0）× 力度补初速；精确公式待核实。

**怪物属性（`applyMob`）**

- 前置过滤：`!mob.enabled` 返回；必须 `LivingEntity`；跳过 `Player`/`isDead()`/`!isValid()`；`mob.ignore-types` 含 `type.name()` 跳过；`MobStackAPI.isStacked(le)` 跳过；PDC `qexed:managed-mob-stats`（BYTE）存在跳过。
- 训练假人：PDC `qexed:dummy`（STRING）存在 → `MAX_HEALTH.base = mob.dummy.max-health`（99999）；若当前血量 > 新上限则设为上限；`ARMOR.base = mob.dummy.armor`（0）；返回。
- 自定义模型怪：`customModel(le)`：
  - 非 `Mob` → null；
  - PDC `qexed:guard` STRING == `"guard"` → `"holy_guard"`；
  - 否则必须 `Enemy` 且 `entity_model` 插件启用且 `EntityModelAPI.get()!=null`；`id=models.getModel(e)`；以 `"qexed:"` 开头则取后缀，否则 null。
- `applyCustomMob(le, model, level)`：
  - `profile = "mob.custom.profiles." + model`；
  - `baseHealth = profile.health ?? defaultAttribute(type, MAX_HEALTH, 20)`；
  - `baseDamage = profile.damage ?? defaultAttribute(type, ATTACK_DAMAGE, 2)`；
  - `maxHealth = grow(baseHealth, level, "max-health", mobHpPerMult, mobHpMaxMult)`，其中 `grow(base, level, stat, perLevel, cap)`：`step = max(0, cfg("mob.custom.scale.<stat>.per-level", perLevel))`；`max = max(1, cfg("mob.custom.scale.<stat>.max-multiplier", cap))`；`return max(1, base * min(max, 1 + step*(level-1)))`；
  - `attack = grow(baseDamage, level, "attack-damage", mobAtkPerMult, mobAtkMaxMult)`；
  - 写 `MAX_HEALTH`：差 >1e-6 时 `fraction = health / hp.getValue()`；`setBaseValue(maxHealth)`；`cap=hp.getValue()`；`setHealth(max(min(1,cap), min(cap, cap*fraction)))`（保持比例，至少 1）；
  - 写 `ATTACK_DAMAGE`：差 >1e-6 时 `setBaseValue(attack)`；
  - `applyEnemyArmor(le, baseArmor(profile.armor ?? defaultAttribute(type, ARMOR, 0)), level)`（注意：使用全局 `mob.scale.armor.*`，不是 `mob.custom.scale.armor.*`）；
  - PDC `qexed:custom_mob_level` = `level`。
- 普通怪：
  - 血量：`health-mode == "scale"` → `baseHpOrig = origHp[type] ?? defaultAttribute(type, MAX_HEALTH, 20)`；`mult = min(mob.scale.max-health.max-multiplier, 1 + mob.scale.max-health.per-level*(lv-1))`；`hp = max(1.0, baseHpOrig * mult)`。
    否则 `hp = mobUsePlayer ? min(hpMax, hpBase+hpPer*(lv-1)) : min(mobHpMax, mobHpBase+mobHpPer*(lv-1))`。
  - 攻击：`attack-mode == "scale"` → `baseAtkOrig = origAtk[type] ?? defaultAttribute(type, ATTACK_DAMAGE, 2.0)`；`mult = min(mob.scale.attack-damage.max-multiplier, 1 + mob.scale.attack-damage.per-level*(lv-1))`；`atk = max(0.5, baseAtkOrig * mult)`。
    否则 `atk = mobUsePlayer ? min(atkMax, atkBase+atkPer*(lv-1)) : min(mobAtkMax, mobAtkBase+mobAtkPer*(lv-1))`。
  - 写 `MAX_HEALTH`：差 >1e-6 时 `setBaseValue(hp)` 且 `le.setHealth(hp)`（**直接满血**）；写 `ATTACK_DAMAGE` 同理（不回血）。
  - `applyEnemyArmor(le, defaultAttribute(type, ARMOR, 0), lv)`。
- `defaultAttribute(type, attr, fallback)`：`type.hasDefaultAttributes()` 为假返回 fallback；`getDefaultAttributes().getAttribute(attr)` 为空返回 fallback；否则 `baseValue`。
- `applyEnemyArmor(e, base, level)`：仅当 `e instanceof Enemy` 或 PDC `qexed:guard` STRING 存在；`ARMOR` 属性存在；`wanted = mob.armor-enabled ? max(0, base + min(mob.scale.armor.max-bonus, mob.scale.armor.per-level * max(0, level-1))) : 0.0`；差 >1e-6 时写 `ARMOR.base`。
- `refreshLoadedCustomMob(entity)`：`!isValid \|\| isDead \|\| customModel(entity)==null` 返回；读 PDC `qexed:custom_mob_level` INTEGER `stored>0` 且 `EntityLevelAPI.hasLevel(entity)==false` 且 API 非空 → `levels.setLevel(entity, stored)`；然后 `applyMob(entity)`。用于 `EntitiesLoadEvent`、启动延迟 30t、reload。

**击杀经验（`onDeathExp`）**

- 倍率 `mult = min(exp.max-multiplier, exp.base-multiplier + exp.per-level * (lv - 1))`；`lv<=1` 或 `mult<=1.0` 不改；`droppedExp = round(baseExp * mult)`（四舍五入 `Math.round`）。
- rpg1 参数：base 1.0、per-level 0.11、max 12.0（90 级：`min(12, 1+0.11*89)=10.79`）。
- 与 `mob_stack`：整叠死亡由 mob_stack 先 ×层数，本插件再 ×等级倍率；掉层替身带该层等级再走本插件；乘法可交换。

**掉落表（`LootTable`）**

- 配置：`loot.enabled`（false）、`loot.clear-vanilla`（true）、`loot.multiply-by-stack`（true）、`loot.tables`（list）。
- `reload()`：`enabled=false` 直接清空 bands 返回；每个表项：`min-level` 默认 1，`max-level` 默认 9999；`drops` 列表：`item` 用 `Material.matchMaterial(name.toUpperCase())`（未知物品 warnOnce 后跳过该条），`min` 默认 1，`max` 默认 `min` 且 `max = max(min, val)`，`chance` 默认 1.0；异常表项吞掉。
- `bandFor(level)`：`!enabled` → null；按配置顺序返回第一个 `minLevel <= level <= maxLevel` 的 Band；无命中 → null（不改原版掉落）。
- `roll(band, stackCount)`：`mul = multiplyByStack ? max(1, stackCount) : 1`；对每条 Drop：`if (chance < 1.0 && rnd.nextDouble() > chance) continue;`（`ThreadLocalRandom`；`chance=0` 仍极小概率通过，属边界）；`amount = rnd.nextInt(min, max+1) * mul`；`amount<=0` 跳过；按 `material.getMaxStackSize()` 拆成多堆（每堆 ≤ 最大堆叠）。
- 死亡处理：命中段落时 `clear-vanilla=true` 清空原版 `drops` 再加入 roll 结果；`false` 保留原版并追加。`stackCount` 来自 `MobStackAPI.getCount(le)`（服务不存在则 1）。

**解除血量上限（`unlockMaxHealthCap`）**

- 反射 `org.bukkit.craftbukkit.attribute.CraftAttribute.bukkitToMinecraftHolder(Attribute.MAX_HEALTH)` → NMS `RangedAttribute.maxValue` 字段设为 `mob.attribute-max-health-cap`（默认 100000.0）；失败仅 warning（仍受 1024 限制）。

#### A.7 公开 API 与交互

```java
public interface LevelStatsAPI {
    static LevelStatsAPI get();
    double maxHealth(int level);
    int maxHunger(int level);
    double attackDamage(int level);
    void refresh(Player player);
}
```

- 服务注册：`ServicesManager.register(LevelStatsAPI.class, this, this, ServicePriority.Normal)`；源码 grep 无其它插件调用（主要供外部/未来使用）。
- 依赖/联动：
  - `entity_level`：`EntityLevelAPI.getLevel` 取玩家/实体等级；监听 `EntityLevelChangeEvent`。
  - `entity_model`：`customModel` 调 `EntityModelAPI.getModel`；`customModel` 要求 `entity_model` 插件已启用。
  - `mob_stack`：`isStacked`、`getCount`（反射 `ServicesManager` 取 `com.qexed.mobstack.api.MobStackAPI`，缺失/异常按未堆叠/1 层）。
  - `Limiter`：rpg1 `player.enabled=false`，玩家 MAX_HEALTH/ATTACK_DAMAGE 由 Limiter 的 RPG 曲线单写；本插件保留怪物/饥饿池/弓箭。
  - `spawn_level`：刷怪时在 HIGH 优先级写等级，本插件 MONITOR 延迟 2t 套属性。
  - `QexedScene`/`QexedRpgEncounter` 等：写 PDC `qexed:dummy`、`qexed:guard`、`qexed:managed-mob-stats` 与模型。
  - Geyser：`qexed:entity_meta` 读实体真实 Java 属性血量（`QexedEntityMeta`），因此本插件改 `MAX_HEALTH` 后 Geyser 名字血量自动跟随（需属性同步包）。

### B. qexed 移植映射

#### B.1 建议实现形态与依赖顺序

- **建议：v4-compat WASM 插件**（配置/公式/事件编排复杂但均为低频事件；纯函数与配置可完整移植），依赖宿主「实体/玩家属性、伤害/死亡/掉落/经验/进食/射箭事件、KV、实体等级查询」。
- 备选：若 1s 周期 `refresh` 或怪物属性应用频率高，可下沉为 T1 原生插件（`qexed_plugin::native` cdylib，见 M34）或宿主内置模块；但优先保持 WASM 插件形态，减少宿主耦合。
- 依赖顺序：**第 4 位**（排在 `entity_level`、`entity_model` 之后；需要宿主属性/伤害/死亡事件；饥饿池可先落地，弓箭/进食/自然怪需宿主先补对应系统）。

#### B.2 需要订阅的宿主事件

| 需求（原版事件） | 现有可用 | 需新增（建议结构/字段） |
|---|---|---|
| `PlayerJoinEvent`（延迟 20t refresh） | ✅ `PlayerJoin` | 延迟可由 `PlayerTick` 计数或宿主 `after_ticks` |
| `CreatureSpawnEvent`（MONITOR 延迟 2t applyMob） | 无（r1 无自然刷怪） | `ExternalEvent::EntitySpawn { entity, cause }`（受管实体 upsert 成功即派发；自然怪将来复用） |
| `EntitiesLoadEvent`（延迟 2t 自定义怪恢复） | 无 | `ExternalEvent::EntitiesLoad { dimension: String, entities: Vec<ExternalEntity> }`（区块加载受管实体时；或由插件在 `EntitySpawn` 自行恢复） |
| `EntityLevelChangeEvent` | 无 | `ExternalEvent::EntityLevelChange { entity, old_level, new_level }`（见第 1 节） |
| `FoodLevelChangeEvent` | 无（仅 `SurvivalState::tick` 内部扣食物，`player.rs:495-502`；无事件） | `ExternalEvent::FoodLevelChange { player: ExternalPlayer, food: i32, saturation: f32 }`，在 `SurvivalState::tick` 食物从 20→19 等变化点派发；配套 `ExternalAction::FoodLevelResult { player_uuid, cancel: bool, food: Option<i32>, saturation: Option<f32> }` |
| `PlayerItemConsumeEvent` | 无（r1 **无进食/消耗物品流程**） | `ExternalEvent::PlayerItemConsume { player, item: String, count: i32 }`；需宿主先实现「使用食物回饥饿」流程（当前 `handle_use_item_on`/`handle_player_action` 只处理方块交互/挖掘/放置等） |
| `EntityShootBowEvent` / 箭矢 | 无（r1 **无弹射物/弓箭系统**） | `ExternalEvent::EntityShootBow { player, projectile_id, force: f32, item: String }` + `ExternalAction::SetProjectileVelocity { entity_id, x, y, z }`；或先在无弓箭系统时标注阻塞 |
| `EntityDamageByEntityEvent`（箭伤） | 无（仅玩家攻击受管实体 `PlayerAttack`；无弹射物伤害、无实体互伤） | `ExternalEvent::EntityDamage { victim, damager: ExternalDamager, damage: f32, cause: String }`，`ExternalDamager` 枚举 `Player{uuid}`/`Projectile{owner: Option<String>, kind}`/`Entity`/`Other`；配套 `ExternalAction::EntityDamageResult { victim_uuid, cancel: bool, damage: Option<f32> }` |
| `EntityDeathEvent`（掉落/经验） | 无（受管实体死亡仅内部移除，不掉落/不给经验） | `ExternalEvent::EntityDeath { entity, killer: Option<ExternalPlayer>, drops: Vec<ExternalDropItem>, dropped_exp: i32 }`；配套 `ExternalAction::EntityDeathResult { entity_id, clear_vanilla: bool, drops: Option<Vec<ExternalDropItem>>, dropped_exp: Option<i32> }`（在移除实体前落地掉落/经验） |
| 周期 20t 刷新 | ✅ `PlayerTick`（每 tick 每玩家）或新增 `ServerTick` | 建议 `ExternalEvent::ServerTick { tick: u64 }` 每 tick 一次；或插件按 `tick % 20 == 0` 处理 `PlayerTick`（注意跨进程频率） |
| 玩家退出/死亡 | ✅ `PlayerLeave`、`PlayerDeath` | — |

#### B.3 需要调用的宿主动作/查询

| 需求 | 现有可用 | 需新增（建议变体名 + 字段） |
|---|---|---|
| 玩家 MAX_HEALTH / ATTACK_DAMAGE 属性与血量比例保持 | 仅 `SetTitle`/`DamagePlayer`；`SurvivalState` 固定 20 上限 | `ExternalAction::SetPlayerAttributes { player_uuid: String, max_health: Option<f32>, attack_damage: Option<f32>, health: Option<f32>, keep_health_ratio: bool }`；宿主 `PlayerSession` 增加 `max_health`/`attack_damage` 字段（替换 `MAX_HEALTH` 常量用法：自然回复上限、NBT clamp、`set_health` 包值）；并发送 `ClientboundUpdateAttributesPacket`（**codec 目前没有该包构造，需新增 `update_attributes_payload`**），否则 Java 客户端血条上限仍 20、Geyser 读到的 maxHealth 也是 20 |
| 玩家饥饿池事件修改食物 | 无 | `ExternalAction::FoodLevelResult { player_uuid, cancel, food: Option<i32>, saturation: Option<f32> }`（宿主落地并触发 `set_health` 包） |
| 实体属性（MAX_HEALTH/ATTACK_DAMAGE/ARMOR）与血量 | 受管实体只有 `health: f32`，仅 `EntityAttackResult` 可扣血 | `ExternalAction::SetEntityAttributes { entity_uuid: String, max_health: Option<f32>, health: Option<f32>, attack_damage: Option<f32>, armor: Option<f32>, heal_to_max: bool, keep_health_ratio: bool }`；`EntityRecord` 增加对应字段；发 `set_entity_data` 血量（LivingEntity index 9 DATA_HEALTH）与 `update_attributes` 包；`ExternalAction::EntityAttackResult` 的 `damage` 缺省/扣血应以 `max_health` 为上限 |
| 自定义模型判断 | 无（宿主尚无 `model_id`） | `ExternalEntity.model_id`（由 `SetEntityDisplay`/`EntityUpsert` 维护）或 `EntityKvGet` 读 `entity_model` 状态 |
| 实体/玩家 PDC 读写 | 无 | `EntityKvSet/Remove`、`PlayerKvSet/Remove`（`KvValue` 枚举 Int/Float/String/Bytes）；读值随事件快照 `ExternalEntity.kv` / `ExternalPlayer.pdc` 下发，或 `EntityQuery`/`PlayerQuery` 响应式查询 |
| 死亡掉落/经验结果 | 无 | `EntityDeathResult`（见 B.2）；宿主需在受管实体死亡流程中先派发 `EntityDeath`，拿到结果后生成掉落物实体/给击杀者经验（r1 目前无掉落物实体与经验拾取完整流程，属较大缺口） |
| 实体等级读取 | 无 | `ExternalEntity.level`（宿主维护，见第 1 节）或 `EntityKvGet("entity_level:entity_level")` |
| `mob_stack` 堆叠数/是否堆叠 | 无 | 若后续移植 mob_stack，在 `ExternalEntity` 增加 `stack_count: i32`/`is_stacked: bool`；当前按 1/未堆叠处理 |
| 训练假人/守卫标记 | 无 | 走实体 KV：`qexed:dummy`、`qexed:guard`、`qexed:managed-mob-stats`、`qexed:custom_mob_level` |

> 已覆盖提示：M33 第一批已提供 `PlayerAttack` + `EntityAttackResult`（受管实体扣血/死亡移除）与 `PlayerDeath`；但**没有**属性系统、玩家最大生命、怪物满血设置、掉落/经验、进食、射箭、实体受伤事件。Workstream A 的 `MiningSpeed`/`BlockDrops` 与本插件无关，但 `BlockDropsResult` 的「替换/追加掉落」模式可作为 `EntityDeathResult` 的设计参考。

#### B.4 数据模型与持久化

- 玩家 KV：`QexedPdc["level_stats:hunger_pool"] = Int`（保留原 namespace/key 语义）；`player.enabled=false` 时不写玩家 MAX_HEALTH/ATTACK_DAMAGE（保留部署 jar 行为；需确认是跳过属性还是跳过 `refresh` 全部——饥饿池与弓箭不依赖 `refresh`，建议只跳过属性写入）。
- 实体 KV：`qexed:custom_mob_level`（Int，自定义怪等级恢复）、`qexed:dummy`、`qexed:guard`、`qexed:managed-mob-stats`；受管实体 KV 存 `EntityRecord.kv`。
- `origHp/origAtk`：宿主侧或插件侧按 `entity_type` 缓存原版基础属性（需宿主注册表提供每种实体类型的默认 MAX_HEALTH/ATTACK_DAMAGE/ARMOR；r1 `registry.rs` 目前只有实体类型名/ID，无默认属性表，需新增静态表或由插件内置常见怪默认值——**待核实/缺口**）。
- `mob.custom.profiles`、`loot.tables`、`exp.*` 配置迁为插件配置文件（YAML 键名建议原样保留或提供 YAML→TOML 映射；WASM 插件配置格式见 v4-compat 宿主能力，待核实具体读取接口）。
- 不需要数据库；如后续实体存档，可放结构化存储 SQLite。

#### B.5 客户端通道

- 本插件不直接使用 pyrpc / `qexed:entity_meta`；但改 `MAX_HEALTH`/血量需客户端协议：
  - 玩家：`set_health` 包已有（`codec.rs:397-403`）；**缺 `update_attributes` 包**（Java 客户端最大生命上限、Geyser 读实体属性都需要）；需在 `codec.rs` 新增 779 `ClientboundUpdateAttributesPacket` 构造（entityId VarInt + attributes 数组：attribute id VarInt、value f64、modifiers 数组）。
  - 受管实体：`set_entity_data` 目前只写自定义名/可见性；需支持 LivingEntity `DATA_HEALTH`（index 9，FLOAT）等元数据，以及 `update_attributes`。
- 若走 Geyser，`qexed:entity_meta` 只带等级/名字，血量由 Geyser 读 Java 属性；因此 `update_attributes` + 元数据同步是 rpg1 怪物血条/`[lv.x] 名字 hp/max` 显示正确的前提。

#### B.6 命令/权限接入

- `/levelstats`（别名 `lstats`），权限 `levelstats.admin` 默认 op；`reload` 任意发送者（含控制台），其余仅玩家。
- 同第 1 节 B.6 的命令缺口；控制台 `reload` 可经 `CoreSdk::register_server_command` 注册（但 `play_world` 玩家聊天路径不查该表）。

#### B.7 测试与验收

- 公式纯函数单测（建议直接移植为 Rust `#[test]`）：
  - `max_health(1)=20, max_health(2)=22, max_health(91)=200`；`max_hunger(1)=20, max_hunger(2)=21, max_hunger(21)=40`；`attack_damage(1)=1, attack_damage(2)=1.5, attack_damage(99)=50`；
  - scale 普通怪：基础 20 血、`per-level=0.11,max=12`，`lv=1 → 20`，`lv=90 → 20*min(12,1+0.11*89)=20*10.79=215.8`；`lv=101 → 20*12=240`；攻击基础 2、`0.045/5`，`lv=90 → 2*min(5,1+0.045*89)=2*5=10`；
  - custom `holy_guard`：base 500/14，`lv=90` → `500*min(12,1+0.15*89)=500*12=6000`（rpg1 custom max 12）、`14*min(5,1+0.045*89)=14*5=70`；
  - armor：`base + min(12, 0.11*(lv-1))`；`armor-enabled=false → 0`；
  - 经验：`baseExp=5, lv=90, base=1, per=0.11, max=12 → round(5*10.79)=54`；`lv<=1` 不变；`mult<=1` 不变；
  - 掉落表：band 命中/未命中、`clear-vanilla` true/false、`multiply-by-stack` true/false、概率/数量/拆堆（64 上限）、未知物品跳过。
- 事件链测试（`qexed_play_world` `install_test_handler`）：`FoodLevelChange{food:19}` + 插件返回 `FoodLevelResult{food:20}` + KV `hunger_pool=1` → 断言 PDC 变 0、`set_health` 包 food=20；`EntityDeath{dropped_exp:5}` → `EntityDeathResult{dropped_exp:54}`；`EntityLevelChange` → `SetEntityAttributes`。
- 饥饿池边界：`bonus<=0` 不处理；`food` 目标 >=20 不处理；`pool=0` 不处理；`PlayerItemConsume` 食物 <20 不存池、池满不加。
- 协议：`update_attributes_payload` 金样字节测试（参考 `codec.rs` 现有测试风格）；`set_health_payload_values` 已有测试。
- Docker 命令示例：`cargo test -p qexed_plugin_api -p qexed_play_world -p qexed_v4_compat --locked`；WASM 插件真实加载测试设 `QEXED_V4_WASM_DIR`（`tests/wasm_plugins.rs:11-37`）。

#### B.8 已覆盖/不重复

- 复用 M33 第一批：`PlayerAttack`/`EntityAttackResult` 已处理受管实体扣血与死亡移除——本插件不重做攻击扣血，只在 `EntityDamage`（含箭伤/实体互伤）与 `EntityDeath`（掉落/经验）扩展点接入；`PlayerDeath` 已派发。
- 不涉及 Workstream A（MiningSpeed/BlockDrops）；掉落表是实体掉落而非方块掉落，不要混用 `BlockDropsResult`。

---

## 5. `nameplate`

> 部署提示：rpg1 实际为 `server/rpg1/plugins/Nameplate-1.0.0.jar.disabled`（**未加载**），仅 `plugins/nameplate/config.yml` 存在；源码树 `E:\浅屿闲游\源码\nameplate` 比该 disabled jar 新（jar 无 `hide-vanilla-name` 等）。本节以源码树为准，并标注部署差异。

### A. 原 Java 行为规格

#### A.1 `plugin.yml`

| 键 | 值 | 证据 |
|---|---|---|
| name / description / prefix / version | `nameplate` / `自动改名与头顶UI` / `NP` / `1.0.0` | `nameplate/core/src/main/resources/plugin.yml:1-4` |
| main | `com.qexed.nameplate.NameplatePlugin` | `:6` |
| depend | `[ pyrpc ]` | `:7` |
| softdepend | `[ entity_level, npc, entity_model, mob_stack ]` | `:8` |
| api-version / load | `26.3` / `POSTWORLD` | `:9-10` |
| authors / website | `我跑路了` / `https://qyxy.qexed.com` | `:12-13` |
| commands | `np`：description `头顶UI测试（名字/施法条）`，usage `/np name <名字> [lv] \| cast <技能> <秒> [1/0] \| stop \| remove`，aliases `[ nameplate ]`；**无 permission** | `:15-19` |
| permissions | 无（无节点声明，默认所有玩家可用） | `:1-19` |

#### A.2 配置键与默认值（源码资源与 rpg1 一致）

| 键 | 默认 | 语义 | 代码是否实际使用 | 证据 |
|---|---|---|---|---|
| `auto-players` | `false` | 是否自动接管玩家头顶（周期推送/进服推送） | 是 | `config.yml:2`、`NameplatePlugin.java:48-60,84-90` |
| `auto-name.enabled` | `true` | 自动改名总开关（周期 `tickAll`） | 是 | `config.yml:11`、`NameplatePlugin.java:64-71`、`AutoNameService.java:95,124-125` |
| `auto-name.interval-ticks` | `20` | 自动改名周期（tick，读取时 `Math.max(5,...)`） | 是 | `config.yml:12`、`NameplatePlugin.java:63` |
| `auto-name.include-players` | `false` | 玩家是否参与自动改名 | 是（但玩家分支还需 `Player` 走 `formatEntity`，见 A.6） | `config.yml:13`、`AutoNameService.java:96,185-189` |
| `auto-name.include-mobs` | `true` | 非玩家 LivingEntity 是否自动改名 | 是 | `config.yml:14`、`:97,187-189` |
| `auto-name.include-items` | `true` | 掉落物是否自动改名 | **实际未生效**：`apply()` 对 `Item` 直接 return（注释「掉落物名字由 Geyser 统一显示为物品 x数量」） | `config.yml:15`、`AutoNameService.java:179-182` |
| `auto-name.skip-npcs` | `true` | 跳过 NPC（`NpcAPI.isNpc`） | 是（`npcApi != null` 时） | `config.yml:16`、`:141` |
| `auto-name.format-entity` | `"[Lv.%level%]%name% %hp%/%max%"` | 生物名字格式 | **当前源码未参与写入**（`entityFormat` 仅 reload 读取与 `backend()` 输出；实际格式化由 Geyser 按 `qexed:entity_meta` 组装） | `config.yml:17`、`AutoNameService.java:101,117-121,292-320` |
| `auto-name.format-item` | `"%name% x %amount%"` | 掉落物名字格式 | **死代码**（`formatItem` 仅被 `apply` 的 Item 分支调用，但 Item 分支提前 return） | `config.yml:18`、`:359-365` |
| `auto-name.digit-style` | `normal` | 数字外观（`normal/fullwidth/circled/superscript/zero-as-o`） | **仅 `styleDigits`→`formatItem` 死路径使用**；`NumStyle.apply` 在 `formatEntity` 中未调用 | `config.yml:19-21`、`:340-349,359-365` |
| `auto-name.debug` | `false` | 打印前 20 次写入名字的日志 | 是（`debugLeft` 初始 20，仅日志） | `config.yml:23`、`:59,249-252` |
| `cet.prefix` | `@cet_` | 自定义模型标记前缀 | 是（`cetPrefixOf`/`applyHeadUi`） | `config.yml:37`、`AutoNameService.java:104,200-209` |
| `cet.use-head-ui` | `false` | 模型实体（ArmorStand/非生物）是否改走头顶 UI（`qexed_nameplate`）而不改实体名 | 是 | `config.yml:38`、`:105,157-161,215-241` |
| `cet.ui-show-health` | `true` | `use-head-ui=true` 时头顶 UI 是否带血条 | 是（`setCombat` vs `setNameOnly`） | `config.yml:39`、`:106,237-238` |
| `names` | `{}` | 中文名覆盖表 | 仅当 `EntityModelAPI` 不可用时使用（`modelApi.zhName` 优先且恒非空） | `config.yml:42`、`:108-114,367-387` |
| `refresh-seconds` | `1` | `auto-players=true` 时玩家头顶推送周期（秒，读取 `Math.max(5, ...)`，即下限 5s） | 是（仅 auto-players） | `config.yml:48`、`NameplatePlugin.java:49` |
| `hide-vanilla-name` | `false` | 注释「是否隐藏原版头顶名字（客户端 HidePlayerName，需客户端配合）」 | **源码从未读取**（配置项空置） | `config.yml:51` |
| `player-name-only` | `false` | 玩家头顶是否只显示名字 | 是（auto-players 时 `setNameOnly`） | `config.yml:54`、`NameplatePlugin.java:50-55,85-89` |

- 热加载：**不支持命令式 reload**；`AutoNameService.reload()` 存在但只在构造时调用（`NameplatePlugin` 无 `/np reload`，`NpCommand` 无 reload 子命令）。`auto-players`/`auto-name.enabled`/`interval-ticks`/`refresh-seconds` 等只在 `onEnable` 读一次，运行期改配置不生效。
- 持久化：无（`NameplateService.states`、`AutoNameService.last/uiPushed/lastMeta`、`EncounterBossBars.bars/nativeBars` 全为内存 `ConcurrentHashMap`/`HashMap`）。

#### A.3 命令（`NpCommand`）

- 仅玩家可用：`§c只能由玩家执行`。
- 目标选择 `pickTarget(p)`：`p.getNearbyEntities(16, 8, 16)` 中最近的实体（**不限制** LivingEntity，盒子外无额外距离上限），无则返回玩家自己（`best = p`，`bd = Double.MAX_VALUE`）。
- 子命令（无参数时 `sub="self"` 落入 `default` 帮助）：

| 子命令 | 参数 | 行为/输出 | 证据 |
|---|---|---|---|
| `nameonly` | — | `service.setNameOnly(target)`；`§6[NP] §f仅名字: <target.getName()>` | `NpCommand.java:32-35` |
| `combat` | — | `service.setCombat(target)`；`§6[NP] §f名字+血条: <target.getName()>` | `:36-39` |
| `name` | `<文案...>` | 缺参：`§c用法: /np name <文案...>   例: /np name [Lv.12]骷髅王`；`args[1..]` 空格拼接 → `setName`；`§6[NP] §f已设置名字: <文案>` | `:40-52` |
| `cast` | `<技能名> <秒> [打断:1/0]` | 缺参（args<3）：`§c用法: /np cast <技能名> <秒> [打断:1/0]`；`ms=(long)(parseDouble(args[2],3.0)*1000)`；`interruptible = args.length>3 ? !args[3].equals("0") : true`；`startCast(target,args[1],ms,interruptible)`；`§6[NP] §f开始施法: <技能> <秒>s 可打断=<bool>` | `:53-63` |
| `stop` | — | `interruptCast(target)`（= `endCast`）；`§6[NP] §f已打断/结束施法` | `:64-67` |
| `remove` | — | `service.remove(target)`；`§6[NP] §f已移除头顶 UI` | `:68-71` |
| `hp` | — | 若 `target instanceof LivingEntity`：`setHealth(le, le.getHealth(), 100)`（max 写死 100）；`§6[NP] §f血量已刷新` | `:72-77` |
| 其它/无参 | — | `§6[NP] §f/np nameonly（仅名字）\| combat（名字+血条）\| name <文案> \| cast <技能> <秒> [1/0] \| stop \| remove` | `:78-79` |

- 无 Tab 补全；无权限校验（命令入口无 permission 节点）。

#### A.4 事件监听器与定时任务

| 事件/任务 | priority / ignoreCancelled | 处理 | 证据 |
|---|---|---|---|
| `PlayerJoinEvent` | 默认 / false | 仅 `auto-players=true`：延迟 20 tick，`player-name-only ? setNameOnly(p) : pushSet(p)` | `NameplatePlugin.java:82-91` |
| `PlayerQuitEvent` | 默认 / false | `bossBars.remove(player)`；`service.remove(player)`（会广播 `remove` 给附近玩家） | `:93-97` |
| `PlayerTrackEntityEvent`（Paper） | `MONITOR` / `ignoreCancelled=true` | `service.sendActiveCast(event.getEntity(), event.getPlayer())`（新追踪者补发当前施法条） | `:99-102` |
| `EntityDeathEvent` | 默认 / false | `service.remove(entity)`（清状态+取消施法任务+广播 remove） | `:104-107` |
| BossBar tick | `runTaskTimer(plugin, bossBars::tick, 1L, 10L)` | 每 10 tick 遍历在线玩家更新遭遇 Boss 血条 | `:40`、`EncounterBossBars.java:43-86` |
| 玩家头顶周期 | `auto-players=true`：`runAtFixedRate(period, period)`，`period = max(5, refresh-seconds)*20` tick | 对所有在线玩家 `player-name-only ? setNameOnly(p) : pushSet(p)` | `:48-60` |
| 自动改名周期 | `auto-name.enabled=true`：`runAtFixedRate(npPeriod, npPeriod)`，`npPeriod = max(5, interval-ticks)` tick | `autoName.tickAll()`（异常吞掉） | `:62-71` |

#### A.5 `NameplateService` 状态与推送（`qexed_nameplate`）

- `State{String name; boolean nameOnly; Double hp, max; Map<String,Object> cast; ScheduledTask castEnd;}`，按实体 UUID 存 `ConcurrentHashMap`。
- 操作：
  - `setNameOnly(e)`：`nameOnly=true`；`pushSet(e)`。
  - `setCombat(e)`：`nameOnly=false`；`hp=null; max=null`；`pushSet(e)`。
  - `setName(e,name)`：空/null → `null`；否则原文；`pushSet(e)`。
  - `setHealth(e,hp,max)`：`nameOnly=false`；`hp/max=...`；`pushSet(e)`（注意：原版未校验 hp/max 合法性，`-1` 注释称自动但服务端只是原样发送）。
  - `startCast(e, skill, durationMs, interruptible)`：
    - `total = max(200, durationMs)`；
    - `cast = castPayload(e, skill, total, interruptible)`；
    - 同步块：`cancelCast(s)`（取消旧任务、清旧 cast）；`s.nameOnly=false`；`s.cast=cast`；
    - 用 `Bukkit.getAsyncScheduler().runDelayed(plugin, ..., total, MILLISECONDS)` 计时，到点回实体线程（`e.getScheduler().run`）：若 `s.cast == cast` 则 `finishCast(e,s)`（`cancelCast` + 广播 `cast_end`）；实体已卸载则 `cancelCast`；
    - `broadcastCast(e, cast)`：发给 `e.getTrackedBy()` 的所有玩家；若 `e` 是玩家且不在 trackedBy 中，补发给本人。
  - `endCast(e)` / `interruptCast(e)`：若 `s.cast != null` → `finishCast`（取消任务 + 广播 `cast_end`）。
  - `finishCast(e,s)`：`cancelCast(s)`；`broadcastCast(e, {"event":"qexed_nameplate","action":"cast_end","eid":uuid})`。
  - `sendActiveCast(e, viewer)`：若 `s.cast != null` → 只发给该 viewer 的当前 cast 载荷。
  - `remove(e)`：移除状态、取消施法任务；广播 `{"event":"qexed_nameplate","action":"remove","eid":uuid}`。
  - `refresh(e)` → `pushSet(e)`。
- `pushSet(e)` 载荷：

| 字段 | 类型 | 何时出现 | 说明 |
|---|---|---|---|
| `event` | string | 总是 | `"qexed_nameplate"` |
| `action` | string | 总是 | `"set"` |
| `eid` | string | 总是 | 实体 UUID 字符串（`toString()`） |
| `mode` | string | 总是 | `nameOnly ? "name" : "combat"` |
| `name` | string | `state.name != null` 时 | 覆盖显示文案（可含 `[Lv.x]`）；null 时不发，客户端用实体自身名字 |
| `hp` | number(double) | `!nameOnly && hp != null && max != null` 时 | 手动血量 |
| `max` | number(double) | 同上 | 手动最大血量（都不发则客户端读实体属性） |

- `cast` 载荷：`event="qexed_nameplate"`、`action="cast"`、`skill`（string）、`eid`（string）、`duration_ms`（long）、`interruptible`（bool）。
- `cast_end` 载荷：`event`、`action="cast_end"`、`eid`。
- `remove` 载荷：`event`、`action="remove"`、`eid`。
- 下发对象：
  - `set`/`remove`：`broadcast(data)` → 按 `eid` 在**所有世界**扫描实体（`find`）；找不到直接 return；对同世界且 `distanceSquared <= 48*48` 的在线玩家逐个 `send`（附近 48 格）。
  - `cast`/`cast_end`：`broadcastCast` → `e.getTrackedBy()`（正在追踪该实体的玩家）+ 若实体是玩家则本人。
  - 单发 `send(viewer,payload)`：`PyrpcProvider.get().send(viewer, NameplateCodec.INSTANCE, payload)`；异常吞掉。
- Codec：`NameplateCodec extends EventCodec<Map<String,Object>>`，`super("qexed","uiClient","qexed_nameplate")`（`NameplateCodec.java:9-26`）；线格式同 0.2。
- 去重/节流：`set`/`remove` 无去重；`cast_end` 在 `endCast` 与定时结束时只会走一次（`s.cast == cast` 检查）；`auto-players` 周期每 5s 重复推送 `set`；`auto-name` 周期 1s 写名字但 `lastMeta` 去重 `qexed:entity_meta`（见 A.6）。

#### A.6 `AutoNameService`（自动改名）

- 构造：`reload()`；`registerOutgoingPluginChannel(plugin, "qexed:entity_meta")`；通过 `ServicesManager.load` 分别解析可选服务 `EntityLevelAPI`、`NpcAPI`、`EntityModelAPI`、`MobStackAPI`（各自 `try/catch LinkageError`，缺一个不影响其它）。
- `reload()` 读取 A.2 全部 `auto-name.*`/`cet.*`/`names`；`names` 先 `DEFAULT_NAMES`（**约 81 条**：60 个生物/实体 + 21 个常用物品；`AutoNameService.java:398-483`，注意用 `evocation_illager` 而非 `evoker`，含 `villager_v2`），再叠加 `names` 配置（键小写）。
- `tickAll()`：`enabled` 为假直接返回；遍历所有世界所有实体 `apply(e)`；异常仅首次 `warnOnce("处理实体失败 ...")`。
- `apply(e)` 逐分支：
  1. `skipNpcs && npcApi != null && npcApi.isNpc(e)` → return；
  2. `stackApi != null && stackApi.isStacked(e)` → return（名字/血量由 mob_stack 维护）；
  3. `cet = cetPrefixOf(e)`：`customName` 去开头连续 `§` 对；以 `cet.prefix` 开头则在 `prefix.length()` 后找 `@`，找到返回含结尾 `@` 的前缀（如 `@cet_zombie@`），否则 `""`；
  4. 若 `cet` 非空：`realMob = !(e instanceof ArmorStand) && e instanceof LivingEntity`；`!realMob` → 若 `cet.use-head-ui` 则 `applyHeadUi(e, cet)`，然后 return（**绝不改模型前缀**）；
  5. 若 `e instanceof ArmorStand`：自愈——`ChatColor.stripColor(customName)` 以 `"[Lv."` 开头且含 `"/"` 时清空 customName、`setCustomNameVisible(false)`、打日志；然后 return；
  6. 若 `e instanceof Item`：直接 return（不改名；`format-item`/`include-items` 失效）；
  7. 非 `LivingEntity` return；`Player` 且 `!includePlayers` return；非玩家且 `!includeMobs` return；
  8. `text = formatEntity(le)`；`write(e, uuid, text, cet)`。
- `formatEntity(le)`：
  - `level = levelApi != null ? levelApi.getLevel(le) : 1`；
  - `hp = le.getHealth()`；`max = MAX_HEALTH 属性 value`（异常时 0，`attr==null` 用 hp）；
  - `name = baseNameOf(le)`：
    - 优先 PDC `qexed:display` STRING 非空；
    - 否则 `customName` 去颜色，取最后一个 `@` 之后文本，trim；空/以 `"[Lv."` 开头/含 `"/"` → null；
    - 仍 null → `zhName(le)`（`modelApi.zhName(type)` 优先，否则本地 `names` 表→去 `minecraft:` 前缀→`_` 换空格）；
  - 假人血量展示：PDC `qexed:hp-max` STRING 可解析 long → `displayMax`；`displayHp = round(le.getHealth() / max(1.0, le.getMaxHealth()) * displayMax)`；
  - `outHp = displayMax>0 ? displayHp : ceil(hp)`；`outMax = displayMax>0 ? displayMax : ceil(max)`；
  - `sendEntityMeta(le, level, outHp, outMax, name)`；**返回 `name`（基础名，不含格式）**。
- `sendEntityMeta(le, level, hp, max, name)`：
  - 签名 `sig = level + "|" + hp + "|" + max + "|" + name`，与 `lastMeta[uuid]` 相同则不重发；
  - 载荷 `uuid + "|" + level + "|" + hp + "|" + max + "|" + name + "|false"`（UTF-8，6 段；Geyser 忽略 hp/max，取 level/name/hide）；
  - 向**所有在线玩家**逐个 `sendPluginMessage(plugin, "qexed:entity_meta", data)`。
- `write(e, key, text, cet)`：
  - `text` 空直接 return；`auto-name.debug` 且 `debugLeft>0` 时打日志 `[nameplate] <type> 写入名字: <text>`；
  - 若 `modelApi != null`：`modelApi.setDisplay(e, text)`（保留 `@cet_短名@` 前缀；可见性由 entity_model 规则设 true）→ `last[uuid]=composeName(e)` → return；
  - 否则 `finalText = cet 为空 ? text : cet+text`；与 `last[uuid]` 相同 return；`e.customName(legacy(finalText))`（`legacyAmpersand`）；`e.setCustomNameVisible(true)`。
- `applyHeadUi(e, cet)`（仅 `cet` 非空且非真生物时）：
  - 非 LivingEntity 直接 return；`text = formatEntity(le)`；
  - 与 `uiPushed[uuid]` 相同则 return（去重）；否则更新；
  - `modelApi != null`：`setDisplay(e,"")`、`setDisplayVisible(e,false)`；否则 `e.customName(legacy(cet))`、`setCustomNameVisible(false)`；
  - `svc.setName(e, text)`；`cet.ui-show-health ? svc.setCombat(e) : svc.setNameOnly(e)`（`setCombat` 清 hp/max，客户端读实体属性）。
- `forget(e)`：移除 `last`、`uiPushed`（当前源码未见调用方）。
- 实际效果（与 Geyser 配合）：
  - 普通生物：customName 被写为 `僵尸`（或 PDC `qexed:display`/原名文本），同时 `qexed:entity_meta` 发 `uuid|level|hp|max|name|false` → Geyser 组装 `[lv.<level>] <name> <hp>/<max>`；
  - `@cet_<短名>@` 真生物：`modelApi.setDisplay(e, text)` → customName 变为 `@cet_<短名>@<基础名>`，Geyser 识别 `@cet_` 并切模型 + 组装等级/血量；
  - ArmorStand NPC（`@cet_...@`）：不改名；若 `use-head-ui=true` 走 `qexed_nameplate`，否则跳过；自愈清理误写的 `[Lv.x].../...`；
  - 掉落物：不改名（Geyser 显示 `物品 x数量`）。
- 与 `qexed:entity_meta` 的格式关系：源码 `format-entity`/`digit-style` 不参与，实际显示格式由 Geyser 固定为 `[lv.<level>] <name> <hp>/<max>`（等级小写 `lv`，无空格分隔）；若需要 `[Lv.5]僵尸 325/325` 这种大小写/格式，需要改 Geyser 或恢复服务端格式化路径（见 B.4 待定项）。

#### A.7 `EncounterBossBars`（遭遇 Boss 血条，每 10 tick）

- 常量：`RANGE = 48`；PDC `qexed:guard`、`qexed:wraith`、`qexed:wraith-fsm`、`qexed:display`、`qexeddungeon:dungeon_owner`；scoreboard tags `qexed_boss`、`qexed_contract_boss`。
- `tick()`：对每个在线玩家 `viewer`：
  - 遍历 `viewer.getNearbyEntities(48,48,48)` 中 `LivingEntity` 且非玩家、未死、有效、距离平方 `<= 48*48` 且 `viewer.canSee(mob)`；
  - `owner = PDC qexeddungeon:dungeon_owner`（STRING）：非空且不等于 `viewer.uuid.toString()` → 跳过（副本归属过滤）；
  - `style = identify(mob, owner != null)`；null 跳过；
  - 若 `mob instanceof Boss` 且 `getBossBar()!=null`（原生 Boss 如凋灵/末影龙/监守者）：首次记录 `NativeBar{bar,title,color,style}` 到 `nativeBars[mobUuid]`，调用 `update(nativeBar, mob, style, nativeBar=true)`（只改 title/color/style，**不改 progress、不加玩家**）；
  - 否则作为候选，取距离最近者 `nearest`/`nearestStyle`；
  - 若 `nearest==null`：`remove(viewer)`（移除该玩家自定义 bar）；否则 `bars.computeIfAbsent(viewerUuid, -> createBossBar("", RED, SEGMENTED_10))`，`update(bar, nearest, style, false)`，`bar.addPlayer(viewer)`；
  - 遍历结束：`nativeBars` 中本 tick 不再活跃的条目 `restore()`（恢复原 title/color/style）并移除。
- `identify(mob, owned)`：
  - `wraith = PDC qexed:wraith`（STRING）：非空 → `wraithStyle(wraith, PDC qexed:wraith-fsm)`，非 null 即返回；
  - `guard == "guard"` → `Style("附魔下界合金守卫", YELLOW)`；
  - 否则要求 `scoreboardTags` 含 `qexed_boss` 或 `qexed_contract_boss`，或 `owned && (mob instanceof Warden || mob instanceof Wither)`；命中 → `Style(PDC qexed:display 非空 ? display : mob.getName(), RED)`；否则 null。
- `wraithStyle(kind, state)`（static，测试覆盖）：
  - `kind` 非 `"boss_p1"`/`"boss_p2"` → null；
  - `second = "boss_p2".equals(kind) || (state != null && (state.startsWith("ARRIVAL:") || state.startsWith("P2_")))`；
  - `second` → `Style("灵魂收割者 · 第二阶段", PURPLE)`；否则 `Style("灵魂收割者 · 第一阶段", BLUE)`。
- `update(bar, health, maximum, style, nativeBar)`：
  - `title = style.name + "  " + (long)Math.ceil(health) + "/" + Math.round(maximum)`（双空格分隔；血量向上取整、上限四舍五入）；
  - 仅变化时 `setTitle/setColor/setStyle(SEGMENTED_10)`；非 native 时 `setProgress(Math.clamp(health/maximum, 0.0, 1.0))`；native 不改 progress。
- `remove(viewer)`：`bars.remove(viewerUuid)` 并 `bar.removeAll()`；`close()`：移除全部自定义 bar + 恢复全部 native bar（`onDisable` 调用）。
- 回归测试 `tests/EncounterBossBarsRegression.java`：`wraithStyle("boss_p1","P1_TRANSITION:120")`→BLUE；`wraithStyle("boss_p1","ARRIVAL:184")`、`wraithStyle("boss_p1","P2_SUMMON:300")`、`wraithStyle("boss_p2",null)`→PURPLE 且后两者相等；`zombie/dummy/creeper/null` 的 `wraithStyle(...,"P2_IDLE:4")`→null；`update(bar,375,750,phaseOne,false)` → title `"灵魂收割者 · 第一阶段  375/750"`、progress 0.5、style SEGMENTED_10；`update(bar,50,50,arrival,false)` → `"灵魂收割者 · 第二阶段  50/50"`、progress 1.0；native bar `update(nativeBar,270,300,Style("凋零",RED),true)` → title `"凋零  270/300"` 且从不 `setProgress`/`addPlayer`。

#### A.8 公开 API 与交互

```java
public interface NameplateAPI {
    static NameplateAPI get();
    void setName(Entity entity, String name);                 // null 恢复实体自身名字
    void setNameOnly(Entity entity);                          // 只显示名字（隐藏血条/施法条）
    void setCombat(Entity entity);                            // 名字+血条（清手动 hp/max）
    void setHealth(Entity entity, double hp, double max);     // 手动血量；不调用则客户端读实体属性
    void startCast(Entity entity, String skill, long durationMs, boolean interruptible);
    void interruptCast(Entity entity);                        // 等价 endCast
    void endCast(Entity entity);
    void remove(Entity entity);
    void refresh(Entity entity);
}
```

- 服务注册：`ServicesManager.register(NameplateAPI.class, this, this, ServicePriority.Normal)`。
- 下游消费者（源码 grep）：`npc`（`NpcPlugin`：NPC 名字/仅名字/血量）、`daoshi`（`DaoshiAdapters`：施法条/名字）、`wraith`（`WraithAdapters`：Boss 施法条/阶段显示）。
- 联动：`entity_level`（AutoName 等级）、`entity_model`（模型实体改名/中文名/可见性）、`npc`（`NpcAPI.isNpc` 跳过自动改名）、`mob_stack`（`isStacked` 跳过）、`pyrpc`（`qexed_nameplate` 推送）、Geyser（`qexed:entity_meta` + `@cet_`）。

### B. qexed 移植映射

#### B.1 建议实现形态与依赖顺序

- **建议：v4-compat WASM 插件**（状态机 + 施法计时 + 自动改名 + BossBar tick + 命令），依赖宿主：pyrpc 出站、`PlayerTrackEntity`/`PlayerJoin`/`PlayerLeave`/`EntityDeath`、实体展示与等级/血量属性、实体 KV/标签、按玩家 BossBar、周期 tick。
- 因为 rpg1 实际未启用（jar `.disabled`），优先级低于前 4 个；建议排 **第 5 位**（`entity_level`/`entity_model` 落地后再做，因 AutoName 依赖二者）。
- 若 `qexed_nameplate` 客户端 UI 短期不接入（仅 Java 779 客户端），可先实现 `auto-name` 服务端改名分支（恢复 `format-entity`/`digit-style` 真正生效），把 `qexed_nameplate` 施法条/血条留到 pyrpc 通道打通后。

#### B.2 需要订阅的宿主事件

| 需求 | 现有可用 | 需新增（建议结构） |
|---|---|---|
| 玩家进/退 | ✅ `PlayerJoin`/`PlayerLeave` | — |
| 实体死亡/移除 | 无 | `EntityDeath`/`EntityDespawn`（见第 1 节） |
| 新追踪者补发施法条（`PlayerTrackEntityEvent`） | 无 | `ExternalEvent::PlayerTrackEntity { player: ExternalPlayer, entity: ExternalEntity }`；宿主在玩家进入实体追踪范围/实体生成时派发（r1 当前无追踪范围概念，可按 48 格近似或在 `EntitySpawn`/玩家移动时计算） |
| 自动改名周期（默认 20t）、玩家头顶（≥5s）、BossBar（10t） | ✅ `PlayerTick { tick, player }` 每 tick 每玩家 | 建议 `ExternalEvent::ServerTick { tick: u64 }`（每 tick 一次，所有插件共享）；否则按 `tick % N` 在 `PlayerTick` 中处理 |
| 读实体血量/上限/等级/名字/PDC | 事件快照 `ExternalEntity` 可带（见第 1 节 `level/health/max_health/display_name/model_id/kv`） | `ExternalEntity` 需补 `tags: Vec<String>`（scoreboard tags 等价）、`pdc`（`kv`）；读 `le.getTrackedBy()`/附近玩家由宿主动作 `Nearby`/`EntityViewers` 解决 |

#### B.3 需要调用的宿主动作/查询

| 需求 | 现有可用 | 需新增（建议变体名 + 字段） |
|---|---|---|
| 发 `qexed_nameplate`（单发/48 格广播/trackedBy+本人） | 无 | `ExternalAction::SendPluginMessage { target: MessageTarget, channel: "floodgate:netease", data }`；`MessageTarget` 需支持 `Self`、`Player{uuid}`、`Nearby{dimension,x,y,z,radius}`、`EntityViewers{entity_uuid}`、`All`；或 `SendPyrpcEvent { target, mod:"qexed", system:"uiClient", event:"qexed_nameplate", payload }` |
| 自动改名写实体名/可见性 | 无 | `SetEntityDisplay { entity_uuid, name: Option<String>, visible: Option<bool> }`（见第 2 节）；注意 r1 原生 Java 客户端不解析 `@cet_`（除非经 Geyser），需按 A.6 的 `@cet_` 拼接规则或直接写格式化文本 |
| 实体 PDC 读写（`qexed:display`、`qexed:hp-max`、`qexed:guard`、`qexed:wraith`、`qexed:wraith-fsm`、`qexeddungeon:dungeon_owner`） | 无 | `EntityKvSet/Remove`；读值随 `ExternalEntity.kv` 下发 |
| 实体 scoreboard tags（`qexed_boss`、`qexed_contract_boss`） | 无 | `ExternalEntity.tags: Vec<String>` + `ExternalAction::SetEntityTags { entity_uuid, tags }`（或 KV `qexed:tags`） |
| BossBar 按 viewer 增删改 | 有 `BossBar{id,title,progress,color,overlay}` / `RemoveBossBar{id}`，但只作用于当前触发玩家（`world.rs:3185-3204`） | 扩展 `BossBar { viewer_uuid: Option<String>, id, title, progress, color, overlay }` 与 `RemoveBossBar { viewer_uuid: Option<String>, id }`（`viewer_uuid=None` 保持现行为）；宿主按 `viewer_uuid` 只发给对应玩家并维护 per-viewer 句柄；`color` 支持 `yellow/blue/purple/red`（`boss_bar_color_id` 已支持，`codec.rs:1034-1043`），`overlay` 映射 `SEGMENTED_10`（`boss_bar_overlay_id` 已有） |
| 附近玩家/实体查询（48 格、canSee、owner 过滤、最近 Boss） | 无 | 事件快照带 `nearby_players`/`nearby_entities`（参考 `EntityAiTickQuery` 的 `nearby_players` 字段，`payload.rs:919-948`），或 `EntityQuery` 响应式查询；宿主在 `ServerTick` 派发时对每个插件附带上限（如 64 格）实体列表成本高，建议提供按需 `QueryNearby { request_id, center, radius, dimension }` → `QueryNearbyResult` |
| `/np` 命令目标选择（16×8×16 最近实体） | ✅ `Command` | 同第 1 节：`Command` 事件附带 `nearby_entities`（半径 16/8/16）或 `EntityQuery` |
| 血量/上限读取 | 事件快照 `ExternalEntity.health/max_health`（需宿主补 max_health） | 见第 4 节属性扩展 |
| 施法计时（`duration_ms` 最小 200ms） | 插件侧基于 tick 计数即可（20 tick/s） | 若需毫秒精度可加宿主定时器；原版用 async 毫秒计时，tick 计时误差 ≤50ms 可接受 |

> 已覆盖提示：M33 第一批的 `BossBar`/`RemoveBossBar` 动作与 `PACKET_BOSS_EVENT` 编码已有（`codec.rs:1059-1084`），但只发给当前事件玩家，需扩展 `viewer_uuid` 才能做 EncounterBossBars；`PlayerAttack`/`EntityAttackResult` 与施法条无直接关系，但攻击/受击时更新血条需要 `EntityDamage` 事件（见第 4 节）。Workstream A 无关。

#### B.4 数据模型与持久化

- 插件内存：`nameplate_states: HashMap<uuid, State{name: Option<String>, name_only: bool, hp: Option<f64>, max: Option<f64>, cast: Option<Cast{skill,duration_ms,interruptible,deadline_tick}>}>`；`ui_pushed`/`last`/`last_meta` 去重表；`boss_bars`/`native_bars` 映射；`debug_left` 计数。不落盘（与原版一致）。
- 实体 KV 键：`qexed:display`（基础名，字符串）、`qexed:hp-max`（假人展示上限，字符串数字）、`qexed:guard`（`"guard"`）、`qexed:wraith`（`"boss_p1"`/`"boss_p2"`）、`qexed:wraith-fsm`（状态字符串，前缀 `ARRIVAL:`/`P2_` 判二阶段）、`qexeddungeon:dungeon_owner`（玩家 UUID 字符串）、`qexed_boss`/`qexed_contract_boss`（标签）。
- 关于 `format-entity`/`digit-style` 的待定项：源码当前把格式化委托给 Geyser（`[lv.<level>] <name> <hp>/<max>`，且 `lv` 小写）；rpg1 配置的 `format-entity: "[Lv.%level%]%name% %hp%/%max%"` 与 `digit-style: normal` 实际不生效。qexed 移植建议：
  - 方案 A（推荐，面向纯 Java/原生客户端）：在插件中真正实现 `format-entity`/`format-item`/`digit-style`（`%level%/%name%/%hp%/%max%/%amount%` 替换，`hp=ceil(health)`、`max=ceil(max_health)`，假人用 `qexed:hp-max` 比例换算；`NumStyle` 5 种变换），写实体自定义名；`qexed:entity_meta` 仅作为 Geyser 兼容补充（发 4 段 `uuid|level|name|hide`）。
  - 方案 B（Geyser 代理路径）：继续只发 `qexed:entity_meta`，名字由 Geyser 组装；此时 `format-entity`/`digit-style` 保持无效，需在规格中注明与配置注释不一致。
  - 两方案都需保留：`@cet_` 真生物写 `@cet_<短名>@<文本>`（前缀保留）、ArmorStand NPC 不改名（`use-head-ui` 才走 UI）、`@cet_` 前缀检测、`skip-npcs`、`isStacked` 跳过、`qexed:display` 优先、自愈误写 `[Lv.` 且含 `/` 的盔甲架。
- `EncounterBossBars` 的原生 BossBar 恢复逻辑（保存原 title/color/style，不再活跃时 restore）需在移植中保留；r1 无原生 BossBar 实体（凋灵/末影龙/监守者）前，该分支可先按普通 `qexed_boss` 标签怪处理或标注待自然 Boss 实体。

#### B.5 客户端通道

- `qexed_nameplate`（pyrpc，`floodgate:netease`，gzip+MessagePack，见 0.2/A.5）：`set`/`remove`/`cast`/`cast_end` 四类载荷；`set` 48 格同世界广播，`cast`/`cast_end` trackedBy+本人。
- `qexed:entity_meta`（纯文本 6 段，Geyser）：`uuid|level|hp|max|name|false`；`lastMeta` 去重签名 `level|hp|max|name`；向所有在线玩家发。建议移植时改为 4 段 `uuid|level|name|false`（与 Geyser 新协议一致；6 段也可被兼容但 hp/max 被忽略）。
- 编码位置同第 3 节 B.5（v4-compat 原生桥/共享 crate 统一做 MessagePack+gzip）。

#### B.6 命令/权限接入

- `/np`（别名 `nameplate`），无权限节点（默认所有玩家）；子命令 `nameonly|combat|name|cast|stop|remove|hp`；目标为玩家附近 16×8×16 最近实体，否则自己。
- 同第 1 节 B.6 的命令缺口（别名、权限、附近实体、无 Tab 补全）；`/np` 在 rpg1 属于测试/管理命令，正式移植建议补 `nameplate.admin` 默认 op（原版无，需在规格中标注差异）。

#### B.7 测试与验收

- 施法阶段纯函数（直接移植 `EncounterBossBarsRegression.java` 的断言为 Rust 测试）：
  - `wraith_style("boss_p1","P1_TRANSITION:120") == Some(("灵魂收割者 · 第一阶段", Blue))`；
  - `("boss_p1","ARRIVAL:184")`、`("boss_p1","P2_SUMMON:300")`、`("boss_p2",None)` 均为 `("灵魂收割者 · 第二阶段", Purple)`；
  - `zombie/dummy/creeper/None` + `"P2_IDLE:4"` 均 `None`；
  - `update(bar,375,750,phase1,false)` → title `"灵魂收割者 · 第一阶段  375/750"`、progress 0.5、style `SEGMENTED_10`；`update(bar,50,50,arrival,false)` → `"灵魂收割者 · 第二阶段  50/50"`、progress 1.0；native `update(native,270,300,Style("凋零",Red),true)` → `"凋零  270/300"` 且不改进度/不加观众。
- `qexed_nameplate` 载荷金样测试：`set`（combat+name+hp/max；name-only；name=null 不出现 `name` 键）、`cast`（duration_ms 最小 200、interruptible 默认 true）、`cast_end`、`remove`；字段类型（eid 字符串、hp/max 浮点、duration_ms 整数、interruptible 布尔）。
- 自动改名测试：
  - `baseNameOf`：PDC `qexed:display` 优先；`@cet_zombie@[Lv.5]僵尸 5/20` → null（含 `/` 且 `[Lv.` 开头）；`@cet_zombie@` → null→中文名；`@cet_zombie@骷髅王` → `骷髅王`；
  - `zhName`：`zombie→僵尸`、`villager_v2` 回退（EntityNames）/本地表 `villager_v2→村民`、未收录 `foo_bar→foo bar`；
  - `cetPrefixOf`：`§a@cet_zombie@名字` → `@cet_zombie@`；无尾 `@` → `""`；
  - 假人 `qexed:hp-max=99999`、health=10/max=20 → outHp=49999/outMax=99999（`round(10/20*99999)`）；注意 `formatEntity` 用 `le.getMaxHealth()`（受 1024 截断时显示值仍按配置）。
- 宿主测试：`BossBar` 扩展 `viewer_uuid` 后只给目标玩家发 `PACKET_BOSS_EVENT`；`SendPluginMessage{Nearby{radius:48}}` 只给同世界 48 格内玩家；`ServerTick` 10t 触发 bossbar 更新。
- Docker 命令示例：`cargo test -p qexed_plugin_api -p qexed_play_world -p qexed_v4_compat --locked`。

#### B.8 已覆盖/不重复

- 复用 M33 第一批：`BossBar`/`RemoveBossBar` 动作与编码已有（需加 `viewer_uuid` 扩展，不重写）；`EntityUpsert`/`SetEntityDisplay`（见第 2 节）可复用；`PlayerAttack`/`EntityAttackResult` 与施法条无直接重叠。
- 不涉及 Workstream A。

---

## 6. 宿主能力缺口汇总（按优先级）与移植路线

### 6.1 缺口清单（跨 5 个插件）

| 优先级 | 缺口 | 影响插件 | 现状证据 | 建议 |
|---|---|---|---|---|
| P0 | 实体/玩家命名空间 KV（PDC 等价） | entity_level、level_stats、nameplate | `player.rs:797-948` 无 PDC；`EntityRecord` 无 KV；`ExternalEvent/Action` 无 KV | `ExternalEntity.kv`/`ExternalPlayer.pdc` + `EntityKvSet/Remove`、`PlayerKvSet/Remove`；玩家 NBT 加 `QexedPdc` 复合标签；实体 KV 存 `EntityRecord` |
| P0 | 实体属性与血量上限（max_health/attack_damage/armor） | level_stats、nameplate、entity_level | `EntityRecord.health` 仅 f32 默认 20；`SurvivalState` 用 `MAX_HEALTH=20` 常量；无 `update_attributes` 包；无 `set_entity_data` 血量 | `SetEntityAttributes`/`SetPlayerAttributes`；`codec::update_attributes_payload`；`entity_custom_name_payload` 扩展 visible + 血量 index；`SurvivalState.max_health` 字段并替换常量用法 |
| P0 | 通用双向 `custom_payload`（`floodgate:netease`） | hudinfo、nameplate（以及后续 ~90 个 `qexed_*` 事件） | `SERVERBOUND_CUSTOM_PAYLOAD=22` 与 `parse_custom_payload` 已有但 `handle_inbound_for` 未处理（`world.rs:1155-1193`）；出站只有 `bungeecord:main` | `ExternalEvent::PluginMessage{player,channel,data}` + `ExternalAction::SendPluginMessage{target,channel,data}`（`MessageTarget` 支持 Self/Player/All/Nearby/EntityViewers）；入站 `handle_inbound_for` 增加 id 22 分支 |
| P0 | MessagePack+gzip 编解码服务 | hudinfo、nameplate | 出站 gzip、入站 zlib/raw 不对称（0.2）；workspace 无 `rmp-serde`；`qexed_play_world` 有 `flate2` | 新增共享 crate `qexed_pyrpc`（或放 v4-compat 原生桥）：`encode_s2c(mod,system,event,payload)->Vec<u8>`、`decode_c2s(bytes)->…`，兼容 gzip/zlib/raw；WASM 插件用 `SendPyrpcEvent`/`PyrpcInbound` 简化接口 |
| P0 | 实体生命周期与伤害事件 | entity_level、entity_model、level_stats、nameplate | 仅 `PlayerJoin/Leave/Death`、`PlayerAttack`（受管实体）、`BlockBreak/Place`；无 `EntitySpawn/Death/Despawn/Damage/LevelChange` | `EntitySpawn`（受管实体 upsert 成功/自然刷怪）、`EntityDeath{entity,killer,drops,dropped_exp}` + `EntityDeathResult`、`EntityDespawn`、`EntityDamage` + `EntityDamageResult`、`EntityLevelChange` |
| P1 | 玩家生命周期/传送/重生/切维度事件 | hudinfo、nameplate | 无 `PlayerRespawn`/`PlayerTeleport`/`PlayerChangedDimension`；`PlayerJoin` 在 `spawn_frames_with` 内派发（`world.rs:870-875`） | 在 `respawn_for`、`teleport_for`、`switch_dimension_for/at_for` 派发；`PlayerChangedDimension` 单列或 `PlayerTeleport.dimension_changed` |
| P1 | 实体展示（运行时改名/可见性） | entity_model、nameplate | `EntityUpsert.display_name` 仅创建时写；`entity_custom_name_payload` visible 恒 true（`codec.rs:931-942`） | `SetEntityDisplay{entity_uuid,name,visible}` + `codec::entity_custom_name_payload(entity_id, Option<&str>, bool)` |
| P1 | 按 viewer 的 BossBar | nameplate | `BossBar` 动作只作用于事件玩家（`world.rs:3185-3204`）；编码/颜色/overlay 已有 | `BossBar/RemoveBossBar` 增加 `viewer_uuid: Option<String>` |
| P1 | 食物/进食事件与动作 | level_stats | `SurvivalState.tick` 内部扣食物无事件；无进食流程；无 `FoodLevelResult` | `FoodLevelChange` + `FoodLevelResult{player_uuid,cancel,food,saturation}`；实现使用食物回饥饿并派发 `PlayerItemConsume` |
| P1 | 周期 tick / 延迟调度 | hudinfo、level_stats、nameplate | 仅 `PlayerTick`（每玩家每 tick 跨进程，`world.rs:1285-1290`）；无 `ServerTick`、无 `after_ticks` | `ExternalEvent::ServerTick{tick}`（每 tick 一次）+ 插件侧延迟队列（tick 计数）；避免每玩家每 tick 多次 `call_remote` |
| P1 | 命令元数据（别名/权限/usage/附近实体） | 全部 5 个 | `PluginCommandDefinition{name,description_key}` 无别名/权限/usage；`PluginCommandQuery` 无 op/权限；`Command` 事件无附近实体；无 Tab 补全 | 扩展 `PluginCommandDefinition`/`PluginCommandQuery`；`Command` 事件附 `nearby_entities` 或 `EntityQuery`；权限字段（op/节点）由宿主判定；控制台命令走 `CoreSdk::register_server_command`（但 play 聊天未接入，见 `world.rs:3471-3483`） |
| P2 | 死亡掉落物/经验结算 | level_stats | 受管实体死亡仅移除（`world.rs:3364-3379`）；无掉落物实体/经验拾取流程 | `EntityDeathResult{entity_id,clear_vanilla,drops,dropped_exp}`；宿主生成掉落物实体/给击杀者加经验（可复用 `ExternalDropItem` 结构） |
| P2 | 自然怪/实体加载/刷怪事件 | level_stats | r1 只有受管实体（`EntityRecord`），无自然怪/世界实体存档 | `EntitySpawn`（受管）；`EntitiesLoad`、`CreatureSpawn` 待自然怪能力落地后复用 |
| P2 | 弹射物/弓箭系统与事件 | level_stats | 无 projectile/bow 代码（grep 无结果） | `EntityShootBow`/`ProjectileLaunch`/`EntityDamage(Projectile)` + `SetProjectileVelocity`；未落地前 `level_stats` 的弓箭补偿/零速修复标注阻塞 |
| P2 | 原版实体默认属性表 | level_stats | `registry.rs` 仅实体类型名/ID（`registry.rs:205-223`），无默认 MAX_HEALTH/ATTACK_DAMAGE/ARMOR | 宿主注册表补默认属性静态表，或插件内置常见实体默认值（至少 zombie/skeleton/creeper/spider/enderman 等） |
| P2 | 占位符格式化入口 | 本批 5 个未直接用；后续 chat/nameplate/scoreboard | r1 `qexed_play_world` 未调用 `Placeholder` 查询；`placeholders.rs` 仅文档 | 参考 v4 `placeholders.rs:24-62` 在宿主侧提供 `format_placeholders`；`PluginEvent::Placeholders` 已存在于 v4-compat（`mod.rs:791-799`） |
| P2 | `SetTitle` 真包 / `SetActionBar` | 本批 5 个未直接用（hudinfo 走 pyrpc 客户端 UI）；后续 Qexed* 插件需要 | `SetTitle` 退化为 `SystemMessage`（`world.rs:3181`）；`set_action_bar_text_payload` 已存在但未使用（`codec.rs:1103-1106`） | 新增 title/subtitle 包构造与 `ExternalAction::SetActionBar/SetTitle{...}` |
| P3 | 原版 Boss 实体/标签/追踪 | nameplate | 无 Warden/Wither/末影龙原生 Boss；无 `getTrackedBy` 等价 | 原生 Boss 落地后接 `EncounterBossBars` native 分支；`PlayerTrackEntity` 可用 48 格近似 |

### 6.2 建议的宿主 API 增量（汇总草案）

```rust
// ---- ExternalEvent 新增（均 #[serde(default)] 兼容旧 JSON）----
EntitySpawn { entity: ExternalEntity, cause: String }
EntityDespawn { entity: ExternalEntity, reason: String }
EntityDeath { entity: ExternalEntity, killer: Option<ExternalPlayer>,
              drops: Vec<ExternalDropItem>, dropped_exp: i32 }
EntityLevelChange { entity: ExternalEntity, old_level: i32, new_level: i32 }
EntityDamage { victim: ExternalEntity, damager: ExternalDamager,
               damage: f32, cause: String }
FoodLevelChange { player: ExternalPlayer, food: i32, saturation: f32 }
PlayerItemConsume { player: ExternalPlayer, item: String, count: i32 }
PlayerRespawn { player: ExternalPlayer }
PlayerTeleport { player: ExternalPlayer, from: ExternalPose, to: ExternalPose,
                 dimension_changed: bool }
PlayerChangedDimension { player: ExternalPlayer, from_dimension: String, to_dimension: String }
PlayerTrackEntity { player: ExternalPlayer, entity: ExternalEntity }
EntitiesLoad { dimension: String, entities: Vec<ExternalEntity> }
PluginMessage { player: ExternalPlayer, channel: String, data: Vec<u8> }
ServerTick { tick: u64 }
EntityQuery { request_id: u32, player: ExternalPlayer, radius: f32, kinds: Vec<String> }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ExternalDamager {
    Player { uuid: String },
    Projectile { owner: Option<String>, kind: String },
    Entity { uuid: String, entity_type: String },
    Other,
}

// ---- ExternalAction 新增 ----
EntityKvSet { entity_uuid: String, namespace: String, key: String, value: KvValue }
EntityKvRemove { entity_uuid: String, namespace: String, key: String }
PlayerKvSet { player_uuid: String, namespace: String, key: String, value: KvValue }
PlayerKvRemove { player_uuid: String, namespace: String, key: String }
SetEntityDisplay { entity_uuid: String, name: Option<String>, visible: Option<bool> }
SetEntityAttributes { entity_uuid: String, max_health: Option<f32>, health: Option<f32>,
                      attack_damage: Option<f32>, armor: Option<f32>,
                      heal_to_max: bool, keep_health_ratio: bool }
SetEntityLevel { entity_uuid: String, level: i32 }
SetPlayerAttributes { player_uuid: String, max_health: Option<f32>, attack_damage: Option<f32>,
                      health: Option<f32>, keep_health_ratio: bool }
SetEntityTags { entity_uuid: String, tags: Vec<String> }
FoodLevelResult { player_uuid: String, cancel: bool, food: Option<i32>, saturation: Option<f32> }
EntityDamageResult { victim_uuid: String, cancel: bool, damage: Option<f32> }
EntityDeathResult { entity_id: i32, clear_vanilla: bool,
                    drops: Option<Vec<ExternalDropItem>>, dropped_exp: Option<i32> }
SetActionBar { text: String }
SetTitleFull { title: String, subtitle: String, fade_in: i32, stay: i32, fade_out: i32 }
SendPluginMessage { target: MessageTarget, channel: String, data: Vec<u8> }
SendPyrpcEvent { target: MessageTarget, mod: String, system: String, event: String,
                 payload: serde_json::Value }
EntityQueryResult { request_id: u32, entities: Vec<ExternalEntity> }
BossBar { viewer_uuid: Option<String>, id: String, title: String,
          progress: f32, color: String, overlay: String }   // 扩展已有
RemoveBossBar { viewer_uuid: Option<String>, id: String }   // 扩展已有

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum MessageTarget {
    SelfPlayer,                                  // 当前事件/命令玩家
    Player { uuid: String },
    All,
    Nearby { dimension: String, x: f64, y: f64, z: f64, radius: f32 },
    EntityViewers { entity_uuid: String },       // trackedBy（r1 可退化为 Nearby 48）
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum KvValue { Int(i64), Float(f64), String(String), Bytes(Vec<u8>) }
```

- `ExternalEntity` 扩展字段见 1.B.2；`ExternalPlayer` 建议补 `pdc: BTreeMap<String, KvValue>`（或仅在 `PlayerJoin`/`PlayerKvGet` 时带）。
- 所有新 `ExternalAction` 在 `world.rs::apply_single_external_action` 落地；所有新 `ExternalEvent` 在 `v4-compat/src/bridge.rs::handle_inner` 映射到对应 `PluginEvent`（或新增 `PluginEvent` 变体，如 `EntityDeath`/`EntityDamage`/`FoodLevelChange`/`PluginMessage`/`ServerTick` 等；当前 42 个 `PluginEvent` 均无这些，见 `event.rs:1-44`）。

### 6.3 MessagePack/zlib 编解码落位建议

| 方案 | 位置 | 优点 | 缺点 |
|---|---|---|---|
| A（推荐） | 新共享 crate `crates/plugin/qexed_pyrpc`（MIT/Apache，依赖 `rmp-serde` 或手写最小 MessagePack + `flate2`），被 `qexed_play_world`（若宿主内置 pyrpc）或 `v4-compat`（原生桥）引用 | 一份实现，出/入站 + gzip/zlib/raw 兼容；可做金样单测 | 新增 workspace crate 与 `rmp-serde` 依赖（需确认许可证/供应链策略；或手写 encoder 约 200 行） |
| B | 直接放 `qexed_play_world`（已有 `flate2`，补 MessagePack 编码器） | 宿主直接出站/入站，插件只收发 `serde_json::Value` | 宿主承担所有 pyrpc 事件 schema；后续 ~90 事件需逐个定义结构 |
| C | 放 `v4-compat` 原生桥（已有 `serde_json`，加 `flate2` + `rmp-serde`） | 插件侧最灵活（WASM 只传 JSON map）；不污染 MIT 宿主依赖图（v4-compat 为独立 GPL 进程插件） | 需在 v4-compat 新增 `SendPyrpcEvent`/入站解码与桥接字段；宿主仍只透传原始 `SendPluginMessage`/`PluginMessage` |

> 建议：宿主层先实现通用 `PluginMessage`/`SendPluginMessage`（原始字节，零依赖），pyrpc 编解码放 v4-compat 原生桥或共享 crate；`qexed_play_world` 只负责 779 帧。

### 6.4 性能/行为注意

- `PlayerTick` 目前每玩家每 tick 调一次 `external_bridge::dispatch`（跨进程 `call_remote` JSON，`world.rs:1285-1290`）；5 个插件若都在 `PlayerTick` 里做周期任务会放大跨进程开销。建议新增 `ServerTick`（每 tick 一次）或宿主侧聚合批量事件（EventBatch 已是批量，可把同 tick 多玩家事件合并一次调用，但当前实现是逐玩家 dispatch）。
- `hudinfo` 周期 `applyConfig` 会覆盖 API 临时状态（A.4/A.5）；`nameplate` `auto-players` 每 5s 重复 `pushSet` 无去重；`level_stats` 每 20t 对所有在线玩家 `refresh`（属性未变不写）。移植时保留原语义或明确修正并记录。
- `entity_model.defaultVisible` 在原版实际不生效；`nameplate.hide-vanilla-name` 从未读取；`nameplate.auto-name.format-entity/format-item/digit-style/include-items` 在当前源码为死配置——移植时需产品决策（见各节 B.4）。
- `qexed:entity_meta` 名字中若含 `|` 或 `\n` 会破坏 Geyser 解析（`QexedEntityMeta.parseLine` 直接 `split("\\|",-1)`/按行 split）；移植时建议过滤/转义。

### 6.5 建议实施顺序（与依赖拓扑）

1. **宿主基础（P0）**：KV（实体+玩家 `QexedPdc`）→ 实体属性/血量上限（`SetEntityAttributes`/`SetPlayerAttributes` + `update_attributes` 包 + 实体血量元数据）→ `PluginMessage`/`SendPluginMessage` + 入站 id 22 → `EntitySpawn/Death/Despawn/LevelChange` + `EntityDeathResult` → `ServerTick` → 命令元数据（别名/权限/附近实体）。
2. **`entity_level`**（依赖 1 的 KV/EntitySpawn/EntityLevelChange/SendPluginMessage）。
3. **`entity_model`**（依赖 1 的 SetEntityDisplay/可见性；可与 2 并行）。
4. **`hudinfo`**（依赖 1 的 SendPluginMessage + PlayerRespawn/Teleport/ChangedDimension + ServerTick）。
5. **`level_stats`**（依赖 1 的属性/死亡/掉落/经验/KV + 2/3；饥饿池可先做，进食/弓箭/自然怪待宿主补齐对应系统）。
6. **`nameplate`**（依赖 1 + 2 + 3 + BossBar viewer 扩展 + ServerTick + EntityViewers/Nearby；rpg1 未启用，排最后）。
7. 后续批次：`mob_stack`（依赖 `entity_level`/`entity_model`）、`spawn_level`、`Limiter`（玩家属性单写方，需与 `level_stats.player.enabled=false` 对齐）。

### 6.6 测试与验收基线（不依赖 NetEase 客户端）

| 层次 | 内容 | 命令/位置 |
|---|---|---|
| 纯函数单测 | `entity_level` override；`entity_model` `shortKey/composeName/split/NumStyle/EntityNames`；`hudinfo` 状态机；`level_stats` 全部公式/LootTable；`nameplate` `wraithStyle`/`update`/`baseNameOf`/`zhName` | 各插件 crate `cargo test`；WASM 插件放 `qexed-example-demo-plugins` 各自 crate |
| 桥接协议单测 | `EventBatch`/`ActionBatch` 新旧 JSON 往返（`#[serde(default)]` 兼容旧字段）；`qexed:entity_meta` 4/6 段解析；`qexed_hudinfo`/`qexed_nameplate` MessagePack+gzip 金样（固定十六进制夹具，解压→解码→字段断言）；入站 `floodgate:netease`（id 22 + channel + zlib/raw）帧注入 → 断言动作 | `qexed_plugin_api`、`qexed_play_world` `host_tests`、`qexed_v4_compat` `tests/` |
| 宿主事件链 | 用 `external_bridge::install_test_handler`（`external_bridge.rs:30-36`）注入模拟插件：`PlayerJoin`→`SendPluginMessage` 帧断言；`EntityUpsert`→`EntitySpawn`→`SetEntityLevel`→meta 帧；`FoodLevelChange`→`FoodLevelResult`→`set_health` 帧；`EntityDeath`→`EntityDeathResult`→掉落/经验；`BossBar{viewer_uuid}` 只发目标玩家 | `qexed_play_world/src/world.rs` `host_tests`（参考 `player_attack_block_break_and_death_route_to_bridge` 等） |
| v4-compat WASM 集成 | 29+ 新插件真实加载/命令派发（`QEXED_V4_WASM_DIR`）；`CommandExecute` 对 `/entitylevel`、`/entitymodel`、`/hudinfo`、`/levelstats`、`/np` 返回 `SystemMessage` 动作 | `plugins/v4-compat/tests/wasm_plugins.rs` |
| Docker 隔离 | 不触碰 5 服/桌面/游戏窗口；独立 target/cargo volume，`--cpus 4`，镜像 `vsc-qexed_r1` | 示例：`docker run --rm -v E:\code\qexed_r1:/work -w /work -v qexed_r1_docker_target:/target -v qexed_r1_docker_cargo:/usr/local/cargo/registry --cpus 4 <image> cargo test -p qexed_plugin_api -p qexed_play_world -p qexed_v4_compat --locked`（仅示例，本次未执行） |
| 可选真实代理/客户端 | 仅协议注入模拟 `floodgate:netease` / `qexed:entity_meta` 字节；不依赖 NetEase 客户端 UI 渲染 | — |

### 6.7 待核实/未决项

1. `level_stats` 部署 jar 中 `player.enabled=false` 的精确行为（只跳过 `refresh` 的 MAX_HEALTH/ATTACK_DAMAGE 写入，还是整段 `refresh`/`maxHealth/attackDamage` API 也受影响）——需反编译/字节码确认。
2. 部署 jar `onShootBow` 的精确公式/延迟（`fix-stuck-arrow`、`speed-base`）——源码缺失，仅配置注释与常量池线索。
3. r1 实际部署拓扑是否经 Velocity+Geyser（决定 `@cet_`/`qexed:entity_meta`/`qexed_*` pyrpc 客户端 UI 是否可达；若纯 Java 779 客户端直连，nameplate 自动改名必须走服务端格式化路径）。
4. `qexed_play_world` 是否已有/计划自然怪、掉落物实体、经验拾取、弹射物系统（当前代码均无）；这决定 `level_stats` 的怪物/掉落/经验/弓箭分支的落地时间。
5. `mob_stack`、`npc`、`spawn_level`、`Limiter` 的 r1 移植顺序与接口契约（本批 5 个只按原版 softdepend/反射调用建模，未展开分析这些插件源码）。
6. WASM 插件配置读取接口（YAML/TOML/JSON）与插件目录约定，需对照 `qexed-example-demo-plugins`/v4-compat `host.rs` 现有能力确认（待核实）。
7. `nameplate` 在 rpg1 被 `.disabled` 的原因（可能与客户端 UI 未就绪/误写盔甲架/性能有关，日志未查证）；移植时是否保持禁用默认值。

---

## 7. 证据索引（关键文件）

| 插件 | 源码/配置证据 |
|---|---|
| entity_level | `E:\浅屿闲游\源码\entity_level\api\src\main\java\com\qexed\entitylevel\api\{EntityLevelAPI.java,EntityLevelChangeEvent.java}`；`core\src\main\java\com\qexed\entitylevel\EntityLevelPlugin.java`；`core\src\main\resources\{plugin.yml,config.yml}`；`E:\浅屿闲游\server\rpg1\plugins\entity_level\config.yml`；`E:\浅屿闲游\server\rpg1\plugins\EntityLevel-1.0.0.jar` |
| entity_model | `...\entity_model\api\...\EntityModelAPI.java`、`NumStyle.java`；`core\...\EntityModelPlugin.java`、`EntityNames.java`；`core\src\main\resources\{plugin.yml,config.yml}`；`server\rpg1\plugins\entity_model\config.yml` |
| hudinfo | `...\hudinfo\api\...\HudInfoAPI.java`；`core\...\{HudInfoPlugin.java,HudInfoService.java,command\HudInfoCommand.java,rpc\HudInfoEventCodec.java}`；`core\src\main\resources\{plugin.yml,config.yml}`；`server\rpg1\plugins\hudinfo\config.yml` |
| level_stats | `...\level_stats\api\...\LevelStatsAPI.java`；`core\...\{LevelStatsPlugin.java,LootTable.java}`；`core\src\main\resources\{plugin.yml,config.yml}`；`server\rpg1\plugins\level_stats\config.yml`（及 `config.yml.bak-balance-20261121_1310`）；`server\rpg1\plugins\LevelStats-1.1.0.jar`（部署差异） |
| nameplate | `...\nameplate\api\...\NameplateAPI.java`；`core\...\{NameplatePlugin.java,NameplateService.java,AutoNameService.java,EncounterBossBars.java,command\NpCommand.java,rpc\NameplateCodec.java}`；`core\src\main\resources\{plugin.yml,config.yml}`；`tests\EncounterBossBarsRegression.java`；`server\rpg1\plugins\nameplate\config.yml`；`server\rpg1\plugins\Nameplate-1.0.0.jar.disabled` |
| pyrpc | `E:\浅屿闲游\源码\pyrpc\pyrpc-api\...\{EventCodec.java,PyrpcCodec.java}`；`pyrpc-plugin\...\{Pyrpc.java,PyrpcSender.java,PyrpcCompression.java,PyrpcMessage.java,PyrpcMessageListener.java,PyrpcProviderImpl.java}` |
| Geyser entity_meta | `E:\浅屿闲游\源码\Geyser-1.21.130\ENTITY_META.md`；`core\src\main\java\org\geysermc\geyser\qexed\QexedEntityMeta.java`；`bootstrap\velocity\...\GeyserVelocityPlugin.java:86,220`；`entity\type\Entity.java:382-385,681-723` |
| r1 基线 | `crates\plugin\qexed_plugin_api\src\{bridge.rs,payload.rs,event.rs,placeholders.rs}`；`crates\status\qexed_play_world\src\{world.rs,player.rs,external_bridge.rs,codec.rs,commands.rs,registry.rs,hooks.rs}`；`plugins\v4-compat\src\{bridge.rs,plugins\mod.rs,plugins\host.rs,plugins\structured_storage.rs,config.rs}`；`crates\plugin\qexed_sdk_core\src\server_command.rs`；`crates\plugin\qexed_example` 无 |
| 既有规划 | `.opencode\docs\rpg-plugin-capabilities.md`；`.opencode\todo.md:377-384`；`.opencode\context.md:365-397`；`E:\code\qexed-v4-merge\crates\qexed\src\{placeholders.rs,play\geyser.rs,play\scoreboard.rs}`（仅语义参考） |

