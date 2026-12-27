# `qexed-bench-playworld`：真实 PlayWorld 基准工具

对应 `.opencode/docs/playworld-benchmark-plan.md`（M35 P0-4 / M32 P2-4，路线图 P0-4 / D5）。
二进制位于已属 workspace 成员的 `qexed_bench_plugins` crate，避免改动根 `Cargo.toml`；
`qexed_server` 不依赖该 crate，`cargo tree -p qexed_server` 不含任何基准依赖。

## 场景与口径

| 场景 | 口径 | 覆盖链路 | 关键计数不变量（strict 硬断言） |
|---|---|---|---|
| `chunk-encode` | 直接 codec 调用 | 4 种典型区块（全空气/均质/多调色板/含流体）经 `ChunkData::from_nbt` → `level_chunk_with_light_payload` | 同块重复编码字节完全一致（golden）、含流体样本确实含流体、其余样本无流体 |
| `chunk-stream` | 模拟驱动（真实 `PlayWorld` + `FastChunkSource` + 后台 worker） | 视距 3、1/4 玩家连续跨 100 个区块、`poll_ready_for` | `generated == 去重后的唯一需求区块数`、`sent_chunks_for` 等于视距集合、无超时 |
| `block-edit-persist` | 真实 `.mca` 持久化 | 1/10/100 区块分布 10k 次单方块编辑，退出后重载 `.mca` | 每次编辑生效、重载后所有坐标方块状态一致 |
| `play-tick` | 模拟驱动（真实 `PlayWorld` + `MockPacketSink`） | 1/8/20 玩家 × 600 tick 移动/编辑/广播/生存/时间同步 | 所有玩家 `sent_chunks_for` 等于视距集合、无后台超时 |
| `entity-sync` | 模拟驱动 + 内存 `MockRemoteService`（真实 `EventBatch`/`ActionBatch` JSON 往返） | 20 玩家 × 100/1000 受管实体 `EntityUpsert`/`EntityMove` 广播 | 同 tick 同玩家同实体移动包 ≤1、RPC 次数 == 玩家数 × tick 数 |
| `external-bridge` | 同上，含注入延迟/错误 | 20 玩家 × 200/1000 tick `PlayerTick` 事件 RPC | 未安装时 0 RPC；安装后 RPC 次数 == 玩家数 × tick 数；卸载后 `has_sink()==false` |

**严禁把本工具数据表述为 5 服真服性能**：不含真实 TCP 压缩/加密、慢客户端背压、
子进程管道与 wasmtime 开销；`chunk-encode` 为直接 codec 调用，其余为模拟驱动。
所有时间阈值只是首轮 T0 基线的宽松 smoke 线，P1 优化后再按实测收紧；
计数/行为不变量为硬门禁。

## 命令

```powershell
# Docker 隔离（独立 target volume，不共享其它工作流 volume）
# 注意：镜像内 CARGO_HOME=/usr/local/cargo，配置与 registry 缓存须挂到该目录。
docker volume create qexed_r1_docker_target_bench
docker run --rm --cpus 3 `
  -v "E:/code/qexed_r1:/workspace" `
  -v "C:/Users/12198/.cargo/config.toml:/usr/local/cargo/config.toml:ro" `
  -v "qexed_r1_docker_target_bench:/target" `
  -v "qexed_r1_docker_cargo:/usr/local/cargo/registry" `
  -w /workspace -e CARGO_TARGET_DIR=/target -e QEXED_WORLD_SEED=12345 `
  vsc-qexed_r1-ff230719017560affd326f6e6af43dff38dad8cc3681b9cf7ca7de48c8ef2ea2:latest `
  bash -lc 'cargo build --release -p qexed_bench_plugins --bin qexed-bench-playworld && \
    /target/release/qexed-bench-playworld all --strict --json --out /tmp/playworld-baseline.json'
```

验证命令：

```text
cargo test -p qexed_bench_plugins
cargo clippy -p qexed_bench_plugins --all-targets --no-deps -- -D warnings
cargo check --workspace --all-targets   # 容器内需 -e USERPROFILE=C:\Users\12198
```

单场景示例：

```text
qexed-bench-playworld chunk-encode --count 64 --iterations 100 --strict --json
qexed-bench-playworld chunk-stream --players 1,4 --strict --json
qexed-bench-playworld block-edit-persist --edits 10000 --chunks 1,10,100 --strict --json
qexed-bench-playworld play-tick --players 1,8,20 --ticks 600 --strict --json
qexed-bench-playworld entity-sync --players 20 --entities 100,1000 --ticks 200 --strict --json
qexed-bench-playworld external-bridge --players 20 --ticks 1000 --latency-ms 2 --strict --json
```

## 首轮宽松 smoke 阈值（`--strict`）

| 场景 | 主指标 p99 上限 | 说明 |
|---|---|---|
| `chunk-encode` | 5.0 ms/chunk | 首轮基线，P1 目标 ≥3× 提升 |
| `chunk-stream` | 500 ms/step | 含后台排空等待；去重与视距集合为硬门禁 |
| `block-edit-persist` | 100 ms/edit | 当前同步 NBT + `.mca` 整文件重写；重载一致为硬门禁 |
| `play-tick` | 500 ms/tick | 20 TPS/MSPT ≤50 ms 为 P1/P3 目标，非首轮线 |
| `entity-sync` | 500 ms/tick | 每实体每玩家每 tick 移动包 ≤1 为硬门禁 |
| `external-bridge` | 100 ms + 注入延迟 | 当前同步桥接；P0-4 异步 outbox 后再收紧 |

## 输出口径

每行 JSON 含 `scenario`、`elements`、`ticks`、`avg_ms`、`p50_ms`、`p95_ms`、`p99_ms`、
`p999_ms`、`max_ms`、`total_ms`、`strict_limit_ms`、`pass`、`invariants_ok`、`counters`、
`detail`、`meta`（seed、参数、profile、OS、架构、可用核数、UTC 时间）。
`block-edit-persist` 的写盘字节为每次编辑后 region 文件大小之和（对应 `write_chunk`
整文件重写语义），写放大 = 累计写盘字节 / (edits × 单块 NBT 字节数)。

## 依赖与许可证

仅依赖 workspace 已有 crate；禁止引入 GPL 代码（`plugins/v4-compat`）、`wasmtime` 或新重型依赖。
输出统一经 `qexed_log::stdout_line`，不使用 `println!`/`print!`。
