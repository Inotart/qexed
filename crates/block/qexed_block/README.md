# qexed_block

独立的 Minecraft 26.4.1（协议 779）方块强类型骨架与静态数据层。不接入任何业务 crate。

## 目录约定

| 目录/文件 | 归属 | 说明 |
|---|---|---|
| `src/generated/` | 生成器独占（DO NOT EDIT） | `tools/gen_blocks.py --apply` 生成，`--check` 校验无漂移 |
| `src/traits.rs` | 手写 | `BlockType` / `UpdateFlags` / `BlockUpdateHook` / `Connectable` / `RedstoneSignal` / `Orientable` / `TwoPart` / `SupportRule` / `UseBehavior` / `RandomTick` / `ScheduledTick` / `BlockEntityBehavior` / `SoundProfile` |
| `src/behavior/` | 手写 | 红石族示例 impl，证明行为与数据解耦 |
| `tests/registry.rs` | 手写 | 直接读取 `registry_779.gz` 做全量往返与官方事实校验 |

## 权威数据源（只读）

- `crates/status/qexed_play_world/data/779/registry_779.gz`：37840 条方块状态、1686 条物品、68 个生物群系
- `joined-26.4.1.jar`：`Blocks.class` / `BlockEntityTypes.class` 字节码（硬度、爆炸抗性、发光、碰撞开关、方块实体）、`data/minecraft/loot_table/blocks/*.json`、`data/minecraft/tags/block/*.json`、`data/minecraft/block_sound_set/*.json`
- `crates/status/qexed_translate/data/official/26.4.1.json`：方块与方块实体注册表顺序

## 重新生成

```bash
python crates/block/qexed_block/tools/gen_blocks.py --apply
python crates/block/qexed_block/tools/gen_blocks.py --check
cargo clippy -p qexed_block --all-targets --locked -- -D warnings
cargo test -p qexed_block --locked
```

## 核心 API

- `BlockKind`（1311 变体）、`BlockState(u32)`（37840 状态），`const fn` `from_id` / `to_id` / `kind` / `get` / `with` + 热路径 `with_*`
- 强类型属性枚举：`Facing` / `WireSide` / `WallConnection` / `WallHeight` / `Half` / `Hinge` / `Delay` / `Axis` / `Face` / `StairShape` / `SlabType` / `ComparatorMode` / `Attachment` / `Orientation` / `NoteInstrument`
- 117 个按属性集合规范化的 `XxxState` struct（`RedstoneWireState` / `DoorState` / `WallState` / `LeverState` ≡ `ButtonState` 等），均提供 `const fn from_id` / `to_id` / `with_*`
- `const fn meta(state_id) -> BlockMeta`、`const fn break_info(state_id) -> BreakInfo`、`drop_for_state`：硬度、爆炸抗性、正确工具、最低工具等级、普通/ silk-touch 掉落、逐状态发光、碰撞轮廓、固体性、可替换、红石导体、可含水、方块实体、声音集；P0 补齐 `friction`/`speed_factor`/`jump_factor`/`bounce_restitution`/`fall_distance_reduction`/`push_reaction`/`offset_type`/`post_process`/`required_features`/`is_suffocating`/`is_valid_spawn`/`is_view_blocking`/`force_solid_on`/`force_solid_off`/`emissive_rendering`/`ignited_by_lava`/`dynamic_shape`/`spawn_terrain_particles`/`is_signal_source` 等 26.4.1 `BlockBehaviour$Properties` 字段，保持 O(1) const 查询
- 展开后的方块标签常量 `TAG_*` 与 `const fn is_*`，含 `WALL_POST_OVERRIDE`、`WOODEN_FENCES`、`MINEABLE_*`、`REPLACEABLE` 等；热路径另有编译期枚举匹配宏 `is_button_kind!`（由 `buttons` 标签生成）与 `is_signal_source_kind!`（由 26.4.1 `*Block.isSignalSource` 覆盖生成，精确 49 个信号源方块），O(1) 且变体由编译器校验
- `shape_boxes(state_id)` / `shape_is_empty(state_id)`：从 `joined-26.4.1.jar` 的 `*Block.<clinit>` 形状常量与官方状态属性逐状态生成的去重 AABB 库（`src/generated/779/shapes.rs`，覆盖 cube/slab/stairs/wall/fence/door/torch/button/chest/bed/rail/hopper/anvil 等 26 个碰撞族，全部 37840 状态；`SHAPE_COVERAGE_*` 常量如实标注来源分布）

## 已知取舍

- `CollisionKind` 仍是轮廓族枚举；`shape_boxes` 提供逐族逐状态的精确 AABB 盒集合，但非 bytecode 逐类 `getShape` 完全提取（未覆盖的个别方块族按 `full_cube`/`empty` 回退，见 `SHAPE_COVERAGE_FULL_CUBE_FALLBACK`）。
- `sea_pickle` / `respawn_anchor` / `trial_spawner` / `vault` 的复杂状态相关发光按简化规则生成（其余 50+ 发光方块与 `lit` / `candle` / `glow_lichen` 规则均按 26.4.1 字节码生成）。
- `UpdateFlags` / trait 方法签名预期会随业务接入调整；由于生成器只写 `src/generated/`，可随时单独修改 `src/traits.rs` 与 `src/behavior/`。
