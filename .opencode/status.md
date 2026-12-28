# 任务状态：全版本无头原版 Minecraft 客户端测试（M1–M7）+ 插件系统 Stage 0 hook 预留（M8）+ 插件系统 v1 T0 运行时（M9）+ Core SDK v1 与基准插件（M10）+ `qexed_world` 默认插件接入（M11）+ Play 阶段原生可玩世界（M12）+ 走遍地图动态流式加载/卸载与真实客户端修复（M13）+ 真实原版客户端进程 Java Agent 钩子（M14）+ 修复「卡在加载地形中」（M15）+ 自动化测试工具加固：真实窗口探针与自动诊断（M16）+ Play 阶段 keepalive/ping 与真实客户端自动移动加载区块（M17）+ 真实客户端区块光数据/流体计数/视距修复与画面证据（M18）+ 走图地形消失根因与 quart 缓存优化（M19）+ 区块生成性能对标原版 26.4.1（M20）全部完成

- status: completed（M20）
- M20：两轮生成热路径优化后，三轮交替实测 Rust `mean 16.828–17.599 ms`（56.82–59.42 chunks/s）对比同机原版 26.4.1 Java `mean 35.084–38.171 ms`（26.20–28.50 chunks/s），heights 全为 16105；52 块 canonical NBT 指纹与 `4dae2f4e4` 基线零差异；真实客户端隔离冷跑（`127.0.0.1:25581`，`m20_cold2`）满载 49 块约 1.0s、144 采样无崩溃/无真实包错误；`cargo check --workspace --all-targets`=0、`cargo test --workspace`=0（130 套件）、`qexed_bench all --strict` 8 项 `STRICT_OK`。详见 `.opencode/docs/plugin-system-design.md` §24.9 与 `.opencode/context.md`。
- 目标：按用户要求启用使用 `org.spongepowered.gradle.vanilla` 的无头原版 Minecraft 客户端测试，修复 1.18.2 / 1.17 进服时的维度 NBT 解码错误，全部具备 Mojang 官方映射的版本使用官方映射无头原版客户端进服，1.7.2–1.14.3 走社区映射方案，一次性并行跑完 54 协议矩阵，按版本派多 actor 缩短耗时；不以自研 TCP 客户端或混淆 jar 反射帧解码冒充官方映射原版客户端，明确区分官方/社区映射来源，不夸大覆盖。
- M8 追加目标：按 `.opencode/docs/plugin-system-design.md` 在现有代码中预留默认零行为变化的插件 hook（内核基础 crate、网络包钩子、Status/Login/Configuration/Play 阶段钩子、连接入口钩子、世界生成钩子、插件配置/数据路径、转译跳扩展点），为后续「万物皆插件」实现铺路。
- M9 追加目标：实现插件系统 v1（T0 静态插件运行时、多插件钩子聚合、统一冷事件、示例插件与 `qexed_server` 入口），保持 54 协议行为与既有测试零回退。
- M10 追加目标：按 §17.4 优先级 2 实现 Core SDK v1（行为槽、批量 ABI、注册表写、引擎服务、命令缓冲、熔炉批处理）与 3 个基准插件 + `qexed_bench`，证明 5 大性能场景中的可落地部分（场景 1/3/4/5；场景 2 Bukkit 转译层需 JVM 桥，如实标注未证明）。
- M11 追加目标：将 `qexed_world` 作为默认 T0 静态插件接入（`qexed.world.vanilla`），默认原版地形（官方 26.4.1 数据包、`minecraft:normal` / `minecraft:overworld`、seed `12345`），支持其他插件热替换区块引擎与卸载自动回退；`qexed_server` 默认启用。
- M12 追加目标：推进 Play 阶段，使玩家可以放置和破坏方块；由 `CoreSdk` 当前区块引擎驱动 26.4.1（779）原生可玩世界，官方映射 codec 逐字节验证，54 协议零回归。
- M13 追加目标：推进「走遍地图都能正常加载」，实现动态流式加载/卸载；修复真实 26.4.1 PCL 客户端进服 `No value with id 135`（`LevelChunkSection.readBiomes`）崩溃，补齐官方 section 级验证。
- M14 追加目标：启动真正的 `net.minecraft.client.main.Main` 进程，用 `-javaagent` 注入钩子拦截 GUI、监听全部包事件并捕获报错，端到端复验 M13 修复。

- M18 追加目标：修复真实 26.4.1 客户端进服后的区块光数据、流体计数与默认视距，与旧版/官方 26.4.1 线格式对齐，并用官方 codec 与客户端内探针/完整窗口截图确认地形正常渲染，保持 54 协议零回退。

## M18 真实客户端区块光数据/流体计数/视距修复与画面证据

- 根因与修复（`crates/status/qexed_play_world`）：
  - `codec.rs` 原 `empty_light_data()`（6 个零字节）导致 26.4.1 `ClientLevel.queueLightUpdate` 不填充天空光；改为 `static_light_data()`，按旧版 `light_for_mode(Static)`（sky=15、block=0）与 26.4.1 `ByteBufCodecs.BIT_SET` 格式编码 24 个 section 全 0xff 天空光（每节 2048B）、空方块光更新，共 49213B。
  - `LevelChunkSection.fluidCount` 原硬编码 0；`registry.rs` 新增 `fluid_states`/`is_fluid`（水/熔岩/气泡柱/海带/海草及 `waterlogged=true`），`nbt_chunk.rs` 传入 `Registry::get()`，按 section 真实计数（对齐旧版 `has_fluid`）。
  - `world.rs` 默认视距由 1 改为 3，对齐旧版 `World::default().view_distance = 3`。
- 官方 codec 验证：`DecodeChunk.java` 用 `joined-26.4.1.jar` 解码 `level_chunk_with_light_payload` 输出 `DECODE_OK x=0 z=0 remaining=0`，24 section 全部对齐 `LEFT=0`，光数据 `skyY={0..23} blockY={} emptySkyY={} emptyBlockY={0..23} skyUpdates=24 blockUpdates=0`。
- 客户端内探针证据（临时诊断 Agent，工作树外）：`pos=(8.5, 63.0, 8.5) sections=24 sec7Air=false sec7(8,14,8)=Block{minecraft:water}[level=0] sec6(8,15,8)=Block{minecraft:stone} eyePos=(8.5, 64.62000000476837, 8.5) loadedChunks=49`；出生区块 (0,0) 为海洋（`LAND_COLUMNS=0`），故画面为海水+水下地形+天空/云，非区块未解码。按物理 DPI 完整截取窗口可见水面、水下地形、天空与云、快捷栏及手持方块（`C:\Users\12198\AppData\Local\Temp\opencode\pcl_25580_dpiaware\dpiaware_small.jpg`）。此前「只看到天空与云」还有截图受 150% DPI 缩放仅截到窗口上半部分、以及默认视距 1 雾化过近的因素。
- 验证：`cargo test -p qexed_play_world --lib` 10 passed（新增 `static_light_data_matches_26_4_1_bit_set_and_sky_arrays`、`fluid_state_flags_match_old_servers_has_fluid`）；`cargo test -p qexed_play_world --tests` 2 passed；`cargo test -p qexed_server --test play_break_place` 3 passed；`cargo check --workspace --all-targets`=0；`cargo test --workspace`=0；`qexed_bench all --strict` 8 项 `STRICT_OK`（`final_m18.log`）。release 服务重建并监听 `127.0.0.1:25580`（PID 87660）。

## M17 Play 阶段 keepalive/ping 与真实客户端自动移动加载区块结果与证据

- 服务端：`qexed_play_world::codec` 按官方映射实现 `keep_alive_payload`（8B 大端）与 `player_info_latency_payload`（固定位集 1 字节 25 + 真实 RTT）；`PlayWorldHooks::KeepAliveState` 进服 5s 首次、每 15s 发 `ClientboundKeepAlivePacket(46)`，收到 `ServerboundKeepAlivePacket(28)` 后回写 `ClientboundPlayerInfoUpdatePacket(72)`，仅协议 779 生效。
- 测试工具：Agent `autoWalk=<步数>` + `walkTimeout=<ms>` 在 `ServerboundPlayerLoadedPacket` 后经 `Minecraft.execute`/`LocalPlayer.setPos` 逐块移动，走真实 `ServerboundMovePlayerPacket` 路径，等新中心区块到达再推进；`AgentReport` 增 `auto_walk_steps`/`auto_walk_done`/`move_player_outs`/`keep_alives_sent`/`keep_alive_acks`/`player_info_updates`。
- 验证：`cargo test -p qexed_play_world --lib` 8 passed（含 `moving_center_streams_new_chunks_and_unloads_old_ones`）；`cargo test -p qexed_server --test play_break_place` 3 passed（`real client walk agent: outcome=player_loaded events=787 enter=127 out=568 chunks=6 loaded=2 ... auto_walk_steps=2 auto_walk_done=true move_outs=27 keepalives=2 keepalive_acks=2 player_info_updates=4 errors=57 crashes=0 uncaught=0`，`agent_e2e_walk_keepalive_final.log`）；`cargo check --workspace --all-targets`=0（`check_m17.log`）；`cargo test --workspace`=0（`workspace_test_m17.log`）；`qexed_bench all --strict` 8 项 `STRICT_OK`（`bench_m17.log`）。默认原版单区块生成约 9–10s（debug/release 相近）。

## M16 测试工具加固结果与证据

- 窗口探针：Agent 默认 `guiMode=none`（保留真实 SDL 窗口与渲染，仅跳过新手引导屏），`Window.show()` 插桩发 `window_shown`（含 SDL `handle`、`width x height`、`framebuffer` 尺寸），noop 路径发 `window_suppressed`；新增 `client_loaded` 与 `ClientboundGameEventPacket type=<NAME>` 语义字段。
- 自动诊断：`AgentReport` 增加 `window_shown` / `window_suppressed` / `window_detail` / `attempts`，`ok` 要求真实窗口有效且 `player_loaded > 0`；`diagnose_events()` 按「窗口 → 启动/资源加载 → 连接/收包 → LEVEL_CHUNKS_LOAD_START(13) → loadingPacketsReceived → setClientLoaded(true) → ServerboundPlayerLoadedPacket」给出具体根因；仅对 Windows SDL/Vulkan 启动阶段卡死自动重试一次。5 个纯函数单元测试覆盖各分支。
- 验证：`cargo test -p qexed_protocol_test --lib client_agent` 5 passed；`cargo test -p qexed_server --test play_break_place` 2 passed（`outcome=player_loaded events=224 enter=105 out=40 chunks=2 loaded=2 client_loaded=true level_load_started=1 game_events=["LEVEL_CHUNKS_LOAD_START", "LEVEL_CHUNKS_LOAD_START"] gui_blocks=1 attempts=1 window=1 window_suppressed=0 window_detail="...handle=2149654695696 size=854x480 fb=854x480" errors=49 crashes=0 uncaught=0`，`agent_e2e_window_probe_final.log`）；`cargo check --workspace --all-targets`=0；`cargo test --workspace`=0（99 套件、0 failed，含真实 Agent E2E，`workspace_test_m16_final.log`）；`qexed_bench all --strict` 8 项 `STRICT_OK`（`bench_m16_final.log`）。

## M15 修复「卡在加载地形中」结果与证据

