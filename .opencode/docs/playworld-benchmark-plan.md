# 真实 PlayWorld 性能基准方案（qexed r1）

> 文档状态：只读分析产出（对应 `.opencode/todo.md` M35 / T35.4 / S35.4.2 与 M32.1 P2-4；路线图 P0-4）。
> 日期：2026-12-27。本文只做现状盘点、方案设计与可执行任务拆解，**不改动生产代码、不运行编译/测试/服务器、不触碰运行中的 5 服与桌面/游戏窗口、不派生子 Agent**。
> 权威依据：`E:\code\qexed_r1` 工作区源码、`.opencode/docs/server-parity-roadmap.md`（§1.2/§2.5/§3 P0-4/§4 D5）、`.opencode/docs/gtasa-windows-matching-analysis.md`（§3.2/§6/§7 ⑦）、`.opencode/docs/plugin-system-design.md`（§5/§10/§20）、`.opencode/todo.md`、`.opencode/status.md`。

## 0. 红线与口径约定

1. **不得用 Core SDK 切片数据替代真实 PlayWorld 链路数据**。现有 `qexed_bench all --strict` 11 项 `STRICT_OK` 只代表 Core SDK 批量 ABI + 6 阶段 `Scheduler` 的独立数据切片性能；真实链路（PlayWorld tick、779 编解码、`.mca` 持久化、广播、外部桥 JSON IPC）的基线必须单独建立、单独存档、单独汇报。
2. **先基线、后优化**：第一轮只建基线与计数不变量，不设激进阈值；阈值在真实基线落盘后按「基线 × 2–3 余量」设 smoke 线，再按 P1/P2 优化目标收紧。
3. **隔离纪律**：所有基准在 Docker（`vsc-qexed_r1` 镜像 + 独立 target/cargo volume + `--cpus 4`、`--network none`）运行；不启动 `qexed_server`、不监听生产端口、不挂载 5 服存档、不操作桌面/游戏窗口。
4. **许可隔离**：基准 crate 隶属 MIT 宿主 workspace，禁止依赖 `plugins/v4-compat`（GPL-3.0-or-later）或任何 GPL 源码。

---

## 1. 现有基准盘点

### 1.1 `qexed_bench` 已覆盖什么

入口：`crates/plugin/qexed_bench_plugins/src/main.rs`（bin `qexed_bench`），核心插件 `ZombiePlugin`/`FurnacePlugin`/`RedstonePlugin` 由 `StaticLoader` + `PluginManager` 加载，经 `CoreSdk` 与 `qexed_kernel::Scheduler` 驱动。CLI：`[all|zombies|furnaces|redstone|hot-events|registry|tick|empty-tick|plugin-call] [--count N] [--ticks N] [--active N] [--idle N] [--regions N] [--entries N] [--strict] [--json]`。`ScenarioResult` 统计 avg/p99、`strict_limit_ms` 与 `--json` 单行输出；`qexed_log::stdout_line` 输出（workspace 禁止 `println!`）。

| 场景 | 覆盖能力 | 已记录数据（release，`--strict`） |
|---|---|---|
| `zombies` | 10,000 实体 × 600 tick，96B `EntityRecord` 批量 ABI、行为槽 `tick_batch`、错峰与目标选择 | avg 0.2273 ms、p99 0.5963 ms/tick |
| `furnaces` | 100,000 活跃 + 1,000,000 空闲熔炉，`FurnaceBatch` 活跃位图 + `BlockEntityBatch` | avg 0.5089 ms、p99 1.0472 ms/tick；processed 20,100,000 |
| `redstone` | 100 区域 × 128 计划刻，`DedupMiddleware` + `OptimizedSignalEngine` 引擎替换/差分 | avg 0.7817 ms、p99 1.2640 ms/tick；signals 1,228,800 |
| `hot-events` | 10,000 实体 `HotEventTable<T>` 整批回调，零逐实体 FFI | avg 0.0224 ms、p99 0.0484 ms/tick |
| `registry-write` / `registry-read` | 能力清单校验 + 只追加 RawId / 100,000 次 RawId 查表 | 0.728 µs/entry；3.26 ns/lookup（< 5 ns 目标） |
| `tick` / `empty-tick` | 6 阶段调度 + 10k AI + 10k 活跃熔炉 + 1024 ABI 往返 / 空调度 | 0.2269 ms（p99 0.4632 ms）；0.0002 ms（p99 0.0003 ms ≈ 0.3 µs） |
| `plugin-call`（含 `-sdk`/`-require`） | 启用期缓存 `Arc` 的插件调用开销 | ≈ 3.1 / 40.8 / 52.7 ns/call，p99 ≤ 1 µs `STRICT_OK` |

