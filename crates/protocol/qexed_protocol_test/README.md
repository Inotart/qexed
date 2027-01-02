# qexed_protocol_test

以**真实 Minecraft 客户端身份**进入服务器并覆盖全版本（`qexed_packet_id_table::all_protocols()` 中的 54 个协议，`4..=779` / 1.7.2..26.4.1）的协议测试工具。

两层真实客户端验证：
1. **无头原版 Minecraft 客户端**（`headless_client/`，全部 54 协议均有映射版覆盖）：不启动窗口/渲染器，直接驱动该版本原版 `net.minecraft.network.Connection` / `ClientConnection`、原版 Netty 管线与协议注册表/codec，服务端发出的每个包都必须被真正的原版客户端解码，无法通过自研客户端与服务端自洽蒙混过关。
   - **34 个具备 Mojang 官方映射的协议（498..=779，1.14.4..26.4.1）全部实测进服**：逐版扫过 39 个官方映射版本名（含同一协议的次要版本别名）以及 26.4（778），全部 `outcome=Play ok=true`；`--all-versions-parallel` 中这 34 个协议均标注 `headless=Play`（`HeadlessClientReport.mapping = mojang-official`）。
   - **20 个无 Mojang 官方映射的协议（4, 5, 47, 107, 108, 109, 110, 210, 315, 316, 335, 338, 340, 393, 401, 404, 477, 480, 485, 490；1.7.2–1.14.3）全部使用社区 Yarn 映射无头原版客户端实测进服**：逐版扫过 20 个代表版本，全部 `outcome=Play ok=true`，报告中明确标注 `mapping="community-yarn"`，矩阵显示 `headless=Play[community-yarn]`，与官方映射严格区分，不冒充官方映射。
   - 官方映射驱动分工：1.14.4..1.20.1 / 1.20.2..1.20.3 / 1.20.5..26.3 由反射驱动 `HeadlessVanillaClientAny.java` 加载对应版本官方映射 `joined-<version>.jar` 的原版类与 codec（按 `Connection` API 分 Mode A `setProtocol`、Mode C `ConnectionProtocol` channel attributes、Mode B `ProtocolInfo`）；26.4 / 26.4.1（X25519/HKDF）、1.18.2、1.17.1 使用强类型版本专属驱动 `HeadlessVanillaClient.java` / `HeadlessVanillaClient118.java` / `HeadlessVanillaClient117.java`。
   - 社区映射驱动：`HeadlessVanillaClientCommunity.java` 纯反射加载 Legacy Fabric Yarn / Fabric Yarn 扁平化映射后的原版 `ClientConnection`、`NetworkState`、包 codec 与监听器（按描述符/参数类型发现 + `flat-index-<V>.properties` 逻辑名索引翻译），覆盖 1.7.x 队列 `tick()`、1.8 起压缩、1.9.1 起 `dimension:i32`、1.13 起注册表管线等代际差异。
   - 所有驱动均运行该版本原版 `Connection`/`ClientConnection` 与原版 packet codec，不以自研帧解码冒充。
   - 维度 NBT 关键回归：1.18.2（758）`min_y=-64`, `height=384`, `logical_height=384`, `infiniburn=#minecraft:infiniburn_overworld`；1.17.1（756）`min_y=0`, `height=256`, `logical_height=256`, `infiniburn=minecraft:infiniburn_overworld`（无 `#` 前缀）。1.16/1.16.1/1.18/1.19/1.19.1/1.19.2/1.19.4/1.20.1 的 Join Game 注册表 NBT 均由对应版本官方 codec 生成的 `assets/codec/<version>.nbt` 提供。
2. **自研全版本真实 TCP 客户端**（`src/client.rs`）：逐帧按 `(protocol, stage, direction, name)` 查 `qexed_packet_id_table` 校验，覆盖 54 个协议的全部流程。

此外 `--vanilla-oracle` 提供辅助的 ASM 反射帧解码器，用对应版本的原版客户端包注册表回放会话帧；它**不是**完整的映射版无头原版客户端连接证明。VanillaGradle 的官方映射起点为 1.14.4（0.2.x 支持 1.14.4 / 19w36a+，0.3.x 仅 26.1-snapshot-1+）；1.14.4 以下无 Mojang 官方映射，按用户要求走社区 Yarn 映射（Legacy Fabric Yarn / Fabric Yarn）无头原版客户端方案，并在报告与矩阵中明确标注来源。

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
# 内置 qexed_hand 全版本离线自测（Status + Login，54 个协议）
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