- 根因：26.4.1 `ClientboundGameEventPacket$Type.LEVEL_CHUNKS_LOAD_START` = 13（原版 `PlayerList` 发 `13, 0.0F`）；客户端 `ClientPacketListener.handleGameEvent` 仅在收到它时调用 `LevelLoadTracker.loadingPacketsReceived()` 将 `WaitingForServer` 推进到 `WaitingForPlayerChunk`，而 `WaitingForServer` 无 `tick()`，不推进就永远卡在 `LevelLoadingScreen` 直到 30s 超时断开。服务端原先错发 `game_event_payload(3, 1.0)`（`CHANGE_GAME_MODE`）。
- 修复：`qexed_play_world::world::spawn_frames()` 改为 `game_event_payload(13, 0.0)`；Agent 追踪 `LevelLoadTracker.loadingPacketsReceived` 与 `ClientPacketListener.notifyPlayerLoaded`，`AgentReport.player_loaded` 以出站 `ServerboundPlayerLoadedPacket` 为准，新增 `guiMode=none`；`play_break_place.rs` 断言 `player_loaded > 0`。
- 验证证据：`cargo test -p qexed_server --test play_break_place` 2 passed（`real client agent: outcome=player_loaded events=227 enter=105 out=45 chunks=2 loaded=2 gui_blocks=2 errors=49 crashes=0 uncaught=0`，`agent_e2e_terrain_fixed.log`）；`cargo build --release -p qexed_server`=0 并重启 `127.0.0.1:25580`；`cargo check --workspace --all-targets`=0；`cargo test --workspace`=0（99 套件、0 failed，含真实 Agent E2E，`workspace_test_m15_final.log`）；`qexed_bench all --strict` 8 项 `STRICT_OK`（`bench_m15_final.log`）。

## M14 真实原版客户端进程 + Java Agent 钩子结果与证据

- 交付物：`crates/protocol/qexed_protocol_test/client_agent/`（ASM 9.9 注入，`guiMode=window` 拦截 `Window.show`/`Gui.addInitialScreens`，监听 `Client*PacketListener.handle*` 与 `Connection.send`，捕获 `CrashReport.forThrowable`/包处理异常/未捕获异常，JSONL 落盘）；`crates/protocol/qexed_protocol_test/src/client_agent.rs`（自动编译打包 + 启动真实 `Main` + 解析事件）；`play_break_place.rs::vanilla_26_4_1_real_main_with_agent_enters_play` 端到端测试。
- 关键突破：真实 `Main`+Agent 经 `--quickPlayMultiplayer` 完成 Login → Configuration → Play（绕过 dummy token 微软凭据/引导屏阻塞），主线程成功解码 18 个 `ClientboundLevelChunkWithLightPacket` 中的 9 个，零 `No value with id 135`、零崩溃，闭环验证 M13 调色板修复。
- 验证证据：`cargo test -p qexed_server --test play_break_place` 2 passed（`real client agent: outcome=chunks_decoded events=209 enter=105 out=30 chunks=2 gui_blocks=2 errors=49 crashes=0 uncaught=0`，`agent_e2e_test3.log`）；`cargo check --workspace --all-targets`=0（`check_m14_final.log`）；`cargo test --workspace`=0（99 测试套件，0 failed，`workspace_test_m14_final.log`）；`qexed_bench all --strict` 8 项全 `STRICT_OK`（`bench_m14_final.log`）。
- 限制：`QEXED_REAL_CLIENT_MC_DIR` 未提供时 Agent 端到端测试跳过（不影响离线全量套件）；`RunningOnDifferentThreadException` 是原版网络线程包排队信号，已在报告中过滤。

## M13 动态流式加载/卸载与真实客户端修复结果与证据

- 动态流式：`set_chunk_cache_center`/`set_chunk_cache_radius`/`forget_level_chunk` 差量下发；`dirty` 区块保留玩家改动；`QEXED_PLAY_VIEW_RADIUS`（0..3，默认 1）优先于 `QEXED_PLAY_SPAWN_RADIUS`；后台 `Weak` 工作线程 + `poll_ready()` 批量下发 + `pending_work()` 刷新 `last_activity`。
- 真实客户端崩溃根因与修复：按官方 `javap` 的 `Strategy$1`/`Strategy$3`/`SingleValuePalette`/`PalettedContainer$Data.write` 修正 `codec.rs`：`bits=0` 仅写 `VarInt global_id`；biomes `ceil_log2(distinct)<=8` 用带全局 ID 调色板的 Linear/HashMap，`>8` 才 Global 7 位；Global 模式 packed 条目写全局 ID 而非局部索引。
- 验证证据：`VerifyPlayPacket` `VERIFIED_ALL:57`、`VerifyChunkSection` `VERIFIED_ALL_SECTIONS:19`；`cargo test -p qexed_play_world`=0（6 单测 + 2 `chunk_streaming` + 1 `play_world`）；`cargo test -p qexed_server --test play_break_place`=0（79.87 s，无头原版客户端逐节解码 + 破坏/放置 + `play-walk-load`）；`cargo check --workspace --all-targets`=0；`cargo test --workspace`=0（127 套件全绿，54 协议零回归，`workspace_test_m13_final.log`）；`cargo build -p qexed_server` / `--release`=0；`qexed_bench all --strict` 8 项全 `STRICT_OK`（`bench_m13_final.log`）。
- 真机 PCL 客户端：release 服务已监听 `127.0.0.1:25580`（25565 被 VS Code `Code.exe` 端口转发占用，25567 被 relay 占用），官方 section 级验证覆盖真实客户端 `LevelChunkSection.read` 路径；待真实 PCL 客户端连入 `25580` 复验。

## M12 Play 阶段原生可玩世界（779 方块放置/破坏）结果与证据

- 官方注册表与线格式：`DumpPlayData.java`（JDK 25 + 官方 `joined-26.4.1.jar`）离线导出 `block_states.tsv`(37840)/`items.tsv`(1686)/`heightmap_types.tsv`(6)/`biomes.tsv`(68)，合并 `crates/status/qexed_play_world/data/779/registry_779.gz`（3,507,789 B → 257,852 B）；`VerifyPlayPacket.java` 用官方 `Clientbound*Packet.STREAM_CODEC` 逐字节校验全部 12 类导出帧 `VERIFIED` 且无尾随字节。
- `crates/status/qexed_play_world`（新 workspace 成员）：`codec.rs`（779 线格式、PalettedContainer、BlockPos、level_chunk_with_light_payload）、`nbt_chunk.rs`（`CoreSdk::generate_chunk` 的 26.4.1 命名 NBT DataVersion 5141 → dense blocks/biomes/heightmaps，`set_block` 重算高度图）、`world.rs`（`PlayWorld` 缓存、`spawn_frames()`、`handle_inbound()` 放置/破坏状态机 + `block_update`/`block_changed_ack`）、`hooks.rs`（`PlayWorldHooks` 仅 779 生效）。环境变量 `QEXED_PLAY_SPAWN_RADIUS` 控制出生区块半径（0..2），`QEXED_PLAY_WORLD_DUMP_DIR` 导出帧。
- 阶段钩子与接线：`PlayHooks::on_serverbound_reply` 默认空、同步签名，在 `play_loop` 两条分支入站帧后立即 `send_play_frames` + `flush`；`HookRegistry` 转发；`qexed_server::ServerHooks` 叠加 `manager.hooks()` 与 `PlayWorldHooks`，不改 `handle_play` 基线。
- 真机验证：`HeadlessVanillaClient` 新增 `play-break-place` 模式（`HeadlessMode::PlayBreakPlace`），`qexed_server/tests/play_break_place.rs` 以随机空闲端口启动服务端并用官方映射无头原版 26.4.1 客户端进服：`break_state=minecraft:air`、`place_state=Block{minecraft:stone}`、`block_changed_ack` seq=101/102，官方 codec 全部解码通过。
- 全量验证：`cargo test -p qexed_play_world` 5 单测 + `tests/play_world.rs` 真实原版区块/TCP 双工端到端通过；`cargo check --workspace --all-targets` = 0；`cargo test --workspace` = 0（127 测试套件全绿，54 协议零回归，`C:\Users\12198\AppData\Local\Temp\opencode\workspace_test_m12_final.log`）；`cargo build -p qexed_server` = 0；`qexed_bench all --strict` 8 项全 `STRICT_OK`（`bench_m12_final.log`）。
- 文档同步：`.opencode/docs/plugin-system-design.md` §22、`.opencode/todo.md`、`.opencode/context.md`。

## M11 `qexed_world` 默认插件结果与证据

- `qexed_kernel`：`EngineSlot::set_fallback`；`EngineHub` 新增 `chunk_owner`/`chunk_fallback_owner`、`install_chunk`/`switch_chunk`/`fallback_chunk` 与按归属插件回滚；`qexed_sdk_core`：`CoreSdk` 区块引擎门面 + `facade_chunk_engine_install_switch_and_fallback` 测试。
- `qexed_nbt`：新增 `to_vec_canonical` / `NbtIo::to_writer_canonical`（所有层级 compound 按 key 字典序递归确定性序列化，原 `to_vec` 不变）+ 单测。
- `crates/plugin/qexed_world_plugin`（新 workspace 成员）：内嵌清单 `qexed.world.vanilla`、`WorldConfig`（`QEXED_WORLD_*` 环境变量）、`VanillaChunkSource`（`OnceLock` 惰性初始化 + `Box::leak` 的 `&'static VanillaData` + `Mutex<World<'static>>` + `ChunkGenerationHook` + 26.4.1 命名 NBT `DataVersion=5141`）、`VanillaWorldPlugin`（`on_register` 提供 `dyn ChunkSource` 并安装为默认/回退区块引擎，`on_cleanup` 回滚）。
- `qexed_server`：注册内建 `VanillaWorldPlugin::new()` 并透传 `QEXED_WORLD_*`；启动 smoke `discovered=2 enabled=2 failed=0`（惰性初始化，不阻塞启动）。
- 测试与全量：`cargo test -p qexed_world_plugin` 3 passed（经 `PluginManager` 默认原版 NBT 与 `qexed_world` 直接生成逐字节一致、替换/回退、`ChunkGenerationHook`）；`cargo check --workspace --all-targets` = 0；`cargo test --workspace` = 0（123 套件全绿，54 协议无回退）；`cargo build -p qexed_server` = 0；`qexed_bench all --strict` 全 `STRICT_OK`（10k 僵尸 p99 0.3501 ms/tick；100k 活跃 + 1M 空闲熔炉 p99 0.8302 ms/tick；RawId 查表 3.26 ns；空 tick ~0.3 µs）。
- 文档同步：`.opencode/docs/plugin-system-design.md` §21、`.opencode/todo.md`、`.opencode/context.md`。

## M10 Core SDK v1 与基准插件结果与证据

