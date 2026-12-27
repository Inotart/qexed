# 浅屿闲游 rpg1 服自研插件能力：差距矩阵与分批实现计划

> 文档状态：只读分析产出（对应 `.opencode/todo.md` S33.1.1 / T31.2 输入）。
> 分析基准：`E:\浅屿闲游\server\rpg1\plugins`（46 个 jar）、`E:\浅屿闲游\源码\<plugin>`（Java 源码）、`E:\code\qexed-v4-merge\crates\qexed\src`（v4 参考实现）、`E:\code\qexed_r1`（r1 现状）。
> 约束：不引入 Bukkit/Paper JVM 桥；目标运行时为 qexed 原生插件体系（Rust 插件 / WASM v4 兼容插件 / 进程插件）；所有测试在 Docker/隔离环境执行，不触碰 5 服与用户游戏。

---

## 0. 结论先行

1. **rpg1 的 46 个 jar 中，43 个为自研/深度定制，3 个为第三方**（`Dominion.jar`、`floodgate-spigot.jar`、`LuckPerms-Bukkit-5.5.91.jar`）。另有 `nameplate`、`npc` 两个源码目录作为大量插件的 soft-depend 出现，但**不在 rpg1 的 46 jar 清单内**，属于"被依赖但未部署"的接口契约，能力矩阵中按依赖接口纳入。
2. **架构性发现：rpg1 的 HUD/名牌/任务/战利品/音频/导航等大量"客户端表现"不走原版 Scoreboard/Title/Sound，而是走 `pyrpc` 的 `floodgate:netease` 插件消息通道（MessagePack + zlib，事件名 `qexed_*` 约 90 个），由 NetEase 版基岩客户端 ModSDK 渲染。** 仅移植 Java 侧面板/计分板不足以还原 rpg1 观感；必须提供通用双向 `custom_payload` 通道与事件透明转发。
3. **r1 与 v4-compat 的核心差距不在「插件定义」，而在「宿主派发」**（以下为分析基线，主会话 S33.2.1 已并行补齐前 3 类）：`qexed_plugin_api::event::PluginEvent` 已移植 42 类，`v4-compat` 的 `PluginManager` 已实现绝大部分 `apply_*`/`handle_*` 查询与事件方法，但 `qexed_play_world` 基线只派发 **12 类** `ExternalEvent`；`ExternalEvent` 已定义的 15 类中 `BlockBreak`、`PlayerDeath`、`PlayerAttack` 三类基线**从未派发**；`v4-compat` 的 `PlayerAttack` 桥接还丢弃了 `cancel/damage/knockback/fire_ticks` 结果，只映射 `actions`。
4. **最小可玩闭环（P0）不需要 46 个插件全上**：先打通「受管实体运行时血量 + 完整 PlayerAttack 链 + BlockBreak/PlayerDeath 派发 + 实体/玩家 KV 与属性模型 + 物品扩展数据 + custom_payload 通道」，即可解锁 `entity_level`、`entity_model`、`level_stats`、`spawn_level`、`hudinfo`、`join_shield`、`no_advancement`、`pyrpc` 等第一梯队；随后按依赖拓扑逐批补齐战斗/副本/经济/世界保护。
5. **最大风险点**：① pyrpc 客户端私有协议与 Geyser/Floodgate 表单在无 NetEase 客户端环境下无法端到端复现，只能做协议帧注入验证；② 万怪规模下逐实体跨进程事件的性能（需在宿主侧做批量/兴趣过滤，对齐 `.opencode/docs/plugin-system-design.md` 的批量 ABI 原则）；③ 展示实体 `@cet_<短名>@<文案>` 编码和自定义模型依赖 Geyser 补丁，r1 侧需等价的实体元数据广播。

---

## 1. rpg1 插件清单与能力矩阵（46 个逐一）

> 说明：`API` 列为 Java 源码中实际出现的依赖；`宿主需求` 列为映射到 qexed 原生插件 API 的具体事件/动作/数据模型。分组编号对应第 2 节。

### 1.1 基础底座与基础设施（#1–#8）

| # | Jar | 源码目录 | 组 | 核心功能（类名/命令/监听器/配置） | 依赖的 Bukkit/第三方 API | 对 qexed 宿主/插件 API 的需求 |
|---|---|---|---|---|---|---|
| 1 | `chat-2.0.0.jar` | `chat` | G9 | `Chat`/`ChatService`/`ChatChannelRule`：频道表（zone/global/game/guild）+ 过滤器 + Redis 跨服转发；`/chat channel/level/stars/title/world`；`AsyncChatEvent`/`ModEventC2SEvent` | `pyrpc`、`PlaceholderAPI`、`database`(MySQL/Redis)、`Limiter`、`LuckPerms`、Adventure Component、`TabComplete` | `Chat` 事件已有；需 `Placeholder` 查询、权限节点检查、跨服广播/Redis 服务、客户端频道同步通道 |
| 2 | `Database-1.0.0.jar` | `database` | G6 | `DatabasePlugin`/`MysqlPool`/`SqlitePool`/`RedisPool`/`RedisSessionLock`：只提供连接池与会话锁，不存业务数据 | JDBC MySQL/SQLite、Redis、`PlayerJoinEvent`/`PlayerQuitEvent` | 进程插件侧结构化存储服务（`v4-compat` 已有 `structured_storage.rs`/`config/{mysql,mongodb,pika}.rs`）；宿主需 DB 服务注册或允许插件进程内直连 |
| 3 | `Dominion.jar` | `Dominion` | G7 | 第三方领地系统（4.9.6-qexed2），区域/权限/保护；soft `QexedCore` 表单适配 | Bukkit 方块/实体事件、Floodgate 表单、WorldEdit 兼容 | `ExternalAction::RegisterEditRegion` 为原生等价；需领地查询（坐标→是否可破坏/放置/交互/红石）与表单下发 |
| 4 | `DominionFreeze-1.0.0.jar` | `DominionFreeze` | G7 | `FreezePlugin`/`BlockFreezeListener`：非 Dominion 领地内禁止一切方块更新；`/freeze check/status/reload`；20+ 方块事件 | `DominionAPI`、`BlockBreak/Place/Piston/Physics/Explode/Fade/Grow…Event` | 方块更新前统一保护判定钩子（含活塞/流体/生长/爆炸）；扩展 `RegisterEditRegion` 到"白名单领地外全冻结"模式 |
| 5 | `EntityLevel-1.0.0.jar` | `entity_level` | G1 | `EntityLevelPlugin`：`get/set/add/clearLevel(Entity)`，`/entitylevel get/set/add/reload`；`EntitySpawnEvent`/`EntityDeathEvent`；玩家等级存 PDC；`qexed:entity_meta` 推送 Geyser | `PersistentDataContainer`、`EntitySpawn/DeathEvent`、`qexed:entity_meta` 插件通道 | 实体/玩家命名空间 KV（PDC 等价）、受管实体生成/死亡事件与元数据广播、`EntityMeta` 动作 |
| 6 | `EntityModel-1.0.0.jar` | `entity_model` | G8 | `EntityModelPlugin`：`setModel/setDisplay/set`，`@cet_<短名>@<显示文本>` 自定义名编码；`EntityNames` 中文名覆盖；`/entitymodel info/set/clear/reload` | `Entity.customName`、`Component`、`EntityDeathEvent` | 实体展示名/模型标识元数据字段与同步包；`EntityUpsert`/`EntityMeta` 扩展 `model_id`、`display`、`visible` |
| 7 | `floodgate-spigot.jar` | —（第三方二进制） | G9 | Floodgate 基岩账号/UUID 与 `floodgate:form` 表单桥 | Floodgate/Geyser 生态 | 玩家 `floodgate` 标记（`payload.rs` 已有 `floodgate: bool`）、基岩表单发送与响应回调（`BedrockFormResponse`） |
| 8 | `guild-1.1.0.jar` | `guild` | G6 | `GuildPlugin`/`GuildStore`/`GuildChatBridge`：跨服公会（MySQL + Redis `qexed:guild:ev` 广播）；`/guild create/invite/accept/decline/kick/leave/disband/info/list` | `database`、`QexedChat`、Adventure | 持久化 KV/SQL、跨服消息总线、聊天频道规则注册、玩家在线状态查询 |

### 1.2 实体等级/属性/堆叠/战斗玩法（#9–#19）

