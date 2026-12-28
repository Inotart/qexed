# 当前 M20：优化区块生成，至少达到原版（历史 M1–M19 见下）

- `ses_d5ddd44d6ffdqs7EFAbRyutnXC` / `r1` / 基线 `4dae2f4e4`（M20 尚未提交）。目标：默认原版地形 `qexed.world.vanilla` 单在途吞吐至少达到打包 26.4.1 原版；保留行为与 54 协议零回退，不以降质量/缩视距/热缓存冒充。
- M20 优化（两轮，均已写入）：① `chunk/mod.rs` quart 网格 + 每列 runtime、`biome.rs` fill_quarts/Voronoi、`climate.rs` BVH、`sampler.rs`/`upscale.rs` 密度快路径与 LinearLattice、`material/mod.rs` 扁平规则、`carver.rs` 缓存、`nbt.rs` 稠密调色板；② `noise/perlin.rs` 梯度表共享 + `add_with_y_samples`/`add_column` 复用 + Y/XZ/XY 栈缓冲去堆分配；`OreVeinDensity` 快路径、`linear_484_cell_volume` + `FinalDensityFused`/`NoodleFused` `write_fused`、`OldBlendedNoiseSampler` 复用 scratch；`PositionalRandomFactory::next_float_at`/`at_after_one_float`；`GlobalFluidPicker` 枚举与 `is_obviously_air_above`；`OreDensity` 枚举、`apply_ore` 先 roll 早退、`fill_chunk` biome 直索引与 `CarvingMask::column_base/is_carved_at`。
- 全部临时 profiler/探针已移除（`prof_rdtsc`/`PROF_*`/`BANDPROF`/`QEXED_FILLTIME`/`ORE fast=`），临时 `examples/phase_probe.rs` 已删除；保留 `examples/terrain_bench.rs`、`tools/TerrainBench.java`、`tests/terrain_performance.rs`（未跟踪待提交）。
- 本轮三轮交替实测（`12345 64 256 -8 -1`，release，heights 全 16105）：Rust `mean 16.828–17.599ms`（p50 16.041–16.363，p95 25.947–30.111，`56.82–59.42 chunks/s`）；Java 同机 `mean 35.084–38.171ms`（p50 33.459–36.767，p95 52.908–57.584，`26.20–28.50 chunks/s`）；约 2.0–2.2× 吞吐。此前阶段分解（clean `phase_probe`，已移除）：total≈18.0ms（noise≈6.0–6.5、fill≈8.1–8.5、biome≈1.6–1.8、carve≈0.8、height≈0.8）。
- 52 块 canonical NBT SHA-256 与 `%TEMP%\opencode\m20-original\fingerprints.txt` 的 52 条哈希零差异（`HASH52_OK`，3 组参数 `12345 2 32 -8 -1`、`-579 0 12 -321 187`、`12345 0 8 1500 -2300`）。
- 后台验证已完成：`cargo check --workspace --all-targets`=0（修复 `tests/aquifer_vectors.rs` 显式 `Box<dyn Fn(i32,i32,i32)->FluidStatus>` 类型标注后）；`cargo test --workspace`=0（130 套件、0 failed，含 `aquifer_vectors`/`biome_cache`/`terrain_performance`/54 协议，日志 `%TEMP%\opencode\m20b_workspace_test.log`）；`cargo build --release -p qexed_server -p qexed_bench_plugins`=0（`m20b_build_srv.log`）；`target\release\qexed_bench.exe all --strict` 8 项 `STRICT_OK`（`m20b_bench.log`）。
- 真实客户端冷跑完成（`%TEMP%\opencode\run_cold2.ps1` + `analyze_cold2.ps1`，隔离端口 25581、全新 `m20_cold2\{srvroot,client}`、`walk_m20\qexed-m20.jar` 5 格/秒 +X 60s 至 x≈305）：144 次 `diag_state`，首采样 `ms=548 loadedChunks=41 expectedChunks=7 renderedSections=11`，`ms=1020 loadedChunks=49 expectedChunks=0 renderedSections=30`；行走中 12 次边界瞬时欠载 41–48 后恢复 49；`expectedChunks` 最大 7（初始），稳态 `renderedSections` 22–62；结束 `ms=72139 loadedChunks=49 expectedChunks=0 visibleSections=63 renderedSections=46 chunksEntered=364`；真实 `packet_error`=0，无 crash/uncaught/diag/walk 错误。客户端/服务端已停止（残留 `javaw` PID 106664 是用户的 PCL 客户端，与本次无关）。
- §24.9 已更新：新增本轮优化列表、三轮交替基准、冷跑证据与验证日志；`todo.md` M20 已全勾、`status.md`/`context.md` 已同步。待办：删除/解决 `.opencode/sync-issues.md`；`git add` 源码（含 `tests/aquifer_vectors.rs` 修复）+ `examples/terrain_bench.rs` + `tests/terrain_performance.rs` + `tools/TerrainBench.java` + `.opencode/*`，提交并推送 `origin/r1`。
- 口径：`TerrainBench.java` 与 `terrain_bench.rs` 同为单在途，含群系、噪声、含水层、雕刻、材质、高度图，排除结构、FEATURES、光照、存储和网络；系统后台应用（cloudmusic/Discord/哔哩哔哩等）会干扰基准，需顺序运行多轮取中位。