累计结果：`qexed_bench all --strict` **11 项全 `STRICT_OK`**（最近证据见 `.opencode/todo.md` M29/M30；`plugin-system-design.md` §20.4/§29）。

### 1.2 局限（必须明确写入所有报告）

- **数据切片而非真实链路**：`qexed_sdk_core`/`qexed_bench_plugins` 自行构造 `EntityState`/`FurnaceState`/`RedstoneRegion` 切片，由 `Scheduler` 独立驱动；`qexed_server` 默认只加载示例插件，基准插件不随服务启动（`plugin-system-design.md` §20.6）。
- **未覆盖**：`PlayWorld` 每连接 `on_tick_for` 与 40ms/50ms 双时钟、779 `codec.rs` 编解码、`.mca` 持久化与写放大、区块流送队列/全局锁竞争、每玩家广播队列与实体同步、外部桥同步 JSON 跨进程往返、连接/登录/协议转译与网络压缩。
- **`--strict` 语义**：保守 smoke 回归门禁，**不是** §5.7 的 8 核 20 TPS 硬件验收目标；真实链路必须另立 MSPT/TPS 口径。
- **观测性缺口**：`PluginBudget`（`qexed_kernel/src/budget.rs`，`DEFAULT_TICK_BUDGET_MS=2.0`）只覆盖插件 tick，不覆盖 `qexed_play_world` 每连接路径；`PlayWorld` 无队列深度、生成/编码/写盘/锁等待/广播/桥接计数（gtasa §3.2 第 11 项）。

### 1.3 真实生产场景关键路径（代码映射）

| 关键路径 | 入口与调用链 | 已知瓶颈线索（gtasa §3.2，行号以最新代码重定位） |
|---|---|---|
| 连接 / 登录 / 入服 | `qexed_door`→`qexed_login`/`qexed_configuration`→`qexed_play::handle_play`（`crates/status/qexed_play/src/lib.rs`）→`PlayWorldHooks::on_play_enter`→`PlayWorld::spawn_frames_for`（`world.rs:761`）→`qexed_translate` 投影 | 出生视距 3 共 49 块，启动阶段区块帧集中下发；`send_play_frames` 逐帧 `send_raw` + `flush` |
| 区块流送 / 生成 / 编码 | `PlayWorld::chunk_in`（`world.rs:399`）→`core.generate_chunk_in`→`VanillaChunkSource`（`qexed_world_plugin/src/lib.rs`）→`World::generate_chunk`；后台 `background_worker`→`build_chunk_frame`→`level_chunk_with_light_payload`（`codec.rs:687-783`）→`ready`→`poll_ready_for` | 单 worker FIFO + 按玩家入队重复生成；`queue.contains` 线性扫；锁内编码；每 section 调色板 O(n·palette)；`ready` 全量 drain 重建；`generate_chunk` 不含装饰；`VanillaChunkSource` 全局 `Mutex<World>` |
| 方块编辑与 `.mca` 持久化 | `handle_inbound_for`→`set_block_in`（`world.rs:604`）→`persist_chunk_in`（`world.rs:534`）→`nbt_chunk::to_nbt_bytes`→`qexed_world::region::write_chunk`；`on_exit` 全量刷脏 | 全局 `chunks` 锁内全量 NBT 编码；`.mca` 每次整文件读/写/flush；写失败 `let _ =` 吞掉；单块编辑写放大数 MB |
| 玩家移动 / 区块中心更新 | `handle_move_player_for`（`world.rs:1585`）→`update_center_for`（`world.rs:1076`）→`dispatch(PlayerMove)` | 每移动包重建 `HashSet<(i32,i32)>`；每块重复锁 `chunks`；每移动包同步跨进程 `dispatch` |
| 实体 / 受管实体广播 | `world.rs:95 EntityRecord`、`entities: Mutex<HashMap<String, EntityRecord>>`、`ExternalAction::{EntityUpsert,EntityMove,EntityRemove}`→`apply_entity_upsert`（`world.rs:3144`）、`broadcast_except_in`（`world.rs:1049-1083`） | 无空间索引/tracked 差量；广播 `frames.to_vec()` 深拷贝、无界无合并、全维度扫描；每实体每玩家无去重 |
| 外部桥 JSON 进程往返 | `external_bridge::dispatch`→`dispatch_batch`（`external_bridge.rs:89-124`）→`EventBatch::to_json`→`CoreSdk::call_remote`→`ActionBatch::from_json`；`qexed_plugin/src/process.rs` 单在途 + 30s 超时 | N 玩家 × 25Hz = 25N 次串行跨进程往返/秒；`on_tick_for` 每玩家每 tick 一次 `PlayerTick`；插件慢直接阻塞连接循环 |
| 每连接 tick / 全局 tick | `PlayWorldHooks::tick_interval()=40ms`、`on_tick`→`on_tick_for`（`world.rs:1197`）；`qexed_server/src/main.rs` 全局 `QEXED_TICK_INTERVAL_MS=50ms` + `run_live_tick()` | 双时钟不同步；`on_tick_for` 内含生存/挖掘/存档/广播/时间同步/外部事件，无法按阶段归因 |

