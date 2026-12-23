# 任务状态：全版本无头原版 Minecraft 客户端测试（M1–M7 完成）

- status: completed
- 目标：按用户要求启用使用 `org.spongepowered.gradle.vanilla` 的无头原版 Minecraft 客户端测试，修复 1.18.2 / 1.17 进服时的维度 NBT 解码错误，全部具备 Mojang 官方映射的版本使用官方映射无头原版客户端进服，1.7.2–1.14.3 走社区映射方案，一次性并行跑完 54 协议矩阵，按版本派多 actor 缩短耗时；不以自研 TCP 客户端或混淆 jar 反射帧解码冒充官方映射原版客户端，明确区分官方/社区映射来源，不夸大覆盖。

## 覆盖口径（54/54 映射版无头原版客户端进服）

- 按 `qexed_packet_id_table` 实际数据，54 协议中 **34 个（498..=779，1.14.4..26.4.1）具备 Mojang 官方映射**，**20 个（4, 5, 47, 107, 108, 109, 110, 210, 315, 316, 335, 338, 340, 393, 401, 404, 477, 480, 485, 490；1.7.2–1.14.3）无官方映射**（用户已明确「1.7.2–1.14.3 走社区映射方案」）。此前「38/16」口径作废。
- 34 个官方映射协议全部使用官方映射无头原版客户端实测进服（`outcome=Play ok=true`，`mapping="mojang-official"`）：
  - `HeadlessVanillaClientAny.java` 纯反射加载对应版本官方映射 `joined-<version>.jar` 的原版 `Connection`、Netty 管线、加密/压缩、包对象与动态代理监听器；Mode A（`setProtocol`，1.14.4..1.20.1）、Mode C（`ConnectionProtocol` channel attributes，1.20.2/1.20.3）、Mode B（`ProtocolInfo`，1.20.5+）。
  - 26.4 / 26.4.1（X25519/HKDF）、1.18.2、1.17.1 使用强类型版本专属驱动 `HeadlessVanillaClient.java` / `HeadlessVanillaClient118.java` / `HeadlessVanillaClient117.java`。
  - 39 个官方映射版本名（含次版本别名）逐版 `--headless-version <V> --headless-self-test --mode login` 全扫 **39/39 Play**（`C:\Users\12198\AppData\Local\Temp\opencode\sweep_final.log`）；26.4（778）亦以 `encryption=ModernX25519` 进服成功。
- 20 个无 Mojang 官方映射协议全部使用社区 Yarn 映射无头原版客户端实测进服（`outcome=Play ok=true`，`mapping="community-yarn"`，矩阵标注 `headless=Play[community-yarn]`）：
  - 映射源：Legacy Fabric Yarn `+build.604`（1.7.2、1.7.10、1.8、1.9.4、1.10.2、1.11.2、1.12.2、1.13.2）、Fabric Yarn（1.14+build.21、1.14.1+build.10、1.14.2+build.7、1.14.3+build.13），1.13/1.13.1/1.14 辅以 Forge `mcp_config` 精确类名；1.9/1.9.1/1.9.2/1.9.3 无精确 Yarn，回退 1.9.4+build.604 并辅以结构发现与原版注册表 ID。
  - `build_flat_tiny.py` 生成扁平化社区映射（所有类映射到 `net/minecraft/community/<uniqueSimpleName>`），消除 Yarn 跨包拆分引发的 `VerifyError`/`IllegalAccessError`，无需 `-Xverify:none`；TinyRemapper 产出 `build/community-libs/<V>/flat-named-<V>.jar` 与 `flat-index-<V>.properties`。准备脚本已落仓：`headless_client/tools/community/prepare.ps1`。
  - `HeadlessVanillaClientCommunity.java` 纯反射驱动加载原版 `ClientConnection`/`NetworkState`/包 codec，覆盖 Status/Login(RSA-AES)/压缩/Play，1.7.x 队列 `tick()` 守护线程，按描述符/参数类型发现与逻辑名索引翻译，不调用 `Bootstrap.initialize()`。
  - 20 个代表版本逐版 `--headless-version <V> --headless-self-test --mode login` 全扫 **20/20 Play**（`C:\Users\12198\AppData\Local\Temp\opencode\sweep_community_final.log`）。