- 会话 ID：`ses_d5ddd44d6ffdqs7EFAbRyutnXC`；工作目录：`E:\code\qexed_r1`。
- PR：`qexed/qexed` #36（https://github.com/qexed/qexed/pull/36），`Inotart:r1` → `qexed:r1`，`mergeable=true`（`blocked` 因仓库保护/审核要求，无 CI checks）。冲突已按 ours 解决，合并提交 `83267d083`。
- 当前状态：M1–M19 全部完成并验证；最新提交 `4dae2f4e4`（M19）已推送 `origin/r1`。`.opencode/todo.md` M1–M19 全勾；`.opencode/docs/plugin-system-design.md` §24.4–§24.8 已追加；`.opencode/sync-issues.md` 与 `.opencode/verification-checklist.md` 不存在。剩余事项：PR #36 待维护者批准合并；场景 2 / T1/T2 加载器 / 实体持久化等非本节目标未完成。
- 当前 release 服务：`127.0.0.1:25580`（M19 quart 缓存版，PID 105728，日志 `C:\Users\12198\AppData\Local\Temp\opencode\server_25580_m19.log`）。完整窗口走图截图 `C:\Users\12198\AppData\Local\Temp\opencode\pcl_25580_walk_m19c\walk_m19c.png`（水面+左侧 cliff 地形+天空云+快捷栏）。
- M19（走图地形消失的真正瓶颈）：用户指出 M18 静止正常但「稍微一跑图就不行、肯定是性能问题」。官方 26.4.1 字节码核对 `ClientChunkCache.Storage.inRange` / `LevelExtractor` / `SectionOcclusionGraph` / `SectionUpdateTracker.hasAllNeighbors` / `SkyRenderer` 独立路径；真实走图探针（+X 5 格/秒 75 格，视距 3）修复前 `chunksEntered=2`、`loadedChunks=1→0`、`visibleSections=0`、`renderedSections=0`，30s 内仅 1 个新区块却发 29 个 `SetChunkCacheCenter` 与 13 个 `ForgetLevelChunk`。release 剖析单块生成 15.4s，`compute_biomes` 占 13.9s（98,304 次逐方块 Voronoi + 6 项气候采样）；按 26.4.1 quart（4×4×4）粒度抽出 `BiomeSource::quart_at_block` 并在 `Chunk::compute_biomes` 增加 `(qx,qy,qz)` 缓存 → **0.86s/块（约 17×）**，5 块 NBT 长度与优化前逐一相同；新增 `crates/world/qexed_world/tests/biome_cache.rs` 98,304 方块逐一对齐原路径；修复后走图 `chunksEntered=150 loadedChunks=49 expectedChunks=0 visibleSections=58 renderedSections=40`。`cargo check --workspace --all-targets`=0、`cargo test --workspace`=0、`qexed_bench all --strict` 8 项 `STRICT_OK`。首屏 49 块后台渐进约 40s 填满属渐进加载。
- 已完成确认：2026-12-25 02:14 用 PCL 26.4.1 同款 JVM 参数（`-XX:StackShadowPages=32 --enable-native-access=ALL-UNNAMED --add-exports java.base/jdk.internal.misc=ALL-UNNAMED`）+ 同一份 `assets/` + 真实 SDL/Vulkan 窗口 + `-javaagent ... guiMode=none`，直连 `127.0.0.1:25580` 修复后 release 服务（PID 107456），日志 `C:\Users\12198\AppData\Local\Temp\opencode\pcl_25580_confirm\`：收到 `ClientboundGameEventPacket type=LEVEL_CHUNKS_LOAD_START`，`client_loaded=true`、`notifyPlayerLoaded`、`ServerboundPlayerLoadedPacket` 正常发出，无「Timed out while waiting」/「连接超时」/崩溃。PCL 自身 `latest.log` 仍是修复前 23:02 的旧记录，未点击 PCL 启动器 UI（其启动参数已按 `26.4.1.json` 等效复现）。
- M18 交付物与证据：`codec.rs` `static_light_data()` 按 26.4.1 `ByteBufCodecs.BIT_SET` 与旧版 `light_for_mode(Static)` 发 24 section 全天空光 15（skyUpdates=24、blockUpdates=0，共 49213B），`registry.rs` 新增 `fluid_states`/`is_fluid` 使 `LevelChunkSection.fluidCount` 按真实流体状态计数，`world.rs` 默认视距 1→3（对齐旧版 `view_distance=3`）；官方 `DecodeChunk.java` 解码整包 `DECODE_OK remaining=0`、24 section `LEFT=0`；`cargo test -p qexed_play_world --lib` 10 passed、`--tests` 2 passed、`cargo test -p qexed_server --test play_break_place` 3 passed、`cargo check --workspace --all-targets`=0、`cargo test --workspace`=0、`qexed_bench all --strict` 8 项 `STRICT_OK`（`final_m18.log`）。
- M17 交付物与证据：Play 阶段 keepalive/ping（`ClientboundKeepAlivePacket(46)` 进服 5s 首次、每 15s；`ServerboundKeepAlivePacket(28)` 回包后按真实 RTT 回写 `ClientboundPlayerInfoUpdatePacket(72)`，1 字节固定位集 25）；Agent `autoWalk=<步数>` 经 `Minecraft.execute` + `LocalPlayer.setPos` 走真实移动包路径，等新中心区块解码后推进；验证 `cargo test -p qexed_play_world --lib` 8 passed、`cargo test -p qexed_server --test play_break_place` 3 passed（`real client walk agent: outcome=player_loaded events=787 enter=127 out=568 chunks=6 loaded=2 ... auto_walk_steps=2 auto_walk_done=true move_outs=27 keepalives=2 keepalive_acks=2 player_info_updates=4 crashes=0 uncaught=0`，`agent_e2e_walk_keepalive_final.log`）、`cargo check --workspace --all-targets`=0、`cargo test --workspace`=0、`qexed_bench all --strict` 8 项 `STRICT_OK`。性能观察：默认原版单区块生成约 9–10s（debug/release 相近）。
- M16 交付物与证据：Agent 默认 `guiMode=none` 保留真实窗口，`Window.show()` 反射记录 SDL `handle`/尺寸发 `window_shown`（noop 时 `window_suppressed`），新增 `client_loaded` 与 `game_event type=`；`AgentReport` 增 `window_shown`/`window_suppressed`/`window_detail`/`attempts`，`diagnose_events()` 分阶段给出根因，启动卡死有界重试一次；5 个单元测试 + `cargo test -p qexed_server --test play_break_place` 2 passed（`outcome=player_loaded ... window=1 window_suppressed=0 window_detail="...handle=2149654695696 size=854x480 fb=854x480"`，`agent_e2e_window_probe_final.log`）；全量 `cargo check --workspace --all-targets`=0、`cargo test --workspace`=0（99 套件、0 failed，`workspace_test_m16_final.log`）、`qexed_bench all --strict` 8 项 `STRICT_OK`（`bench_m16_final.log`）。
- M15 交付物与证据：
  - 根因：26.4.1 `ClientboundGameEventPacket$Type.LEVEL_CHUNKS_LOAD_START` ID = **13**（原版 `PlayerList` 发 `13, 0.0F`），客户端 `handleGameEvent` 仅在收到它时调用 `LevelLoadTracker.loadingPacketsReceived()` 从 `WaitingForServer` 转入 `WaitingForPlayerChunk`；`WaitingForServer` 无 `tick()`，否则永远停在「加载地形中」直到 30s 超时断开。服务端原先错发 `game_event_payload(3, 1.0)`（`CHANGE_GAME_MODE`）。
  - 修复：`qexed_play_world::world::spawn_frames()` 改为 `game_event_payload(13, 0.0)`；Agent 追踪 `LevelLoadTracker.loadingPacketsReceived` 与 `ClientPacketListener.notifyPlayerLoaded`，`AgentReport.player_loaded` 以出站 `ServerboundPlayerLoadedPacket` 为准，新增 `guiMode=none`；`play_break_place.rs` 断言 `player_loaded > 0`。
  - 证据：`cargo test -p qexed_server --test play_break_place` 2 passed（`outcome=player_loaded events=227 enter=105 out=45 chunks=2 loaded=2 gui_blocks=2 errors=49 crashes=0 uncaught=0`，`agent_e2e_terrain_fixed.log`）；`cargo check --workspace --all-targets`=0；`cargo test --workspace`=0（99 套件、0 failed，含真实 Agent E2E，`workspace_test_m15_final.log`）；`qexed_bench all --strict` 8 项 `STRICT_OK`（`bench_m15_final.log`）。
- M14 交付物：
  - `crates/protocol/qexed_protocol_test/client_agent/src/main/java/qexed/agent/ClientAgent.java`：ASM 9.9 `ClassFileTransformer`（`COMPUTE_FRAMES`），`guiMode=window` 拦截 `Window.show` 与 `Gui.addInitialScreens`（`guiMode=screen` 可改拦截 `Minecraft.setScreen`/`Screen.render`/`GameRenderer.render`），监听全部 `Client*PacketListener.handle*` 与 `Connection.send`，捕获 `CrashReport.forThrowable`、包处理异常与未捕获异常，JSONL 落盘。
  - `crates/protocol/qexed_protocol_test/src/client_agent.rs`：`build_client_agent` 自动编译并把 ASM 打进 agent jar，`run_real_client_agent` 从 `runtime-libs/26.4.1/*.jar` + `.minecraft/assets` 以 `-javaagent` + `--quickPlayMultiplayer` 启动真实 `Main` 并汇总 `AgentReport`（过滤原版 `RunningOnDifferentThreadException`）。
  - `play_break_place.rs::vanilla_26_4_1_real_main_with_agent_enters_play` 端到端回归（需 `QEXED_REAL_CLIENT_MC_DIR`）。
- M14 验证证据：真实 `Main` + Agent 直连 `127.0.0.1:25580` 819 事件 / 18 个 `ClientboundLevelChunkWithLightPacket`，主线程解码 9 个全成功，零 `No value with id 135`、零崩溃；`cargo test -p qexed_server --test play_break_place` 2 passed（`real client agent: outcome=chunks_decoded events=209 enter=105 out=30 chunks=2 gui_blocks=2 errors=49 crashes=0 uncaught=0`，`agent_e2e_test3.log`）；`cargo check --workspace --all-targets`=0；`cargo test --workspace`=0（99 测试套件全绿，`workspace_test_m14_final.log`）；`qexed_bench all --strict` 8 项 `STRICT_OK`（`bench_m14_final.log`）。
- M13（走遍地图动态流式加载/卸载 + 真实 26.4.1 PCL 客户端 `No value with id 135` 崩溃修复）已完成并验证，提交 `cd08d0c38` 已推送 `origin/r1`。
- M13 交付物：
  - `PlayWorld` 以玩家中心 `center` + `sent` + `view_radius` 差量下发新区块、发 `forget_level_chunk` 卸载离开视距区块，保留 `dirty` 玩家改动（`MAX_DIRTY_CHUNKS=512`）；`QEXED_PLAY_VIEW_RADIUS`（0..3，默认 3）优先于 `QEXED_PLAY_SPAWN_RADIUS`；后台工作线程持 `Weak` 异步生成视距区块，`poll_ready()` 批量下发，`pending_work()` 刷新 `last_activity`。
  - 真实客户端崩溃根因：`codec.rs` 的 `PalettedContainer` 线格式与官方 26.4.1 `Strategy$1`/`Strategy$3` 不符——`bits=0` 单值调色板多写长度前缀；biomes `distinct>3` 错用 Global 7 位且把调色板索引当全局 ID，导致客户端 `readBiomes` 位流错位并抛 `No value with id 135`。已按 `javap` 官方字节码修正。
  - `VerifyChunkSection.java` 用官方 `LevelChunkSection.read` 逐节解码 19 帧 × 24 section；`HeadlessVanillaClient` 在 `handleLevelChunkWithLight` 中逐节解码并新增 `play-walk-load` 跨区块移动模式。
- M13 验证证据：`VerifyPlayPacket` `VERIFIED_ALL:57`、`VerifyChunkSection` `VERIFIED_ALL_SECTIONS:19`；`cargo test -p qexed_play_world`=0；`cargo test -p qexed_server --test play_break_place`=0（79.87 s，含 section 级解码 + 跨区块流式加载卸载）；`cargo check --workspace --all-targets`=0；`cargo test --workspace`=0（127 套件，54 协议零回归，`workspace_test_m13_final.log`）；`cargo build -p qexed_server` / `--release`=0；`qexed_bench all --strict` 8 项 `STRICT_OK`（`bench_m13_final.log`）。release 服务已启动于 `127.0.0.1:25580`（25565/25567 被 IDE 端口转发/relay 占用），供真实 PCL 客户端连接。
- 未完成/后续（非本节目标）：PR #36 需维护者批准合并；场景 2（Bukkit API 转译层）、T1/T2 原生/WASM 加载器、实体/物品/红石/完整 Play tick 与持久化未实现。
- M12 交付物：
  - `crates/status/qexed_play_world`（新 workspace 成员）：`data/779/registry_779.gz` 由官方映射 `joined-26.4.1.jar` 离线导出（block_states 37840 / items 1686 / heightmap_types 6 / biomes 68）；`codec.rs` 779 线格式、`nbt_chunk.rs` 26.4.1 命名 NBT（DataVersion 5141）→ dense blocks/biomes/heightmaps 与高度图重算、`world.rs` `PlayWorld` 缓存与放置/破坏状态机、`hooks.rs` `PlayWorldHooks`（仅 779 生效）。
  - `PlayHooks::on_serverbound_reply`（默认空、同步签名）在 `play_loop` 两条分支入站帧后立即发送+flush；`qexed_plugin::HookRegistry` 转发；`qexed_server::ServerHooks` 叠加 `manager.hooks()` 与 `PlayWorldHooks`，不改 `handle_play` 基线。
  - `HeadlessVanillaClient` 新增 `play-break-place` 模式；`qexed_server/tests/play_break_place.rs` 真机原版 26.4.1 无头客户端端到端验证；`VerifyPlayPacket.java` 逐字节校验 12 类导出帧。
- M12 验证证据：`cargo check --workspace --all-targets`=0；`cargo test --workspace`=0（127 测试套件全绿，54 协议零回归，`C:\Users\12198\AppData\Local\Temp\opencode\workspace_test_m12_final.log`）；`cargo build -p qexed_server`=0；`qexed_bench all --strict` 8 项全 `STRICT_OK`（`bench_m12_final.log`）；真机 `break_state=minecraft:air`、`place_state=Block{minecraft:stone}`、`block_changed_ack` seq=101/102；注意 127.0.0.1:25565 可能被 IDE 端口转发占用，测试使用随机空闲端口。
- M11 交付物：
  - `crates/plugin/qexed_world_plugin`（新 workspace 成员，内嵌清单 `qexed.world.vanilla`）：`WorldConfig`（`DEFAULT_SEED=12345`/`minecraft:normal`/`minecraft:overworld`/官方 26.4.1 数据包，`QEXED_WORLD_*` 覆盖）、`VanillaChunkSource`（`OnceLock` 惰性初始化 + `Box::leak` 的 `&'static VanillaData` + `Mutex<World<'static>>` + `ChunkGenerationHook` + 命名 NBT `DataVersion=5141`）、`VanillaWorldPlugin`（`ctx.provide::<dyn ChunkSource>` + `core.install_chunk(..., EngineMode::Compatibility)`，`on_cleanup` 回滚）。
  - `qexed_kernel` `EngineSlot::set_fallback`；`qexed_sdk_core` `EngineHub` 归属回滚与 `CoreSdk` 区块引擎门面；`qexed_nbt::to_vec_canonical` 递归确定性序列化（修复嵌套 compound 的 HashMap 迭代顺序，使插件输出与 `qexed_world` 直接生成逐字节一致）。
  - `qexed_server` 注册内建 `VanillaWorldPlugin::new()` 并透传 `QEXED_WORLD_*`；启动 smoke `discovered=2 enabled=2 failed=0`。
- M11 验证证据：
  - `cargo test -p qexed_world_plugin` 3 passed（`tests/vanilla_world.rs`）；`cargo test -p qexed_nbt` 1 passed；`cargo check --workspace --all-targets` = 0；`cargo test --workspace` = 0（123 套件全绿，日志 `C:\Users\12198\AppData\Local\Temp\opencode\workspace_test_m11.log`）；`cargo build -p qexed_server` = 0。
  - `qexed_bench all --strict`（release）全 `STRICT_OK`：10k 僵尸 p99 0.3501 ms/tick；100k 活跃 + 1M 空闲熔炉 p99 0.8302 ms/tick；红石 12800 计划刻 p99 0.9755 ms/tick；10k 热事件 p99 0.0293 ms/tick；RawId 查表 3.26 ns；空 tick ~0.3 µs；日志 `C:\Users\12198\AppData\Local\Temp\opencode\bench_m11.log`。
- M10 交付物：
  - `crates/plugin/qexed_sdk_core`：`CoreSdk` 门面、`slot`（replace/wrap/add/disable + 冲突/超深诊断 + `FlatBehaviorTable` 拍平）、`abi`（v1 16B header + 96B/20B 记录）、`command`（FIFO `CommandBuffer`）、`registry`（能力校验 + 只追加 RawId）、`furnace`（活跃位图 + `FurnaceBatch`/`BlockEntityBatch`）、`engine`（`EngineHub` 引擎槽/中间件/切换/回退/差分）、`CoreError: Into<KernelError>`。
  - `crates/plugin/qexed_bench_plugins`：`ZombiePlugin`/`FurnacePlugin`/`RedstonePlugin`（内嵌 `manifests/*.toml`）+ `qexed_bench`（`all|zombies|furnaces|redstone|hot-events|registry|tick|empty-tick`，`--strict`/`--json`）。
  - `qexed_kernel`：`RedstoneMiddleware` 加 `filter_scheduled_ticks`/`filter_signal_changes` 默认方法；`BlockPos: Default`。
  - `qexed_plugin::PluginManager`：提供 `CoreSdk` 服务并暴露 `core()`；`shutdown` 调用 `core.clear_runtime()`。
- M10 验证证据：
  - `cargo check --workspace --all-targets` = 0；`cargo test --workspace` = 0（日志 `C:\Users\12198\AppData\Local\Temp\opencode\workspace_test_m10_final.log`）；`cargo build --release -p qexed_bench_plugins --bin qexed_bench` = 0。
  - `qexed_kernel` 17 passed、`qexed_sdk_core` 单测 11 passed + 集成 2 passed、`qexed_bench_plugins` 集成 3 passed、`qexed_plugin` `tests/manager.rs` 4 passed。
  - `qexed_bench all --strict`（release）全 `STRICT_OK`：10k 僵尸 p99 0.5963 ms/tick；100k 活跃 + 1M 空闲熔炉 p99 1.0472 ms/tick；红石 12800 计划刻 p99 1.2640 ms/tick；10k 热事件 p99 0.0484 ms/tick；RawId 查表 3.26 ns；空 tick ~0.3 µs；日志 `C:\Users\12198\AppData\Local\Temp\opencode\bench_m10_release.log`。
  - 54 协议全量测试无回退（全量 workspace 第一次运行时 `compression_disabled_all_54_protocols` 出现一次 flaky 失败，单独重跑与第二次全量均通过）。
- 已知限制：仓库无 Play tick/ECS/世界模拟循环，Core SDK 通过独立数据切片 + `Scheduler` 验证；场景 2（Bukkit API 转译层）与 T1/T2 加载器未实现。
- 关键约束：始终简体中文回复；代码/命令/路径原文；无人值守禁交互等待；热路径不做动态字符串/哈希查表、不做逐实体 FFI。
- M21 交付物（可选世界生成插件：GPL 独立进程 + MIT 通用进程插件加载器）：
  - GPL 侧 `E:\code\qexed-pumpkin-worldgen`（`https://github.com/qexed/qexed-pumpkin-worldgen`，GPL-3.0-only，fork 基线 `Pumpkin-MC/Pumpkin` `731287dd6026db5f6c08bdb7b02aa05897bc4307` / `0.3.0+26.4.1-26.70`）：保留 9 个上游 crate、`LICENSE`/`NOTICE.md`/`assets/NOTICE.md`/`README.md`，从官方 26.4.1 server jar 提取完整 `assets/datapack/data`（10,811 文件，含 conventional `c:` tags）；新增 `crates/qexed-pumpkin-worldgen` 调用 `get_world_gen` + `generate_single_chunk(..., Full)` + `ChunkData::to_bytes()` 输出 26.4.1 命名 NBT，stdin/stdout 长度前缀帧协议 v1（Ping=1 / GenerateChunk=2 / Shutdown=3，帧上限 64 MiB，status 0/1）。提交 `05fe291` 已推送 `origin/main`；后续新增 `plugin/plugin.toml`、`install.ps1` 与 README 更新待提交。
  - MIT 侧（qexed 本体，不含任何 Pumpkin 代码）：`qexed_kernel::PluginRuntime` 新增 `Process` 变体（`runtime = "process"`，清单要求非空 `entry`）；`qexed_plugin::process` 提供通用外部进程插件支持——`ProcessChunkSource`（帧协议客户端，Mutex 串行、异常后下次调用自动重启、`shutdown()` 2s 优雅退出）、`ProcessChunkPlugin`（`on_register` 先 Ping，成功后 `CoreSdk::switch_chunk(&id, source, EngineMode::Optimized)`；`on_cleanup` 调 `CoreSdk::remove_plugin(&id)` 回退原版并关闭子进程）、`ProcessLoader`（扫描 `plugins/*/plugin.toml` 中 `runtime = "process"`，`entry` 相对插件目录解析并自动补平台后缀，加载时按 `QEXED_WORLD_SEED`/`QEXED_WORLD_DIMENSION` 配置）。`PluginManager::new` 默认注册 `ProcessLoader`，`qexed_server` 无需任何修改。
  - 旧方案清理：删除 `crates/plugin/qexed_world_pumpkin_bridge` 以及 workspace / `qexed_server/Cargo.toml` / `qexed_server/src/main.rs` 中的依赖与条件注册；`qexed_server` 与 `e90e570c2` 一致，默认原版行为零变化。
  - 启用方式：在插件仓库运行 `.\install.ps1`（或手动复制 `plugin/plugin.toml` 与二进制到 `<QEXED_ROOT>/plugins/qexed-pumpkin-worldgen/`），直接启动 `qexed_server` 即自动发现启用；无需环境变量；删除插件目录或运行期禁用即回退原版。插件清单 id `qexed.world.pumpkin`，依赖 `qexed.world.vanilla`。
- M21 验证证据：
  - 插件仓库：`cargo test -p qexed-pumpkin-worldgen --lib` 5 passed（含真实 (0,0) overworld 区块 65,144 B）；`cargo check --workspace --all-targets`=0；`cargo build --release -p qexed-pumpkin-worldgen`=0（`target/release/qexed-pumpkin-worldgen.exe` 17,435,136 B）。
  - qexed：`cargo test -p qexed_kernel -p qexed_plugin -p qexed_world_plugin` 全通过（`process_plugin.rs` 3 passed；`vanilla_world.rs` 4 passed，含真实 release 二进制经 `plugins/` 目录被 `ProcessLoader` 发现、切换主引擎、禁用后回退原版并关闭子进程）；`cargo check --workspace --all-targets`=0；`cargo test --workspace`=0（131 套件 0 failed，日志 `%TEMP%\opencode\workspace_test_m21_process_final.log`）；进程插件模式下真实 26.4.1 无头客户端 `cargo test -p qexed_server --test play_break_place vanilla_26_4_1_client_play_break_place_and_chunk_streaming` 1 passed（18.94s，`leftover=0`）。
  - 启动 smoke（`install.ps1` 安装到临时 `plugins/` 后启动 `qexed_server`）：`discovered=3 enabled=3 failed=0`、`listening on 127.0.0.1:25695`、`leftover=0`。
- M21 限制：外部进程每次 GenerateChunk 全量推进 3×3 邻域 Full 阶段，单块开销高于 qexed 默认原版优化引擎；未实现结果缓存/批量流水线/跨进程持久化；子进程日志走 stderr；当前 `runtime = "process"` 仅提供区块源能力，其他能力仍需后续扩展协议。
- M21 提交与推送状态（2026-12-25）：qexed 本地提交 `07aaf998f`（通用 process 插件加载器、删除桥接）与 `b73485f7b`（文档证据），插件仓库本地提交 `5246ff7`（plugin/plugin.toml + install.ps1 + README）；两个仓库 `git push` 均因 SSH 连接被重置失败（`198.18.0.60:443` / `198.18.0.61:22`），待网络恢复后重试 `origin r1` 与 `origin main`。
- M22 交付物（对比 v4 补齐 Play 基础玩法，协议 779/26.4.1，2026-12-25）：
  - `crates/status/qexed_play_world/src/world.rs`：`PlayWorld` per-player `PlayerSession`（UUID 键），旧 API 为 nil UUID 包装；新 `*_for` API；后台队列 `(Uuid, coord)`；聊天回显/广播、命令分发、创造/生存挖掘、掉落、生存状态、死亡/重生、时间/经验、周期存盘；仅 `with_save_dir` 启用持久化。
  - `src/player.rs`（新增）：`GameMode`/`ItemStack`/`Inventory`（36 格）/`SurvivalState`/`PendingDig`/硬度与掉落表/玩家数据命名 NBT；`src/commands.rs`（新增）：斜杠命令解析。
  - `src/codec.rs`：779 新包编解码（system_chat/container_set_content 46 槽/container_set_slot/set_cursor_item/set_experience/set_time+world clock/respawn/player_combat_kill/set_health/player_abilities/game_event 等）与 `write_varlong`。
  - `src/nbt_chunk.rs`：`ChunkData::to_nbt`/`to_nbt_bytes`（26.4.1 命名 NBT，DataVersion=5141，sections+palette/data+Heightmaps）；`src/registry.rs` 新增 `biome_name`。
  - `crates/status/qexed_play/src/{lib.rs,hooks.rs}`、`crates/plugin/qexed_plugin/src/hooks.rs`、`crates/plugin/qexed_server/src/main.rs`：`on_play_exit_profile` 转发；`qexed_server` 存档目录 env 规则 `QEXED_PLAY_SAVE_DIR` → `QEXED_SAVE_DIR` → 显式 `QEXED_ROOT/world`。
  - `crates/world/qexed_world/src/region.rs`：修复 `.mca` 头/时间戳表索引错误，新增读写往返单测。
  - `crates/status/qexed_play_world/tests/m22_gameplay.rs`（新增）：聊天/命令/背包/创造槽位、生存计时挖掘/掉落/摔落/死亡重生、玩家数据与 `.mca` 持久化 + 真实原版区块 NBT 往返。
  - `crates/protocol/qexed_protocol_test/headless_client/src/main/java/qexed/headless/VerifyPlayPacket.java`：新增 6 个出站包官方 `STREAM_CODEC` 校验。
- M22 验证证据：
  - `cargo test -p qexed_play_world`：lib 20、`chunk_streaming` 2、`play_world` 2、`m22_gameplay` 3 全 passed；`cargo test -p qexed_world --lib region_roundtrip` 1 passed。
  - `cargo check --workspace --all-targets` 无 error；`cargo test --workspace` 132 `test result: ok`、0 failed（`%TEMP%\opencode\qexed_test_workspace.log`；`play_break_place` 3 passed；`process_plugin.rs` 通过）。
  - `VerifyPlayPacket`（JDK 25，官方 26.4.1 runtime-libs）解码 `QEXED_PLAY_WORLD_DUMP_DIR` 导出帧：`VERIFIED_ALL:41`；`set_time` 因官方 `STREAM_CODEC` 依赖 `world_clock` 注册表未能离线解码，以官方探针字节样本 `00000000000003e80100e8073e8000003f800000` 校准并由单测锁定。
  - `qexed_bench all --strict`（release）8 项 `STRICT_OK`（`%TEMP%\opencode\bench_m22_final.log`）。
- M22 关键决定/假设：默认创造模式保持即时破坏以确保现有回归零变化；`/gamemode survival` 才启用计时挖掘与生存；死亡消息使用字面量；仅放置消耗物品；`player_action` 丢弃不回 ACK；持久化默认关闭（仅显式目录），防止 `play_break_place`/`chunk_streaming` 污染工作目录。
- M22 已知限制：无合成/熔炉/红石/实体/多世界维度/WASM 插件；`ChunkData::to_nbt` 仅覆盖地面方块与生物群系调色板，不含方块实体与光照数组重算。

- 推送状态更新（2026-12-25）：qexed `6a44df22b` 已推送 `origin/r1`（覆盖此前 3 个本地提交）；插件仓库 `5246ff7` 已推送 `origin/main`。
## 当前状态（压缩前保存，2026-12-25）

- 任务：对比 v4（协议 775）补齐 qexed r1（协议 779/26.4.1）缺失功能 → M22 已完成、验证并推送。
- 提交：qexed HEAD `287112a68`（M22 代码 `6a44df22b` + 文档 `287112a68`）已推送 `origin/r1`（含此前 `07aaf998f`/`b73485f7b`/`3261678f8`）；插件仓库 `main` 已推送至 `5246ff7`；两工作树干净。
- 未完成工作：无（M22 的 T22.1–T22.6 全部 `[x]`；`.opencode/sync-issues.md` 与 `verification-checklist.md` 不存在）。
- 关键证据：`cargo test --workspace` 132 `test result: ok`、0 failed（`%TEMP%\opencode\qexed_test_workspace.log`；`play_break_place` 3 passed）；`cargo check --workspace --all-targets` 无 error；`m22_gameplay` 3 passed；`region_roundtrip` 1 passed；`VerifyPlayPacket` `VERIFIED_ALL:41`；`qexed_bench all --strict` 8 项 `STRICT_OK`（`%TEMP%\opencode\bench_m22_final.log`）。
- 下一步候选（未开始）：合成/物品组件、方块实体（箱子/熔炉）、多玩家同区块广播可见性；若要重跑全量：`\='E:\code\qexed-pumpkin-worldgen\target\release\qexed-pumpkin-worldgen.exe'; cargo test --workspace`。
- 关键约束：简体中文回复；无人值守禁 question；GPL 插件与 MIT 本体边界清晰、不改 qexed 本体加载插件；不 force push。

## M23（插件与内核层多世界，2026-12-25）

- 目标：在插件与内核层支持多世界/多维度，并允许插件定义「全区块操作同步」的自定义世界；保持 Play 层行为与 54 协议零回归。
- 内核 `qexed_kernel::world`（新增）：`WorldDescriptor`（dimension/preset/min_y/height/sea_level/custom/chunk_mode + `vanilla`/`custom`/`with_bounds`/`with_chunk_mode`/`is_synchronous`）、`WorldChunkMode::{Synchronous,Asynchronous}`、`WorldSource`（同步 `generate_chunk`/`generate_chunks`/`load_chunk`/`save_chunk`/`unload_chunk`）；`ChunkSource` 新增默认方法 `generate_chunk_in`/`generate_chunks_in`/`worlds`/`supports_dimension`（旧引擎零改动转发）。
- `CoreSdk`/`EngineHub`：`register_world`（校验空维度/重复/必须 Synchronous，否则 `CoreError::InvalidWorld`）、`unregister_world`、`registered_worlds`、`world_source`、`worlds`（自定义优先 + 当前引擎声明，引擎未声明时补充回退引擎声明）、`world`、`supports_dimension`、`generate_chunk_in`/`generate_chunks_in`（自定义源优先，否则区块引擎）、`load_chunk`/`save_chunk`/`unload_chunk`（仅自定义世界源，否则报错）；`remove_plugin`/`clear_runtime` 清理归属自定义世界。
- `VanillaChunkSource`：`VanillaState` 共享 `VanillaData` + `ParsedDensityFunctions` + `Mutex<HashMap<String, World<'static>>>`；按请求维度惰性创建/缓存 World（短名补 `minecraft:`）；`generate_chunk`/`generate_chunks` 保持配置默认维度；`worlds()` 三主维度（overworld -64/384/63、the_nether 0/256/32、the_end 0/256/0）。
- `ProcessChunkSource`：`generate_chunk_in` 按请求维度编码 `GenerateChunk`（协议 v1 不变），旧 `generate_chunk` 用 `QEXED_WORLD_DIMENSION`；`ProcessChunkSource::worlds()` 为空时 `CoreSdk::worlds()` 回退原版三维度声明。
- 验证证据：`cargo test -p qexed_kernel` 20 passed；`cargo test -p qexed_sdk_core` 11 单测 + `core_sdk` 4 passed；`cargo test -p qexed_world_plugin`（带 `QEXED_TEST_PROCESS_CHUNK_BIN`）5 passed（下界/末地与直接 World 逐字节一致；进程插件下界请求返回非空气下界区块）；`cargo check --workspace --all-targets` 无 error；`cargo test --workspace` 132 套件 0 failed（`%TEMP%\opencode\qexed_test_workspace_m23.log`）；`qexed_bench all --strict` 8 项 `STRICT_OK`（`%TEMP%\opencode\bench_m23.log`）。
- 提交/推送：代码 `e7b4eee97` + 文档 `8b9b5c4f9` 均已推送 `origin/r1`，工作树干净。
- 已知限制：Play 层仍单主世界（登录维度、`respawn`、set_time clock、`PlayWorld` 区块键无维度、`<save>/region`、玩家 NBT 无 Dimension）；下界生成仍有约 0.92% 方块差异；自定义世界仅插件/内核层可用，未接入 Play 会话与网络切维度。
- 下一步候选（未开始）：M25 Play 层多世界（PlayWorld 维度键/存档维度化/登录与 respawn 参数化/切维度命令）或下界表面特征对齐。当前无未完成 TODO、无阻塞。