# 无头原版 Minecraft 1.9.1（协议 108，社区 Yarn 映射）客户端：内置自测（验证 Join Game dimension:i32）
cargo run -p qexed_protocol_test -- --headless-self-test --headless-version 1.9.1 --mode login

# 一次性并行全版本矩阵测试（54 协议真实客户端 + 34 官方映射 + 20 社区 Yarn 映射无头原版客户端，默认 8 并发）
cargo run -p qexed_protocol_test -- --all-versions-parallel
cargo run -p qexed_protocol_test -- --all-versions-parallel --jobs 8 --json
# 可选：额外开启 ASM 反射 oracle 诊断（需为每协议准备原版运行库，较慢；仅作诊断）
cargo run -p qexed_protocol_test -- --all-versions-parallel --matrix-oracle
```

`--mode` 支持 `status`（仅服务器列表查询）、`login`（真实登录进 Play）、`all`（两条独立连接，先 Status 再 Login，默认）。
对第三方服务器若初始帧数量与 qexed_hand 不同，可加 `--no-strict-play` 关闭帧数严格校验。

## 无头原版客户端（`headless_client/`）

插件按 `QEXED_MC_VERSION` 门控（见 `settings.gradle`）：1.14.4/19w36a+ 使用 `org.spongepowered.gradle.vanilla:0.2.x`，26.1-snapshot-1+ 使用 `0.3.x`（默认 `26.4.1` 为 `0.3.2`）。这些版本都拉取 Mojang 官方映射的客户端 jar，在**无窗口、无渲染、无外部认证服务**的条件下直接运行原版网络栈。

**`HeadlessVanillaClientAny.java`（通用反射驱动，1.14.4..26.3）**：编译期不引用 MC/Netty/Gson，运行时反射加载 `joined-<version>.jar` 的原版 `net.minecraft.network.Connection`、Netty 管线、加密/压缩、包对象与动态代理监听器。按 `Connection` API 分三种模式：
- Mode A（`setProtocol`，1.14.4..1.20.1）：`ClientIntentionPacket` 握手后切换 `ConnectionProtocol`；
- Mode C（`ConnectionProtocol` channel attributes，1.20.2/1.20.3）：配置阶段先发 `ServerboundLoginAcknowledgedPacket` 再切 `CONFIGURATION`；
- Mode B（`ProtocolInfo`，1.20.5+）：按 `GameProtocols.CLIENTBOUND`/`SERVERBOUND`（1.20.5/1.20.6）或 `*_TEMPLATE`（1.21.7+）绑定包注册表，配置阶段收集 `RegistryDataCollector` 与 tags。

**强类型版本专属驱动**：
- **26.4 / 26.4.1（协议 778/779，`HeadlessVanillaClient.java`）**：`Connection` + Netty 管线、`StatusProtocols`/`LoginProtocols`/`ConfigurationProtocols`/`GameProtocols` 全部原版包 codec；`SessionKeyExchange`/`SessionKeys`/`StreamCryptoUtils` 完成真实 X25519/HKDF 密钥交换与分方向 AES；`RegistryDataCollector` + `ClientboundUpdateTagsPacket` 解码全部注册表 NBT 与 tags；与真实客户端一样发送 `BrandPayload`、`ModListPayload`、`ClientInformation` 及 `options_applied` / `finish_configuration` / `keep_alive`。
- **1.18.2（协议 758，`HeadlessVanillaClient118.java`）**：原版 `Connection.connectToServer` + `ClientIntentionPacket` + `ConnectionProtocol` 包注册表；原版 `Crypt` RSA 共享密钥交换与 AES-CFB8、`setupCompression`；原版 `ClientboundLoginPacket` / `DimensionType.CODEC` 解码维度与注册表 NBT。
- **1.17.1（协议 756，`HeadlessVanillaClient117.java`）**：同上，原版 `ClientboundLoginPacket` / `DimensionType.CODEC` 解码 1.17 维度 NBT（`min_y=0`, `height=256`, `logical_height=256`，`infiniburn` 仍为无 `#` 前缀的 `ResourceLocation`）。