## 缺陷修复与证据

- 1.18.2（758）：`CODEC_118_NBT` / `DIM_118_NBT` 补齐 `min_y=-64`、`height=384`、`logical_height=384`，`infiniburn="#minecraft:infiniburn_overworld"`（1.18.2 `TagKey.hashedCodec` 要求 `#` 前缀）。
- 1.17（755/756）：新增 `CODEC_117_NBT`(823 B)/`DIM_117_NBT`(293 B)，`min_y=0`、`height=256`、`logical_height=256`，`infiniburn` 仍无 `#` 前缀。
- 1.9.1（108）G3/G4 边界：由社区无头客户端实测定位 `WorldEventS2CPacket.a` 读 `readInt()`，服务端 `protocol_legacy_play.rs` 起点由 109 改为 108，1.9（107）保持 i8 dimension；同步 `crates/status/qexed_translate/tests/protocol_legacy_play.rs` 与 `crates/status/qexed_door/tests/common/mod.rs` golden。
- 1.16/1.16.1/1.18/1.19/1.19.1/1.19.2/1.19.4/1.20.1 的 Join Game 注册表 NBT 由对应版本官方 codec 生成 `assets/codec/<V>.nbt` 并接入 `protocol_legacy_play.rs`，同步 `qexed_door` 与 `qexed_translate` golden 测试。
- 772（1.21.7/1.21.8）配置阶段 `data/772/registries.json` 中 `minecraft:dimension` 三条 NBT 多出 2 字节根前缀（`0a0000` → `0a`），已修正并同步 `tests/protocol_legacy.rs` 快照指纹。
- 1.20.5/1.20.6 Mode B 回退 `GameProtocols.CLIENTBOUND`/`SERVERBOUND`；1.20.2/1.20.3 Mode C 先发 `ServerboundLoginAcknowledgedPacket` 再切 `CONFIGURATION`。

## 全量验证证据

- `cargo check --workspace --all-targets` → `CHECK_EXIT=0`
- `cargo test --workspace` → `TEST_EXIT=0`（0 failed；含新增 2 个社区无头客户端集成测试与扩展并行矩阵回归）
- `cargo build -p qexed_door --bin qexed_door -p qexed_protocol_test --bin qexed_protocol_test` → `BUILD_EXIT=0`
- `--all-versions-parallel --jobs 8` → `MATRIX_EXIT=0 ELAPSED_SEC=75.4`，`parallel-matrix: 54/54 passed (jobs=8, elapsed=74939ms, mapped-headless=54, official=34, community=20, no-headless=0)`（`C:\Users\12198\AppData\Local\Temp\opencode\matrix_final_m7.log`），oracle 诊断默认关闭（`--matrix-oracle` 可开启）。
- 文档同步：`crates/protocol/qexed_protocol_test/README.md`、根目录 `readme.md`、`.opencode/context.md`、`.opencode/todo.md`；`.opencode/sync-issues.md` 与 `.opencode/verification-checklist.md` 不存在。

## 阻塞与限制

- 外部凭据阻塞：无。
- 1.7.2–1.14.3 无 Mojang 官方映射，已按用户要求使用社区 Yarn 映射无头原版客户端覆盖并明确标注 `community-yarn`；1.9/1.9.1/1.9.2 无精确 Yarn 映射，使用 1.9.4 回退 + 结构发现 + 服务端 G4 边界修正，仍为真实原版混淆客户端解码。
- 离线测试跳过 Mojang 外网会话校验，在线分支由 `MockVerifier` 覆盖。