## M24（创建临时世界与自定义世界生命周期，2026-12-25）

- 用户请求：「我们还有创建临时世界等请求」→ 在 M23 多世界契约上补齐创建/删除/重置世界。
- 内核 `qexed_kernel::world`：`WorldPersistence::{Persistent,Temporary}`；`WorldDescriptor.persistence` + `temporary()`/`with_persistence`/`is_temporary`；`WorldCreateRequest { descriptor, source: Option<Arc<dyn WorldSource>>, generator_dimension }`（`custom`/`temporary`/`generated_from`/`with_source`）；`qexed_kernel` 根 re-export。
- `EngineHub::create_world`：校验空维度/重复/必须 Synchronous、持久世界必须带源（`CoreError::InvalidWorld`）；临时世界自动带宿主内存 `Mutex<HashMap<(i32,i32),Vec<u8>>>`；`unregister_world`/`remove_plugin`/`clear_runtime` 清空。
- `CoreSdk`：`create_world`/`create_temporary_world`/`delete_world`/`reset_temporary_world`；`generate_*_in` 对无源临时世界委托区块引擎按 `generator_dimension` 生成；`load_chunk` 先内存后源；`save_chunk` 临时世界只写内存；`unload_chunk` 清内存并通知源；`supports_dimension` 覆盖临时世界。
- 验证：`cargo test -p qexed_kernel` 21 passed；`cargo test -p qexed_sdk_core` 11+5 passed；`cargo check --workspace --all-targets` 无 error；`cargo test --workspace` 132 套件 0 failed；`qexed_bench all --strict` 8 项 `STRICT_OK`。代码提交 `7c95c2001`，文档随后提交，均推送 `origin/r1`。
- 限制不变：临时/自定义世界仅插件/内核层可用，Play 层仍单主世界。

## M25（进行中：进程插件通用调用协议 + 插件调用性能门禁，2026-12-25）

- 用户确认「一切皆插件」方向，按建议顺序：先做进程插件通用调用协议（M25），再做插件调用基准/路由优化，最后把 Scheduler/行为槽/热事件接入实时 Play tick（M26+）。
- M25 设计：
  1. `qexed_sdk_core` 新增 `remote` 模块：`RemoteService` trait（`call(method,payload)->Result<Vec<u8>,String>`、`notify(event,payload)` 默认报不支持、`methods()` 默认空）；`CoreSdk` 增加 `register_remote_service(plugin,name,Arc<dyn RemoteService>)`（校验空名/重复）、`unregister_remote_service(name)`、`registered_remote_services()`、`remote_methods(name)`、`call_remote(name,method,payload)`、`notify_remote(name,event,payload)`；`remove_plugin`/`clear_runtime` 清理归属服务并按数量计入。
  2. `qexed_plugin::process` 帧版本仍为 1（向后兼容，旧插件对未知 op 返回 status=1）：新增 `OP_DESCRIBE=4`（响应负载 `u16 count + (u16 len + UTF-8 method)*`）、`OP_CALL=5`（请求 `u16 method_len + method + payload`；响应负载为原始字节）、`OP_NOTIFY=6`（请求 `u16 event_len + event + payload`；响应空）；新增编码/解码辅助与 `encode_process_response(seq,status,body)`；`ProcessChunkSource` 增加 `describe`/`call`/`notify` 并实现 `RemoteService`（`methods()` 缓存 describe 结果）；`ProcessChunkPlugin::on_register` 将该源注册为远程服务（名称 = 插件 id），cleanup 走 `remove_plugin`。
  3. 测试：`qexed_plugin` 新增 fixture 进程 bin（`tests/fixture_process_plugin.rs`，Cargo `[[bin]] name = "qexed-test-process-plugin" test=false`）实现 Ping/Generate/Shutdown/Describe/Call/Notify 与测试 `tests/process_call.rs`（直接 `ProcessChunkSource` 断言 echo/fail/notify stats；经 `PluginManager` 与 `CoreSdk::call_remote/notify_remote` 断言；cleanup 清理）；`qexed_sdk_core` 新增 `facade_remote_service_routing_and_cleanup` 测试。
  4. 性能：`qexed_bench` 新增 `plugin-call` 场景（cached `Arc<dyn ChunkSource>::generate_chunk_in`、每次 `ServiceRegistry::require`、`CoreSdk::generate_chunk_in` 路由的 ns/次），`--strict` 阈值保守（cached < 0.5µs、require < 2µs、sdk 路由 < 2µs）；顺带优化 `CoreSdk::generate_chunk_in(s)` 为单次读锁内取 world entry 与 current engine。
  5. 文档：设计文档 §29、todo M25、context/status；代码与文档分别提交并推送 `origin/r1`。
- 已知后续（M26 候选）：插件调用接入实时 Play tick（Scheduler/行为槽/热事件/红石引擎驱动真实世界）、进程插件事件推送（plugin→host 帧）、Play 层多世界。
- 完成结果（2026-12-25）：代码 `b1478dbc1` 已提交，文档同步后推 `origin/r1`；`qexed_sdk_core` 11+6 passed、`qexed_plugin` 全绿（含 `process_call` 4 passed：fixture 子进程 describe/call/notify + PluginManager/CoreSdk 路由）、`qexed_world_plugin` 5 passed（真实 v1 外部进程兼容）、`cargo check --workspace --all-targets` 无 error、`cargo test --workspace` 133 套件 0 failed、`qexed_bench all --strict` 11 项 STRICT_OK（plugin-call 3.1 / 40.8 / 52.7 ns/call）。限制：协议串行无超时/取消/并发流水线与 plugin→host 推送；远程服务仅冷路径。无未完成 TODO、无阻塞。

## M26（实时 tick 驱动 + 进程插件推送/超时，2026-12-25）

- 用户指令：「无人值守，继续。彻底完成」→ 在 M25 基础上接入真实服务端 20 TPS tick 驱动，并补齐进程插件主动推送与超时重启；随后继续 Play 层多世界（M27）。
- `qexed_kernel`：`TickEvent { tick }`（冷事件）、`KernelShared::run_live_tick()`（调度器全部阶段 → 释放锁 → 发布 TickEvent）、`scheduler_tick()`；`qexed_plugin::PluginManager::run_tick()/tick()`。
- `qexed_server`：`QEXED_TICK_INTERVAL_MS`（默认 50，<=0 关闭）tokio 固定间隔任务调用 `shared.run_live_tick()`；退出前 abort。`qexed.example` 订阅 `TickEvent` 并在 Status JSON 暴露 `qexed_example.server_ticks`。
- `qexed_plugin::process`：读线程 + 通道；主动推送帧 `STATUS_PUSH=255`（`encode_push_event`/`decode_push_event`），`set_event_handler` 在释放状态锁后分发、`ProcessPluginEvent` 经 `ProcessChunkPlugin` 注册的处理器发布到内核冷事件总线；请求超时默认 30s（`with_timeout` / `QEXED_PROCESS_TIMEOUT_MS`），超时/退出杀进程、清方法缓存并沿用自动重启重试一次语义。fixture 新增 `pid`/`hang`/`emit_push`。
- 验证：kernel 22 passed、`qexed_plugin` unit 3 + live_tick 1 + process_call 6、plugin_example 2、`qexed_server --test live_tick` 2（真实服务端 tick 推进与 =0 关闭）、world_plugin 5（真实 v1 外部进程）；`cargo check --workspace --all-targets` 无 error、workspace 135 套件 0 failed、bench 11 项 STRICT_OK。代码 `5367da564`。
- 代码提交 `5367da564`，文档随后提交并推送 `origin/r1`。未完成：Play 层多世界（M27）。

