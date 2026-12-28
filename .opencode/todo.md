## M1: 完善 qexed_protocol_test 全版本真实客户端测试工具 | status: completed
### T1.1: 实现全版本真实客户端库与 CLI | status: completed
- [x] S1.1.1: 实现版本分类、线格式辅助与真实客户端状态机（status/login/configuration/play）
- [x] S1.1.2: 实现本地服务器 harness 与全版本套件驱动
- [x] S1.1.3: 实现 CLI（连接外部服务器 / --all-protocols / --self-test）
- [x] S1.1.4: 编写全版本集成测试与 README
- [x] S1.1.5: 编译、运行全部测试与 CLI 实测验证

## M2: 接入原版 Minecraft 无头客户端测试（VanillaGradle） | status: completed
### T2.1: 搭建 VanillaGradle 无头客户端 | status: completed
- [x] S2.1.1: 配置 org.spongepowered.gradle.vanilla 并验证能构建运行
- [x] S2.1.2: 实现无头原版客户端（Status/Login/加密/压缩/Configuration/Play）
### T2.2: 集成到 qexed_protocol_test 库与 CLI | status: completed
- [x] S2.2.1: Rust 侧启动/管理无头客户端并解析 JSON 报告
- [x] S2.2.2: 新增集成测试、CLI 选项与 README 更新
### T2.3: 全量验证 | status: completed
- [x] S2.3.1: 无头原版客户端实测进服并通过 cargo check/test --workspace

## M3: 按 VanillaGradle 官方映射支持矩阵落地映射版无头客户端并修复 1.18.2 进服失败 | status: completed
### T3.1: 校准 VanillaGradle 支持边界 | status: completed
- [x] S3.1.1: 研读 WorkBuddy 调研结论：0.2.x 覆盖 1.14.4/19w36a+（官方映射起点），0.3.x 仅 26.1-snapshot-1+，1.14.4 以下无官方映射
- [x] S3.1.2: 本机实测 VanillaGradle 0.2.1 成功准备 1.18.2 JOINED 官方映射客户端
### T3.2: 修复 1.18.2（协议 758）维度 NBT 缺陷 | status: completed
- [x] S3.2.1: 为 757/758 提供含 min_y=-64、height=384、logical_height=384 与 #infiniburn 的 dimensionCodec 与 dimension NBT
- [x] S3.2.2: 添加独立 golden 与 NBT 字段回归测试，保持 1.16/1.17 布局不变（10/10 通过）
### T3.3: 1.18.2 映射版无头原版客户端端到端验证 | status: completed
- [x] S3.3.1: 构建 1.18.2 官方映射运行库并编译 HeadlessVanillaClient118（gradle installRuntimeLibs BUILD SUCCESSFUL）
- [x] S3.3.2: Rust 侧启动 1.18.2 无头原版客户端实测进服，验证真实原版解码器接受 Join Game（CLI --headless-version 1.18.2 outcome=Play）
- [x] S3.3.3: 添加 1.18.2 端到端集成测试并保留回归（headless_vanilla_1_18_2_accepts_dimension_nbt_and_joins 通过）
### T3.4: 文档与全量验证 | status: completed
- [x] S3.4.1: 更新 README、context.md、status.md，明确 VanillaGradle 支持边界与真实覆盖范围，停止将反射 oracle 当作全版本证明
- [x] S3.4.2: 运行 cargo check/test --workspace、Java 构建与 CLI 实测，核对 TODO 与验证清单

## M4: 修复 1.17 维度 NBT 并实现一次性并行全版本矩阵测试 | status: completed
### T4.1: 1.17（755/756）原版解码器定位与修复 | status: completed
- [x] S4.1.1: 以 1.17.1 官方映射运行库确认 DimensionType.CODEC 强制 min_y/height 且 infiniburn 仍无 # 前缀
- [x] S4.1.2: 新增 1.17 专用 CODEC_117_NBT(823 B)/DIM_117_NBT(293 B)，同步 qexed_translate 与 qexed_door golden 与独立回归测试
- [x] S4.1.3: 构建 HeadlessVanillaClient117 并实测 1.17.1 原版客户端进服成功（actor 验证 outcome=Play, min_y=0/height=256/logical_height=256）
### T4.2: 一次性并行全版本矩阵测试 | status: completed
- [x] S4.2.1: 实现 matrix.rs 与 CLI --all-versions-parallel（有界并发、gradle 准备串行化、54 协议真实客户端 + 原版 codec 诊断 + 映射版无头客户端）
- [x] S4.2.2: 并行 actor 实测 26.4.1 / 1.18.2 / 1.17.1 / 54 协议矩阵并完成全量 cargo check/test --workspace（54/54 passed, 16.4s, headless=Play @ 755/756/758/779）

## M5: 所有具备 Mojang 官方映射的版本（34 协议 / 39 版本名）全部使用官方映射无头原版客户端 | status: completed
### T5.1: 校准官方映射硬边界与逐版本运行库构建 | status: completed
- [x] S5.1.1: 按 `qexed_packet_id_table` 实际数据校准 34 个官方映射协议（498..=779）与 20 个无官方映射协议（4,5,47,107,108,109,110,210,315,316,335,338,340,393,401,404,477,480,485,490），作废此前 38/16 口径
- [x] S5.1.2: 4 个并行 actor 在线 `installRuntimeLibs` 构建全部 39 个官方映射版本名（含次版本别名）的 `joined-<V>.jar`；记录 1.7.2..1.14.3 无官方映射的客观限制（用户已标注「1.7到1.14.4 已处理」），不以自研 TCP 客户端冒充官方映射原版客户端
### T5.2: 按协议族实现官方映射无头原版客户端驱动 | status: completed
- [x] S5.2.1: `HeadlessVanillaClientAny.java` 纯反射驱动覆盖 Mode A（`setProtocol`，1.14.4..1.20.1）、Mode C（`ConnectionProtocol` channel attributes，1.20.2/1.20.3）、Mode B（`ProtocolInfo`，1.20.5+）；26.4/26.4.1（X25519/HKDF）、1.18.2、1.17.1 保留强类型版本专属驱动
- [x] S5.2.2: Rust 侧 `official_mapped_version_names()` 白名单与 `run_headless_client_for_version()` 按版本选驱动并接入 `--all-versions-parallel`；34 协议矩阵中 `headless=Play`，20 协议 `headless=no-mojang-mappings`
### T5.3: 多 actor 逐版本实测与全量验证 | status: completed
- [x] S5.3.1: 39 个官方映射版本名逐版 `--headless-version <V> --headless-self-test --mode login` 全扫 39/39 `outcome=Play ok=true`（`sweep_final.log`），26.4（778）以 `ModernX25519` 进服成功
- [x] S5.3.2: 版本专属 Join Game codec NBT 由官方 joined jar 生成并同步 golden/快照指纹；`cargo check --workspace --all-targets`、`cargo test --workspace`、`cargo build -p qexed_door -p qexed_protocol_test`、`--all-versions-parallel --jobs 8`（54/54 passed, 34 headless=Play, 58.6s）与 README/status/context/readme 文档同步完成

## M6: 更新根目录 readme.md 反映项目当前真实状态 | status: completed
### T6.1: 核查现状并更新文档 | status: completed
- [x] S6.1.1: 依据 Cargo.toml / crates / .opencode 状态修订 `readme.md`（仅改该文件，不提交）
- [x] S6.1.2: Commander 审阅 diff、核对命令与状态依据并验收

## M7: 1.7.2–1.14.3（20 协议）走社区映射方案，补齐映射版无头原版客户端进服证据 | status: completed
### T7.1: 社区映射运行库流水线 | status: completed
- [x] S7.1.1: 下载 20 协议各代表版本官方混淆 client jar 与社区 Yarn 映射（Legacy Fabric Yarn / Fabric Yarn），用 TinyRemapper 产出 named jar 与 community-libs 运行库
- [x] S7.1.2: 兼容 1.7.x / 1.8 / 1.9–1.12.2 / 1.13.x / 1.14.x 各代运行库依赖与启动方式
### T7.2: 社区映射无头原版客户端驱动 | status: completed
- [x] S7.2.1: 实现 `HeadlessVanillaClientCommunity.java` 纯反射加载 Yarn named 原版 `ClientConnection`/`NetworkState`/包 codec，覆盖 Status/Login(RSA-AES)/压缩/Play 与 1.7.x–1.14.x 差异
- [x] S7.2.2: 输出标准 `QEXED_HEADLESS_REPORT:` JSON（标明 community-yarn 映射来源），可独立 CLI 运行与逐版实测
### T7.3: Rust 集成与并行矩阵 | status: completed
- [x] S7.3.1: `headless.rs` 支持社区映射版本选择与运行库准备，`--headless-version` 白名单扩展；矩阵对 20 协议运行社区映射无头原版客户端并明确区分官方/社区映射
- [x] S7.3.2: 同步单元测试/集成测试与 golden 断言（含 1.9.1 G3/G4 `dimension:i32` 边界修复与 golden 同步）
### T7.4: 逐版实测与全量验证 | status: completed
- [x] S7.4.1: 20 个协议逐版 `--headless-self-test` 实测进服成功（20/20 outcome=Play），并记录社区映射版本来源（`sweep_community_final.log`）
- [x] S7.4.2: `cargo check/test --workspace`、`--all-versions-parallel --jobs 8`（54/54 且 34 官方 + 20 社区 headless=Play）与文档同步

