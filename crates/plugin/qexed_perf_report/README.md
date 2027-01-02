# qexed_perf_report / `qexed-perf-report`

Qexed 性能报告生成器：采集真实硬件/内存/核心数与运行时信息，汇总 `playworld_bench` 或用户提供的 JSON 场景结果，并通过跨平台轻量 CPU 采样后端生成真实调用栈火焰图（folded stack + SVG + HTML）。

## 输出内容

1. **硬件与运行环境**：逻辑核心数（`available_parallelism`）、进程亲和核心数、CPU 型号/架构、总内存与进程 RSS/峰值内存（GB）、OS 及版本、`rustc` 版本与 host、构建 profile、报告生成时间（ISO8601 UTC）。
   - Windows：`GlobalMemoryStatusEx` / `GetProcessMemoryInfo(WorkingSetSize, PeakWorkingSetSize)` / `GetProcessAffinityMask` / 注册表 `ProcessorNameString` / `RtlGetVersion`。
   - Linux：`/proc/meminfo` / `/proc/self/status(VmRSS, VmHWM, Cpus_allowed_list)` / `/proc/cpuinfo` / `/etc/os-release`。
   - macOS：`sysctlbyname` / `task_info(MACH_TASK_BASIC_INFO)` / `getrusage(RUSAGE_SELF)`。
   - 不可用字段保持 `null` 并在 `memory_source` 说明口径，不填伪造值。
2. **场景输入规模**：玩家数、区块数、视距、方块编辑数、tick 数、实体数、字节数、帧数、生成/预热区块数、RPC 次数及 `counters` 中其余数值型指标；来源为 `qexed-bench-playworld --json --out` 的 JSONL / JSON 数组 / 单对象或用户自定义 JSON。
3. **延迟、吞吐与门禁**：avg/p50/p95/p99/p999/max/total（ms）、TPS 估算（`min(20, 1000/max(p99,50))` 或 `counters.tps_estimate`）、写放大与 2.0× 门禁、帧数、推导 ops/s、p99 门禁阈值、`invariants_ok` 与是否通过；门禁口径参考 `qexed_bench_plugins/PLAYWORLD_BENCH.md`。
4. **CPU 火焰图**：优先检测离线缓存 `$CARGO_HOME/registry/cache` 中是否存在 `pprof` / `flamegraph` crate；本次实测缓存中两者均不可用，因此使用无新增依赖的轻量采样后端：
   - **Windows x86_64**：`CreateToolhelp32Snapshot` 启动前枚举线程列表 → `GetThreadTimes` 按 CPU 时间增量筛选活跃线程 → `SuspendThread` / `GetThreadContext` / `StackWalk64` 采集原始 PC（每 tick 最多 4 个高增量线程）→ 采样结束后 `SymFromAddrW` 统一解析符号。
   - **Linux / macOS**：`setitimer(ITIMER_PROF)` + `SIGPROF` 中断 CPU 消费线程，信号处理器 `backtrace()` 记录地址，采样结束后 `backtrace_symbols` 解析。
   - **其它平台**：仅阶段打点，报告中明确标注无函数级调用栈采样。
   - 每份样本附加 `phase:<场景名>` 根节点（来自 RAII 阶段打点），聚合生成 folded stack 文本与简易 SVG/HTML 火焰图。
5. **输出格式**：`report.json`（机器可读）、`report.md`、`report.html`（人类可读）、`flamegraph.svg`、`flamegraph.folded`、`flamegraph.html`；运行进程内 bench 时另存 `bench_scenarios.jsonl`。

## 用法

```powershell
# 默认：进程内运行真实 playworld_bench 轻量 chunk-encode 场景（32 区块 × 8 轮）并采样，
# 输出至 reports/perf/
cargo run --offline --locked -p qexed_perf_report --bin qexed-perf-report

# 使用 qexed-bench-playworld 产出的 JSONL 作为场景输入
cargo run --offline --locked -p qexed_perf_report --bin qexed-perf-report -- `
  --input path/to/playworld-baseline.jsonl --out-dir reports/perf

# 进程内运行指定真实场景并采样（便于采集该场景调用栈）
cargo run --offline --locked -p qexed_perf_report --bin qexed-perf-report -- `
  --bench-scenario play-tick --bench-players 1,4 --bench-ticks 120 --profile-hz 100 `
  --out-dir reports/perf

# 仅汇总 JSON，不运行 bench，不生成火焰图
cargo run --offline --locked -p qexed_perf_report --bin qexed-perf-report -- `
  --input path/to/scenarios.json --no-default-bench --out-dir reports/perf
```