## M27（Play 层多世界，2026-12-25）

- `qexed_play_world` 新增 `dimension` 模块：`OVERWORLD`/`THE_NETHER`/`THE_END`、别名规范化、26.4.1 维度类型 ID（0/1/2）、原版目录布局（`region`、`DIM-1/region`、`DIM1/region`、`dimensions/<ns>/<path>/region`）。
- `PlayerSession.dimension`（默认 overworld）+ NBT `Dimension` 读写；`PlayWorld` 区块缓存/后台队列/就绪流按维度隔离，`chunk_in`/`get_block_in`/`set_block_in`/`spawn_y_in`/`persist_chunk_in`；原 API 委托主世界零回退。
- `respawn_payload_in`（维度类型 ID + 维度键）；`spawn_frames_for` 保存维度非主世界时附加 respawn；`switch_dimension_for` 切维度重发初始帧；`/dimension [overworld|nether|end]` 命令；方块更新按维度广播隔离，聊天全服；`/spawn`、死亡重生使用当前维度。
- 限制：客户端可见维度以三原版维度为准，自定义维度类型映射回退 0；时间仍为 overworld clock；无传送门/重力差异。
- 验证：`qexed_play_world` lib 22 + multiworld 2 + 既有 7 全绿；`cargo check --workspace --all-targets` 无 error；workspace 136 套件 0 failed；bench 11 项 STRICT_OK。代码提交 `799e0cfd3`。
## M28 设计假设与决策（2026-12-26）

- 用户请求：「让插件能修改服务端支持的主要 MC 版本，但只能改为 `qexed_protocol` 支持的版本；同时把当前针对 26.4.1 的 Play 逻辑改为第三方插件。」
- 解释（最保守合理）：
  - 「主要 MC 版本」= 服务端主版本/权威可玩版本（primary protocol），默认 779（26.4.1）；插件经 `CoreSdk` 修改，只能设为 `qexed_protocol` 支持的 54 个协议之一（协议号或版本名如 `1.21.4`/`26.4.1`/`v1_21_4`），非法值返回 `CoreError::UnsupportedProtocol`。
  - 默认行为零回退：未显式设置时 Status 仍按客户端协议回显版本；插件显式设置后 Status 的 `version.name/protocol` 报告主版本，且主版本变化影响 26.4.1 Play 插件是否生效。
  - 「当前针对 26.4.1 的 Play 逻辑」= `qexed_play_world` 原生可玩世界层（PlayWorld/PlayWorldHooks/40ms tick/区块流/方块/背包/生存/命令/多世界/持久化），此前由 `qexed_server::ServerHooks` 直接硬绑定；现改为独立 T0 插件 crate `qexed_play_plugin`（清单 `qexed.play.26_4_1`），经 `PluginManager` 加载、`HookRegistry` 聚合、可禁用清理，`qexed_server` 不再直接引用 `qexed_play_world`。`qexed_play` 最小 Play 交接/54 协议转译基准仍保留在核心，保证既有协议矩阵零回归。
- 限制：`qexed_translate` 以 779 为权威转译目标属于核心多版本转译实现，本里程碑不改；插件设置其他主版本主要用于声明与替换 Play 逻辑插件（26.4.1 插件自动停用），核心仍可对 54 协议提供最小 Play 交接；不改 `qexed-pumpkin-worldgen` 外部插件协议（v1 兼容）。

## M28 完成记录（2026-12-26）

- `qexed_protocol::version` 新增协议目录与 `ServerVersion`；`qexed_sdk_core` 接入主版本设置/校验/归属回滚并注册 `ServerVersion` 内核服务；`qexed_status` 支持显式主版本覆盖 Status（默认仍按客户端协议回显）。
- 新增 `crates/plugin/qexed_play_plugin`（`qexed.play.26_4_1`）承载 26.4.1（779）Play 世界逻辑，主版本非 779 时门控停用；`qexed_server` 不再直接依赖/硬绑定 `qexed_play_world`，未启用插件时退化为最小 Play 基线。
- 验证证据：workspace 139 套件 0 failed（带真实 v1 外部进程插件二进制）、bench 11 项 STRICT_OK；设计文档 §32 已同步。限制：`qexed_translate` 权威目标仍为 779，主版本设置当前作用于 Status 报告与 26.4.1 Play 插件启停。

## M29（已完成）：浅屿闲游 Paper 26.3 兼容底座（2026-12-26）

- 范围：目标 5 服 `lobby`、`dungeon`、`rpg1`、`contract`、`bossgame`；保留 `proxy`（Velocity + Geyser 19132）、`sv1`/`sv2`（Paper 生存服）；Paper 版本 26.3（protocol 777）。
- 已核实：`joined-26.3.jar` 在 `crates/protocol/qexed_protocol_test/headless_client/build/runtime-libs/26.3/`，可直接用 `run_headless_client_for_version("26.3", ...)` 做真实原版 26.3 无头客户端验证；各目标服 `server.properties` 端口/RCON/level-name 已记录；Velocity modern forwarding + `bungee-plugin-message-channel=true`。
- 设计方向：
  1. 不重写 777 业务层，复用 `qexed_translate` 的 777 ↔ 779 投影；`PlayWorldHooks` 门控从 `protocol == 779` 放宽到转译家族 `764..=779`（具体以测试确认），保持 779 零回退。
  2. `qexed_server` 增加 Paper 风格 `server.properties`（最保守键集；环境变量优先），并输出 `stack_ctl.py` 可识别的 `Done (Xs)!`。
  3. RCON 采用 Source RCON 协议（TCP，password 鉴权），内置 `list`/`version`/`plugins`/`tps`，并为插件提供命令分发注册点。
  4. Velocity modern forwarding：在 Login 阶段发起/处理 `LoginPluginRequest`/`LoginPluginResponse` 的 `velocity:player_info`，HMAC-SHA256 校验 `forwarding.secret`，提取 UUID/地址/properties；本地直连保持现状。
  5. Play 插件消息：支持 `bungeecord:main` 的 `Connect`（`/server`）及必要代理通道；先保证 777 转译链可用。
- 验收：真实 26.3 无头客户端可进入 Play 世界并完成基础交互；RCON 冒烟命令有稳定输出；现有 workspace/bench 零回归；Paper 切换脚本保留可回滚路径（尚未改 `E:\浅屿闲游`，待底座验证通过后再动）。


## 会话检查点（2026-12-26，M28 收尾）

- 目标：M28「插件可修改服务端主 MC 版本（仅限 `qexed_protocol` 支持版本）+ 26.4.1 Play 逻辑迁为第三方 T0 插件」已全部完成并推送 `origin/r1`（PR #37 自动包含）。
- 代码提交：`2d13b42bd`（feat）、`77bbc47be`（docs）；工作树干净，`r1` 与 `origin/r1` 同步，未 force push。
- 未完成/阻塞：无。下一步：等待 PR #37 合并或用户新指令；仍保持「代码提交 + 文档提交」路径与免费模型优先策略。
- 关键证据：`cargo check --workspace --all-targets` 无 error；`cargo test --workspace`（`QEXED_TEST_PROCESS_CHUNK_BIN=E:\code\qexed-pumpkin-worldgen\target\release\qexed-pumpkin-worldgen.exe`）139 套件 0 failed（`C:\Users\12198\AppData\Local\Temp\opencode\m28_workspace_tests.log`）；`cargo run --quiet --release -p qexed_bench_plugins --bin qexed_bench -- all --strict` 11 项 `STRICT_OK`（`...\m28_bench.log`）。设计文档见 `.opencode/docs/plugin-system-design.md` §32。

## M29 进展与假设（2026-12-26）

- T29.1 完成：`PlayWorldHooks`/`PrimaryProtocolGate` 转为 `supports_native_world(764..=779)` 门控；真实 26.3 无头客户端 `PlayReady`（收到 `handleLevelChunkWithLight` 后完成）E2E 通过。
- T29.2 完成：新增 `qexed_properties`（Java `.properties` 解析）与 `qexed_rcon`（Source RCON）；`qexed_server` 优先读 `QEXED_*` 环境变量，其次 `QEXED_ROOT/server.properties` 的 `server-ip`/`server-port`/`motd`/`online-mode`/`network-compression-threshold`/`max-players`/`enable-rcon`/`rcon.port`/`rcon.password`/`level-name`；就绪输出 `Done (Xs)! For help, type "help"`；`qexed_play_world` 默认存档目录取 `level-name`。
- RCON 兼容决策：认证成功只回单个 `type=2` 空包（不回标准空 `type=0`），因为 `mc_rcon.py` 认证后只读一包；失败回 `id=-1` 并断开；单条命令单个 `type=0` 响应，超长按字符边界截断至 4000 字节。内置命令 `list`/`version`/`plugins`/`tps`，其余经 `CoreSdk::register_server_command` 插件命令钩子分发。
- 未映射的 Paper 配置：`view-distance`/`simulation-distance`/`level-type`/`gamemode`（受 PlayWorld 能力与超平坦生成缺失限制）；`enable-rcon=true` 但 `rcon.password` 为空时只警告不启动；映射未改动 `E:\浅屿闲游` 部署。
- T29.3 完成（2026-12-26）：
  - Velocity forwarding：`qexed_status::VelocityForwarding`/`ServerSettings.velocity_forwarding`（默认 `None`）；`qexed_login::velocity` 只接受 forwarding version 1 与同形 version 4，HMAC-SHA256 32B 签名前缀常量时间验签，属性上限 16，拒绝尾随字节/空 secret/空用户名/负属性数；启用后跳过本地认证与加密，hello 后立即发送 `custom_query`（`message_id=0`、`velocity:player_info`、data `[1]`），三登录流程一致；统一断开文案 `"This server requires you to connect with Velocity."`；<393 直接失败。`qexed_server` 解析 `<root>/config/paper-global.yml` `proxies.velocity.*`，`QEXED_VELOCITY_*` 优先，`enabled=true` 仅接受 `modern` 且 secret 非空，不输出 secret。
  - Play 插件消息与 `/server`：779 `custom_payload`（channel `bungeecord:main`，payload 为 Java Modified UTF-8 `writeUTF("Connect")+writeUTF(server)`）；`/server` 无参提示用法、非法名（空/空白/控制字符/>128B）拒绝、合法先提示再推送 custom_payload 不断开；`ProtocolStepLegacy` 对 777 仅重映射包 ID（25→24）透传；`ProtocolStep340` 与 `ProtocolStepLegacyPlay` 将 `bungeecord:main`→`BungeeCord`、`minecraft:brand`→`MC|Brand`，1.7.x 数据补 u16 大端长度前缀，其余含 `:` 通道在 ≤1.12.2 丢弃；`LEGACY_PLAY_CLIENTBOUND_PROJECTORS` 3 帧，drop 142。
  - 验证：`qexed_login` 23 passed（含 velocity_forwarding 4）、`qexed_play_world` 36 passed（lib 27 + m22_gameplay 3 等）、`qexed_translate` 77 passed（含 protocol_legacy_play 11 / protocol_legacy 10 / protocol_340 8）、`qexed_server` bin 11 + `paper_config_rcon` 2 + `play_26_3` 1 + `velocity_forwarding` 1 + `play_break_place` 3、`qexed_properties` 5 + `qexed_rcon` 3+3；workspace 148 套件 0 failed；bench 11 项 STRICT_OK。
  - 假设与限制：真实 Velocity 代理联调、真实 Paper 客户端双屏与 `E:\浅屿闲游` 切换尚未执行（M30）；`custom_query` 时机与 `message_id=0` 为 Paper/Velocity 语义推断；RCON `plugins` 为启动快照、`tps` 为估算封顶 20.0；`paper-global.yml` 使用简单缩进映射解析（覆盖现状配置）。

## 会话检查点（2026-12-26，M29 收尾）

- 目标：M29「浅屿闲游 Paper 26.3 兼容底座」已全部完成（T29.1/T29.2/T29.3），设计文档 §33 与 todo/context/status 同步；代码提交与文档提交分别推送 origin/r1（不 force push），PR #37 自动包含。
- 未修改 E:\浅屿闲游 部署；下一步候选 M30：以回滚副本方式在临时端口/隔离目录验证真实 Velocity modern forwarding 与 26.3 客户端进入 qexed 子服，再切换 5 个目标子服（lobby/dungeon/rpg1/contract/bossgame）并回归测试。
- 关键证据：cargo check --workspace --all-targets EXIT=0；cargo test --workspace（带 QEXED_TEST_PROCESS_CHUNK_BIN）148 套件 0 failed（%TEMP%\opencode\m29_workspace_tests.log）；qexed_bench all --strict 11 项 STRICT_OK（%TEMP%\opencode\m29_bench.log）；真实官方映射 26.3 无头客户端 E2E play_26_3 与真实服务端 Velocity 登录 E2E elocity_forwarding 均 passed。

## M30 检查点（2026-12-26，进行中：764..777 协议投影 + 浅屿闲游切换）

- 目标：补齐 764..777 协议投影以对齐 qexed 26.4.1 Play 输出；将 `E:\浅屿闲游` 的 `lobby`/`dungeon`/`rpg1`/`contract`/`bossgame` 替换为 qexed（保留 proxy/Geyser/sv1/sv2），补齐所需插件。
- T30.1 已完成并推送（代码提交 `9b1327500`）：真实 Velocity 3.5 代理 E2E `crates/plugin/qexed_server/tests/velocity_proxy.rs` 1 passed；`project_light_data_masks` 对 ≤776 投影 4 个 light mask 为 long[]；`cargo test -p qexed_translate --test protocol_legacy` 13 passed。
- T30.2 进行中：dense 映射缓存 + 完整 `level_chunk_with_light` 重写 + `block_update`/item/clock/set_time/respawn/default_spawn_position/player_info_update/system_chat/player_combat_kill 投影。
- 已确认线格式（javap + 779 `codec.rs`）：见对话记录 Decisions 段；764..769 heightmaps 匿名 NBT；≤774 无 fluidCount；≤776 mask long[]；764 system_chat JSON；765+ system_chat Component NBT；764/765 login 平铺；set_time 775+ clockUpdates。
- 注意：`.opencode/todo.md` 已补 M30 条目（T30.1/T30.2/T30.3 完成，T30.4 待做）。

## M30 T30.2/T30.3 检查点（2026-12-26）