---

## 2. 真实 PlayWorld 基准方案

### 2.1 场景清单（按优先级）

| 优先级 | 场景名 | 覆盖链路与规模 | 核心指标 | 依赖 / 阶段 |
|---|---|---|---|---|
| ① | `chunk-encode` + `chunk-stream` | 典型区块（全空气/均质/多调色板/含流体）× 64 重复编码 100 次；`FastChunkSource` + 视距 3，1/4 玩家连续移动 100 步并每 tick `poll_ready_for` | ns/块、p99、编码次数、分配次数；移动/poll p99、生成次数（多玩家共享去重不变量）、送达 chunks/s | P0 立即建基线（T0）；对应 GTASA P0-2/P0-3 |
| ② | `block-edit-persist` | 临时存档目录（`<tmp>/region`），10,000 次单方块编辑分布在 1/10/100 个区块，显式 flush/`on_exit` 后重载 `.mca` 校验一致 | 每次编辑 p50/p99、flush 总耗时、NBT 编码次数、写盘字节、写放大倍数、脏块数 | P0 立即建基线；对应 GTASA P0-1 |
| ③ | `play-tick` + `entity-sync` | N=1/8/20 模拟玩家 × 600 tick：移动包、方块编辑、广播队列、生存 tick；受管实体 M=100/1000 经 `ExternalAction::EntityUpsert/Move/Remove` 注入 + 同 tick 多次移动 | `on_tick_for` 与整 tick p50/p99/p999、MSPT/TPS 推算、广播包数/字节、每实体每玩家每 tick 移动包数、索引更新数 | P0 建基线、P2 扩至 10k；对应 GTASA P1-3/P1-4 |
| ④ | `entity-ai-10k` | 10k 受管实体（或等效 `CoreSdk` 切片驱动 + `PlayWorld` 广播接口）AI tick，对比 T0 原生 / T1 Native / T2 WASM / 进程桥口径 | 模拟阶段 p99、广播编码 p99、内存/临时分配；明确标注「切片 vs 真链路」双口径 | P2（**明确口径：当前未实现 10k 真服实体 AI，不得把切片当真服结果**） |
| ⑤ | `external-bridge` | mock `RemoteService`（内存 JSON `EventBatch`/`ActionBatch` 往返，注入 0/2/10ms 延迟与错误），20 玩家 × 1000 tick，25N=500 事件/s；调用 `dispatch` 与 `dispatch_batch` | `on_tick_for` p99、RPC 次数/秒、批大小、超时/丢弃/熔断计数、桥接阻塞占比 | P0 建基线；对应 GTASA P0-4（对照「批量 outbox」前后） |
| ⑥ | `furnace-100k` / `batch-playworld` | 真实 100k 熔炉方块实体 + 批处理（若未实现则**仅登记后续**，不伪造真实链路） | 真实 tick p99、活跃集扫描数、方块实体内存 | **后续**：依赖 `S35.3.1` 真实熔炉/方块实体落地；当前仅保留 Core SDK 切片基线 |
| ⑦ | `redstone` / `fluid` / `net-compress` / `connect-load` | 真实红石计划刻、流体更新、协议压缩与 100 连接登录压测 | 计划刻 p99、压缩 CPU/带宽、登录并发成功率与耗时 | **后续**：依赖玩法落地；连接压测仅用 Docker 内独立临时端口与 `qexed_protocol_test` headless harness，不碰 5 服 |