- `crates/plugin/qexed_sdk_core`（新 workspace 成员）：`CoreSdk` 门面 + `slot`（replace/wrap/add/disable、优先级、冲突/超深诊断、解析期拍平 `FlatBehaviorTable`）、`abi`（v1 16B header + EntityRecord 96B / BlockRecord 20B、缓冲复用）、`command`（FIFO `CommandBuffer`）、`registry`（能力校验 + 只追加 RawId）、`furnace`（活跃位图 + `FurnaceBatch`/`BlockEntityBatch`）、`engine`（`EngineHub` 引擎槽/中间件/热切换/回退/差分）、`remove_plugin` 回滚。
- `qexed_kernel`：`RedstoneMiddleware` 增加 `filter_scheduled_ticks`/`filter_signal_changes` 默认方法；`BlockPos` 派生 `Default`。
- `crates/plugin/qexed_bench_plugins`（新 workspace 成员）：`ZombiePlugin`/`FurnacePlugin`/`RedstonePlugin` + `qexed_bench`（`all|zombies|furnaces|redstone|hot-events|registry|tick|empty-tick`，`--strict`/`--json`）。
- `qexed_plugin::PluginManager`：`new` 注册 `CoreSdk` 服务并暴露 `core()`，`shutdown` 兜底 `core.clear_runtime()`；`tests/manager.rs` 4 passed。
- 测试：`cargo test -p qexed_kernel` 17 passed、`qexed_sdk_core` 单测 11 passed + `tests/core_sdk.rs` 2 passed、`qexed_bench_plugins` `tests/bench_plugins.rs` 3 passed。
- 基准（`qexed_bench all --strict`，release，全部 `STRICT_OK`）：10k 僵尸 p99 0.5963 ms/tick；100k 活跃 + 1M 空闲熔炉 p99 1.0472 ms/tick（processed 20,100,000 / produced 100,000）；红石 12800 计划刻 p99 1.2640 ms/tick；10k 热事件 p99 0.0484 ms/tick；RawId 查表 3.26 ns/lookup（< 5 ns）；空 tick 约 0.3 µs（< 1 µs）；日志 `C:\Users\12198\AppData\Local\Temp\opencode\bench_m10_release.log`。
- 全量验证：`cargo check --workspace --all-targets` → 0；`cargo test --workspace` → 0；`cargo build --release -p qexed_bench_plugins --bin qexed_bench` → 0。文档同步：`.opencode/docs/plugin-system-design.md` §20。
- 限制：仓库尚无 Play tick/ECS/世界模拟循环，Core SDK 通过独立数据切片 + `Scheduler` 验证；场景 2（Bukkit API 转译层）与 T1/T2 加载器未实现。
- 注：M8/M9/M10 代码由提交 `5587fe993 推进插件系统` 收录；本轮后续提交 `572d45177`（命令缓冲双缓冲复用 + 文档同步）与合并提交 `83267d083`（合并 `upstream/r1` 的 #35，11 个冲突文件与本地 `994877451` 为同一 OpenSSL 移除变更，按 ours 解决）已推送。`qexed/qexed` PR #36（https://github.com/qexed/qexed/pull/36）状态 `MERGEABLE`（`blocked` 因仓库保护策略，无 CI checks）。

## M9 插件系统 v1（T0）结果与证据

- 内核 `qexed_kernel`：`PluginContext` 记录服务/系统/冷事件订阅/清理回调并在失败/禁用/卸载时回滚（cleanup 逆序 → 取消订阅 → 注销系统 → 移除服务）；`Scheduler::unregister` / `KernelShared::unregister_system`；`PluginHost::{disable_all,unload_all}`；禁用后重新启用重新执行 `on_register`；`events` 模块统一内部事件（`ConnectionOpened`/`HandshakeReceived`/`ConnectionClosed`/`LoginSucceeded`/`LoginFailed`/`PlayEntered`/`PlayExited`）；`cargo test -p qexed_kernel` 17 passed。
- `qexed_configuration`：`ConfigurationHooks::server_brand` 改为 `Cow<'_, str>`（默认仍 `"qexed"`，多插件聚合可返回合成品牌）；流程与既有测试同步。
- `crates/plugin/qexed_plugin`（新 workspace 成员）：
  - `HookRegistry`：聚合 Status/Login/Configuration/Play/Connection 生命周期/PacketHook；实现 `ConnectionHooks` 接入 `Door`；在连接 open/handshake/close、登录成功/失败、Play enter/exit 发布统一冷事件；支持按插件 id 移除（`remove_plugin`）与清空；`tests/hooks.rs` 5 passed。
  - `loader`：`PluginLoader` trait、`StaticLoader`（磁盘 `plugins/*/plugin.toml` + 工厂注册 + 内建清单）、`Discovery`/`LoadFailure` 错误收集；`tests/manager.rs` 3 passed。
  - `manager`：`PluginManager`（提供 `HookRegistry` 服务、发现→加载→依赖拓扑启用、单插件失败不影响独立插件、`shutdown` 逆序卸载并清钩子）；`LoadReport`。
- `crates/plugin/qexed_plugin_example`：示例 T0 插件（连接/Status/登录/Play 统计、Status JSON `qexed_example` 字段、brand `qexed-example`、内嵌清单 `plugin.toml`、`on_cleanup` 移除钩子）；`tests/example.rs` 2 passed（含经 `Door` 的真实 TCP Status/ping 端到端）。
- `crates/plugin/qexed_server`：插件化服务端入口（`QEXED_ROOT`/`QEXED_PLUGINS_DIR`，注册内建示例插件并加载 `plugins/`，`Door::bind_with_hooks(Arc::new(manager.hooks()))`，退出 `manager.shutdown()`）。
- 全量验证：`cargo check --workspace --all-targets` → `CHECK_EXIT=0`；`cargo test --workspace` → `TEST_EXIT=0`（0 failed，日志 `C:\Users\12198\AppData\Local\Temp\opencode\workspace_test_m9.log`）；`cargo build -p qexed_server -p qexed_door` → `BUILD_EXIT=0`。
- 文档同步：`.opencode/docs/plugin-system-design.md` §19、`.opencode/todo.md`、`.opencode/context.md`。M8/M9 改动均尚未提交。

## M8 插件 hook 预留结果与证据

- `crates/kernel/qexed_kernel`（新 workspace 成员）：`manifest`/`plugin`/`service`/`event`/`schedule`/`registry`/`engine`/`budget`/`paths`/`error`；`cargo test -p qexed_kernel` 14 passed。
- `qexed_network` `PacketHook` + `ConnectionState` 钩子：`tests/packet_hook.rs` 4 passed。
- `qexed_status` `StatusHooks` + `handle_status_with_hooks`：`tests/status_hooks.rs` 3 passed。
- `qexed_login` `LoginHooks` + `handle_login_with_hooks`：`tests/login_hooks.rs` 3 passed。
- `qexed_configuration` `ConfigurationHooks` + `handle_configuration_with_hooks`：`tests/configuration_hooks.rs` 2 passed。
- `qexed_play` `PlayHooks`（enter/tick/exit/clientbound/serverbound）+ `handle_play_with_hooks`：`tests/play_hooks.rs` 2 passed。
- `qexed_door` `ConnectionHooks` + `Door::bind_with_hooks` / `handle_connection_with_hooks`：`tests/connection_hooks.rs` 2 passed。
- `qexed_world` `ChunkGenerationHook` + `World::{set_hook,clear_hook}`：`tests/chunk_hooks.rs` 1 passed（约 68s）。
- `qexed_config` `plugin_root_at` / `plugin_config_file_at` / `plugin_data_dir_at`：单测 2 passed。
- `qexed_translate` `TranslationChain::replace_step_shared`：`tests/chain.rs` 9 passed。
- 全量：`cargo check --workspace --all-targets` → EXIT=0；`cargo test --workspace` → EXIT=0（0 failed；日志 `C:\Users\12198\AppData\Local\Temp\opencode\workspace_test_hooks.log`）。
- 所有 hook 默认 Noop/None 零行为变化；M8 改动尚未提交。

## 覆盖口径（54/54 映射版无头原版客户端进服）

- 按 `qexed_packet_id_table` 实际数据，54 协议中 **34 个（498..=779，1.14.4..26.4.1）具备 Mojang 官方映射**，**20 个（4, 5, 47, 107, 108, 109, 110, 210, 315, 316, 335, 338, 340, 393, 401, 404, 477, 480, 485, 490；1.7.2–1.14.3）无官方映射**（用户已明确「1.7.2–1.14.3 走社区映射方案」）。此前「38/16」口径作废。
- 34 个官方映射协议全部使用官方映射无头原版客户端实测进服（`outcome=Play ok=true`，`mapping="mojang-official"`）：
  - `HeadlessVanillaClientAny.java` 纯反射加载对应版本官方映射 `joined-<version>.jar` 的原版 `Connection`、Netty 管线、加密/压缩、包对象与动态代理监听器；Mode A（`setProtocol`，1.14.4..1.20.1）、Mode C（`ConnectionProtocol` channel attributes，1.20.2/1.20.3）、Mode B（`ProtocolInfo`，1.20.5+）。
  - 26.4 / 26.4.1（X25519/HKDF）、1.18.2、1.17.1 使用强类型版本专属驱动 `HeadlessVanillaClient.java` / `HeadlessVanillaClient118.java` / `HeadlessVanillaClient117.java`。
  - 39 个官方映射版本名（含次版本别名）逐版 `--headless-version <V> --headless-self-test --mode login` 全扫 **39/39 Play**（`C:\Users\12198\AppData\Local\Temp\opencode\sweep_final.log`）；26.4（778）亦以 `encryption=ModernX25519` 进服成功。
- 20 个无 Mojang 官方映射协议全部使用社区 Yarn 映射无头原版客户端实测进服（`outcome=Play ok=true`，`mapping="community-yarn"`，矩阵标注 `headless=Play[community-yarn]`）：
  - 映射源：Legacy Fabric Yarn `+build.604`（1.7.2、1.7.10、1.8、1.9.4、1.10.2、1.11.2、1.12.2、1.13.2）、Fabric Yarn（1.14+build.21、1.14.1+build.10、1.14.2+build.7、1.14.3+build.13），1.13/1.13.1/1.14 辅以 Forge `mcp_config` 精确类名；1.9/1.9.1/1.9.2/1.9.3 无精确 Yarn，回退 1.9.4+build.604 并辅以结构发现与原版注册表 ID。
  - `build_flat_tiny.py` 生成扁平化社区映射（所有类映射到 `net/minecraft/community/<uniqueSimpleName>`），消除 Yarn 跨包拆分引发的 `VerifyError`/`IllegalAccessError`，无需 `-Xverify:none`；TinyRemapper 产出 `build/community-libs/<V>/flat-named-<V>.jar` 与 `flat-index-<V>.properties`。准备脚本已落仓：`headless_client/tools/community/prepare.ps1`。
  - `HeadlessVanillaClientCommunity.java` 纯反射驱动加载原版 `ClientConnection`/`NetworkState`/包 codec，覆盖 Status/Login(RSA-AES)/压缩/Play，1.7.x 队列 `tick()` 守护线程，按描述符/参数类型发现与逻辑名索引翻译，不调用 `Bootstrap.initialize()`。
  - 20 个代表版本逐版 `--headless-version <V> --headless-self-test --mode login` 全扫 **20/20 Play**（`C:\Users\12198\AppData\Local\Temp\opencode\sweep_community_final.log`）。

## 缺陷修复与证据

- 1.18.2（758）：`CODEC_118_NBT` / `DIM_118_NBT` 补齐 `min_y=-64`、`height=384`、`logical_height=384`，`infiniburn="#minecraft:infiniburn_overworld"`（1.18.2 `TagKey.hashedCodec` 要求 `#` 前缀）。
- 1.17（755/756）：新增 `CODEC_117_NBT`(823 B)/`DIM_117_NBT`(293 B)，`min_y=0`、`height=256`、`logical_height=256`，`infiniburn` 仍无 `#` 前缀。
- 1.9.1（108）G3/G4 边界：由社区无头客户端实测定位 `WorldEventS2CPacket.a` 读 `readInt()`，服务端 `protocol_legacy_play.rs` 起点由 109 改为 108，1.9（107）保持 i8 dimension；同步 `crates/status/qexed_translate/tests/protocol_legacy_play.rs` 与 `crates/status/qexed_door/tests/common/mod.rs` golden。
- 1.16/1.16.1/1.18/1.19/1.19.1/1.19.2/1.19.4/1.20.1 的 Join Game 注册表 NBT 由对应版本官方 codec 生成 `assets/codec/<V>.nbt` 并接入 `protocol_legacy_play.rs`，同步 `qexed_door` 与 `qexed_translate` golden 测试。
- 772（1.21.7/1.21.8）配置阶段 `data/772/registries.json` 中 `minecraft:dimension` 三条 NBT 多出 2 字节根前缀（`0a0000` → `0a`），已修正并同步 `tests/protocol_legacy.rs` 快照指纹。
- 1.20.5/1.20.6 Mode B 回退 `GameProtocols.CLIENTBOUND`/`SERVERBOUND`；1.20.2/1.20.3 Mode C 先发 `ServerboundLoginAcknowledgedPacket` 再切 `CONFIGURATION`。

