# qexed_play_world

协议 779（26.4.1）原生可玩世界层。仅挂在 `PlayHooks` 上 opt-in，不改 `qexed_play` 基线。

## 模块结构

拆分后保持 `qexed_play_world` 门面 API 完全不变（旧 `crate::region` / `crate::registry` / `crate::admin` / `crate::dimension` / `crate::weather` / `crate::effects` / `crate::food` 路径均以 `pub use` 别名保留）。

### 独立 crate（零内部依赖，按域拆出）

| crate | 职责 |
|---|---|
| `qexed_play_region` | 8×8 区块 `RegionCoord`、所有权 striped 锁、`RegionScheduler` 区域任务调度 |
| `qexed_play_registry` | 26.4.1 物品/方块状态注册表（复用 `data/779/registry_779.gz` 与 `entity_types.tsv`） |
| `qexed_play_admin` | OP/白名单/封禁持久化 |
| `qexed_play_env` | 维度、天气、状态效果、食物定义 |

### `src/world/`（`PlayWorld` 分片实现）

原 16,136 行单文件 `world.rs` 按职责与方法边界拆为 20 个 impl 分片与 6 个测试文件；所有 `PlayWorld` 方法在原文件顺序下原样迁移，仅将私有方法提升为 `pub(super)` 以便兄弟分片调用，对外可见性不变。

- 构造/调度/访问器：`core.rs`、`admin.rs`；玩家会话 `PlayerTable` 按 UUID 映射到与 `TICK_BUCKETS` 对齐的 16 路 striped 锁，跨玩家遍历按固定分片序 `fold_shards`/`lock_all`，避免死锁环
- 区块缓存与流送：`chunks.rs`、`streaming.rs`、`session.rs`；`prewarm_chunks_parallel` 支持并行预热缓存而不下发帧；移动卸载仅删客户端缓存帧，干净区块由周期性 `prune_dimension_chunks` 回收；`ChunkData` 的不可变 `biomes` 用 `Arc` 共享降低写时复制成本
- 世界 tick：`tick_living.rs`、`tick_environment.rs`、`status_effects.rs`；活跃方块实体区块索引跳过无实体时的熔炉/酿造/漏斗全量扫描；随机刻与自然生成仅收集区块坐标不克隆 `Arc`；广播按 64 格 `PLAYER_TRACKING_CHUNKS` 兴趣裁剪
- 方块高度图：`ChunkData::set_block` / `set_blocks` 只重算被编辑列的高度图（`recompute_heightmap_column`），避免每次编辑扫描 98,304 方块
- 可观测与驱动 API：`natural_mob_snapshot`（自然生物快照）、`launch_projectile`（按物品名发射末影 Pearl/雪球等投掷物，命中走原版效果）、`prewarm_chunks_parallel`（并行预热缓存）、`collision_block`（高速实体稀疏碰撞查询）
- 稀疏碰撞切片：`nbt_chunk::SparseSection::from_slice` 只解码目标 16 层高度段（4,096 方块）；`world/sparse_cache.rs` TTL 5 秒 / 上限 2,048 区块缓存瞬态 NBT 与已解析段；超高速位移（单 tick 跨 >2 区块）跳过瞬态区块流送；不可见的雪球/鸡蛋直接剔除节省 CPU
- 方块/交互：`blocks.rs`、`breaking.rs`、`movement.rs`、`interact.rs`
- 菜单与合成：`crafting_flow.rs`、`menus_open.rs`、`menu_clicks_a.rs`、`menu_clicks_b.rs`
- 战斗与插件桥：`combat.rs`、`external_actions.rs`、`external_meta.rs`、`external_commands.rs`
- 测试：`tests_common.rs`（共享夹具）+ `tests_host_a.rs`..`tests_host_d.rs`（71 个宿主行为测试原序四分）+ `tests_save_dir.rs`

## 测试夹具（micro_world / micro_players）

`qexed_play_world` 公开两个无 TCP 测试夹具模块（进程内直调 `PlayWorld`，纪律见根 `CONTRIBUTING.md` 与主 `readme.md`「测试基础设施」一节）：

- `micro_plugins`：测试集插件集合（`MicroPluginSet::without([...])` 默认全启用、按 ID 选择不启用；`qexed.test.void_chunks` / `main_player` / `chunk_streaming` / `world_tick`）；
- `micro_world`：`MicroWorld` 微型世界（`new` / `with_chunks` / `with_view_radius` / `with_chunk_source` / `with_void_chunks` / `with_plugins` / `with_plugins_and_save_dir`），`set_block` / `place` / `use_item_on` / `tick(s)` / `tick_stream()`（`MicroTickStream` 手动驱动，20 tick ≤ 5ms）/ `block` 与 `frames::block_updates` / `frames::acks` 帧断言；
- `micro_players`：`spawn_player` 虚拟玩家、`send_packet` 自造包、`load_chunk` / `unload_chunk` / `unload_chunk_with_frames` / `chunk_state_snapshot` / `unload_chunk_roundtrip` / `chunk_loaded` / `prune_chunks` 区块控制与卸载前后世界对比，以及 `level_chunk_headers` / `forget_chunk_coords` / `add_entities` / `removed_entities` 779 逐字段解码助手。

示例：`tests/micro_world_demo.rs`、`tests/micro_players_demo.rs`、`tests/micro_world_plugins.rs`。

## 验证

- 主机：`cargo check --workspace --all-targets --locked` = 0、`cargo clippy --workspace --all-targets --locked -- -D clippy::disallowed_macros` = 0、`cargo test --workspace --locked` 181 套件 0 failed。
- Docker 隔离镜像 `vsc-qexed_r1`（`--cpus 3`、独立 target/cargo registry volume、干净 worktree、`--locked`）：5 个相关 crate `cargo test` 与全仓 `cargo clippy` exit 0。