> 场景 ①–⑤ 为首批可执行范围；⑥–⑦ 明确列为后续并按依赖解锁，避免用模拟数据冒充未实现能力。

### 2.2 实现设计

#### 2.2.1 crate 形态与依赖策略

- **新建独立 crate**：`crates/bench/qexed_bench_playworld`（bin `qexed-bench-playworld`）。根 `Cargo.toml` 的 `members` 已含 `crates/*/*` glob，因此无需改 `members`；如需跨 crate 引用再在 `[workspace.dependencies]` 增加 `qexed_bench_playworld.path`。新 crate `Cargo.toml` 设 `[lints] workspace = true`，`edition.workspace = true`、`license.workspace = true`。
- **为什么不用 `qexed_bench` 的 bench feature**：`qexed_bench` 归属 `qexed_bench_plugins`（插件 crate）；把 `qexed_play_world`/`qexed_world_plugin`/`qexed_play` 作为可选 feature 挂进去会让插件 crate 与 Play 世界产生反向依赖风险，且难以保持 `qexed_server` 依赖图干净。独立 crate 可从 workspace `cargo check --workspace --all-targets` 覆盖，又不进入 `qexed_server` 的依赖树（实施后以 `cargo tree -p qexed_server` 守卫）。
- **依赖**：`[dependencies]` 仅 `qexed_play_world`、`qexed_play`、`qexed_sdk_core`、`qexed_kernel`、`qexed_plugin_api`、`qexed_play_plugin`、`qexed_world_plugin`、`qexed_world`、`qexed_packet`、`qexed_nbt`、`qexed_log`、`bytes`、`serde_json`、`uuid`、`qexed_translate`（连接路径可选）；`[dev-dependencies]` 可选 `tempfile`、`criterion`；`[features] alloc-stats = []` 启用可选计数分配器/`dhat`（仅基准 profile，默认关闭）。
- **生产默认行为零改动**：优先通过现有公开 API 注入测试替身（`CoreSdk::install_chunk`、`CoreSdk::register_remote_service`、`external_bridge::install`）；若需纯内存事件 handler，给 `qexed_play_world` 增加**默认关闭**的 feature `bench-inject`，把 `external_bridge::install_test_handler`（当前为 `#[cfg(test)]`，仅 crate 内可见）在 `#[cfg(any(test, feature = "bench-inject"))]` 下暴露，默认构建不变。禁止把基准依赖加入 `qexed_server` 或 `qexed_play_world` 的普通依赖。

#### 2.2.2 构造 `PlayWorld` 与模拟会话

1. `CoreSdk::new()`：
   - 轻量确定性区块源：仿 `crates/status/qexed_play_world/tests/chunk_streaming.rs::FastChunkSource` 实现 `ChunkSource`，产出最小合法 26.4.1 命名 NBT（`DataVersion=5141`、24 sections、高度图），以 `core.install_chunk(&PluginId::new("bench.fast_chunks"), Arc::new(FastChunkSource), EngineMode::Compatibility)` 安装，避免真实地形噪声干扰流送/编码指标。
   - 真实地形对照组：安装 `qexed_world_plugin::VanillaChunkSource`（固定 `QEXED_WORLD_SEED`），单列 `chunk-generate` 长耗时场景（可选 `--vanilla` 开关）。
