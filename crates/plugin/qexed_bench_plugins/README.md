# qexed_bench_plugins / `qexed-bench-playworld`

真实 `PlayWorld` 链路基准工具（不含真实 TCP 压缩/加密与子进程管道开销）；时间阈值是宽松 smoke 线，不得表述为 5 服真服性能。

## 场景与口径

- `play-tick`：N 玩家移动 + 稀疏方块编辑 + 每 tick `on_tick_for`，验证区块流送与区域调度。
- `chaos-play`（**混沌真实玩家行为压测**）：1000 玩家随机移速（0.5–3.0×）并按角色执行出生点主动群架、鞘翅高速跑图、变跑酷变打村民/自然生物、珍珠炮与超距离传送、地狱传送门跨维度、滞留型药水区域效果与随机漫步；同时开启正常刷怪与自然生物 AI。当前单独运行，不纳入 `all --strict`（尚未达标）。
- `--workers N`：并行连接 worker 数，默认 `min(可用核数, 8)`（Folia 式多连接分摊）；`--workers 1` 为单线程串行对照。
- `--cold-start`：跳过区块预热，对照首批地形同步生成峰值；默认预热仅填充 `chunks` 缓存，不发客户端帧、不改会话 `sent`。

```bash
qexed-bench-playworld all --strict
qexed-bench-playworld active-play --players 1000 --ticks 60 --workers 8
qexed-bench-playworld chaos-play --players 1000 --ticks 60 --workers 8
```

## 1000 玩家性能演进（release，8 workers，`--spread`）

| 阶段 | `play-tick` p99 / avg / p50 | `active-play` p99 / avg / p50 |
|---|---|---|
| 初始基线（挂机同点） | 1939.9 / 170.4 / — ms | — |
| 兴趣裁剪 + 异步流送 + 16 分片会话锁 | 155.77 / 13.50 / 3.85 ms | — |
| 新增 `active-play` 真实活动场景 | 29.38 / 4.93 / 3.46 ms | 179.99 / 38.00 / 2.52 ms |
| 64 格兴趣裁剪广播（消除 O(N²)） | 32.24 / 5.25 / 3.72 ms | 22.72 / 6.26 / 2.59 ms |
| **单列高度图重算（当前）** | **8.20 / 4.16 / 3.71 ms** | **8.85 / 3.23 / 2.73 ms** |

`active-play --players 1000 --ticks 60 --workers 8 --strict`：`p99=8.499ms ≤ 10ms`、`p50=2.471ms`、`pvp=15000 mine=15000 place=15000 item=15000`、`invariants=true`。4 次重复 p99 为 8.07–8.66ms（active-play）、8.13–9.07ms（play-tick），均稳定低于 10ms 门禁。

## 关键优化

1. `PlayerTable` 16 路 striped 锁 + 在线会话原子计数（消除每次 `update_center_for` 的 16 分片遍历）。
2. 玩家移动卸载仅移除客户端缓存帧并更新 `sent`，干净区块交由周期性 `prune_dimension_chunks` 回收（消除移动热路径 `chunk_shard` 锁争用，p99 180→38ms）。
3. 活跃方块实体区块索引：无方块实体时跳过熔炉/酿造/漏斗全量扫描（消除 ~1,270ms CPU）。
4. `broadcast_except_in` / `deliver_frames_in_dimension` 按 64 格 `PLAYER_TRACKING_CHUNKS` 裁剪（消除 O(N²) 广播，帧数降 16.3×）。
5. `ChunkData::set_block` / `set_blocks` **只重算被编辑列的高度图**（从每编辑扫描 98,304 方块降至 384 次，256×），并把不可变 `biomes` 改为 `Arc` 共享（写时复制减半）。

## 混沌压测 `chaos-play`（当前未达标，待专项优化）

1000 玩家 × 60 tick、8 workers release 基线：`p99=1630.34ms`、`avg=470.65ms`、`p50=357.54ms`、`frames=55,947,891`、`bytes≈4.0GB`、`sent_chunks_ok=true`、`invariants=true`；自然刷怪 8 只，全部 8 类行为均实际触发（出生点 PvP 10,020、鞘翅冲刺 10,020、跑酷打生物 10,020、珍珠投射 2,004、超远传送 1,503、跨维度 2,490、滞留药水等效效果 2,490、随机移动 39,960）。

帧分布：`teleport_entity` 52,322,750（93.5%）、`set_entity_data` 371,749、`player_info_update` 337,988、`game_event` 337,490、`set_cursor_item` 334,008、`add_entity` 1,176,265。根因是出生点 167 名同点玩家互殴产生的高密度掉落物/经验球/投射物位置广播放大，以及鞘翅/珍珠炮/跨维度触发的区块流送。

后续优化方向：实体同步帧预算与合并、掉落物/经验球密度上限、跨维度与超远传送的区块流送错峰；达标后再纳入 `all --strict`。

## 门禁

`qexed-bench-playworld all --strict`：**14/14 场景 STRICT_OK**，含 1000 玩家 `active-play` 真实活动与 1000 玩家 `play-tick`。`chaos-play` 单独运行且当前未达 10ms 门禁。
