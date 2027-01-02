# qexed_world 测试门禁说明

## 原版区块逐方块 / 逐光照验收门禁（`vanilla_chunk_parity_gate.rs`）

该门禁为 `#[ignore]` 测试，用于按用户口径进行**原版 26.4.1 区块逐方块真值验收**：

- 每次测试使用 OS 随机生成的 MC seed，禁止固定种子与固定哈希指纹；
- 当场调用 `QEXED_VANILLA_CHUNK_ORACLE` 指定的原版 Java 26.4.1 oracle
  （`crates/protocol/qexed_protocol_test/headless_client/src/main/java/qexed/headless/VanillaChunkDump.java`
  或其编译产物 jar），以同一 seed、同一坐标启动原版 `NoiseBasedChunkGenerator` +
  `WorldGenLevel` + `LevelLightEngine`，输出 26.4.1 命名区块 NBT
  （`block_states`、`biomes`、`Heightmaps`、`BlockLight`、`SkyLight`）；
- Rust 侧通过 `qexed_world::World::generate_chunk`（经 `generate_chunks` 完整管线）和
  `chunk_to_nbt` / `qexed_nbt` 解析双方 NBT，逐坐标比对 state ID、逐坐标生物群系、
  逐列高度图，并逐字节比对 `BlockLight` / `SkyLight`；
- 场景对应创造模式玩家 y=400（> 原版高度上限 319 + 2）、yaw=180 朝正北移动加载的区块；
- 设置 `QEXED_VANILLA_CHUNK_LOCATE=minecraft:village` 时，oracle 额外运行原版
  `/locate` 结构定位（含 `StructureTemplateManager` / `StructureStart` 与结构件放置），
  并将找到位置附近的区块 NBT 输出到 `<outNbtPath>.locate.nbt`，Rust 侧逐方块/逐光照比对。

运行方式（需 JDK >= 25、`joined-26.4.1.jar` 与已构建的运行库）：

```text
set QEXED_VANILLA_CHUNK_ORACLE=E:\code\qexed_r1\crates\protocol\qexed_protocol_test\headless_client\src\main\java\qexed\headless\VanillaChunkDump.java
set QEXED_VANILLA_CHUNK_LOCATE=minecraft:village
cargo test -p qexed_world --test vanilla_chunk_parity_gate --ignored -- --nocapture
```

可选环境变量：

- `QEXED_VANILLA_RUNTIME_LIBS`：覆盖 `build/runtime-libs/26.4.1` 路径；
- `QEXED_VANILLA_JAVA_HOME`：覆盖 JDK 25 位置。

若缺少 JDK 25、原版运行库或 oracle 执行失败，测试会明确输出 `unverified` 并以
`unverified: ...` 失败（不会显示通过）；**`unverified` 表示未验收，不是通过**。