## M8: 为「万物皆插件」预留现有代码 hook（插件系统 Stage 0） | status: completed
### T8.1: 内核基础 crate（qexed_kernel） | status: completed
- [x] S8.1.1: 新建 `crates/kernel/qexed_kernel`（manifest/plugin/service/event/schedule/registry/engine/budget/paths/error）并接入 workspace 成员与依赖
- [x] S8.1.2: `cargo test -p qexed_kernel` 14 passed / 0 failed（manifest 2、service 2、event 2、schedule 2、registry 1、engine 1、budget 1、paths 1、plugin 2）
### T8.2: 网络与 Status 阶段钩子 | status: completed
- [x] S8.2.1: `qexed_network` 新增 `PacketHook`（hook → translator 出站 / translator → hook 入站，`Ok(None)` 丢帧）与 `ConnectionState::{packet_hook,set_packet_hook,clear_packet_hook}`；`tests/packet_hook.rs` 4 passed
- [x] S8.2.2: `qexed_status` 新增 `StatusHooks`（status JSON / pong time 改写）+ `handle_status_with_hooks`；`tests/status_hooks.rs` 3 passed
### T8.3: Login / Configuration / Play 阶段钩子 | status: completed
- [x] S8.3.1: `qexed_login` 新增 `LoginHooks`（begin 拒绝 / username / profile / success / error）+ `handle_login_with_hooks`；`tests/login_hooks.rs` 3 passed
- [x] S8.3.2: `qexed_configuration` 新增 `ConfigurationHooks`（brand / 出站帧改写 / 入站帧观测）+ `handle_configuration_with_hooks`；`tests/configuration_hooks.rs` 2 passed
- [x] S8.3.3: `qexed_play` 新增 `PlayHooks`（enter / tick_interval / on_tick / clientbound / serverbound / exit）+ `handle_play_with_hooks`，默认 `tick_interval=None` 保持原阻塞路径；`tests/play_hooks.rs` 2 passed
### T8.4: 连接入口、世界、配置与转译扩展点 | status: completed
- [x] S8.4.1: `qexed_door` 新增 `ConnectionHooks`（open/handshake/close、packet_hook、status/login/configuration/play 钩子）与 `Door::bind_with_hooks` / `handle_connection_with_hooks`；`tests/connection_hooks.rs` 2 passed
- [x] S8.4.2: `qexed_world` 新增 `ChunkGenerationHook`（on_chunk_generated / on_chunk_decorated）+ `World::{set_hook,clear_hook}`；`tests/chunk_hooks.rs` 1 passed（无钩子/清钩子输出一致）
- [x] S8.4.3: `qexed_config` 新增 `plugin_root_at` / `plugin_config_file_at` / `plugin_data_dir_at`（隔离到 `plugins/<id>/{config,data}`，拒绝路径穿越）；单测 2 passed
- [x] S8.4.4: `qexed_translate` 新增 `TranslationChain::replace_step_shared` 供插件注入 `Arc<dyn ProtocolStep>`，模块文档补充插件扩展点；`tests/chain.rs` 9 passed
### T8.5: 全量验证与文档同步 | status: completed
- [x] S8.5.1: `cargo check --workspace --all-targets` = 0；`cargo test --workspace` = 0（0 failed，含 54 协议 flow 回归与全部新 hook 测试）
- [x] S8.5.2: 更新 `.opencode/todo.md`、`.opencode/context.md`、`.opencode/status.md` 与 `.opencode/docs/plugin-system-design.md`（§18 hook 落地清单）

## M9: 实现插件系统 v1（T0 插件运行时 + 钩子聚合 + 统一事件 + 服务端接入） | status: completed
### T9.1: 内核生命周期回滚与统一事件 | status: completed
- [x] S9.1.1: `PluginContext` 跟踪 systems/subscriptions/cleanups 并回滚；`Scheduler::unregister`；修复 disable→re-enable 与失败重试（`registered` 重置）；新增 `disable_all` / `unload_all`；`cargo test -p qexed_kernel` 17 passed（新增失败回滚/重试/卸载全部/逆序禁用测试）
- [x] S9.1.2: `qexed_kernel::events` 统一内部事件（`ConnectionOpened`/`HandshakeReceived`/`ConnectionClosed`/`LoginSucceeded`/`LoginFailed`/`PlayEntered`/`PlayExited`）与冷事件总线测试（`events::tests` 1 passed）
### T9.2: qexed_plugin 运行时 crate | status: completed
- [x] S9.2.1: `HookRegistry` 聚合 `ConnectionHooks` 与各阶段钩子（多插件顺序、Login 首错拒绝、PacketHook 链与丢帧、brand 后注册覆盖、tick 间隔取最小/帧拼接、clientbound/serverbound 任一丢帧、连接生命周期观测、冷事件发布、按插件 id 移除）；`tests/hooks.rs` 5 passed
- [x] S9.2.2: `PluginLoader` trait + `StaticLoader`（工厂注册 + 内建清单）+ `plugins/*/plugin.toml` 目录发现/错误收集 + `PluginManager` 生命周期与失败回滚/退出清理；`tests/manager.rs` 3 passed
- [x] S9.2.3: `ConfigurationHooks::server_brand` 改为 `Cow<'_, str>` 以支持多插件聚合；同步 `qexed_configuration` 流程与测试
### T9.3: 示例插件与服务端入口 | status: completed
- [x] S9.3.1: `qexed_plugin_example` 示例 T0 插件（连接/Status/登录/Play 统计 + Status JSON `qexed_example` 字段 + brand `qexed-example` + 内嵌示例清单 `plugin.toml` + cleanup 回滚）；`tests/example.rs` 2 passed（含经 `Door` 的真实 TCP Status 端到端）
- [x] S9.3.2: `qexed_server` 可执行入口（`QEXED_ROOT`/`QEXED_PLUGINS_DIR` 环境变量 + 内建示例插件 + 加载 `plugins/` + `Door::bind_with_hooks` + 退出 `shutdown` 清理）；`cargo build -p qexed_server` = 0
### T9.4: 测试与文档 | status: completed
- [x] S9.4.1: 单元/集成测试（kernel 回滚、hooks 聚合、loader/manager、示例插件、Door 端到端 status）全部通过
- [x] S9.4.2: `cargo check --workspace --all-targets` = 0；`cargo test --workspace` = 0（0 failed，日志 `C:\Users\12198\AppData\Local\Temp\opencode\workspace_test_m9.log`）；同步 todo/context/status/设计文档 §19



## M10: Core SDK v1 + 3 个基准插件（批量 ABI / 行为槽 / 引擎服务 / 注册表 / 命令缓冲） | status: completed
### T10.1: Core SDK crate `crates/plugin/qexed_sdk_core` | status: completed
- [x] S10.1.1: 行为槽覆盖语义（`SlotKind`/`BehaviorOp::{Replace,Wrap,Add,Disable}`/优先级/同优先级 replace 冲突诊断/wrap 深度上限）与解析期拍平 `BehaviorRegistry` → `FlatBehaviorTable`（按 `RawId` 稠密索引、零字符串/哈希查找）
- [x] S10.1.2: 批量 ABI v1（`BatchHeader {magic,abi_version,kind,count,stride}`、`EntityRecord` 96B、`BlockRecord` 20B、编码/解码与缓冲复用、格式错误校验）
- [x] S10.1.3: 确定性命令缓冲 `CommandBuffer`/`CoreCommand`、熔炉批量处理 `FurnaceState`/`ActiveSet`/`FurnaceBatch`/`BlockEntityBatch`、`CoreSdk` 门面（行为/注册表/引擎/熔炉批处理 + `remove_plugin` 回滚）
- [x] S10.1.4: 引擎服务 `EngineHub`（ChunkSource/RedstoneEngine/PathPlanner 槽、中间件链、热切换/回退/差分）；内核 `RedstoneMiddleware` 增加 `filter_scheduled_ticks`/`filter_signal_changes` 默认方法
- [x] S10.1.5: `qexed_sdk_core` 集成测试（行为槽、ABI、注册表能力校验、引擎/中间件、熔炉批量、命令缓冲）
### T10.2: 基准插件 crate `crates/plugin/qexed_bench_plugins` | status: completed
- [x] S10.2.1: `ZombiePlugin`（行为槽 Tick/Spawn/Damage、批量 AI 脚本、10k 僵尸基准）
- [x] S10.2.2: `FurnacePlugin`（`BlockEntityBatch` 100k 活跃熔炉 + 1M 空闲跳过基准）
- [x] S10.2.3: `RedstoneOptimizerPlugin`（自定义注册表条目 + 去重中间件 + 可替换红石引擎差分/回退）
- [x] S10.2.4: 基准工具 `qexed_bench` 可执行（zombies/furnaces/redstone/hot-events/registry/tick/empty-tick，`--strict`/`--json` 阈值检查）
- [x] S10.2.5: 基准插件集成测试（经 `PluginManager` 加载/启用/清理、CoreSdk 服务可用、行为/批处理/中间件/注册表生效与回滚）
### T10.3: `qexed_plugin` 接入 CoreSdk | status: completed
- [x] S10.3.1: `PluginManager::new` 提供 `CoreSdk` 服务并暴露 `core()`；插件可在 `on_register` 中 `ctx.require::<CoreSdk>()`；测试清理回滚
### T10.4: 验证与文档 | status: completed
- [x] S10.4.1: `cargo test -p qexed_kernel -p qexed_sdk_core -p qexed_bench_plugins -p qexed_plugin` 全绿；`cargo check --workspace --all-targets`；`cargo test --workspace`；运行 `qexed_bench --strict` 并记录数据
- [x] S10.4.2: 同步 `.opencode/todo.md`、`.opencode/context.md`、`.opencode/status.md` 与设计文档 §20（Core SDK v1 落地、基准数据、限制）

