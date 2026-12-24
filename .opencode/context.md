# 关键上下文（M1–M10 全部完成；M8/M9/M10 代码已被外部提交 `5587fe993 推进插件系统` 收录）

- 会话 ID：`ses_d5ddd44d6ffdqs7EFAbRyutnXC`；工作目录：`E:\code\qexed_r1`。
- PR：`qexed/qexed` #36（https://github.com/qexed/qexed/pull/36），`Inotart:r1` → `qexed:r1`，`mergeable=true`（`blocked` 因仓库保护/审核要求，无 CI checks）。冲突已按 ours 解决（upstream #35 与本地 `994877451` 为同一 OpenSSL 移除变更），合并提交 `83267d083`。
- 当前状态：M10（Core SDK v1 + 3 个基准插件）已完成并验证；`.opencode/todo.md` M10 待全勾；`.opencode/status.md` 已更新；`.opencode/docs/plugin-system-design.md` §20 已追加（本轮唯一未提交改动）；`.opencode/sync-issues.md` 与 `.opencode/verification-checklist.md` 不存在；无外部阻塞。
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