CLI 仅通过 `qexed_log::stdout_line` 输出一行 JSON 摘要，通过 `qexed_log::stderr_line` 输出错误；库与插件均不使用 `println` 系宏或 `qexed_log` 直接标准流输出（CLI 位于 `src/bin/qexed-perf-report.rs`，避免进入 `qexed_server` 运行时依赖闭包的 stdout 检查范围）。

## 内置插件与 `/perf` 统计指令

`plugin.toml`（`id = "qexed.perf.report"`、`version = "0.1.0"`、`runtime = "static"`）与 `src/plugin.rs` 提供 `QexedPerfReportPlugin`（`manifest()` / `new()`），保留原有 CLI 二进制：

| 指令 | 行为 |
|---|---|
| `/perf sample [seconds] [hz]` | 后台线程触发**真实进程内采样**（复用 `generate_bounded` / `profiler` / `sampler_backend` / `report`）；`seconds` 默认 `1`，钳制至 `≤2s`，`hz` 默认 `100`，范围 `1..=1000`；立即返回 `request_id` 与 `status: "running"`，不阻塞游戏 tick |
| `/perf status [request_id]` | 查询采样状态、耗时与当前统计快照 |
| `/perf report [request_id]` | 返回最近完成快照（若尚未采样则自动启动一次后台有界采样）；含硬件、场景规模、延迟分位、门禁与报告输出路径 |

全部返回 JSON（含 `action` / `request_id` / `status` / `snapshot` / `limitations`；参数错误返回 `error` 与 `usage`）。

**游戏内统计 API**：`qexed_perf_report::perf_snapshot() -> String`（JSON）与 `perf_snapshot_data() -> PerfSnapshot`（结构化）与 `/perf` 共用同一真实统计路径，可由 PlayWorld 玩家指令与外部事件桥调用；`PerfController` 提供隔离实例与 `handle_command` / `start_sample` / `stop_all`。`on_register` 通过 `CoreSdk::register_server_command` 注册 `/perf`，`ctx.on_cleanup` 与 `on_disable` 注销命令并停止后台采样。报告输出目录默认 `reports/perf`，可用 `QEXED_PERF_REPORT_DIR` 覆盖。

**主会话接线点**：`crates/plugin/qexed_server/src/main.rs` 中 `StaticLoader::register_builtin(QexedPerfReportPlugin::manifest(), || Box::new(QexedPerfReportPlugin::new()))`（需传入 `CoreSdk`，已由 `PluginManager` 提供）；游戏内 `/perf` 可在 PlayWorld 玩家命令处直接调用 `perf_snapshot()`。

## 采样精度与限制（如实说明，报告内同步输出）

- 用户态轻量采样（Windows 线程挂起 + StackWalk64 / Unix ITIMER_PROF + SIGPROF），**不是** `perf`/eBPF/DTrace；不包含内核栈、硬件性能计数器与精确指令级归因。
- 聚合进程内所有 CPU 消费线程样本，不区分单线程 CPU 时间；采样线程与符号解析开销可能轻微扰动被测负载。
- Windows 定时器与调度抖动影响采样间隔；按样本数估算热点占比，不等同于精确 CPU 时间占比。极短负载（<50ms）样本量有限，统计置信度低。
- 符号名依赖 PDB/DWARF；无调试符号时退化为地址帧，内联帧可能合并至调用者。
- Windows 线程列表在采样前一次性枚举，负载期间新建线程不纳入采样；短暂 `SuspendThread` + `StackWalk64` 会轻微扰动目标线程。
- 阶段标签来自显式 instrumented 打点，仅覆盖被测区间；未打点区间标记为 `phase:unphased`。
- 无样本时不生成火焰图文件，并在报告中明确记录；不伪造火焰图。
- 设置环境变量 `QEXED_PERF_DEBUG=1` 可通过 `log::debug!` 输出采样后端诊断行（非 CLI 常规输出）。
- 跨平台符号解析入口唯一命名为 `symbolize(Vec<(String, Vec<u64>)>) -> Vec<(String, Vec<String>)>`；单地址解析统一命名为 `symbolize_addr`，消除 Unix 条件下同名函数解析冲突。

## 生成物与版本控制

`reports/perf/` 为默认输出目录，包含采样报告与火焰图生成物，**不应提交**。本任务未修改根 `.gitignore`；如需长期忽略，请由主会话追加：

```gitignore
/reports/perf/
```

## 验证

```powershell
cargo clippy -p qexed_perf_report --all-targets --offline --locked -- -D warnings
cargo run --offline --locked -p qexed_perf_report --bin qexed-perf-report -- --out-dir <临时目录>
```