## M11: `qexed_world` 作为默认 T0 插件接入（原版地形） | status: completed
### T11.1: `qexed_kernel` / `qexed_sdk_core` 区块引擎槽与归属回滚 | status: completed
- [x] S11.1.1: `EngineSlot::set_fallback`；`EngineHub::install_chunk` / `switch_chunk`（记录归属插件）/ `fallback_chunk` 与 `remove_plugin` / `clear_runtime` 回滚
- [x] S11.1.2: `CoreSdk` 暴露 `install_chunk` / `switch_chunk` / `fallback_chunk` / `generate_chunk(s)` / `chunk_mode` 等门面方法并补测试
### T11.2: `qexed_world_plugin` T0 静态插件 | status: completed
- [x] S11.2.1: 新建 crate `crates/plugin/qexed_world_plugin`（内嵌清单 `qexed.world.vanilla`、默认原版 `minecraft:normal` / `minecraft:overworld` / 官方 26.4.1 数据包、seed 与数据根可配置）
- [x] S11.2.2: `VanillaChunkSource` 实现 `dyn ChunkSource`（惰性初始化、单区块地形与批量全流程装饰、NBT 载荷、`ChunkGenerationHook` 支持、可解码校验；`qexed_nbt::to_vec_canonical` 递归确定性序列化）
- [x] S11.2.3: `VanillaWorldPlugin` 在 `on_register` 提供 `dyn ChunkSource` 服务并安装为 `CoreSdk` 默认/回退区块引擎，`on_cleanup` 回滚
### T11.3: `qexed_server` 默认接入与文档 | status: completed
- [x] S11.3.1: `qexed_server` 注册内建 `qexed.world.vanilla` 插件并透传世界配置环境变量
- [x] S11.3.2: 同步 `.opencode/docs/plugin-system-design.md` §21、todo/context/status
### T11.4: 验证 | status: completed
- [x] S11.4.1: `qexed_world_plugin` 集成测试（经 `PluginManager` 默认原版地形、引擎替换/回退、`ChunkGenerationHook`、NBT 与 `qexed_world` 直接生成一致）
- [x] S11.4.2: `cargo check --workspace --all-targets`、`cargo test --workspace`、`cargo build -p qexed_server`、运行 `qexed_bench all --strict` 无回退

## M12: Play 阶段原生可玩世界（779 方块放置/破坏，官方 codec 验证） | status: completed
### T12.1: 官方 779 注册表与线格式证据 | status: completed
- [x] S12.1.1: `DumpPlayData.java` 从官方映射 `joined-26.4.1.jar` 离线导出 `block_states.tsv`(37840)/`items.tsv`(1686)/`heightmap_types.tsv`(6)/`biomes.tsv`(68) 并合并 `registry_779.gz`（3507789 B → 257852 B），`Registry::get()` 惰性解压且全局 ID 与官方一致（`minecraft:plains`=42）
- [x] S12.1.2: `VerifyPlayPacket.java` 用官方 `Clientbound*Packet.STREAM_CODEC` 逐字节验证 12 类导出帧均 `VERIFIED` 且无尾随字节
### T12.2: `qexed_play_world` crate | status: completed
- [x] S12.2.1: `codec.rs` 779 线格式（PalettedContainer / BlockPos / Direction / `level_chunk_with_light_payload`）与 `nbt_chunk.rs`（26.4.1 命名 NBT DataVersion 5141 → dense blocks/biomes/heightmaps，`set_block` 重算高度图）
- [x] S12.2.2: `world.rs` `PlayWorld` 缓存、`spawn_frames()` 与 `handle_inbound()` 放置/破坏状态机（写回状态并发送 `block_update` + `block_changed_ack`）；`hooks.rs` `PlayWorldHooks` 仅对 779 生效
- [x] S12.2.3: 单测 5 passed；`tests/play_world.rs` 真实原版区块 + 真实 TCP 双工放置/破坏端到端通过
### T12.3: 入站即时回复钩子与服务端接线 | status: completed
- [x] S12.3.1: `PlayHooks::on_serverbound_reply`（默认空、同步签名）在 `play_loop` 两条分支入站帧后立即发送并 flush；`HookRegistry` 转发；`qexed_play/tests/play_hooks.rs` 即时回复与旧协议零回归断言通过
- [x] S12.3.2: `ServerHooks` 叠加 `manager.hooks()` 与 `PlayWorldHooks`，不改 `handle_play` 基线；`Cargo.toml` 补丁段添加 `qexed_play_world.path`
### T12.4: 无头原版客户端真机实测与全量验证 | status: completed
- [x] S12.4.1: `HeadlessVanillaClient` 新增 `play-break-place` 模式与 `HeadlessMode::PlayBreakPlace`、`HeadlessClientReport` 破坏/放置字段；`qexed_server/tests/play_break_place.rs` 真机进服并验证 `break_state=minecraft:air`、`place_state=Block{minecraft:stone}`、`block_changed_ack` seq=101/102
- [x] S12.4.2: `cargo check --workspace --all-targets`=0；`cargo test --workspace`=0（127 测试套件全绿，54 协议零回归，`workspace_test_m12_final.log`）；`cargo build -p qexed_server`=0；`qexed_bench all --strict` 8 项全 `STRICT_OK`（`bench_m12_final.log`）；同步设计文档 §22 与 todo/context/status

## M13: 走遍地图动态流式加载/卸载与真实客户端修复 | status: completed
### T13.1: 779 区块流式包与 `PlayWorld` 动态中心 | status: completed
- [x] S13.1.1: `codec.rs` 新增 `set_chunk_cache_center`/`set_chunk_cache_radius`/`forget_level_chunk` 载荷与 `move_player_pos`/`move_player_pos_rot` 入站 ID
- [x] S13.1.2: `PlayWorld` 引入视距、玩家中心区块、已发送集合与 dirty 缓存，移动跨区块时增量下发新区块、卸载离开区块，保留玩家方块改动
- [x] S13.1.3: `spawn_frames()` 仅同步生成 (0,0)，其余视距区块由后台工作线程（持 `Weak`）生成，`poll_ready()` 在 tick 批量下发；`pending_work()` 刷新 `last_activity` 避免空闲超时
### T13.2: 官方 codec 验证、真机崩溃修复与移动测试 | status: completed
- [x] S13.2.1: 扩展官方映射 codec 逐字节验证流式包（`VerifyPlayPacket` 57 帧全 `VERIFIED`），新增 `VerifyChunkSection.java` 逐节解码 19 帧 × 24 section 全通过
- [x] S13.2.2: 依据官方 `Strategy$1`/`Strategy$3`/`SingleValuePalette` 修复真实 26.4.1 PCL 客户端 `No value with id 135` 崩溃（`level_chunk_with_light` 调色板位流与 ID 空间）
- [x] S13.2.3: `HeadlessVanillaClient` 逐节解码区块并新增 `play-walk-load` 移动跨区块模式；`chunk_streaming.rs` 2 项集成测试与 `play_break_place.rs` 端到端通过
### T13.3: 全量验证与文档提交 | status: completed
- [x] S13.3.1: `cargo check --workspace --all-targets`=0、`cargo test --workspace`=0（127 套件）、`cargo build -p qexed_server`/`--release`=0、`qexed_bench all --strict` 8 项 `STRICT_OK`
- [x] S13.3.2: 同步设计文档 §23 与 todo/context/status，提交并推送 `origin/r1`

## M14: 真实原版客户端进程 + Java Agent 钩子（拦截 GUI / 监听全部事件 / 捕获报错） | status: completed
### T14.1: Agent 最小原型与真实进程登录验证 | status: completed
- [x] S14.1.1: 实现 `-javaagent` 入口（ASM `ClassFileTransformer`）：拦截 GUI 渲染/窗口显示，监听 `Client*PacketListener.handle*`，捕获未处理异常与 `CrashReport`
- [x] S14.1.2: 用真实 `net.minecraft.client.main.Main` 启动 26.4.1 并连入 `qexed_server`，定位并解决登录超时，确认能进入 Play 且无网络协议错误
### T14.2: 事件总线、集成测试与全量验证 | status: completed
- [x] S14.2.1: 结构化事件输出（JSONL）与 Rust 侧启动/解析封装，端到端验证进服、区块加载/移动、报错捕获
- [x] S14.2.2: 全量验证（`cargo check`/`cargo test --workspace`/`qexed_bench --strict`），同步文档并提交推送

## M15: 修复真实客户端「卡在加载地形中」（LEVEL_CHUNKS_LOAD_START） | status: completed
### T15.1: 协议根因定位与修复 | status: completed
- [x] S15.1.1: 按官方 26.4.1 `ClientboundGameEventPacket$Type` 修正 `spawn_frames()` 的 `game_event_payload(13, 0.0)`（`LEVEL_CHUNKS_LOAD_START`），解除 `LevelLoadTracker.WaitingForServer` 卡死
- [x] S15.1.2: Agent 增加 `LevelLoadTracker.loadingPacketsReceived` / `ClientPacketListener.notifyPlayerLoaded` 追踪与 `AgentReport.player_loaded`（出站 `ServerboundPlayerLoadedPacket`），新增 `guiMode=none` 支持
### T15.2: 回归验证与交付 | status: completed
- [x] S15.2.1: `play_break_place.rs` 断言 `player_loaded > 0` 并端到端通过；重建重启 `127.0.0.1:25580` release 服务；全量验证并同步文档提交推送

## M16: 自动化测试工具加固（真实窗口探针 + 自动诊断） | status: completed
### T16.1: 捕获「窗口不存在」与精确失败诊断 | status: completed
- [x] S16.1.1: Agent `Window.show()` 探针（`window_shown`/`window_suppressed`）、`client_loaded`、`game_event type`，默认 `guiMode=none`
- [x] S16.1.2: `AgentReport` 窗口字段与 `diagnose_events()` 分阶段根因诊断、5 个单元测试、启动卡死有界重试
- [x] S16.1.3: 全量验证（`cargo check`/`cargo test --workspace`/`qexed_bench --strict`），同步文档并提交推送