| # | Jar | 源码目录 | 组 | 核心功能 | 依赖的 Bukkit/第三方 API | 宿主需求 |
|---|---|---|---|---|---|---|
| 9 | `hudinfo-1.0.0.jar` | `hudinfo` | G5 | `HudInfoService`/`HudInfoEventCodec`：`pos_visible` + `gameplay_visible/text` 双开关，`qexed_hudinfo` 推送；`/hudinfo pos/reset/reload`；Join/Respawn/Teleport/ChangedWorld 重推 | `pyrpc`、Adventure | 双向 `custom_payload`（`floodgate:netease`）转发、`PlayerJoin/Respawn/Teleport/ChangedWorld` 事件 |
| 10 | `InventoryLock-1.0.0.jar` | `inventory_lock` | G9 | 按场景禁用背包/丢弃/切换/交换，`qexed_invlock`/`qexed_invlock_req`/`qexed_invlock_tip`；`InventoryOpenEvent`、`PlayerDropItemEvent`、`PlayerSwapHandItemsEvent` | `pyrpc`、`Title`、Scheduler | `PlayerUseItem`/`ContainerClick` 可取消、背包锁定状态、客户端通道 |
| 11 | `LevelStats-1.1.0.jar` | `level_stats` | G2 | 等级→玩家数值：`MAX_HEALTH`/`ATTACK_DAMAGE` 属性、虚拟饥饿池、弓箭伤害补偿；怪物按倍率缩放 HP/攻击；`CreatureSpawn/EntitiesLoad/EntityDamageByEntity/EntityDeath/EntityLevelChange/FoodLevelChange/PlayerItemConsume` | `Attribute`/`AttributeInstance`、`PersistentDataContainer`、`EntityLevelAPI`、`EntityModelAPI` | 实体属性系统（HP/最大HP/攻击/击退/火焰）、属性修改与同步包、伤害计算链、`Potion`/食物事件 |
| 12 | `Limiter-1.0.0.jar` | `Limiter` | G2 | 等级/经验上限与曲线控制（`max/min/pow/sqrt/lock`），`/rpg exp/addexp/setlevel/lock/…`；`PlayerExpChange/LevelChange/PickupExperience/FurnaceExtract/Fish/Trade/EntityDeath` | `Attribute`、`PersistentDataContainer`、`FurnaceExtractEvent`、MySQL、`TabComplete` | 经验/等级数据流拦截、熔炉/钓鱼/交易产出钩子、玩家属性上限 |
| 13 | `LuckPerms-Bukkit-5.5.91.jar` | `LuckPerms` | G9 | 第三方权限系统 | Bukkit `Permissible` | 权限节点检查与命令可见性（`v4` 参考 `permissions/{luckperms,local,rules}.rs`） |
| 14 | `Mail-1.0.0.jar` | `mail` | G6 | `MailPlugin` 邮箱服务端：`qexed_mail_*` 协议（列表/领取/已读/删除）；`/mail`、`/qtest`；`PlayerJoinEvent` | `pyrpc`、Gson、MySQL/Redis、Title、Sound | 持久化邮件存储、客户端通道、Join 快照推送 |
| 15 | `MobStack-1.0.0.jar` | `mob_stack` | G1 | `StackManager`：半径 5 格同实体合并，血量相加/属性层叠、掉层降属性、远程多重射击、击退上限；`/mobstack cap/list/merge/unstack/why` | `Attribute`、`PersistentDataContainer`、`PotionEffect`、`EntityDamage/Death/Spawn/PotionEffect/RegainHealth/ShootBow/ProjectileLaunch` | 实体运行时血量/属性读写、实体合并/拆分动作、弹射物发射与命中事件、掉落/经验倍率钩子 |
| 16 | `Money-1.0.0.jar` | `money` | G6 | `MoneyService`/`MoneyStore`/`VaultHook`：金币经济，`/money pay/top/flush/reload`，`MoneyAPI` + Vault Economy | `database`(SQLite/MySQL)、PDC 兜底、Vault | 经济服务（v4-compat `plugins/economy.rs` 已有）、余额变动事件、客户端同步 |
| 17 | `Navigation-1.1.0.jar` | `navigation` | G9 | `NavService`：下发目标点，客户端 `GetNavPath`/`StartNavTo`/`StopNav`；`/nav` | `pyrpc`、Adventure | 客户端通道、寻路查询（`PluginEvent::Pathfinding` / `play/pathfinding.rs`） |
| 18 | `NoAdvancement-1.0.0.jar` | `no_advancement` | G5 | `NoAdvancementPlugin`：拦截并清理原版进度；`/noadvancement info/purge/reload`；`PlayerAdvancementDone/CriterionGrantEvent` | `PlayerJoinEvent` | `PluginEvent::AdvancementGrant` 宿主挂接（`apply_advancement_grant`） |
| 19 | `PistonGuard-1.0.0.jar` | `PistonGuard` | G7 | 滑动窗口统计活塞动作/被推动方块，超阈值拦截防卡服；`/pistonguard status/stats/reset/reload` | `BlockPistonExtend/RetractEvent`、NMS、`DominionAPI`、Scheduler | 活塞事件钩子与推动方块集合、领地归属查询 |

### 1.3 战斗/Boss/剧情自定义实体（#20–#33）

| # | Jar | 源码目录 | 组 | 核心功能 | 依赖的 Bukkit/第三方 API | 宿主需求 |
|---|---|---|---|---|---|---|
| 20 | `pyrpc-plugin-1.0.0-all.jar` | `pyrpc` | G10 | `Pyrpc`/`PyrpcDispatcher`/`PyrpcProviderImpl`：通道 `floodgate:netease`，MessagePack+zlib，`ModEventC2S` 事件注册与 S2C 推送 | `floodgate`、`PluginMessenger`、`PluginMessageListener` | **双向 `custom_payload` 通道 + 事件编解码透传**（最高优先级底座） |
| 21 | `QexedBgm-1.0.0.jar` | `bgm` | G9 | `BgmPlugin`：按服下发循环曲目 key，`qexed_bgm`（客户端 `CreateCustomAudio`）；`/bgm` | `pyrpc`、`PlayerJoin/ChangedWorldEvent` | 客户端通道、世界切换事件 |
| 22 | `QexedBlockView-1.0.0.jar` | `qexed-blockview` | G4 | `BlockViewManagerImpl`：真实方块不变，仅按玩家伪造 `BlockData` 发包；`/blockview set/clear/list/refresh/reload`；`PlayerChunkLoad/Interact/Join/BlockBreak/Place` | `BlockData`、`BlockState`、Scheduler、`TabComplete` | 每玩家虚拟方块覆盖表 + `block_update` 定向发包（按 viewer 过滤） |
| 23 | `QexedChatGame-1.0.0.jar` | `chat_game` | G9 | `GamePlugin`：游戏频道规则注入 `ChatService` | `QexedChat`、Adventure | 聊天频道规则扩展点、跨服转发 |
| 24 | `QexedChatGlobal-1.0.0.jar` | `chat_global` | G9 | `GlobalPlugin`：全局频道规则注入 `ChatService` | `QexedChat`、Adventure | 同上 |
| 25 | `QexedCore-1.1.0.jar` | `qexed-core` | G9 | `QexedCore`/`FormsImpl`：基岩表单 API（`sendList`/Modal/ModalForm），走 `floodgate:form` 通道，无 Redis | `FloodgateApi`、Cumulus | 基岩表单发送动作 + 响应事件（`BedrockFormResponse`），`v4-compat` 当前丢弃 `SendBedrockForm` |
| 26 | `QexedDaoshi-1.0.0.jar` | `daoshi` | G1 | `DaoshiManager`/`DaoshiSpawner`/`DaoshiDamageListener`/`DaoshiTalismanListener`：逐 tick 权威道术 Boss 状态机、符箓物品交互、元素/护盾/变身/召唤；`/qdaoshi spawn/talisman/list/heal-now/reload` | `Attribute`、`PotionEffect`、`ItemMeta`/`CustomModelData`、`BossBar`/ActionBar、ArmorStand/Display、Scheduler、`PersistentDataContainer`、`EntityDamage/Death/Combust/Interact/ProjectileHit` | 完整 `EntityAiTick` + `CustomEntities` + `PlayerAttack` + 物品组件 + 展示实体 + 客户端 Boss 事件 |
| 27 | `QexedElement-1.0.0.jar` | `element` | G2 | `ElementPlugin`（`paper-plugin.yml`）：物理/热能/冻结/自然/电击五元素附魔、层数叠加、Arts Reaction、破盾 Vulnerable、DOT、创造栏元素书转换；`/server element aff/ave/ench/give/sim/stacks` | `ItemMeta`/`CustomModelData`、`Enchantment`、`Attribute`、`PotionEffect`、`ActionBar`、`PersistentDataContainer`、`PrepareAnvilEvent`、`InventoryClickEvent`、`ModEventC2SEvent` | 物品附魔/插件附魔、伤害来源与元素上下文、药水 DOT、Anvil/物品交互事件、`qexed` aura 同步通道 |
| 28 | `QexedHolyGuard-1.0.0.jar` | `holy_guard` | G1 | `Guard`/`GuardCombat`：出生点附魔下界合金守卫，独立动作/技能时序与姿态；`/qguard spawn/set/remove/reload` | `Attribute`、`PotionEffect`、`ItemMeta`、`ArmorStand`/Display、`EntityDamage/Death/Combust/ProjectileHit/Interact` | 自定义实体 AI tick、实体属性/血量、技能施法广播（nameplate cast） |
| 29 | `QexedInstance-1.1.0.jar` | `qexed-instance` | G7 | `InstanceService`/`RegionChangeTracker`：单服多实例（IDLE 池复用、模板只读、卸载即丢弃、增量方块台账还原）；`/qinst`/`qjoin`/`qleave` | `WorldEdit`、多世界 API、方块/爆炸事件、Scheduler | 动态世界/维度创建与销毁、实例模板复制、区域变更台账、`RegisterEditRegion` |
| 30 | `QexedJoinShield-1.0.0.jar` | `join_shield` | G2 | 进服/复活/换世界后 N 秒免伤并回满血 | `EntityDamageEvent`（最高优先级）、Join/Respawn/ChangedWorld | `PlayerDamage` 可取消钩子 + `DamagePlayer` 反向动作、`SetHealth` 动作 |
| 31 | `QexedMonitor-1.0.0.jar` | `monitor` | G4 | `HeadRegistry`/`LandGuard`/`RpcBridge`/`SkinServer`：监控头颅放置/破坏登记、右键领地+红石供电查询、pyrpc 下发列表、内置 HTTP 皮肤服务；`/qmonitor` | `ItemMeta`/`CustomModelData`、`BlockState`、`DominionAPI`、`pyrpc`、HTTP、方块/交互事件 | 方块实体/头颅 NBT（皮肤）、红石供电查询、领地权限、HTTP 服务 |
| 32 | `QexedMove-1.0.0.jar` | `qexed-move` | G9 | 二级跳 + 压力板大跳 | `PlayerMoveEvent`、`PlayerToggleFlightEvent`、`PlayerInteractEvent`、Sound/Particle | `PlayerMove` 已有；需 `Velocity` 已有 + 粒子/音效动作 |
| 33 | `QexedPass.jar` | `pass` | G6 | `PassService`/`PassStore`/`PassSnapshot`：战令（MySQL 五服共享）、在线/副本经验、客户端 `qexed_pass_*`；`/qexedpass open/addxp/setlevel/claim/sync` | `database`、`pyrpc`、`money`/`Mail`/`sync`、`Scheduler` | 持久化、跨服快照、客户端通道 |