- 权威输入恒为 779 Play 帧；`qexed_translate` 本地实现 779 线格式解析/重编码，热路径只查 `OnceLock` 稠密 `Vec<i32>` 下标（无动态字符串/哈希查表、无逐实体跨 FFI）。
- 调色板策略：biomes 0→SINGLE、distinct 2..8→bits=ceil_log2(distinct) LINEAR、>8→GLOBAL bits=6（764..768）/7（769..777）；blocks 1→SINGLE、2..16→bits=4 LINEAR、17..256→bits=ceil_log2(distinct) HASHMAP、>256→GLOBAL bits=15（764..776）/16（777）。
- 确定性 fallback：blockstate→air(0)、biome→目标 plains、item→0、blockentity→-1 丢弃；每连接覆盖层优先于静态缓存。
- 流体判定基于权威源 779 方块状态 ID（`is_fluid_key`），禁止用目标 ID 下标索引源表；此 bug 已由全 14 协议 chunk 字节级回归捕获并修复。
- NBT 匿名网络组件 TAG_String 长度为 u16 BE；764 `player_combat_kill` playerId 为 VarInt（非固定 4B）。
- 验证：`cargo test -p qexed_translate`（18+11+lib）、`cargo check --workspace --all-targets`=0、`cargo test --workspace` 149 套件 0 failed、`qexed_bench all --strict` 11 项 STRICT_OK。
- 下一步按真实链路验证（Bedrock→Geyser→Velocity→775→qexed）；S30.4.2 缺 Bukkit/Paper JVM 桥，阻断 144 个 Paper 插件迁移（见 `.opencode/sync-issues.md`）。

## M30 T30.4 检查点（2026-12-26）

- 回滚副本 `E:\浅屿闲游\.qexed-rollback-20261226-222903` 完整保留原 Paper 配置/世界/插件；`stack_ctl.py --engine qexed` 使用独立 PID 文件，不触碰 `sv1`/`sv2`/`proxy` 的 Paper 进程管理。
- `qexed_server` 读取 `<QEXED_ROOT>/server.properties` 与 `config/paper-global.yml`；`PluginManager::new` 默认注册 `ProcessLoader`，故放入 `plugins/qexed-pumpkin-worldgen/{plugin.toml,qexed-pumpkin-worldgen.exe}` 即可启用。
- 实测 5 服全部就绪、RCON 与 Velocity/Geyser 就绪、26.1（775）客户端经 Velocity → qexed lobby 成功进入 Play；未出现转译错误。
- 关键限制：qexed 运行时目前无 JVM/Bukkit 桥，Paper 的 `org.bukkit.*` / `plugin.yml` jar 无法加载；5 服 RPG 玩法尚不可用，生产开放前须完成移植/桥接或按报告回滚。

## M30 T30.5 检查点（2026-12-27）

- `qexed_log` 已恢复至 `crates/log/qexed_log`；入口 `qexed_server`/`qexed_door` 调 `qexed_log::init().await?`，运行日志走 `log::*`，CLI 结构化 stdout 走 `qexed_log::stdout_line`/`stdout_write`，`build.rs` Cargo 指令走 `writeln!(stdout().lock())`。
- 项目禁令：禁止 `println!` / `print!`，由 `crates/log/qexed_log/tests/no_print_macros.rs` 随 workspace 测试强制检查；新增代码不得引入（含 tests/examples/build.rs）。
- 验证：152 套件 0 failed、bench 11 STRICT_OK、release 二进制控制台与 `log/qexed.log` 文件输出正常；浅屿闲游 5 服运行中的旧 release exe 未替换，重启后生效。

## 上下文压缩检查点（ses_d5ddd44d6ffdqs7EFAbRyutnXC）

- 目标：M30 交付 764..777 协议投影 + 浅屿闲游 5 服（lobby/dungeon/rpg1/contract/bossgame）Paper→qexed；保留 54 协议/原版默认行为、可回滚副本、仅 `stack_ctl.py` 启停、代码/文档提交分离、不 force push。
- 已完成：T30.1/T30.2/T30.3 全绿并推送（代码 `88ac708c4`、文档 `55a453c9c`）；T30.4 S30.4.1 完成（备份 `.qexed-rollback-20261226-222903`、`stack_ctl.py --engine qexed`、重建 `qexed_server.exe`、5 服启用 `qexed.world.pumpkin`、26.1 775 客户端经 Velocity→qexed lobby Play E2E）；文档 `93b0cf443` 已推送。
- 未完成：S30.4.2（144 Paper jar / 57 插件名迁移 0 个），SI-1 受阻于 qexed 无 Bukkit/Paper JVM 桥；SI-2 网易基岩客户端直连未实机验证。M30 仍 `in_progress`，`.opencode/sync-issues.md` 未清空。
- 关键证据：`E:\浅屿闲游\test_reports\2026-11-27\qexed_migration_report.md`；5 服 `Done (0.6s)!` + `discovered=4 enabled=4 failed=0`；RCON `list` 见 `QexedProbe26`；workspace 149 套件 0 failed、bench 11 STRICT_OK。
- 现场状态：5 服 qexed + proxy(Velocity/Geyser) 正由 `stack_ctl.py --engine qexed` 运行；回滚见报告第 1 节。下一步待用户决策：实现 T3 JVM 桥 / Rust 分批重写 / 回滚 Paper。
## 2026-12-27 并行开发约定
- Commander 不再亲自编写代码；实现任务交由 Worker/其他子 Agent，Commander 负责规划、审阅、验证、提交与文档。
- 并行任务：T31.1.3（Worker）与 M32 gtasa-windows-matching 引擎参考分析（general，报告 .opencode/docs/gtasa-windows-matching-analysis.md；GPL-3.0 只借鉴思路不复制代码）。
- 工作树含未提交的 T31.1.3 部分改动（qexed_plugin_api/bridge.rs、v4-compat bridge/state、qexed_play_world codec/menus/registry/Cargo、qexed_world_plugin 自定义维度），以 Worker 续作结果为准，勿回滚。

## 上下文检查点（2026-12-27，压缩前保存）
- 当前目标：T31.1.3 宿主能力实现（v4 小游戏可玩）；M32 并行参考 gtasa-windows-matching 优化区块/实体引擎。Commander 不写代码，仅规划/审阅/验证/提交/文档。
- 运行中子 Agent：
  - T31.1.3 实现：Free-WB-Hy ses_d4c3d00abffeH4lj0mQ4HS0NdO（前一个 Worker ses_d4c3dcebdffeoe2jnjPnGf5BEs 因 OpenCode Free 免费额度耗尽报错；按策略已切 Free-WB-Hy）。任务：续作工作树未提交改动，完成 world.rs 菜单/自定义维度/NPC+实体交互与同步/BlockStep/UseItemOn/批量方块编辑/BossBar/跨服动作 + 测试 + 写 E:\浅屿闲游\server\lobby\config\qexed_menus.toml；不改 .opencode，不 commit。
  - M32 研究：general ses_d4c3dcebcffeZruZIHrm7ZKmyo。任务：clone https://github.com/Almamu/gtasa-windows-matching 到 E:\code\gtasa-windows-matching（main commit ea41f44e753c5fc22fce41bf5ec6ef0f038582de，GPL-3.0 仅参考思路），对照 r1 引擎输出 .opencode/docs/gtasa-windows-matching-analysis.md。
- 工作树未提交改动（Commander 先前完成，Worker 续作勿回滚）：qexed_plugin_api/src/bridge.rs 扩展事件/动作；v4-compat bridge.rs 重写（BridgeState/install 顺序/actions_from/NpcInteract/UseItemOn/BlockStep/实体字段修正）与 plugins/mod.rs 增加 bridge_state；qexed_play_world codec.rs 新载荷+探针单测（teleport 断言需按 C:\Users\12198\AppData\Local\Temp\opencode\Probe3.out/Probe6.out/Probe7.out 校准）、menus.rs 新增、registry.rs 接入 entity_types.tsv、Cargo.toml 加 serde/serde_json/toml_edit、lib.rs 加 menus 模块；qexed_world_plugin 自定义维度回退 overworld 生成器 + supports_dimension 放宽 + 测试更新。
- 当前阻断：world.rs 尚未适配新 ExternalAction/Event（cargo check 仅此处报错），由 Free-WB-Hy 完成。
- 已修正本机 WorkBuddy 供应商模型上限（~/.config/opencode/opencode.json，备份 .bak-20261227；deepseek global 1M/393216，domestic 1M/128000）。
- 基线 commit：origin/r1 9c64d6c09（代码 a5871053c + 文档 9c64d6c09）；PR 待后续用 Qexed Doc Bot 创建，附兼容性图片/视频。

## 上下文检查点 #2（2026-12-27 04:00，联调崩溃后）
- 目标/约定不变：T31.1.3 小游戏实机可玩；Commander 不写代码，实现/修复由子 Agent 完成；M32 已完成（报告 .opencode/docs/gtasa-windows-matching-analysis.md，clone E:\code\gtasa-windows-matching commit ea41f44e...）。
- T31.1.3 代码已由 Free-WB-Hy（ses_d4c3d00abffeH4lj0mQ4HS0NdO）完成并自测通过：qexed_play_world 45 tests、world_plugin 5、workspace check 0；v4-compat lib 14 passed + wasm_plugins 2 passed；未 commit。新增/修改主要包括 world.rs（菜单/维度/NPC/实体/Batch block edits/host_tests）、codec.rs（探针校准+SERVERBOUND_ATTACK=1）、nbt_chunk.rs set_blocks、menus.rs、external_bridge test hook、registry entity_types、qexed_world_plugin 自定义维度回退、v4-compat bridge tests、部署配置 E:\浅屿闲游\server\lobby\config\qexed_menus.toml（xiangqi_select/tictactoe_select）。
- 已做部署与启动：stack_ctl.py stop 后 cargo build --release -p qexed_server（28,953,088B）与 plugins/v4-compat --release（21,200,384B），deploy_v4_process.py 复制 v4_compat+29 wasm 到 5 服；stack_ctl.py start --engine qexed 后 lobby/rpg1/dungeon/contract/bossgame ready（lobby pid 98772，proxy 100748；sv1/sv2 也启动但无关）。当前 5 服仍在运行旧 pumpkin 插件 exe。
- 26.1 真实 GUI 客户端（launch_gui.py 26.1 30 QexedV4Probe 127.0.0.1:25566，pid 139060）进服收到 29 插件命令，随后客户端断开；lobby.qexed.log panic：world.rs:730:14 generate spawn chunk: "unsupported dimension qexed:chess_lobby"。根因：lobby 启用进程世界生成插件 plugins/qexed-pumpkin-worldgen/qexed-pumpkin-worldgen.exe（源码 E:\code\qexed-pumpkin-worldgen，DimensionKind::parse 仅认三原版维度），玩家 join 时 chess/xiangqi 等插件 pending Teleport 到自定义 lobby 维度触发 CoreSdk.generate_chunk_in 失败。另注：多游戏插件 join 时都会 push 各自 lobby Teleport/OpenMenu，可能造成多次切维度（后续需观察/处理）。
- 进行中：已给 Free-WB-Hy 同 session 发 follow-up：(1) 修改 E:\code\qexed-pumpkin-worldgen 让合法 ns:path 自定义维度回退 overworld 生成、保留三原版维度、补测试并构建 release exe（待其报告路径）；(2) qexed_r1 world.rs spawn chunk expect 改 log::warn 容错并重跑 cargo check/play_world tests。不部署/不重启服务器。
- 下一步：等子 Agent 报告后，stack_ctl.py stop --engine qexed，复制新 pumpkin exe 到 5 服 plugins/qexed-pumpkin-worldgen/，stack_ctl.py start --engine qexed，重开 26.1 GUI 客户端实测 /xiangqi 菜单（Shift+F 或 /xiangqi 命令）→ 点击“开始人机对弈”或 /xiangqi bot → 棋盘/棋子/NPC交互/人机对弈，再测 tictactoe；保存截图与 ffmpeg gdigrab 视频；最后全量 cargo test（QEXED_TEST_PROCESS_CHUNK_BIN）、bench、代码/文档分离提交并推送 origin/r1，PR 用 Qexed Doc Bot。
- 工具：stack_ctl.py 位于 E:\浅屿闲游\test_reports\2026-11-27\tools\；deploy_v4_process.py、launch_gui.py、mc_chat.ps1 在 %TEMP%\opencode；desk.py（focus/shot/click/key/text）在 tools；Probe*.out 在 %TEMP%\opencode。

## 新要求（2026-12-27）：示例插件仓库与 SDK MIT 许可
- 用户要求：插件做完后推到 https://github.com/qexed/qexed-example-demo-plugins ；SDK 等基础库采用 MIT 许可（不闭源，供他人用官方 SDK 写插件）；玩法教学类插件全部放入该仓库。
- 该仓库现状：main 已有 1 个提交（c9e3795 "Update licensing details in README.md"），根 LICENSE 为 MITNC 1.1（MIT + No Capture，含禁止 A***/Claude 研究使用条款），README 注明无独立许可的插件视为 MITNC。处理原则：保持根 MITNC 不动；为 qexed_plugin_sdk 与 vendored qexed_plugin_api 写独立 MIT LICENSE 并在 Cargo.toml 标注 license = "MIT"。
- 计划（已记入 todo T31.4）：待 T31.1.3 联调完成后，迁出 qexed_r1/plugins/v4（SDK + 29 插件）到示例仓库，standalone 仓库内 vendored qexed_plugin_api 并调整 SDK 依赖路径；更新 r1 的 4-compat 测试（支持 QEXED_V4_WASM_DIR / 缺 wasm 时跳过）与文档；推送示例仓库并提交 r1。

## 上下文检查点 #3（2026-12-27 04:08）
- 当前目标：T31.1.3 实机联调（小游戏 xiangqi/tictactoe）+ T31.4 示例插件仓库拆分/SDK MIT + 后续 PR。Commander 不写代码。
- 运行中子 Agent：Free-WB-Hy ses_d4c3d00abffeH4lj0mQ4HS0NdO（续作 follow-up：修 E:\code\qexed-pumpkin-worldgen 自定义维度回退 overworld 并构建 release exe；同时把 qexed_r1 world.rs spawn chunk .expect 改 log::warn 容错并重跑 check/tests；禁止部署/重启）。
- 已确认崩溃根因：lobby 当前启用 qexed-pumpkin-worldgen.exe 仅支持三原版维度；join 时 chess/xiangqi 等插件 pending Teleport 到自定义 lobby 维度触发 unsupported dimension，world.rs:730 expect panic，客户端 26.1 GUI 断开（launch_gui.py 26.1 30 QexedV4Probe 127.0.0.1:25566；日志 E:\浅屿闲游\test_reports\2026-11-27\run\lobby.qexed.log）。
- 部署现状：5 服运行中（lobby pid 98772 等，proxy 100748）；已用新 release（qexed_server 28,953,088B / qexed_v4_compat 21,200,384B）和 deploy_v4_process.py 部署；E:\浅屿闲游\server\lobby\config\qexed_menus.toml 已存在。待子 Agent 返回新 pumpkin exe 后：stack_ctl.py stop --engine qexed → 复制 exe 到 5 服 plugins/qexed-pumpkin-worldgen/ → stack_ctl.py start --engine qexed → 重测 GUI。
- T31.4 新要求已记 todo/context：plugins/v4（SDK+29 插件）迁到 qexed/qexed-example-demo-plugins（现有 main commit c9e3795，根 LICENSE=MITNC 1.1，README 禁止 A***/Claude 条款，保持不动）；SDK 与 vendored qexed_plugin_api 独立 MIT LICENSE + Cargo license="MIT"；r1 v4-compat 测试支持 QEXED_V4_WASM_DIR/缺 wasm 跳过；完成后推送两仓库。
- 未提交工作树：qexed_r1 含 T31.1.3 全部代码/测试/文档变更（world.rs、codec.rs、nbt_chunk.rs、menus.rs、registry.rs、external_bridge.rs、qexed_plugin_api/bridge.rs、v4-compat bridge.rs/plugins/mod.rs、qexed_world_plugin lib.rs/tests、Cargo.* 等；另有 .opencode/docs/gtasa-windows-matching-analysis.md）。
- M32 已完成：报告 .opencode/docs/gtasa-windows-matching-analysis.md（clone E:\code\gtasa-windows-matching commit ea41f44e...）；后续待 T31 完成后单独委派实现 P0 优化。