## M17: Play 阶段 keepalive/ping 与真实客户端自动移动加载区块 | status: completed
### T17.1: 服务端 keepalive 往返与真实 RTT 回写 | status: completed
- [x] S17.1.1: `codec.rs` 按官方映射实现 `keep_alive_payload` 与 `player_info_latency_payload`（1 字节固定位集 25 + RTT）
- [x] S17.1.2: `PlayWorldHooks::KeepAliveState` 进服 5s 首次、之后每 15s 发送 keepalive，收到回包后回写 `ClientboundPlayerInfoUpdatePacket`；2 个单元测试
### T17.2: 真实客户端移动加载区块与全量验证 | status: completed
- [x] S17.2.1: Agent `autoWalk=<步数>` 经 `Minecraft.execute` 在 `LocalPlayer.setPos` 逐块移动、等新区块到达再推进；`AgentReport` 增移动/keepalive 字段
- [x] S17.2.2: 新增 `moving_center_streams_new_chunks_and_unloads_old_ones` 与 `vanilla_26_4_1_real_main_auto_walk_streams_chunks_and_keepalive` 回归，全量验证并同步文档提交推送

## M18: 真实客户端区块光数据/流体计数/视距修复与画面证据 | status: completed
### T18.1: 区块光数据与流体计数按 26.4.1/旧版对齐 | status: completed
- [x] S18.1.1: `codec.rs` 将 6 字节空光数据改为 `static_light_data()`（24 section 全天空光 0xff、空方块光，按 `ByteBufCodecs.BIT_SET` 与旧版 `light_for_mode(Static)`）；新增单测验证 49213B 布局
- [x] S18.1.2: `registry.rs` 新增 `fluid_states`/`is_fluid`，`nbt_chunk.rs` 传入 `Registry::get()`，`level_chunk_with_light_payload` 按 section 统计真实 `fluidCount`；新增单测对齐旧版 `has_fluid`
### T18.2: 视距对齐、真实客户端画面验证与交付 | status: completed
- [x] S18.2.1: `world.rs` 默认视距由 1 改为 3（对齐旧版 `World::default().view_distance`）；用官方 `DecodeChunk.java` 验证整包 `remaining=0` 与 24 section `LEFT=0`，用客户端内探针确认 `pos=(8.5,63.0,8.5) loadedChunks=49 sec7=water[level=0] sec6=stone` 并按物理 DPI 截取完整窗口画面（水面/水下地形/天空/云/快捷栏）
- [x] S18.2.2: `cargo test -p qexed_play_world --lib` 10 passed、`--tests` 2 passed、`cargo test -p qexed_server --test play_break_place` 3 passed、`cargo check --workspace --all-targets`=0、`cargo test --workspace`=0、`qexed_bench all --strict` 8 项 `STRICT_OK`；重建重启 `127.0.0.1:25580`，同步文档并提交推送

## M19: 走图地形消失根因（服务端区块生成性能）与 quart 缓存优化 | status: completed
### T19.1: 客户端视野链路与服务端吞吐对照实测 | status: completed
- [x] S19.1.1: 官方 26.4.1 字节码核对 `ClientChunkCache.Storage.inRange` / `LevelExtractor` / `SectionOcclusionGraph` / `SectionUpdateTracker.hasAllNeighbors` / `SkyRenderer` 独立路径；真实客户端走图探针证实修复前 `loadedChunks=1→0`、`visibleSections=0`、`renderedSections=0`
- [x] S19.1.2: release 分阶段剖析单区块生成 15.4s 中 `compute_biomes` 占 13.9s；新增 `tests/biome_cache.rs` 等价性回归（98,304 方块逐一比对）
### T19.2: quart 缓存优化、真实客户端走图验证与交付 | status: completed
- [x] S19.2.1: `BiomeSource::quart_at_block` + `compute_biomes` quart 缓存，单块 15.4s→0.86s（5 个区块 NBT 长度不变）；真实客户端走图 `loadedChunks=49`、`expectedChunks=0`、`visibleSections=58`、`renderedSections=40`，画面恢复
- [x] S19.2.2: `cargo check --workspace --all-targets`=0、`cargo test --workspace`=0、`qexed_bench all --strict` 8 项 `STRICT_OK`；重建重启 `127.0.0.1:25580`，同步文档并提交推送

## M20: 区块生成性能对标原版 26.4.1 | status: completed
### T20.1: 实测、优化与验收 | status: completed
- [x] S20.1.1: 建立同机原版地形基准与回归失败证据（官方 26.4.1 首测 39.672 ms；地表采样 24,893 次/256 列失败，按列复用后通过）
- [x] S20.1.2: 优化气候查找、材质与地形热点，验证生成一致性（含 Perlin 栈缓冲/共享插值、FinalDensity 融合写出、OreVein 快路径、FluidPicker 枚举、规则与 fill 精简；52 块 NBT 指纹零差异、biome/surface 等价测试通过）
- [x] S20.1.3: 验证同工作量吞吐达到原版及真实客户端冷跑（三轮交替 Rust 16.828–17.599 ms vs Java 35.084–38.171 ms，heights=16105；隔离 25581 冷跑 144 采样满载 49 块、0 真实错误）
- [x] S20.1.4: 构建、全量测试、基准及记录（`cargo check --workspace --all-targets`=0、`cargo test --workspace`=0（130 套件）、`qexed_bench all --strict` 8 项 `STRICT_OK`；§24.9/context/status 同步，临时探针清理）


## M21: 可选世界生成插件（GPL 独立进程 + MIT 通用进程加载器） | status: completed
### T21.1: GPL 侧 qexed-pumpkin-worldgen 服务 | status: completed
- [x] S21.1.1: 插件仓库 fork 9 个 Pumpkin crate（GPL-3.0-only，基线 731287dd），裁剪 workspace/profile，补齐官方 26.4.1 数据包与资源，保留 LICENSE/NOTICE 与修改说明
- [x] S21.1.2: 实现 stdin/stdout 长度前缀帧 IPC（Ping/GenerateChunk/Shutdown）与 generate_single_chunk + ChunkData::to_bytes() 26.4.1 命名 NBT 输出；cargo test -p qexed-pumpkin-worldgen --lib 5 passed（含真实 (0,0) overworld 区块 65,144 B）
- [x] S21.1.3: cargo check --workspace --all-targets=0、cargo build --release -p qexed-pumpkin-worldgen=0（target/release 约 17.4 MB）；提交 05fe291 已推送 origin/main
### T21.2: qexed 通用外部进程插件机制（不改 qexed_server 本体） | status: completed
- [x] S21.2.1: `qexed_kernel::PluginRuntime` 新增 `Process`（清单要求非空 `entry`）；`qexed_plugin::process` 实现通用帧协议客户端（`ProcessChunkSource`，Mutex 串行、异常自动重启、2s 优雅退出）、`ProcessChunkPlugin`（`switch_chunk` + `on_cleanup` `remove_plugin` + 关闭子进程）与 `ProcessLoader`（扫描 `plugins/*/plugin.toml` 的 `runtime = "process"`，相对 `entry` 解析并自动补平台后缀）；`PluginManager::new` 默认注册 `ProcessLoader`
- [x] S21.2.2: 删除 qexed 仓库中的 `qexed_world_pumpkin_bridge` 及其在 workspace/`qexed_server` 的依赖与条件注册；`qexed_server` 恢复为与 `e90e570c2` 一致（零 Pumpkin 相关代码）
- [x] S21.2.3: 插件仓库新增 `plugin/plugin.toml`（id `qexed.world.pumpkin`、`runtime = "process"`、`entry = "qexed-pumpkin-worldgen"`、依赖 `qexed.world.vanilla`）与 `install.ps1`（构建 release 并复制到 `<QEXED_ROOT>/plugins/qexed-pumpkin-worldgen/`）；README 更新为“无需环境变量、无需修改 qexed 本体”
- [x] S21.2.4: 验证：`cargo test -p qexed_kernel -p qexed_plugin -p qexed_world_plugin` 全通过（含 `process_plugin.rs` 3 passed、真实二进制经 `plugins/` 目录切换引擎并禁用回退原版 1 passed）；`cargo check --workspace --all-targets`=0；`cargo test --workspace`=0（131 套件 0 failed）；进程插件模式下真实 26.4.1 无头客户端 `play_break_place` 1 passed；启动 smoke（安装脚本 + `qexed_server`）`discovered=3 enabled=3 failed=0` 且 listening、无残留进程；更新 todo/context/status 与设计文档 §25
## M22: 对比 v4 补齐 Play 基础玩法（聊天/命令、背包/物品/挖掘、生存/持久化） | status: completed
### T22.1: 线格式与官方 codec 校验扩展 | status: completed
- [x] S22.1.1: 按 26.4.1 官方映射补齐 779 编解码辅助（system_chat、container_set_content 46 槽、container_set_slot、set_cursor_item、set_experience、set_time+overworld clock、respawn、player_combat_kill、伤害/饥饿 set_health、游戏模式 abilities、component 网络 NBT、入站 chat/chat_command/container_click/set_creative_mode_slot/set_carried_item/client_command/move flags）及单测
- [x] S22.1.2: 扩展 VerifyPlayPacket.java 覆盖新客户端出站包并用官方 STREAM_CODEC 逐字节验证导出帧
### T22.2: 多玩家 PlayWorld 与聊天/命令 | status: completed
- [x] S22.2.1: `PlayWorld` 改为按玩家 UUID 保存状态（center/sent/背包/选中槽/游戏模式/生存/位置/挖掘），保留旧 nil UUID 兼容 API；后台区块队列按玩家入队/下发
- [x] S22.2.2: `PlayHooks` 增加 `on_play_exit_profile` 并在 `qexed_play`/`HookRegistry`/`ServerHooks` 转发；实现聊天回显/广播（system_chat）与基础命令（help/list/version/plugins/seed/spawn/gamemode/gm/tp/teleport/give/time/kill/clear/xp/experience）
### T22.3: 背包/物品/挖掘/掉落 | status: completed
- [x] S22.3.1: 实现 36 格背包真实同步（46 槽 InventoryMenu 映射）、set_carried_item、container_click（pickup/quick_move/swap/clone/throw 与 cursor 同步）、set_creative_mode_slot、player_action 丢弃
- [x] S22.3.2: 生存模式计时挖掘（PendingDig/hardness/提前容差/ACK）、创造即时破坏零回归、方块掉落物入背包、use_item_on 按选中槽放置与生存消耗
### T22.4: 生存、死亡、重生、经验与时间同步 | status: completed
- [x] S22.4.1: 生存状态（生命/饥饿/饱和/自然回复/星饿/摔落/虚空伤害）、死亡 `player_combat_kill` 与 `client_command(0)` 重生 `respawn`、经验 `set_experience`、昼夜时间 `set_time`（含 overworld clock）
### T22.5: 玩家数据与世界 `.mca` 持久化 | status: completed
- [x] S22.5.1: 玩家数据按 UUID 命名 NBT 落盘 `<save>/playerdata/<uuid>.dat`（on_play_enter 恢复、tick 周期保存、on_play_exit_profile 保存），默认内存模式不污染测试
- [x] S22.5.2: `ChunkData::to_nbt()` 产出 26.4.1 命名 NBT（可被 `from_nbt` 重解析）；脏区块经 `qexed_world::region` 写回 `<save>/region/r.x.z.mca`，`chunk()` 优先读盘
### T22.6: 回归测试、端到端验证与文档 | status: completed
- [x] S22.6.1: 新增单测/集成测试（背包/聊天/命令/挖掘/生存/死亡重生/玩家与区块持久化）；保持 `play_world.rs`/`chunk_streaming.rs`/`play_break_place.rs` 零回归
- [x] S22.6.2: 运行 `cargo check --workspace --all-targets`、`cargo test --workspace`（含进程插件二进制）、`qexed_bench all --strict`、官方 codec 校验；同步 `.opencode/` 文档并提交

