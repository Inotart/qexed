# qexed_protocol_test

以**真实 Minecraft 客户端身份**进入服务器并覆盖全版本（`qexed_packet_id_table::all_protocols()` 中的 54 个协议，`4..=779` / 1.7.2..26.4.1）的协议测试工具。

两层真实客户端验证：
1. **无头原版 Minecraft 客户端**（`headless_client/`，使用 `org.spongepowered.gradle.vanilla` 官方映射）：不启动窗口/渲染器，直接驱动原版 `net.minecraft.network.Connection`、原版 Netty 管线与协议注册表/codec，服务端发出的每个包都必须被真正的原版客户端解码，无法通过自研客户端与服务端自洽蒙混过关。当前已实测：
   - **26.4.1（协议 779）**：VanillaGradle 0.3.2，完整 Status/Login/X25519-HKDF/压缩/Configuration/Play、`RegistryDataCollector` 与 tags；
   - **1.18.2（协议 758）**：VanillaGradle 0.2.1，完整 Status/Login/RSA-AES/压缩/Play，原版 `ClientboundLoginPacket` / `DimensionType.CODEC` 解码服务端维度 NBT（`min_y=-64`, `height=384`, `logical_height=384`, `infiniburn=#minecraft:infiniburn_overworld`）；
   - **1.17.1（协议 756）**：VanillaGradle 0.2.1，原版 `ClientboundLoginPacket` / `DimensionType.CODEC` 解码 1.17 维度 NBT（`min_y=0`, `height=256`, `logical_height=256`, `infiniburn=minecraft:infiniburn_overworld` 无 `#` 前缀）。
2. **自研全版本真实 TCP 客户端**（`src/client.rs`）：逐帧按 `(protocol, stage, direction, name)` 查 `qexed_packet_id_table` 校验，覆盖 54 个协议的全部流程。

此外 `--vanilla-oracle` 提供辅助的 ASM 反射帧解码器，用对应版本的原版客户端包注册表回放会话帧；它**不是**完整的映射版无头原版客户端连接证明。官方映射无头客户端目前只覆盖上述三个版本，不得把 26.4.1 / 1.18.2 / 1.17.1 或少量 oracle 结果宣称为"全版本原版客户端验证"。VanillaGradle 的官方映射起点为 1.14.4（0.2.x 支持 1.14.4 / 19w36a+，0.3.x 仅 26.1-snapshot-1+）；1.14.4 以下无 Mojang 官方映射，需 Legacy Fabric `legacy-looming` / RFG / Unimined 等社区方案，尚未实现。

与 `tests/official_779_oracle.rs` 的静态包 ID / 字节 oracle 不同，这些测试均发起真实 TCP 连接，完整走完：

```
Handshake(minecraft:intention) → Status(status_request/ping_request/pong_response)
                              → Login(hello → RSA 或 X25519/HKDF 加密 → 压缩协商 → login_finished → login_acknowledged)
                              → Configuration(brand / features / known_packs / registry_data / update_tags / finish_configuration)
                              → Play(minecraft:login / player_position / keep_alive 回显 / 客户端保活与移动包)
```

所有包 ID 均按 `(protocol, stage, direction, name)` 从 `qexed_packet_id_table` 查表并逐帧反查校验；载荷按 `qexed_protocol` 生成布局或专用线格式解析。

## 协议族

| 协议范围 | 登录加密 | 压缩 | Configuration | Play |
|---|---|---|---|---|
| `4..=5` | 在线：RSA + AES-128-CFB8 | 表内无 `login_compression`，跳过 | 无 | 直接进入 Play（2 帧） |
| `47..=763` | 在线：RSA + AES-128-CFB8 | `login_compression` | 无 | 直接进入 Play（340 为 13 帧，其余 37 个 legacy play 为 2 帧） |
| `764..=777` | 在线：RSA + AES-128-CFB8 | `login_compression` | 764/765 单帧旧版 NBT `registry_data`；766..=777 `select_known_packs` + 逐注册表帧 | `minecraft:login` |
| `778..=779` | X25519/HKDF 派生分方向 AES | `setup_compression`（`login_acknowledged` 后激活） | 779 基准配置 | `minecraft:login` |

## CLI 用法