### 1.4 场景/副本/交互物/世界（#34–#41）

| # | Jar | 源码目录 | 组 | 核心功能 | 依赖的 Bukkit/第三方 API | 宿主需求 |
|---|---|---|---|---|---|---|
| 34 | `QexedRpgEncounter-1.0.0.jar` | `qexed-rpg-encounter` | G1 | `RpgMobCombat`/`RpgEggs`/`Watchtower`：四个固定刷怪点（盾卫/迫击炮/剑士/枪骑兵）定时补怪与技能战斗 | `Attribute`、`ItemMeta`/`CustomModelData`、`PersistentDataContainer`、`ArmorStand`/`ItemDisplay`、ActionBar/Title、20+ 实体/方块/玩家事件、`floodgate` | `CustomEntities` + `EntityAiTick` + 完整攻击/死亡链 + 展示实体 + nameplate/hudinfo 联动 |
| 35 | `QexedScene-1.0.0.jar` | `qexed-scene` | G8 | `ScenePlugin`：隐形盔甲架悬浮字、区域刷怪维持、自然刷怪总开关、假人/守卫标记、创造刷怪蛋；`/holo/spawner/nat/testkit/kit/dummy` | `ArmorStand`、`PersistentDataContainer`、`EntityType`、`Attribute`、`PotionEffect`、`ItemMeta`/`CustomModelData`、`CreatureSpawn/EntityDamage/Death` | 展示实体（ArmorStand/TextDisplay）管理、自然刷怪开关、PDC 标记 |
| 36 | `QexedSignGuard-1.0.0.jar` | `qexed-signguard` | G4 | `SignIndex`/`BookIndex`/`ScanService`：告示牌/成书索引与领地限额扫描；`/signguard rescan/stats/top/reload` | `DominionAPI`、`ItemMeta`、`SignChangeEvent`、`PlayerEditBookEvent`、`InventoryClick/Drag`、方块/爆炸事件 | 告示牌/书方块实体文本读取、领地查询、容器点击监听 |
| 37 | `QexedSoulBanner-1.0.0.jar` | `soulbanner` | G3 | `BannerManager`/`BannerItem`/`BannerListener`：万魂幡物品、附魔结算、养魂回血、幽魂套装；`/soulbanner give/set/reload` | `ItemMeta`/`CustomModelData`、`Enchantment`、`PersistentDataContainer`、`Attribute`、`EntityDamage/Death/Interact/BlockPlace` | 物品组件/附魔/NBT、定时 tick 服务、玩家/实体属性 |
| 38 | `QexedSpawner-1.0.0.jar` | `qexed-spawner` | G7 | `SpawnerService`/`ZoneListener`：分阶段刷怪区域（状态机、存活/击杀计数、可选 MythicMobs）；`/qspawn list/clear/test` | `MythicMobs`、`Scoreboard`、Scheduler、`EntityDeathEvent` | 分区刷怪与实体生成/死亡回执、计分板（可扩展为统计动作） |
| 39 | `QexedStory-1.0.0.jar` | `qexed-story` | G1 | `StoryPlugin`/`StoryDialog`/`Training`/`BoneFight`：主线剧情对话、训练/精英/狩猎/锻造/营地，任务与金币联动；`/story camp/elite/hunt/npc_dialog_close/RON/smith` | `task`/`money`/`entity_level`/`QexedElement`/`navigation`、`PotionMeta`、`ItemMeta`、`Scoreboard`、`CraftItemEvent`、`EntityTargetLivingEntityEvent`、`floodgate` | 合成事件、实体 AI/目标、任务/经济 API、客户端对话 UI |
| 40 | `QexedVending-1.0.0.jar` | `qexed-vending` | G6 | `MachineListener`/`ShopTrade`/`ShopStore`：售货机/领地店铺（45 商品、4096 库存、配方注册）；`/vending`/`shop stock/claim/restock/offers` | `pyrpc`、`DominionAPI`、`sync`、`entity_model`、`ArmorStand`/Display、`CustomModelData`、`InventoryClick/Drag`、`BlockBreak` | 展示实体、容器交互、持久化库存、经济 API、客户端通道 |
| 41 | `QexedWiki-1.0.0.jar` | `qexed-wiki` | G9 | `WikiMenu`/`WikiData`/`WikiExporter`：物品图鉴基岩原生表单 + 网页导出；`/wiki` | `QexedCore`(Floodgate Forms)、`Furnace` 配方数据、`TabComplete` | 基岩表单、配方/物品注册表查询 |

### 1.5 跨服/客户端/杂项（#42–#46）

| # | Jar | 源码目录 | 组 | 核心功能 | 依赖的 Bukkit/第三方 API | 宿主需求 |
|---|---|---|---|---|---|---|
| 42 | `QexedWraith-1.2.0.jar` | `wraith` | G1 | `WraithPlugin`：幽魂 Boss 多阶段状态机（召唤/二阶段免疫/反噬/过场/掉落），与元素/万魂幡/名牌联动；`/qwraith spawn/remove/heal-now/list` | `Attribute`、`PotionEffect`、`ItemMeta`/`CustomModelData`、`ArmorStand`/Display、ActionBar/Title、NMS、Sound/Particle、`pyrpc`、`EntityLevelAPI`、`EntityModelAPI` | 完整 `EntityAiTick` + `PlayerAttack` + 展示实体 + 客户端 Boss 事件 + 定时/音效 |
| 43 | `QexedZeroAuth-1.0.0.jar` | `zeroauth` | G9 | HMAC 零认证挑战/应答（`qexed_zeroauth_req/challenge/ack`），进服校验 | `pyrpc`、`PlayerJoin/QuitEvent` | 双向 `custom_payload`、登录阶段拦截（可放在代理侧） |
| 44 | `SpawnLevel-1.0.0.jar` | `spawn_level` | G1 | 新刷怪按最近玩家局部最低等级定级（链式下探）；`/spawnlevel here/info/reload` | `EntityLevelAPI`、`CreatureSpawnEvent` | 实体生成事件 + 附近玩家查询 + 等级读写 |
| 45 | `Sync-1.0.0.jar` | `sync` | G6 | 跨服背包同步：进服延迟加载、退出写回并释放锁、定时全量保存；`/sync info/load/save/reload` | `database`(MySQL/Redis 锁) | 背包完整序列化读写（当前仅 `id+count`，缺 NBT/组件）、会话锁 |
| 46 | `Task-1.1.0.jar` | `task` | G6 | `TaskPlugin`/`QuestService`/`QuestStore`：任务定义/进度/跨服镜像、`qexed_quest_list/open/progress_v2`；`/task info/list/main/progress/reset` | `pyrpc`、`database`、`ModEventC2SEvent`、Join/Quit/ChangedWorld | 持久化、客户端通道、事件驱动进度计数器（击杀/破坏/交互/合成） |