## M23: 插件与内核层多世界（维度感知 ChunkSource + 自定义世界） | status: completed
### T23.1: 内核多世界契约 | status: completed
- [x] S23.1.1: qexed_kernel 新增 world 模块（WorldDescriptor、WorldChunkMode、WorldSource 同步区块操作契约）；ChunkSource 增加默认维度感知方法 generate_chunk_in/generate_chunks_in/worlds/supports_dimension（`world::tests` + `engine::tests::chunk_source_dimension_defaults_and_multi_world_override` 通过）
### T23.2: Core SDK 多世界路由与自定义世界 | status: completed
- [x] S23.2.1: EngineHub/CoreSdk 支持 register_world/unregister_world/registered_worlds/worlds/world/world_source/generate_chunk_in/generate_chunks_in/load_chunk/save_chunk/unload_chunk；remove_plugin/clear_runtime 清理归属世界；`CoreError::InvalidWorld` 校验空维度/重复/非同步；`facade_multi_world_routing_and_custom_world_rollback` 通过
### T23.3: 原版与进程插件多维度 | status: completed
- [x] S23.3.1: VanillaChunkSource 按维度惰性缓存 World 并声明三主维度描述（overworld -64/384/63、the_nether 0/256/32、the_end 0/256/0），短名规范化；ProcessChunkSource::generate_chunk_in 按请求传维度；`vanilla_chunk_source_generates_all_three_vanilla_dimensions` 与真实进程插件下界测试通过
### T23.4: 测试、文档与验证 | status: completed
- [x] S23.4.1: 新增内核/SDK/原版/进程多世界测试；`cargo check --workspace --all-targets` 无 error、`cargo test --workspace` 132 套件 0 failed、`qexed_bench all --strict` 8 项 STRICT_OK；同步设计文档 §27 与 `.opencode/` 状态；代码提交 `e7b4eee97` 与文档提交已推送 `origin/r1`

## M24: 创建临时世界与自定义世界生命周期 | status: completed
### T24.1: 世界描述、请求与生命周期模型（内核） | status: completed
- [x] S24.1.1: qexed_kernel 新增 `WorldPersistence::{Persistent,Temporary}`、`WorldDescriptor::temporary`/`with_persistence`/`is_temporary`、`WorldCreateRequest`（`custom`/`temporary`/`generated_from`/`with_source`）；`world::tests` 覆盖
### T24.2: EngineHub / CoreSdk 创建、删除、重置 | status: completed
- [x] S24.2.1: `EngineHub::create_world` 校验并支持临时世界宿主内存存储；`CoreSdk` 新增 `create_world`/`create_temporary_world`/`delete_world`/`reset_temporary_world`；`supports_dimension` 覆盖临时世界；`facade_temporary_world_lifecycle_and_host_memory_storage` 通过
### T24.3: 测试、文档与验证 | status: completed
- [x] S24.3.1: `cargo test -p qexed_kernel` 21 passed、`cargo test -p qexed_sdk_core` 11+5 passed；`cargo check --workspace --all-targets` 无 error；`cargo test --workspace`（带进程插件二进制）132 套件 0 failed；`qexed_bench all --strict` 8 项 STRICT_OK；同步设计文档 §28 与 `.opencode/` 状态并推送

## M25: 进程插件通用调用协议与插件调用性能门禁 | status: completed
### T25.1: CoreSdk 远程服务互调与清理 | status: completed
- [x] S25.1.1: 新增 `qexed_sdk_core::remote`（`RemoteService`、`RemoteHub`）；`CoreSdk` 提供 `register_remote_service`/`unregister_remote_service`/`registered_remote_services`/`remote_service`/`remote_methods`/`call_remote`/`notify_remote`；`remove_plugin`/`clear_runtime` 清理；`facade_remote_service_routing_and_cleanup` 通过
### T25.2: 进程协议扩展 Describe/Call/Notify 与夹具测试 | status: completed
- [x] S25.2.1: `qexed_plugin::process` 新增 `OP_DESCRIBE=4`/`OP_CALL=5`/`OP_NOTIFY=6`、编码/解码与 `ProcessChunkSource::describe/call/notify`、`RemoteService` 实现；`ProcessChunkPlugin` 以插件 id 注册远程服务；旧 v1 外部进程二进制零改动通过（`qexed_world_plugin` 5 passed）
- [x] S25.2.2: 新增 fixture 进程 bin `qexed-test-process-plugin` 与 `tests/process_call.rs`（真实子进程 describe/call/notify/生成、经 PluginManager 与 CoreSdk 调用、清理）；`cargo test -p qexed_plugin` 全绿
### T25.3: 调用路由优化、基准与文档验证 | status: completed
- [x] S25.3.1: `generate_chunk_in(s)` 单次读锁内取 world 与当前引擎；`qexed_bench` 新增 `plugin-call`/`plugin-call-sdk`/`plugin-call-require`（约 3.1 / 40.8 / 52.7 ns/call，p99 ≤ 1µs STRICT_OK）
- [x] S25.3.2: `cargo check --workspace --all-targets` 无 error、`cargo test --workspace` 133 套件 0 failed、`qexed_bench all --strict` 11 项 STRICT_OK；设计文档 §29 与 `.opencode/` 状态同步并推送

## M26: 实时 tick 驱动插件系统与进程插件推送/超时 | status: completed
### T26.1: 实时 tick 驱动（内核/插件运行时/服务端） | status: completed
- [x] S26.1.1: 新增 `TickEvent`、`KernelShared::run_live_tick`/`scheduler_tick`、`PluginManager::run_tick`/`tick`；`qexed_server` 全局 `QEXED_TICK_INTERVAL_MS`（默认 50ms）tick 任务；`qexed.example` 订阅并上报 `qexed_example.server_ticks`
- [x] S26.1.2: 测试：kernel 22 passed、`qexed_plugin::live_tick` 1 passed、`qexed_plugin_example` 2 passed、`qexed_server --test live_tick` 2 passed（真实服务端 tick 推进与 `=0` 关闭）
### T26.2: 进程插件主动推送与请求超时 | status: completed
- [x] S26.2.1: 进程客户端读线程 + 超时（默认 30s，`with_timeout`/`QEXED_PROCESS_TIMEOUT_MS`）、`STATUS_PUSH` 推送帧编解码、`set_event_handler`/`clear_event_handler`、`ProcessPluginEvent` 转发内核事件总线；`ProcessChunkPlugin::with_timeout`
- [x] S26.2.2: fixture 增加 `pid`/`hang`/`emit_push`；`process_call` 6 passed 覆盖推送分发、超时重启、经 CoreSdk 总线事件；真实 v1 外部进程 `qexed_world_plugin` 5 passed 零回归
### T26.3: 文档与全量验证 | status: completed
- [x] S26.3.1: `cargo check --workspace --all-targets` 无 error、`cargo test --workspace` 135 套件 0 failed、`qexed_bench all --strict` 11 项 STRICT_OK；设计文档 §30 与 `.opencode/` 状态同步并推送

## M27: Play 层多世界 | status: completed
### T27.1: 维度模型与维度化世界状态 | status: completed
- [x] S27.1.1: `qexed_play_world::dimension`（常量/别名规范化/类型 ID/原版目录布局）；`PlayerSession.dimension` 与 NBT `Dimension` 读写；`PlayWorld` 区块缓存/后台队列/就绪流按维度隔离，`chunk_in`/`get_block_in`/`set_block_in`/`spawn_y_in` 经 `generate_chunk_in` 与维度 `.mca` 存取
- [x] S27.1.2: `respawn_payload_in` + `spawn_frames_for` 保存维度非主世界时附加 respawn；`switch_dimension_for` 切维度重发初始世界帧；方块更新按维度广播隔离；`/dimension [overworld|nether|end]` 命令与 `/spawn`/`respawn` 使用当前维度
### T27.2: 测试与全量验证 | status: completed
- [x] S27.2.1: `qexed_play_world` 新增 `dimension` 单测、NBT 维度往返、`tests/multiworld.rs` 2 passed（切维度/respawn/持久化 DIM-1/重载/广播隔离）；既有测试全绿
- [x] S27.2.2: `cargo check --workspace --all-targets` 无 error、`cargo test --workspace` 136 套件 0 failed、`qexed_bench all --strict` 11 项 STRICT_OK；设计文档 §31 与 `.opencode/` 状态同步并推送

