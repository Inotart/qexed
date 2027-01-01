# 方块测试目录约定

为避免测试堆在单文件里难以维护，测试按**方块/行为族**分目录，每个文件仍是独立的 Cargo test 二进制（在 `Cargo.toml` 中显式声明 `[[test]]`，因为 Cargo 只自动发现 `tests/` 根目录的 `.rs`）。

## `qexed_block_test/tests/`（L1 纯规则）

- `common/mod.rs`：`MemWorld` 内存世界与放置助手，所有族测试共用。
- `redstone/redstone_wire.rs`：红石粉连接/拆除/支撑。
- `placement/connections.rs`：栅栏/玻璃板等连接类方块。
- `registry/all_kinds_smoke.rs`、`registry/all_states.rs`：1311 `BlockKind` / 37,840 状态全量回归。
- `structures/mod.rs` + `structures/redstone_clock.rs`：由 `qexed_test_world_editer` 导出的独立 `.rs` 结构，标准 `mod.rs` 声明。
- `generated_structure.rs`：验证生成结构能直接 `include` 到 L1 测试。

## `qexed_play_world/tests/`（L2 真实服务端，无 TCP）

- `redstone/`：红石原版 fixture、高频红石性能门禁。
- `fluid/`：流体流动/混合/排水、桶。
- `placement/`：放置矩阵/朝向、虚拟玩家放置、拾取、快捷栏、默认背包。
- `block/`：方块实体、方块元数据对齐、熔炉、光照、TNT 引燃。
- `entity/`：生物战斗属性、音效/经验球、BGM 去重。
- `world/`：微世界/虚拟玩家示例、插件集、弱网、区块流送、多世界、管理命令。
- 共享资源保留在 `tests/fixtures/` 与 `tests/block_meta_alignment_snapshot.txt`（通过 `CARGO_MANIFEST_DIR` 定位）。

新增测试：放入对应族的目录，并在该 crate 的 `Cargo.toml` 追加一条 `[[test]]`；复用 `common/mod.rs` 或 `qexed_play_world::micro_*` 夹具，不复制大段 setup。
