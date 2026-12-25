# qexed-client-agent

真实原版 `net.minecraft.client.main.Main` 进程注入代理（Java 25 / ASM 9.9）。

与 `../headless_client/` 的网络驱动外壳不同，本代理**不替换入口类**：由 PCL 或测试代码启动真正的原版客户端，加一个 `-javaagent` 参数即可挂钩：

```
-javaagent:qexed-client-agent.jar=events=C:\path\events.jsonl,noGui=true,guiMode=window
```

## 注入能力

| 能力 | 目标 | 事件类型 |
|---|---|---|
| 隐藏 GUI | `com.mojang.blaze3d.platform.Window.show()`、`net.minecraft.client.gui.Gui.addInitialScreens(List)` 置空 | `gui_blocked` |
| 窗口探针 | `com.mojang.blaze3d.platform.Window.show()` 不置空时插桩读取 SDL `handle` / `width` / `height` / framebuffer 尺寸 | `window_shown`；noop 抑制时 `window_suppressed` |
| 记录加载状态 | `ClientPacketListener.setClientLoaded(boolean)` | `client_loaded` |
| 拦截全部入站包 | `ClientStatusPacketListener` / `ClientLoginPacketListener` / `ClientConfigurationPacketListener` / `ClientGamePacketListener` / `ClientCommonPacketListener` 及其客户端实现类的 `handle*` | `packet_enter` |
| 捕获包处理异常 | 上述 `handle*` 原方法外包 try/catch(Throwable)，记录后原样抛出 | `packet_error` |
| 监听全部出站包 | `net.minecraft.network.Connection.send(Packet)` | `packet_out` |
| 自动移动加载区块 | `ServerboundPlayerLoadedPacket` 后经 `Minecraft.execute` 在 `LocalPlayer.setPos` 逐块沿 +X 移动，等新区块到达再走下一步 | `auto_walk_step` / `auto_walk_chunk` / `auto_walk_timeout` / `auto_walk_done` / `auto_walk_error` |
| 捕获崩溃 | `net.minecraft.CrashReport.forThrowable` 与线程未捕获异常 | `crash` / `uncaught_exception` |
| 诊断 | 类转换结果、生命周期方法进入（含 `LevelLoadTracker.loadingPacketsReceived`、`ClientPacketListener.notifyPlayerLoaded`） | `transform_ok` / `transform_error` / `method_enter` |

事件以 JSONL 落盘（`{"seq":N,"type":"...","detail":"..."}`），不影响原版登录、资源加载、tick 与协议解码。

`guiMode` 可选：
- `none`（默认，测试与真实进服验证使用）：保留真实窗口与渲染，仅跳过新手引导屏以便 QuickPlay 直连；`Window.show()` 插桩发出 `window_shown`，测试断言 `handle != 0 && width/height > 0` 且 `window_suppressed == 0`；
- `window`：noop `Window.show()` 与初始引导/警告屏，发 `window_suppressed`，适合纯无头协议验证（不能作为「真实窗口进服」证据）；
- `screen`：置空 `Minecraft.setScreen`、`Screen.render`、`GameRenderer.render`；
- 配合 `noGui=false` 可关闭全部注入，仅保留事件监听。

进世界（解除「加载地形中」）判定：`packet_out` 中出现 `ServerboundPlayerLoadedPacket`（或 `method_enter` 出现 `ClientPacketListener.notifyPlayerLoaded`）。26.4.1 客户端只有收到 `ClientboundGameEventPacket(LEVEL_CHUNKS_LOAD_START=13, 0.0F)` 并通过 `LevelLoadTracker` 后才会发该包。

`AgentReport::diagnose()` 根据事件流自动给出可定位根因：窗口被 noop/未创建/句柄为 0、卡在启动资源加载（未连服）、`LEVEL_CHUNKS_LOAD_START(13)` 缺失（并返回实际收到的 `game_event` 类型）、`LevelLoadTracker` 未推进、卡在 `WaitingForPlayerChunk`。测试失败直接输出诊断，而不是笼统断言。Windows 下 SDL/Vulkan 建窗偶发的启动阶段卡死会自动重试一次（协议阶段失败不重试）。

自动移动与 ping 验证：`-javaagent:qexed-client-agent.jar=events=...,guiMode=none,autoWalk=2` 会在进服后自动沿 +X 跨 2 个区块移动，经真实 `LocalPlayer.tick` 发出 `ServerboundMovePlayerPacket`，触发服务端 `SetChunkCacheCenter` / `ForgetLevelChunk` / `LevelChunkWithLight` 流式下发；`walkTimeout=<ms>`（默认 30000）限制每步等待新区块到达的时间。报告中的 `auto_walk_steps` / `auto_walk_done` / `move_player_outs` / `keep_alives_sent` / `keep_alive_acks` / `player_info_updates` 分别覆盖移动发包与 Play 阶段 keepalive 往返及延迟回写。

## 构建

由 `qexed_protocol_test::client_agent::build_client_agent` 调用 `javac`/`jar` 自动构建，并把 `asm-9.9.jar` 打进 agent jar（`-javaagent` 由系统类加载器加载，看不到应用 `-cp`）。

源码：`src/main/java/qexed/agent/ClientAgent.java`。
端到端回归：`crates/plugin/qexed_server/tests/play_break_place.rs::vanilla_26_4_1_real_main_with_agent_enters_play`（进服与窗口探针）与 `vanilla_26_4_1_real_main_auto_walk_streams_chunks_and_keepalive`（自动移动加载/卸载区块与 keepalive/ping），均需 `QEXED_REAL_CLIENT_MC_DIR` 指向含 `assets/` 与 `versions/26.4.1/` 的 `.minecraft` 目录。