## M28: 插件可修改服务端主 MC 版本 + 26.4.1 Play 逻辑第三方插件化 | status: completed
### T28.1: 主 MC 版本目录与动态主版本服务 | status: completed
- [x] S28.1.1: `qexed_protocol` 暴露受支持协议目录（`supported_protocols`/`is_supported_protocol`/`resolve_protocol`/`game_version_of_protocol`、`MIN_PROTOCOL`/`MAX_PROTOCOL`/`PROTOCOL_COUNT`）与 `ServerVersion` 动态主版本句柄（校验只能设为 qexed_protocol 支持版本）；`cargo test -p qexed_protocol --lib` 5 passed
- [x] S28.1.2: `qexed_sdk_core` 接入主版本：`CoreSdk::{primary_protocol,primary_game_version,set_primary_protocol,set_primary_game_version,server_version,supported_protocols}`、`CoreError` 新错误、插件归属与 `remove_plugin`/`clear_runtime` 回滚；`PluginManager` 注册 `ServerVersion` 内核服务；`cargo test -p qexed_sdk_core` 11+6 passed
- [x] S28.1.3: `qexed_status` `ServerSettings.server_version` 接入；默认保持按客户端协议回显，插件显式设置主版本后 Status 报告主版本名/协议号；`status_hooks` 4 passed（新增覆盖/默认回显用例）
### T28.2: 26.4.1 Play 逻辑迁为 T0 插件 | status: completed
- [x] S28.2.1: 新增 `crates/plugin/qexed_play_plugin`（清单 id `qexed.play.26_4_1`），包装 `qexed_play_world::{PlayWorld,PlayWorldHooks}`，仅当主版本为 779 时注册/激活（`PrimaryProtocolGate`）；`ctx.on_cleanup` 移除钩子并回滚主版本；`tests/play_plugin.rs` 6 passed
- [x] S28.2.2: `qexed_server` 移除硬绑定 `ServerHooks`/`PlayWorldHooks` 与 `qexed_play_world` 依赖，改为内建注册 `PlayWorldPlugin` 并直接用 `manager.hooks()`；未启用插件时退化到最小 Play 基线；`qexed_server` tests 3+2 passed（真实客户端）
### T28.3: 测试、文档与全量验证 | status: completed
- [x] S28.3.1: 新增/更新测试（版本目录合法/非法、主版本设置与回滚、Status 覆盖、`ServerVersion` 服务共享、插件注册/未注册退化、禁用/退出清理回滚）
- [x] S28.3.2: `cargo check --workspace --all-targets` 无 error、`cargo test --workspace`（带进程插件二进制）139 套件 0 failed（`%TEMP%\opencode\m28_workspace_tests.log`）、`qexed_bench all --strict` 11 项 STRICT_OK（`%TEMP%\opencode\m28_bench.log`）；设计文档 §32 与 `.opencode/` 状态同步并提交推送

## M29: 浅屿闲游 Paper 26.3 兼容底座（qexed_server / 插件 API） | status: completed
### T29.1: 26.3（777）原生 Play 世界启用与协议回归 | status: completed
- [x] S29.1.1: `qexed_play_world::supports_native_world`（764..=779）放宽 `PlayWorldHooks` 门控，`qexed_play_plugin` 门控同步为转译家族；单测 + 真实 26.3 无头客户端 `PlayReady` E2E（`qexed_server --test play_26_3` 1 passed）与 26.4.1 break/place 3 passed
- [x] S29.1.2: `cargo test -p qexed_play -p qexed_play_world -p qexed_play_plugin -p qexed_translate -p qexed_door -p qexed_protocol` 全绿（含 610 protocol 布局、25+ translate 跳测试、qexed_play_plugin 6 passed），无回归（`%TEMP%\opencode\m29_related_tests.log`）
### T29.2: Paper 风格配置与 RCON | status: completed
- [x] S29.2.1: `qexed_properties`（Java properties 解析，5 passed）+ `qexed_server::server_config` 从 `QEXED_ROOT/server.properties` 读取 `server-ip`/`server-port`/`motd`/`online-mode`/`network-compression-threshold`/`max-players`/`enable-rcon`/`rcon.port`/`rcon.password`/`level-name`（env 优先），`qexed_play_world` 默认存档目录支持 `level-name`；启动输出 `Done (Xs)! For help, type "help"`；`--test paper_config_rcon` 2 passed
- [x] S29.2.2: 新增 `qexed_rcon`（Source RCON 单包认证兼容 `mc_rcon.py`、失败 id=-1 断开、单包响应截断；TCP 集成 3 passed）；`qexed_sdk_core` 插件命令注册表 + `HookRegistry` 在线玩家表；`qexed_server` 启动 RCON（`QEXED_RCON_*` 可选覆盖）与 `list`/`version`/`plugins`/`tps`/插件命令；真实进程 + `E:\浅屿闲游` 的 `mc_rcon.py` 实测冒烟命令与错误密码均符合预期
### T29.3: Velocity modern forwarding、插件消息与 `/server` | status: completed
- [x] S29.3.1: Login 阶段 `LoginPluginRequest/Response` 与 Velocity modern forwarding 验签（`forwarding.secret`），透传 UUID/地址/属性；`paper-global.yml` `proxies.velocity.*` + env 配置；`qexed_login` `velocity.rs`/三流程接线/单测+4 集成测试 + `qexed_server` 真实 26.3 子进程 E2E（合法转发档案、无转发统一断开文案、日志不泄露 secret）
- [x] S29.3.2: Play 插件消息（`bungeecord:main`）与 `/server <name>` 跨服切换；779 `custom_payload` codec/命令/世界回复与推送、`ProtocolStep340`/`ProtocolStepLegacyPlay` 旧协议通道投影与 1.7 `ShortByteArray` 前缀、`ProtocolStepLegacy` 777 包 ID 重映射透传测试
- [x] S29.3.3: 全量验证与设计文档 §33 同步；`cargo check --workspace --all-targets` 无 error、`cargo test --workspace` 148 套件 0 failed（`%TEMP%\opencode\m29_workspace_tests.log`）、`qexed_bench all --strict` 11 项 STRICT_OK（`%TEMP%\opencode\m29_bench.log`）；代码/文档分别提交并推送 `origin/r1`