## 上下文检查点 #4（2026-12-27 05:03）
- T31.1.3 联调成功（26.1 GUI 客户端经 Velocity 后端协议 777）：新 pumpkin exe 修复自定义维度（5 服已替换）；qexed_translate 修复带数据组件 ItemStack 投影（组件 ID 映射/custom_data+item_name+lore 0/9/11、旧协议丢弃组件）；release qexed_server 重建部署。
- 实测证据：进服→多插件 join 传送（最终落在 PVP 大厅，NPC/实体渲染正常）→ /xiangqi 菜单打开（红/蓝 concrete/barrier 图标）→点击槽位 10 开始人机象棋→棋盘/32 棋子实体（村民等+红字名）/BossBar 渲染→/xiangqi move 1 7 1 6 + 黑棋 AI 回走吃马→BossBar 31/32 更新→右键己方棋子实体选中“红仕”→/xiangqi leave 回中国象棋大厅（NPC“中国象棋入口”金色粗体+Parchment floor）→右键 NPC 重开菜单→/tictactoe 菜单→点击开始人机井字棋→3x3 白/红/蓝棋盘+BossBar→/tictactoe move 5 + AI 走 1→右键棋盘格落在 2 号格+AIS 落 8（UseItemOn/Board 交互验证）。截图与视频在 E:\浅屿闲游\test_reports\2026-11-27\shots\（mc_xiangqi_menu.png、mc_xiangqi_game_start.png、mc_xiangqi_game_move.png、mc_xiangqi_lobby.png、mc_tictactoe_menu.png、mc_tictactoe_game2.png、mc_xiangqi_demo.mp4 ~1.5MB）。
- 发现：tictactoe 场景因自定义维度回退 overworld 地形位于 y=-52 的地下深板岩洞中（偏暗但可玩）；后续可将自定义维度回退改为 void/flat 优化视觉（未做）。多游戏插件 join 时各自 push Teleport/OpenMenu，导致连续切多维度，最终落 PVP 大厅（暂可接受，后续可优化）；skyblock plugin Commands decode WARN 既有问题；Velocity server 名是 lobby 而插件配置 lobby_server=lobby_1（leave 的 ProxyConnect 被 Velocity 忽略，暂未改配置）。
- 后台运行中：cargo test --workspace（带 QEXED_TEST_PROCESS_CHUNK_BIN=E:\code\qexed-pumpkin-worldgen\target\release\qexed-pumpkin-worldgen.exe，后台 shell sh_2b420c4ad001RSj0gHo66Q4DNk，日志 %TEMP%\opencode\m31_workspace_test.log）；qexed_bench all --strict 已通过 11 项 STRICT_OK（%TEMP%\opencode\m31_bench.log）。
- 运行中子 Agent：Free-WB-Hy ses_d4c3d00abffeH4lj0mQ4HS0NdO 执行 T31.4：迁 plugins/v4（SDK+29 插件）到 E:\code\qexed-example-demo-plugins（保留根 MITNC，给 qexed_plugin_sdk 与 vendored qexed_plugin_api 加 MIT LICENSE+Cargo license=MIT）、新仓库 cargo check/build wasm 验证、commit+push；然后 r1 删除 plugins/v4、更新 v4-compat wasm_plugins 测试支持 QEXED_V4_WASM_DIR/缺失跳过、更新 readme 引用、跑 check/tests；不 commit r1。
- 下一步：等 workspace test 与 T31.4 子 Agent 结果；审阅后 Commander 提交 r1 代码+文档（分离）并推送 origin/r1；创建 PR（Qexed Doc Bot，附截图+视频）；可选优化：自定义维度 void/flat、多插件 join 传送冲突、lobby_server=lobby_1 配置、M32 P0 优化。

## 上下文检查点 #5（2026-12-27 05:04）
- 未变目标：T31 交付（r1 还原 v4 小游戏）+ T31.4 示例插件仓库（qexed/qexed-example-demo-plugins，SDK/API MIT）+ 提交推送/PR。Commander 不写代码。
- 待完成：1) 后台 shell sh_2b420c4ad001RSj0gHo66Q4DNk（cargo test --workspace，env QEXED_TEST_PROCESS_CHUNK_BIN=E:\code\qexed-pumpkin-worldgen\target\release\qexed-pumpkin-worldgen.exe，日志 %TEMP%\opencode\m31_workspace_test.log）；2) Free-WB-Hy ses_d4c3d00abffeH4lj0mQ4HS0NdO 正在做 T31.4（新仓库迁移/commit/push + qexed_r1 删 plugins/v4、更新 v4-compat 测试 QEXED_V4_WASM_DIR 跳过和 readme；不 commit r1）。
- 已通过：qexed_bench all --strict 11 项 STRICT_OK；qexed_play_world 45 tests、qexed_world_plugin 5、qexed_translate 全部、workspace check 0、v4-compat lib 14 + wasm_plugins 2（在删除 plugins/v4 前）；26.1 真实 GUI 联调验证 xiangqi 菜单/开局/棋盘棋子实体/BossBar/走子AI/右键棋子选中/离开回大厅/NPC交互，tictactoe 菜单/开局/棋盘/命令落子/右键棋盘落子；证据在 E:\浅屿闲游\test_reports\2026-11-27\shots\（mc_xiangqi_*.png、mc_tictactoe_*.png、mc_xiangqi_demo.mp4）。
- 已知遗留（可后续）：多游戏插件 join 并联 Teleport/OpenMenu 最终落 PVP 大厅；tictactoe 地下偏暗（自定义维度回退 overworld 地形而非 void）；skyblock Commands decode WARN；velocity server 名为 lobby 而插件 lobby_server=lobby_1（leave 的 ProxyConnect 被忽略）；5 服运行新 pumpkin exe + 新 release server/v4_compat；E:\浅屿闲游\server\lobby\config\qexed_menus.toml 已部署；本机 workbuddy opencode.json 模型上限已修正。
- 下一步：收到两个后台结果后审阅；提交 r1 代码提交+文档提交（含 M32 分析报告 docs），推送 origin/r1（不 force push）；用 Qexed Doc Bot 建 PR 附兼容性图片与视频；随后可按需修遗留项或启动 M32 P0 优化。

## 上下文检查点 #6（2026-12-27 05:39）
- 目标未变：T31 交付 + 提交推送 PR；Commander 不写代码。
- 已完成并核验：T31.4 新仓库 E:\code\qexed-example-demo-plugins 推送成功（main 0406b97；远端 SHA256 0406b97e3271fe3d73854e10bda261657997272294555ed3ea48946dfe6c820b；29 wasm；qexed_plugin_sdk/qexed_plugin_api 独立 MIT LICENSE + Cargo license=MIT；根 MITNC 保留）。qexed_r1 已 git rm -r plugins/v4、更新 wasm_plugins.rs（QEXED_V4_WASM_DIR/缺 wasm 跳过）、process_events.rs、readme.md/Cargo.toml 注释/v4-compat lib 注释；r1 未 commit。
- 当前后台任务：cargo test --workspace -j 4（shell sh_2b441d201001IsIANjbFOuiImO，日志 %TEMP%\opencode\m31_workspace_test3.log；env QEXED_TEST_PROCESS_CHUNK_BIN=E:\code\qexed-pumpkin-worldgen\target\release\qexed-pumpkin-worldgen.exe、QEXED_V4_WASM_DIR=E:\code\qexed-example-demo-plugins\target\wasm32-unknown-unknown\release）。此前两次失败：首次 rustc LLVM OOM 损坏 qexed_translate rlib（已清理遗留 cargo/rustc 进程并 git 恢复了被改行尾的 qexed_kernel/src/lib.rs），第二次 LNK2019 因损坏 rlib，已 cargo clean -p qexed_translate -p qexed_nbt -p qexed_protocol 后重跑。
- 已停止 5 服+proxy（stack_ctl.py stop --engine qexed），全量测试结束后需 stack_ctl.py start --engine qexed 恢复运行。
- 已通过验证：qexed_bench all --strict 11 STRICT_OK（%TEMP%\opencode\m31_bench.log）；qexed_play_world 45 tests；qexed_world_plugin 5；qexed_translate lib+protocol_legacy 21 等全绿；workspace check 0；v4-compat lib 14 + wasm_plugins 2（带 QEXED_V4_WASM_DIR）；新仓库 cargo check + release wasm 29；真实 26.1 GUI 联调证据在 E:\浅屿闲游\test_reports\2026-11-27\shots\（mc_xiangqi_menu.png、mc_xiangqi_game_start.png、mc_xiangqi_game_move.png、mc_xiangqi_lobby.png、mc_tictactoe_menu.png、mc_tictactoe_game2.png、mc_xiangqi_demo.mp4 1,546,667B）。
- 工作树清单（未提交）：.opencode/{context,status,todo}.md、Cargo.lock、Cargo.toml、crates/plugin/qexed_plugin_api/src/bridge.rs、qexed_server/tests/process_events.rs、qexed_world_plugin/src/lib.rs+tests、qexed_play_world/{Cargo.toml,src/{codec,external_bridge,lib,nbt_chunk,registry,world,menus.rs},tests/multiworld.rs}、qexed_translate/{steps/legacy_play.rs,tests/protocol_legacy.rs}、plugins/v4-compat/{src/bridge.rs,src/lib.rs,src/plugins/mod.rs,tests/wasm_plugins.rs}、删除 plugins/v4（66 文件）；未跟踪 .opencode/docs/gtasa-windows-matching-analysis.md、crates/status/qexed_play_world/src/menus.rs（已跟踪？检查 git status）。
- 下一步：等全量测试结果；审阅 diff；提交代码提交（T31.1.3+T31.4+M32 代码/测试/示例仓库文档引用）+ 文档提交（.opencode 状态 + M32 报告 + todo 勾选）；推送 origin/r1（不 force push）；重启 5 服；用 Qexed Doc Bot（App ID 6401059 / Client ID Iv23livUMdLeFqFEixg9，需找凭据）创建 PR 附兼容性图片与视频；可选遗留：多插件 join 并发传送、tictactoe 地下偏暗(改 void/flat)、velocity server 名 lobby vs lobby_1、skyblock Commands WARN。

## 上下文检查点 #7（2026-12-27 05:59，交付完成）
- 已提交并推送 origin/r1：代码 242166ad5（T31.1.3 宿主能力 + 翻译组件投影 + T31.4 删除 plugins/v4/测试文档引用）、文档 71900d9cb（.opencode 状态 + M32 分析报告 + readme）；随后本次 docs 更新（todo T31.3/PR #42、sync-issues SI-3）再提交文档提交。
- 新仓库：qexed/qexed-example-demo-plugins main 0406b97（29 wasm，SDK/API MIT，根 MITNC 保留）；qexed-pumpkin-worldgen main 09b9427（代码）与 8ab89cd（README），已推送；qexed_r1 已删 plugins/v4。
- 验证：cargo test --workspace -j 4 155 套件 0 failed；bench 11 STRICT_OK；5 服重启 ready；证据分支 Inotart/qexed m31-evidence 含 6 张截图 + mc_xiangqi_demo.mp4。
- PR #42 已创建 https://github.com/qexed/qexed/pull/42（正文含概述/验证/图片视频链接/已知限制）；作者 Inotart（Qexed Doc Bot App 私钥未在本机找到，记 SI-3）。
- 未完成/阻塞：T31.2 v4 服务端功能矩阵还原 pending；SI-1 Paper 插件 JVM 桥 blocked（S30.4.2 需用户决策）；SI-2 网易基岩直连 unverified；SI-3 Doc Bot PR 身份 blocked（需私钥）。
- 可选遗留：多插件 join 并发传送最终落 PVP 大厅；tictactoe 负 y 地下偏暗（改 void/flat）；velocity 服务器名 lobby vs 插件配置 lobby_1；skyblock Commands WARN；M32 P0 引擎优化待启动。

## 上下文检查点 #8（2026-12-27 13:47）
- 用户追问「是不是没解决区块问题」：承认自定义维度此前仅回退 Overworld 地形导致井字棋负 y 地下昏暗 + 出生区块(128,127)临时生成触发客户端加载区块超时；M32 P0 区块优化未实施。已委派修复：
- 运行中子 Agent：Free-WB-HyGlobal ses_d4bce984dffeQPKME7IqGZdU94：在 qexed_r1 新增 ChunkData::void，PlayWorld::chunk_in 对合法自定义维度无存档时直接生成纯空气 void 区块（不走引擎）；qexed_world_plugin 对自定义维度返回 void 区块 NBT 并更新 vanilla_world 测试；补测试 + cargo test -p qexed_play_world / qexed_world_plugin / workspace check + cargo build --release -p qexed_server；不改 .opencode、不启停/部署服务器；pumpkin 直接调用兜底可保持不动。
- 完成后的下一步：审阅子 Agent 结果，停 5 服用 stack_ctl.py stop --engine qexed，部署新 release server 到 target/release/qexed_server.exe 即可（stack_ctl 默认路径），重启 5 服，复测 26.1 客户端井字棋（地下不再昏暗、开局无 chunk 超时），更新 docs 提交推送 origin/r1（PR #42 会自动更新）。
- 当前基线：origin/r1 最新 d094c8794；PR #42 https://github.com/qexed/qexed/pull/42（Inotart 作者）；示例仓库 qexed/qexed-example-demo-plugins 0406b97；qexed-pumpkin-worldgen 09b9427+8ab89cd；5 服运行中（stack_ctl start 后 ready）；全量测试 155 套件 0 failed（m31_workspace_test3.log）；bench 11 STRICT_OK。

## 上下文检查点 #9（2026-12-27 14:34）
- 自定义维度 void 修复已完成并部署：subagent 修改 nbt_chunk.rs ChunkData::void、world.rs chunk_in 自定义维度不走引擎直接 void、qexed_world_plugin void NBT、更新测试；cargo test -p qexed_play_world（lib 38 + multiworld 3 等全过）、qexed_world_plugin 5、check 0；因服务器锁住主 exe，使用 CARGO_TARGET_DIR=C:\Users\12198\AppData\Local\Temp\opencode\qexed_r1_release_t31_4 构建 release，Commander 已停服用其 exe 替换 target/release/qexed_server.exe（28,971,008B）并重启 5 服 ready；清除了 lobby 测试生成的 world/dimensions/qexed 旧存档。
- 26.1 GUI 复测：井字棋棋盘明亮（void 生效），但仍有 30s Timed out while waiting for the client to load chunks。根因：ExternalAction::Teleport 先 switch_dimension_for 放到默认出生点(8.5,-63,8.5)/(0,0) chunk 并 enqueue，然后 teleport_for 到目标 (2049.5,-51,2046.5) 中心 (128,127)；客户端 loading 等最终位置区块导致超时。
- 运行中子 Agent：Free-WB-HyGlobal ses_d4bce984dffeQPKME7IqGZdU94 正在修复：新增 switch_dimension_at_for（直接设目标坐标/朝向→respawn + spawn_frames_with，不发 (0,0) 区块/forget），ExternalAction::Teleport 跨维度时改用之；加回归测试 + cargo test -p qexed_play_world + workspace check + 独立 target 目录 %TEMP%\opencode\qexed_r1_release_t31_5 构建 release；不启停/部署服务器。
- 完成后下一步：停 5 服用 stack_ctl.py stop --engine qexed，复制 %TEMP%\opencode\qexed_r1_release_t31_5\release\qexed_server.exe 到 E:\code\qexed_r1\target\release\qexed_server.exe，重启 stack_ctl.py start --engine qexed；清 lobby world/dimensions/qexed 如需；启动 26.1 GUI 复测 /tictactoe 点击开始应无 timeout 且立即显示棋盘，再回归 /xiangqi；更新文档、提交推送 origin/r1（PR #42 更新）。
- 当前 GUI 客户端可能仍运行（pid 59344），hwnd 0x13054e；重测前可停掉。5 服运行中（lobby pid 44320）。最新 commit origin/r1 d094c8794（尚未提交 void/teleport 修复）。