> **未部署但在 rpg1 源码树中作为依赖出现**：`nameplate`（`NameplateService` 名牌+血条+施法条，经 `qexed_nameplate` pyrpc 推送）、`npc`（`NpcPlugin` 配置化 NPC、路径录制/回放、对话）、`qexed-dungeon`、`qexed-bossgame`、`s2-mobs`、`geyser_patch`、`Geyser-1.21.130`（`@cet_` 自定义模型适配）。这些不属于 46 jar，但 `QexedPass`/`MobStack`/`QexedRpgEncounter`/`QexedDaoshi` 等通过 soft-depend 引用其 API，规划时按"可选能力"处理。

---

## 2. 能力分组与 r1 现状

### G1 实体与 AI / 自定义实体

| 维度 | 内容 |
|---|---|
| v4 参考实现 | `entities/manager.rs`：`register_custom_entities`、`spawn_from_rules`、`tick_ai`/`tick_ai_with_world_rules`、`apply_entity_ai_overrides`、`damage_managed_entity`、`ignite_managed_entity`、`drop_item`、`entity_by_runtime_id`、`entity_by_key`、`send_spawn_to_rendered_viewers`；`play/pathfinding.rs::find_path`；`play.rs` 中 `plugins.handle_entity_ai_tick` 调用点 |
| r1 已有 | `qexed_play_world/src/world.rs`：`EntityRecord`（`entity_id/uuid/key/dimension/entity_type/x/y/z/yaw/pitch/display_name/*_event`）、`entity_id_for_key`、`ExternalAction::{EntityUpsert,EntityMove,EntityRemove}`、`NpcInteract` 派发；`v4-compat/src/plugins/mod.rs`：`custom_entities()`、`handle_entity_ai_tick()`、`query_npc_mutations()`；`payload.rs`：`CustomEntityDefinition`、`EntityAiTickQuery/Response`、`EntityAiOperation::{MoveDelta,LookAt,Remove}` |
| r1 缺失 | 宿主无 `CustomEntities` 注册调用、无 `EntityAiTick` 定时驱动、无 `EntityAiOperation` 应用；`EntityRecord` 无运行时血量/最大血量/属性/自定义类型/AI 参数/施法状态；无原生生物刷怪与 AI 行为树；无实体近战/弹射攻击发起与受击广播 |
| 需要的变更 | `ExternalEvent` 增补 `EntityAiTick`、`EntitySpawn`、`EntityDeath`、`EntityDamage`、`ProjectileHitPlayer`；`ExternalAction` 增补 `EntitySetHealth`、`EntitySetAttributes`、`EntityDamage`、`EntityMotion`、`EntityFireTicks`、`SpawnProjectile`；`world.rs` 增加实体 tick 调度与 `EntityRecord` 扩展字段；`v4-compat/src/bridge.rs` 将 `EntityAiOperation` 与 `CustomEntities` 结果映射为中性动作 |

### G2 战斗 / 属性 / 药水

| 维度 | 内容 |
|---|---|
| v4 参考实现 | `play/gameplay/combat.rs::attack_entity`（含 `CombatOutcome`、附魔/药水加成、`apply_player_attack`、`damage_managed_entity`、击退/火焰/耐久/死亡）；`play/gameplay/effects.rs::{add_effect,apply_instant_effect,tick}`；`play/gameplay/oxygen.rs::tick`；`play/survival.rs::{apply_damage,heal,tick,respawn}` |
| r1 已有 | `player.rs::SurvivalState`（`health/food/saturation/dead`、固定 `MAX_HEALTH=20`）、`ExternalAction::DamagePlayer`；`payload.rs` 已有 `PlayerAttackQuery/Response`、`PotionEffectTickQuery/Response`、`PlayerOxygenTickQuery/Response`；`v4-compat` 已有 `apply_player_attack/apply_potion_effect_tick/apply_player_oxygen` |
| r1 缺失 | `ExternalEvent::PlayerAttack` 定义存在但 `handle_attack_for` 只把它转成 `NpcInteract`，不派发 `PlayerAttack`；`v4-compat` 的 `PlayerAttack` 桥接用全 0 占位 `target_entity_id/target_uuid`、固定 `damage=1.0` 且**丢弃 cancel/damage/knockback/fire_ticks**；无属性系统（HP/攻击/击退/护甲/速度）、无药水效果运行时、无氧气/溺水、无实体受击动画与死亡广播；`PlayerDeath` 未派发（`prepare_survival_sync` 直接发 `player_combat_kill`） |
| 需要的变更 | `world.rs` 在 `handle_attack_for` 与 `prepare_survival_sync` 派发 `PlayerAttack`/`PlayerDeath` 并应用 response；`ExternalAction` 增补 `SetHealth/MaxHealth`、`SetAttribute`、`AddPotionEffect`、`SetFireTicks`、`Knockback`、`Respawn`；`ExternalEvent` 增补 `PlayerDamage`、`ProjectileHitPlayer`；`EntityRecord` 增补血量 |

### G3 物品组件 / 附魔 / 耐久

| 维度 | 内容 |
|---|---|
| v4 参考实现 | `play/gameplay/items.rs::{item_stack_payload,enchantments,enchantment_level,plugin_enchantments,durability,apply_damage_component,is_unbreakable,decrement_slot}`；`play/gameplay/durability.rs::damage_item`；`play/gameplay/enchanting.rs::{open,handle_click,recompute}`；`play/gameplay/crafting.rs::{handle_click,apply_crafting_recipe}`；`play/gameplay/furnace.rs::{tick,apply_furnace_recipe}`；`play/recipes.rs::send_initial_recipe_book` |
| r1 已有 | `player.rs::ItemStack(ItemId,count)`、`Inventory`（仅 id+count，`add_item/consume_selected/click`）；`ExternalAction::GiveItem{item,count,name,lore}`（**name/lore 被忽略**）；`payload.rs` 完整 `ItemStackPayload{item_id,item_name,display_name,count,damage,max_damage,enchantments,plugin_enchantments}` 及 `CraftingRecipe*`/`CraftItem*`/`Enchanting*`/`Furnace*`/`ItemDurability*`；`v4-compat` 已有全部 `apply_*`/`handle_*` |
| r1 缺失 | 合成、熔炉、附魔台、铁砧、耐久组件、自定义模型数据（`CustomModelData`）、附魔/插件附魔、NBT 与掉落物实体；容器只有配置化菜单，无真实箱子/熔炉方块实体；`Inventory.click` 为简化槽位逻辑，不支持配方/铁砧/附魔/村民交易 |
| 需要的变更 | `ItemStack` 扩展为 `{item_id,count,name,lore,enchantments,custom_model_data,damage,max_damage,pdc}`；`ExternalAction` 增补 `SetItem`/`SetItemMeta`/`SpawnItemEntity`；`ExternalEvent` 增补 `CraftingRecipe`/`CraftItem`/`EnchantingOptions`/`FurnaceRecipe`/`FurnaceTick`/`ItemDurability`/`PlayerUseItem`/`PlayerItemPickup`；`world.rs` 接入合成/熔炉/附魔交互与配方下发 |

### G4 方块 / 方块实体 / 容器 / 世界编辑

| 维度 | 内容 |
|---|---|
| v4 参考实现 | `play/mining.rs::{tick,mining_context,required_break_duration,default_block_drops,block_drop_outcome}`（挂 `apply_mining_speed`/`apply_block_drops`）；`play/drops.rs::{block_drop_item,collect_dropped_items}`；`play/gameplay/redstone.rs::{tick,updates_after_block_changes,interaction_for_block_state}`；`play/menus.rs::{open_menu,handle_container_click}`；`world/chunk_nbt.rs`、`world/region.rs` |
| r1 已有 | `world.rs::{get_block,set_block,apply_break,handle_use_item_on_for,handle_player_action_for}`、`EditRegion` + `player_can_break/place` + `RegisterEditRegion`；`menus.rs::MenuConfig/ChestMenu`；`ExternalAction::{SetBlock,BreakBlock,RegisterEditRegion}`；`ExternalEvent::{BlockPlace,UseItemOn,ContainerClick,ContainerClose,BlockStep}`；`player.rs::{block_hardness,drop_item_for_block_state}` |
| r1 缺失 | `apply_break` 直接置 AIR 并塞掉落进背包，无 `ExternalEvent::BlockBreak`、无 `MiningSpeed`/`BlockDrops` 钩子；无方块实体（箱子/熔炉/告示牌/头颅/刷怪笼）、无掉落物实体、无方块更新/活塞/红石、无每玩家虚拟方块覆盖（`QexedBlockView`）、无世界编辑（WorldEdit 等价批量 SetBlock） |
| 需要的变更 | `world.rs` 在 `apply_break` 派发 `BlockBreak`、在挖掘计时处调用 `MiningSpeed`/`BlockDrops`；新增 `BlockEntity` 表与 NBT 持久化；`ExternalEvent` 增补 `BlockBreak`/`PistonMove`/`RedstoneUpdate`/`SignChange`；`ExternalAction` 增补 `SetBlockViewerOverride`/`BatchSetBlocks`/`SetBlockEntity`/`SpawnItemEntity` |

