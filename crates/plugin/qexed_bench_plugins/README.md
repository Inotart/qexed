# qexed_bench_plugins / `qexed-bench-playworld`

真实 `PlayWorld` 链路基准工具（不含真实 TCP 压缩/加密与子进程管道开销）；时间阈值是宽松 smoke 线，不得表述为 5 服真服性能。

## Folia 式多连接并行对照（`--workers N`）

`play-tick` 默认 `--workers 1` 保持原有单线程串行口径；指定 `--workers N` 时按玩家索引轮转分配至 N 个连接 worker 并行调用 `on_tick_for`，帧按玩家原序合并到 `MockPacketSink`。

```bash
qexed-bench-playworld play-tick --players 1000 --ticks 20 --spread --workers 8
```

1000 玩家 × 20 tick、`--spread`（12×12 区块网格）、release 实测（Windows x86_64，32 逻辑核）：

| workers | p50 (ms) | avg (ms) | p99 (ms) | 最慢 tick | `sent_chunks_ok` |
|---|---|---|---|---|---|
| 1 | 22.83 | 42.03 | 276.98 | tick 0 = 276.98ms, tick 10 = 187.62ms | true |
| 4 | 5.96 | 17.71 | 172.92 | tick 0 = 172.92ms, tick 10 = 74.74ms | true |
| 8 | 4.78 | 15.83 | 170.92 | tick 0 = 170.92ms, tick 10 = 58.37ms | true |

结论与未达标项：
- 稳态 p50 从 22.83ms 降至 4.78ms（4.8×）、avg 从 42.03ms 降至 15.83ms（2.65×），单玩家 `on_tick_for` p99 仅 0.95ms。
- **p99 仍未达 10ms 门禁**：tick 0 首批区块流送（约 3,998 帧 `level_chunk_with_light` / 202MB）与 tick 10 移动触发的区块重排被 `PlayWorld::players` 单把 `Mutex` 串行化，导致 8 worker 下加速比受限。下一步需将玩家会话按 UUID 分片为 striped 锁，与既有 8×8 区域锁/16 tick 桶对齐。