前置条件：JDK >= 25（Gradle 工具链要求，可通过 `QEXED_JAVA_HOME` 指定）与 Gradle。
`--headless-version <V>` 支持 `official_mapped_version_names()` 中的全部 39 个官方映射版本名（含次版本别名），
以及 `community_mapped_versions()` 中的全部 20 个社区 Yarn 映射代表版本（1.7.2–1.14.3）。
首次运行时 Rust 侧自动执行 `gradle installRuntimeLibs` 构建 `headless_client/build/runtime-libs/<version>/`（并行任务共享 gradle 准备锁），也可用 `QEXED_HEADLESS_CLIENT_DIR` 覆盖工程目录。
服务端 Join Game 注册表 NBT 由 `gen_codec.py` / `GenCodecForVersion.java` 从对应版本官方映射 `joined-<V>.jar` 生成（原输出目录 `crates/status/qexed_translate/assets/codec/<V>.nbt` 已随转译层移除）；当前默认仅 779；多协议由外部裸字节插件/代理承担。

### 1.7.2–1.14.3 社区 Yarn 映射无头原版客户端

20 个无 Mojang 官方映射协议使用 Mojang 官方混淆 `client-<V>.jar` + 社区 Yarn 映射经 TinyRemapper 重映射后的运行库（`headless_client/build/community-libs/<V>/flat-named-<V>.jar` 与 `flat-index-<V>.properties`），运行库可由 `headless_client/tools/community/prepare.ps1 -Version <V>` 或 `-All` 重新生成。

- 映射来源：Legacy Fabric Yarn `+build.604`（1.7.2、1.7.4/1.7.5、1.7.6..1.7.10、1.8..1.8.9、1.9.4、1.10.2、1.11.2、1.12.2、1.13.2）、Fabric Yarn（1.14+build.21、1.14.1+build.10、1.14.2+build.7、1.14.3+build.13）；1.13/1.13.1/1.14 另用 Forge `mcp_config` 精确类名与 Yarn 成员名；1.9/1.9.1/1.9.2/1.9.3 因无精确 Yarn 回退 `1.9.4+build.604` 并辅以结构发现与原版注册表 ID。
- 扁平化社区映射：所有官方混淆类映射到同包 `net/minecraft/community/<uniqueSimpleName>`，消除 Yarn 跨包拆分导致的 `VerifyError` / `IllegalAccessError`，无需 `-Xverify:none`。
- 驱动 `HeadlessVanillaClientCommunity.java` 为纯反射实现（不依赖 MC/Netty 编译期符号），输出 `QEXED_HEADLESS_REPORT:` JSON 并标注 `mapping="community-yarn"`；不调用 `Bootstrap.initialize()`，等待 `ClientConnection.channel` 就绪后发送握手，经 `GenericFutureListener` 确认写出再切 `NetworkState`。
- 由社区客户端实测定位并修复服务端 1.9.1（108）起 Join Game `dimension:i32` 与 1.9（107）`dimension:i8` 的 G3/G4 边界。

## 一次性并行全版本矩阵（`--all-versions-parallel`）

单命令并发跑完全部 54 个协议（`src/matrix.rs` / `run_parallel_matrix`），通过 `--jobs` 控制并发槽（默认 8）：
1. 每个协议以真实 TCP 客户端连接本地 `qexed_hand` 并捕获线格式帧；
2. 对捕获帧做协议对应版本原版客户端 codec 回放（`--vanilla-oracle` 的 ASM 反射诊断，**默认关闭**，可用 `--matrix-oracle` 开启；因需为每协议准备原版运行库，较慢且存在已知缺口，仅作辅助信息）；
3. 对全部 54 个协议并行运行对应版本的映射版无头原版客户端进服：34 个官方映射协议标注 `headless=Play`（`mojang-official`），20 个社区 Yarn 映射协议标注 `headless=Play[community-yarn]`；两者严格区分，不以社区映射冒充官方映射；
4. gradle / TinyRemapper 运行库准备串行化（同一工程目录避免冲突），真实探测与 JVM 解码在并发槽中并行执行。

实测结果（`--all-versions-parallel --jobs 8`）：`parallel-matrix: 54/54 passed (jobs=8, elapsed=74939ms, mapped-headless=54, official=34, community=20, no-headless=0)`，退出码 0。39 个官方映射版本名逐版 `--headless-self-test --mode login` 全扫 39/39 Play，20 个社区 Yarn 映射版本逐版全扫 20/20 Play，26.4（778）亦以 `ModernX25519` 进服成功。

### 映射支持边界（WorkBuddy 调研与本机实测）