```powershell
# 内置 qexed_door 全版本离线自测（Status + Login，54 个协议）
cargo run -p qexed_protocol_test -- --self-test

# 内置自测：在线模式（RSA + 26.4 X25519，Mock 会话校验器）
cargo run -p qexed_protocol_test -- --self-test --online

# 内置自测：关闭压缩 / 单协议 / JSON 输出
cargo run -p qexed_protocol_test -- --self-test --compression -1
cargo run -p qexed_protocol_test -- --self-test --protocol 779 --json

# 探测外部服务器（协议号或游戏版本均可）
cargo run -p qexed_protocol_test -- --addr 127.0.0.1:25565 --version 26.4.1 --username Steve
cargo run -p qexed_protocol_test -- --addr 127.0.0.1:25565 --protocol 769 --mode status
cargo run -p qexed_protocol_test -- --addr 127.0.0.1:25565 --all-protocols --json

# 无头原版 Minecraft 26.4.1 客户端：内置自测（Status + Login）与探测外部服务器
cargo run -p qexed_protocol_test -- --headless-self-test
cargo run -p qexed_protocol_test -- --headless-self-test --online --json
cargo run -p qexed_protocol_test -- --headless --addr 127.0.0.1:25566 --mode login --username Steve

# 无头原版 Minecraft 1.18.2（协议 758）客户端：内置自测与探测外部服务器
cargo run -p qexed_protocol_test -- --headless-self-test --headless-version 1.18.2 --mode login --username Headless118
cargo run -p qexed_protocol_test -- --headless --headless-version 1.18.2 --addr 127.0.0.1:25566 --mode login --username Steve

# 无头原版 Minecraft 1.17.1（协议 756）客户端：内置自测与探测外部服务器
cargo run -p qexed_protocol_test -- --headless-self-test --headless-version 1.17.1 --mode login --username Headless117

# 一次性并行全版本矩阵测试（54 协议真实客户端 + 映射版无头原版客户端，默认 8 并发）
cargo run -p qexed_protocol_test -- --all-versions-parallel
cargo run -p qexed_protocol_test -- --all-versions-parallel --jobs 8 --json
# 可选：额外开启 ASM 反射 oracle 诊断（需为每协议准备原版运行库，较慢；仅作诊断）
cargo run -p qexed_protocol_test -- --all-versions-parallel --matrix-oracle
```

`--mode` 支持 `status`（仅服务器列表查询）、`login`（真实登录进 Play）、`all`（两条独立连接，先 Status 再 Login，默认）。
对第三方服务器若初始帧数量与 qexed_door 不同，可加 `--no-strict-play` 关闭帧数严格校验。

## 无头原版客户端（`headless_client/`）

插件按 `QEXED_MC_VERSION` 门控：默认 `26.4.1` 使用 `org.spongepowered.gradle.vanilla:0.3.2`；
`1.18.2` 与 `1.17.1` 使用 `0.2.1`（`settings.gradle` 按版本选择插件版本）。这些版本都拉取 Mojang 官方映射的
客户端 jar，在**无窗口、无渲染、无外部认证服务**的条件下直接运行原版网络栈。

**26.4.1（协议 779，`HeadlessVanillaClient.java`）**：
- `net.minecraft.network.Connection` + Netty 管线（帧编解码、压缩、加密、bundler）；
- `StatusProtocols` / `LoginProtocols` / `ConfigurationProtocols` / `GameProtocols` 全部原版包 codec；
- `SessionKeyExchange` / `SessionKeys` / `StreamCryptoUtils` 完成真实 X25519/HKDF 密钥交换与分方向 AES；
- `RegistryDataCollector` + `ClientboundUpdateTagsPacket` 解码服务端的全部注册表 NBT 与 tags；
- 与真实客户端一样发送 `BrandPayload`、`ModListPayload`、`ClientInformation` 及 `options_applied` / `finish_configuration` / `keep_alive`。

**1.18.2（协议 758，`HeadlessVanillaClient118.java`）**：
- 原版 `Connection.connectToServer` + `ClientIntentionPacket` + `ConnectionProtocol` 包注册表；
- 原版 `Crypt` RSA 共享密钥交换与 AES-CFB8、`setupCompression`；
- 原版 `ClientboundLoginPacket` / `DimensionType.CODEC` 解码维度与注册表 NBT（即用户实测进服报错的真实回归验证）。

**1.17.1（协议 756，`HeadlessVanillaClient117.java`）**：
- 原版 `Connection.connectToServer` + `ClientIntentionPacket` + `ConnectionProtocol` 包注册表；
- 原版 `Crypt` RSA 共享密钥交换与 AES-CFB8、`setupCompression`；
- 原版 `ClientboundLoginPacket` / `DimensionType.CODEC` 解码 1.17 维度 NBT（`min_y=0`, `height=256`, `logical_height=256`，`infiniburn` 仍为无 `#` 前缀的 `ResourceLocation`）。

前置条件：JDK >= 25（Gradle 工具链要求，可通过 `QEXED_JAVA_HOME` 指定）与 Gradle。
首次运行 `run_headless_client` / `run_headless_client_118` / `run_headless_client_117` 或 `--headless`（可用 `--headless-version 1.18.2` / `1.17.1`）时，
Rust 侧会自动执行 `gradle installRuntimeLibs` 构建 `headless_client/build/runtime-libs/<version>/`（源码更新时自动重建；
并行任务共享同一把 gradle 准备锁），也可用 `QEXED_HEADLESS_CLIENT_DIR` 覆盖工程目录。

## 一次性并行全版本矩阵（`--all-versions-parallel`）