### G5 HUD / 计分板 / 名称标签 / 占位符

| 维度 | 内容 |
|---|---|
| v4 参考实现 | `play/scoreboard.rs::{lobby_sidebar_packets,custom_sidebar_packets,clear_sidebar_packet}`；`placeholders.rs::{format_placeholders,apply_native_placeholders}`（挂 `plugins.placeholder_replacements`）；`play/gameplay/advancements.rs::{send_initial,grant_triggers}` |
| r1 已有 | `ExternalAction::{BossBar,RemoveBossBar,SetTitle,SystemMessage,SetPlayersVisible}`；`payload.rs::{PlaceholderQuery,PlaceholderResponse,PlaceholderReplacement,AdvancementGrant*}`；`v4-compat` 已有 `placeholder_replacements()`、`apply_advancement_grant()` |
| r1 缺失 | `SetTitle` 当前退化为 `SystemMessage`（不发 Title 包）；无 Scoreboard/侧边栏、ActionBar、TabList 名牌、实体自定义名可见性同步；宿主不调用 `Placeholder` 查询；`AdvancementGrant` 无派发；`hudinfo`/`nameplate` 实际依赖 `pyrpc` 客户端渲染 |
| 需要的变更 | `ExternalAction` 增补 `SetActionBar`/`SetScoreboardLines`/`SetTabList`/`SetEntityNameplate`/`SendPluginMessage`；`world.rs` 将 `SetTitle` 改为真实 Title 包；`PluginEvent::Placeholders` 经 `v4-compat` 暴露为查询（或由进程插件 SDK 提供）；补全 `AdvancementGrant` 钩子和 `NoAdvancement` 所需的取消路径 |

### G6 经济 / 任务 / 公会 / 存储 / 跨服 RPC

| 维度 | 内容 |
|---|---|
| v4 参考实现 | `plugins/economy.rs`、`plugins/structured_storage.rs`、`plugins/instance.rs`、`plugins/host.rs`、`player_data/database.rs`、`cluster_rpc.rs`；`permissions/{luckperms,local,rules}.rs` |
| r1 已有 | `v4-compat`：经济/存储/服务/实例/配置(`mysql`/`mongodb`/`pika`)完整实现；`qexed_plugin_api::bridge` 批量帧协议；`ExternalAction::{Transfer,ProxyConnect}`、`custom_payload(BungeeCord)`；`plugins/v4-compat/src/bin/qexed_v4_compat.rs` 进程插件宿主 |
| r1 缺失 | 原生侧仅有插件服务调用框架，没有统一的玩家存档 KV/经济账本/跨服 pub-sub/会话锁；`v4-compat` 的经济目前主要服务示例小游戏，尚未与 rpg1 的 `MoneyAPI`/`TaskAPI`/`GuildAPI` 语义对齐；跨服消息需代理 (Velocity) 配合 |
| 需要的变更 | 定义中性 `PluginService` 契约（KV/SQL/Redis/PubSub/Economy/Lock），由宿主或独立进程插件提供；新增 `ExternalAction::PublishEvent` 与 `ExternalEvent::CrossServerMessage`；`Sync` 需要完整背包序列化支持（依赖 G3） |

### G7 场景 / 副本 / 刷怪 / 区域保护 / 领地

| 维度 | 内容 |
|---|---|
| v4 参考实现 | `entities/manager.rs::{spawn_from_rules,spawn_packets_for_view,refresh_managed_entities_for_viewers}`；`world/rules.rs`；`play/lobby.rs`；`plugins/instance.rs` |
| r1 已有 | `EditRegion`/`player_can_break`/`player_can_place`/`RegisterEditRegion`；`switch_dimension_at_for` 跨维度与 void 区块；`ExternalAction::EntityUpsert/Move/Remove`；`v4-compat/src/plugins/instance.rs` |
| r1 缺失 | 无动态世界创建/销毁与模板复制、无刷怪区域状态机、无自然刷怪开关、无领地查询 API（Dominion 等价）、无活塞/爆炸/生长保护判定、无方块变更增量台账 |
| 需要的变更 | `ExternalAction::{CreateDimension,DestroyDimension,RegisterSpawnZone,SetNaturalSpawn,RegisterProtection}`；`ExternalEvent::{EntitySpawn,EntityDeath,PistonMove,Explosion}`；`EditRegion` 扩展为支持"权限矩阵 + 领地优先级 + 台账回滚" |

### G8 展示实体 / 自定义模型

| 维度 | 内容 |
|---|---|
| v4 参考实现 | `entities/manager.rs::{spawn_packets_for_view,managed_entity_view_packets,update_look_at_npcs}`；`play/geyser.rs::{apply_custom_payload,form_packet}` |
| r1 已有 | `EntityUpsert` 可指定 `entity_type`（经 `qexed_translate` 映射到目标协议实体 ID，T31.6 已修复跨协议映射）；`display_name` 字段已存在 |
| r1 缺失 | 无 ArmorStand/TextDisplay/ItemDisplay/BlockDisplay 的姿势/物品/方块/透明度/朝向细分控制；无 `@cet_<短名>@<文案>` 模型编码与 Geyser 侧同步；无按 viewer 的可见距离/私有镜像 |
| 需要的变更 | `EntityUpsert` 扩展 `model_id/display_text/visible/equipment/pose/view_range/viewer_uuid`；新增 `ExternalAction::EntitySetDisplay` 与 `ExternalEvent::EntityInteract` 细分；`qexed_translate` 增补展示实体相关属性投影（如 1.8/低版本降级为盔甲架） |

### G9 基岩表单 / 权限 / 聊天 / 音频

| 维度 | 内容 |
|---|---|
| v4 参考实现 | `play/menus.rs::{bedrock_form,action_for_bedrock_form_response,is_bedrock_menu_form_id}`；`play/geyser.rs::{mark_floodgate_player,form_packet,player_info}`；`play/chat.rs::{handle_chat_command,apply_plugin_action}`；`permissions.rs::{can_run_command,check}`；`commands.rs::{command_tree_for,visible_commands,permission_node}`；`play/gameplay/sounds.rs::play_at` |
| r1 已有 | `ExternalEvent::{Chat,Command}`、`ExternalAction::{SystemMessage,OpenMenu,BossBar}`；`payload.rs` 已有 `BedrockFormResponsePayload`、`GeyserPlayerInfo*`、`floodgate` 标记；`v4-compat` 已有 `emit_bedrock_form_response`、`apply_sound` |
| r1 缺失 | 无权限节点系统（命令按声明过滤，无 `permission` 字段校验）；无聊天频道/格式/跨服；无音效播放动作与 `Sound` 事件派发；`actions_from` 丢弃 `PlayerAction::SendBedrockForm` 与 `SpawnProjectile`；无基岩表单下发包与响应派发 |
| 需要的变更 | `ExternalAction` 增补 `PlaySound`/`SendBedrockForm`/`SetChatChannel`/`SendTitle`/`SendActionBar`；`ExternalEvent` 增补 `BedrockFormResponse`/`Sound`；`PluginCommandDefinition` 增补 `permission`；`world.rs` 接入 `custom_payload` 双向收发 |

### G10 客户端 ModSDK 通道（`pyrpc`）——横切底座

| 维度 | 内容 |
|---|---|
| Java 侧事实 | `pyrpc` 使用 `floodgate:netease` 通道，MessagePack + 可选 zlib；`ModEventC2S` 上行，S2C 事件下发；rpg1 源码中出现约 90 个 `qexed_*` 事件名（如 `qexed_hudinfo`、`qexed_nameplate`、`qexed_quest_list`、`qexed_bgm`、`qexed_boss_*`、`qexed_wraith_*`、`qexed_daoshi_*`、`qexed_mail_*`、`qexed_pass_*`、`qexed_vending_*`、`qexed_zeroauth_*`） |
| r1 已有 | `codec.rs::custom_payload_payload/parse_custom_payload` 与 `qexed_translate` 已支持自定义负载的出站/旧协议投影；`world.rs` 出站已用于 `BungeeCord` 连接 |
| r1 缺失 | `handle_inbound` **不处理入站 `custom_payload`**；无 `ExternalEvent::PluginMessage`/`ExternalAction::SendPluginMessage`，因此所有 `qexed_*` 客户端协议均无法透传 |
| 需要的变更 | `world.rs` 解析入站 `minecraft:custom_payload` → `ExternalEvent::PluginMessage{channel,data}`；`ExternalAction::SendPluginMessage{channel,data}` 定向下发；`v4-compat` 提供 MessagePack/zlib 编解码服务（或独立 pyrpc 兼容进程插件）。**该通道不依赖 JVM，是还原 rpg1 客户端观感的唯一可行路径** |