## M30: 764..777 协议投影补齐（对齐 qexed 26.4.1 Play 输出）与浅屿闲游切换 | status: in_progress
### T30.1: 真实 Velocity 代理 E2E 与旧协议光照掩码投影 | status: completed
- [x] S30.1.1: 新增 `crates/plugin/qexed_server/tests/velocity_proxy.rs`（真实 Velocity 3.5 + 临时 qexed 后端 + 775 无头客户端 + RCON `list`）；`cargo test -p qexed_server --test velocity_proxy -- --nocapture` 1 passed
- [x] S30.1.2: `ProtocolStepLegacy::project_light_data_masks` 对 `client_protocol <= 776` 将 779 byte-array BitSet 4 masks 投影为 long[]（`level_chunk_with_light`/`light_update`）；`cargo test -p qexed_translate --test protocol_legacy` 13 passed；代码提交 `9b1327500` 已推送 `origin/r1`
### T30.2: 764..777 区块内容与 ID 投影 | status: completed
- [x] S30.2.1: `OnceLock` dense 映射缓存（blockstate/item/biome/blockentity，按 hop 预建 `Vec<i32>`，覆盖层优先，确定性 fallback）
- [x] S30.2.2: 完整重写 `level_chunk_with_light`（x/z + heightmaps NBT/map + 24 sections、biome 4096→64 降采样、764..=769 long 数组长度前缀、≤774 无 fluidCount、≤776 mask 单次重写、777 byte-array 透传）
- [x] S30.2.3: `block_update` state ID 重写 + item/container/cursor/set_time/default_spawn_position/respawn/system_chat/player_combat_kill 投影（修复 764 组件 TAG_String u16 BE 长度与 playerId VarInt 前缀）
### T30.3: 回归测试 | status: completed
- [x] S30.3.1: 替换占位 chunk fixture（SINGLE/LINEAR/HASHMAP/GLOBAL、fluidCount、779 独有 biome/blockstate fallback、NBT heightmaps、long 数组前缀、block entity NBT）；补 block_update、set_time、default_spawn_position、container/cursor、respawn、764 chat/kill、掩码+内容联合投影断言；`protocol_legacy` 18 passed
- [x] S30.3.2: `cargo check --workspace --all-targets`=0、`cargo test --workspace`（带 `QEXED_TEST_PROCESS_CHUNK_BIN`）149 套件 0 failed（`%TEMP%\opencode\m30_t30_2_workspace.log`）、`qexed_bench all --strict` 11 项 `STRICT_OK`（`%TEMP%\opencode\m30_t30_2_bench.log`）；代码提交与文档提交分别推送 `origin/r1`
### T30.4: 浅屿闲游 5 服备份/切换与插件迁移 | status: in_progress
- [x] S30.4.1: 备份 5 服 Paper 配置/世界/插件回滚副本（`.qexed-rollback-20261226-222903`）；扩展 `stack_ctl.py` 支持 `--engine qexed` 并修复 PID 误判；重建 `qexed_server.exe`；5 服安装 `qexed.world.pumpkin` 并实测启动 + Velocity/Geyser 联调 + 26.1 客户端 E2E
- [ ] S30.4.2: 按 `plugin_inventory.json` 迁移 5 服 144 个 Paper 插件 jar（57 个插件名，B1/B2/B3 三批）——受阻：qexed 尚未实现 Bukkit/Paper JVM 桥，详见 `.opencode/sync-issues.md`
### T30.5: 搬回 qexed_log 并禁用 println!/print! | status: completed
- [x] S30.5.1: 从 `f5c2f8993^` 恢复 `qexed_log`（`crates/log/qexed_log`，tklog + `log` 门面 + `log.toml` 配置 + CLI stdout 通道），接入 `qexed_server` / `qexed_door` 入口
- [x] S30.5.2: 清零全仓库 194 处 `println!`/`print!`（服务端改 `log::*`，CLI 改 `qexed_log::stdout_line`/`stdout_write`，build.rs 用 `stdout().lock()`，单测改断言），新增 `tests/no_print_macros.rs` 守卫随 `cargo test --workspace` 强制执行
- [x] S30.5.3: `cargo check --workspace --all-targets`=0、`cargo test --workspace` 152 套件 0 failed、`qexed_bench all --strict` 11 项 STRICT_OK、release 二进制与控制台/文件日志冒烟通过
## M31: 把 v4 已有全部功能还原到 r1（含小游戏） | status: in_progress
### T31.0: 5 服 release 更新、合并上游与 PR | status: completed
- [x] S31.0.1: `stack_ctl.py stop --engine qexed` 停 5 服释放 `target/release/qexed_server.exe`，重建 release 并重启 5 服全部 ready，`log.toml`/`log/qexed.log` 与 `[INFO] Done (Xs)!` 生效
- [x] S31.0.2: `git fetch upstream` + `git merge upstream/r1` 合并上游 PR #39–#41，推送 `origin/r1` 与 `upstream/r1`（82babe0f1）；直推导致 PR 无差异，待新功能提交后创建 PR
### T31.1: 移植 v4 WASM 插件 API/SDK 与 29 个示例插件（含小游戏） | status: completed
- [x] S31.1.1: 复制 `qexed_plugin_api`（不含 server feature，仅 serde）与 `plugins/v4`（SDK + 29 个示例插件，含 xiangqi/tictactoe），全部编译为 `wasm32-unknown-unknown` 并验证
- [x] S31.1.2: 以独立 GPL 进程插件 `plugins/v4-compat` 承载 v4 WASM 宿主运行时（wasmtime、事件派发、宿主 API、经济/存储/服务、15 字段实体/NPC 控制），经 process v1 帧协议与宿主通信；宿主 `qexed_plugin_api::bridge` + `qexed_play_world::external_bridge` 中性批量协议，`qexed_server` 零 v4 依赖（`cargo tree -p qexed_server` 无 mongodb/wasmtime/mysql_async/redis/rusqlite）
- [x] S31.1.3: 接入 `qexed_server` / `qexed_play_world` 事件与命令路由，实测小游戏插件加载与运行（29 个 wasm 加载；`qexed_play_world` 45 tests、`qexed_world_plugin` 5、`qexed_translate` 全绿；26.1 真实 GUI 经 Velocity 实测中国象棋菜单/NPC/开局/棋盘/棋子/BossBar/走子 AI/右键实体选中/离开大厅，井字棋菜单/开局/棋盘/命令与右键棋盘落子；pumpkin 插件支持自定义维度回退，截图与游戏视频在 `E:\浅屿闲游\test_reports\2026-11-27\shots\`）
### T31.2: v4 服务端功能对照还原与矩阵 | status: in_progress
- [ ] S31.2.1: 输出 v4 vs r1 功能矩阵，还原缺失的服务端功能（命令/权限/经济/占位符/NPC/实体/背包/合成熔炉附魔/世界编辑/红石等）
### T31.3: 全量验证与 PR | status: completed
- [x] S31.3.1: `cargo check/test --workspace`、`qexed_bench all --strict`、5 服实测、代码/文档分离提交并创建 PR #42（https://github.com/qexed/qexed/pull/42，含截图与游戏视频链接；注：本机未找到 Qexed Doc Bot App 私钥，PR 由 Inotart 账号创建，见 `.opencode/sync-issues.md` SI-3）

### T31.4: 示例/玩法插件独立仓库与 SDK MIT 许可 | status: completed
- [x] S31.4.1: 将 `qexed_r1/plugins/v4`（`qexed_plugin_sdk` + 29 个示例/玩法教学插件）整理迁出到 `qexed/qexed-example-demo-plugins`（commit `0406b97`，已推送 main，29 个 wasm 构建通过），随仓库 vendored `qexed_plugin_api` 并给 SDK/API 独立 MIT `LICENSE` 与 Cargo `license = "MIT"`（仓库根既有 MITNC 许可保持不变）
- [x] S31.4.2: 更新 r1 侧引用与文档（README、`v4-compat`/`process_events` 测试支持 `QEXED_V4_WASM_DIR` / wasm 缺失时跳过、部署说明指向示例仓库），全量 `cargo test --workspace -j 4` 155 套件 0 failed，提交推送 `origin/r1`

## M32: 参考 gtasa-windows-matching 源码优化区块/实体等引擎（并行） | status: completed
### T32.1: 拉取源码并输出可落地的引擎优化分析报告 | status: completed
- [x] S32.1.1: 克隆 `Almamu/gtasa-windows-matching` 至 `E:\code\gtasa-windows-matching`（commit `ea41f44e753c5fc22fce41bf5ec6ef0f038582de`，GPL-3.0 仅参考），分析其流式资源/区块与扇区网格、实体池、空间索引/四叉树、可见性与 LOD、负载监控、任务调度、存档等机制并对照 r1 引擎现状（11 条瓶颈假设）
- [x] S32.1.2: 产出 `.opencode/docs/gtasa-windows-matching-analysis.md`（730 行，含机制对照表、不适用项、P0/P1/P2 路线图、7 个专题设计草案、参考文件地图；未复制 GPL 代码）

### T31.5: 实机问题修复（自定义维度 void 区块 / 跨维度加载 / 编辑区域保护 / 命令路由） | status: completed
- [x] S31.5.1: 自定义维度改用纯空气 void 区块（ChunkData::void + PlayWorld::chunk_in 不走引擎 + qexed_world_plugin void NBT），消除负 y 地下昏暗与 Overworld 地形开销；测试 qexed_play_world 41 lib + multiworld 3 等、qexed_world_plugin 5 passed
- [x] S31.5.2: 跨维度 Teleport 直接以目标坐标切维度（switch_dimension_at_for）并同步下发目标中心区块，不再先落默认出生点；修复 tictactoe 进场 30s chunk 加载超时
- [x] S31.5.3: 贯通 world_register_edit_region 到宿主（ExternalAction::RegisterEditRegion + PlayWorld 区域表），自定义维度默认只读、破坏/放置被拒时回滚 block_update + ACK，插件写入按 llow_plugin_write；小游戏内不再误破坏方块
- [x] S31.5.4: 修复 /help 被 Skyblock 插件劫持：dispatch_command 未声明命令早退回退内置帮助；示例仓库 skyblock 命令处理按声明过滤（commit a86b86 已推送）并兼容 Vec 命令声明；v4-compat 15 lib + 3 wasm_plugins 通过；新 release qexed_server.exe/qexed_v4_compat.exe 与 29 wasm 已部署 5 服并复测 /help、/xiangqi、void 象棋棋盘正常

### T31.6: 小游戏实体渲染修复（跨协议实体类型 ID 映射） | status: completed
- [x] S31.6.1: `qexed_translate` 补齐 entity 稠密映射（779/778 entities → 764..777，逐跳 diff 链；兜底 `armor_stand`）并在 `project_play_clientbound` 投影 `minecraft:add_entity`（重写 type VarInt；773..777 保留 movement LP 向量、≤772 移除）与 `minecraft:teleport_entity`（≤767 旧布局 `yRot i8 + xRot i8 + onGround`；768..777 透传）
- [x] S31.6.2: 单测覆盖实体映射 / add_entity（含 movement 保留与移除）/ teleport_entity（764..767 转换、768+ 透传、角度打包与截断）/ armor_stand 兜底；本机 `cargo test -p qexed_translate` 99 passed、`cargo check --workspace --all-targets` 0 error、`cargo clippy --workspace --all-targets -- -D clippy::disallowed_macros` 0 error；**Docker**（`vsc-qexed_r1` 镜像 + 独立 target/cargo volume，CPU 限 4）`cargo test -p qexed_translate --locked` 99 passed（不触碰 5 服）；Docker clippy 进行中
- [x] S31.6.3: release `qexed_server.exe`（29,008,896B，17:08）已部署 5 服并启动；26.1 GUI 经 Velocity `/xiangqi` 实测棋子实体与配置一致（将=villager、士=wandering_trader、象=llama、马=horse、车=cow、炮=goat、兵=pig），截图 `test_reports/2026-11-27/shots/mc_xiangqi_fixed_entities.png` 与 `_zoom.jpg`；PR #47 已合并（merge commit `9653d8854`，https://github.com/qexed/qexed/pull/47），Docker clippy exit 0
- [x] S31.6.4: 用户新增要求：后续测试在 Docker 中执行，不停止/重启 5 服、不操控用户游戏客户端/窗口（本次实机验证后已关闭 Commander 自启 GUI 客户端 pid 22752，5 服保持运行；Docker 测试使用 `vsc-qexed_r1` 镜像 + 独立 target/cargo volume + `--cpus 4`，未触碰 5 服）

## M33: 浅屿闲游 RPG 服（rpg1）插件能力实现 | status: in_progress
### T33.1: RPG 服插件能力矩阵与差距分析（v4 → r1） | status: completed
- [x] S33.1.1: 基于 `E:\浅屿闲游\源码` rpg1 自研插件清单（46 jar/43 自研）与 `E:\code\qexed-v4-merge\crates\qexed\src` v4 实现、r1 现状，输出 `.opencode/docs/rpg-plugin-capabilities.md`（353 行：插件能力矩阵、10 组能力差距、v4 参考/ r1 现状、P0–P3 路线图、第一批 5 项、风险）；关键发现：pyrpc `floodgate:netease` MessagePack+zlib 约 90 个 `qexed_*` 客户端通道需通用双向 `custom_payload`，核心缺口在宿主派发（v4-compat 40 个事件/查询已就绪）
### T33.2: 第一批 RPG 插件平台能力（战斗/事件链） | status: completed
- [x] S33.2.1: 扩展 `qexed_plugin_api::bridge` / `qexed_play_world` / `plugins/v4-compat`：完整 PlayerAttack 事件链（目标实体 id/uuid/type、武器、伤害/击退/火焰，插件响应 cancel/damage/knockback/fire_ticks 应用）、受管实体运行时血量与死亡移除广播、BlockBreak/PlayerDeath 事件派发（commit `10e813d73`；`EntityAttackResult` 不提前 return，后续动作保持生效，含回归测试）
- [x] S33.2.2: 单测（qexed_plugin_api 2、qexed_play_world host_tests 新增攻击/破坏/死亡/后续动作；v4-compat 16 lib/3 wasm）+ 本机 `cargo check --workspace --all-targets` / clippy 0 error；**Docker 验收通过**：`cargo test -p qexed_plugin_api -p qexed_play_world --locked` exit 0（qexed_plugin_api 2 passed、qexed_play_world 各套件通过，独立 volume/`--cpus 4`，未触碰 5 服/桌面）；PR 待创建合并
### T33.3: RPG 后续批次（P0-2..5 与插件实现） | status: in_progress
- [x] S33.3.1a: `MiningSpeed`/`BlockDrops` 宿主挂接（PR #50 已合并）
- [x] S33.3.1b: 实体/玩家命名空间 KV + 属性模型（PDC 等价）、物品扩展数据 + 真实 Title/ActionBar、通用双向 custom_payload（pyrpc `floodgate:netease`）——PR #54 已合并（`ExternalEvent/ExternalAction` KV/Attributes/TitleFull/ActionBar/CustomPayload/GiveItem 扩展字段；Docker 全绿）
- [ ] S33.3.2: 按 `rpg-first-batch-port-spec.md` 实现 rpg1 首批 5 插件等价能力；P1–P3 实体 AI/药水/展示实体与各 rpg1 插件
- [x] S33.3.3: `plugins/rpg1-compat/` 进程插件首批 5 插件等价实现（entity_level/entity_model/hudinfo/level_stats/nameplate + pyrpc 通道 + KV/配置解析；单元 26 + bin 2 + 集成 6 passed；PR #55）

## M34: T1 原生动态库插件运行时（runtime = "native"） | status: completed
### T34.1: T1 版本化 Native ABI、Loader 与示例/测试 | status: completed
- [x] S34.1.1: 新增 `qexed_native_abi`（ABI v1：版本/describe/create/register/enable/disable/unload/destroy、可选 tick/call/entity_tick_batch/generate_chunk；Host API：log/config_read/config_write/call_service/register_command/register_tick、能力与路径安全）；`qexed_plugin::native`（NativeLoader 默认注册、版本与 id/version 校验、不 dlclose 泄漏策略、NativePlugin 生命周期、NativeChunkSource/NativeRemoteService/NativeEntityBehavior、tick 预算计时）
- [x] S34.1.2: 新增 `qexed_native_example` cdylib 示例/fixture（plugin.toml + 导出符号 + 测试方法）；`qexed_plugin/tests/native_plugin.rs` 覆盖加载/错误/命令/远程调用/tick/配置能力/区块源/卸载生命周期；Docker 33 passed（含 4 个 native_plugin 用例）、clippy 0 error；Windows native_plugin 4 passed + workspace check 通过
- [x] S34.1.3: 文档（`.opencode/docs/plugin-system-design.md` §34 + `readme.md` 插件运行时表）；PR #49 已合并（merge commit `7a4a39ecd`，CI no-println pass、clippy pass），文档提交推送；不触碰 5 服/用户游戏

## M35: 服务端完整度对标 Pumpkin / Paper / Folia（长期总目标） | status: in_progress
> 用户长期任务：最终结果应与 Pumpkin、Paper、Folia 服务端完善程度媲美。每批改动必须：Docker/隔离环境验证、零回归、提交代码/文档分离提交并 PR 合并；不得停/启 5 服或操作用户游戏客户端（除非用户明确要求）；`.opencode/todo.md`/`context.md`/`status.md` 保持最新、未验证项不得标记完成。
### T35.1: 对标能力矩阵与长期路线图 | status: completed
- [x] S35.1.1: 对照本地参考源码（`E:\code\pumpkin-sparse`、`E:\code\paper-fork-qyxy\paper`、`E:\code\codes\地下世界服务器\Folia`、`E:\code\qexed-v4-merge`）与 qexed 现状，产出 `.opencode/docs/server-parity-roadmap.md`（283 行/51KB：参考源码可见性、对标框架、qexed 基线、8 组差距矩阵、P0–P4 阶段与量化验收、决策/风险、Top-10 下一步）；结论：差距集中在原版玩法纵深、插件生态（SI-1 57 插件 0 迁移）、并发模型（PlayWorld 全局锁/顺序 Scheduler/无区域所有权）；P0 优先：T1 Native 收口 → Docker+PlayWorld 真实基准 → RPG 战斗链/custom_payload → T31.2 v4 功能取舍 → T3 JVM 桥/T2 路径决策
### T35.2: 运行时分层补齐（对标插件完善度） | status: in_progress
- [x] S35.2.1: T1 原生 cdylib 插件运行时（PR #49 已合并，设计 §34 + readme 已更新）
- [x] S35.2.2: T2 WASM 运行时评估完成（`.opencode/docs/t2-t3-plugin-runtime-plan.md`：先统一 v4-compat 进程桥增强 + fuel/epoch/能力门禁/EventBatch v2/批量 outbox；门禁触发才做 MIT 宿主 qexed_wasm_core 直载 wasmtime）；T4 脚本/自定义注册表/资源包合并路线已列后续
- [x] S35.2.3: T3 方案评估完成（`.opencode/docs/t2-t3-plugin-runtime-plan.md`：外部子进程 JVM 桥为主 + Rust 等价底座 + Paper 回滚兜底；不做同进程 JNI、不兼容 NMS；B1→B2→B3 分批验收 SI-1；待用户决策 U1/U2 后于 M40 立项实现）
- [x] S35.2.4: T3 JVM 桥 MVP 宿主插件 `qexed_bukkit_host`（opt-in；零 JNI/GPL 依赖；配置/协议/进程管理；10+2 passed）+ 真实 jar 门禁 `plugins/bukkit-bridge/tests/b1_gate.rs`（如实报告 0/12 VERIFIED、3 DEGRADED、9 INCOMPATIBLE；缺口：FileConfiguration/Gson/Adventure Component/Netty AttributeKey/ServicesManager/SpawnCategory/TabExecutor；PR #55）
### T35.3: 原版玩法与引擎完整度（对标 Paper/Pumpkin） | status: pending
- [ ] S35.3.1: 生存核心（合成/熔炉/附魔/铁砧/酿造/食物/药水/经验/耐久/物品组件与 NBT、方块实体/容器/箱子/漏斗/告示牌、掉落物/经验球、红石/流体/随机刻/区块 tick、世界生成/结构/维度、床/难度/PVP/世界边界）
- [ ] S35.3.2: 实体/生物系统（自然生成、AI/寻路/战斗/掉落/受伤死亡/投射物/载具、受管实体与自定义实体统一、插件事件/查询完整挂接）
- [ ] S35.3.3: 服务端规则与管理（权限/OP、白名单/封禁、命令覆盖、聊天/队伍/跨服、世界保护/领地、备份/监控/RCON/自动恢复）
- [x] S35.3.4: 原版生存第一批（PR #55）：`CraftingGrid` 2×2/3×3 shaped/shapeless 配方与 PlayWorld 合成点击/回滚；`FurnaceState` 200 tick 熔炼/燃料/进度/熔炉窗口/`container_set_data`；`BlockEntity`（chest/barrel/sign/furnace 等）Anvil `block_entities` NBT 与 `.mca` 持久化、779 `block_entity_data`/`level_chunk_with_light` `blockEntitiesData`（绝对坐标、`OptionalNbt` 0/0x0a）；`GameplayHooks`；`qexed_play_world` 55+3+2+5+3+3+2 tests passed
### T35.4: 网络/协议/客户端兼容与性能对标 | status: pending
- [ ] S35.4.1: 54 协议投影补齐（含 ≤763 旧协议实体/世界/容器/物品投影）、ViaVersion/ViaVelocity、Geyser/基岩与 floodgate:netease 通道、资源包/自定义注册表同步
- [ ] S35.4.2: 性能与基准（M32 P0 落地：区块/实体流送、空间索引、调度/批量、零拷贝 ABI、红石/网络基准；对标 Folia/Paper 区域化多线程；10k 实体/100k 熔炉/区块流送/连接压测；看门狗/预算/诊断）
### T35.5: 质量、测试与交付体系 | status: pending
- [ ] S35.5.1: workspace 测试/CI（Windows/Linux/Docker）与跨平台修复；基准阈值回归；模糊/压力/并发/回放/回滚；文档/迁移/发布流程；兼容矩阵与限额声明
- [x] S35.5.2: GitHub Actions 增加 `RUSTFLAGS="-D warnings"` 的 `cargo build --all-targets` 零警告门禁（根 workspace + v4-compat），清零存量警告并启用 r1 分支保护要求检查通过后才可合并 PR
- [x] S35.5.3: 线编解码统一到 `qexed_packet`（PR #55）：`PacketWriter` 泛化 `&mut (dyn BufMut + Send)`、`codec::string::write_str`、`codec::nbt::{write_named_tag,write_nbt_string}`、`Position::{packed,unpack}`、整型/浮点/UUID/NBT/VarInt 截断与溢出边界检查（返回 `IncompletePacket` 而非 panic）；删除 `qexed_network`/`qexed_play`/`qexed_configuration`/`qexed_translate`/`qexed_play_world` 手写 VarInt/大端/NBT 编解码；Docker 49 套件 + clippy 0 error