单命令并发跑完全部 54 个协议（`src/matrix.rs` / `run_parallel_matrix`），通过 `--jobs` 控制并发槽（默认 8）：
1. 每个协议以真实 TCP 客户端连接本地 `qexed_door` 并捕获线格式帧；
2. 对捕获帧做协议对应版本原版客户端 codec 回放（`--vanilla-oracle` 的 ASM 反射诊断，**默认关闭**，可用 `--matrix-oracle` 开启；因需为每协议准备原版运行库，较慢且存在已知缺口，仅作辅助信息）；
3. 对拥有官方映射无头原版客户端的版本（26.4.1 / 1.18.2 / 1.17.1）并行运行完整无头原版客户端进服，
   结果单独标注 `headless=Play`；其余版本明确标注 `headless=-`，不冒充原版客户端覆盖。
4. gradle 运行库准备串行化（同一工程目录避免冲突），真实探测与 JVM 解码在并发槽中并行执行。

### VanillaGradle 官方映射支持边界（WorkBuddy 调研与本机实测）

- Mojang 自 **1.14.4** 起才在版本清单发布 `client_mappings` / `server_mappings`；1.13.2 及更早完全没有，这是 VanillaGradle 0.2.x 与 Fabric Loom 起点定在 1.14.4 的根因。
- **VanillaGradle 0.2.x**：最低 `19w36a` + 特例 `1.14.4`，无硬编码上限；本机以 `0.2.1` 实测 `1.18.2` 与 `1.17.1` JOINED 官方映射构建成功。
- **VanillaGradle 0.3.x**：最低 `26.1-snapshot-1`，本工程默认 `26.4.1` 使用 `0.3.2`。
- **1.14.4 以下**（1.7.2–1.14.3）：无 Mojang 官方映射，VanillaGradle 不支持；若需映射版无头客户端须走 Legacy Fabric `legacy-looming` / RFG / Unimined 等社区方案，尚未实施。
- **`759..=763`（1.19–1.20）**：当前仅换用 1.18 codec，未用对应版本的映射版原版客户端验证，不得宣称通过。

### 已修复的维度 NBT 缺陷

- **1.18.2（757/758）**：原版 `TagKey.hashedCodec` 要求 `infiniburn="#minecraft:infiniburn_overworld"`，且 `DimensionType.CODEC` 要求 `min_y=-64`、`height=384`、`logical_height=384`；`CODEC_118_NBT`(824 B)/`DIM_118_NBT`(294 B)。
- **1.17（755/756）**：1.17.1 `DimensionType.CODEC` 强制要求 `min_y`/`height`（`min_y=0`, `height=256`, `logical_height=256`），但 `infiniburn` 仍是无 `#` 前缀的 `ResourceLocation`；`CODEC_117_NBT`(823 B)/`DIM_117_NBT`(293 B)。1.16.2（751..=754）布局保持不变。

## 库 API

- `RealClient::probe(addr, protocol, options)`：执行一次探测并返回带逐包日志的 `ClientReport`。
- `ClientOptions`：用户名、在线模式、探测模式、超时、Play 静默窗口、严格帧序列、保活开关、日志回调。
- `spawn_local_server(settings, auth)` / `run_suite(options)`：启动本地 `qexed_door` 并驱动全版本套件；`MockVerifier` 用于在线会话校验分支。
- `run_headless_client(options)` / `run_headless_client_117(options)` / `run_headless_client_118(options)` / `HeadlessClientOptions` / `HeadlessClientReport`：运行 26.4.1、1.17.1 或 1.18.2 无头原版客户端并解析 JSON 报告；`ensure_headless_client_built` / `ensure_headless_client_built_for` / `find_java_25` 用于环境准备。
- `run_parallel_matrix(options)` / `MatrixOptions` / `MatrixReport` / `MatrixRow`：一次性并行全版本矩阵测试（真实客户端 + 原版 codec 诊断 + 映射版无头原版客户端）。
- `resolve_protocol` / `all_supported_protocols` / `protocol_label`：版本解析与覆盖查询。

## 测试

```powershell
cargo test -p qexed_protocol_test
```

包含：5 个单元测试、8 个官方 779 oracle 静态测试、6 个全版本真实客户端集成测试（Status、离线登录、在线 RSA/X25519、关闭压缩、不支持协议与认证失败断开、版本覆盖），4 个无头原版 26.4.1 客户端集成测试（Status + Login / 在线模式 / 不支持协议断开 / 关闭压缩），1 个无头原版 1.18.2 客户端维度 NBT 进服回归测试（`headless_vanilla_1_18_2_accepts_dimension_nbt_and_joins`），1 个无头原版 1.17.1 客户端维度 NBT 进服回归测试（`headless_vanilla_1_17_1_accepts_dimension_nbt_and_joins`），以及 1 个一次性并行全版本矩阵回归测试（`parallel_matrix_verifies_all_representative_protocols`）。