## 上下文检查点 #10（2026-12-27 14:45）
- 状态：void 自定义维度已部署；跨维度 Teleport 修复完成但尚未部署：新 exe 在 C:\Users\12198\AppData\Local\Temp\opencode\qexed_r1_release_t31_5\release\qexed_server.exe（28,975,104B，2026-12-27 14:44:13），cargo test -p qexed_play_world lib 39 + 其他全过；主 target/release exe 仍是 t31_4 版本（28,971,008B）。
- 用户新问题：小游戏里点方块正常，但能莫名破坏方块（插件 world_register_edit_region 被 WorldEditBridge 丢弃，宿主无保护；r1 默认 Creative 破坏立即生效）。已委派 Free-WB-HyGlobal ses_d4bce984dffeQPKME7IqGZdU94 正在实现：ExternalAction::RegisterEditRegion、v4-compat register_region 解析 4 布尔推 pending、PlayWorld.edit_regions 保存、自定义维度默认只读 + 区域 allow 标志、破坏/放置拒绝回滚 block_update+ACK、插件写入 allow_plugin_write 检查、补测试、独立 target %TEMP%\opencode\qexed_r1_release_t31_6 构建 release；不启停/部署/commit。
- 当前运行状态：5 服运行中（lobby pid 44320）使用 t31_4 void 版；GUI 客户端 pid 59344 可能还开着（hwnd 0x13054e）在 tictactoe 场景。
- 下一步（收到子 Agent 完成通知后）：审阅 diff；stack_ctl.py stop --engine qexed；复制 t31_6 release exe 到 E:\code\qexed_r1\target\release\qexed_server.exe；stack_ctl.py start --engine qexed；必要时清理 lobby world/dimensions/qexed（测试生成）；重启 26.1 GUI 实测：(a) /tictactoe 点击开始应无 30s chunk timeout 并立即显示棋盘；(b) 小游戏内左键长按/破坏方块被拒绝且不破坏棋盘/地板；(c) 右键棋盘格落子/点 NPC/中国象棋命令仍正常；(d) 原版 overworld 行为不回归。随后更新 .opencode 状态、提交推送 origin/r1（PR #42 自动更新）。
- 现状基线：PR #42 https://github.com/qexed/qexed/pull/42；origin/r1 d094c8794；示例仓库 0406b97；pumpkin repo 09b9427+8ab89cd；5 服 start ready。

## 上下文检查点 #11（2026-12-27 15:05）
- t31_6 release（跨维度 Teleport 直接落点 + 编辑区域保护）已部署到 5 服（target/release/qexed_server.exe 29,001,216B），stack_ctl start 后 lobby/rpg1/dungeon/contract/bossgame ready（lobby pid 54844；sv1/sv2 也 ready；proxy 117624）。
- 26.1 GUI 客户端（pid 30712，hwnd 0x727cc）已连接并运行；用户似乎手动在该客户端输入命令测试：/hub 把玩家传到当前 pvp_lobby 的 y=-53 导致黑屏（command_npc_demo dimension:String::new() 留在当前维度+固定 y=-53，非我们代码 bug，但已知）；/help 反复显示 Skyblock 帮助（用户报告问题）。
- /help 根因：skyblock 与 api_consumer_demo 插件 command_execute 不检查 payload.command；v4-compat dispatch_command 未匹配任何声明命令时仍广播给所有插件；宿主 world.rs 外部动作非空不回退内置 Help。
- 运行中子 Agent：Free-WB-HyGlobal ses_d4bce984dffeQPKME7IqGZdU94 修复 /help：改示例仓库 skyblock/api_consumer_demo 按 payload.command 过滤、commit+push 新 repo、构建 29 wasm；v4-compat bridge.rs dispatch_command 对 !matched 直接返回空；wasm_plugins 测试断言 help 无 Skyblock、xiangqi 无 Skyblock、skyblock 仍帮助；用独立 %TEMP%\opencode\qexed_v4_compat_release_t31_7 构建 qexed_v4_compat.exe（不启停/部署、不 commit r1）。
- 收到结果后：审阅；停 5 服 stack_ctl.py stop --engine qexed；复制新 qexed_v4_compat.exe 到 5 服 plugins/qexed.play.events/bin/qexed_v4_compat.exe，并把新 repo 构建的 29 wasm（至少 skyblock.wasm、api_consumer_demo.wasm）复制到各服 plugins/qexed.play.events/bin/wasm/；重启 stack；复测 GUI：/help 应为 qexed 内置帮助不含 Skyblock，/xiangqi 无 Skyblock 文本，小游戏内左键破坏被回滚保护、右键棋盘交互正常，tictactoe 开局无 30s chunk timeout（需重新观察；t31_6 初次 join 仍出现一次 30s timeout 于 15:00:54，可能多插件 join 连续 respawn 影响客户端 loading，待复测定位）。之后更新 .opencode 文档、提交推送 origin/r1（PR #42 更新）与示例仓库已由子 Agent push。
- 现状 git：origin/r1 d094c8794 + 本地未提交 T31.5/31.6（void、teleport、edit regions）改动；示例仓库已 push 到 0406b97（/help 修复后将新 commit）；qexed-pumpkin-worldgen 09b9427+8ab89cd。PR #42。

## 上下文检查点 #12（2026-12-27 15:23）
- T31.5 修复完成并部署：void 自定义维度、Teleport 直接落点、编辑区域保护、/help/Skyblock 路由修复；示例仓库新 commit ba86b86；新 release server t31_6 / v4_compat t31_7 与 29 wasm 已部署 5 服，栈运行中（lobby pid 82424）。26.1 GUI 实测 /help=内置帮助、/xiangqi 菜单与 void 棋盘正常。
- 未提交代码文件：qexed_plugin_api/src/bridge.rs、qexed_world_plugin/src/lib.rs+tests/vanilla_world.rs、qexed_play_world/src/{nbt_chunk,world}.rs + tests/multiworld.rs、v4-compat/src/{bridge,plugins/mod}.rs + tests/wasm_plugins.rs；下一步提交代码+文档并推送 origin/r1。
- 未完全验证：井字棋 t31_6 下 30s chunk timeout 是否彻底消除（新直接落点后需复测；最后一次 client 15:17 join 无 timeout，但未跑 /tictactoe）；小游戏左键破坏在实机未直接验证（单测覆盖，GUI 左键点到棋子实体）。可继续验证后收尾。

## 上下文检查点 #13（2026-12-27 15:24）
- 已修复并部署：/help 内置帮助恢复（v4-compat dispatch_command 未匹配早退 + plugin_commands 支持 Vec + skyblock 按 payload.command 过滤；示例仓库提交 ba86b86 已推送 main）；编辑区域保护（ExternalAction::RegisterEditRegion、自定义维度默认只读、玩家破坏/放置拒绝并回滚、插件写入 allow_plugin_write）；自定义维度 void 区块；跨维度 Teleport 直接目标坐标落点（switch_dimension_at_for）。
- r1 提交并推送 origin/r1：代码 355533514（M31 T31.5），文档 d9b620ed9；PR #42 https://github.com/qexed/qexed/pull/42 自动更新。
- 部署状态：5 服运行最新 exe：target/release/qexed_server.exe 29,001,216B（t31_6，含 void/teleport/edit-region）；5 服 plugins/qexed.play.events/bin/qexed_v4_compat.exe 21,219,328B（t31_7）+ 29 wasm（示例仓库最新构建）；stack_ctl start 全部 ready（lobby pid 82424，rpg1 55592，dungeon 91636，contract 100284，bossgame 34104，proxy 70640）。GUI 客户端 pid 65416/hwnd 0x7761358 仍在运行（用户似乎手动测试；Commander 已停止对它注入输入）。
- 验证：cargo check --workspace --all-targets 0；qexed_play_world 41 lib + 2 + 3 + 3 + 2 passed；qexed_world_plugin 5 passed；v4-compat lib 15 passed/5 ignored + wasm_plugins 3 passed。26.1 GUI 实测 /help 显示 qexed 内置帮助无 Skyblock；/xiangqi 菜单与 void 亮环境棋盘正常；无 Skyblock 文本。
- 遗留/未验证：GUI 中左键保护未直接以破坏方块验证（单测已覆盖；左键点在棋子上走了实体交互）；t31_6 跨维度 Teleport 直接落点后井字棋进场 30s chunk timeout 待复测（15:17 join 无 timeout；tictactoe bot 注入因客户端聊天状态干扰未完成）；command_npc_demo /hub 仍固定传送到当前维度 y=-53（void 中会落虚空，示例插件行为）；T31.2 v4 服务端功能矩阵 pending；SI-1 Paper JVM 桥 blocked；SI-3 PR 由 Inotart 创建（缺 Doc Bot 私钥）。

## 上下文检查点 #14（2026-12-27 15:47）
- PR #42 已于 05:54Z 合并（含 a587..d094，不含 T31.5）。合并 upstream/r1（含 dependabot #43 wasmtime 48.0.7）后本地 r1 merge commit 4ecfc9958；修复 wasmtime 48 API 编译（instance.rs .context → map_err anyhow+get_typed_func Result）提交；新 v4-compat release t31_8 22,137,856B（wasmtime 48，wasm lib 15/5 ignored + wasm_plugins 3 passed）待部署。
- 下一步：提交 docs、推送 origin/r1；创建新 PR（base r1 / head Inotart:r1，包含 T31.5 void/teleport/edit-region/help + wasmtime48 兼容）并合并；部署 t31_8 v4_compat 到 5 服并重启。

## PR #44 合并与最终部署（2026-12-27 15:48）
- PR #44（https://github.com/qexed/qexed/pull/44）已由 Inotart 合并（merge commit 441ee3445），包含 M31 T31.5 void 自定义维度 / 跨维度 Teleport / 编辑区域保护 / /help 命令路由修复与 wasmtime 48 兼容修复；本地 r1 已 fast-forward 对齐 upstream/r1（441ee3445）。
- 5 服已替换为 wasmtime 48 版 qexed_v4_compat.exe（t31_8，22,137,856B）并 stack_ctl start 全部 ready（lobby pid 103184，rpg1 33536，dungeon 65084，contract 46168，bossgame 83928，proxy 122280）；	arget/release/qexed_server.exe 为 t31_6 void/teleport/edit-region 版（29,001,216B）。
- 示例仓库 main：ba86b86（skyblock 命令过滤 + SDK/API MIT 等）；qexed-pumpkin-worldgen：09b9427 + 8ab89cd。
- 注意：本次 docs 更新提交仅推送 origin/r1（upstream 已由 PR merge 领先一 commit；无代码差异）。

## 上下文检查点 #15（2026-12-27 17:45）
- 实体修复完成并合并：PR #47（https://github.com/qexed/qexed/pull/47，merge commit 9653d8854），本地/upstream r1 对齐；PR #46（clippy disallowed-macros + VSCode/Zed 配置）已合并（1dd2c3ab5）。
- 5 服保持运行最新 release（29,008,896B，17:08）；实机 `/xiangqi` 实体正确；不要停/重启 5 服或操作用户游戏客户端——用户要求后续测试在 Docker 执行（镜像 `vsc-qexed_r1`，独立 target/cargo volume，`--cpus 4`）。
- 剩余：763 及以下旧协议实体包未投影（ProtocolStepLegacyPlay 白名单只 login/player_position/custom_payload）；M31 T31.2 v4 功能矩阵、S30.4.2 Paper 插件桥、SI-1/SI-3 阻塞仍待处理。

## 上下文检查点 #16（2026-12-27 18:00）
- 用户新要求：“我们把自己的rpg服的插件能力先实现吧”。方向：不追完整原版生存/MC 通用 API，优先实现浅屿闲游 rpg1 服自研插件（`E:\浅屿闲游\源码`：entity_level/entity_model/hudinfo/level_stats/nameplate/money/task/guild/QexedStory/QexedScene/QexedInstance/QexedSpawner/QexedVending/QexedElement/QexedDaoshi/QexedHolyGuard/QexedWraith/QexedSoulBanner/QexedRpgEncounter 等 Java 插件的功能）在 qexed 原生体系下的服务端插件能力（参考 `E:\code\qexed-v4-merge\crates\qexed\src` 的 v4 实现：entities/manager、play/gameplay、plugins、placeholders、scoreboard、permissions 等；r1 的 `v4-compat` 已定义/调度大部分 v4 PluginEvent/查询，但 `qexed_play_world` 只派发 12 类 ExternalEvent、ExternalAction 映射不全）。
- 关键事实：rpg1 原服有 46 个 Paper 插件（自研 Qexed* + LuckPerms/Dominion/floodgate 等）；`E:\浅屿闲游\源码` 有全部自研插件 Java 源码；`E:\code\qexed-v4-merge`（v6 worktree 的 v4 分支）有完整 v4 服务端功能（entities/manager 8k+ 行、play/gameplay 18k+ 行、world 49k+ 行、placeholders/plugins/scoreboard/permissions 等）；r1 目标逐步移植/实现 RPG 插件所需能力。
- 假设：不实现 Bukkit/Paper JVM 桥（SI-1），优先补齐 qexed 宿主/插件 API 能力与 v4 协议（ExternalEvent/Action + v4-compat 对接），后续按 rpg1 插件优先级用 qexed 原生插件实现；测试一律 Docker 或纯 cargo（禁止停/启 5 服、禁止操控用户游戏客户端窗口；用户当前可能在玩游戏）。
- 用户要求在 Docker 中测试：已建 volume `qexed_r1_docker_target` / `qexed_r1_docker_cargo`，镜像 `vsc-qexed_r1-...:latest`；不触碰 5 服。

## 上下文检查点 #17（2026-12-27 18:20）
- RPG 第一批（S33.2）实现完成并通过 Docker 验收（exit 0）；代码 10e813d73 + docs 提交创建 PR。
- 新指令：用户要求「T1 请完善」→ 已建 M34/T34.1：实现 `runtime="native"` 原生 cdylib 插件运行时（`qexed_native_abi` ABI v1 + `qexed_plugin::native` loader/NativePlugin + `qexed_native_example` cdylib 示例 + 集成测试 + 文档），保持默认行为与 5 服不受影响；所有编译/测试优先在 Docker（独立 target/cargo volume，`--cpus 4`），不触碰 5 服/用户游戏窗口。
- 设计要点：版本化 C ABI（`NATIVE_ABI_VERSION=1`；导出 abi_version/describe/create/register/enable/disable/unload/destroy，可选 tick/call/entity_tick_batch/generate_chunk；Host API log/config_read/config_write/call_service/register_command/register_tick），`NativeLoader` 默认注册（PluginManager::new 与 ProcessLoader 并列），校验 abi/id、不 dlclose（进程级缓存/泄漏策略）、能力（fs.read/write）与路径安全检查、可选 ChunkSource/RemoteService/tick 集成与 PluginBudget 记录。

