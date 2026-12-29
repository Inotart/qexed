# `qexed-bench-playworld`：真实 PlayWorld 基准工具

对应 `.opencode/docs/playworld-benchmark-plan.md`（M35 P0-4 / M32 P2-4，路线图 P0-4 / D5）。
二进制位于已属 workspace 成员的 `qexed_bench_plugins` crate，避免改动根 `Cargo.toml`；
`qexed_server` 不依赖该 crate，`cargo tree -p qexed_server` 不含任何基准依赖。

## 场景与口径

| 场景 | 口径 | 覆盖链路 | 关键计数不变量（strict 硬断言） |
|---|---|---|---|
| `chunk-encode` | 直接 codec 调用 | 4 种典型区块（全空气/均质/多调色板/含流体）经 `ChunkData::from_nbt` → `level_chunk_with_light_payload` | 同块重复编码字节完全一致（golden）、含流体样本确实含流体、其余样本无流体 |
| `chunk-stream` | 模拟驱动（真实 `PlayWorld` + `FastChunkSource` + 后台 worker） | 视距 3、1/4 玩家连续跨 100 个区块、`poll_ready_for` | `generated == 去重后的唯一需求区块数`、`sent_chunks_for` 等于视距集合、无超时 |
| `block-edit-persist` | 真实 `.mca` 持久化 | 1/10/100 区块分布 10k 次单方块编辑，退出后重载 `.mca` | 每次编辑生效、重载后所有坐标方块状态一致、写放大 ≤2.0×（cached 模式） |
| `play-tick` | 模拟驱动（真实 `PlayWorld` + `MockPacketSink`） | 1/8/20 玩家 × 600 tick 移动/编辑/广播/生存/时间同步 | 所有玩家 `sent_chunks_for` 等于视距集合、无后台超时 |
| `entity-sync` | 模拟驱动 + 内存 `MockRemoteService`（真实 `EventBatch`/`ActionBatch` JSON 往返） | 20 玩家 × 100/1000 受管实体 `EntityUpsert`/`EntityMove` 广播 | 同 tick 同玩家同实体移动包 ≤1、RPC 次数 == 玩家数 × tick 数 |
| `external-bridge` | 同上，含注入延迟/错误 | 20 玩家 × 200/1000 tick `PlayerTick` 事件 RPC | 未安装时 0 RPC；安装后 RPC 次数 == 玩家数 × tick 数；卸载后 `has_sink()==false` |