---

## 3. `v4-compat` 与宿主派发的差距（核心缺口清单）

> **时点说明**：本节主体基于只读分析开始时的宿主快照（`ExternalEvent` 15 类、宿主实际派发 12 类、`ExternalAction` 19 项）。分析期间主会话已并行推进 S33.2.1，在 `bridge.rs` 新增 `ExternalAction::EntityAttackResult`、`ExternalEvent::PlayerAttack` 字段扩展，并在 `world.rs` 增加 `PlayerAttack`/`BlockBreak`/`PlayerDeath` 派发点与 `EntityRecord.health`。因此下表中"未派发"条目应理解为**分析基线差距**，落地状态以当前代码为准；剩余真正缺口（受管实体死亡移除广播、属性系统、物品组件、全部 3.3 节事件等）依然成立。

### 3.1 三层事件口径对照（分析基线 / 并行进展）

| 层级 | 定义位置 | 数量 | 说明 |
|---|---|---|---|
| v4 插件事件枚举 | `crates/plugin/qexed_plugin_api/src/event.rs::PluginEvent::ALL` | **42** | 全部已移植到 r1，WASM SDK 可声明/响应 |
| v4-compat `PluginManager` 方法 | `plugins/v4-compat/src/plugins/mod.rs` | **~40** | `emit_*`/`apply_*`/`handle_*`/`query_*` 基本齐备 |
| 中性桥 `ExternalEvent` | `crates/plugin/qexed_plugin_api/src/bridge.rs` | **15** | 基线 15 类；`PlayerAttack` 已扩展目标/武器/伤害字段 |
| `qexed_play_world` 实际派发 | `crates/status/qexed_play_world/src/world.rs` | **12 → 15** | 基线 12 类；S33.2.1 并行补齐 `BlockBreak`/`PlayerDeath`/`PlayerAttack` |
| 中性桥 `ExternalAction` | `bridge.rs` | **19 → 20** | 基线 19 项；新增 `EntityAttackResult{cancel,damage,knockback,fire_ticks}` |
| `qexed_play_world` 落地 | `world.rs::apply_external_action` | **19/20（含 2 项受限）** | 世界编辑/实体管理/菜单/BossBar/传送/跨服已落地；`SetTitle` 退化为聊天、`GiveItem` 忽略 name/lore |

### 3.2 `ExternalEvent` 基线未派发、S33.2.1 并行补齐的 3 类

| 事件 | 定义处 | `v4-compat` 处理 | 宿主缺口 | 对应 rpg1 插件 |
|---|---|---|---|---|
| `BlockBreak` | `bridge.rs:52` | 归入 `handle_player_block_interact` | `apply_break`（`world.rs:1444`）与 `handle_player_action_for`（`action=0/3`）均无派发点；需破坏前判定 cancel、破坏后派发 | `QexedSignGuard`、`QexedMonitor`、`QexedBlockView`、`NoAdvancement`、任务进度 |
| `PlayerDeath` | `bridge.rs:70` | `handle_player_death`（支持 `cancel`） | `prepare_survival_sync`（`world.rs:1404`）直接发 `player_combat_kill`，未派发、不支持取消/复活钩子 | `QexedRpgEncounter`、`QexedStory`、`QexedWraith`、`QexedPass` |
| `PlayerAttack` | `bridge.rs:71` | `apply_player_attack`（`bridge.rs:537` 但字段全占位且**丢弃 response 的 cancel/damage/knockback/fire_ticks**） | `handle_attack_for`（`world.rs:2261`）只转发 `NpcInteract`；无受管实体血量/死亡、无攻击伤害链 | `QexedElement`、`LevelStats`、`MobStack`、`QexedDaoshi`、`QexedHolyGuard`、`QexedWraith`、`QexedRpgEncounter`、`QexedSoulBanner` |

### 3.3 `PluginEvent` 已实现/调度但 `qexed_play_world` 完全无入口（重点差距）

> 以下事件在 `v4-compat/src/plugins/mod.rs` 有对应 `apply_*`/`handle_*`/`emit_*` 方法，在 `qexed_plugin_api/src/payload.rs` 有完整 wire 类型，但宿主 `qexed_play_world` **既不派发 `ExternalEvent`，也不应用返回结果**。

| PluginEvent | `v4-compat` 方法 | 关键 payload | v4 调用点 | r1 宿主缺口 | 依赖的 rpg1 能力 |
|---|---|---|---|---|---|
| `PlayerAttack` | `apply_player_attack` | `PlayerAttackQuery/Response` | `play/gameplay/combat.rs::attack_entity` | 见 3.2（且桥接丢结果） | 全部战斗/Boss/元素插件 |
| `EntityAiTick` | `handle_entity_ai_tick` | `EntityAiTickQuery/Response(EntityAiOperation)` | `entities/manager.rs:7635` | 无实体 tick 驱动与 operation 落地 | `QexedDaoshi`、`QexedHolyGuard`、`QexedWraith` |
| `CustomEntities` | `custom_entities` | `CustomEntityDefinition` | `connection/context.rs:164::register_custom_entities` | 未注册自定义实体类型到注册表/客户端 | `QexedRpgEncounter`、`QexedDaoshi`、`QexedWraith` |
| `Placeholders` | `placeholder_replacements` | `PlaceholderQuery/Response` | `placeholders.rs::format_placeholders` | 无占位符格式化入口 | `chat`、`hudinfo`、`nameplate` |
| `BlockDrops` | `apply_block_drops` | `BlockDropQuery/Response` | `play/mining.rs:364` | `apply_break` 硬编码 `drop_item_for_block_state` | `Limiter`、任务/副本掉落 |
| `MiningSpeed` | `apply_mining_speed` | `MiningSpeedQuery/Response` | `play/mining.rs:308` | `PendingDig` 使用 `block_hardness` 固定值 | 工具/等级挖速玩法 |
| `ItemDurability` | `apply_item_durability` | `ItemDurabilityQuery/Response` | `play/gameplay/durability.rs::damage_item` | `ItemStack` 无耐久字段 | `QexedSoulBanner`、`QexedElement` |
| `CraftingRecipe` | `apply_crafting_recipe` | `CraftingRecipeQuery/Response` | `play/gameplay/crafting.rs:338,388` | 无合成系统 | `QexedStory`(smith)、`QexedMonitor`、`QexedVending` |
| `CraftItem` | `handle_craft_item` | `CraftItemQuery/Response` | `play/gameplay/crafting.rs:131,221` | 同上 | 同上 |
| `EnchantingOptions` | `apply_enchanting_options` | `EnchantingQuery/Response` | `play/gameplay/enchanting.rs:337` | 无附魔台 | `QexedElement`、`QexedSoulBanner` |
| `FurnaceRecipe` / `FurnaceTick` | `apply_furnace_recipe` / `emit_furnace_tick` | `FurnaceRecipe*`/`FurnaceTickPayload` | `play/gameplay/furnace.rs:234` | 无熔炉方块实体 | `Limiter`、`QexedWiki` |
| `PotionEffectTick` | `apply_potion_effect_tick` | `PotionEffectTickQuery/Response` | `play/gameplay/effects.rs:121` | 无药水效果运行时 | `QexedElement`、`QexedDaoshi`、`QexedWraith` |
| `PlayerItemPickup` | `handle_player_item_pickup` | `PlayerItemPickupQuery/Response` | `play.rs:11415` | 无掉落物实体 | `Limiter`、`MobStack` |
| `PlayerUseItem` | `handle_player_use_item` | `PlayerUseItemPayload` | `play.rs:7398` | 仅 `UseItemOn` 右键方块，缺空中使用/消耗品 | `QexedElement`、`QexedSoulBanner` |
| `ProjectileHitPlayer` | `handle_projectile_hit_player` | `ProjectileHitPlayerPayload` | `play.rs:1397` | 无弹射物系统 | `QexedElement`、`MobStack`、`QexedDaoshi` |
| `PlayerOxygenTick` | `apply_player_oxygen` | `PlayerOxygenTickQuery/Response` | `play/gameplay/oxygen.rs:75` | 无氧气数值 | 水下副本/场景 |
| `Sound` | `apply_sound` | `SoundPayload/Response` | `play/gameplay/sounds.rs:32` | 无音效派发；客户端音频走 pyrpc | `QexedBgm`、`QexedWraith` |
| `AdvancementGrant` | `apply_advancement_grant` | `AdvancementGrantQuery/Response` | `play/gameplay/advancements.rs:83` | 无进度系统 | `NoAdvancement` |
| `PlayerDeath` | `handle_player_death` | `PlayerDeathQuery/Response` | `play.rs:4672,5006` | 见 3.2 | 剧情/Boss/战令 |
| `BedrockFormResponse` | `emit_bedrock_form_response` | `BedrockFormResponsePayload` | `play.rs:1659` | 无基岩表单下发与响应派发 | `QexedCore`、`QexedWiki`、`Dominion` |
| `Pathfinding` | `find_path`（`v4-compat/src/bridge.rs`） | `PathfindingQuery/Response` | `play/pathfinding.rs` | 无寻路服务暴露给 NPC | `npc`、`Navigation` |
| `PlayerInput` / `ClickDetected` | `handle_player_input` / `emit_click_detected` | `PlayerInputPayload`/`ClickDetectedPayload` | `play.rs:7313,5988` | `ContainerClick` 仅转发 `ClickDetected`，无输入位图 | `InventoryLock`、`QexedVending` |