2. `PlayWorld` 构造：
   - 纯内存：`PlayWorld::with_view_radius(core, view_radius)`（0..=3，默认 3）。
   - 持久化场景：`PlayWorld::with_save_dir(core, view_radius, Some(temp_dir))`，其中 `temp_dir` 为容器 `/tmp/qexed-bench-playworld-<uuid>`，退出时清理，绝不指向生产存档。
3. 玩家会话与帧驱动（无需真实客户端）：
   - `GameProfile { uuid, username, .. }` 生成 N 个确定性 UUID；`spawn_frames_for(&uuid, &username)` 入服。
   - 从 `cargo test` 构造 `BytesMut` 的权威 779 入站帧：`SERVERBOUND_MOVE_PLAYER_POS(_ROT)`、`SERVERBOUND_PLAYER_ACTION`、`SERVERBOUND_USE_ITEM_ON` 等，调用 `handle_inbound_for(&uuid, &BytesMut)`；或用 `PlayWorldHooks::new(world)` 驱动 `qexed_play::PlayHooks::{on_play_enter,on_tick,on_serverbound_reply}`，`MockPacketSink` 实现 `PacketSink` 统计帧数/字节而不写 socket。
   - 周期路径：`update_center_for`、`poll_ready_for`、`on_tick_for(&uuid, tick)`、`on_exit(&uuid)`，按 40ms/50ms 时钟模型以「逻辑 tick」直接调用，不 sleep、不等实时时钟。
4. 外部桥测试注入：
   - 实现 `MockRemoteService: RemoteService`，在 `call(DISPATCH_METHOD, payload)` 内解析 `EventBatch`、按注入延迟/错误率返回 `ActionBatch`（含受管实体 `EntityUpsert/Move/Remove`、玩家动作）；以 `core.register_remote_service(&PluginId::new("bench.bridge"), "bench.play.events", Arc::new(service))` 注册，再 `external_bridge::install(core.clone(), Some("bench.play.events"))`，结束 `external_bridge::uninstall()`。
   - 该方式走真实 `EventBatch`/`ActionBatch` JSON 序列化与 `CoreSdk::call_remote` 路由，但不含真实子进程管道开销；如需真实进程口径，另加 `--process-bridge` 变体（bin 私有的最小进程插件，禁止依赖 `v4-compat`），并明确标注两套口径。

#### 2.2.3 测量方法与指标体系

- **计时**：`std::time::Instant` 逐操作/逐 tick 采样，预热 `--warmup 30`（默认），采样 `--samples N`；输出 `avg`、`p50`、`p95`、`p99`、`p999`、`max`、`total_ms`。使用 `qexed_log::stdout_line` 输出，禁止 `println!`（`disallowed_macros = "deny"`）。
- **预算**：复用 `qexed_kernel::budget::PluginBudget` 记录插件阶段耗时/违规（`record_tick`/`reset_tick`）；PlayWorld 自身阶段计时在基准 harness 内按 `poll_ready_for` / `broadcasts` / `on_tick_for` / `dispatch` 分段包裹，不改生产行为。
- **分配与内存**：`--features alloc-stats` 下在 bench 二进制启用计数分配器（记录稳态 tick 分配次数/字节）；RSS 取 Linux `/proc/self/status VmHWM`、Windows `GetProcessMemoryInfo`（仅在报告中记录，不设硬阈值）。
- **计数不变量（优先于 wall-clock 门禁）**：生成次数、编码次数、NBT/写盘字节数、RPC 次数与批大小、广播包数、丢弃/超时数、缓存命中/淘汰数、dirty 块数。
- **吞吐与推算**：`chunks/s`、`blocks/s`、`edits/s`、`events/s`；单线程口径 `MSPT ≈ p99(tick)`，`TPS ≈ min(20, 1000 / max(50, MSPT))`；并行/区域化后另按墙钟 tick 统计，禁止混用。
- **报告格式**：每行 JSON，含 `scenario`、`elements`、`ticks`、`p50/p95/p99/p999_ms`、`strict_limit_ms`、`pass`、`counters`、`meta`（git sha、构建 profile、OS、CPU 型号、核数、内存、容器限额、日期、seed、参数）。落盘 `bench-results/<date>-<sha>.json`，用于 P0/P1/P2 前后对照。