**严禁把本工具数据表述为 5 服真服性能**：不含真实 TCP 压缩/加密、慢客户端背压、
子进程管道与 wasmtime 开销；`chunk-encode` 为直接 codec 调用，其余为模拟驱动。
所有时间阈值已按 PR #52 首轮 T0 基线收紧，计数/行为不变量、写放大门禁为硬门禁。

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
# 同机对照：使用 PR #52 整文件重写路径（跳过写放大门禁，仅校验行为不变量）
qexed-bench-playworld block-edit-persist --edits 10000 --chunks 1,10,100 --vanilla --strict --json
qexed-bench-playworld play-tick --players 1,8,20 --ticks 600 --strict --json
qexed-bench-playworld entity-sync --players 20 --entities 100,1000 --ticks 200 --strict --json
qexed-bench-playworld external-bridge --players 20 --ticks 1000 --latency-ms 2 --strict --json
```

## 收紧后的 `--strict` 阈值（PR #52 基线 → P1）

| 场景 | 主指标 p99 上限 | 基线 p99（3 核容器） | 说明 |
|---|---|---|---|
| `chunk-encode` | 2.0 ms/chunk | 0.466 ms | 输出逐字节 golden 护栏不变 |
| `chunk-stream` | 50 ms/step | 4.70 / 13.16 ms | 去重与视距集合为硬门禁 |
| `block-edit-persist` | 10 ms/edit | 2.33 / 2.38 / 2.64 ms | `qexed_world::region` 扇区级增量写；重载一致 + 写放大 ≤2.0× 为硬门禁 |
| `play-tick` | 10 ms/tick | 0.005 / 0.399 / 1.280 ms | 1/8/20 玩家；计数与 `sent_chunks` 为硬门禁 |
| `entity-sync` | 20 ms/tick | 0.96 / 8.70 ms | 每实体每玩家每 tick 移动包 ≤1 为硬门禁 |
| `external-bridge` | 10 ms + 注入延迟 | 0.002 ms | RPC 次数 == 玩家数 × tick 数为硬门禁 |

`--vanilla` 仅作用于 `block-edit-persist`：把 `qexed_world::region` 切回原整文件重写路径，
用于同机前后对照；该模式下跳过写放大 ≤2.0× 门禁，其余计数/重载门禁仍生效。

## 输出口径

每行 JSON 含 `scenario`、`elements`、`ticks`、`avg_ms`、`p50_ms`、`p95_ms`、`p99_ms`、
`p999_ms`、`max_ms`、`total_ms`、`strict_limit_ms`、`pass`、`invariants_ok`、`counters`、
`detail`、`meta`（seed、参数、profile、OS、架构、可用核数、UTC 时间）。
`block-edit-persist` 的 `written_bytes` 直接采集 `qexed_world::region::region_write_bytes()`
（真实写盘字节：4KiB 对齐扇区数据 + 头表位置/时间戳 + 文件扩展），
在 `on_exit` 触发异步批持久化刷盘之后采集，涵盖退出前全部标脏区块；
写放大 = `written_bytes / (edits × 单块 NBT 字节数)`；
`written_bytes_estimate` 保留同值以兼容旧消费者。
PR #52 旧口径为「每次编辑后 region 文件大小之和」（对应 `--vanilla` 整文件重写语义）。

## 基线对照（Docker `--cpus 3`，release，`edits=10000`，`QEXED_WORLD_SEED=12345`）

`qexed-bench-playworld block-edit-persist --strict --json`（PR #52 基线 vs 扇区级增量写）：

| chunks | 基线写放大 | 优化后写放大 | 基线累计写盘 | 优化后累计写盘 | 基线 p99 | 优化后 p99 | 下降倍数 |
|---|---|---|---|---|---|---|---|
| 1 | 3.46× | 1.16× | 122,880,000 B | 41,052,288 B | 2.245 ms | 2.419 ms | 2.99× |
| 10 | 13.85× | 1.16× | 491,335,680 B | 41,089,152 B | 2.112 ms | 2.296 ms | 11.96× |
| 100 | 117.22× | 1.17× | 4,157,644,800 B | 41,457,792 B | 2.602 ms | 2.302 ms | 100.33× |

同机 `--vanilla` 复测写放大为 3.4643× / 13.8521× / 117.2158×，与 PR #52 完全吻合，
证明前后口径一致、增益来自 `qexed_world::region` 的扇区级增量写。
p99 基本持平（约 1.9–2.4 ms）是因为单次编辑仍同步触发全量 `ChunkData::to_nbt_bytes`
编码与扇区写盘；后续引入异步批持久化后已显著下降（见下节）。

### 异步批持久化对照（本机 debug，`edits=10000`，非 Docker release）

`PlayWorld` 将方块编辑标脏，由每 20 tick / `on_exit` / `Drop` 批量刷盘，
同区块多次编辑只写一次；本机 debug 对照：

| chunks | 扇区级增量写 p99 | 异步批持久化 p99 | 扇区级写放大 | 异步批写放大 |
|---|---|---|---|---|
| 1 | ~2.42 ms | 0.51 ms | 1.16× | 0.000× |
| 10 | ~2.30 ms | 0.57 ms | 1.16× | 0.003× |
| 100 | ~2.30 ms | 0.99 ms | 1.17× | 0.023× |

注：异步语义下编辑在落盘前仅存在内存缓存与 `.mca` 标脏集合，
需要确定性落盘时调用 `PlayWorld::flush_dirty_chunks()`，`on_exit` 与 `Drop` 会自动刷盘；
与 Docker release 基线不可直接横比（profile/CPU 不同）。

全场景 `qexed-bench-playworld all --strict --json` 12 项 `STRICT_OK`，收紧后阈值实测余量：
`chunk-encode` p99 0.467 ms ≤2.0、`chunk-stream` 4.34/9.82 ms ≤50、
`block-edit-persist` 1.86/1.90/1.86 ms ≤10 且写放大 ≤2.0×、
`play-tick` 0.002/0.367/1.020 ms ≤10、`entity-sync` 0.888/5.143 ms ≤20、
`external-bridge` 0.0017 ms ≤10。

## 依赖与许可证

仅依赖 workspace 已有 crate；禁止引入 GPL 代码（`plugins/v4-compat`）、`wasmtime` 或新重型依赖。
输出统一经 `qexed_log::stdout_line`，不使用 `println!`/`print!`。
