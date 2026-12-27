# T2（WASM 运行时）与 T3（Bukkit/Paper JVM 桥）路径评估与实施计划

> 文档状态：**只读决策分析与实施建议**（对应 M35 P0-5 / 决策 D1、D2；不修改任何代码或状态文件，不运行 cargo/测试/服务器，不触碰 5 服与用户游戏窗口，不派生子 Agent）。
> 日期：2026-12-27。
> 权威基线：`E:\code\qexed_r1` 可见源码 + `.opencode/todo.md` + `.opencode/sync-issues.md` + `.opencode/docs/{server-parity-roadmap,plugin-system-design,rpg-plugin-capabilities}.md`。
> 合规约束：宿主 workspace 为 MIT（`Cargo.toml:29`），`plugins/v4-compat` 为 GPL-3.0-or-later 独立 workspace/进程；参考 Paper/Folia/v4/gtasa/Pumpkin 源码**只做架构与语义对标，不复制源码**。

---

## 0. 结论先行（D1 / D2 推荐）

| 决策 | 推荐路径 | 核心理由 | 触发/回退条件 |
|---|---|---|---|
| **D2（T2 WASM 主路径）** | **选项 C 混合，按「先 B 收敛 → 条件触发 A」推进**：近期将唯一 WASM 主路径统一到增强后的 `plugins/v4-compat` 进程桥（选项 B：GPL 隔离、29 个 WASM 已可用、宿主零 GPL 依赖）；仅当真实 PlayWorld 热路径基准证明进程桥成为瓶颈时，在 MIT 宿主新增 `qexed_wasm_core`（选项 A：内核直载 wasmtime + `qexed_sdk_core::abi` 批量 ABI），最终形态为「冷/通用 WASM 走进程桥 + 热/可信批量 WASM 走内核直载」 | ① 许可证安全：wasmtime 48.0.7 为 `Apache-2.0 WITH LLVM-exception`（已核实本地 cargo registry `wasmtime-48.0.7/Cargo.toml:27`），可合法进入 MIT 宿主；但 `v4-compat` 为 GPL-3.0-or-later，其代码不可回灌宿主。② 生态现成：`v4-compat` 已承载 42 类 `PluginEvent`、29 个示例 WASM、经济/存储/NPC。③ 当前真正瓶颈不是 WASM 执行，而是 `qexed_play_world` 逐事件同步 `call_remote`（`world.rs` 15 处单点 `dispatch`），应先做批量 outbox。④ 避免双宿主 ABI/事件口径长期分裂（42 `PluginEvent` vs 15 `ExternalEvent` / 20 `ExternalAction`） | 触发内核直载的**量化门禁（三选二）**：(a) 真实 PlayWorld 25N 事件/秒下，批量 outbox 后仍 >2 ms/tick 阻塞；(b) 10k 实体批量 AI 场景，WASM 相对 T0 额外开销 >15%（设计文档 §11 Stage 2 目标）；(c) 出现必须进 tick 热路径的沙箱引擎/中间件（如红石去重、流场寻路）。未触发前禁止把 wasmtime 加入宿主 workspace |
| **D1（T3 Bukkit/Paper 兼容，解决 SI-1）** | **路线① T3 子进程 JVM 桥为主 + 路线② Rust 等价原生底座为辅 + 路线③ 保留 Paper 回滚副本作失败兜底**；明确**不做同进程 JNI**，**不兼容 `net.minecraft.*` / CraftBukkit NMS** | ① SI-1 的 144 jar / 57 插件名中 rpg1 43 个自研 + LuckPerms/Dominion/floodgate 第三方，全量 Rust 重写不可控且不覆盖第三方 jar。② 子进程隔离满足 JVM 崩溃/卡死不影响宿主的硬要求。③ rpg1 观感关键的 `pyrpc` `floodgate:netease` 约 90 个 `qexed_*` 通道属宿主协议层，与 JVM 桥正交，由 M33 P0-5 先落地。④ Paper 回滚副本 `E:\浅屿闲游\.qexed-rollback-20261226-222903` 已存在，保证可回退 | 若 T3-1/T3-2 原型在 Docker 隔离环境无法用最小 API 子集加载 B1 批次 ≥8/12 个插件，或 10k 实体场景下桥接层 p99 导致 50 ms MSPT 预算失守且优化无效，则按 SI-1 选项 3 回滚 Paper 并保留 qexed 协议投影成果；第三方 NMS 插件不纳入运行时目标，改走等价原生服务或代理侧 |

**首批立即启动的工作（与 D1/D2 大工程解耦）**：

1. T2-B1：给 `v4-compat` 补 `Engine` fuel/epoch、`Capabilities` 门禁与 `EventBatch` v2 兴趣过滤；宿主 `qexed_play_world/external_bridge.rs` 改为有界异步 outbox（GTASA P0-4）。解决“逐事件同步跨进程”这一已确认瓶颈。
2. T3-0：JVM 子进程桥协议/进程模型原型（独立 workspace，不进宿主依赖图）+ 自写 Java 测试插件集（覆盖 `plugin.yml`/事件/命令/配置/调度器）。
3. 两者共同依赖 M33 P0-2..5 的宿主能力（KV/属性、物品扩展、真实 Title/ActionBar、双向 `custom_payload`），该部分应优先并行推进。

---

## 1. 现状基线（源码证据）

### 1.1 qexed 宿主与插件运行时

| 模块 | 真实文件/符号 | 能力 / 缺口 |
|---|---|---|
| 运行时枚举与清单 | `crates/kernel/qexed_kernel/src/manifest.rs`：`PluginRuntime::{Static,Native,Wasm,Jvm,Script,Process}`、`PluginManifest`、`Capabilities{registry_write,fs_read,fs_write,net,env,tick_budget_ms,hot_event_budget,protocol_inject}`、`KERNEL_API_VERSION="0.1"` | 已定义 T0–T4/Process 分层；`validate()` 仅对 `Process` 强制非空 `entry`，Wasm/Jvm 尚未定义清单校验与入口解析 |
| 加载与生命周期 | `crates/plugin/qexed_plugin/src/{loader.rs,manager.rs}`：`PluginLoader`、`StaticLoader`、`PluginManager::new` 默认注册 `ProcessLoader` + `NativeLoader`；`load_all` 按加载器发现 → 拓扑启用 → 失败隔离 | 无 `WasmLoader` / `JvmLoader`；`PluginManager` 未做运行期并发共享封装（启动期独占） |
| T1 原生 | `crates/plugin/qexed_plugin/src/native.rs`、`crates/plugin/qexed_native_abi`：`NATIVE_ABI_VERSION=1`、两段式输出缓冲、`NativeChunkSource`/`NativeEntityBehavior`/`NativeRemoteService`、进程级库缓存不 `dlclose` | 代码已落地（M34 验收中）；崩溃即宿主崩溃，属受信任层 |
| Process 进程桥 | `crates/plugin/qexed_plugin/src/process.rs`：`PROTOCOL_VERSION=1`、长度前缀帧、ops `1 Ping / 2 GenerateChunk / 3 Shutdown / 4 Describe / 5 Call / 6 Notify`、`STATUS_PUSH=255`、`DEFAULT_TIMEOUT_MS=30_000`（`QEXED_PROCESS_TIMEOUT_MS`）、超时杀进程自动重启 | 单连接串行、无批量事件帧、无背压/熔断计数；`MAX_FRAME_BYTES=64 MiB` |
| Core SDK / 批量 ABI | `crates/plugin/qexed_sdk_core/src/abi.rs`：`MAGIC=QBA1`、`ABI_VERSION=1`、16B `BatchHeader`、`EntityRecord` 96B、`BlockRecord` 20B；`slot`/`command`/`engine`/`furnace`/`remote` | 批量 ABI 已在数据切片基准验证（`qexed_bench --strict` 11 项），**尚未接入真实 PlayWorld tick** |
| 内核调度/事件/预算 | `qexed_kernel/src/{schedule.rs,event.rs,budget.rs,engine.rs}`：`Scheduler` 6 阶段顺序执行（`Phase::ALL`）、`DataAccess`、`CommandQueue` 确定性 FIFO、`EventBus`、`HotEventTable<T>`、`SubscriptionMask`、`PluginBudget`（`DEFAULT_TICK_BUDGET_MS=2.0`）、`EngineSlot<T>`/`ChunkSource`/`EntityBehavior`/`RedstoneEngine` | 无 rayon 并行；`DataAccess` 仅声明未并行化；预算只覆盖插件 tick，未覆盖每连接路径 |
| 中性桥 | `crates/plugin/qexed_plugin_api/src/bridge.rs`：`ExternalEvent` 15 类、`ExternalAction` 20 项、`EventBatch`/`ActionBatch` JSON、`DISPATCH_METHOD`/`PLAY_EVENTS_SERVICE`；`qexed_play_world/src/external_bridge.rs::dispatch/dispatch_batch` | `world.rs` 中 **15 处逐事件 `dispatch()`**，每次同步 `call_remote` 往返；无订阅兴趣过滤、无 outbox 合并、无熔断计数 |