## 全量验证证据

- `cargo check --workspace --all-targets` → `CHECK_EXIT=0`
- `cargo test --workspace` → `TEST_EXIT=0`（0 failed；含新增 2 个社区无头客户端集成测试与扩展并行矩阵回归）
- `cargo build -p qexed_door --bin qexed_door -p qexed_protocol_test --bin qexed_protocol_test` → `BUILD_EXIT=0`
- `--all-versions-parallel --jobs 8` → `MATRIX_EXIT=0 ELAPSED_SEC=75.4`，`parallel-matrix: 54/54 passed (jobs=8, elapsed=74939ms, mapped-headless=54, official=34, community=20, no-headless=0)`（`C:\Users\12198\AppData\Local\Temp\opencode\matrix_final_m7.log`），oracle 诊断默认关闭（`--matrix-oracle` 可开启）。
- 文档同步：`crates/protocol/qexed_protocol_test/README.md`、根目录 `readme.md`、`.opencode/context.md`、`.opencode/todo.md`；`.opencode/sync-issues.md` 与 `.opencode/verification-checklist.md` 不存在。

## 阻塞与限制

- 外部凭据阻塞：无。
- 1.7.2–1.14.3 无 Mojang 官方映射，已按用户要求使用社区 Yarn 映射无头原版客户端覆盖并明确标注 `community-yarn`；1.9/1.9.1/1.9.2 无精确 Yarn 映射，使用 1.9.4 回退 + 结构发现 + 服务端 G4 边界修正，仍为真实原版混淆客户端解码。
- 离线测试跳过 Mojang 外网会话校验，在线分支由 `MockVerifier` 覆盖。

## M21（可选世界生成插件：GPL 独立进程 + MIT 通用进程插件加载器）

- 插件仓库 `E:\code\qexed-pumpkin-worldgen` 提交 `05fe291` 已推送 `origin/main`（`git@github.com:qexed/qexed-pumpkin-worldgen.git`）；新增 `plugin/plugin.toml`、`install.ps1` 与 README 更新待提交。
- qexed 侧删除 `crates/plugin/qexed_world_pumpkin_bridge` 及其在 workspace / `qexed_server` 的依赖与条件注册；`qexed_server` 恢复为与 `e90e570c2` 一致，不再包含任何 Pumpkin 相关代码或环境变量。
- 新增通用外部进程插件机制：`PluginRuntime::Process`（要求非空 `entry`）、`qexed_plugin::process`（`ProcessLoader` / `ProcessChunkPlugin` / `ProcessChunkSource` 帧协议客户端）、`PluginManager::new` 默认注册 `ProcessLoader`；放入 `plugins/<dir>/plugin.toml`（`runtime = "process"`）与可执行文件即可被自动发现并切换区块源，禁用/清理时回退原版并关闭子进程。
- 验证：`cargo test -p qexed_kernel -p qexed_plugin -p qexed_world_plugin` 全通过（`process_plugin.rs` 3 passed；`vanilla_world.rs` 4 passed，含真实 release 二进制经插件目录切换引擎、禁用回退原版）；`cargo check --workspace --all-targets`=0；`cargo test --workspace`=0（131 套件 0 failed，`workspace_test_m21_process_final.log`）；进程插件模式下真实 26.4.1 无头客户端 `play_break_place` 1 passed（18.94s，`leftover=0`）；`install.ps1` + `qexed_server` smoke `discovered=3 enabled=3 failed=0`、listening、`leftover=0`。
- 推送状态：qexed 提交 `07aaf998f` 已创建、插件仓库提交 `5246ff7` 已创建；`git push` 当前因 SSH 连接被重置（`198.18.0.60:443` / `198.18.0.61:22`）受阻，待网络恢复后重试 `origin r1` / `origin main`。
- 已知限制：Full 阶段 3×3 生成单块开销高于默认原版优化引擎；未做区块缓存/批量流水线/跨进程持久化；当前进程插件协议仅覆盖区块源能力；HTTPS 推送重置，已改用 SSH remote 推送成功。

## M22（对比 v4 补齐 Play 基础玩法：聊天/命令、背包/物品/挖掘、生存/持久化）

- `PlayWorld` 改为按玩家 UUID 的 `PlayerSession`（保留 nil UUID 兼容包装；新增 `spawn_frames_for`/`poll_ready_for`/`handle_inbound_for`/`on_tick_for`/`update_center_for`/`on_exit`/`with_save_dir`）；后台区块队列 `(Uuid, coord)` 按玩家入队/下发；`PlayHooks::on_play_exit_profile` 经 `qexed_play`/`HookRegistry`/`ServerHooks`/`PlayWorldHooks` 逐层转发。
- 默认创造模式保持 `player_action` 0/3 即时破坏（既有 `play_world.rs`/`chunk_streaming.rs`/真实客户端 `play_break_place` 零回归）；`/gamemode survival` 后进入计时挖掘、掉落与生存；`use_item_on` 按选中槽放置、生存消耗。
- 新增 `src/player.rs`（`GameMode`/`ItemStack`/`Inventory`/`SurvivalState`/`PendingDig`/硬度与掉落/玩家 NBT）、`src/commands.rs`（`/help /list /version /plugins /seed /spawn /gamemode|/gm /tp|/teleport /give /time /kill /clear /xp|/experience`）；`src/codec.rs` 补齐 779 新包（含 `write_varlong`、`set_time` ClockNetworkState、`set_experience` f32+VarInt+VarInt、`containers_set_*`、`respawn` 等）；`src/nbt_chunk.rs` 实现 `ChunkData::to_nbt`/`to_nbt_bytes`；`src/registry.rs` 新增 `biome_name`。
- 聊天：`system_chat` 回显 + 其他玩家 tick 广播；死亡 `player_combat_kill`、`client_command(0)` 重生 `respawn`；生存生命/饥饿/饱和/自然回复/摔落(y−3)/虚空伤害经 `set_health` 同步；`/xp` 与经验表；时间每 25 tick 推进 20 tick 并同步 overworld clock。
- 持久化（仅显式存档目录启用）：`<save>/playerdata/<uuid>.dat`（入服/周期/退出保存）+ `<save>/region/r.x.z.mca`（脏区块写回、`chunk()` 读盘优先）；`qexed_server` 规则 `QEXED_PLAY_SAVE_DIR` → `QEXED_SAVE_DIR` → 显式 `QEXED_ROOT/world`，否则纯内存，避免污染测试/工作目录。
- 修复 `qexed_world::region::{read_chunk,write_chunk}`：旧实现把位置/扇区数/时间戳表索引写错导致 `.mca` 头损坏，现按 Anvil 2 KiB 头 4B 对齐，并新增 `region_roundtrip_returns_original_nbt_bytes` 单测。
- 验证：`cargo test -p qexed_play_world`（lib 20 + `chunk_streaming` 2 + `play_world` 2 + `m22_gameplay` 3 全 passed）；`cargo test -p qexed_world --lib region_roundtrip` 1 passed；`cargo check --workspace --all-targets` 无 error；`cargo test --workspace` 132 `test result: ok`、0 failed（含 `play_break_place` 3 passed 与进程插件二进制测试，日志 `%TEMP%\opencode\qexed_test_workspace.log`）；`VerifyPlayPacket` 对 M22 导出帧 `VERIFIED_ALL:41`；`qexed_bench all --strict` 8 项 `STRICT_OK`（`%TEMP%\opencode\bench_m22_final.log`）。
- 已知简化/限制：仅生存模式放置消耗物品；`player_action` 4/5 丢弃未回 `block_changed_ack`；死亡消息为字面量 `"<name> died"`；放置仅允许空气目标；仅 `/kill` 或坠落/虚空伤害致死；`ClientboundSetTimePacket.STREAM_CODEC` 需 `world_clock` 注册表，`VerifyPlayPacket` 未直接解码该包，改用官方基准字节样本校准；合成/熔炉/红石/实体/WASM 插件/多世界留后续里程碑。
- M22 推送状态（2026-12-25）：qexed 提交 `6a44df22b` 已推送至 `origin/r1`（同时补推此前 3 个本地提交 `07aaf998f`/`b73485f7b`/`3261678f8`）；GPL 插件仓库 `5246ff7` 已推送至 `origin/main`。工作树干净。

## M23（插件与内核层多世界，维度感知 ChunkSource + 自定义同步世界）

- 内核：新增 `qexed_kernel::world`（`WorldDescriptor`/`WorldChunkMode`/`WorldSource`）；`ChunkSource` 增加默认方法 `generate_chunk_in`/`generate_chunks_in`/`worlds`/`supports_dimension`，旧引擎零改动。
- Core SDK：`register_world`/`unregister_world`/`registered_worlds`/`world_source`/`worlds`/`world`/`supports_dimension`/`generate_chunk_in`/`generate_chunks_in`/`load_chunk`/`save_chunk`/`unload_chunk`；自定义同步世界优先于区块引擎，归属插件在 `remove_plugin`/`clear_runtime` 清理；`CoreError::InvalidWorld` 拒绝空维度、重复维度与 `Asynchronous` 描述符。
- 原版：`VanillaChunkSource` 按维度惰性缓存 `World<'static>`（共享数据包与密度函数），声明 overworld/the_nether/the_end 描述；`ProcessChunkSource::generate_chunk_in` 按请求维度发送 `GenerateChunk` 帧（协议 v1 不变）。
- 验证：`cargo test -p qexed_kernel` 20 passed；`cargo test -p qexed_sdk_core` 11+4 passed；`cargo test -p qexed_world_plugin`（真实进程插件二进制）5 passed；`cargo check --workspace --all-targets` 无 error；`cargo test --workspace` 132 套件 0 failed；`qexed_bench all --strict` 8 项 `STRICT_OK`。
- 提交/推送：代码 `e7b4eee97` + 文档 `8b9b5c4f9` 均已推送 `origin/r1`，工作树干净。
- 限制：Play 层多世界（登录维度、`respawn` 参数化、维度区块键/存档布局/玩家 Dimension、传送门/切维度命令）尚未实现；下界地形约 0.92% 方块差异待对齐；自定义世界尚未接入 Play 会话。
- 当前状态（2026-12-25）：M23 全部完成并验证，无未完成 TODO、无阻塞；下一步候选 M24 Play 层多世界。

## M24（创建临时世界，2026-12-25）

- 内核：`WorldPersistence::{Persistent,Temporary}`、`WorldDescriptor::temporary`、`WorldCreateRequest`（`custom`/`temporary`/`generated_from`/`with_source`）。
- SDK：`EngineHub::create_world` + `CoreSdk::create_world`/`create_temporary_world`/`delete_world`/`reset_temporary_world`；临时世界可无 `WorldSource`，生成走区块引擎（`generator_dimension`，缺省世界维度），区块保存仅驻留宿主内存，删除/卸载/插件清理时丢弃；持久世界缺源、异步模式、重复维度、非临时描述符等返回 `CoreError::InvalidWorld`；`supports_dimension` 覆盖临时世界。
- 验证：kernel 21 passed、sdk_core 11+5 passed、workspace 132 套件 0 failed、bench 8 项 `STRICT_OK`。代码 `7c95c2001` 已推送 `origin/r1`。
- 状态：全部完成，无未完成 TODO、无阻塞；下一步候选 M25 Play 层多世界或下界表面特征对齐。