### 3.4 `ExternalAction` 落地缺口与查询能力缺口

- `SetTitle` → 目前仅 `Self::system_msg(out, &text)`（`world.rs:2746`），需真实 `minecraft:set_title_text/subtitle/title_animation/clear_titles` 包。
- `GiveItem` → 忽略 `name`/`lore`（`world.rs:2705`），需物品组件模型支持（G3）。
- `actions_from` 中 `PlayerAction::SpawnProjectile`、`PlayerAction::SendBedrockForm` 直接映射为 `None`（`v4-compat/src/bridge.rs:331`）。
- 无 `ExternalAction::SetHealth/SetAttribute/AddPotionEffect/SendPluginMessage/PlaySound/SetActionBar/SetScoreboard/EntitySetDisplay/BatchSetBlocks`。
- 无宿主侧 "定时器/调度器" 暴露给插件：Java 插件大量依赖 `runTaskTimer`，`ExternalEvent::PlayerTick{tick}` 是现有唯一周期驱动，但无任意周期/延迟任务注册与取消能力。

---

## 4. 分阶段路线图（按 rpg1 插件依赖顺序）

> 估算单位为「人日」，仅作粗粒度排期参考（含宿主改造 + 中性协议 + v4-compat 桥接 + 单元测试），不含客户端 ModSDK 开发。

### P0 — 基础平台能力（必须最先做，约 15–25 人日，风险中）

| 宿主/API 能力 | 用户可感知的插件/玩法 | 可验证方式 | 风险 |
|---|---|---|---|
| **P0-1 完整 PlayerAttack 事件链 + 受管实体运行时血量/死亡广播**：`world.rs` 派发 `PlayerAttack` 并应用 `cancel/damage/knockback/fire_ticks`；`EntityRecord` 增 `hp/max_hp/fire_ticks`；攻击广播受击/死亡与掉落（对应 T33.2.1） | 所有近战/远程战斗、`QexedRpgEncounter` 四守卫、Boss 基础受击 | 协议帧注入单测（攻击受管实体→插件改伤害→实体 HP 下降→死亡移除广播）；`v4-compat` 单测验证 response 不再丢弃 | 中：实体 ID 与玩家 ID 区分、跨维度攻击 |
| **P0-2 `BlockBreak`/`PlayerDeath` 派发 + `MiningSpeed`/`BlockDrops` 宿主挂接**：`apply_break` 破坏前可取消、破坏后派发；`prepare_survival_sync` 支持死亡取消/自定义消息 | `QexedSignGuard`、`QexedMonitor`、`NoAdvancement`、任务击杀/挖掘进度 | `qexed_play_world` 事件注入单测 + `BlockBreak` 取消回滚帧断言 | 低 |
| **P0-3 命名空间持久化 KV（PDC 等价）+ 实体/玩家属性模型**：`EntityMeta{key,int/float/string}`、`EntityAttributes{max_hp,attack,knockback,speed}`、`SetHealth/SetAttribute` 动作 | `EntityLevel`、`LevelStats`、`SpawnLevel`、`hudinfo` 状态、`join_shield` | 序列化往返 + 属性同步包单测；跨 tick 存档恢复测试 | 中：需兼容现有 player_data NBT |
| **P0-4 物品扩展数据与真实表现动作**：`ItemStack` 增 `display_name/lore/enchantments/plugin_enchantments/custom_model_data/damage`；`GiveItem` 生效；`SetTitle` 改为真 Title 包；`SetActionBar` | `EntityModel`、`QexedElement` 附魔展示、`QexedSoulBanner`、`InventoryLock` | 背包帧断言 + 标题/ActionBar 包注入单测 | 中：协议代际 Title 布局差异 |
| **P0-5 通用 `custom_payload` 双向通道 + 定时器服务**：`PluginMessage{channel,data}` 事件/动作；`qexed:entity_meta`、`floodgate:netease`、`floodgate:form` 透传；插件 tick 调度 | `pyrpc`、`hudinfo`、`QexedBgm`、`QexedCore` 表单、`QexedZeroAuth` | 入/出站 `custom_payload` 帧注入测试；MessagePack+zlib 编解码单测；Docker 隔离端到端 | 中高：NetEase 客户端无法在通用 Docker 复现，仅做协议注入 |

### P1 — 战斗/等级/属性/元素/Boss（约 25–40 人日，风险高）

| 宿主/API 能力 | 用户可感知的插件/玩法 | 可验证方式 | 风险 |
|---|---|---|---|
| `EntityAiTick` 驱动 + `CustomEntities` 注册 + `EntityAiOperation` 落地；`EntitySetDisplay`/`EntitySetAttributes`/`SpawnProjectile` | `QexedDaoshi`、`QexedHolyGuard`、`QexedWraith`、`QexedRpgEncounter`、`QexedSoulBanner` | 自定义实体生成→AI tick 返回 `MoveDelta/LookAt`→运动包断言；Boss 技能序列单测 | 高：逐实体跨进程调用性能，需批量聚合/兴趣过滤 |
| 药水效果运行时 + `PotionEffectTick` + 氧气 + 食物/虚拟饥饿池 + 经验/等级上限拦截 | `QexedElement`（DOT/反应/破盾）、`LevelStats`、`Limiter`、`MobStack`、`QexedJoinShield` | 伤害公式与元素反应表驱动单测；效果到期/叠加测试 | 高：元素反应与伤害优先级语义复杂 |
| 展示实体（ArmorStand/TextDisplay/ItemDisplay + `@cet_` 模型元数据）与 `nameplate` 施法条/血条同步 | `QexedScene` 悬浮字、`EntityModel`、`nameplate`(可选)、`QexedDaoshi` 变身 | 展示实体生成/销毁包与按 viewer 可见性单测 | 中：低协议版本降级 |

### P2 — 经济/任务/公会/副本/场景/商店（约 30–50 人日，风险中高）

| 宿主/API 能力 | 用户可感知的插件/玩法 | 可验证方式 | 风险 |
|---|---|---|---|
| 持久化服务（SQL/Redis/KV/PubSub/会话锁）与跨服事件总线；经济账本；`Sync` 完整背包序列化 | `Database`、`Money`、`Task`、`Guild`、`Mail`、`Sync`、`QexedPass` | 存储服务契约测试、并发锁与幂等测试；Docker 内 SQLite/Redis 集成测试 | 中：跨服需代理协同 |
| 动态世界/实例池 + 模板复制 + 方块变更台账 + 刷怪区域状态机 + 自然刷怪开关 | `QexedInstance`、`QexedSpawner`、`QexedScene`、`SpawnLevel`、`QexedStory` | 实例创建/释放/还原单测；分阶段刷怪计数断言 | 高：世界卸载与区块流送耦合 |
| 真实容器/方块实体（箱子、熔炉、告示牌、头颅）+ 合成/熔炉/附魔 + 掉落物实体 + `CraftingRecipe`/`CraftItem`/`Furnace*`/`EnchantingOptions`/`ItemDurability`/`PlayerItemPickup`/`PlayerUseItem` | `QexedStory`(smith)、`QexedVending`、`QexedSignGuard`、`QexedMonitor`、`QexedWiki` | 配方树与熔炉 tick 单测；告示牌/成书索引测试；掉落物拾取帧测试 | 高：工作量最大，可与 v4 参考实现逐函数移植对照 |
| 客户端业务通道（`qexed_quest_*`、`qexed_mail_*`、`qexed_pass_*`、`qexed_vending_*`、`qexed_boss_*`） | `Task`、`Mail`、`QexedPass`、`QexedVending`、Boss HUD | 事件名/字段 schema 快照测试（协议帧注入） | 中：客户端 ModSDK 不在本仓库 |