### 1.2 `plugins/v4-compat`（GPL 独立进程）

- 独立 workspace（`plugins/v4-compat/Cargo.toml:1`），`license = "GPL-3.0-or-later"`，wasmtime `48.0.7`、postcard、rusqlite/mysql_async/mongodb/redis/reqwest；不进入宿主 workspace（`Cargo.toml:16-19` 注释与 M31 S31.1.2 已验证 `cargo tree -p qexed_server` 无 mongodb/wasmtime/mysql_async/redis/rusqlite）。
- `src/plugins/mod.rs`：`PluginManager`、`supported_events` 兴趣集合（按 42 `PluginEvent::ALL` 与各插件导出过滤）；`src/plugins/instance.rs`：`PluginInstance::load` 以 `Module::from_file`、`Linker::func_wrap("qexed", ...)`、`Store::new` 实例化，要求导出 `memory`/`qexed_plugin_alloc`，ABI 为 postcard 二进制（**非 WIT 组件模型**）；`Engine::default()`（`mod.rs:177`），**当前未设置 `consume_fuel` / `epoch_interruption`**。
- `src/bridge.rs::dispatch_bytes`：`EventBatch` JSON → `V4BridgeHost::dispatch_batch` → `ActionBatch` JSON；`src/plugins/{economy,event,files,host,instance,structured_storage}.rs` 提供经济、存储、NPC/世界编辑/寻路服务；`host_http_request` 已暴露，需能力门禁。
- `crates/plugin/qexed_plugin_api/src/event.rs::PluginEvent::ALL` 共 42 类；`payload.rs` 含完整 postcard wire 类型；示例仓库 `E:\code\qexed-example-demo-plugins` 有 29 个 `wasm32-unknown-unknown` 插件，`qexed_plugin_sdk/` 与 `qexed_plugin_api/` 为 MIT，仓库默认 MITNC 1.1（README.md:5 含使用主体限制条款，属长期维护/许可风险，见 §2.2）。

### 1.3 SI-1 与 rpg1 插件依赖

- `.opencode/sync-issues.md` SI-1：`E:\浅屿闲游` 5 服共 **144 个 Paper jar / 57 个插件名，迁移 0**；`E:\浅屿闲游\test_reports\2026-11-27\qexed_migration_report.md` §4 分批：B1 12 插件/36 jar、B2 22/61、B3 23/47。
- `.opencode/docs/rpg-plugin-capabilities.md`：rpg1 46 jar（43 自研 + 3 第三方 `Dominion.jar`、`floodgate-spigot.jar`、`LuckPerms-Bukkit-5.5.91.jar`）；G1–G10 能力分组；`pyrpc` 使用 `floodgate:netease` 通道（MessagePack+zlib，约 90 个 `qexed_*` 事件名）；核心缺口在宿主派发（42 `PluginEvent` vs 15 `ExternalEvent`，3.3 节 22 类无宿主入口）。
- `E:\浅屿闲游\源码` 实证：`daoshi`、`QexedDaoshi`、`wraith`、`element`、`qexed-story`、`pyrpc` 等大量使用 `Bukkit.getScheduler().runTaskTimer/runTaskLater/runTaskAsynchronously` 与 Paper `buildTask`；`chat/src/main/java/com/qexed/chat/QexedExpansion.java` 依赖 `me.clip.placeholderapi.expansion.PlaceholderExpansion`；`money` 依赖 Vault；`Dominion/versions/v26_3/.../NMSDialogFactoryImpl.java` 直接依赖 `net.minecraft.*`（属于不可桥接集合）；`entity_level/core/src/main/resources/plugin.yml` 声明 `api-version: '26.3'`、`commands`、`permissions`、`load: POSTWORLD`；`pyrpc/.../plugin.yml` 声明 `libraries: org.msgpack:msgpack-core`。

### 1.4 本地参考源码可见性