### 2.3 量化目标与阶段阈值

| 阶段 | 定义 | 门禁动作 |
|---|---|---|
| **A. T0 基线（M35 P0-4 首步）** | 在 `--cpus 4` 容器跑全部 ①–⑤ 场景，存档原始 JSON 与热点分布 | 只做行为/计数不变量断言（如 `generated == unique needed chunks`、编辑后 `.mca` 重载一致），**不设 p99 硬阈值**；阈值按实测 ×2–3 设宽松 smoke 线 |
| **B. P1 优化后（GTASA P0-1..P0-4 / P1-1..P1-2）** | 异步批持久化、流式 ticket/去重/分帧、编码 O(n)、外部 outbox 落地后复测 | 收紧到下表目标；同机前后对比，禁止跨硬件直接比较 |
| **C. P2/P3 规模与区域并行** | 实体权威层/空间索引、Folia 式区域调度 | 10k 实体 AI+物理 ≤8–10 ms（8 核，设计文档 §5.7）、多分散玩家并行加速 ≥2×（路线图 P3-2），20 TPS 下 p99 ≤50 ms |

**阶段 B 目标区间（4 核 `--cpus 4` 容器，先基线后按实测校准）**：

| 场景 | 目标 p99（或计数） | 依据 / 对标 |
|---|---|---|
| `chunk-encode` | 相对 T0 基线 ≥3× 提升；稳态每块分配趋近 0 | gtasa P0-3「目标 3–5×」；输出逐字节 golden 护栏不变 |
| `chunk-stream` | `update_center_for` + `poll_ready_for` p99 ≤ 5 ms；生成次数 = 去重后唯一区块数；每 tick 下发包数/字节 ≤ 预算 | gtasa P0-2 不变量（多玩家共享只生成一次、过期任务取消） |
| `block-edit-persist` | 单次编辑 p99 ≤ 1 ms（不含首块生成）；编码次数 ≤ 编辑区块数 × 1.2；写盘字节 ≤ Σ编码大小 × (1+头开销) | gtasa P0-1；写放大从「整 `.mca` 重写」降到扇区级 |
| `play-tick` | 20 玩家 × 600 tick，整 tick p99 ≤ 50 ms（20 TPS/MSPT 50 ms，Paper/Folia 口径）；单玩家 `on_tick_for` p99 ≤ 5 ms | 路线图 D5、§2.5；`PluginBudget` 每插件 2.0 ms 预算不降级 |
| `entity-sync` | 1000 受管实体 × 20 玩家 × 200 tick，tick p99 ≤ 10 ms；每实体每玩家每 tick ≤ 1 条移动包；无全场扫描 | gtasa P1-3；§5.7（10k 僵尸模拟阶段 ≤10 ms 是 8 核 P2 目标，不混用） |
| `external-bridge` | 25N=500 事件/s 且 mock 2ms 延迟时，`on_tick_for` p99 ≤ 0.2 ms；RPC ≤ 25/s（1 batch/tick）；超时/熔断不阻塞 tick | gtasa P0-4 验收草案（500/s → ≤25/s） |
| `furnace-100k` | **未实现真实方块实体前不设阈值**；仅记录 Core SDK 切片 p99 ≤ 1.05 ms 作引擎参考 | 路线图 D5「严禁切片冒充真服」 |

**CI / 回归门禁**：

- 新增独立 GitHub Actions job `bench-playworld`，**不阻塞默认 `cargo test`**（失败仅报警/标红独立 job），避免宿主机差异导致 PR 误拦。
- 运行环境：Docker `vsc-qexed_r1` 镜像、`--cpus 4 --memory 4g --network none`、独立 target/cargo volume、`cargo build --release -p qexed_bench_playworld` 后执行 `qexed-bench-playworld all --strict --json --out bench-results/...`。
- 门禁分两层：① 计数/行为断言（稳定，PR 必过）；② 时间阈值（同机基线 +15% 报警，仅报告，不硬失败）。
- 结果以 artifact 落盘并附 CPU/内存/内核版本元数据；每批 P0/P1 改动在 `.opencode/todo.md`/`status.md` 记录命令、机器信息、关键 p99 与计数变化。