## 上下文检查点 #18（2026-12-27 21:10）
- 用户定义长期总目标：“你是一个长期任务，最终结果应当是完善程度与 pumpkin、paper、folia 服务端媲美。”已在 todo 新增长期里程碑 M35（T35.1 路线图、T35.2 运行时分层、T35.3 原版玩法/引擎、T35.4 协议/性能、T35.5 质量/交付），与已有 M31（v4 功能还原）、M33（rpg1 插件能力）、M34（T1 Native）并轨推进。
- 当前后台：T1 Native 实现子 Agent（session ses_d486e7c09ffeoc4iW9v42FQ0mt）正在修改工作树（`crates/plugin/qexed_plugin/*`、新 `qexed_native_abi`/`qexed_native_example`/tests），尚未提交/完成；PR #48 已合并（9809e35e4，Docker 验收 exit 0）。本地 r1 已 ff 到 9809e35e4（本地比 origin 多 merge commit，树相同）。
- 约束：所有测试/编译在 Docker 或隔离环境，严禁停/启 5 服或操作用户游戏客户端/桌面；代码提交与文档提交分离；PR 合并后才算完成；未验证项不标完成；无人值守不提问。
- 下一步：等待/审查 T1 子 Agent 完成后 Docker 验收 + PR；并行启动只读分析子 Agent 产出 `.opencode/docs/server-parity-roadmap.md`；然后按 M35/M31/M33 优先级连续实现（先 T1→T2/T3 决策/运行时→原版玩法/实体/红石→性能基准）。

## 上下文检查点 #19（2026-12-27 21:45）
- T1 Native 代码已提交 `12a985028`（Docker 33 passed/clippy 0 error + Windows native_plugin 4 passed/workspace check），PR #49 已创建（no-println pass、clippy 云端 pending，后台 watch）。
- T1 文档完成：`.opencode/docs/plugin-system-design.md` 追加 §34（T1 ABI/Loader/示例/安全/验证）+ `readme.md` 目录与插件运行时表（未提交，待 PR #49 合并后 docs 提交）。
- `.opencode/docs/server-parity-roadmap.md`（283 行）与 `.opencode/docs/playworld-benchmark-plan.md`（27KB）已完成（未提交）。
- 并行子 Agent 进行中：T2/T3 方案文档（`t2-t3-plugin-runtime-plan.md`）；代码任务 A（`MiningSpeed`/`BlockDrops` 宿主挂接，改 `qexed_plugin_api/bridge.rs`+`qexed_play_world/world.rs`+`v4-compat/bridge.rs`）；代码任务 B（真实 PlayWorld 基准，改 `crates/plugin/qexed_bench_plugins/**`）。文件所有权互不冲突。
- 当前配置 `~/.config/opencode/opencode.json`：仅 Commander 有 `subagent: allow`，Free-WB-*/Expert-* 明确 `subagent: deny` + system "terminal agent: never spawn subagents"；用户询问嵌套分发可行性，已说明技术上可行但当前配置禁止及启用方式/风险（未改配置，待用户明确指令）。
- 下一步：PR #49 CI 完成后合并；docs 提交（设计 §34/readme/todo/status/context/roadmap/benchmark-plan）；等 A/B/T2-T3 完成 → 审查/Docker 验证/独立 PR；继续按 M35 P0→P1 并发推进（真实基准跑数 → M32 优化 → 原版玩法/实体/T2/T3）。

## 2026-12-27 21:30 进度与 Lead 分层配置
- PR #49（T1 Native）已合并（merge commit 7a4a39ecd），M34 完成；docs 提交包含设计文档 §34、readme 插件运行时表、server-parity-roadmap.md、playworld-benchmark-plan.md。
- 按用户要求建立「深度上限 2 层」分层：Commander → Lead（4 个大局点，workbuddy/global:deepseek-v4.1-flash，subagent allow）→ 叶节点（terminal，subagent deny；general/explore 已显式 deny）。新增 agents：Lead-Plugin（A 插件系统）、Lead-Version（B 原有版本内容还原）、Lead-Gameplay（C 原有 MC 内容还原/引擎基准）、Lead-Migration（D 迁移 MC 服务器插件与数据）；备份 ~/.config/opencode/opencode.json.bak-20261227-*。用户要求子 Agent 用 DeepSeek、选 global 免费模型（workbuddy/global:deepseek-v4.1-flash）；WorkBuddy 账号偶发 “all accounts are temporarily unavailable”，失败时重试/换顺位免费模型（OpenCode Free 优先策略）。已验证 Lead 能嵌套分派 general 叶节点（Lead-Migration 失败前已派出 2 个 general 子任务仍在运行）。
- 在跑工作流：Workstream A（MiningSpeed/BlockDrops，改 qexed_plugin_api/bridge.rs、qexed_play_world/{world,player,external_bridge}.rs、v4-compat/bridge.rs）；T2/T3 方案文档（.opencode/docs/t2-t3-plugin-runtime-plan.md 已生成）；Lead-Gameplay（PlayWorld 基准，crates/plugin/qexed_bench_plugins 或 crates/bench）；Lead-Plugin（qexed_kernel Capabilities `**` glob 修复）；Lead-Version（v4-feature-matrix.md）；Lead-Migration 派出的 2 个 general 叶节点（rpg1 首批插件规格）。

## 2026-12-27 21:55 决策登记与文档（T2/T3）
- `.opencode/docs/t2-t3-plugin-runtime-plan.md`（56KB）完成：D1（T3 子进程 JVM 桥，不做同进程 JNI、不兼容 NMS；Rust 等价底座 + Paper 回滚副本兜底；B1→B2→B3 分批）、D2（T2 先统一 v4-compat 进程桥增强 fuel/epoch + 能力门禁 + EventBatch v2 + 批量 outbox；仅当真实基准三选二门禁触发才引入 MIT 宿主 qexed_wasm_core 直载 wasmtime，wasmtime 48.0.7 为 Apache-2.0 WITH LLVM-exception 可合法入 MIT 宿主）；建议里程碑 M36–M43 与文件所有权矩阵；待用户决策 U1–U5（U1 接受子进程 JVM 桥；U2 兼容目标 B1/B2/B3、NMS 拒绝；U3 门禁触发时允许 wasmtime 入宿主；U4 示例仓库 MITNC 仅复用 MIT SDK/API；U5 5 服保留 Paper 回滚副本直到 SI-1 解除）。
- 暂按默认建议推进（不阻塞）：先做 v4-compat 进程桥增强与 M33 P0-2..5 宿主能力；T3 子进程桥待 M40 立项前由用户确认 U1/U2。

## 2026-12-27 21:38 Lead 模型切换
- WorkBuddy 免费池持续报 “all accounts are temporarily unavailable”（Lead-Migration/Lead-Gameplay 重试失败），已将 4 个 Lead 的模型切换为 OpenCode Free DeepSeek：`opencode/deepseek-v4.1-flash-free`（仍为 DeepSeek 免费，符合免费优先策略；备份 `opencode.json.bak-20261227-212738-lead-ocfree`）。待 WorkBuddy 池恢复后可切回 `workbuddy/global:deepseek-v4.1-flash`。
- Lead-Version 的叶节点已用 opencode free 运行；Lead-Gameplay 已用新模型重试。

## 2026-12-27 22:00 模型不可用情况
- WorkBuddy global 免费池也出现 “all accounts are temporarily unavailable”（Lead-Gameplay 用 workbuddy/global:hy4flash-free 重试失败）。当前均衡策略：Lead 在未显式指定时用 `opencode/deepseek-v4.1-flash-free`（OpenCode Free 稳定，且与用户“DeepSeek/global 免费”诉求一致），叶节点优先 general/explore（OpenCode Free），WorkBuddy 免费池恢复后再切回 global:deepseek-v4.1-flash/global:hy4flash-free。

## 2026-12-27 21:40 v4 功能矩阵完成（T31.2 输入）
- `.opencode/docs/v4-feature-matrix.md`（447 行/104KB，Lead-Version 汇总 2 个叶节点片段并去重）：Top 结构缺口为 `ItemStack{item,count}`（无组件/NBT/耐久/附魔、GiveItem 丢 name/lore）与命令/权限空白（仅 16 类文本命令、无 OP/权限节点、普通玩家可执行 /gamemode /give /tp）；`PluginEvent` 实测 41 变体（非 42），仅约 19 个经 17 个 ExternalEvent 可达；红石/流体/随机刻/方块实体/合成/熔炉/附魔/药水/氧气全未实现；≤763 仅 3 个 Clientbound 帧；r1 玩家/区块 NBT 与 v4 不互读。Top-10 还原清单与 7 个文件所有权组 W1–W7 见文档 §3–§5。
- 用户要求子 Agent 模型改为 `workbuddy/global:hy4.1-flash#xhigh`（models 工具确认该模型有 xhigh variant），4 个 Lead 已更新并备份 `opencode.json.bak-20261227-213843-lead-hy41-xhigh`；已按此模型重试 Lead-Gameplay。

## 2026-12-27 21:45 rpg1 首批移植规格完成
- `.opencode/docs/rpg-first-batch-port-spec.md`（142KB，Lead-Migration 叶节点产出）：entity_level/entity_model/hudinfo/level_stats/nameplate 5 个自研插件的 Java 行为规格 + qexed 移植映射 + 宿主能力缺口/优先级/移植路线 + 证据索引；提交入 r1。Lead-Migration 主协调会话因免费账号偶发不可用报错，但叶节点文档已完成并入库。

## 上下文检查点 #20（2026-12-27 22:40）
- 代码主线已 merge 到 upstream/r1：PR #48（RPG 战斗链）、#49（T1 Native）、#50（MiningSpeed/BlockDrops + Capabilities ** glob）、#52（PlayWorld 真实基准）；文档提交已推 origin/r1（v4-feature-matrix、rpg-first-batch-port-spec、server-parity-roadmap、playworld-benchmark-plan、t2-t3-plugin-runtime-plan、设计 §34/readme 等）。本地 r1 已 ff 对齐 upstream/r1。
- 模型：4 个 Lead 当前 `workbuddy/global:hy4.1-flash#xhigh`（用户指定），但 WorkBuddy 免费池频繁不可用；紧急修复用 `opencode/deepseek-v4.1-flash-free` 显式指定子 Agent 成功。后续如 WorkBuddy 再失败即切 OpenCode Free。
- 决策已登记：D1 T3 子进程 JVM 桥（不做同进程 JNI/NMS；待用户确认 U1/U2）、D2 T2 先统一 v4-compat 进程桥增强，门禁触发才内核直载 wasmtime；M36–M43 排期见 t2-t3-plugin-runtime-plan.md。
- 剩余文档/工作：Lead-Migration 的 pyrpc 通道叶节点（ses_d484428e2ffer6mF33c9zZ13XJ）如返回再审查追加；所有剩余实现按 M35 P0→P1 与 M33 P0-3..5 并发推进；严禁停/启 5 服或操作用户游戏窗口，测试走 Docker 独立 volume。

## 上下文检查点 #21（2026-12-27 22:55）
- 按用户要求将 `qexed_door` 系统性改名为 `qexed_hand`（TCP 握手/全连接流程编排入口），公开类型 `Door→Hand`、`DoorError→HandError`，`ConnectionHooks`/`handle_connection*` 不变；PR #53 已合并（merge commit 见 upstream/r1），代码提交 `7ccce0e38` + 文档提交 `f0f0b67d3`，CI no-println/clippy 全绿，Docker `cargo test -p qexed_hand --locked` 24 passed，本机 83 passed；`git grep qexed_door`（排除历史日志）零残留。历史 todo/status/context 中旧名保留作历史记录。

## 上下文检查点 #22（2026-12-27 23:00）
- 用户设定长期持续执行直到目标达成（对标 Pumpkin/Paper/Folia 完善度），默认接受路线图 U1（T3 子进程 JVM 桥）/U2（B1→B2→B3、拒绝 NMS）/U3（门禁触发允许 wasmtime 入 MIT 宿主）/U5（保留 Paper 回滚副本到 SI-1 解除）。
- 4 条并发工作流在跑（W-A M33 P0-3/4/5、W-B T2-B 进程桥增强、W-C T3 JVM 桥 MVP、W-D 区块写放大优化），文件所有权见 status.md；Lead 配置 `workbuddy/global:hy4.1-flash#xhigh`，WorkBuddy 免费池偶发不可用时显式用 `opencode/deepseek-v4.1-flash-free` 子 Agent。
- 纪律：每批 Docker 隔离验证、代码/文档分离提交并 PR 合并；不启停 5 服、不操作用户游戏窗口；`.opencode/{todo,status,context,sync-issues}` 持续更新；未验证项不标完成；SI-3（Doc Bot 凭据）属外部阻塞，SI-2（网易基岩客户端）属环境限制，保持记录。

## 上下文检查点 #23（2026-12-27 23:15）
- 用户禁止 `deepseek v4 pro`（Expert-Worker）；已取消其会话，改用 `workbuddy/global:hy4.1-flash#xhigh` 显式模型重启 4 条工作流（W-A/W-B/W-C/W-D）。免费层（OpenCode Free + WorkBuddy 免费池）此前耗尽，后续继续按免费优先策略尝试，但绝不使用 deepseek v4 pro。

## 上下文检查点 #24（2026-12-28 10:30）
- 用户指出重复实现问题后完成系统性清理：`qexed_packet` 作为唯一线编解码原语（PacketWriter 支持任意 BufMut+Send、write_str/write_named_tag/Position::packed、截断/溢出边界返回错误而非 panic）；`qexed_network`/`qexed_play`/`qexed_configuration`/`qexed_translate`/`qexed_play_world` 全部委托；`qexed_play_world` 组件 NBT 改用 `Tag`/`write_named_tag`；发现并修复 `block_entities::write_optional_nbt` 线格式错误（改为 `OptionalNbt` 0/0x0a 匿名 NBT，与 qexed_translate 投影口径一致）。
- 同时收尾 3 条此前并行工作流（W-E bukkit host + b1_gate；W-F rpg1-compat 进程插件；W-G 合成/熔炉/方块实体）并合并为 4 个代码提交（73676c92a / 9f717ce17 / 036182b69 / 1728d386d），PR #55 已创建；本机 + Docker 验证全绿（49 套件），`b1_gate` 如实 0/12 VERIFIED。
- 未追踪/环境：`crates/status/qexed_hand/src/main.rs` 曾被误删（已 checkout 恢复）；容器 cargo 对未改动 crates 报 unused dependency manifest 警告（环境差异，非回归）。
- 下一步：等待 PR #55 CI → 合并；继续 M35 P1（原版生存纵深：附魔/铁砧/酿造/药水/掉落物实体/红石/流体/随机刻；T3 B1 API 补齐 Gson/Adventure/FileConfiguration/Netty AttributeKey/ServicesManager；T2-B 进程桥 enhance 与 nbt/实体组件后续批次）。