## M25（进程插件通用调用协议 + 插件调用性能门禁，2026-12-25）

- 远程服务：`qexed_sdk_core::remote::RemoteService`（call/notify/methods）+ `CoreSdk::register_remote_service`/`unregister_remote_service`/`registered_remote_services`/`remote_service`/`remote_methods`/`call_remote`/`notify_remote`；`remove_plugin`/`clear_runtime` 清理；拒绝空名/重复名（`CoreError::InvalidRemoteService`）；仅冷路径，禁止逐实体/方块热路径。
- 进程协议扩展（version 仍为 1，向后兼容）：`OP_DESCRIBE=4`（方法列表 `u16 count + (u16 len + method)*`）、`OP_CALL=5`（`u16 method_len + method + payload`）、`OP_NOTIFY=6`（`u16 event_len + event + payload`）；旧 v1 插件未知 op 返回错误即视为不支持。`ProcessChunkSource::describe/call/notify` + 实现 `RemoteService`；`ProcessChunkPlugin` 以插件 id 注册远程服务。
- 测试：`tests/process_call.rs`（fixture bin `qexed-test-process-plugin`，真实子进程）；`core_sdk` 新增 `facade_remote_service_routing_and_cleanup`；真实 v1 外部进程兼容（`qexed_world_plugin` 5 passed）。
- 性能：`CoreSdk::generate_chunk_in(s)` 单次读锁路由；`qexed_bench` 新增 `plugin-call`/`plugin-call-sdk`/`plugin-call-require` ≈ 3.1 / 40.8 / 52.7 ns/call（p99 ≤ 1µs STRICT_OK）；全量 133 套件 0 failed、11 项 STRICT_OK。
- 提交：代码 `b1478dbc1` + 文档提交，推送 `origin/r1`。限制：进程协议串行、无超时/取消/并发流水线、无 plugin→host 主动推送；下一步候选 M26 接入实时 Play tick 或 Play 层多世界。

## M26（实时 tick 驱动 + 进程推送/超时，2026-12-25）

- 实时 tick：`TickEvent`/`run_live_tick`/`scheduler_tick`；`PluginManager::run_tick/tick`；`qexed_server` 按 `QEXED_TICK_INTERVAL_MS`（默认 50，<=0 关闭）全局驱动并发布 TickEvent；`qexed.example` Status 暴露 `server_ticks`。测试：kernel 22、plugin live_tick 1、plugin_example 2、real server `tests/live_tick.rs` 2。
- 进程插件：`STATUS_PUSH=255` 主动推送帧 + `ProcessChunkSource::set_event_handler`（释放锁分发）/`ProcessPluginEvent` 转发内核总线；请求超时默认 30s（`with_timeout`/`QEXED_PROCESS_TIMEOUT_MS`），超时杀进程重启并清方法缓存；fixture `pid`/`hang`/`emit_push`；`process_call` 6 passed；真实 v1 外部进程 `qexed_world_plugin` 5 passed。
- 验证：`cargo check --workspace --all-targets` 无 error、`cargo test --workspace` 135 套件 0 failed、`qexed_bench all --strict` 11 项 STRICT_OK。代码提交 `5367da564` 已推送 `origin/r1`。
- 状态：M26 完成；继续 M27 Play 层多世界（进行中）。

## M27（Play 层多世界，2026-12-25）

- `qexed_play_world`：`dimension` 模块（别名/类型 ID/原版目录）；会话维度 + NBT `Dimension`；按维度区块缓存/后台队列/就绪流/`chunk_in`、`get_block_in`、`set_block_in`、`spawn_y_in`；`respawn_payload_in`；`spawn_frames_for` 保存维度附加 respawn；`switch_dimension_for`；`/dimension` 命令；同维度广播隔离。
- 测试：lib 22 + `multiworld` 2 + 既有 7 全绿；workspace 136 套件 0 failed；`qexed_bench all --strict` 11 项 STRICT_OK。代码提交 `799e0cfd3`。
- 状态：M27 完成；M25–M27 全部验证通过，无阻塞、无未完成 TODO。
## PR #37（2026-12-25）

- 已合并 `upstream/r1`（`900031b11`，内容与分支历史 `ff0ee568a` 树一致），46 个 add/add 冲突按本分支 M27 解决，合并提交 `40c49820f` 的树与 `147e96c7a` 完全一致并已推送 `origin/r1`。
- 已创建 PR https://github.com/qexed/qexed/pull/37（base `r1`，head `Inotart:r1`），状态 OPEN、MERGEABLE、96 个变更文件。

## M28（服务端主 MC 版本插件化 + 26.4.1 Play 逻辑独立插件，2026-12-26）

- `qexed_protocol::version`：运行时协议目录（唯一数据源 `qexed_packet_id_table`）：`MIN_PROTOCOL=4`/`MAX_PROTOCOL=779`/`PROTOCOL_COUNT=54`/`DEFAULT_PRIMARY_PROTOCOL=779`、`supported_protocols`/`allowed_primary_protocols`/`is_supported_protocol`/`game_version_of_protocol`/`versions_of_protocol`/`resolve_protocol`；`ServerVersion` 共享句柄（默认 779 未显式覆盖；`set_primary`/`set_primary_version` 校验受支持，非法返回 `VersionError::{UnsupportedProtocol,UnknownVersion}` 且不改值；`clear` 恢复默认）。
- `qexed_sdk_core`：`CoreSdk::{server_version,primary_protocol,primary_game_version,primary_protocol_is_explicit,primary_protocol_owner,set_primary_protocol,set_primary_game_version,reset_primary_protocol,supported_protocols,is_protocol_supported,resolve_protocol}`；`CoreError::{UnsupportedProtocol,UnknownMinecraftVersion}`；按插件归属，`remove_plugin`/`clear_runtime` 回滚到 779；`PluginManager::new` 注册 `ServerVersion` 内核服务。
- `qexed_status`：`ServerSettings.server_version: Arc<ServerVersion>`；默认按客户端协议回显，显式覆盖后 Status 报告主版本名/协议号；`qexed_server` 共享同一句柄。
- 新 T0 插件 `crates/plugin/qexed_play_plugin`（`qexed.play.26_4_1`）：包装 `qexed_play_world::{PlayWorld,PlayWorldHooks}`，`PrimaryProtocolGate` 仅在主版本 779 激活；`on_cleanup` 移除钩子并回滚主版本。`qexed_server` 移除 `ServerHooks` 硬绑定与 `qexed_play_world` 依赖，改为内建注册并直接用 `manager.hooks()`；缺失时退化到 `qexed_play` 最小 Play 基线。
- 验证：`qexed_protocol` lib 5 passed；`qexed_sdk_core` 11+6 passed；`qexed_status` `status_hooks` 4 passed；`qexed_play_plugin` 6 passed；`qexed_server` `play_break_place` 3 + `live_tick` 2 passed；`cargo check --workspace --all-targets` 无 error；`cargo test --workspace`（带 `QEXED_TEST_PROCESS_CHUNK_BIN`）139 套件 0 failed（`%TEMP%\opencode\m28_workspace_tests.log`）；`qexed_bench all --strict` 11 项 `STRICT_OK`（`%TEMP%\opencode\m28_bench.log`）。
- 状态：M28 完成；无未完成 TODO、无阻塞；PR #37 仍 OPEN/MERGEABLE，后续推送 `origin/r1` 自动包含。

## M29（进行中：浅屿闲游 Paper 26.3 兼容底座，2026-12-26）

- 目标：替换 `E:\浅屿闲游` 的 `lobby`/`dungeon`/`rpg1`/`contract`/`bossgame` 为 qexed，保留 `proxy`（Velocity + Geyser）与 `sv1`/`sv2`；测试对齐 Paper 26.3（protocol 777）。
- 已确认：Paper 26.3=777；`joined-26.3.jar` 已存在可用于真实 26.3 无头客户端；5 服端口/RCON/level-name、Velocity modern forwarding/`bungee-plugin-message-channel=true` 已核对。
- 方案：复用 777↔779 转译链；M29 顺序为（1）`PlayWorldHooks` 对 777 家族启用 + 26.3 端到端测试；（2）`server.properties` 加载 + `Done (xs)!` 日志 + RCON；（3）Velocity modern forwarding 与插件消息 `/server`。确认底座后再改浅屿闲游部署并保留 Paper 回滚副本。
- 状态：M29 全部完成（T29.1/T29.2/T29.3）。T29.1：`supports_native_world(764..=779)` 门控 + 真实官方映射 26.3 无头客户端 `PlayReady` E2E（`play_26_3` 1 passed）。T29.2：`qexed_properties` 5 passed、`qexed_rcon` 3 lib + 3 TCP、`qexed_sdk_core` 命令注册表 + `qexed_plugin` 在线玩家表、`qexed_server` bin 11 + `paper_config_rcon` 2 passed；真实进程 + `mc_rcon.py`（version/plugins/tps/list/错误密码）冒烟符合预期。T29.3：`qexed_login::velocity`（version 1/4 解析 + HMAC-SHA256 验签 + 属性上限）+ 登录三流程无损接入 + 4 集成测试；`qexed_server` `config/paper-global.yml` `proxies.velocity.*` 解析与环境变量覆盖（不记录 secret）；真实 26.3 子进程 E2E `velocity_forwarding` 1 passed（合法转发档案透传 + 无转发统一断开文案）；`qexed_play_world` 779 `custom_payload` codec/`/server` 命令/世界回复；`qexed_translate` 对 777 透传与 `ProtocolStep340`/`ProtocolStepLegacyPlay` 旧协议通道投影测试。
- 全量验证：`cargo check --workspace --all-targets` 无 error；`cargo test --workspace`（带 `QEXED_TEST_PROCESS_CHUNK_BIN`）148 套件 0 failed（`%TEMP%\opencode\m29_workspace_tests.log`）；`qexed_bench all --strict` 11 项 `STRICT_OK`（`%TEMP%\opencode\m29_bench.log`）；设计文档 §33 已同步。
- 未验证/推断：`velocity:player_info` 登录期查询时机与 `message_id=0` 基于 Paper/Velocity 语义推断，尚未与真实 Velocity 代理联调（留待 M30）；`E:\浅屿闲游` 部署尚未修改。
- 提交：代码提交与文档提交分别推送 `origin/r1`（不 force push），PR #37 自动包含。


## M30（进行中：764..777 协议投影 + 浅屿闲游切换，2026-12-26）

- T30.1 完成：`crates/plugin/qexed_server/tests/velocity_proxy.rs`（真实 Velocity 3.5 + 临时 qexed 后端 + 775 无头客户端 + RCON `list`）1 passed；`project_light_data_masks`（≤776 4 masks long[] 投影）与 `protocol_legacy` 13 passed。代码提交 `9b1327500` 已推送 `origin/r1`。
- 下一步：T30.2/T30.3 已完成并推送；T30.4 浅屿闲游备份/切换与插件迁移（尚未开始）。

## M30 T30.2/T30.3（2026-12-26）

