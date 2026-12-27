# qexed 服务端完整度对标 Pumpkin / Paper / Folia 长期路线图

> 文档状态：只读分析产出（对应 `.opencode/todo.md` M35 / T35.1 / S35.1.1）。
> 日期：2026-12-27。本文只做现状盘点、差距矩阵、阶段路线与决策登记，**不改动代码、不运行编译/服务器、不触碰运行中的 5 服与用户游戏窗口**。
> 权威基线：`E:\code\qexed_r1` 工作区源码 + `.opencode/todo.md` + `.opencode/sync-issues.md` + 既有三份分析文档。

## 参考源码可见性（先核实、再引用）

| 对标对象 | 本地可见内容 | 使用口径 |
|---|---|---|
| **Pumpkin** | `E:\code\pumpkin-sparse`（稀疏检出 9 个 crate：`pumpkin-codecs/config/data/datafix/nbt/util/world/worldgen-api/worldgen-math`，以及根 `AGENTS.md`、`crates/pumpkin-world/AGENTS.md`）；`%TEMP%\opencode\pumpkin\`（此前 v0.2.1 快照的 `plugin.wit`/`event.wit`/`world.wit`/`entity.wit`/`command.wit`/`context.wit`/`scheduler.wit`/`ipc.wit` 与 `pumpkin-core` 插件加载/权限/事件分发源码摘录）；`E:\code\pumpkin-upstream` 仅剩 `.git` 且 `HEAD` 损坏、无工作树 | 架构结论以 `pumpkin-sparse/AGENTS.md` 与 `.opencode/docs/plugin-system-design.md` §17.2（已核验的 v0.2.1 解剖）为准；未检出的 `pumpkin-core` 全量源码不虚构路径 |
| **Paper** | `E:\code\paper-fork-qyxy\paper`（`mcVersion=26.3`，含 `paper-api/`、`paper-server/`、`paper-generator/` 等完整目录）；`E:\code\paper-qmzy\Paper-archive`（1429 个 `.patch`）；`E:\code\paper` 空目录 | 以 26.3 目录与公开 Paper 优化清单为对标；`paper-api/.../threadedregions/scheduler/` 与 `paper-server/.../threadedregions/scheduler/FallbackRegionScheduler.java` 可直接核验 |
| **Folia** | `E:\code\codes\地下世界服务器\Folia`（`version=1.21.8-R0.1-SNAPSHOT`，`folia-api/paper-patches/features/0002-Region-scheduler-API.patch`、`0003-Require-plugins-to-be-explicitly-marked-as-Folia-sup.patch`、`0004-Add-TPS-From-Region.patch`；`folia-server/paper-patches/features/0001-Region-Threading-Base.patch`、`0005-Region-profiler.patch`、`0006-Add-watchdog-thread.patch`、`0007-Add-TPS-From-Region.patch`；`folia-server/src/minecraft/java/io/papermc/paper/threadedregions/{ThreadedRegionizer,TickRegionScheduler,RegionizedServer,RegionizedTaskQueue,RegionizedWorldData,FoliaWatchdogThread}.java`） | 本地**有源码**；具体区域化调度与 API 约束按上述文件核实；论文级的 region 边界算法细节若未在所读文件中确认，标注「公开架构/待核实」 |
| **v4 参考** | `E:\code\qexed-v4-merge\crates\qexed\src`（`entities/`、`play/gameplay/{combat,crafting,durability,effects,enchanting,furnace,items,oxygen,redstone,sounds,advancements}.rs`、`world/`、`plugins/`、`permissions/`、`placeholders/`、`registry_sync/`、`resource_pack/`） | 仅作功能语义与迁移范围参考；v4 为 GPL 系实现，**不得复制源码** |

---

## 0. 结论先行

1. **qexed 已经不是"只有协议壳"的早期项目**：54 协议测试矩阵（34 官方映射 + 20 社区 Yarn 映射无头原版客户端 54/54 进服）、779/777 原生 Play 世界、方块放置/破坏、流式区块、基础生存与物品、三维度 + 自定义维度、T0 内核/插件系统/Core SDK 批量 ABI、T0 `qexed.world.vanilla` 与 `qexed.world.pumpkin`、T1 `qexed_native_abi` + `qexed_plugin::native`（代码已落地、M34 验收中）、Process 进程桥与 v4-compat WASM 进程宿主、Velocity modern forwarding + RCON + `server.properties` 均已存在。
2. **与 Pumpkin/Paper/Folia 的真正差距集中在三处**：① **原版玩法纵深**（合成/熔炉/附魔/铁砧/酿造/药水/红石/流体/随机刻/方块实体/容器/实体 AI 与寻路/掉落/投射物，多数为"未实现"或"v4 参考存在但 r1 未移植"）；② **插件生态兼容性**（SI-1：144 个 Paper jar / 57 个插件名迁移 0 个，T3 JVM 桥缺失）；③ **并发与规模**（`qexed_kernel::Scheduler` 为 6 阶段顺序执行、无 rayon；`PlayWorld` 全局 `Mutex` 区块缓存 + 单后台 worker + 同步全量 NBT/`.mca` 重写 + 同步跨进程事件；无 Folia 式区域所有权与线程模型）。
3. **性能"纸面达标"与"真服达标"必须分开**：`qexed_bench all --strict` 已给出 10k 僵尸 p99 0.596 ms、100k 活跃熔炉 p99 1.047 ms、RawId 查表 3.26 ns 等数据（`.opencode/docs/plugin-system-design.md` §20.4），但这是 Core SDK 数据切片基准，**尚未接入 PlayWorld 真实 tick/网络/持久化链路**（§20.6 与 `gtasa-windows-matching-analysis.md` §3.2 已明确指出）。路线图必须先把真实场景基准建起来，再谈对标 Folia/Paper。
4. **P0 最高优先级是"收口已开工项 + 建隔离验收门禁"**：M34 T1 Native、M33 P0 战斗链、M30 T30.4 浅屿闲游切换（SI-1 需决策）与 M31 T31.2 v4 功能还原取舍；每批改动在 `vsc-qexed_r1` Docker 隔离环境（独立 target/cargo volume、`--cpus 4`）跑 `cargo check/test --workspace --locked` + clippy + `qexed_bench --strict` 后再 PR 合并，禁止停/启 5 服或操作桌面。
5. **T3 是决定"媲美 Paper"能否成立的唯一分叉**：57 个 Paper 插件（含 rpg1 43 个自研）靠 Rust 全量重写不现实；建议 **T3 JVM 桥（子进程隔离优先）+ 等价原生 API 分层**，但同时把 T2 统一到"内核直载或 v4-compat 进程桥"以避免双 WASM 宿主长期维护。
6. **Folia 对标应分两阶段**：先实现"区域所有权 + 区域调度器 API + 线程上下文检查"的**语义层**（可被 Paper 兼容插件复用），再在区域单写者前提下做并行 tick；在此之前禁止把共享 `Mutex<HashMap>` 直接多线程化。
7. **许可证边界要在架构层固定**：宿主 MIT（`Cargo.toml` `[workspace.package] license = "MIT"`），`crates/plugin/qexed_plugin_api` 与示例仓库 SDK/API 为 MIT；`plugins/v4-compat` 为 `GPL-3.0-or-later` 独立进程/workspace，**GPL 代码绝不进入宿主 workspace**（M31 S31.1.2 已验证 `cargo tree -p qexed_server` 无 mongodb/wasmtime/mysql_async/redis/rusqlite）。参考 Pumpkin `AGENTS.md` 的许可分层（GPL-3.0 server + MIT/Apache plugin API）。

---

## 1. 对标框架与基线

### 1.1 三方对标关键维度

| 维度 | Pumpkin（Rust） | Paper（Java） | Folia（Java，Paper fork） |
|---|---|---|---|
| 定位/许可 | "从零写的 Rust 原版行为服务端"；server GPL-3.0，plugin API/WIT 为 MIT OR Apache-2.0（`pumpkin-sparse/AGENTS.md`） | 原版机制 + 大规模优化补丁 + Bukkit/Paper 插件事实标准；GPL-3.0/LGPL API | Paper 的区域化多线程分支；`README.md` 明言"不会并入 Paper"，插件兼容预期为 0，需 `folia-supported: true` |
| 协议/版本 | 单版本目标（`CURRENT_MC_VERSION`/`LOWEST_SUPPORTED_MC_VERSION` 见 `pumpkin-data/src/generated/packet.rs`），旧版由插件处理；Bedrock 独立实现进行中 | 跟随最新版本（本地 Paper 26.3），旧版由 ViaVersion 等代理/插件处理 | 本地 1.21.8（`gradle.properties`），依赖 Paper 上游与 ViaVersion |
| 线程模型 | 游戏逻辑同步在 tick 内；网络/磁盘/插件/事件在 Tokio 异步；区块生成与光照在 Rayon；"entity islands" 通过 `GoalReach` reach 报告决定可并行实体（`pumpkin-sparse/AGENTS.md`） | 单主线程 tick + 异步 IO/部分并行世界生成 | **无主线程**：相邻区块组成独立 region，每 region 独立 20 TPS tick 循环在线程池并行；region 间不共享数据、跨区访问必须走 `RegionScheduler`/`EntityScheduler`/`GlobalRegionScheduler`/`AsyncScheduler`（`folia-api/.../0002-Region-scheduler-API.patch`；`folia-server/src/.../threadedregions/`）；推荐 ≥16 核，`/server health` 与 region profiler/watchdog |
| 区块/世界生成 | `pumpkin-world` ticket/level 区块系统（`src/chunk_system/`），数据与常量由 `assets/` 经 `pumpkin-codegen` 生成；`proto_chunk_test` 对照原版区块 dump；Criterion 基准 | 完整原版世界生成/结构/光照/随机刻/方块实体/红石，1429 patch 的优化 | 继承 Paper 世界生成，按 region 拥有 chunk/POI 数据 |
| 实体/AI | `BlockBehaviour`/`ItemBehaviour`/`Goal` 同步调用；Brain/Goal AI + 自然生成 + 载具 + 属性；插件可加自定义 AI goal | 完整原版生物/AI/寻路/战斗/掉落/投射物/载具 | 实体 tick 由所属 region 驱动，跨区移动经 `TeleportUtils` 与任务队列切换所有权 |
| 插件生态 | WASM Component（WIT 48 个 `.wit`、`event.wit` ~290 event record、~300 event-type）+ 原生 `cdylib`（`PLUGIN_API_VERSION`）；`PluginLoader` AOT 缓存、热重载 watcher、能力权限清单、市场/签名元数据 | `org.bukkit.*` + `plugin.yml` + 事件/命令/权限/调度器/配置/计分板/BossBar/PDC/数据包/属性；Vault/PlaceholderAPI 等事实标准 | 同 Bukkit API，但废弃 `BukkitScheduler`，强制区域调度与 `folia-supported` 声明 |
| 运维/观测 | 配置、日志、权限声明、MSPT/性能检查 | `server.properties`/`paper-world-defaults.yml`/`paper-global.yml`、RCON、timings、watchdog、自动保存 | 继承 Paper + region TPS、`/server health`、区域性能剖析、Folia watchdog |
| 对 qexed 的借鉴价值 | **数据驱动原版机制 + WIT 版本化契约 + 能力权限 + 热重载**，但逐事件/逐实体组件调用不适用于 10k 热路径（§17.2） | **完整 Bukkit 语义与市场覆盖面**，是 T3 兼容目标 | **区域所有权 + 区域调度 API + 线程上下文检查**，是 P3 并发目标 |

### 1.2 qexed 当前基线（已实现 / 部分实现 / 未实现）

> 以下均指向 `E:\code\qexed_r1` 内真实可见文件；已有分析文档结论直接引用。

#### 已实现

| 领域 | 现状与文件依据 |
|---|---|
| 协议与网络基座 | `qexed_protocol` 覆盖 `4..=779` 共 54 协议、305 个 `(name, stage, direction)` 组合（`readme.md:19`，复杂包多为 OPAQUE）；`qexed_packet`/`qexed_nbt`/`qexed_packet_id_table`；`qexed_network` VarInt 帧读写、`PacketHook`/`PacketTranslator`；`qexed_door` 入口与 `ConnectionHooks`；`qexed_auth`/`qexed_status`/`qexed_login`/`qexed_configuration`/`qexed_play` 状态机与阶段钩子；`qexed_login/velocity.rs` Velocity modern forwarding 验签；`qexed_rcon` Source RCON；`qexed_properties` + `qexed_server/server_config.rs` Paper 风格配置 |
| 全版本验证工具链 | `qexed_protocol_test`（54 协议自研客户端 + 34 官方映射 + 20 社区 Yarn 无头原版客户端全扫；`--all-versions-parallel --jobs 8` 54/54 且 54 个 headless=Play，见 todo M1–M7）；`crates/protocol/qexed_protocol_test/headless_client/` 含逐版本运行库 |
| 779/777 原生 Play 世界 | `qexed_play_world`：`codec.rs`（779 线格式）、`nbt_chunk.rs`（26.4.1 命名 NBT/DataVersion 5141）、`world.rs`（区块缓存、流式加载/卸载、放置/破坏/攻击/交互/菜单/命令/生存同步）、`player.rs`（`Inventory`/`SurvivalState`/`PendingDig`/玩家 NBT）、`menus.rs`（ChestMenu 配置）、`registry.rs`（779 注册表）、`dimension.rs`（三维度+自定义维度）、`commands.rs`（16 类基础命令）、`external_bridge.rs`；`qexed_play_plugin` 按主版本门控；`qexed_server/tests/play_break_place.rs`、`play_26_3.rs` 真机验证 |
| 世界生成 | `qexed_world`（`generator/`、`density/`、`noise/`、`material/`、`decoration/`、`chunk/`、`region.rs`，内嵌 26.4.1 官方数据包 `/assets/vanilla/data`）；`qexed_world_plugin` T0 默认 `qexed.world.vanilla`；外部进程 `qexed.world.pumpkin`（`E:\code\qexed-pumpkin-worldgen`） |
| 协议投影 | `qexed_translate` 以 779 为权威语义：764..777 稠密映射、区块内容/光照掩码/方块更新/物品/容器/respawn/entity `add_entity`/`teleport_entity` 投影；`crates/status/qexed_translate/data/{764..=777,official,viaversion}` |
| 插件内核与 T0 | `qexed_kernel`（`manifest/service/schedule/event/events/registry/engine/budget/paths/world/plugin`）、`qexed_plugin`（HookRegistry/PluginLoader/PluginManager）、`qexed_sdk_core`（批量 ABI `EntityRecord` 96B/`BlockRecord` 20B、行为槽拍平、熔炉批处理、引擎插槽、远程服务、命令注册表）、`qexed_bench_plugins`、`qexed_plugin_example`、`qexed_world_plugin`、`qexed_play_plugin` |
| T1 Native（M34 代码已落地，待最终验收） | `qexed_native_abi`（`NATIVE_ABI_VERSION=1`，必需/可选导出符号、`NativeHostApi`、两段式输出缓冲）、`qexed_plugin/src/native.rs`（`NativeLoader`/`NativePlugin`/`NativeChunkSource`/`NativeRemoteService`/`NativeEntityBehavior`/不 `dlclose` 策略/预算计时）、`qexed_native_example`、`qexed_plugin/tests/native_plugin.rs` |
| Process 与 v4-compat | `qexed_plugin/src/process.rs`（v1 帧协议 `OP_PING/GENERATE/SHUTDOWN/DESCRIBE/CALL/NOTIFY` + `STATUS_PUSH`、30s 超时与重启）；`plugins/v4-compat`（独立 workspace，wasmtime 48.0.7，GPL-3.0-or-later，29 个 WASM 示例/小游戏，15 字段实体/NPC 控制、经济/存储）；`qexed_plugin_api::bridge::{ExternalEvent,ExternalAction}`（15 类事件 / 20 项动作） |
| 日志与质量门禁 | `qexed_log`（tklog + 禁止 `println!` 守卫）、`.github/workflows/no-println.yml`（Linux 扫描 + Windows clippy）、`clippy.toml`；`crates/log/qexed_log/tests/no_print_macros.rs` |

#### 部分实现

| 领域 | 现状与缺口 |
|---|---|
| 生存与物品 | `player.rs` 有生命/饥饿/饱和/摔落/虚空/自然回复、`ItemStack`/`Inventory`、挖掘计时与按方块硬度掉落；`SetTitle` 退化为 `system_msg`、`GiveItem` 忽略 `name/lore`（`rpg-plugin-capabilities.md` §3.1）；无耐久、附魔、食物效果、药水、经验消耗、物品组件 NBT |
| 实体 | `PlayWorld` 有受管实体 `EntityRecord`（`world.rs:95`）与 `EntityUpsert/Move/Remove`、`EntityAttackResult` 战斗/血量/死亡移除广播（S33.2.1）；但**无独立实体权威层/空间索引/自然生成/原版生物 AI/寻路/掉落物/投射物/载具**（`gtasa-windows-matching-analysis.md` §3.2 第 10 项） |
| 命令/权限/菜单 | `commands.rs` 16 类基础命令 + `qexed_sdk_core/server_command.rs` + `qexed_server/rcon_commands.rs`；`menus.rs` 支持配置化箱子菜单；**无 Brigadier 命令树/权限节点/OP/白名单/封禁/标签补全** |
| 配置/文档/多语言 | `qexed_config`/`qexed_toml`/`qexed_doc`/`qexed_language` 库具备但服务端启动仍以环境变量为主，`qexed_language` 未接入启动日志（`readme.md:15,23`） |
| 基准/观测 | `qexed_bench` 11 项 `STRICT_OK`，但缺区块流式/编码/持久化/PlayWorld/网络压测场景；`PluginBudget` 仅覆盖插件 tick，不覆盖 `qexed_play_world` 每连接路径 |
| CI | 仅 `no-println.yml` + `qqbot-pr-message.yml`；**无 workspace 测试/基准/跨平台/Docker 的 CI 门禁** |

#### 未实现（相对三方对标）

- 原版方块/物品/容器/合成/熔炉（真实方块实体）/附魔/铁砧/酿造/药水效果/红石/流体/随机刻/区块 tick/结构放置/光照引擎。
- 原版生物 AI/寻路/自然生成/掉落物/经验球/投射物/载具；10k 真服实体同步。
- T3 Bukkit/Paper JVM 桥、T2 WASM 内核直载（WASM 仅在独立 `v4-compat` 进程）、T4 脚本、插件签名/市场/热重载 watcher/细粒度权限清单。
- Folia 式区域所有权、区域调度器、线程上下文检查、并行区域 tick。
- 跨服状态同步/RPC（除 `/server` 与 `bungeecord:main` 插件消息、Velocity forwarding）、数据库/缓存服务、自动备份/回滚/崩溃恢复。
- 反作弊、审计、指标导出（Prometheus）、timings/MSPT 看门狗、模糊/压力/回放测试。

### 1.3 既有分析文档结论索引

| 文档 | 核心结论（本路线图直接继承） |
|---|---|
| `.opencode/docs/plugin-system-design.md` | 极小内核 + T0–T4 分层；热路径批量 ABI/扁平函数表、禁止逐实体跨插件调用；双层 SDK（Friendly + Core）+ Bukkit Bridge（§17.4）；Pumpkin WIT 解剖与局限（§17.2）；`qexed_bench` 基线数据（§20.4）；Core SDK 与 PlayWorld 尚未真实打通（§20.6） |
| `.opencode/docs/rpg-plugin-capabilities.md` | rpg1 46 jar/43 自研；`pyrpc` `floodgate:netease` 约 90 个 `qexed_*` 客户端消息通道是观感关键；`v4-compat` 的 42 `PluginEvent` 与宿主 `ExternalEvent` 派发存在结构性落差；P0–P3 分批与第一批 5 项 |
| `.opencode/docs/gtasa-windows-matching-analysis.md` | 11 条瓶颈假设与 P0/P1/P2 优化路线：持久化去同步化、流式调度重做、编码紧凑化、外部事件异步批处理、并发地形生成、实体空间索引、有界广播队列、基准门禁；GTASA GPL-3.0 仅借鉴机制 |
| `.opencode/todo.md` / `.opencode/sync-issues.md` | M30 SI-1（144 jar/57 插件迁移 0，Bukkit 桥缺失）、SI-2（网易基岩客户端未实机验证）、SI-3（PR Bot 凭据缺失）；M31/M33/M34/M35 进行中；每批 Docker 隔离验证、零回归、代码/文档分离提交 PR，不得停/启 5 服 |

---

## 2. 能力差距矩阵

> 标注约定：**[已实现]** / **[部分实现]** / **[未实现]**；验收标准均需在 Docker 隔离环境复现，且以"零回归 + 可量化命令"为准。

### 2.1 协议与网络

| 对标能力（Pumpkin/Paper/Folia） | qexed 现状/缺失 | 目标与验收标准 |
|---|---|---|
| 单版本原生协议 + 多版本兼容（Pumpkin 单版本 + 插件；Paper/ViaVersion 多版本） | **[部分实现]** `qexed_protocol` 54 协议包 ID 表、`qexed_translate` 779 权威 + 764..777 稠密投影；`≤763` 仅有登录/配置/部分 Play 帧与线性跳步，非完整玩法投影 | 779/777 作为主版本完整可玩；764..763 按协议族补齐实体/物品组件/容器/区块/粒子/音效投影；验收：`qexed_protocol_test --all-versions-parallel --jobs 8` 54/54 且 play 阶段关键帧无解码异常；新增每协议族真实无头客户端"放置/破坏/移动/聊天/打开菜单"回归 |
| ≤763 旧协议投影 | **[部分实现]** `steps/protocol_legacy.rs`、`protocol_legacy_play.rs`、`protocol_340.rs`、`protocol_772.rs`、`legacy_mappings.rs` 已覆盖 light masks、区块内容、block_update、entity type/teleport、764 chat/kill；`759..=763` 用官方 codec NBT | 建立"协议 × 玩法帧"覆盖矩阵，逐格标注 VERIFIED/Opaque/缺失；验收：矩阵中 Play 必选帧 100% VERIFIED，OPAQUE 数量逐版本下降并登记上限 |
| Velocity / Geyser / 代理转发 | **[部分实现]** `qexed_login/velocity.rs` modern forwarding 验签 + `bungeecord:main` + `/server` + `qexed_server --test velocity_proxy` 真实 Velocity 3.5 E2E；SI-2 网易基岩客户端未实机验证 | 支持 Velocity modern/Bungee legacy 双模、Geyser/Floodgate 表单与 `floodgate:netease` 双向通道；验收：Velocity→qexed 代理 E2E 通过；`pyrpc` MessagePack+zlib 帧注入回环测试通过；基岩画面级验证需标注环境限制（SI-2） |
| 压缩/加密/KeepAlive/限速 | **[部分实现]** `qexed_auth` RSA-AES/26.4 X25519-HKDF、`qexed_network` 压缩与 `KeepAliveState`（`qexed_play_world/hooks.rs:20`）；无连接级速率限制/慢客户端背压 | 每连接 inbound/outbound 带宽与包频令牌桶、KeepAlive 超时踢出、慢客户端队列上限与断开策略；验收：压测下无 OOM，单连接异常流量不影响其他连接 TPS |
| 资源包/数据包 | **[部分实现]** `qexed_protocol/packets/resource_pack*.rs`、`qexed_configuration/data/779` 与 `qexed_world/assets/vanilla/data` 内嵌；无资源包推送/合并/下载 URL/校验/数据包热重载 | 资源包 `push`/`send` + 多插件资源包合并与 SHA-1 校验；数据包 `/reload` 原子快照切换；验收：真实客户端接受资源包并加载成功，重载失败可回滚 |

### 2.2 核心玩法 / 方块 / 物品 / 容器 / 合成 / 熔炉 / 附魔 / 铁砧 / 酿造 / 药水 / 经验 / 耐久 / 组件 NBT / 方块实体 / 红石 / 流体 / 随机刻 / 区块 tick / 世界生成 / 结构 / 维度 / 光照

| 对标能力 | qexed 现状/缺失 | 目标与验收标准 |
|---|---|---|
| 方块与方块更新管线 | **[部分实现]** 779 `set_block_in`/`block_update`/`block_changed_ack`/高度图重算、编辑区域保护（`EditRegion`）；无邻域方块更新、活塞/重力方块/门/床/植物生长/随机刻/方块 tick 队列 | 建立 `BlockState` 行为表 + 邻域更新队列 + 随机刻/区块 tick 调度；验收：原版对照用例（门/活塞/沙子/火/农作物/树叶腐烂）行为一致，批量编辑 4096 方块 p99 < 10 ms |
| 容器与背包 | **[部分实现]** `Inventory`/`container_click`/`open_screen`/`menus.rs` 配置化箱子菜单；无箱子/漏斗/发射器/熔炉/附魔台/酿造台/村民交易等真实方块实体容器 | 方块实体表 + 统一容器接口 + 漏斗传输与物品移动规则；验收：真实客户端开箱/存取/关闭持久化往返一致，100k 活跃熔炉基准保持 `STRICT_OK` |
| 合成 / 熔炉 / 附魔 / 铁砧 / 酿造 | **[部分实现→主要未实现]** Core SDK `FurnaceBatch` 仅为数据切片基准；`qexed_sdk_core` 无配方/熔炼/附魔/铁砧/酿造逻辑；v4 参考 `play/gameplay/{crafting,furnace,enchanting}.rs` 可借鉴语义 | 数据驱动配方注册（对齐原版 datapack JSON）+ 合成网格判定 + 熔炉燃料/时长/产物 + 附魔台/铁砧/酿造台；验收：用例覆盖 2×2/3×3/熔炉/附魔/铁砧/酿造各 ≥10 条原版配方，失败回滚容器内容 |
| 物品组件 / NBT / 耐久 / 经验 | **[部分实现]** `ItemStack` 基础结构、`GiveItem` 忽略 name/lore（`rpg-plugin-capabilities.md` §3.4）；无 1.20.5+ DataComponents、耐久、附魔属性、经验消耗与附魔修补 | 779 `ItemStack` data components 模型（名称/Lore/附魔/耐久/自定义数据 PDC 等价）+ 经验等级/修补；验收：物品组件 NBT 与原版 codec 逐字段往返，跨 764..777 投影无尾随字节 |
| 药水 / 状态效果 / 食物 / 氧气 | **[部分实现]** `SurvivalState` 生命/饥饿/饱和/回血/星饿/摔落/虚空；无药水效果、食物消耗、氧气、属性修饰 | `StatusEffect` 运行时 + 属性修饰管线 + 食物/氧气数值；验收：`update_mob_effect`/`remove_mob_effect` 真机生效，效果到期与属性还原一致 |
| 红石 / 流体 / 随机刻 / 区块 tick | **[未实现]** `qexed_kernel::engine::{RedstoneEngine,RedstoneMiddleware}`、`qexed_bench_plugins/RedstoneOptimizerPlugin` 为调度契约与基准；无真实红石元件、信号传播、流体流动、随机刻 | 红石计划刻 + 信号传播 + 流体更新队列 + 随机刻/区块 tick 阶段；验收：红石基本电路（中继器/比较器/活塞/观察者）与水流/熔岩用例通过；兼容档与差分/回退可切换（§16） |
| 世界生成 / 结构 / 维度 / 光照 | **[部分实现]** `qexed_world` 官方 26.4.1 数据包驱动地形/密度/噪声/装饰（含 16 类结构资产），三维度 + 自定义维度 void 区块；但流式路径 `PlayWorld::chunk_in` 走 `World::generate_chunk`（仅地形，不执行 `generate_chunks` 装饰，见 `gtasa-windows-matching-analysis.md` §3.2 第 9 项）；无真实光照引擎与结构放置到世界 | 修正装饰语义差异；结构放置/光照引擎（Sky/BlockLight + 光照更新队列）；验收：同 seed 区块与原版 dump 比对（沿用 `pumpkin-world` `proto_chunk_test` 方法论），真机走图无暗区/地形消失，维度切换与持久化往返一致 |

### 2.3 实体系统

| 对标能力 | qexed 现状/缺失 | 目标与验收标准 |
|---|---|---|
| 实体权威层 / 空间索引 / 同步范围 | **[部分实现]** `PlayWorld::EntityRecord` 与 `EntityUpsert/Move/Remove`、`entity_spawn_frames_in` 支持受管实体；无槽位池/代际句柄/16×16 cell 空间索引/tracked 差量同步（`gtasa-windows-matching-analysis.md` §6③） | 独立 `qexed_entity` 模块（SoA 槽位池 + 空间索引 + 每玩家 tracked 集合 + 移动广播合并）；验收：10k 实体真服 tick 与网络发包纳入基准，p99 与发包数有可测阈值 |
| 原版生物 AI / 寻路 / 自然生成 / 战斗 / 掉落 | **[未实现]** `qexed_kernel::engine::{PathPlanner,EntityBehavior,BehaviorTable}` 仅在 Core SDK 数据切片；`qexed_plugin_api::event::PluginEvent` 中 `EntityAiTick`/`BlockDrops`/`MiningSpeed`/`ProjectileHitPlayer` 等宿主无入口（`rpg-plugin-capabilities.md` §3.3） | 数据驱动 AI 目标 + 流场/A* 寻路 + 刷怪规则 + 伤害管线 + 战利品表 + 掉落物/经验球；验收：10k 僵尸同屏 AI+物理在 8 核目标 ≤8–10 ms（设计文档 §0/§5.7）；原版生物基本行为用例通过 |
| 投射物 / 载具 / 自定义实体 | **[部分实现]** 受管实体 `entity_type` 可映射（S31.6.1 跨协议实体映射）；无投射物物理、载具控制、自定义实体注册表与客户端同步 | `CustomEntities` 注册 + 投射物/载具行为 + 779 与旧协议实体映射表；验收：自定义实体注册/生成/交互/移除端到端，`add_entity`/`teleport_entity` 764..777 投影全通过 |

### 2.4 插件运行时与生态

| 层级/能力 | 状态（对照 `plugin-system-design.md` §3/§17.4） | 目标与验收标准 |
|---|---|---|
| T0 静态 Rust | **[已实现]** `qexed_kernel` + `qexed_plugin` + `qexed_sdk_core` + `qexed_world_plugin`/`qexed_play_plugin` | 补齐原版玩法 T0 插件与事件面；验收：默认玩法零 FFI 开销、禁用/回滚无残留 |
| T1 Native cdylib | **[代码实现，M34 验收中]** `qexed_native_abi` v1 + `qexed_plugin::native` + `qexed_native_example` + `tests/native_plugin.rs` | 完成 M34 S34.1.1–3 验收并 PR；验收：Docker 下 `cargo test -p qexed_plugin --test native_plugin` 通过，加载/版本校验/命令/远程调用/tick/配置能力/区块源/卸载生命周期全绿 |
| T2 WASM | **[部分实现，仅独立进程]** `plugins/v4-compat` 以 wasmtime 承载 v4 WASM（29 插件、40 事件/查询）；**宿主内核无 WASM 直载**，无统一批量 ABI/WIT、无 fuel/epoch 沙箱预算 | 决策 D2：统一为"内核直载 T2 或 v4-compat 进程桥"单一主路径；验收：同一 WASM 插件在目标路径加载/卸载/热重载/超时/预算可测，宿主 workspace 无 GPL 依赖 |
| T3 JVM / Bukkit-Paper 桥 | **[未实现，SI-1 阻塞]** 不能加载 `plugin.yml` / `org.bukkit.*`；144 jar / 57 插件迁移 0 | 决策 D1 后落地兼容层；最小 API 矩阵见下表；验收：选定 B1 批次插件子集在隔离环境加载且 RCON/命令/事件/配置可用 |
| T4 脚本 | **[未实现]** | Lua/Rhai 配置/命令/胶水，明确不进热循环；验收：脚本重载与预算超时可测 |
| Process 进程桥 | **[已实现]** `qexed_plugin::process` v1 + `CoreSdk::remote` + `ProcessChunkSource` + 推送/超时（M25/M26） | 补齐批量/背压/熔断（GTASA P0-4）；验收：25N 事件/秒不再阻塞玩家 tick，超时熔断有计数与降级 |
| SDK/示例/模板/签名/沙箱 | **[部分实现]** `qexed_sdk_core` 双层 SDK 设计已定，示例仓库 `E:\code\qexed-example-demo-plugins`（29 WASM，MIT）与 `qexed_native_example`；缺 `qexed-plugin new` 模板、清单签名/来源校验、能力权限清单、热重载 watcher、插件市场元数据、ABI 版本协商文档 | 按 Pumpkin §17.2 借鉴：清单字段（api-version/minecraft-versions/permissions/依赖拓扑）、签名、数据目录隔离、不可卸载库保留策略；验收：模板生成的插件可编译并加载，无签名/越权被拒 |

#### T3 Bukkit/Paper 等价 API 矩阵（目标，逐项标注 r1 现状）

| Bukkit/Paper 能力 | r1 现状 | 目标路径 |
|---|---|---|
| 事件（PlayerJoin/Quit/Chat/Command/BlockBreak/Place/EntityDamage/Death/InventoryClick/World/Chunk/Tick） | `qexed_kernel::events` 7 类 + `ExternalEvent` 15 类；`PluginEvent` 42 类仅 v4-compat 侧 | 事件名/优先级/`ignoreCancelled` 映射 + 协议包/tick 前后事件 |
| 命令 / 权限 / OP / 标签补全 | `commands.rs` 16 类 + `server_command.rs` + RCON；无 Brigadier/权限节点 | 命令树 + `plugin.yml` 权限 + OP/白名单/封禁 |
| 调度器（sync/async/delayed/repeating + Folia Region/Entity） | `Scheduler` 6 阶段顺序 + `QEXED_TICK_INTERVAL_MS` 50ms；无插件任意周期任务 | `runTaskTimer` 等价 + 区域调度器 API（P3） |
| 配置 / 持久化（YAML/PDC/数据目录） | `qexed_config` TOML/properties + `plugin_config_file_at`/`plugin_data_dir_at`；无 YAML/PDC | YAML 适配 + 命名空间 KV（PDC 等价） |
| 经济 / 占位符 / 计分板 / BossBar / 文本 | `qexed_plugin_api::placeholders.rs` + `ExternalAction::BossBar`；`SetTitle` 退化；无 Vault/PlaceholderAPI 桥 | 服务注册 + Placeholder 格式化入口 + 真实 Title/ActionBar/计分板 |
| 世界 / 实体 / 物品 / 容器 | `PlayWorld` 基础 API + `CoreSdk` 引擎槽；无 Bukkit OOP 句柄 | 句柄层（冷路径 OOP）+ 批量查询（热路径） |
| 网络 / ModSDK 通道 / 跨服 RPC | `custom_payload` 779 + 旧协议通道投影；`pyrpc` 通道待通用双向（S33.3.1） | 通用双向 `custom_payload` + IPC/插件消息 |
| 持久化 / 数据库 / 缓存 | `v4-compat` 侧有 mysql/mongodb/redis/rusqlite；宿主无 DB 服务 | 宿主注册结构化存储服务或允许受控进程直连 |

### 2.5 性能与并发

| 对标能力 | qexed 现状/缺失 | 目标与验收标准 |
|---|---|---|
| 区域化并行（Folia） | **[未实现]** `qexed_kernel::Scheduler::run_phase` 按注册顺序串行（无 rayon），`DataAccess` 只声明访问未按依赖并行；`PlayWorld` 全局 `chunks: Mutex<HashMap<...>>`、单后台 worker、`VanillaChunkSource` 全局 `Mutex<World>` | 区域所有权 + 区域单写者 + 任务路由 + 线程上下文检查；验收：多玩家分散场景区域 tick 并行加速 ≥2×（对比单区域），跨区访问在无检查路径下 fail-fast |
| 批量 / 零拷贝 ABI | **[已实现（数据切片）]** 96B `EntityRecord`/20B `BlockRecord`、扁平行为表、`HotEventTable`（10k 热事件 p99 0.0484 ms） | 接入真实 PlayWorld tick 与实体/方块数据；验收：真实链路 10k/100k 基准与切片基准差异可解释 |
| SoA / 空间索引 / 流场寻路 / LOD | **[部分实现（设计）]** Core SDK 切片与 `qexed_bench_plugins` 验证 SoA；GTASA 分析 §6③⑥ 给出索引与 LOD 草案，未落地 | 实体 SoA + 16×16 空间索引 + 流场寻路 + 远距降频；验收：10k 实体移动广播去重（每实体每玩家至多 1 条/tick） |
| 调度 / 预算 / 看门狗 | **[部分实现]** `PluginBudget`（`DEFAULT_TICK_BUDGET_MS=2.0`）、双时钟（全局 50ms vs 每连接 Play 40ms，`gtasa` §3.2 第 4 项） | 统一 tick 时钟 + 阶段预算/超时降级 + 看门狗（借鉴 Folia `FoliaWatchdogThread`）；验收：超预算插件被记录/限流，主循环不卡死 |
| 基准（TPS/MSPT、10k 实体、100k 熔炉、区块流送、内存/分配、连接压测） | **[部分实现]** `qexed_bench all --strict` 11 项 STRICT_OK（见 §20.4）；**缺真实 PlayWorld/区块/持久化/网络压测** | 补齐 `chunk-encode`/`chunk-stream`/`block-edit-persist`/`external-bridge`/`play-tick`/`connect-load` 场景并纳入门禁；验收：20 TPS（50 ms MSPT）下 10k 实体、100k 活跃熔炉、100 玩家连接压测均有阈值与 JSON 报告 |

### 2.6 数据 / 持久化 / 跨服

| 对标能力 | qexed 现状/缺失 | 目标与验收标准 |
|---|---|---|
| 世界/区块持久化 | **[部分实现但性能差]** `qexed_world::region` 读写 `.mca` 每次整文件读/写，`PlayWorld::persist_chunk_in` 同步全量 NBT 编码且写失败被吞（`gtasa` §3.2 第 1/8 项）；`ChunkData` 0.79 MB/块、512 块约 400 MB 按条数淘汰 | 异步批持久化 + RegionCache 4KB 扇区写 + 紧凑 section 表示 + 写失败重试/告警 + 字节预算 LRU；验收：单次方块编辑不再整文件重写，崩溃/重启后编辑 0 丢失，内存上限可配 |
| 玩家/实体/容器/方块实体存档 | **[部分实现]** `player.rs::player_data_to_nbt`/`save_player_data`；无实体/容器/方块实体持久化 | 统一存档 schema + 版本迁移；验收：玩家/容器/方块实体跨重启往返一致 |
| 数据库/缓存 | **[未实现（宿主）]** 仅 `v4-compat` 进程内直连 | 宿主服务化 DB/缓存或受控进程能力；验收：连接失败有降级/重试，凭据不进日志 |
| 跨服同步 / RPC | **[部分实现]** Velocity forwarding、`bungeecord:main`、`/server`、`Process` `RemoteService`；无跨服玩家数据/经济/状态同步 | 跨服 RPC + Redis/消息总线 + 会话转移；验收：跨服切换后库存/位置/命名空间数据一致 |
| 备份 / 回滚 / 迁移 | **[未实现（服务端内）]** 现有回滚副本为运维脚本层（`E:\浅屿闲游\.qexed-rollback-20261226-222903`） | 自动快照 + 增量备份 + 一键回滚 + 存档格式迁移；验收：模拟崩溃后回滚到指定时间点，世界与玩家数据一致 |

### 2.7 运维 / 安全 / 可观测性

| 对标能力 | qexed 现状/缺失 | 目标与验收标准 |
|---|---|---|
| 配置 / 命令行 / RCON | **[部分实现]** `server.properties` + `qexed_rcon`（`list`/`version`/`plugins`/`tps`/插件命令）+ env 覆盖；缺 `paper-global.yml`/`paper-world-defaults.yml` 完整覆盖与命令补全 | 完整配置 schema（`qexed_doc` 生成）+ 控制台命令 + RCON 权限与限流 |
| 权限 / 白名单 / 封禁 / 反作弊 | **[未实现]** 无权限节点/OP/白名单/封禁/反作弊 | 权限模型 + 白名单/封禁 + 基础反作弊（移动/包频校验）；验收：OP 与非 OP 命令边界测试通过 |
| 日志 / 指标 / timings / 崩溃恢复 | **[部分实现]** `qexed_log`/`log.toml` + 禁止 `println!`；无 MSPT/timings/Prometheus/heap dump/崩溃报告 | tick 阶段耗时 + MSPT/TPS + region 指标 + Prometheus 导出 + crash report；验收：压测报告可定位最慢阶段 |
| 热重载 / 自动备份 | **[未实现]** 插件热重载 watcher 未落地，自动备份缺失 | 插件代际切换/回滚 + 世界热重载 + 定时备份；验收：重载失败自动回退旧版本 |
| 发布 / 审计 / 签名 | **[部分实现]** CI `no-println.yml`；无发布流水线、插件签名、审计日志 | 签名校验 + 审计日志 + 跨版本兼容矩阵发布说明；SI-3（PR Bot 凭据）待用户决策 |

### 2.8 测试 / CI / 跨平台 / 文档

| 对标能力 | qexed 现状/缺失 | 目标与验收标准 |
|---|---|---|
| workspace 测试 / 基准 / 模糊 / 压力 / 回放 | **[部分实现]** 152+ 测试套件、54 协议矩阵、`qexed_bench` 11 项；无 fuzz/并发压力/回放/跨平台 CI | GitHub Actions Linux+Windows 双平台 `cargo test --workspace --locked` + `qexed_bench --strict` + Docker 隔离集成 + fuzz 目标；验收：PR 门禁全绿、零回归 |
| Windows / Linux / Docker | **[部分实现]** Windows 本机开发 + `vsc-qexed_r1` Docker 测试模式（T31.6.2/4）；无正式 Dockerfile/CI Linux 门禁 | 标准化 `docker run --rm --cpus 4`（独立 target/cargo volume）测试脚本与 CI；验收：Linux CI 与 Windows 本机结果一致 |
| 文档 / 兼容矩阵 / 限额声明 | **[部分实现但漂移]** 三份设计分析详尽；`readme.md:25-26` 仍将 Plugin-Core/Manager 标为"未开始"，与 M9+ 现状不符 | 文档随代码同步：兼容矩阵（协议 × 玩法帧 × 插件 API）、限额声明（10k/100k/玩家数）、迁移指南、SDK 文档生成；验收：文档与 `todo.md` 一致，无过期声明 |

---

## 3. 阶段路线图（P0 → P4）

> **统一执行纪律（所有阶段强制）**
> - 每批改动在 Docker 隔离环境（`vsc-qexed_r1` 镜像 + 独立 target/cargo volume + `--cpus 4`）完成验证；**不得停/启/部署运行中的 5 服，不得操作桌面或游戏窗口**。
> - 基础验收命令：`cargo check --workspace --all-targets`、`cargo test --workspace --locked`、`cargo clippy --workspace --all-targets -- -D clippy::disallowed_macros`、`cargo clippy --manifest-path plugins/v4-compat/Cargo.toml --all-targets -- -D clippy::disallowed_macros`、`qexed_bench all --strict`、`qexed_protocol_test` CLI `--all-versions-parallel --jobs 8`（54/54 且 54 headless=Play）；零回归后**代码/文档分离提交并 PR 合并**，同步 `.opencode/todo.md`/`context.md`/`status.md`/`sync-issues.md`。
> - 未验证项禁止标记完成；SI-1/SI-2/SI-3 未解除前不得宣称"与 Paper/Folia 完全媲美"。

### P0 — 收口进行项与隔离验收底座（依赖：无；最高优先级）

| 任务 | 交付物 | 量化验收 |
|---|---|---|
| P0-1 M34 T1 Native 收口 | `qexed_native_abi`/`qexed_plugin::native`/`qexed_native_example`/`tests/native_plugin.rs`、设计文档 §34、readme 运行时说明 | Docker `cargo test -p qexed_plugin --test native_plugin` + workspace 全绿 + clippy 0 error + PR 合并（对应 S34.1.1–3） |
| P0-2 M33 P0 战斗链与平台底座 | `MiningSpeed`/`BlockDrops` 宿主挂接、命名空间 KV/属性模型、物品扩展数据 + 真实 Title/ActionBar、通用双向 `custom_payload`（`pyrpc` `floodgate:netease`） | `cargo test -p qexed_plugin_api -p qexed_play_world --locked` + `plugins/v4-compat` 单测/wasm 测试 + Docker 基线；`pyrpc` 帧注入回环通过（S33.3.1） |
| P0-3 M31 T31.2 v4→r1 功能矩阵与取舍 | 对照 `qexed-v4-merge` 输出命令/权限/经济/占位符/NPC/实体/背包/合成熔炉附魔/世界编辑/红石矩阵，标注"v4 已实现但 r1 缺失"与优先级，避免全量盲目还原 | 矩阵文档落地 + 与 M33/M35 去重；确定 P1 首批移植清单 |
| P0-4 真实性能基线与观测 | 在 `qexed_bench` 增加 `chunk-encode`/`chunk-stream`/`block-edit-persist`/`external-bridge`/`play-tick`；补 tick 阶段/队列/锁等待/广播/桥接计数 | `qexed_bench all --strict` 含新场景且全部 `STRICT_OK`；输出 JSON 基线存档，作为 P1/P3 前后对比依据 |
| P0-5 决策 D1/D2 立项 | SI-1 三选项（T3 JVM 桥 / Rust 重写 / 回滚 Paper）决策记录；T2 主路径决策 | `.opencode/context.md`/`sync-issues.md` 记录结论与触发条件，避免后续返工 |

### P1 — 原版玩法纵深与核心引擎优化（依赖：P0；对标 Pumpkin/Paper）

| 任务 | 交付物 | 量化验收 |
|---|---|---|
| P1-1 持久化与流式 P0（GTASA P0-1/2/3/4） | 异步批持久化 + RegionCache 扇区写 + 紧凑 section + 全局 `ChunkKey` ticket 去重/优先级/取消 + 编码移出全局锁 + 外部事件异步有界 outbox | 基准：单次编辑不再触发整 `.mca` 重写；512 块缓存内存 <100 MB；25N 桥接事件/秒不阻塞玩家 tick；真实客户端走图与重启持久化零回归 |
| P1-2 生存核心 | 真实合成/熔炉方块实体/附魔/铁砧/酿造/药水/食物/氧气/经验消耗/耐久/物品 components NBT | 原版对照用例每类 ≥10 条；`qexed_play_world` 集成测试 + 真机无头客户端端到端；764..777 投影零回归 |
| P1-3 容器与方块更新 | 箱子/漏斗/发射器/熔炉容器 + 方块更新队列 + 随机刻/区块 tick + 红石/流体基础 | 容器打开/存取/关闭/持久化一致；红石基本电路与流体用例通过；100k 活跃熔炉 `STRICT_OK` |
| P1-4 世界生成语义修复与光照 | 修正流式 `generate_chunk` 无装饰问题；结构放置与 Sky/BlockLight 光照更新 | 同 seed 区块对照原版 dump；真机走图无地形消失/暗区（回归 M13 场景） |
| P1-5 服务端管理基础 | 权限节点/OP/白名单/封禁、Brigadier 风格命令树与补全、规则与自动保存 | 非 OP 越权测试通过；RCON/`server.properties` 旧用例零回归 |

### P2 — 插件生态与规模实体（依赖：P1；对标 Pumpkin WIT 与 Paper 生态）

| 任务 | 交付物 | 量化验收 |
|---|---|---|
| P2-1 实体权威层与 AI | `qexed_entity`（槽位池/代际 ID/16×16 空间索引/tracked 差量同步）+ 流场/A* 寻路 + 自然生成/掉落/投射物/载具 | 10k 实体真实 PlayWorld 场景可测；同屏 10k 僵尸 AI+物理在 8 核目标 ≤8–10 ms；广播每实体每玩家 ≤1 条/tick |
| P2-2 T2 WASM 统一路径 | 按 D2 决策实现内核直载或统一到 `v4-compat` 进程桥；批量 ABI/能力权限/fuel-epoch/超时 | 29 个 WASM 示例在目标路径全加载；卸载/热重载/超时可测；宿主 workspace 无 GPL 依赖 |
| P2-3 T3 Bukkit/Paper 桥（按 D1 决策） | 子进程隔离优先：JVM 插件宿主 + `org.bukkit.*` 最小事件/命令/权限/调度器/配置/物品/方块/实体/背包 API 子集 | 选定 B1 批次插件在隔离环境加载并跑通命令/事件/配置；崩溃隔离宿主不掉线；未选插件明确不兼容清单 |
| P2-4 T4 脚本与双层 SDK | Lua/Rhai 胶水 + `qexed-plugin new` 模板 + SDK/API 文档生成 + 清单版本/依赖/签名校验 | 模板插件编译加载通过；无签名/越权能力被拒；T4 不在热循环门禁 |
| P2-5 rpg1 平台能力收尾 | 按 `rpg-plugin-capabilities.md` P1–P3 补齐 EntityAiTick/CustomEntities/Placeholders/BlockDrops/MiningSpeed/ItemDurability/音效/定时器 | rpg1 第一梯队插件在隔离环境闭环；不触碰 5 服 |

### P3 — Folia 式区域化并发与极限规模（依赖：P1/P2；对标 Folia）

| 任务 | 交付物 | 量化验收 |
|---|---|---|
| P3-1 区域所有权与调度语义 | `RegionId`/区域划分（公开架构/待核实边界细节）、区域任务队列、跨区延迟命令、线程上下文检查、Region/Entity/Global/AsyncScheduler 等价 API | 单线程语义等价回归（零随机竞态）；跨区非法访问 fail-fast；Paper 兼容单区域回退模式 |
| P3-2 并行区域 tick 与看门狗 | 按区域并行执行 tick；`FoliaWatchdogThread` 等价看门狗 + region TPS/health/metrics | 多分散玩家场景并行加速 ≥2×；region TPS 可观测；持续压测 1 小时无死锁/数据损坏 |
| P3-3 JVM 插件 Folia 适配 | `folia-supported: true` 声明与区域调度 API 映射 | 按 Folia 规则标记的插件可通过区域调度 API 正确执行；未标记插件拒绝加载或仅运行于单区域模式 |
| P3-4 极限基准 | 20 TPS 下 10k 实体 + 100k 活跃熔炉 + 区块流送 + 100 连接压测 + 内存分配剖析 | MSPT ≤50 ms（p99），内存峰值可控，所有基准 `--strict` 通过并存档对照 T0/P1 |

### P4 — 生态、发布与长期维护（依赖：P3）

| 任务 | 交付物 | 量化验收 |
|---|---|---|
| P4-1 生产运维 | 自动备份/回滚/迁移、Prometheus/日志审计、崩溃恢复、热重载、资源包/数据包管理 | 模拟崩溃回滚到指定时间点数据一致；热重载失败自动回退 |
| P4-2 跨服/代理/基岩 | Velocity/Bungee 双模、Geyser/Floodgate/`floodgate:netease`、跨服 RPC 与数据同步、资源包分发 | 真实代理 E2E（不触碰 5 服）；基岩客户端画面级验证需解除 SI-2 |
| P4-3 跨平台与发布 | Linux/Windows CI 门禁、Docker 镜像、兼容矩阵与限额声明、插件市场/签名/发布流程、SI-3 解决 | 双平台 CI 全绿；版本发布含兼容矩阵与升级/回滚指南 |
| P4-4 社区与文档 | 迁移指南（Paper→qexed）、SDK 教程、示例插件库、性能调优手册 | 文档与代码同步、`readme.md` 漂移清零 |

---

## 4. 关键决策点与风险

| # | 决策点 | 选项与建议 | 风险/触发条件与对策 |
|---|---|---|---|
| D1 | **T3 Bukkit/JVM 桥 vs Rust 重写**（SI-1：57 插件名 / 144 jar；rpg1 43 自研 + LuckPerms/Dominion/floodgate） | **建议 T3 子进程隔离 JVM 桥**，优先覆盖 57 插件中高频事件/命令/配置/调度 API；Rust 重写仅用于核心底座与高吞吐玩法。Folia 语义通过 `RegionScheduler` 等价 API 暴露 | 全量重写工作量不可控且不解决第三方 jar；同进程 JVM 崩溃会拖垮宿主→子进程隔离 + 看门狗 + 崩溃重启；GPL/闭源 jar 不得复制源码，只做 API 行为兼容；若 JVM 桥验证不可行，按 SI-1 选项 3 回滚 Paper 并保留协议投影成果 |
| D2 | **T2 WASM 内核直载 vs 统一进程桥**（`v4-compat`） | **建议短期统一到 `v4-compat` 进程桥**（保护 MIT 宿主与 GPL 插件隔离、复用已验证的 29 WASM），长期仅当需要 10k 热路径沙箱插件时引入内核直载批量 ABI | 双路径维护导致 ABI/事件口径分裂（已有 `PluginEvent` 42 vs `ExternalEvent` 15 落差）；进程桥逐事件 IPC 性能有限→批量 outbox + 兴趣过滤；禁止把 wasmtime/GPL 依赖引入宿主 workspace |
| D3 | **Folia 式区域多线程内核改造** | 分两步：先区域所有权/调度器 API/线程上下文检查（语义层），再并行 tick；在此之前保持顺序 tick 确定性 | 当前 `Scheduler` 顺序、`PlayWorld` 全局 `Mutex`、`VanillaChunkSource` 全局 `Mutex`、Process 单在途，**直接并行必然数据竞争**；区域边界与跨区移动（玩家/投射物/爆炸/红石）正确性需大量并发测试；Folia 公开架构细节以本地 `ThreadedRegionizer`/`TickRegionScheduler` 为准，未确认处标"待核实" |
| D4 | **协议投影 vs 上游翻译** | 保持"779 权威语义 + `qexed_translate` 增量投影"为 54 协议主路径，同时建立协议 × 玩法帧 VERIFIED 矩阵；ViaVersion/Geyser 作为代理侧补充 | 764..777 投影已较完整，但 `≤763` 与组件/实体/容器复杂度高；OPAQUE 透传会随玩法补齐暴露不一致；每批玩法改动需同步投影回归，否则 54 协议零回归失守 |
| D5 | **性能目标（相对 T0/Folia/Paper 可测阈值）** | 定义三级阈值：① Core SDK 切片（已有 `--strict`）；② 真实 PlayWorld（P1 建基线，目标 20 TPS/MSPT ≤50 ms）；③ 区域并行（P3 ≥2× 加速）；10k 实体 AI+物理 ≤8–10 ms、100k 活跃熔炉 p99 ≤1.05 ms、RawId ≤5 ns、空 tick <1 µs | 严禁把切片基准冒充真服性能；不同硬件阈值需注明核数/内存，统一用 JSON 报告留档； benchmarks 纳入 CI 门禁防回归 |
| D6 | **社区/生态/发布与许可证** | 宿主 MIT + `qexed_plugin_api`/SDK MIT + `v4-compat` GPL-3.0-or-later 独立进程（参考 Pumpkin 许可分层）；示例仓库独立维护 | MITNC/GPL 混用风险→`cargo tree -p qexed_server` 依赖面守卫；SI-3（PR Bot 凭据）与 PR 身份问题需用户决策；发布需兼容矩阵与限额声明，避免"媲美"过度承诺 |
| D7 | **安全模型** | T0 完全信任；T1 受信任原生（不 `dlclose`，ABI 版本校验，配置路径能力白名单已见 `native.rs::safe_config_rel`）；T2 沙箱（fuel/epoch/能力权限）；T3 JVM 子进程隔离 + 白名单 API + 看门狗 | T1 崩溃即宿主崩溃；T3 存在 JVM 安全与 ClassLoader 卸载限制；需补齐插件签名/来源校验与细粒度权限清单（借鉴 Pumpkin `permissions.rs` 与不可卸载库保留策略） |

---

## 5. 可执行的 Top-10 下一步清单

> 按优先级与依赖排序；**全部测试在 Docker 隔离环境执行，不涉及 5 服或桌面窗口**；每项完成以"命令通过 + 代码/文档分离提交 + PR 合并 + 状态文件更新"为准。

| # | 下一步 | 涉及 crate / 文件 | 验证命令与验收 |
|---|---|---|---|
| 1 | **M34 T1 Native 收口**：完成 `NativeLoader` 生命周期/命令/远程调用/tick/配置能力/区块源/卸载验收与设计文档 §34 | `qexed_native_abi`、`qexed_plugin/src/native.rs`、`qexed_native_example`、`qexed_plugin/tests/native_plugin.rs`、`.opencode/docs/plugin-system-design.md` | Docker `cargo test -p qexed_plugin --test native_plugin` + `cargo check --workspace --all-targets` + clippy 0 error |
| 2 | **建立 Docker 隔离验收基线与真实 PlayWorld 基准**：`chunk-encode`/`chunk-stream`/`block-edit-persist`/`external-bridge`/`play-tick` + 指标计数 | `qexed_bench_plugins`、`qexed_play_world`、`qexed_kernel::budget` | `qexed_bench all --strict`（新场景全 `STRICT_OK`，JSON 基线存档）+ workspace 全绿 |
| 3 | **M33 P0-2 通用双向 `custom_payload` 与 `pyrpc` 通道**：`floodgate:netease` MessagePack+zlib 约 90 通道的宿主透明转发 + 帧注入夹具 | `qexed_play_world`、`qexed_translate`、`qexed_plugin_api::bridge`、`plugins/v4-compat` | `cargo test -p qexed_plugin_api -p qexed_play_world --locked` + `plugins/v4-compat` 测试 + 帧注入回环通过 |
| 4 | **M33 P0-1 `MiningSpeed`/`BlockDrops` 与命名空间 KV/属性模型**：消除 `rpg-plugin-capabilities.md` §3.3 宿主入口落差 | `qexed_play_world/{world.rs,player.rs}`、`qexed_plugin_api::bridge` | `cargo test -p qexed_play_world --locked`（新增挖速/掉落/KV 用例）+ v4-compat 全绿 |
| 5 | **GTASA P0-1/P0-2 持久化与流式调度**：异步批持久化 + RegionCache 扇区写 + ticket 去重/优先级/取消 + 编码移出全局锁 | `qexed_play_world/{world.rs,nbt_chunk.rs,codec.rs}`、`qexed_world/src/region.rs`、`qexed_world_plugin` | `qexed_bench` 持久化/流式场景通过；`cargo test -p qexed_play_world` 全绿；真机走图/重启持久化无回归（集群 5 服不碰） |
| 6 | **M31 T31.2 v4→r1 功能矩阵与取舍**：输出命令/权限/经济/占位符/NPC/背包/合成熔炉附魔/世界编辑/红石矩阵并定首批 | `.opencode/docs/` 新矩阵或并入本路线图附录；对照 `E:\code\qexed-v4-merge\crates\qexed\src` | 矩阵逐项标注 v4 文件/r1 文件/优先级；与 M33/T35 去重确认 |
| 7 | **决策 D1/D2 落地立项（SI-1 解除路径）**：T3 JVM 子进程桥 PoC 或等价 API 覆盖度评估；T2 统一主路径方案 | `qexed_plugin`、新 JVM 宿主 crate（待决策）、`plugins/v4-compat`、`qexed_plugin_api` | 隔离环境加载 1–3 个选定 `plugin.yml` jar 并执行事件/命令/配置；`cargo tree -p qexed_server` 无 GPL 依赖；SI-1 状态更新 |
| 8 | **GTASA P0-4 外部事件异步批处理**：有界 outbox + 每 tick 合并 `call_remote` + 超时熔断/丢弃计数 | `qexed_play_world/external_bridge.rs`、`qexed_plugin/src/process.rs`、`qexed_sdk_core/src/remote.rs` | `external-bridge` 基准在 25N 事件/秒下玩家 tick 阻塞消除；`process_call` 超时/推送测试全绿 |
| 9 | **生存核心第一批**：真实合成 + 熔炉方块实体 + 物品 components/NBT/耐久 + 真实 Title/ActionBar（替换退化实现） | `qexed_play_world/{world.rs,player.rs,registry.rs,codec.rs}`、`qexed_plugin_api::bridge` | 原版对照配方/组件用例通过；`play_break_place`/`m22_gameplay` 与 764..777 投影零回归 |
| 10 | **CI 与跨平台门禁 + 文档去漂移**：GitHub Actions 增加 Linux/Windows `cargo test --workspace --locked`、clippy、`qexed_bench --strict`、54 协议矩阵；同步 `readme.md` 与 `todo.md` | `.github/workflows/`、`readme.md`、`.opencode/{todo,context,status,sync-issues}.md` | CI 双平台全绿；`readme.md` 中 Plugin-Core/Manager 等过期声明修正，状态文件与实现一致 |

---

> 文档结束。本文所有"已实现/未实现"判断均基于 2026-12-27 可见源码与既有分析；Folia 区域具体边界算法中未在 `E:\code\codes\地下世界服务器\Folia` 所读文件确认的部分按「公开架构/待核实」处理，实施前需以源码与实测为准。
