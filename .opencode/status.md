# 任务状态：启用全版本无头原版 Minecraft 客户端测试

- status: completed
- 目标：按用户要求启用使用 `org.spongepowered.gradle.vanilla` 的无头原版 Minecraft 客户端测试，修复用户实测 1.18.2 / 1.17 进服时的维度 NBT 解码错误，并提供一次性并行全版本矩阵测试；不以反射/混淆 jar 冒充映射版原版客户端验证，不把少数版本称为全版本覆盖。
- 真实覆盖范围（官方映射无头原版客户端，均有端到端实测）：
  - **26.4.1（协议 779）**：VanillaGradle 0.3.2，完整 Status/Login/X25519-HKDF/压缩/Configuration/Play、注册表与 tags 解码；4 个集成测试通过。
  - **1.18.2（协议 758）**：VanillaGradle 0.2.1，完整 Status/Login/RSA-AES/压缩/Play，原版 `ClientboundLoginPacket` / `DimensionType.CODEC` 接受 Join Game 维度 NBT；集成测试与 actor 实测均通过（outcome=Play, `min_y=-64`/`height=384`/`logical_height=384`）。
  - **1.17.1（协议 756）**：VanillaGradle 0.2.1，原版 `ClientboundLoginPacket` / `DimensionType.CODEC` 接受 1.17 维度 NBT；集成测试与 actor 实测均通过（outcome=Play, `min_y=0`/`height=256`/`logical_height=256`）。
- 1.18.2 缺陷修复：`CODEC_118_NBT`/`DIM_118_NBT` 补齐 `min_y=-64`、`height=384`、`logical_height=384`，并将 `infiniburn` 修正为 `#minecraft:infiniburn_overworld`（1.18.2 `TagKey.hashedCodec` 要求 `#` 前缀）。
- 1.17 缺陷修复：755/756 改用 `CODEC_117_NBT`(823 B)/`DIM_117_NBT`(293 B)，在 1.16.2 基础上补 `min_y=0`、`height=256`（`infiniburn` 仍为无 `#` 前缀的 `ResourceLocation`）；1.17.1 官方 `DimensionType.DIRECT_CODEC` 与无头客户端均实测通过。golden 与独立 NBT 字段回归测试 10/10 通过。
- 一次性并行全版本矩阵：`--all-versions-parallel`（`matrix.rs`）以有界并发一次跑完 54 协议（真实客户端 + 原版 codec 诊断 + 上述三个映射版无头客户端），gradle 准备串行化；oracle 列仅作诊断，不冒充全版本映射客户端覆盖。
- 支持边界（已写入 README 与 context.md）：Mojang 官方映射起点为 1.14.4；VanillaGradle 0.2.x 支持 1.14.4/19w36a+，0.3.x 仅 26.1-snapshot-1+；1.14.4 以下需 Legacy Fabric `legacy-looming`/RFG/Unimined 社区方案（未实施）。`759..=763` 仅换用 1.18 codec，未做对应映射版原版客户端验证；反射式 `VanillaFrameOracle` 仅作辅助帧解码，不再作为全版本证明。
- 全量验证：`cargo check --workspace`、`cargo test --workspace`、26.4.1/1.18.2/1.17.1 Java 构建与 CLI actor 实测、54 协议并行矩阵。
- 阻塞：无外部凭据阻塞。尚未覆盖的版本见上文支持边界（属于明确记录的限制，不作为通过项）。