- 新增 `src/steps/legacy_mappings.rs`（`OnceLock` 稠密映射缓存：blockstate/items/biomes/blockentities/is_fluid，按 778→目标相邻 diff 链预建 `Vec<i32>`，连接覆盖层优先，确定性 fallback）；`src/steps/legacy_play.rs`（779 Play Clientbound 字段语义投影）。
- `level_chunk_with_light`：x/z + heightmaps（≤769 匿名 NBT Compound，770+ map codec）+ 24 sections（biome 4096→64 降采样 `target[y*16+z*4+x]=src[(y*4)*256+(z*4)*16+x*4]`；≤774 无 fluidCount，775+ 由源 779 流体判定重算；764..=769 long 数组 VarInt 长度前缀；blocks/biomes 按目标调色板策略重编码）+ block entities（未知 kind 丢弃）+ 4 光照掩码（≤776 long[]，777 byte-array 透传）+ sky/block updates 尾段。
- 其余投影：`block_update` state ID；`container_set_content`/`container_set_slot`/`set_cursor_item` ItemStack（764/765 旧 `writeItem` + u8 containerId，766+ 新 codec，768..777 有 cursor item）；`set_time`（764..767 gameTime/dayTime，768..774 加 tickDayTime，775+ 同形）；`set_default_spawn_position`（764..=774 packed i64 + angle f32）；`respawn`（补 seed/isDebug，764/765 维度名，≤774 gameType u8/previousGameType 0xff）；764 `system_chat`/`player_combat_kill` 组件转 JSON 字符串。
- 集成测试发现并修复两处真实缺陷：`component_literal_to_json` 将 NBT TAG_String 的 u16 BE 长度读成小端；764 `player_combat_kill` 的 playerId 为 VarInt 而非固定 4 字节前缀。
- 验证：`cargo test -p qexed_translate` 18 + 11 + lib 5 passed；`cargo check --workspace --all-targets`=0；`cargo test --workspace`（带 `QEXED_TEST_PROCESS_CHUNK_BIN`）149 套件 0 failed（`%TEMP%\opencode\m30_t30_2_workspace.log`）；`qexed_bench all --strict` 11 项 `STRICT_OK`（`%TEMP%\opencode\m30_t30_2_bench.log`）。
- 阻塞（沿用）：真实 26.3/777 客户端直连 Velocity 受 Velocity/ViaVersion 最高协议 775 限制；实际链路 Bedrock→Geyser→Velocity→775→Paper/qexed 后端，须按真实链路验证。

## M30 T30.4（2026-12-26，浅屿闲游 5 服切换）

- 完整回滚副本：`E:\浅屿闲游\.qexed-rollback-20261226-222903`（5 服 3398 文件 / 1.68 GB + `manifest.json` 关键文件 sha256）。
- `stack_ctl.py` 已扩展 `--engine paper|qexed`（PID 文件 `pids.qexed.json`），修复 `alive()` 子串误判（explorer.exe PID 40000 曾被误认为 proxy 存活），`stop` 增加终止轮询/二次 taskkill；仍为唯一启停入口。
- 发现旧 `target/release/qexed_server.exe`（12-25 构建）不识别 `server.properties` 与 `runtime = "process"`；已重建当前源码 release 二进制。
- 5 服 `plugins/qexed-pumpkin-worldgen/` 安装 GPL 世界生成进程插件（无需环境变量、删目录即回退）；5 服全部 `Done (0.6s)!`、`discovered=4 enabled=4 failed=0`，Velocity modern forwarding 启用，端口/RCON 与原 Paper 一致，RCON `plugins` 可见 `qexed.world.pumpkin`。
- 真实链路 E2E：26.1 无头客户端（775）→ Velocity 25566（modern forwarding）→ qexed lobby 20000（777→779 投影）进入 Play，RCON `list` 显示 `QexedProbe26`；Velocity + Geyser 19132（146 custom items）同时就绪。
- 插件迁移报告：`E:\浅屿闲游\test_reports\2026-11-27\qexed_migration_report.md`（144 jar / 57 插件名，B1/B2/B3 分批清单与回滚步骤）。
- 阻塞：144 个 Paper 插件 jar 已迁移 0 个——qexed 无 Bukkit/Paper JVM 桥，当前仅支持 T0 静态 Rust 插件与 `runtime = "process"` 进程插件，详见 `.opencode/sync-issues.md`。

## M30 T30.5（2026-12-27，搬回 qexed_log / 禁用 println! print!）

- 从 `f5c2f8993^:crates/qexed_log` 恢复日志 crate 到 `crates/log/qexed_log`，workspace 新增 `crates/log/*` 与 `qexed_log.path`、workspace deps `chrono`/`colored`。
- `qexed_log::init()` 自动初始化 `QEXED_CONFIG_ROOT`（默认 cwd）全局配置根、读取/生成 `<root>/log.toml`、配置 tklog 异步文件轮转（`./log/qexed.log`）+ 彩色控制台 `log_handler` + `ASYNC_LOG.uselog()`；新增 `stdout_line`/`stdout_write` 供 CLI 结构化数据输出（不加日志前缀）。
- `qexed_server` / `qexed_door` 入口调用 `qexed_log::init().await?`，运行日志改 `log::{info,warn,error}!`；`paper_config_rcon.rs` 的 `Done (Xs)!` 断言改为行内包含（兼容 `[HH:MM:SS] [INFO] [qexed_server]` 前缀）。
- 全仓库 194 处 `println!`/`print!` 清零：CLI/示例 166 处 → `qexed_log::stdout_line`/`stdout_write`（`{line}`/`{msg}` 捕获保持 `format!`）；build.rs 16 处 Cargo 指令 → `rerun_if_changed` + `writeln!(stdout().lock())`；`qexed_packet` 3 个单测 → `assert_eq!` 断言。
- 新增 `crates/log/qexed_log/tests/no_print_macros.rs` 守卫（扫描 `crates/**/*.rs`，排除注释，拒绝 `println!`/`print!`），随 `cargo test --workspace` 执行；`readme.md` 增加日志规范与目录行；`.gitignore` 忽略 `log.toml`。
- 验证：`cargo check --workspace --all-targets`=0；`cargo test --workspace` 152 套件 0 failed（含守卫，日志 `%TEMP%\opencode\qexed_log_workspace_tests2.log`）；`cargo clippy -p qexed_log --all-targets` 无本 crate 警告；`qexed_bench all --strict` 11 项 STRICT_OK（`%TEMP%\opencode\qexed_log_bench.log`）；release 构建 + 冒烟输出 `[INFO] [qexed_server] Done (0.059s)!` 与 `log/qexed.log` 文件均正常。
- 注意：浅屿闲游 5 服当前运行的是旧 release `qexed_server.exe`（运行中文件被占用，未覆盖）；需 `stack_ctl.py stop --engine qexed` 后重建并重启才会启用 qexed_log 文件日志。

## M31 T31.1.3 / M32 并行委派（2026-12-27）
- 已按用户新要求将 T31.1.3 宿主能力实现委派给 Worker 子 Agent（session ses_d4c3dcebdffeoe2jnjPnGf5BEs）：工作树已含 Commander 先前部分修改（bridge.rs/qexed_plugin_api、v4-compat bridge+state、codec 新载荷与探针单测、menus.rs、registry entity_types、world_plugin 自定义维度回退），Worker 继续完成 world.rs 菜单/维度/NPC/实体/BlockStep/UseItemOn/批量方块编辑等及测试，禁止 Commander 再编写代码。
- 已新建并行任务 M32 并委派 general 子 Agent（session ses_d4c3dcebcffeZruZIHrm7ZKmyo）：拉取 https://github.com/Almamu/gtasa-windows-matching（GPL-3.0 仅参考思路）克隆至 E:\code\gtasa-windows-matching，对照分析 qexed 区块/实体引擎并输出 .opencode/docs/gtasa-windows-matching-analysis.md。
- 同时修正本机 OpenCode workbuddy 供应商模型上限：按 http://127.0.0.1:7864/v1/models 实报上限补齐全部 workbuddy models 的 limit（如 deepseek-v4.1-flash 1000000/128000，global:deepseek-v4.1-flash 1000000/393216；备份 opencode.json.bak-20261227）。

## M31 T31.1/T31.4 完成结果与证据（2026-12-27）
- 宿主能力（T31.1.3）：qexed_play_world 新增配置驱动菜单（qexed_menus.toml 窗口 2 开窗/点击/动作）、自定义维度切换与实体/方块批量同步、NpcInteract/UseItemOn/BlockStep/Attack 路由、BossBar/SetPlayersVisible/Transfer/ProxyConnect 等动作；qexed_translate 修复 779 ItemStack 数据组件补丁投影（0/9/11 组件按目标协议映射、旧协议丢弃组件）；qexed_world_plugin 与独立 qexed-pumpkin-worldgen 进程插件对合法 
s:path 自定义维度回退 overworld 生成器，spawn chunk 失败不再 panic。
- 实机证据：26.1 GUI 客户端经 Velocity（后端协议 777）完成中国象棋（菜单→点击槽位→棋盘/32 棋子实体/BossBar→走子与 AI 回走吃子→右键棋子实体选中→/xiangqi leave 回中国象棋大厅→右键 NPC 重开菜单）与井字棋（菜单→开局→3×3 棋盘/BossBar→/tictactoe move→右键棋盘格落子 + AI 回应）；截图/视频见 E:\浅屿闲游\test_reports\2026-11-27\shots\mc_xiangqi_*.png、mc_tictactoe_*.png、mc_xiangqi_demo.mp4；5 服部署新 qexed_server.exe、qexed_v4_compat.exe（29 wasm）与新 qexed-pumpkin-worldgen.exe。
- 全量验证：cargo test --workspace -j 4（带 QEXED_TEST_PROCESS_CHUNK_BIN 与 QEXED_V4_WASM_DIR）155 套件 0 failed（%TEMP%\opencode\m31_workspace_test3.log）；qexed_bench all --strict 11 项 STRICT_OK（%TEMP%\opencode\m31_bench.log）；cargo check --workspace --all-targets 0 error；plugins/v4-compat lib 14 passed/5 ignored、wasm_plugins 2 passed（带 env）且缺 wasm 优雅跳过（无 env）。首次全量测试因 rustc LLVM OOM 损坏 rlib，已 cargo clean -p ... 后重跑通过。
- T31.4 示例仓库：https://github.com/qexed/qexed-example-demo-plugins main  406b97 已推送（31 成员 workspace，29 wasm，根 MITNC 保留，qexed_plugin_sdk/qexed_plugin_api 独立 MIT LICENSE + Cargo license=MIT）；qexed_r1 移除 plugins/v4 并更新引用；qexed-pumpkin-worldgen 源码自定义维度回退修改与 release exe 见其仓库（待同步提交）。
- 遗留风险（不阻断本阶段）：多插件 on-join 各自 Teleport/OpenMenu 导致连续切维度并最终落 PVP 大厅；tictactoe 场景位于 y=-52 地下偏暗（自定义维度回退 overworld 地形）；skyblock 插件 Commands 解码 WARN；Velocity server 名为 lobby 而插件配置 lobby_server="lobby_1"；未实测全部 20 个游戏玩法；T31.2/T31.3（PR）与 S30.4.2（Paper 插件 JVM 桥）仍未完成。

## 最终交付状态（2026-12-27 05:59）
- PR #42: https://github.com/qexed/qexed/pull/42（Inotart 账号创建；Qexed Doc Bot 私钥缺失见 SI-3）；origin/r1 代码 242166ad5 + 文档 71900d9cb（随后文档补充提交）。
- 示例仓库 qexed/qexed-example-demo-plugins 0406b97；qexed/qexed-pumpkin-worldgen 09b9427 + 8ab89cd；5 服 stack_ctl.py start --engine qexed 全部 ready。