- Mojang 自 **1.14.4** 起才在版本清单发布 `client_mappings` / `server_mappings`；1.13.2 及更早完全没有，这是 VanillaGradle 0.2.x 与 Fabric Loom 起点定在 1.14.4 的根因。
- **VanillaGradle 0.2.x**：最低 `19w36a` + 特例 `1.14.4`，无硬编码上限；本机以 `0.2.1` 实测 1.14.4..1.20.1 全部官方映射版本 JOINED 客户端构建成功。
- **VanillaGradle 0.3.x**：最低 `26.1-snapshot-1`，本工程默认 `26.4.1` 使用 `0.3.2`。
- 按 `qexed_packet_id_table` 实际数据，54 协议中 **34 个（498..=779）具备 Mojang 官方映射**，**20 个（4, 5, 47, 107, 108, 109, 110, 210, 315, 316, 335, 338, 340, 393, 401, 404, 477, 480, 485, 490；1.7.2–1.14.3）无官方映射**；这 20 个协议已按用户要求以社区 Yarn 映射无头原版客户端覆盖，全部标注 `community-yarn`。更早的"38/16"口径作废。
- **`759..=763`（1.19–1.20）**：已换用对应版本官方 codec 生成的注册表 NBT 并通过对应版本官方映射无头原版客户端进服验证。

### 已修复的维度 NBT 缺陷

- **1.18.2（757/758）**：原版 `TagKey.hashedCodec` 要求 `infiniburn="#minecraft:infiniburn_overworld"`，且 `DimensionType.CODEC` 要求 `min_y=-64`、`height=384`、`logical_height=384`；`CODEC_118_NBT`(824 B)/`DIM_118_NBT`(294 B)。
- **1.17（755/756）**：1.17.1 `DimensionType.CODEC` 强制要求 `min_y`/`height`（`min_y=0`, `height=256`, `logical_height=256`），但 `infiniburn` 仍是无 `#` 前缀的 `ResourceLocation`；`CODEC_117_NBT`(823 B)/`DIM_117_NBT`(293 B)。1.16.2（751..=754）布局保持不变。

## 库 API

- `RealClient::probe(addr, protocol, options)`：执行一次探测并返回带逐包日志的 `ClientReport`。
- `ClientOptions`：用户名、在线模式、探测模式、超时、Play 静默窗口、严格帧序列、保活开关、日志回调。
- `spawn_local_server(settings, auth)` / `run_suite(options)`：启动本地 `qexed_hand` 并驱动全版本套件；`MockVerifier` 用于在线会话校验分支。
- `run_headless_client(options)` / `run_headless_client_117(options)` / `run_headless_client_118(options)` / `run_headless_client_for_version(version, options)` / `run_community_headless_client_for_version(version, options)` / `official_mapped_version_names()` / `official_mapped_versions()` / `community_mapped_versions()` / `community_mapped_version_names()` / `HeadlessClientOptions` / `HeadlessClientReport`：运行 26.4.1、1.17.1、1.18.2、任意官方映射版本或 1.7.2–1.14.3 社区 Yarn 映射版本的无头原版客户端并解析 JSON 报告（`HeadlessClientReport.mapping` 区分 `mojang-official` 与 `community-yarn`）；`ensure_headless_client_built` / `ensure_headless_client_built_for` / `ensure_community_client_built_for` / `find_java_25` 用于环境准备。
- `run_parallel_matrix(options)` / `MatrixOptions` / `MatrixReport` / `MatrixRow`：一次性并行全版本矩阵测试（真实客户端 + 原版 codec 诊断 + 映射版无头原版客户端）。
- `resolve_protocol` / `all_supported_protocols` / `protocol_label`：版本解析与覆盖查询。

## 测试

```powershell
cargo test -p qexed_protocol_test
```

包含：5 个单元测试、8 个官方 779 oracle 静态测试、6 个全版本真实客户端集成测试（Status、离线登录、在线 RSA/X25519、关闭压缩、不支持协议与认证失败断开、版本覆盖），4 个无头原版 26.4.1 客户端集成测试（Status + Login / 在线模式 / 不支持协议断开 / 关闭压缩），1 个无头原版 1.18.2 客户端维度 NBT 进服回归测试（`headless_vanilla_1_18_2_accepts_dimension_nbt_and_joins`），1 个无头原版 1.17.1 客户端维度 NBT 进服回归测试（`headless_vanilla_1_17_1_accepts_dimension_nbt_and_joins`），2 个社区 Yarn 映射无头原版客户端回归测试（`headless_vanilla_community_1_9_1_accepts_int_dimension_and_joins`、`headless_vanilla_community_covers_1_7_2_and_1_13_2`），以及 1 个一次性并行全版本矩阵回归测试（`parallel_matrix_verifies_all_representative_protocols`，覆盖官方与社区映射标注）。