### 2.4 与 M35 P0/P1、M32 优化路线的衔接

```
[基线 T0] qexed-bench-playworld all --json ──▶ 热点/计数报告落盘
     │
     ▼
[M35 P0-4 / M32 P2-4] 最小计数结构 + 基准骨架（本方案首批任务）
     │
     ▼
[M35 P1 / M32 P0-1..P0-4] 按热点排序逐项优化，每项独立提交 + 复测：
   P0-1 异步批持久化 + RegionCache 扇区写 ──▶ block-edit-persist 复测
   P0-2 ticket 去重/优先级/取消/分帧        ──▶ chunk-stream 复测
   P0-3 编码 O(n) + 紧凑 section + 预编码   ──▶ chunk-encode 复测
   P0-4 外部事件 outbox + 熔断              ──▶ external-bridge 复测
   P1-1 并发地形生成 / P1-2 字节预算缓存    ──▶ chunk-generate / chunk-stream 复测
   P1-3 实体空间索引 / P1-4 共享帧队列      ──▶ entity-sync / play-tick 复测
     │
     ▼
[M35 P2/P3] 10k 实体 AI、区域所有权与并行 tick ──▶ 全场景复测 + 20 TPS 验收
```

每轮严格遵循「基线 → 记录热点 → 单变量优化 → 复测 → 报告对比」，禁止先改代码后补基线；现有 `chunk_streaming.rs` / `play_world.rs` 行为断言与 `QEXED_PLAY_WORLD_DUMP_DIR` golden 帧序列作为零回归护栏。

---

## 3. 首批可执行任务（Top 5）

| # | 任务 | 涉及新文件 / 最小改动 | 执行命令 | 验收标准 |
|---|---|---|---|---|
| 1 | **基准 crate 骨架 + 场景①** | 新建 `crates/bench/qexed_bench_playworld/{Cargo.toml,src/main.rs,src/fast_chunk.rs,src/harness.rs}`；`[lints] workspace = true` | `cargo build --release -p qexed_bench_playworld`；`qexed-bench-playworld chunk-encode,chunk-stream --json --out ...` | 不依赖 `qexed_server`；`cargo tree -p qexed_server` 无新基准依赖；`chunk-encode` 输出 p50/p99/分配数；`chunk-stream` 断言 `generated == unique needed chunks`；11 项既有 `qexed_bench all --strict` 零回归 |
| 2 | **场景② 方块编辑与 `.mca` 持久化** | 新增 `src/persist.rs`；临时存档目录清理逻辑 | `qexed-bench-playworld block-edit-persist --edits 10000 --chunks 1,10,100 --json` | 10k 编辑后显式 flush/`on_exit` 重载 `.mca` 方块状态一致；输出编辑 p99、编码次数、写盘字节、写放大倍数；不触碰任何生产存档目录 |
| 3 | **场景③ 多玩家 tick / 移动 / 受管实体广播** | 新增 `src/players.rs`、`src/entities.rs`；`MockPacketSink` | `qexed-bench-playworld play-tick,entity-sync --players 1,8,20 --entities 100,1000 --ticks 600 --json` | 输出 `on_tick_for` p50/p99/p999、MSPT/TPS、广播包数/字节、每实体每玩家每 tick 移动包 ≤1；不改生产广播语义 |
| 4 | **场景⑤ 外部桥注入（v4-compat `dispatch` 口径对照）** | 新增 `src/bridge.rs`（`MockRemoteService`）；可选 `qexed_play_world` `bench-inject` feature（默认关闭） | `qexed-bench-playworld external-bridge --players 20 --ticks 1000 --latency-ms 2 --json` | 走 `EventBatch`→`CoreSdk::call_remote`→`ActionBatch` 真实 JSON 往返；输出 `on_tick_for` p99、RPC 次数/批大小、超时/丢弃计数；`has_sink()==false` 时零开销路径不变 |
| 5 | **报告/门禁与 Docker 隔离基线** | 新增 `src/report.rs`；`.github/workflows/bench-playworld.yml`（独立 job，不阻塞默认 `cargo test`）；基线存档 `bench-results/README.md` | Docker `--cpus 4` 下 `qexed-bench-playworld all --strict --json --out bench-results/<date>-<sha>.json` | 首轮全场景 JSON 基线落盘、机器元数据齐全；容器不监听任何端口、不挂载 5 服目录；CI 独立 job 计数断言通过、时间阈值仅报警 |

