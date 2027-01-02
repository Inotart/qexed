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
- `world/locate.rs`（`[[test]] name = "locate"`，6 项）：`/locate` 建筑查询集成测试——固定 seed 确定性、随机 seed 重复性、玩家位置无关性、与 `joined-26.4.1.jar` `RandomSpreadStructurePlacement` / `concentric_rings` 候选公式一致性、定位结果与 potential structure chunk 对齐、群系过滤接口与命令别名。
- 共享资源保留在 `tests/fixtures/` 与 `tests/block_meta_alignment_snapshot.txt`（通过 `CARGO_MANIFEST_DIR` 定位）。

## `velocity_plugin_message` 接线与测试归属

Velocity / BungeeCord 兼容插件消息（779 Play `minecraft:custom_payload`，即 `SERVERBOUND_PLUGIN_MESSAGE`）实现在 `qexed_play_world::world::plugin_messages`（`src/world/plugin_messages.rs`），由 `src/world/session.rs` 以 `#[path = "plugin_messages.rs"] pub mod plugin_messages;` 挂载，并在 `handle_custom_payload_for` 中先调用 `handle_inbound_plugin_message`：白名单内通道（`bungeecord:main` 的 `IP` / `ServerName` / `GetServers` / `Connect` / `Forward`、`velocity:player_info` 安全忽略、`minecraft:brand`、`minecraft:register` / `unregister`）由该模块接管；未接管的通道继续走 `ExternalEvent::PluginMessage` 外部桥接。

- 该模块的 7 项单测（转发地址回退、`Forward` 原始字节投递、`Connect` 策略、`ServerName`/`GetServers`/品牌回显、`velocity:player_info` Play 期空操作、畸形与未知帧容错）随 `src/world/plugin_messages.rs` 的 `#[cfg(test)] mod tests` 内联维护，不另建 `tests/` 文件。
- 若后续新增需要真实 `MicroWorld` / `handle_inbound_for` 的独立集成测试，按目录约定放在 `tests/world/`（例如 `tests/world/velocity_plugin_message.rs`），并在 `Cargo.toml` 追加 `[[test]]`；测试夹具复用 `qexed_play_world::micro_*`，不复制大段 setup。

新增测试：放入对应族的目录，并在该 crate 的 `Cargo.toml` 追加一条 `[[test]]`；复用 `common/mod.rs` 或 `qexed_play_world::micro_*` 夹具，不复制大段 setup。