## M31 T31.5 实机问题修复（2026-12-27 15:23）
- 自定义维度 void：ChunkData::void + PlayWorld::chunk_in 非原版维度直接 void（保留 .mca 存档优先与持久化）；qexed_world_plugin 自定义维度返回 void NBT；cargo test -p qexed_play_world（lib 41 + chunk_streaming 2 + m22_gameplay 3 + multiworld 3 + play_world 2）与 qexed_world_plugin 5 passed。
- 跨维度 Teleport：新增 switch_dimension_at_for 直接落点目标坐标并下发目标中心区块，无默认出生点 (0,0)/forget；消除井字棋进场 chunk 加载超时路径。
- 编辑区域保护：ExternalAction::RegisterEditRegion + 4-compat 解析推送 + PlayWorld 保存并强制：自定义维度默认只读；玩家破坏/放置被拒时回滚 lock_update + lock_changed_ack；插件写入检查 llow_plugin_write；qexed_play_world 新增 host_tests，4-compat 15 lib passed。
- /help 修复：4-compat dispatch_command 未声明命令直接返回空（宿主回退内置 /help）；PluginManager::plugin_commands 兼容单条/Vec 命令声明；示例仓库 skyblock 按 payload.command 过滤（commit a86b86 已推送 main）；4-compat wasm_plugins 3 passed。
- 部署与实测：新 release server（	31_6 29,001,216B，含 void+Teleport+区域保护）、v4-compat（	31_7 21,219,328B）与 29 wasm 已部署 5 服，stack_ctl start 全部 ready；26.1 GUI 实测 /help 显示 qexed 内置帮助无 Skyblock；/xiangqi 菜单与开局正常（无 Skyblock 文本），象棋棋盘在 void 亮环境下渲染正常；客户端内左键点到棋子触发实体交互正常。
- 注意：command_npc_demo 的 /hub 固定传送到当前维度 y=-53（在 void 场馆会落入虚空），为示例插件自身行为；当前 5 服运行新版本，PR #42 将随提交更新。

## M31 T31.6 实体渲染问题（2026-12-27）
- 现象：中国象棋小游戏实体（插件声明 `minecraft:villager` 等，宿主 `entity_types.tsv` 779 ID 145）经 qexed 翻译层下发 777 客户端后渲染成错误实体（777 表 ID 145 = `wandering_trader` 而非 villager 143），且 `qexed_translate` 未投影 `minecraft:add_entity`（无 entity registry 映射 / movement 字段处理）。
- 核实：`mappings_generated` 777 entities 161 项（villager=143, horse=67, pig=101, cow=30）；778/779 entities 163 项（villager=145, horse=68, pig=103, cow=30）；`Vec3` movement LP 向量自 1.21.9（协议 773）起存在于 779 add_entity payload（零向量 1 字节 0x00），764..772 无。
- 修复方向：`LegacyMappings` 增加 `entities` 稠密表（源 778 entities → 目标协议）；`project_play_clientbound` 增加 `minecraft:add_entity` 投影：重写 id/uuid 后的 type VarInt（mapped entity id），773..777 原样保留 type 之后字节（含 movement），≤772 跳过 24B 坐标后的 LP 向量（0x00 零向量 1 字节；非零 first+second+u32 BE+可选 first&0x04 VarInt）再保留旋转/data。
- 任务已添加至 `todo.md` T31.6，委派子 Agent 实现（src 改动由子 Agent 完成）。

## M31 T31.6 完成（2026-12-27 17:45）
- 根因：qexed_translate 未对 764..777 投影实体包，779 实体 type ID 原样下发给 777 客户端（779 villager=145 → 777 表 145=wandering_trader），且 1.21.9+(773+) add_entity 新增的 movement LP 向量在 764..772 不存在、teleport_entity 在 764..767 与 768+ 布局不同。
- 修复（commit 577d9d81b，PR #47 MERGED，merge commit 9653d8854）：
  - `LegacyMappings.entities`（778 entities 163 项沿 mappings_generated 逐跳 diff 链映射到 764..777；`frostbite→zombie`、`ice_ball→snowball` 等；未知/越界兜底目标协议 armor_stand）；
  - `project_add_entity`：重写 type VarInt；773..777 保留 movement、764..772 移除（支持 0x00 零向量 1B、非零 6B、带 first&0x04 VarInt 扩展 7B）；
  - `project_teleport_entity`：764..767 旧布局 `id+xyz+yRot i8+xRot i8+onGround`（角度按 `(deg*256/360) as i32 as u8`），768..777 原样透传；
  - `set_entity_data`/`remove_entities` 在 764..777 同形（当前发送 index 2/serializer 6 与 index 3/serializer 8，1.20.2–26.4 稳定），无需投影。
  - 范围说明：763 及以下仍走 ProtocolStepLegacyPlay 白名单（只投影 login/player_position/custom_payload，实体包丢弃），未纳入本次。
- 验证：本机 `cargo test -p qexed_translate` 99 passed、`cargo check --workspace --all-targets` 0 error、`cargo clippy --workspace --all-targets -- -D clippy::disallowed_macros` 0 error。
- Docker 测试（按用户要求，不影响 5 服/用户游戏）：镜像 `vsc-qexed_r1-ff230719017560affd326f6e6af43dff38dad8cc3681b9cf7ca7de48c8ef2ea2:latest`（linux/amd64，rustc 1.100.0），挂载 `E:/code/qexed_r1:/workspace:ro` + 独立 volume `qexed_r1_docker_target:/target`、`qexed_r1_docker_cargo:/root/.cargo/registry`，`--cpus 4`；`cargo test -p qexed_translate --locked` 99 passed/0 failed；`cargo clippy -p qexed_translate --all-targets --locked -- -D clippy::disallowed_macros` exit 0（仅既有 warning）。
- 实机：release `qexed_server.exe`（29,008,896B，17:08，含 t31_6 修复）已部署 5 服（lobby pid 27260、rpg1 54048、dungeon 66252、contract 36408、bossgame 61536、proxy 116596；sv1/sv2 paper 15268/87912）；26.1 GUI 经 Velocity `/xiangqi` 实测 32 棋子实体与 `config/plugins/xiangqi/config.toml` 一致：将=villager、士=wandering_trader、象=llama、马=horse、车=cow、炮=goat、兵=pig；证据截图 `E:\浅屿闲游\test_reports\2026-11-27\shots\mc_xiangqi_fixed_entities.png`、`mc_xiangqi_fixed_entities_zoom.jpg`（用户此前截图 `mc_xiangqi_void_before_break.png` 对照错误实体）。
- 用户新增要求：后续测试一律在 Docker 中执行，禁止影响用户打游戏（不得停/启 5 服、不得操控用户客户端窗口）。Commander 自启 probe GUI 客户端（pid 22752）已终止；5 服未再重启，保持运行。
- PR #46（clippy disallowed-macros + 编辑器配置）已合并（1dd2c3ab5）；PR #47 已合并（9653d8854）；upstream/r1 与本地对齐。

## M33 T33.2 第一批（RPG 战斗/事件链）实现与审查（2026-12-27）
- 已完成代码（未提交，待 Docker 验收 + PR）：`crates/plugin/qexed_plugin_api/src/bridge.rs`（`ExternalEvent::PlayerAttack` 扩展目标实体 id/uuid/player、weapon、damage/knockback/fire_ticks + 新 `ExternalAction::EntityAttackResult`，带旧 JSON 兼容测试）、`plugins/v4-compat/src/bridge.rs`（完整构造 `PlayerAttackQuery` 并回传 `EntityAttackResult`，新增单测）、`crates/status/qexed_play_world/src/world.rs`（`EntityRecord.health=20.0`；`EntityAttackResult` 扣血/归零移除并广播 `remove_entities`；`handle_attack_for` 先派发完整 `PlayerAttack` 再保留 `NpcInteract(attack)`；`apply_break` 返回 `BlockBreak` 事件并在释放 `players` 锁后派发；`prepare_survival_sync` 生成 `PlayerDeath` 并在锁外派发，覆盖 on_tick/移动摔落/DamagePlayer//kill；host_tests 注入测试）。
- 子 Agent 自测：`cargo test -p qexed_plugin_api -p qexed_play_world` 54 passed；`cargo check --workspace --all-targets` 0 error；clippy 0 error；v4-compat `cargo test --lib` 16 passed/5 ignored、`--test wasm_plugins` 3 passed。
- 复审发现：`apply_external_actions` 的 `EntityAttackResult` 分支 `return` 会中止后续 actions（cancel/找不到实体时），已发回同一子 Agent 修复并补测试（cancel→后续 SystemMessage 生效；攻击后 SystemMessage；SetBlock+攻击+SystemMessage 不丢动作）。
- 已知限制（第一批范围）：knockback/fire_ticks 仅字段透传不落地（受管实体无速度/燃烧状态）；实体受击/死亡动画与 EntityDeath 掉落留给 P1；玩家/原版生物攻击（无受管实体匹配）暂不派发；v4-compat `SpawnProjectile`/`SendBedrockForm` 仍丢弃。
- 路线图文档：`.opencode/docs/rpg-plugin-capabilities.md`（46 jar/43 自研；G1–G10 能力差距；P0–P3；第一批 5 项：PlayerAttack+实体血量/死亡、BlockBreak/PlayerDeath+MiningSpeed/BlockDrops、KV+属性、物品组件+Title/ActionBar、双向 custom_payload+Docker 基线；pyrpc `floodgate:netease` MessagePack+zlib 通道为客户端 HUD/名牌/任务等观感的关键）。

## M33 T33.2 Docker 验收（2026-12-27）
- Docker 验收通过：`docker run --rm --cpus 4 -v E:/code/qexed_r1:/workspace:ro -v qexed_r1_docker_target:/target -v qexed_r1_docker_cargo:/root/.cargo/registry -e CARGO_TARGET_DIR=/target <vsc-qexed_r1 镜像> cargo test -p qexed_plugin_api -p qexed_play_world --locked` → exit 0；qexed_plugin_api bridge 2 passed；qexed_play_world host_tests 3 passed 等各套件全部通过（不触碰 5 服/桌面）。
- 代码 commit `10e813d73`（feat: route RPG combat events through v4 bridge）已推 origin/r1；本文档随 RPG 第一批 PR 提交（代码/文档分离提交）。
- 下一阶段按用户指令：完善 T1 原生动态库插件运行时（M34，见 todo）。

## M35 长期目标启动（2026-12-27 21:10）
- 用户要求最终完善度对标 Pumpkin/Paper/Folia；已建立 M35 长期路线（T35.1 对标矩阵/路线图、T35.2 运行时分层 T1–T4/Process、T35.3 原版玩法/实体/红石/管理、T35.4 协议/基岩/性能、T35.5 质量/CI/交付）。
- 当前进行：M34 T1 Native 子 Agent 实现中（工作树改动待审查/Docker 验收/PR）；并行启动只读对标分析子 Agent 写 `.opencode/docs/server-parity-roadmap.md`。
- 纪律：每批 Docker/隔离验证、零回归、代码/文档分离提交 PR 合并；不触碰运行中的 5 服与用户游戏窗口；`.opencode` todo/context/status 持续维护。

## M35 T35.1 路线图完成（2026-12-27）
- 已产出 `.opencode/docs/server-parity-roadmap.md`（283 行/51KB），核实本地参考：Pumpkin 稀疏 9 crate + WIT 快照、Paper 26.3 + 1429 patch、Folia 1.21.8 本地源码（`E:\code\codes\地下世界服务器\Folia`：RegionizedServer/TickRegionScheduler/ThreadedRegionizer/RegionizedTaskQueue/FoliaWatchdogThread 等）、v4 参考 `qexed-v4-merge`。
- 关键结论：真正差距 = ①原版玩法纵深（合成/熔炉/附魔/铁砧/酿造/药水/红石/流体/随机刻/方块实体/容器/实体 AI/寻路/掉落/投射物）②插件生态 SI-1（144 jar/57 插件 0 迁移，T3 桥为分叉）③并发规模（Scheduler 6 阶段顺序、PlayWorld 全局锁+同步全量持久化、无 Folia 式区域所有权）；`qexed_bench` 10k/100k 为 Core SDK 切片基准、未接真实 PlayWorld 链路。
- P0 优先：T1 Native 收口（M34 进行中）→ Docker 隔离测试 + PlayWorld 真实基准 → RPG P0 战斗链/custom_payload（M33）→ T31.2 v4 功能还原取舍 → D1 T3 JVM 桥 / D2 T2 主路径决策；阶段 P0 收口 → P1 原版玩法/引擎优化 → P2 插件生态/规模实体 → P3 Folia 式区域并发 → P4 运维/发布。
- 未决风险：SI-1（Bukkit 桥决策）、SI-2（网易基岩未实机验证）、SI-3（PR Bot 凭据）、Folia 区域边界算法细节（标注待核实）、readme.md 中 Plugin-Core/Manager 过期声明。