| 对象 | 可见路径 | 使用口径 |
|---|---|---|
| Paper | `E:\code\paper-fork-qyxy\paper`（`mcVersion=26.3` @ `gradle.properties:2`，Java 25 toolchain @ `build.gradle.kts:17`；`paper-api/src/main/java/io/papermc/paper/threadedregions/scheduler/{RegionScheduler,EntityScheduler,GlobalRegionScheduler,AsyncScheduler,ScheduledTask}.java`；根 `LICENSE.md` GPL-3.0 + 多数贡献者 MIT） | 仅对标 API 语义与区域调度接口形态；**不复制源码** |
| Folia | `E:\code\codes\地下世界服务器\Folia`（`folia-api/paper-patches/features/{0002-Region-scheduler-API,0003-Require-plugins-to-be-explicitly-marked-as-Folia-sup,0004-Add-TPS-From-Region}.patch`；`folia-server/src/minecraft/java/io/papermc/paper/threadedregions/{ThreadedRegionizer,TickRegionScheduler,RegionizedTaskQueue,RegionizedServer,FoliaWatchdogThread}.java`；`REGION_LOGIC.md` 仅指向官方文档） | 区域所有权/调度语义按可见文件；**region 边界具体算法标「公开架构/待核实」** |
| Pumpkin | `E:\code\pumpkin-sparse`（9 crate + `AGENTS.md`）；`%TEMP%\opencode\pumpkin\` v0.2.1 WIT 快照（48 `.wit`、`PLUGIN_API_VERSION=16`、~290 event record），详见设计文档 §17.2 | 借鉴 WIT 版本化契约/权限清单/AOT/热重载；**不照抄逐事件 async 调用** |
| v4 参考 | `E:\code\qexed-v4-merge\crates\qexed\src`（`entities/`、`play/`、`permissions/`、`placeholders/`、`plugins/`、`cluster_rpc.rs`） | GPL 系，仅功能语义与迁移范围参考，**不得复制源码** |
| 示例插件 | `E:\code\qexed-example-demo-plugins`（29 WASM + `qexed_plugin_sdk`/`qexed_plugin_api` MIT + 独立 `LICENSE`） | ABI/事件语义与兼容性回归基线；注意默认 MITNC 1.1 条款 |

---

## 2. T2（WASM 插件运行时）路径评估与决策建议

### 2.1 选项定义

| 选项 | 架构 | 依赖与许可证 | 热路径形态 |
|---|---|---|---|
| **A 内核直载 wasmtime** | `qexed_kernel::Plugin` + 新增 `qexed_plugin::WasmLoader` + `qexed_wasm_core`；核心模块走 `qexed_sdk_core::abi` 批量 ABI，冷接口可选 WIT 组件模型；直接接入 `ChunkSource`/`EntityBehavior`/`HotEventTable`/事件 | 宿主新增 `wasmtime`（Apache-2.0 WITH LLVM-exception，可入 MIT，需 NOTICE/许可审计）；**不引入任何 GPL 代码** | 每区域每 tick 一次批量调用，guest 线性内存 `memcpy` 整批切片（96B/实体、20B/方块） |
| **B 统一到 `v4-compat` 进程桥** | 宿主保持纯中性 `ExternalEvent`/`ExternalAction` + `CoreSdk::call_remote`；独立 GPL 进程承载 wasmtime、42 `PluginEvent`、29 WASM、经济/存储；补通用 WASM SDK 与能力清单 | 宿主零 wasmtime/GPL 依赖；GPL 进程内封闭演化 | `EventBatch` JSON → `dispatch` → `ActionBatch` JSON；需批量 outbox/兴趣过滤降低往返 |
| **C 混合（推荐终态）** | 冷/通用/第三方不可信 WASM → 进程桥（B）；热/可信/批量引擎类 WASM → 内核直载（A）；**统一 ABI v2 与事件兴趣集**避免双口径 | 宿主按需引入 wasmtime，GPL 仍隔离 | 热路径走批量 ABI，冷路径走统一批量帧 |

### 2.2 六维对比

| 维度 | A 内核直载 | B 进程桥（增强后） | C 混合 |
|---|---|---|---|
| **许可证** | wasmtime Apache-2.0 WITH LLVM-exception（已核实）；与 MIT 宿主相容，但需要依赖面守卫与 NOTICE；绝不复制 `v4-compat` GPL 代码 | 最稳：宿主 MIT 依赖面不变（`cargo tree -p qexed_server` 无 wasmtime/mongodb/mysql_async/redis/rusqlite）；GPL 仅在独立进程 | 中等：宿主引入 wasmtime 但不引入 GPL；需 `cargo tree` 白名单守卫与许可清单 |
| **性能** | 最优：单次批量调用摊薄，1 MB 线性内存拷贝约 0.05–0.1 ms 量级；设计文档 §5.6/§15.2 目标 WASM 批量 AI 相对 T0 ≤10–15% | 现态最差：`world.rs` 15 处逐事件同步 `call_remote`，25N 事件/秒会直接阻塞玩家 tick；增强后每 tick 合并 1–2 次批量往返可满足冷路径，但不适合逐区域热引擎 | 按需分层：热路径无 IPC，冷路径批量 IPC；避免把 10k 实体逐事件推给进程 |
| **安全** | 线性内存隔离 + `consume_fuel`/`epoch_interruption` + `Capabilities` + `PluginBudget`；陷阱毁灭实例并从快照恢复；但运行时在同进程，宿主资产（内存/CPU）需严格预算 | 进程级最强隔离：崩溃/死循环只影响子进程，超时 30s + 自动重启；但当前 `Engine::default()` 无 fuel/epoch，`host_http_request` 与 DB 能力无门禁 | 双粒度沙箱；统一能力清单表达「WASM 实例预算」与「进程能力」 |
| **可维护性** | 新增编译依赖重、AOT/实例池/热重载复杂；需维护宿主侧 WIT/ABI 版本兼容 | 单一宿主 + 单一事件口径最易维护；现存 42 vs 15/20 落差可在进程侧收敛 | **双运行时风险最高**：必须强制统一 `ABI v2`/`EventBatch v2`/能力清单，禁止两套事件语义长期并存 |
| **生态/示例兼容** | 29 个示例基于 `qexed_plugin_sdk` postcard 核心模块 ABI，可复用其二进制布局思路，但需重新编译/适配宿主导入符号；WIT 组件模型与现有示例不兼容 | **29 个 WASM 直接可用**，v4 42 事件/经济/存储/小游戏已验证（S31.1.3 真实 GUI 中国象棋/井字棋） | 存量 29 WASM 留在进程桥，新建高性能 WASM 才走内核直载；迁移路径平滑 |
| **实现工作量与阶段验收** | 约 25–40 人日（wasmtime 集成、ABI v2、fuel/epoch、实例池、PlayWorld 热点接入、基准与回退）；验收：29 示例同 ABI 可加载 + 10k 批量 AI ≤15% 开销 + 超预算 1 tick 内降级 | 约 12–20 人日（fuel/epoch、能力门禁、批量 outbox、EventBatch v2、热重载 watcher）；验收：29 WASM 全绿 + 25N 事件/秒 tick 零阻塞 + `cargo tree` 零 GPL | 约 35–55 人日（B 完成后按门禁触发 A）；验收=B 全部门禁 + A 性能门禁 + 单一 ABI 契约测试 |

> 人日为粗粒度排期参考（含宿主改造、中性协议、进程桥、单测与 Docker 验收），不含客户端 ModSDK 开发。

### 2.3 决策 D2 与量化触发条件

**推荐：先执行 B 增强（T2-1..T2-3），把进程桥做成唯一 WASM 主路径；A 作为条件触发的 P3/P4 性能演进，触发后自然形成 C。** 理由：

1. 当前 29 个示例与 v4-compat 已构成完整可用生态；在 `qexed_play_world` 尚未真正接入 Core SDK 批量引擎前，直接内核直载 wasmtime 只会得到“沙箱化的逐事件调用”，既拿不到性能又增加宿主编译/许可负担。
2. 已证实的瓶颈是**同步逐事件跨进程**（15 处 `dispatch()`），不是 wasmtime 本身；先修 outbox 的收益/成本比远高于换宿主。
3. wasmtime 许可证本身可入 MIT（已核实 `Apache-2.0 WITH LLVM-exception`），因此 A 不是许可证禁区，而是**性能驱动的延后投入**；一旦触发，宿主只需新增 MIT 兼容依赖，无须接触 GPL 代码。
4. 提前写死统一 ABI/事件契约（§2.4 P2-ABI-1），可保证从 B 演进到 C 不发生二次重写。

### 2.4 必须先做的架构决策与原型

| 原型 | 决策内容 | 落地对象/契约 |
|---|---|---|
| **P2-ABI-1 统一批量 ABI 与事件兴趣集** | 定义 `QBA2`（复用 `qexed_sdk_core::abi` 16B header + 96B `EntityRecord`/20B `BlockRecord`，补 `EventBatch v2` 二进制/紧凑 JSON 开关与 `capabilities` 版本）；启用时上报感兴趣事件/方块/实体 RawId 集合；无订阅者零派发 | `qexed_plugin_api::{bridge,event}`、`qexed_sdk_core::abi`、`plugins/v4-compat/src/bridge.rs` |
| **P2-HOT-1 内核热点接入点** | 明确哪些接口允许进 tick 热路径：`ChunkSource`（`generate_chunk_in`）、`EntityBehavior::tick_batch`、`HotEventTable<T>`、`RedstoneMiddleware`、`DamageStage`；禁止逐方块/逐实体宿主 import | `qexed_kernel::{engine,event,schedule}`、`qexed_play_world/src/{world.rs,external_bridge.rs}` |
| **P2-BUDGET-1 预算/超时/崩溃隔离** | 给 `v4-compat` 的 `Engine` 启用 `consume_fuel(true)` + `epoch_interruption(true)` + 每批 `add_fuel`/`epoch_deadline`；`PluginBudget` 统计每插件每 tick 耗时与违规；陷阱/超时 → 禁用该实例、从快照恢复或回退默认行为，1 tick 内完成；`host_http_request`/DB 按能力白名单放行 | `plugins/v4-compat/src/plugins/{mod.rs,instance.rs,files.rs}`、`qexed_kernel/src/budget.rs`、`qexed_kernel/src/manifest.rs::Capabilities` |
| **P2-BRIDGE-1 异步 outbox 与背压** | `qexed_play_world` 收集每 tick `ExternalEvent` → 有界 outbox（如 4096 条/队列）→ 在 `PostTick`/专用 worker 合并为 `EventBatch v2`；单批往返超时即熔断（降级为默认行为、记录丢弃/超时计数），禁止 tick 线程等待 | `qexed_play_world/src/external_bridge.rs`、`qexed_plugin/src/process.rs`、`qexed_sdk_core/src/remote.rs` |
| **P2-PROTO-1 跨进程边界 v2** | `process.rs` 协议 v1 保持向后兼容，新增 `OP_DISPATCH_BATCH=7`/`OP_SUBSCRIBE=8`/`OP_HEARTBEAT=9`；批量帧支持二进制 `EventBatch`、背压水位与心跳（用于 T3 JVM 桥复用同一传输层骨架） | `qexed_plugin/src/process.rs`、`plugins/v4-compat/src/bin/qexed_v4_compat.rs` |
| **P2-RELOAD-1 热重载与代际切换** | 借鉴 Pumpkin `reloading.rs`/`PluginLoader` 状态机：watcher 监听 `.wasm`/`plugin.toml`，构建新实例 → tick 边界切换 → 旧实例引用归零释放；重载失败保留旧实例并记 `inactive` 重试 | `plugins/v4-compat/src/plugins/{mod.rs,instance.rs}`、可选 `qexed_plugin` 目录监听 |

### 2.5 T2 分阶段任务（文件所有权 / 依赖 / 验收 / 并行）

| 阶段 | 任务与文件所有权（唯一 owner） | 新增 crate / 依赖 | 测试与 Docker 验收（量化阈值） | 并行关系 |
|---|---|---|---|---|
| **T2-1 沙箱与能力底座** | owner：`plugins/v4-compat/src/plugins/{mod.rs,instance.rs,files.rs}`、`crates/kernel/qexed_kernel/src/manifest.rs`；`Engine` 启用 fuel/epoch、能力清单解析与 `host_http_request`/DB 门禁；`Capabilities` 增 `wasm_fuel`/`max_memory_bytes` | 无新 crate；复用 wasmtime 48.0.7 `Config::consume_fuel`/`epoch_interruption` | `plugins/v4-compat` `cargo test --manifest-path plugins/v4-compat/Cargo.toml --all-targets --locked`；注入死循环 WASM，验证 ≤`tick_budget_ms` 中断且宿主无影响；`cargo tree -p qexed_server` 无 GPL 依赖 | 与 M34 T1、T31.2 无文件冲突；与 M33 P0-2..5 共享 `qexed_plugin_api` 时需串行合入该 crate |
| **T2-2 批量 outbox 与 EventBatch v2** | owner：`crates/status/qexed_play_world/src/external_bridge.rs`、`crates/plugin/qexed_plugin_api/src/bridge.rs`、`crates/plugin/qexed_plugin/src/process.rs`、`plugins/v4-compat/src/bridge.rs`；把 15 处单点 `dispatch` 收拢为每 tick 批量提交；补兴趣过滤与心跳/熔断计数 | 无新 crate | `cargo test -p qexed_play_world -p qexed_plugin -p qexed_plugin_api --locked`；`qexed_bench` 新增 `external-bridge` 场景：**25N 事件/秒下玩家 tick 阻塞 ≤0.5 ms、超时熔断计数可观测、丢事件有告警**；29 WASM 加载回归 | 与 M33 S33.3.1（`world.rs` 挂接）**同文件冲突** → 合并为同一工作流或严格串行；与 M35 P0-4（基准）共享 `qexed_bench_plugins` 需协调 |
| **T2-3 通用 WASM SDK 与热重载** | owner：`plugins/v4-compat/src/plugins/{mod.rs,instance.rs}`、独立示例仓库 `qexed-example-demo-plugins`（外部仓库，仅按需对接）；补 `qexed-plugin` 模板、清单版本/依赖校验、文件 watcher、不可卸载保留策略；映射设计文档 §17.4 Friendly/Core 双层 SDK | 可选 `notify`（进程桥侧） | 29 示例全加载/卸载/热重载各 ≥3 轮；重载失败自动回退旧版本 100%；`cargo clippy --manifest-path plugins/v4-compat/Cargo.toml --all-targets -- -D clippy::disallowed_macros` 0 error | 与 T2-2 串行（依赖 EventBatch v2） |
| **T2-4（条件触发）内核直载原型 `qexed_wasm_core`** | owner：新增 `crates/plugin/qexed_wasm_core` + `crates/plugin/qexed_plugin/src/wasm.rs` + `qexed_kernel/src/{engine.rs,event.rs}` 热点适配；核心模块批量 ABI v2、实例池（`InstancePre` + pooling allocator）、fuel/epoch、命令缓冲按 `(tick,region,seq)` 应用 | 新增 workspace crate；依赖 `wasmtime = "48.0.7"`（Apache-2.0 WITH LLVM-exception）、可选 `wit-bindgen` 仅冷接口；**禁止任何 GPL 依赖** | `qexed_bench` 10k 僵尸批量 AI：WASM 相对 T0 额外开销 ≤15%；超预算 WASM 1 tick 内中断/降级；`cargo tree -p qexed_server` 仅白名单新增 wasmtime 系；`cargo test --workspace --locked` 零回归 | 需 T2-1..3 完成且 §2.3 门禁触发；与 P3 区域化并发（D3）协同设计实例池 |
| **T2-5 统一主路径收口** | owner：`crates/plugin/qexed_plugin/src/{loader.rs,manager.rs}`、`plugins/v4-compat`、`qexed_wasm_core`；`PluginRuntime::Wasm` 按清单 `abi`/`tier` 路由到进程桥或内核直载；统一权限/签名/审计 | 无新 crate | 同一插件在两条路径的 ABI 契约测试 100% 一致；`qexed_bench all --strict` 全 `STRICT_OK`；54 协议 `--all-versions-parallel --jobs 8` 54/54 零回归 | 依赖 T2-4 与 P2 玩法 |

> 所有 Docker 验收统一使用 `vsc-qexed_r1` 镜像 + 独立 target/cargo volume + `--cpus 4`；禁止停/启 5 服、禁止操作桌面/游戏窗口。

## 3. T3（Bukkit/Paper JVM 桥）路径评估与决策建议（解决 SI-1）

### 3.1 三条路线对比

| 维度 | ① T3 JVM 桥（外部子进程 + Bukkit/Paper API 子集或完整桥） | ② Rust 重写 / 等价 API 替代 | ③ 回滚 / Staged 混合 |
|---|---|---|---|
| **工作量（粗估）** | MVP 25–40 人日（进程/协议/`plugin.yml`/事件/命令/权限/调度/配置）；B1 全量 40–60 人日；B2+B3 再 80–150 人日（含经济/占位符/PDC/容器/实体/展示/计分板/表单） | rpg1 43 自研插件逐个按能力重写 ≥150–300 人日（`.opencode/docs/rpg-plugin-capabilities.md` P0–P3 合计约 90–150 人日仅宿主能力，不含插件业务逻辑）；第三方 Dominion/LuckPerms/floodgate/PlaceholderAPI 还需等价实现 | 低（1–3 人日恢复 Paper 配置/插件）；混合方案则需保留两套运行时运维 |
| **兼容覆盖率** | 纯 `org.bukkit.*` 插件可达 B1 12/12、B2 多数；**NMS/内部实现类不可兼容**（如 `Dominion/versions/v26_3` 的 `NMSDialogFactoryImpl`、`PistonGuard` 的 NMS 分支）；LuckPerms/PlaceholderAPI/Vault 需服务桥或等价注册 | 只覆盖重写过的插件，第三方 jar 覆盖率≈0；业务语义易漂移 | 回滚：Paper 侧 57/57 可用但 qexed 0；混合：核心底座 qexed + 剩余 Paper 代理分流 |
| **性能（10k 实体 / Folia 区域并发）** | 逐事件回调不可进热路径：靠事件兴趣过滤（反射 `@EventHandler` → 上报订阅集，未订阅零转发）+ 批量查询 + 直接缓冲 + 每插件看门狗；设计文档 §6.4/§17.2 明确「1 万规模下会慢」，只能定位兼容层。区域并行需 Folia `RegionScheduler` 语义适配后才能按区域调度 | 最优：T0/T1 批量 ABI 直接进入区域并行 tick，10k 僵尸 AI+物理目标 ≤8–10 ms（8 核） | 回滚 Paper 继承 Paper 单主线程 + Folia 可选；混合取决于分流边界 |
| **安全** | 子进程隔离：JVM OOM/崩溃/死循环不拖垮宿主；`-Xmx` 限额、心跳看门狗、每插件 tick 预算、仅暴露桥 API（不暴露内核类）、ClassLoader 隔离；风险是 JVM 子进程权限与反作弊/OP 边界需显式校验 | 同进程 T0 完全信任；T1 崩溃即宿主崩溃；权限由内核 `Capabilities` 统一强制 | 回滚无新攻击面；混合需维护两套权限/封禁/反作弊口径 |
| **许可证/分发** | 宿主 MIT 不链接 JVM 实现；桥 jar 与测试插件独立 workspace（独立 GPL 或 MIT 均可）；**仅实现 `org.bukkit.*` API 语义，不复制 Paper/CraftBukkit 源码**（本地 `paper/LICENSE.md` 为 GPL-3.0 + 大量 MIT 贡献）；分发需自带/指定 OpenJDK 25（`paper/build.gradle.kts:17`） | 全自有 MIT 代码，分发最干净 | 回滚零许可风险 |
| **维护成本** | 需长期跟进 Bukkit/Paper API 变更与 rpg1 插件版本；但边际成本随 API 覆盖递减 | 每插件独立维护，随上游业务变更持续重写，边际成本递增 | 双栈运维/数据迁移成本最高 |

### 3.2 决策 D1 与推荐架构

**推荐：路线① 子进程 JVM 桥为主 + 路线② 仅用于底座/高吞吐玩法 + 路线③ 保留回滚副本为失败兜底。** 与 `server-parity-roadmap.md` §4 D1 一致，并补充以下硬约束：

1. **进程隔离而非同进程 JNI 作为默认**：设计文档 §6.2 建议先 JNI 再保留切换子进程能力；鉴于 5 服生产可用性与 SI-1 风险，**直接以子进程为默认**，保留 `BridgeTransport` 抽象以便未来评估同进程优化，但不把 JNI 引入 MIT 宿主依赖图（不新增 `jni` crate 到 `qexed_server`）。
2. **明确不兼容边界**：`net.minecraft.*`、`org.bukkit.craftbukkit.*`、直接依赖 CraftBukkit 内部字段/NMS 反射的 jar（如 `Dominion` 26.3 NMS 分支、`PistonGuard` NMS 功能）不在兼容清单内；文档化「不兼容清单 + 等价原生替代」，禁止为个别插件破坏桥的抽象。
3. **与内核/PlayWorld/区域调度对接**：
   ```
   qexed_server (MIT) ── process v2 帧(本地 TCP/stdio) ── qexed_bukkit_bridge (独立 JVM 子进程, OpenJDK 25)
        │  HookRegistry / CoreSdk / KernelShared                 ├─ org.bukkit.* 兼容实现（独立编写）
        │  PlayWorld 快照 + 批量视图 + 命令缓冲                    ├─ PluginClassLoader（每 jar 一个）
        │  Phase::PreTick/PostTick + 未来 Region 任务路由          └─ JavaPlugin / @EventHandler / BukkitScheduler
   ```
   - **线程/阶段模型**：Bukkit「主线程」语义映射为内核 `BukkitSync` 阶段（在 `Phase::PreTick` 之后、`Phase::PostTick` 之前单线程串行执行同步任务，保证 Bukkit 单线程假设）；`runTaskAsynchronously` / Paper `AsyncScheduler` 走内核异步线程池，只允许读快照，写回统一经 `CommandQueue` 在阶段末按 `(tick, region, seq)` 应用。`Bukkit.getScheduler()` 在 P3 Folia 区域化后逐步映射到 `RegionScheduler`/`EntityScheduler`/`GlobalRegionScheduler`（参考本地 Paper 26.3 `paper-api/.../threadedregions/scheduler/` 与 Folia `0002-Region-scheduler-API.patch`；**未标记 `folia-supported` 的插件限制在单区域/兼容模式**）。
   - **减少跨进程往返**：宿主侧维护事件订阅位图（Java 侧反射 `@EventHandler` 上报事件类集合 → `OP_SUBSCRIBE`）；每 tick 收集冷事件为 `EventBatch v2`（与 T2 共用），批量提交一次 `dispatch`；`PlayerMove`/`EntityDamage`/`BlockPhysics` 类热事件默认不派发或按 N tick 合并，**禁止逐实体 tick 回调**。世界/方块/实体查询优先批量视图（区域切片 + `ByteBuffer`/紧凑二进制），单句柄调用仅限冷路径。
   - **插件发现/加载/隔离/崩溃恢复/热重载**：解析 `plugin.yml`（`name/main/version/api-version/load/depend/softdepend/loadbefore/commands/permissions/libraries`，实证见 `entity_level/.../plugin.yml`、`pyrpc/.../plugin.yml`）；按依赖拓扑加载，每 jar 独立 `URLClassLoader`（父加载器=bridge API，隐藏宿主/内核类）；`libraries` 仅允许白名单 Maven 坐标或本地离线缓存（避免生产环境任意联网拉包）；心跳超时（≤1000 ms）或子进程退出 → 记录 crash report、自动重启并按重启前清单重放启用，**宿主不掉线、世界与玩家数据零损失**；重载尽力丢弃 ClassLoader，静态引用无法释放的库保留至下次进程重启（借鉴 Pumpkin `LibraryInUse`/`CommandsResident` 策略）。
   - **看门狗与预算**：单插件同步任务 >10 ms 告警、>50 ms 连续 3 次自动禁用；`PluginBudget` 统一记账；`-Xmx` 默认 1–2 GB 可配；JVM 崩溃计数与重启退避纳入 RCON `plugins`/`tps` 输出。

### 3.3 MVP 第一批必须覆盖的 Bukkit API 清单（按 rpg1 46 插件源码依赖）

> 分级原则：**P0（MVP/B1 优先，决定能否加载并跑通基础插件）→ P1（B2 核心玩法）→ P2（B3 场景与第三方等价）**。全部为 `org.bukkit.*` 公开语义的独立实现，不含 NMS。

| 级别 | API 组（具体类/接口） | rpg1 源码/文档实证 | 宿主对接点 |
|---|---|---|---|
| **P0** | 插件模型与生命周期：`plugin.yml`、`JavaPlugin`、`PluginManager`、`Plugin`、`PluginDescriptionFile`、`Server`/`Bukkit`、`Logger`、`getDataFolder`、`getConfig`、`saveConfig`、`PluginClassLoader` | 43 自研插件均含 `plugin.yml`；`entity_level`/`pyrpc` 声明 `api-version: '26.3'`、`load: POSTWORLD` | `qexed_kernel::PluginManifest`/`PluginPaths`、`qexed_plugin::PluginLoader`（新增 `JvmLoader`） |
| **P0** | 事件总线：`Event`/`Listener`/`@EventHandler`/`EventPriority`/`ignoreCancelled`/`HandlerList`；`PlayerJoinEvent`/`PlayerQuitEvent`/`AsyncPlayerChatEvent`/`AsyncChatEvent`/`PlayerCommandPreprocessEvent`/`PlayerMoveEvent`/`BlockBreakEvent`/`BlockPlaceEvent`/`PlayerInteractEvent`/`InventoryClickEvent`/`InventoryDragEvent`/`PlayerItemConsumeEvent`/`EntityDamageEvent`/`EntityDeathEvent`/`CreatureSpawnEvent`/`PlayerDeathEvent`/`PlayerRespawnEvent` | `database/SessionListener.java`、`entity_level`、`no_advancement`、`inventory_lock`、`level_stats`、`spawn_level` 等 | `qexed_kernel::EventBus`、`qexed_play_world/src/world.rs` 15+ `dispatch` 点、`qexed_plugin_api::bridge::ExternalEvent` |
| **P0** | 命令与权限：`CommandExecutor`/`TabCompleter`/`CommandSender`/`ConsoleCommandSender`/`Player`、`plugin.yml` commands/aliases/permission/usage、`Permissible`/`Permission`/`hasPermission`/OP/default(op\|true\|false)、`TabComplete` | `entity_level/.../plugin.yml`、`qexed-wiki/WikiPlugin.java`、`Limiter` | `qexed_plugin_api::PluginCommandDefinition`、`qexed_sdk_core::server_command.rs`、`qexed_play_world/src/commands.rs`；LuckPerms 走服务注册/代理侧等价 |
| **P0** | 调度器：`BukkitScheduler::{runTask,runTaskLater,runTaskTimer,runTaskAsynchronously,runTaskTimerAsynchronously,cancelTask}`、Paper `buildTask(...).repeat(...).schedule()`、`ScheduledTask` | `daoshi/DaoshiPlugin.java`、`wraith/plugin-src/.../WraithPlugin.java`、`pyrpc/PyrpcDispatcher.java`、`qexed-playqueue`、`qexed-match` 等 40+ 调用点 | `qexed_kernel::schedule::{Scheduler,CommandQueue}` + 异步池；P3 对齐 Paper/Folia `RegionScheduler` |
| **P0** | 配置与数据目录：`YamlConfiguration`/`FileConfiguration`/`ConfigurationSection`/`MemorySection`/`YamlConfiguration.loadConfiguration`, `save`, `getKeys` | 全量自研插件 `getConfig()`/`reloadConfig()`；`qexed-story/tests/StoryDialogRegression.java` | `qexed_kernel::PluginPaths::plugin_config_file_at`/`plugin_data_dir_at`（`crates/config/qexed_config/src/config_path.rs`），YAML 由 Java 侧实现 |
| **P0** | 插件消息通道：`PluginMessageListener`/`PluginMessenger`、`Player.sendPluginMessage`、`registerIncomingPluginChannel`；`floodgate:netease`、`floodgate:form`、`bungeecord:main` | `pyrpc/PyrpcDispatcher.java`（MessagePack+zlib，约 90 `qexed_*`）、`qexed-core/FormsImpl`、`zeroauth` | `qexed_play_world` 双向 `custom_payload`（M33 S33.3.1）、`ExternalEvent::PluginMessage`/`ExternalAction::SendPluginMessage` |
| **P0** | 基础对象：`Location`/`World`/`Material`/`NamespacedKey`/`GameMode`/`Sound`/`Component`(Adventure)/文本序列化 | 全量插件 | `qexed_play_world::dimension`、`qexed_play_world::registry`、`qexed_translate` 代际映射 |
| **P1** | 世界/方块/区块：`Block`/`BlockState`/`BlockData`/`World::{getBlockAt,setBlockAt,getChunkAt}`/`ChunkLoadEvent`；保护查询（Dominion 等价） | `QexedBlockView`、`DominionFreeze`、`PistonGuard`、`qexed-instance` | `PlayWorld::{get_block_in,set_block_in}`、`ExternalAction::{SetBlock,BatchSetBlocks,RegisterEditRegion,SetBlockViewerOverride}` |
| **P1** | 实体/属性/PDC：`Entity`/`LivingEntity`/`Player`/`Attribute`/`AttributeInstance`、`PersistentDataContainer`（`NamespacedKey` 命名空间 KV）、`EntityType`、`ArmorStand`/`ItemDisplay`/`TextDisplay`/`BlockDisplay`、自定义名 | `entity_level`、`level_stats`、`mob_stack`、`entity_model`、`QexedScene`、`QexedDaoshi` | `PlayWorld::EntityRecord` 扩展、`ExternalAction::{EntitySetDisplay,EntitySetAttributes,SetHealth,EntityUpsert}`、`EntityAiTick` 批量 |
| **P1** | 物品/背包/容器：`ItemStack`/`ItemMeta`/`CustomModelData`/`Enchantment`/`PotionMeta`/`Inventory`/`InventoryHolder`/`InventoryView`/`ShapedRecipe`/`Recipe`、铁砧/附魔/熔炉 | `QexedElement`、`QexedSoulBanner`、`QexedVending`、`QexedStory`、`QexedWiki` | `player.rs::ItemStack` 扩展（组件/NBT/耐久）、`menus.rs`、`ExternalEvent::{CraftingRecipe,CraftItem,EnchantingOptions,Furnace*,ItemDurability}` |
| **P1** | 经济/Placeholder/服务注册：`ServicesManager`/`ServicePriority`、`Vault Economy`（`net.milkbowl.vault.economy.Economy`）、`PlaceholderAPI`（`me.clip.placeholderapi.expansion.PlaceholderExpansion`、`%xxx%` 格式化） | `money/MoneyService`（VaultHook）、`chat/QexedExpansion.java`、`PlaceholderAPI` 部署于 lobby | `v4-compat/src/plugins/economy.rs` 语义、`qexed_plugin_api::placeholders.rs`、`ExternalEvent::Placeholders`；由桥 jar 注册为 Bukkit 服务 |
| **P1** | HUD/表现：`Title`/`ActionBar`/`BossBar`/`Scoreboard`/`Sidebar`/`TabList`/`PlaySound`/`Advancement`、Adventure `Component` | `inventory_lock`、`QexedWraith`、`QexedBgm`、`NoAdvancement`、`nameplate` | `ExternalAction::{SetTitle,SetActionBar,BossBar,SetScoreboardLines,PlaySound}`、`AdvancementGrant`；`pyrpc` 表现通道优先 |
| **P1** | 基岩表单与 Floodgate：`floodgate:form` 表单、FloodgateApi 等价、BedrockFormResponse | `QexedCore`、`Dominion`、`QexedWiki` | `ExternalAction::SendBedrockForm`、`ExternalEvent::BedrockFormResponse`（当前桥丢弃，需补） |
| **P2** | 存储/DB：`database` 连接池（MySQL/SQLite/Redis）、会话锁、跨服 pub-sub；`Mail`/`Task`/`Guild`/`Pass`/`Sync` 业务接口 | `database/DatabasePlugin.java`、`mail`、`task`、`guild`、`pass`、`sync` | 宿主注册中性 `PluginService`（KV/SQL/Redis/PubSub/Lock）或允许受控子进程直连（凭据不进日志） |
| **P2** | 区域保护/世界编辑/领地：`DominionAPI` 等价、`WorldEdit` 批量编辑等价、`RegionScheduler`（Folia 适配） | `Dominion`、`DominionFreeze`、`WorldEdit`、`WorldGuard`、`QexedInstance` | `ExternalAction::BatchSetBlocks`、`RegisterEditRegion` 权限矩阵；P3 区域所有权（D3） |
| **P2** | NPC/寻路/刷怪/任务/弹射物：`npc`、`Pathfinding`、`SpawnProjectile`、`ProjectileHitPlayer`、`CustomEntities` | `QexedStory`、`QexedSpawner`、`QexedRpgEncounter`、`Navigation`、`npc` | `PluginEvent::Pathfinding`、`EntityAiTick`、`CustomEntities`、弹射物系统 |

**明确不支持（写入兼容矩阵与加载拒绝日志）**：`net.minecraft.*` / `org.bukkit.craftbukkit.*` 内部类与 NMS 反射；依赖 Spigot/Paper 私有实现细节的插件（`Dominion` 26.3 NMS 对话框实现、`PistonGuard` NMS 逻辑）；需要字节码注入/Mixin 的插件；假定同进程直接访问宿主内存的 native jar。对这些插件提供「等价原生服务」或「仅加载兼容子模块」的降级策略，并登记到 `.opencode/sync-issues.md` 的不兼容清单。

### 3.4 测试方案（Java 测试插件集 / Docker 隔离 / 无游戏窗口、不停服）

1. **自写 Java 测试插件集**（独立 `qexed-bukkit-bridge-tests` 仓库/workspace，MIT，不复制第三方 jar）：
   - `T3SmokePlugin`：`plugin.yml` 声明 commands/permissions/depend/softdepend、`JavaPlugin.onEnable/onDisable`、`YamlConfiguration` 读写、`getDataFolder`、`Logger`。
   - `T3EventPlugin`：注册 `@EventHandler` 多优先级 + `ignoreCancelled` + 取消回写，覆盖 PlayerJoin/Leave/Chat/Command/BlockBreak/Place/EntityDamage/Death/InventoryClick。
   - `T3SchedulerPlugin`：`runTask`/`runTaskLater`/`runTaskTimer`/`runTaskAsynchronously`/`cancelTask`/Paper `buildTask`，断言主线程语义与取消。
   - `T3ServicePlugin`：注册/获取 Vault Economy 与 PlaceholderAPI 等价服务，断言 `%money%`、扣款/转账原子性。
   - `T3MessagingPlugin`：双向 `custom_payload`（`floodgate:netease` 注入 MessagePack+zlib 帧、`floodgate:form` 表单响应）。
   - `T3InventoryPlugin`：PDC 读写、ItemStack 自定义名/Lore/CustomModelData、容器点击与菜单。
   - `T3HudPlugin`：Title/ActionBar/BossBar/Scoreboard/TabList 断言出站帧（复用 `qexed_play_world` 官方 codec 校验方法）。
   - `T3CrashPlugin`：主动 `System.exit(1)` / 死循环 / OOM 注入，验证子进程隔离与自动重启。
2. **真 jar 回归**：从 `E:\浅屿闲游\server\rpg1\plugins` 与 `plugin_inventory.json` 挑选 B1 批次真实 jar（只读复制到 Docker 测试卷，**严禁触碰运行中的 5 服目录**），用 `qexed_server --test ...` 或集成测试 harness 加载并断言 `plugins` 报告、RCON `plugins`/`list`、命令执行与事件响应。
3. **Docker 隔离约束**：`vsc-qexed_r1` 镜像 + 独立 target/cargo volume + `--cpus 4`，另装 OpenJDK 25（对齐 `paper/build.gradle.kts:17`）；Java 子进程与测试客户端均在同一容器内；不启动桌面/游戏窗口，使用 `qexed_protocol_test` 无头原版客户端（26.1/26.3/26.4.1）与协议帧注入验证；禁止停/启 5 服。
4. **黄金/回归门禁**：每阶段跑 `cargo check --workspace --all-targets`、`cargo test --workspace --locked`、`cargo clippy --workspace --all-targets -- -D clippy::disallowed_macros`、`qexed_bench all --strict`、`qexed_protocol_test --all-versions-parallel --jobs 8`（54/54 且 54 headless=Play）、`cargo tree -p qexed_server` 许可守卫；代码/文档分离提交并 PR 合并。

### 3.5 T3 分阶段任务与量化验收

| 阶段 | 任务与文件所有权（唯一 owner） | 新增 crate / 依赖 | 量化验收（Docker 隔离） |
|---|---|---|---|
| **T3-0 进程/协议原型与不兼容清单** | owner：新增 `crates/plugin/qexed_bukkit_host`（MIT，子进程管理/帧协议，可复用 `qexed_plugin::process` v2 骨架）+ 独立 `plugins/bukkit-bridge`（Java，OpenJDK 25）；输出不兼容清单 | 宿主新增 MIT crate，**不新增 `jni` 依赖**；Java 侧独立 Gradle，仅 `org.bukkit.*` 兼容 API 自写 | 子进程启动/Ping/Describe/Shutdown ≤2 s；`System.exit(1)` 后宿主 ≤1000 ms 检测并自动重启；`cargo tree -p qexed_server` 无 GPL/JVM 嵌入依赖；不兼容清单文档落地 |
| **T3-1 MVP：`plugin.yml` + 事件 + 命令 + 权限 + 调度 + 配置** | owner：`plugins/bukkit-bridge/src/main/java/.../{loader,event,command,permission,scheduler,config}/`、`crates/plugin/qexed_bukkit_host/src/{protocol,dispatch}.rs`、`crates/status/qexed_play_world/src/external_bridge.rs`（与 T2-2 共用 EventBatch v2，需串行） | Java 侧 `snakeyaml`/Gson（仅桥 jar）；宿主复用 `EventBatch v2` | `T3SmokePlugin`/`T3EventPlugin`/`T3SchedulerPlugin` 全绿；**B1 批次 ≥8/12 个真实插件 jar 成功加载且 `failed=0`**（`pyrpc`/`database`/`no_advancement`/`QexedJoinShield`/`QexedZeroAuth`/`sync`/`Limiter`/`nospawn` 优先）；事件兴趣过滤下未订阅事件 **0 次跨进程转发**；命令/权限拒绝/OP 边界测试通过；YAML 配置往返一致 |
| **T3-2 世界/方块/实体/物品/背包/PDC/消息通道** | owner：`plugins/bukkit-bridge/.../{world,entity,item,inventory,messaging}/`、`crates/status/qexed_play_world/src/{world.rs,player.rs,menus.rs,codec.rs}`（与 M33 S33.3.1 同文件，**必须合并工作流**） | 无新宿主依赖 | `T3InventoryPlugin`/`T3MessagingPlugin` 全绿；`floodgate:netease` 双向帧注入回环通过（MessagePack+zlib，≥10 个 `qexed_*` 事件名 schema 快照）；B1 12/12（36 jar）加载且核心功能可用；**10k 实体场景**：未订阅事件零转发、事件批 ≤1 次 IPC 往返/tick/插件组、玩家 tick 阻塞 ≤1 ms、50 ms MSPT 预算内 |
| **T3-3 经济 / PlaceholderAPI / HUD / BossBar / 计分板 / 表单** | owner：`plugins/bukkit-bridge/.../{services,hud,forms}/`、`crates/plugin/qexed_plugin_api/src/bridge.rs`、`crates/status/qexed_play_world/src/world.rs` | 无新宿主依赖 | `T3ServicePlugin`/`T3HudPlugin` 全绿；Vault Economy 并发扣款/回滚零漂移；`%money%`/`%level%` 等占位符格式化与 `PlaceholderExpansion` 注册通过；真实 Title/ActionBar/BossBar/Scoreboard 出站帧经官方 codec 解码 VERIFIED；`SendBedrockForm`/`BedrockFormResponse` 不再丢弃；B2 ≥15/22 插件加载（≥45/61 jar） |
| **T3-4 服务化存储 / 跨服 / 领地等价 / Folia 适配** | owner：`plugins/bukkit-bridge/.../{storage,region}/`、`qexed_kernel/src/{schedule.rs,world.rs}`（与 P3 D3 同文件，串行）、`crates/plugin/qexed_plugin_api/src/bridge.rs` | 可选中性 `PluginService` 契约 crate（MIT） | `database`/`Money`/`Task`/`Guild`/`Mail`/`Sync`/`Dominion` 等价依赖通过 Docker SQLite/Redis 集成；`folia-supported` 标记与 `RegionScheduler` 等价 API 通过单区域语义等价回归 + 跨区非法访问 fail-fast；**累计 ≥45/57 插件名、≥110/144 jar 可加载**（其余登记不兼容清单） |
| **T3-5 生产验收与 SI-1 解除** | owner：`.opencode/{sync-issues.md,todo.md,context.md,status.md}`、Docker 验收脚本、兼容矩阵文档 | 无 | B1/B2/B3 全量 57 插件名 / 144 jar 逐一标注 VERIFIED / DEGRADED / INCOMPATIBLE；回归零失败（workspace 测试 + 54 协议 + `qexed_bench --strict`）；1 小时 JVM 子进程稳定性压测无崩溃泄漏；SI-1 从 `blocked` 改为已解决或按 D1 触发条件显式回滚 |

> **性能护栏**：T3 是兼容层而非 10k 热路径。若单插件同步任务 >10 ms 告警、>50 ms 连续 3 次禁用；热事件（逐实体移动/伤害/AI）默认不逐实例派发给 Java，需插件显式声明并计入预算，否则拒绝启用。

## 4. 依赖 / 优先级与并发执行建议

### 4.1 未来 4–8 个里程碑顺序（建议编号，未改动 `.opencode/todo.md`）

> 现有进行项：`M30 T30.4`（SI-1）、`M31 T31.2`、`M33 T33.3`、`M34 T34.1`、`M35 T35.2–T35.5`。下列 M36–M43 为**建议排期**，实际编号以 Commander 在 todo 中登记为准；每批均须 Docker 隔离验收 + 零回归 + 代码/文档分离 PR。

| 顺序 | 建议里程碑 | 对应路线图/决策 | 前置依赖 | 交付与验收门禁 |
|---|---|---|---|---|
| 1 | **M36：隔离验收底座与真实 PlayWorld 基准**（P0-4） | M35 P0-4 / D5 | 无 | `qexed_bench` 增 `chunk-encode`/`chunk-stream`/`block-edit-persist`/`external-bridge`/`play-tick`/`connect-load`；`STRICT_OK` + JSON 基线存档 |
| 2 | **M37：M33 P0-2..5 宿主能力补齐**（与 M34 收口并行） | M33 S33.3.1 / M35 P0-2 | M36 基准（可并行启动） | `MiningSpeed`/`BlockDrops`、命名空间 KV + 属性模型、物品扩展 + 真 Title/ActionBar、双向 `custom_payload`；`pyrpc` 帧注入回环通过 |
| 3 | **M38：M34 T1 Native 收口 + T31.2 v4→r1 功能矩阵** | M35 P0-1/P0-3 / P0-5 | M36 | `cargo test -p qexed_plugin --test native_plugin` 全绿；v4 功能矩阵定首批 P1 移植清单（与 M37/M35 去重） |
| 4 | **M39：T2-B 进程桥收敛（T2-1..T2-3）** | M35 P2-2 / D2 | M36 + M37（`external_bridge` 同文件） | fuel/epoch + 能力门禁 + `EventBatch v2` 批量 outbox + 29 WASM 热重载；25N 事件/秒 tick 阻塞 ≤0.5 ms；宿主 `cargo tree` 无 GPL |
| 5 | **M40：T3 JVM 子进程桥 MVP（T3-0..T3-1）** | M35 P2-3 / D1 / SI-1 | M39 的 `EventBatch v2`（协议可并行设计，宿主调度串行合入） | 子进程崩溃隔离；B1 ≥8/12 真实 jar 加载；事件兴趣过滤零冗余转发；Java 测试插件集全绿 |
| 6 | **M41：原版玩法纵深与引擎 P0**（GTASA P0-1..4 + P1-2/1-3） | M35 P1 / D3 前置 | M36 + M37 | 异步批持久化、流式 ticket 去重、合成/熔炉/附魔/容器/方块更新；10k 僵尸 + 100k 熔炉真实链路基准达标 |
| 7 | **M42：T3 玩法扩展（T3-2..T3-3）+ 实体权威层** | M35 P2-1/P2-3 / SI-1 | M40 + M41 | B1 12/12（36 jar）、B2 ≥15/22；`pyrpc`/PDC/经济/占位符/HUD 覆盖；实体 SoA + 空间索引 + 10k 真服 tick |
| 8 | **M43：条件触发 T2-A 内核直载 + Folia 区域语义层（P3）** | M35 P2-2/P3 / D2 门禁 + D3 | M39 门禁触发 + M41/M42 + M43 区域所有权 | `qexed_wasm_core` 批量 AI ≤15% 开销；区域单写者 + `RegionScheduler` 等价 + 跨区 fail-fast + 并行加速 ≥2×；T3-4/T3-5 解除 SI-1 |

> 若 M40 在隔离环境达不到 §3.5 T3-1 门禁（≥8/12 B1 jar），按 D1 触发条件启动 SI-1 选项 3 回滚 Paper 的决策流程，M41/M43 仍继续服务于 qexed 原生玩法完善。

### 4.2 可并行工作流与文件所有权矩阵

| 工作流 | 范围 | 独占文件/目录（owner） | 与谁冲突 / 合入规则 |
|---|---|---|---|
| **W-A：M33 P0-2..5** | `MiningSpeed`/`BlockDrops`、KV/属性、物品扩展、真 Title/ActionBar、`custom_payload` | `crates/status/qexed_play_world/src/{world.rs,player.rs,codec.rs}`、`qexed_plugin_api/src/bridge.rs`、`plugins/v4-compat/src/bridge.rs` | **冲突最多**：与 T2-2、T3-2、T3-3、M41 同改 `world.rs`/`bridge.rs` → 作为主干，其他工作流只在其后按批次串行合入；`external_bridge.rs` 可由 T2-2 独占 |
| **W-B：M34 T1 Native 收口** | ABI v1、Loader、示例、测试、设计文档 §34 | `crates/plugin/qexed_native_abi/`、`qexed_plugin/src/native.rs`、`qexed_native_example/`、`qexed_plugin/tests/native_plugin.rs` | 与 W-A/W-C/W-D **零文件冲突**，可完全并行 |
| **W-C：M31 T31.2 v4→r1 功能矩阵** | 对照 `E:\code\qexed-v4-merge\crates\qexed\src` 输出命令/权限/经济/占位符/NPC/实体/容器/配方矩阵 | `.opencode/docs/` 新增矩阵文档（只读引用各仓库） | 与所有代码工作流零冲突，可完全并行；结论用于冻结 T3 API 优先级 |
| **W-D：M35 P0-4 基准与 CI 门禁** | `qexed_bench_plugins`、`qexed_play_world` 观测计数、GitHub Actions Docker/Linux/Windows | `crates/plugin/qexed_bench_plugins/`、`qexed_kernel/src/budget.rs`、`.github/workflows/` | 与 W-A 仅共享 `qexed_play_world` 观测计数（约定只增不改），其余零冲突；为 W-E/W-F 提供量化门禁 |
| **W-E：T2-B 进程桥收敛** | fuel/epoch、能力门禁、`EventBatch v2`、批量 outbox、热重载 | `plugins/v4-compat/src/**`、`qexed_plugin/src/process.rs`、`qexed_play_world/src/external_bridge.rs`、`qexed_plugin_api/src/bridge.rs` | 与 W-A 在 `bridge.rs` 冲突 → **W-A 先合入 `bridge.rs` 类型定义**，W-E 随后只增字段/方法；与 W-F 共享 `external_bridge.rs` 协议 → T2-2 先于 T3-1 |
| **W-F：T3 JVM 子进程桥** | 独立 Java 桥 jar + MIT 宿主 `qexed_bukkit_host` + 测试插件集 | `crates/plugin/qexed_bukkit_host/`、`plugins/bukkit-bridge/`、`qexed-bukkit-bridge-tests/`（新目录） | **T3-0 可与 W-E 完全并行**（只依赖 `process v1` 协议骨架）；T3-1 起依赖 W-E 的 `EventBatch v2`；T3-2 起与 W-A/W-E 共改 `world.rs` → 串行合入 |

**合入纪律**：同一文件禁止两个工作流同时修改；公共契约（`qexed_plugin_api::{bridge,event}`、`qexed_kernel::manifest`）变更由单一 owner 先合入并冻结版本，再向并行工作流开放；每批在 Docker（`vsc-qexed_r1` + 独立 target/cargo volume + `--cpus 4`）完成 `cargo check/test/clippy --workspace --locked` + `qexed_bench all --strict` + 54 协议矩阵后才可 PR。

### 4.3 不建议现在做的事

1. **不要现在把 wasmtime 加入宿主 workspace**（D2 门禁未触发），也不要并行维护 `WasmLoader` + `v4-compat` 两套事件口径；这会造成 §2.2 的双运行时分裂且拿不到性能收益。
2. **不要采用同进程 JNI 嵌入 JVM**（设计文档 §6.2 的初版建议已在路线图 D1 修正为子进程优先）；同进程 JVM 崩溃/OOM 会直接拖垮运行中的 5 服。
3. **不要在 `Scheduler` 仍是顺序、`PlayWorld` 仍是全局 `Mutex` 的前提下直接多线程化或开启 Folia 式并行 tick**（D3）；先做区域所有权与线程上下文检查的语义层。
4. **不要以“57 插件全量兼容”为 MVP 目标**，也不要承诺兼容 NMS/CraftBukkit 内部类；先按 B1/B2/B3 分批给出 VERIFIED / DEGRADED / INCOMPATIBLE 矩阵。
5. **不要在宿主内复制/移植 v4-compat 或 v4 的 GPL 源码**，也不要把 `mongodb`/`mysql_async`/`redis`/`rusqlite` 拉入 MIT 宿主依赖图；`cargo tree -p qexed_server` 必须作为持续门禁。
6. **不要盲目还原 v4 全部服务端功能到 r1**（T31.2 应以功能矩阵与 M33/M35 去重后定首批）；不要为 29 个示例插件重写 WIT 组件模型版本。
7. **不要触碰运行中的 5 服、桌面或游戏窗口做验证**；`pyrpc` NetEase 客户端观感在无网易客户端环境下只做协议帧注入回环，不宣称画面级已验证（SI-2 边界）。

### 4.4 待用户决策（技术决策，默认建议已给出，不阻塞推进）

| # | 决策点 | 默认建议与回退策略 | 影响范围 |
|---|---|---|---|
| **U1** | 是否接受 **T3 外部子进程 JVM 桥**（含 OpenJDK 25 运行时与 `-Xmx` 资源上限）作为 SI-1 主路径 | 默认接受子进程隔离（推荐 `-Xmx` 默认 1–2 GB、心跳 1000 ms）；若不接受子进程，则只能走路线② Rust 重写或路线③ 回滚 Paper，需在 M40 立项前定案 | D1、M40–M43、SI-1 |
| **U2** | T3 兼容目标范围与第三方 jar 处理策略 | 默认「B1→B2→B3 分批 + NMS 明确拒绝 + LuckPerms/Dominion/floodgate/PlaceholderAPI 走服务桥或代理侧等价」；不追求 144 jar 100% 原样运行 | T3 API 清单、兼容矩阵 |
| **U3** | 当 §2.3 量化门禁触发时，是否允许 `wasmtime`（Apache-2.0 WITH LLVM-exception）进入 MIT 宿主 workspace | 默认「触发即允许，仅白名单 wasmtime 系依赖 + NOTICE 审计，绝不引入 GPL」；未触发则一直保持 B 单路径 | D2、M43 T2-A |
| **U4** | 示例插件仓库默认 MITNC 1.1（含使用主体限制）是否作为长期生态基座 | 默认继续只复用 MIT 许可的 `qexed_plugin_sdk`/`qexed_plugin_api` 契约与 ABI，不把 MITNC 示例源码并入宿主；长期由用户决定是否更换示例仓库许可 | 生态/分发、T2-3 |
| **U5** | 生产 5 服切换节奏：qexed 原生能力就绪前是否维持 Paper 回滚副本 | 默认保留 `E:\浅屿闲游\.qexed-rollback-20261226-222903` 直到 T3-5 SI-1 解除；验证全部在 Docker，不停/启现有 5 服 | SI-1、发布风险 |

---

## 5. 参考文件索引

- **qexed 宿主**：`Cargo.toml`、`crates/kernel/qexed_kernel/src/{manifest,plugin,engine,schedule,event,events,budget,world}.rs`、`crates/plugin/qexed_plugin/src/{lib,loader,manager,hooks,native,process}.rs`、`crates/plugin/qexed_sdk_core/src/{abi,remote,engine,slot,command}.rs`、`crates/plugin/qexed_plugin_api/src/{bridge,event,payload,placeholders}.rs`、`crates/status/qexed_play_world/src/{world,player,codec,menus,registry,dimension,external_bridge}.rs`、`crates/plugin/qexed_play_plugin/src/lib.rs`、`crates/config/qexed_config/src/config_path.rs`、`crates/plugin/qexed_bench_plugins/`。
- **GPL / 独立进程**：`plugins/v4-compat/{Cargo.toml,src/bridge.rs,src/plugins/{mod,instance,economy,event,files,host,instance,structured_storage}.rs,src/bin/qexed_v4_compat.rs}`；参考 `E:\code\qexed-v4-merge\crates\qexed\src`（仅语义，不复制）。
- **示例与 SDK**：`E:\code\qexed-example-demo-plugins`（29 个 WASM、`qexed_plugin_sdk`、`qexed_plugin_api`、`README.md`、`LICENSE`）。
- **rpg1 实证**：`.opencode/docs/rpg-plugin-capabilities.md`、`E:\浅屿闲游\源码`（`pyrpc`、`daoshi`、`wraith`、`element`、`entity_level`、`chat`、`money`、`Dominion`、`LuckPerms`、`qexed-story`、`qexed-vending`、`qexed-core` 等）、`E:\浅屿闲游\test_reports\2026-11-27\qexed_migration_report.md`、`E:\浅屿闲游\.qexed-rollback-20261226-222903`。
- **对标参考**：`E:\code\pumpkin-sparse/AGENTS.md` 与 `%TEMP%\opencode\pumpkin`（v0.2.1 WIT）；`E:\code\paper-fork-qyxy\paper`（`LICENSE.md`、`gradle.properties`、`build.gradle.kts`、`paper-api/.../threadedregions/scheduler/`）；`E:\code\codes\地下世界服务器\Folia`（`folia-api/paper-patches/features/0002-*`、`0003-*`、`folia-server/src/minecraft/java/io/papermc/paper/threadedregions/**`；区域边界算法「公开架构/待核实」）；`E:\code\pumpkin-sparse`、`E:\code\codes\地下世界服务器\Folia\REGION_LOGIC.md`。
- **既有分析**：`.opencode/docs/server-parity-roadmap.md`（P0–P4、D1–D7、Top-10）、`.opencode/docs/plugin-system-design.md`（§3/§4/§5.6/§6/§11/§15/§16/§17.2/§17.4/§20.4/§20.6）、`.opencode/docs/gtasa-windows-matching-analysis.md`、`.opencode/todo.md`、`.opencode/sync-issues.md`。

---

## 附录 A：决策登记（建议追加到 `.opencode/context.md`，本文不改动该文件）

```text
D2（2026-12-27）：T2 WASM 先统一到 plugins/v4-compat 进程桥（B 增强：fuel/epoch + 能力门禁 +
EventBatch v2 + 批量 outbox + 热重载），宿主 workspace 保持零 wasmtime/GPL 依赖；
仅当真实 PlayWorld 25N 事件/秒下批量 outbox 后仍 >2 ms/tick 阻塞、或 10k 批量 AI 相对 T0
开销 >15%、或出现必须进 tick 热路径的沙箱引擎（三选二）时，才引入 MIT 宿主 qexed_wasm_core
内核直载（A），形成统一 ABI v2 的 C 混合形态。

D1（2026-12-27）：T3 采用外部子进程 JVM 桥（不采用同进程 JNI，不兼容 NMS/CraftBukkit 内部类），
以路线② Rust 等价原生底座承接底座/高吞吐能力，路线③ Paper 回滚副本作失败兜底；
MVP 覆盖 plugin.yml/事件/命令/权限/调度器/YAML 配置/插件消息，按 B1→B2→B3 分批验收 SI-1；
若 T3-1 无法加载 B1 批次 ≥8/12 插件或吞吐失守且优化无效，则按 SI-1 选项 3 回滚 Paper。
```