### Docker 运行建议（不触碰运行中的 5 服/用户游戏）

```powershell
# 镜像名以 `docker images` 中 vsc-qexed_r1-* 实际 tag 为准；独立 volume 复用既有 qexed_r1_docker_target / qexed_r1_docker_cargo
docker run --rm --cpus 4 --memory 4g --network none `
  -v "E:\code\qexed_r1:/workspace" `
  -v qexed_r1_docker_target:/target `
  -v qexed_r1_docker_cargo:/usr/local/cargo `
  -e CARGO_TARGET_DIR=/target -e QEXED_WORLD_SEED=12345 `
  -w /workspace <vsc-qexed_r1-image:tag> `
  cargo run --release -p qexed_bench_playworld -- all --strict --json --out bench-results/baseline.json
```

约束：不映射 `-p` 端口（尤其避开 25565/25580/25581 与 5 服端口）；只使用容器内 `/tmp` 或 `/workspace/bench-results` 作为临时存档与报告目录；不启动 `qexed_server`、不运行真实窗口客户端；基准结束清理临时目录与后台 worker（PlayWorld 后台线程持 `Weak`，Arc 释放后自动退出）。

---

## 4. 风险与限制

1. **Timing 抖动与量级**：4 核容器、Windows 宿主机（WSL2/Docker Desktop）磁盘与 CPU 抢占会导致 p99/p999 抖动；首轮必须执行预热与多次重复（建议每场景 ≥3 轮取中位数），禁止用单次结果做优化结论。
2. **容器与宿主机差异**：真实生产 5 服所在宿主机核数/内存/磁盘与 `--cpus 4` 容器不同；阈值仅用于**同环境前后对比**，跨硬件（4 核容器 vs 8 核设计基准机 vs Folia 推荐 ≥16 核）不可直接比较绝对值，须在报告中标注 CFS quota、CPU 型号与内存限制。
3. **结果可重复性**：固定 `QEXED_WORLD_SEED`、固定玩家 UUID/移动序列、固定 `FastChunkSource` 与固定 JSON payload；真实地形对照组（`--vanilla`）耗时高且受系统缓存影响，单列可选场景并标注；优先使用计数型断言（生成/编码/写盘/RPC/广播次数）作为稳定门禁。
4. **生产接口最小改动风险**：`external_bridge::install_test_handler` 目前仅 `#[cfg(test)]`；优先用 `CoreSdk::register_remote_service` + `external_bridge::install` 注入，避免为基准扩大生产 API 面；若确需 `bench-inject` feature，须验证默认构建与 `qexed_server` 依赖图零变化。
5. **口径误用风险**：`play-tick`/`entity-sync` 是模拟驱动（`BytesMut` + `MockPacketSink`），不含真实 TCP 压缩/加密、慢客户端背压与真实原版客户端解码；`external-bridge` 的 mock `RemoteService` 不含真实子进程管道与 wasmtime 开销。报告必须逐场景标注「真实链路 / 模拟驱动 / 切片对照」，**严禁把 Core SDK 切片或模拟结果表述为 5 服真服性能**。
6. **未实现能力边界**：100k 真实熔炉方块实体、红石/流体、10k 真服实体 AI 与 Folia 区域并行均尚未落地，场景 ④⑥⑦ 仅登记口径与后续依赖，不得提前填写达标数据。
7. **许可证与依赖膨胀**：不得引入 `plugins/v4-compat`（GPL）或 `wasmtime`/DB 类依赖到基准 crate；`criterion`/`dhat` 仅放 `[dev-dependencies]` 或可选 feature，确保 `qexed_server` 二进制不受影响。

---

> 文档结束。本方案只做设计与任务拆解；所有阈值需在第一轮 T0 真实基线落盘后按实测校准，禁止以 Core SDK 切片数据替代真实 PlayWorld 链路数据。