## M35 T35.1/基准方案补记（2026-12-27）
- 新增 `.opencode/docs/playworld-benchmark-plan.md`（27KB）：盘点现有 `qexed_bench` 11 项 STRICT_OK 属 Core SDK 切片基准；规划真实 PlayWorld 基准（chunk-encode/chunk-stream、block-edit-persist、play-tick/entity-sync、external-bridge；100k 真实熔炉/红石/流体/网络列为后续），建议独立 crate `crates/bench/qexed_bench_playworld`（零改 qexed_server 依赖，MockPacketSink+CoreSdk::register_remote_service 注入桥接）、阈值与 Docker 门禁（`--cpus 4 --memory 4g --network none`，JSON 落盘、CI 独立 job 仅报警）。
- 注意：并行子 Agent B 正在 `crates/plugin/qexed_bench_plugins` 实现首批真实基准，完成后与本文档的 crate 形态/指标对齐或迁移。

## 2026-12-27 22:40 两批 PR 合并与真实基准基线
- PR #50 已合并（merge commit 06c452d7d）：MiningSpeed/BlockDrops 宿主挂接 + `qexed_kernel` Capabilities `**` glob 支持 + native workaround 移除 + v4-compat Cargo.lock 同步；CI no-println/clippy 全绿；期间合并上游 PR #51（readme.md 更新，冲突已解决保留入口表/启动流程 + 仓库结构/插件运行时）。
- PR #52 已合并（merge commit 4948f957a）：真实 PlayWorld 基准 suite `qexed-bench-playworld`（6 场景 chunk-encode/chunk-stream/block-edit-persist/play-tick/entity-sync/external-bridge，计数据分配器/MockPacketSink/MockRemoteService/JSON/strict/PLAYWORLD_BENCH.md）；CI no-println/clippy 全绿。
- Docker release 真实基线（`--cpus 3`，独立 volume `qexed_r1_docker_target_bench`）：chunk-encode p99 0.619ms/119.75 allocs/55,930B；chunk-stream radius=3 p99 7.748ms、radius=4 p99 20.475ms（generated=749==unique）；block-edit-persist 10000 edits p99 2.514/2.595/2.682ms，写放大 3.46x/13.85x/117.22x（100 chunks 突出，P1 优化目标）；play-tick p20 p99 1.537ms/tps 20；entity-sync e1000 p99 7.078ms/duplicates=0；external-bridge 2ms 延迟 p99 2.196ms/475.9 rpc/s。注意：内存 MockSink/MockRemoteService，不含真实 TCP/子进程 IPC/wasmtime，不等同 5 服真服性能。
- 下一步：M35 P1 按基线收紧阈值 + 优化写放大（区域文件增量/脏区块合并）、M33 P0-3..P0-5（KV/属性、物品扩展+真实 Title/ActionBar、双向 custom_payload）、T2-B 进程桥增强（fuel/epoch/EventBatch v2/批量 outbox），再进入 T3 JVM 子进程桥 MVP（需用户确认 U1/U2）。

## 长线任务持续执行：4 条并发工作流（2026-12-27 23:00）
用户明确「你是个长线任务，一直执行，直到结束」；按 M35/M33/T2/T3 路线图默认决策（接受 U1 子进程 JVM 桥、U2 B1→B2→B3 分批/NMS 拒绝）持续推进，不再等待确认：
- W-A（M33 P0-3/4/5）：`qexed_plugin_api/bridge.rs`、`qexed_play_world/{world,player,codec,external_bridge}.rs`、`v4-compat/src/bridge.rs`；实现命名空间 KV+属性、物品扩展+真实 Title/ActionBar、双向 custom_payload（pyrpc 底座）。
- W-B（D2 T2-B）：`plugins/v4-compat/src/**`（除 bridge.rs）；wasmtime fuel/epoch、能力门禁、EventBatch v2 兴趣过滤、热重载。
- W-C（D1 T3-0/T3-1）：新建 `plugins/bukkit-bridge/`、`qexed-bukkit-bridge-tests/`（独立 workspace，零宿主依赖）；子进程 JVM 桥最小 Bukkit API 子集 + Java 测试插件集 + 真实 JVM 子进程往返测试。
- W-D（M35 P1/M32 P0）：`crates/world/qexed_world/src/region.rs`、`crates/plugin/qexed_bench_plugins/**`；区块 `.mca` 写放大优化（PR #52 实测 100 chunks 117x）+ 基准阈值收紧。
文件所有权互不重叠；Docker 独立 volume 分流；不触碰 5 服/用户游戏窗口。每批完成审查/Docker 验收/PR 合并后继续下一批。

## 升级原因与执行状态（2026-12-27 23:10）
- 免费层全面耗尽：OpenCode Free 4 条并发工作流均报 `Free usage limit reached`；WorkBuddy 免费池（`global:hy4flash-free`/`global:deepseek-v4.1-flash`/`global:hy4.1-flash` Lead 与 `Free-WB-HyGlobal` 叶节点）连续报 `all accounts are temporarily unavailable` 或 `Free usage limit reached`（远超免费尝试 ≥2 次）。按 `.opencode/../commander-model-policy.md` 第三优先级升级到 `Expert-Worker`（DeepSeek V4 Pro，高难度实现/编码/调试），仅覆盖当前受阻的 4 个具体批次；后续常规工作回到免费模型。
- 4 条 Expert-Worker 并发工作流已启动（文件所有权互不重叠）：W-A（M33 P0-3/4/5）、W-B（T2-B v4-compat 增强）、W-C（T3 JVM 子进程桥 MVP）、W-D（区块写放大优化+基准收紧）；Docker 独立 volume 分流；不启停 5 服/不动桌面。

## 模型约束更新（2026-12-27 23:15）
- 用户明确要求：**不要使用 deepseek v4 pro**。已中断 3 个 `Expert-Worker`（DeepSeek V4 Pro）会话；4 条工作流全面改用 `workbuddy/global:hy4.1-flash#xhigh`（用户此前指定的 global hy4.1-flash XHigh），通过 subagent 的 `model` 参数显式指定，已成功启动并在跑：W-A（ses_d47d08f3affe8xnApNVxDe1AuW）、W-B（ses_d47d05883ffejLDoDgbqn3PB3p）、W-C（ses_d47d0587fffeJWHE4rn9QBI6VC）、W-D（ses_d47d0587dffeaycYwmVbFwouDQ）。后续所有子 Agent 均不得再使用 `workbuddy/deepseek-v4-pro` / Expert-Worker；免费额度恢复后按免费优先策略回退免费模型。

## 模型统一调整（2026-12-28 00:00）
- 用户要求「子agent 模型统一使用 hy4.1-flash xHigh」；改用 `workbuddy/hy4.1-flash#xhigh`（此前 `global:hy4.1-flash#xhigh` 报 all accounts unavailable），4 条工作流全部重新启动并成功进入后台：W-A ses_d46ddba0fffeFMh87hMOA7040d、W-B ses_d46dd9c7fffewPm91aXPQrnjOB、W-C ses_d46dd7eabffezI77i1ha4uHoE3、W-D ses_d46dd6072ffeWUUN5XKNCoLrNN。绝不使用 deepseek v4 pro。

## 2026-12-28 00:30 下一波并发工作流（PR #54 CI 运行中）
- 本地提交（未推送前已 push origin 并在 PR #54）：13ca04b94 T3 JVM桥MVP、0cd7a6355 T2-B增强、7add37ab0 RPG P0-3/4/5、7b5c6e7df 区块写放大优化、d27487b2c 清零 rustc 警告、66530a448 CI零警告门禁、e82c0d3cb 文档。
- PR #54（https://github.com/qexed/qexed/pull/54）CI 3 job（no-println/clippy/cargo build 零警告）运行中，通过后合并并设置 r1 分支保护要求三检查。
- 下一波 3 条工作流已启动（文件所有权互不重叠，均用 workbuddy/hy4.1-flash#xhigh）：W-E（ses_d46b50be5ffesNeFhYEyVAhjl3）qexed_bukkit_host + B1≥8/12真实jar门禁；W-F（ses_d46b4e56dffe65FQbplKe3y6pS）rpg1 首批5插件等价进程插件 `plugins/rpg1-compat/`；W-G（ses_d46b4bf09ffejBK1AZtOfDZNPs）合成/熔炉/方块实体 NBT 往返。

## 2026-12-28 10:30 批处理完成：PR #55（W-E/W-F/W-G + 编解码统一）
- 清理并提交 4 个代码提交（已推 origin/r1，PR #55 https://github.com/qexed/qexed/pull/55）：
  1. 73676c92a `feat: add crafting, furnace and block entity persistence with 779 packets`（W-G：补全遗漏的 lib.rs 导出、绝对坐标统一、测试夹具、take_result 重算；`container_set_content_window_payload` 与 `container_set_content_payload` 合并）
  2. 9f717ce17 `feat: add T3 bukkit host bridge plugin with real-jar B1 gate`（W-E：qexed_bukkit_host + b1_gate；qexed_hand/src/main.rs 曾被误删已恢复）
  3. 036182b69 `refactor: centralize wire codecs on qexed_packet`（qexed_packet 扩展/边界加固 + network/play/configuration/translate/play_world 去重；qexed_translate 新增 qexed_packet 依赖边；Cargo.lock 已更新）
  4. 1728d386d `feat: add rpg1-compat process plugin for first-batch RPG behaviors`（W-F：plugins/rpg1-compat 首批 5 插件等价实现）
- 验证：本机 `cargo check --workspace --all-targets` 0 error/0 warning；本机 49 套件全绿（qexed_packet 3+8、network 3+15+4+9+7+3、play 5+2、configuration 6+2、translate 14+9+5+4+6+7+5+8+9+21+11、hand 2+2+20、play_world 55+3+2+5+3+3+2、protocol 610 等）；Docker（`--cpus 3`、`qexed_r1_docker_target`、`--locked`）`cargo test -p qexed_packet -p qexed_network -p qexed_play -p qexed_configuration -p qexed_translate -p qexed_play_world -p qexed_bukkit_host` 全绿、clippy `-D clippy::disallowed_macros` 0 error；`qexed_bukkit_host` 10+2；`plugins/rpg1-compat` 26+2+6（本机）；`plugins/bukkit-bridge` `b1_gate` 0/12 VERIFIED（B1 门禁未达，如实记录为缺口）。
- 说明：Docker 容器内 `cargo check` 出现若干 `unused dependency` manifest 警告（crates 未改动，容器 cargo 版本较新），非本次引入；CI 以 windows-latest 零警告门禁为准。
- 注：rpg1-compat 为独立 workspace（plugins/rpg1-compat），不进根 workspace；`plugins/bukkit-bridge/tests/b1_gate.rs` 属 bukkit-bridge 独立 workspace。
