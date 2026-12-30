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
| 1 | 22.83 → 26.11 | 42.03 → 43.35 | 276.98 → 285.20 | tick 0 = 285.20ms, tick 10 = 191.64ms | true |
| 4 | 5.96 → 5.22 | 17.71 → 15.08 | 172.92 → 156.05 | tick 0 = 156.05ms, tick 10 = 58.19ms | true |
| 8 | 4.78 → 3.85 | 15.83 → 13.50 | 170.92 → 155.77 | tick 0 = 155.77ms, tick 10 = 44.41ms | true |

（箭头为 `PlayerTable` 16 路分片前后对照；两项均为 release 实测。）

结论与未达标项：
- 8 workers 稳态 p50 3.85ms（< 10ms）、avg 13.50ms；`PlayerTable` 分片消除了 `players` 全局锁争用，tick 10 从 58.37ms 降至 44.41ms，单玩家 `on_tick_for` p99 仅 0.95ms。
- **p99 仍未达 10ms 门禁**：tick 0 首批区块流送（约 3,998 帧 `level_chunk_with_light` / 202MB）仍形成单 tick 峰值（155.77ms），与 `ready` 队列、后台区块编码到达时刻及大帧批量下发相关；后续需分片 ready 队列与按区域错峰下发。