### P3 — 世界保护/红石/权限/聊天/运维（约 20–35 人日，风险中）

| 宿主/API 能力 | 用户可感知的插件/玩法 | 可验证方式 | 风险 |
|---|---|---|---|
| 领地权限矩阵 + 全事件保护（活塞/爆炸/生长/流体/方块物理）+ `PistonMove`/`RedstoneUpdate` | `Dominion`、`DominionFreeze`、`PistonGuard`、`QexedSignGuard` | 保护拒绝帧回滚、活塞链阈值拦截单测 | 中：Dominion 为第三方，仅能等价替代 |
| 每玩家虚拟方块覆盖 + 批量世界编辑 API | `QexedBlockView`、`QexedInstance` 导入 | 定向 `block_update` 覆盖与 `LOGICAL` 交互模式单测 | 中 |
| 权限节点 + 命令树权限 + 聊天频道/跨服 + 音效/进度控制 | `LuckPerms`、`chat`/`QexedChatGame`/`QexedChatGlobal`、`guild`、`NoAdvancement`、`QexedBgm`、`QexedWiki` | 权限拒绝命令、频道过滤、进度取消单测 | 低中 |
| 监控/诊断/表单访问 | `QexedMonitor`、`QexedWiki`、`QexedCore` | HTTP 皮肤服务与表单响应帧测试 | 低 |

---

## 5. 建议第一批 3–5 个具体实现项

> 与 `.opencode/todo.md` **S33.2.1** 直接对齐；全部只改 r1 宿主/API/v4-compat，测试在 Docker 隔离环境执行。

### 项 1：完整 `PlayerAttack` 事件链 + 受管实体运行时血量与死亡广播（最高优先）

- **涉及文件**（S33.2.1 已部分并行落地，以下为完整闭环所需的补齐项）：
  - `crates/plugin/qexed_plugin_api/src/bridge.rs`（已增 `ExternalAction::EntityAttackResult` 与 `PlayerAttack` 扩展字段；仍可增 `EntitySetHealth`/`EntityDamage`/`EntityKnockback`/`EntitySetFireTicks` 统一语义）
  - `crates/status/qexed_play_world/src/world.rs`（已增 `EntityRecord.health` 与 `PlayerAttack` 派发点；需补齐受管实体 HP 归零时的死亡移除广播、掉落与 `EntityDeath` 事件，并让 `EntityAttackResult` 的 `cancel/damage/knockback/fire_ticks` 全部生效）
  - `crates/status/qexed_play_world/src/codec.rs`（受击动画/实体元数据/击退包构造或复用现有投影）
  - `plugins/v4-compat/src/bridge.rs`（`PlayerAttack` 分支填充真实 `target_entity_id/target_uuid/weapon/damage`；将 `apply_player_attack` 的 `PlayerAttackResponse` 映射为 `EntityAttackResult`，不再丢弃 4 个结果字段）
- **验收测试**：`qexed_play_world` 单测注入攻击受管实体→插件改 `damage`→断言实体 HP 与死亡移除广播；`cancel=true` 断言 HP 不变；`v4-compat` 单测断言 `PlayerAttackResponse` 的 4 个字段均产生效果；Docker `cargo test -p qexed_play_world -p qexed_v4_compat --locked`。

### 项 2：`BlockBreak`/`PlayerDeath` 派发与 `MiningSpeed`/`BlockDrops` 挂接

- **涉及文件**：
  - `crates/plugin/qexed_plugin_api/src/bridge.rs`（`ExternalEvent` 增补/复用 `BlockBreak`、`PlayerDeath`、`MiningSpeed`、`BlockDrops`；`ExternalAction` 增 `SetHealth`）
  - `crates/status/qexed_play_world/src/world.rs`（`apply_break` 破坏前派发可取消事件、破坏后通知；`PendingDig` 使用插件速度；`prepare_survival_sync` 派发 `PlayerDeath` 并支持 `cancel` 与自定义死亡消息）
  - `plugins/v4-compat/src/bridge.rs`（把四类事件映射至 `apply_mining_speed`/`apply_block_drops`/`handle_player_death`）
- **验收测试**：破坏事件 cancel 时断言 `block_update` 回滚帧与无掉落；`BlockDrops` 替换掉落物断言；死亡 cancel 断言无 `player_combat_kill`；Docker `cargo test -p qexed_play_world --locked`。

### 项 3：实体/玩家命名空间 KV 与属性模型（PDC 等价）

- **涉及文件**：
  - `crates/plugin/qexed_plugin_api/src/bridge.rs`（`ExternalAction::{SetEntityMeta,SetPlayerMeta,SetAttribute}`、`ExternalEvent` 元数据同步）
  - `crates/status/qexed_play_world/src/world.rs` / `player.rs`（`EntityRecord` 增 `meta: BTreeMap<String, ...>` 与属性；`PlayerSession` 增持久化 KV；`player_data_to_nbt`/`apply_player_data` 保持兼容）
  - `plugins/v4-compat/src/bridge.rs`（动作透传）
- **验收测试**：`entity_level` 语义模拟：设置等级→存档→重载→等级恢复；`level_stats` 语义模拟：`max_health` 提升后 `set_health_payload_values` 正确；Docker 单测 + 序列化往返。

### 项 4：物品扩展数据 + `SetTitle`/`SetActionBar` 真实表现包

- **涉及文件**：
  - `crates/status/qexed_play_world/src/player.rs`（`ItemStack` 扩展字段与 `Inventory` 同步编码）
  - `crates/status/qexed_play_world/src/world.rs`（`GiveItem` 应用 name/lore/附魔/自定义模型数据；`SetTitle` 从 `system_msg` 改为真实 Title/ActionBar 包）
  - `crates/status/qexed_play_world/src/codec.rs`（Title/ActionBar 载荷构造，遵循现有 779 协议布局）
- **验收测试**：`GiveItem` 后 `container_set_content` 断言名称/附魔；Title 包注入断言文本；Docker `cargo test -p qexed_play_world --locked`。

### 项 5：通用 `custom_payload` 双向通道与 Docker 隔离测试基线

- **涉及文件**：
  - `crates/plugin/qexed_plugin_api/src/bridge.rs`（`ExternalEvent::PluginMessage{channel,data}`、`ExternalAction::SendPluginMessage{channel,data,viewer}`）
  - `crates/status/qexed_play_world/src/world.rs`（`handle_inbound` 解析入站 `minecraft:custom_payload` 并派发；出站下发，兼容 `qexed_translate` 投影）
  - `plugins/v4-compat/src/bridge.rs`（注册 MessagePack/zlib 编解码服务或转发到 pyrpc 兼容进程插件）
- **验收测试**：注入 `floodgate:netease` 入站帧→插件回 `SendPluginMessage`→断言出站帧通道与字节一致；`qexed:entity_meta` 广播断言；Docker `cargo test -p qexed_play_world -p qexed_v4_compat -p qexed_translate --locked`，**不启动/重启 5 服、不操控桌面或游戏窗口**。

---

## 6. 关键假设与风险登记

| 项 | 说明 |
|---|---|
| 假设 A | 不实现 Bukkit/Paper JVM 桥；rpg1 Java 插件按能力等价重写为 qexed 原生/Rust/WASM/进程插件，不直接加载 `.jar` |
| 假设 B | 客户端仍为 NetEase 版基岩 + Geyser/Floodgate 定制链路；`pyrpc` 的 `floodgate:netease` 通道在 r1 由 `minecraft:custom_payload` 等价承载，需代理侧配合透传 |
| 假设 C | `nameplate`/`npc` 源码虽在 `E:\浅屿闲游\源码` 但不在 rpg1 的 46 jar，其能力作为依赖接口按可选优先级实现 |
| 风险 R1 | `EntityAiTick`/`PlayerTick` 逐实体跨进程调用在万怪规模会成为瓶颈；必须采用批量事件与兴趣过滤（对齐 `plugin-system-design.md` 批量 ABI 原则） |
| 风险 R2 | `QexedElement`/`QexedDaoshi`/`QexedWraith` 的技能/反应/阶段状态机与 Java 私有配置深度耦合，等价重写工作量大，建议先做数据驱动配置表再迁逻辑 |
| 风险 R3 | 第三方 `Dominion`/`LuckPerms`/`floodgate` 无源码级等价 API，需以宿主原生权限/领地/表单能力替代，可能与现有领地存档不兼容 |
| 风险 R4 | 无 NetEase 客户端时无法对 `qexed_*` 客户端 UI 做视觉端到端验证；采用协议帧 schema 快照 + Docker 集成测试兜底 |
