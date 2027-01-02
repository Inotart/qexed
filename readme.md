# Qexed

基于 Rust 的 Minecraft 服务端，当前开发分支 `r1`。

> 版本命名按重做次数规划：R1 是 V6 的下一次重做版本，V1 是第 7 个版本。旧版本归档于 [qexed/qexed-archive](https://github.com/qexed/qexed-archive)。

Qexed 是一个 低性能 Rust Cargo workspace（`edition = 2024`、`version 0.0.1`、MIT、作者 InotArt）。它以 **协议 779（Minecraft 26.4.1）为权威语义层**，Login / Configuration / Play 当前**仅放行 779 最新版本**（默认 `QEXED_MIN_PROTOCOL=779`）；协议数据表仍覆盖 1.7.2–26.4.1 共 54 个协议供 Status 探测与协议工具使用，旧协议进服适配由外部裸字节插件/代理承担。在此之上是「万物皆插件」的内核与运行时、官方数据包驱动的原版世界生成，以及以真实原版客户端为基准的端到端测试体系。

> 低性能:性能很差,实测不如 Paper,在全方面性能压测结果超过 Pumpkin 前此文案不会修改。

- 文档：<https://doc.qexed.com>
- 仓库：<https://github.com/qexed/qexed>
- QQ 交流群：1139174607（原QQ群: 722632621）
- 贡献指南（终端输出规范、测试纪律、许可证要求等）：见根目录 [CONTRIBUTING.md](CONTRIBUTING.md)

- **状态表述规范**：文档与提交说明中，凡未能确认彻底完成的工作，不得使用「已完成」「已修复」「已支持」等定性结论；应如实写明当前状态（如「已实现并通过 X 项测试」「部分实现，剩余项：…」「仅在 26.4.1/779 验证，未覆盖其他版本」），并给出验证证据与已知限制。

---

## 现在的 Qexed 能做什么

| 入口 | 定位 | 关键能力 |
| --- | --- | --- |
| `qexed_server` | **推荐的服务端入口** | 在 `qexed_hand` 上叠加插件运行时、`server.properties`、Source RCON、Velocity modern forwarding、原版地形、可玩 Play 世界与持久化 |

`qexed_server` 的启动流程（见 `crates/plugin/qexed_server/src/main.rs`）：读取 `<QEXED_ROOT>/server.properties` 与 `config/paper-global.yml` → 注册内建 T0 插件和加载器 → `PluginManager::load_all` 发现/依赖拓扑启用 → 把 `HookRegistry` 交给 `Hand::bind_with_hooks` → 按需启动 RCON 与全局 20 TPS tick 驱动 → 输出 `Done (Xs)!`，退出时逆序卸载插件。

### 仓库结构

| 目录 | 主要 crate | 职责 |
| --- | --- | --- |
| `crates/block/`、`crates/item/`、`crates/entity/` | `qexed_block`、`qexed_block_test`、`qexed_item`、`qexed_entity` | 26.4.1 方块/物品/实体强类型静态数据层（生成器 + 手写行为层）与方块行为测试 crate |
| `crates/config/` | `qexed_toml`、`qexed_config`、`qexed_config_macros` | TOML 保格式合并、机密字段拆分、声明式配置框架与属性宏 |
| `crates/data_analysis/` | `qexed_nbt`、`qexed_packet`、`qexed_packet_macros`、`qexed_packet_id_table`、`qexed_version` | NBT 读写、包编解码与宏、全版本包 ID / 版本数据表 |
| `crates/doc/` | `qexed_doc`、`qexed_doc_macros` | 配置/协议数据包文档 schema、值校验与协议文档 Markdown/JSON 渲染 |
| `crates/language/` | `qexed_language` | 多语言翻译与 schema 汉化 |
| `crates/log/` | `qexed_log` | 全局日志服务（tklog + `log` 门面）、CLI stdout 通道、禁用 `println!`/`print!` 守卫 |
| `crates/network/` | `qexed_network` | TCP 绑定、帧读写、协议版本协商与转译钩子 |
| `crates/plugin/` | `qexed_plugin`、`qexed_sdk_core`、`qexed_native_abi`、`qexed_native_example`、`qexed_server` | 插件加载器/管理器与 Core SDK、T1 原生 `cdylib` C ABI v1 与示例插件、插件化服务端入口 |
| `crates/protocol/` | `qexed_protocol`、`qexed_protocol_test` | 全版本包定义；协议测试库与 CLI（`headless_client/` 为 VanillaGradle Java 工程） |
| `crates/status/` | `qexed_hand`、`qexed_auth`、`qexed_status`、`qexed_login`、`qexed_configuration`、`qexed_play` | TCP 入口与连接流程编排、认证、各阶段处理（自维护转译层已移除，多协议由外部裸字节插件承担） |

### 插件运行时

插件清单 `plugin.toml` 的 `runtime` 字段决定加载方式（`PluginManager::new` 默认注册 `ProcessLoader` 与 `NativeLoader`，T0 静态插件由服务端内建工厂注册）：

| runtime | 说明 |
| --- | --- |
| `"static"` | T0 静态 Rust 插件，编译期接入、零 FFI 开销，如原版世界与 26.4.1 Play 插件 |
| `"process"` | 外部进程插件，通用帧协议 v1 + 子进程隔离，任意语言/许可证 |
| `"native"` | T1 原生 `cdylib` 插件，基于 `qexed_native_abi` v1 C ABI 同进程调用；受信任插件，将动态库与 `plugin.toml` 放入 `<QEXED_ROOT>/plugins/<dir>/` 即自动加载，示例见 `crates/plugin/qexed_native_example` |
| WASM（v4-compat） | 独立工作区 `plugins/v4-compat`，承载旧版 29 个 WASM 示例插件（见下节） |

### 能力快照

| 方向 | 现状 |
| --- | --- |
| 协议覆盖 | `4..=779`（1.7.2–26.4.1）共 **54 个协议**的数据表用于 Status 探测与协议工具；Login / Configuration / Play 仅放行 **779**（`QEXED_MIN_PROTOCOL` 默认 `779`）；`qexed_packet_id_table` 编译期生成 9312 个包条目，`qexed_protocol` 声明 305 个 `(name, stage, direction)` 组合、260 个模块 |
| 权威层与转译 | 779 为权威语义层；自维护转译层 `qexed_translate` 已移除，多协议适配需由外部裸字节插件/代理承担，非 779 在握手阶段以 `Unsupported protocol version` 断开 |
| 原生可玩世界 | `qexed_play_world` 为 `764..=779` 提供 779 线格式的真实区块、方块破坏/放置、聊天/命令、背包/挖掘/生存数值、多世界维度、动态流式加载/卸载、KeepAlive、配置驱动菜单与外部事件桥 |
| 世界生成 | `qexed_world` 用内嵌的官方 26.4.1 JSON 数据包驱动噪声/密度函数/材质规则/生物群系/雕刻/特征，输出 `DataVersion=5141` 命名 NBT 与 Anvil `.mca`；默认插件 `qexed.world.vanilla` 惰性接入 |
| 插件系统 | T0 静态 Rust 插件、T1 原生 `cdylib`（版本化 C ABI v1）、`runtime = "process"` 外部进程插件均已实现加载器；WASM 玩法由独立进程 `qexed_v4_compat` 承载；内核提供清单/生命周期、服务注册表、冷热事件、调度器、引擎槽、多世界与远程服务 |
| 兼容底座 | Paper 语义 `server.properties`、Source RCON（`list`/`version`/`plugins`/`tps` + 插件命令）、Velocity modern forwarding（HMAC-SHA256 验签）、`bungeecord:main` 插件消息与 `/server <name>` |
| 测试与验证 | 源码含 1296 个 `#[test]` / `#[tokio::test]` 标记、83 个集成测试文件；`--all-versions-parallel` 54/54 通过（历史记录，依赖已删内建转译链；当前内建仅放行 779，多协议进服需外部插件）；34 个协议用 Mojang 官方映射无头原版客户端、20 个协议用社区 Yarn 映射无头原版客户端端到端进服（同属历史记录）；真实 `Main` 进程 + Java Agent 钩子复验 |
| 日志规范 | `qexed_log`（tklog + `log` 门面 + i18n 模块名汉化），全仓库禁止 `println!`/`print!`，由测试守卫、CI 与 Clippy 三重强制 |
| CI 门禁 | GitHub Actions 在 `push` / `pull_request` 到 `r1` 时检查：禁用 `println!`、Clippy `disallowed_macros`、以及 `RUSTFLAGS="-D warnings"` 下根 workspace 与 `plugins/v4-compat` 的 `cargo build --all-targets` 零警告（有 warning 即不允许合并 PR） |

---

## 快速开始

### 环境

- 支持 `edition = 2024` 的 Rust 工具链（Cargo workspace，根 `Cargo.toml` 使用 `resolver = "3"`）。
- 仅 `qexed_protocol_test` 的**映射版无头原版客户端**测试需要 **JDK >= 25**（可用 `QEXED_JAVA_HOME` 指定）与 Gradle；社区 Yarn 映射运行库由 `crates/protocol/qexed_protocol_test/headless_client/tools/community/prepare.ps1` 准备。
- 普通构建、单元测试与服务端运行不需要 Java。

### 构建与测试

```bash
cargo check --workspace --all-targets
cargo test --workspace
cargo clippy --workspace --all-targets -- -D clippy::disallowed_macros

cargo build -p qexed_server
cargo build -p qexed_protocol_test --bin qexed_protocol_test
```

### 启动服务端

```bash
# 插件化入口（推荐）
cargo run -p qexed_server

# TCP 入口 / 握手与全连接流程编排
cargo run -p qexed_hand
```

`qexed_server` 默认监听 `0.0.0.0:25565`，根目录 `<QEXED_ROOT>` 默认为当前目录，插件目录默认为 `<root>/plugins`。就绪日志为 `Done (Xs)! For help, type "help"`（兼容 Paper / `stack_ctl.py` 的就绪判定），运行日志同时输出控制台与 `./log/qexed.log`。

一个最小的 `server.properties`（`<QEXED_ROOT>/server.properties`）：

```properties
server-port=25565
motd=A Qexed Server
online-mode=false
max-players=20
network-compression-threshold=256
level-name=world
enable-rcon=true
rcon.port=25575
rcon.password=change-me
```

启用 RCON 后可用任意 Source RCON 客户端执行 `list`、`version`、`plugins`、`tps`；其它命令由插件命令钩子（`CoreSdk::invoke_server_command`）处理。

Velocity modern forwarding 由 `<QEXED_ROOT>/config/paper-global.yml` 的 `proxies.velocity` 段提供（仅支持 `forwarding-mode: modern`，`secret` 必填）：

```yaml
proxies:
  velocity:
    enabled: true
    forwarding-mode: modern
    secret: "..."
```

密钥优先级：`QEXED_VELOCITY_SECRET` > `QEXED_VELOCITY_SECRET_FILE`（相对 root）> `paper-global.yml` 的 `secret`。

---

## 配置

`qexed_server` 以 `server.properties` 为默认值，`QEXED_*` 环境变量优先覆盖（映射表见 `crates/plugin/qexed_server/src/server_config.rs` 与 `src/main.rs`）。

| 配置项 | `server.properties` | 环境变量（优先） | 默认值 |
| --- | --- | --- | --- |
| 监听地址 | `server-ip` + `server-port` | `QEXED_BIND` | `0.0.0.0:25565` |
| MOTD | `motd` | `QEXED_MOTD` | `A Qexed Server` |
| 正版验证 | `online-mode` | `QEXED_ONLINE_MODE` | `false` |
| 压缩阈值 | `network-compression-threshold` | `QEXED_COMPRESSION_THRESHOLD` | `256`（负数关闭） |
| 最大玩家数 | `max-players` | `QEXED_MAX_PLAYERS` | `20` |
| 协议号范围 | — | `QEXED_MIN_PROTOCOL` / `QEXED_MAX_PROTOCOL` | `779` / `779`（仅最新版本；多协议由外部裸字节插件/代理承担） |
| 兜底断开文案 | — | `QEXED_KICK_MESSAGE` | `This server is not accepting players yet.` |
| 根目录 | — | `QEXED_ROOT` | `.` |
| 插件清单目录 | — | `QEXED_PLUGINS_DIR` | `<root>/plugins` |
| RCON 开关 | `enable-rcon` | `QEXED_RCON_ENABLED` | `false` |
| RCON 地址 | `server-ip` | `QEXED_RCON_HOST` | 空（= `0.0.0.0`） |
| RCON 端口 | `rcon.port` | `QEXED_RCON_PORT` | `25575` |
| RCON 密码 | `rcon.password` | `QEXED_RCON_PASSWORD` | 空（空密码时不启动 RCON） |
| Velocity 转发 | `config/paper-global.yml` | `QEXED_VELOCITY_ENABLED` / `QEXED_VELOCITY_SECRET` / `QEXED_VELOCITY_SECRET_FILE` | 关闭 |
| 实时 tick 间隔（ms） | — | `QEXED_TICK_INTERVAL_MS` | `50`（20 TPS，`<=0` 关闭） |
| 日志配置根 | — | `QEXED_CONFIG_ROOT` | 当前工作目录（`log.toml` / `./log/qexed.log`） |
| 进程插件请求超时（ms） | — | `QEXED_PROCESS_TIMEOUT_MS` | `30000` |

世界、Play 与插件相关变量：

| 环境变量 | 作用 | 默认值 |
| --- | --- | --- |
| `QEXED_WORLD_SEED` | 原版世界种子 | `12345` |
| `QEXED_WORLD_PRESET` | 世界预设 | `minecraft:normal` |
| `QEXED_WORLD_DIMENSION` | 默认维度 | `minecraft:overworld` |
| `QEXED_WORLD_DATA` | 覆盖内嵌官方 26.4.1 数据包根目录 | 内嵌 `VanillaData::bundled()` |
| `QEXED_PLAY_SPAWN_RADIUS` / `QEXED_PLAY_VIEW_RADIUS` | 出生区块半径 / Play 视距半径（`0..=3`） | `0` / `3` |
| `QEXED_PLAY_SAVE_DIR` / `QEXED_SAVE_DIR` | 玩家数据与 `.mca` 存档目录 | 未设置且显式设置了 `QEXED_ROOT` 时用 `<root>/<level-name 或 world>`；否则纯内存 |
| `QEXED_PLAY_WORLD_DUMP_DIR` | 导出 Play 帧供离线校验 | 关闭 |
| `QEXED_PLAY_EVENT_SERVICE` | 外部事件插件服务名 | `qexed.play.events` |
| `QEXED_V4_WASM_DIR` | v4 WASM 插件目录（`qexed_v4_compat` 与测试） | 可执行文件附近 `wasm/` |
| `QEXED_PROCESS_TIMEOUT_MS` | 进程插件单次请求超时 | `30000` |

测试工具专用：`QEXED_JAVA_HOME`、`QEXED_HEADLESS_CLIENT_DIR`、`QEXED_REAL_CLIENT_MC_DIR`、`QEXED_VELOCITY_JAR`、`QEXED_NATIVE_TEST_LIB`、`QEXED_TEST_PROCESS_CHUNK_BIN`、`QEXED_MC_VERSION`（VanillaGradle 版本门控）等。

---

## 仓库结构与架构

Workspace 成员按目录分组（`crates/*/*`）：根 workspace 含 37 个成员 crate，`plugins/v4-compat` 为独立工作区；共 605 个 Rust 源文件（约 18 万行）。

| 目录 | crate | 用途 |
| --- | --- | --- |
| `crates/block/` | `qexed_block`、`qexed_block_test` | 26.4.1 方块强类型静态数据层（1311 方块 / 37840 状态，生成器 + 手写行为层）与需要世界视图的行为测试 crate |
| `crates/item/` | `qexed_item` | 26.4.1 物品强类型静态数据层（1686 物品 / 123 组件） |
| `crates/entity/` | `qexed_entity` | 26.4.1 实体强类型静态层（163 实体 / 40 属性 / 51 伤害类型） |
| `crates/config/` | `qexed_toml`、`qexed_config`、`qexed_config_macros`、`qexed_properties` | TOML 保格式合并与机密拆分、声明式配置框架与 `#[app_config]`、Java `.properties` 解析（Paper 兼容） |
| `crates/data_analysis/` | `qexed_nbt`、`qexed_packet`、`qexed_packet_macros`、`qexed_packet_id_table`、`qexed_version` | NBT 编解码（含 canonical 序列化）、包编解码与宏、54 协议包 ID 表、版本查询表 |
| `crates/doc/` | `qexed_doc`、`qexed_doc_macros` | autodoc schema、TypeScript 与值校验导出 |
| `crates/language/` | `qexed_language` | 多语言翻译、schema 汉化；已接入 `qexed_log` 的模块名汉化 |
| `crates/log/` | `qexed_log` | 全局日志服务、`log.toml` 配置、CLI stdout 通道、禁用 `println!` 守卫 |
| `crates/network/` | `qexed_network` | TCP 绑定、VarInt 帧读写、协议版本协商、连接状态、`PacketHook` 与 `PacketTranslator` 钩子 |
| `crates/protocol/` | `qexed_protocol`、`qexed_protocol_test` | 全版本包类型/协议目录与 `ServerVersion`；真实 TCP 客户端、映射版无头原版客户端、Java Agent、并行矩阵 CLI |
| `crates/status/` | `qexed_hand`、`qexed_auth`、`qexed_status`、`qexed_login`、`qexed_configuration`、`qexed_play`、`qexed_play_world`、`qexed_rcon` | 连接编排、认证（RSA / X25519-HKDF / Velocity 转发）、各阶段处理、779 原生可玩世界、Source RCON |
| `crates/world/` | `qexed_world` | 官方 26.4.1 JSON 数据包驱动地形：密度函数、噪声、材质规则、生物群系、雕刻、特征、区块 NBT 与 Anvil 区域文件；含 `qexed-world` CLI |
| `crates/kernel/` | `qexed_kernel` | 「万物皆插件」最小内核契约：`plugin.toml` 清单、生命周期与宿主、服务注册表、冷热事件总线、调度器、注册表、引擎槽、多世界契约、预算与插件路径 |
| `crates/plugin/` | `qexed_plugin`、`qexed_sdk_core`、`qexed_plugin_api`、`qexed_server`、`qexed_plugin_example`、`qexed_play_plugin`、`qexed_world_plugin`、`qexed_bench_plugins`、`qexed_native_abi`、`qexed_native_example` | 加载器/钩子聚合/生命周期、Core SDK、中性外部事件协议、插件化入口、内建与示例插件、基准与原生 ABI |
| `plugins/v4-compat/` | `qexed_v4_compat`（**独立工作区**） | 独立进程承载 v4 WASM 玩法插件（wasmtime 48、事件/宿主 API、经济与存储），不进入本体构建图 |
| `.opencode/docs/` | — | 插件系统设计草案（§0–§33）、RPG 插件能力矩阵、引擎参考分析等研发记录 |
| `.github/workflows/`、`scripts/` | — | CI 门禁（`println!` 扫描、Clippy `disallowed_macros`、`cargo build` 零警告）、PR 合并 QQ 群通知与配套脚本 |

分层关系：`qexed_network` 收发 `BytesMut` 帧并提供裸字节 hook（外部插件可在此实现多协议适配） → 各阶段 crate 按 779 权威基准处理状态机 → `qexed_hand` 编排连接（Login/Configuration/Play 仅放行 779） → `qexed_plugin`/`qexed_server` 把插件钩子聚合表与运行时接入 → `qexed_play_world`（经 `qexed_play_plugin`）与 `qexed_world`（经 `qexed_world_plugin`）提供可玩世界。

### 协议族与转译

当前内建仅放行 779（26.4.1）；协议数据表中其余 53 个协议在 Login / transfer 握手阶段即收到 `Unsupported protocol version`，多协议由外部裸字节插件/代理承担：

| 协议范围 | 当前服务端行为 |
| --- | --- |
| `4..=778` | Status 探测可通行；Login / transfer 在握手阶段以 `Unsupported protocol version` 断开（历史内建转译链已移除） |
| `779` | X25519/HKDF 分方向 AES、`setup_compression`、779 基准 Configuration → `minecraft:login`，779 原生可玩世界 |

历史记录（供参考，当前已移除）：原 `qexed_translate` 以 `TranslationChain` 组织相邻增量跳与 `764..=777` / 340 / 37 个旧协议投影；`qexed_protocol::version` 的 `ServerVersion`（默认 779）与 `CoreSdk` 主版本切换接口仍保留为协议工具能力，不再驱动内建转译。

**原生可玩世界当前仅 779 实测通过**（`qexed_play_world` 保留 `764..=779` 线格式构造能力）；`qexed_protocol` 中无法从 minecraft-data 可靠映射的复杂包仍以 OPAQUE `RestBuffer` 字节透传，分档见 `packets_manifest::PACKET_TIERS`。

---

## 插件系统：万物皆插件

### 运行时分层

`qexed_kernel::PluginRuntime` 定义六层；当前代码落地的加载器如下：

| 层 | 值 | 状态 |
| --- | --- | --- |
| T0 静态 Rust | `static` | `StaticLoader`：内建清单 + `plugins/<dir>/plugin.toml` 按 id 注册工厂 |
| T1 原生 `cdylib` | `native` | `NativeLoader`：`qexed_native_abi` C ABI v1，默认注册 |
| T2 WASM | `wasm` | 清单声明；实际由独立进程 `qexed_v4_compat`（wasmtime）承载，非本体内加载器 |
| T3 JVM / Bukkit 桥 | `jvm` | **未实现**（不能加载 `plugin.yml` / `org.bukkit.*` 的 jar） |
| T4 脚本 | `script` | 清单声明，无加载器 |
| 外部进程 | `process` | `ProcessLoader`：长度前缀帧协议 v1，默认注册 |

`PluginManager::new` 默认注册 `ProcessLoader` 与 `NativeLoader`；`qexed_server` 再追加 `StaticLoader` 并注册三个内建插件：

| 插件 id | 作用 |
| --- | --- |
| `qexed.world.vanilla` | 把 `qexed_world` 包装为 `ChunkSource`，安装为默认/回退区块引擎；多维度与自定义维度 void 区块 |
| `qexed.play.26_4_1` | 把 `PlayWorld`/`PlayWorldHooks` 包装为 `PlayHooks`，`PrimaryProtocolGate` 按主版本门控 |
| `qexed.example` | 示例插件：连接/Status/Login/Play 统计、Status JSON 追加字段、品牌改写、`TickEvent` 订阅 |

### 清单 `plugin.toml`

```toml
id = "acme.worldgen"
version = "0.1.0"
api = "0.1"                 # 内核 API 版本 KERNEL_API_VERSION
runtime = "process"         # static | native | process | wasm | jvm | script
entry = "acme-worldgen"     # 相对插件目录的可执行文件/动态库路径

[dependencies]
"qexed.world.vanilla" = "^0.1"

[provides]
services = ["qexed.chunk_source"]

[capabilities]
"registry.write" = ["acme:*"]
"fs.read" = ["data/**"]
"fs.write" = ["config/**"]
env = ["QEXED_WORLD_SEED"]
net = false
tick_budget_ms = 50.0
```

发现、清单解析、依赖拓扑、单插件失败隔离与失败回滚均由 `StaticLoader` / `PluginManager` / `PluginHost` 完成；插件在 `on_register` 中通过 `ctx.require::<HookRegistry>()`、`ctx.require::<CoreSdk>()` 取服务，并用 `ctx.on_cleanup` 注册回滚。`HookRegistry` 聚合 Status / Login / Configuration / Play / Connection / `PacketHook` 多插件钩子，发布统一冷事件（连接开关、握手、登录成败、Play 进出、`TickEvent`）。

### 内核与 Core SDK

- `qexed_kernel`：清单与生命周期状态机、类型化服务注册表、冷事件总线（优先级/取消）+ 热事件批量表（`RawId` 稠密索引）、tick 阶段调度器与系统描述符、只追加 `RawId` 注册表、可替换引擎槽（兼容/差分/回退）、`WorldDescriptor`/`WorldSource` 多世界契约、每插件预算与路径。
- `qexed_sdk_core::CoreSdk`：行为槽（replace/wrap/add/disable + 解析期拍平 `FlatBehaviorTable`）、批量 ABI v1（16B header + 96B 实体 / 20B 方块记录）、确定性命令缓冲、能力校验的注册表写、`FurnaceBatch`、`EngineHub`（区块/红石/寻路引擎热切换与回退）、临时/持久世界生命周期、`RemoteService` 远程互调、`ServerCommand` 注册表、服务端主版本门面。
- 服务端按 `QEXED_TICK_INTERVAL_MS`（默认 50ms）驱动 `run_live_tick`，发布 `TickEvent`，与每连接 Play 循环解耦。

### 外部进程插件（帧协议 v1）

任何语言/许可证的独立进程，只要在 `plugins/<dir>/` 放 `plugin.toml`（`runtime = "process"`）与可执行文件即可被自动发现、启用、禁用与回退到原版区块引擎：

- 帧 = `u32 body_len`（小端，上限 64 MiB）+ body；请求 body = `u8 version` + `u32 seq` + `u8 op` + 负载；响应 = `u8 version` + `u32 seq` + `u8 status` + 负载。
- op：`1` Ping、`2` GenerateChunk（seed + 维度 + 区块坐标，返回 26.4.1 命名 NBT）、`3` Shutdown、`4` Describe、`5` Call、`6` Notify；`status`：`0` 成功、`1` 失败（UTF-8 错误）、`255` 插件主动推送（`STATUS_PUSH`，转发为内核冷事件）。
- stdin/stdout 只承载帧，日志写 stderr；单连接串行、请求回显 `seq`，默认 30s 超时（超时杀进程并在下次调用重启），扩展 op 对旧 v1 插件向后兼容。
- 现成的实现：`qexed_v4_compat`（v4 WASM 玩法宿主，声明 `qexed.play.events` 服务）与可选的 GPL 世界生成插件 [qexed/qexed-pumpkin-worldgen](https://github.com/qexed/qexed-pumpkin-worldgen)。

### T1 原生 `cdylib` 插件（ABI v1）

`qexed_native_abi` 只依赖 `core`，所有跨边界结构体 `#[repr(C)]`，字符串为 UTF-8 `(ptr, len)`，输出缓冲采用两段式（先查询长度再写入）。`NativeLoader` 扫描 `runtime = "native"` 清单，自动补平台后缀（`.dll` / `.so` / `.dylib`）与 Unix `lib` 前缀，校验 `NATIVE_ABI_VERSION == 1`、`describe` 的 id/version 与清单一致、必需符号齐全，并把 `Library` 存入进程级缓存**永不 dlclose**。

必需符号：`qexed_native_abi_version`、`qexed_native_describe`、`qexed_native_create`、`qexed_native_register`、`qexed_native_enable`、`qexed_native_disable`、`qexed_native_unload`、`qexed_native_destroy`；可选：`qexed_native_tick`、`qexed_native_call`、`qexed_native_entity_tick_batch`、`qexed_native_generate_chunk`。

生命周期 `create(host_api) → register → enable → tick/call/... → disable → unload → destroy`；`NativeHostApi` 提供 log、config 读写、`call_service`、`register_command`、`register_tick`，并受清单能力约束。示例见 `qexed_native_example`（含 `plugin/plugin.toml` 与 README），端到端测试见 `qexed_plugin/tests/native_plugin.rs`。

### v4 WASM 玩法插件

29 个 v4 示例/玩法插件与 `qexed_plugin_sdk`、`qexed_plugin_api` 已迁至 [qexed/qexed-example-demo-plugins](https://github.com/qexed/qexed-example-demo-plugins)（SDK/API 为 MIT，其余按该仓库默认 MITNC 1.1）。

```bash
git clone https://github.com/qexed/qexed-example-demo-plugins.git
cd qexed-example-demo-plugins
rustup target add wasm32-unknown-unknown
cargo build --release --target wasm32-unknown-unknown
```

用 `QEXED_V4_WASM_DIR` 指向 `target/wasm32-unknown-unknown/release`；`plugins/v4-compat` 的测试在缺少 wasm 时优雅跳过。宿主侧通过 `qexed_plugin_api::bridge`（`ExternalEvent` / `ExternalAction` 批量 JSON）与 `qexed_play_world::external_bridge` 中性桥接，仅在进程插件声明 `qexed.play.events` 服务时启用，未安装时零开销。

---

## 世界生成与 Play 玩法

### `qexed_world`

`VanillaData::bundled()` 加载内嵌的官方 26.4.1 注册表与数据包（可由 `QEXED_WORLD_DATA` 覆盖）；`World::new` 按世界预设选择维度噪声设置，`generate_chunk` 产出地形（群系、噪声/密度、含水层、材质规则、雕刻、高度图），`generate_chunks` 额外执行 3×3 邻域的群系特征装饰（树、植被、矿石等）。`chunk::nbt` 序列化 `DataVersion=5141` 的 section，`region` 读写 Anvil `.mca`；`ChunkGenerationHook` 允许插件介入生成。结构放置与部分版本专属地表扩展尚未纳入管线。

`qexed-world` CLI 提供 `vanilla-data`、`parity`、`selfcheck`、`region-roundtrip` 四个子命令，用于数据包校验、与原版向量对齐和区域文件往返验证。项目验证记录中，优化后的地形生成在同机对比原版 26.4.1 Java 约 **2.0–2.2× 吞吐**（52 块 canonical NBT 指纹零差异）。

### `qexed_play_world`

按玩家 UUID 维护 `PlayerSession`，共享区块缓存与后台（`Weak` 工作线程 + 批量 `poll_ready_for`）流式加载/卸载队列，脏区块保留玩家改动。主要能力：

- 779 线格式编解码（`PalettedContainer`、光照 BitSet、区块 NBT → `level_chunk_with_light`），官方 `joined-26.4.1.jar` 导出的 `registry_779.gz`（block_states 37840 / items 1686 / heightmap_types 6 / biomes 68）；
- 创造即时破坏与 `use_item_on` 放置、`block_update` / `block_changed_ack`；生存模式计时挖掘、掉落、生命/饥饿/饱和/自然回复/摔落与虚空伤害、经验与时间同步；
- 聊天回显与广播、死亡 `player_combat_kill` 与重生 `respawn`、`keep_alive` RTT 与 `player_info_update` 延迟；
- 多世界：`dimension` 别名/类型 ID、按维度区块缓存与 `/dimension` 切换、跨维度 `Teleport`、自定义维度 void 区块与编辑区域保护；
- 配置驱动箱子菜单（`qexed_menus.toml`，默认关闭）、实体/NPC/BossBar/批量方块同步等宿主动作，以及经外部事件桥的 `PlayerAttack` / `BlockBreak` / `PlayerDeath` 等事件链；
- 持久化（仅显式存档目录启用）：`<save>/playerdata/<uuid>.dat` 与 `<save>/region/r.x.z.mca`；否则纯内存，不污染工作目录。

内置聊天命令（`/help` 可见）：

```
/help /list /version /plugins /seed /spawn /gamemode|/gm /tp|/teleport /give
/time set|add|query /kill /clear /xp|/experience /dimension|/dim|/world /server <name>
```

`/server <name>` 经 `bungeecord:main` 插件消息切换子服，目标名有非空/长度/控制字符校验。未声明的命令会回退给插件命令钩子。

---

## 测试基础设施：三层金字塔与开发约定

完整的测试纪律与提交规范见根目录 [CONTRIBUTING.md](CONTRIBUTING.md)，测试文件按方块/行为族分目录的约定见 `crates/status/qexed_play_world/tests/README.md`。核心约定：

- **进程内测试禁止 socket.io / TCP**：单元与集成测试不监听端口、不建真实连接（真实连接只属于 L3 E2E 与 `qexed_protocol_test` 工具）；
- **允许自造包与帧级协议断言**：测试可以直接构造 `VarInt(id) + payload` 入站帧，并对出站帧按 779 逐字段解码断言（字段布局对齐官方 codec，但不经过真实 socket 编解码）；
- **区块加载/卸载可测**：显式加载、按 NBT 插入、卸载、淘汰均有进程内 API；
- **虚拟玩家代替真玩家**：以虚拟玩家句柄驱动移动、交互、世界 tick 与退出。

### 三层测试金字塔

| 层 | 载体 | 特点 |
| --- | --- | --- |
| L1 纯逻辑 | `crates/block/qexed_block_test/` | 零网络、零区块引擎，`HashMap` 内存世界穷举方块规则 |
| L2 真实服务端（无 TCP） | `qexed_play_world::micro_world` + `micro_players` | 真实 `PlayWorld` + 完整 779 注册表，进程内直调，自造包 + 帧断言 |
| L3 真实客户端 E2E | `crates/plugin/qexed_server/tests/` | 启动真实 `qexed_server`，官方映射无头原版客户端进服 |

#### L1：纯逻辑（`qexed_block_test`）

`crates/block/qexed_block_test/tests/block_behavior_world.rs` 用一个 `HashMap` 实现的 `MemWorld` 实现 `qexed_block::traits::BlockWorldView`，配合 `state_for_placement` / `can_survive` / `update_shape` 等放置 API，穷举 1311 个方块的放置、支撑、形状与连接规则（红石线互连、栅栏/墙/玻璃板连接、楼梯朝向等）。

**为什么是独立 crate**：`qexed_block` 是零业务依赖的叶子 crate（`[dependencies]` 为空），行为测试却需要 `qexed_world` 提供真实区块视图；若把 `qexed_world` 放进 `qexed_block` 的 dev-dependencies，会与 `qexed_world → qexed_block` 形成依赖环。因此需要世界视图的行为测试单独放在 `qexed_block_test`。

```bash
cargo test -p qexed_block_test --test block_behavior_world
```

#### L2：真实服务端、无 TCP（`micro_world` / `micro_players`）

`qexed_play_world::micro_world` 提供 `MicroWorld`：无 TCP、无插件、无存档的微型 `PlayWorld` 夹具，使用完整 779 注册表（37,840 方块状态）。测试世界由一组**测试集插件**（`qexed_play_world::micro_plugins`，默认全启用）装配，可通过 opt-out 选择器按 ID **不启用**其中若干项：

| 插件 ID | 默认行为 | 不启用后 |
| --- | --- | --- |
| `qexed.test.void_chunks` | 注入纯空气 void 区块 NBT 替换默认区块创建 | 走 `CoreSdk` 默认区块引擎 |
| `qexed.test.main_player` | 生成默认 `MicroPlayer` 供 `place`/`use_item_on` 使用 | 需 `spawn_player` + `send_packet` 自造包 |
| `qexed.test.chunk_streaming` | 预填充视距区块，卸载时同步 `sent` 并发 `forget_level_chunk` | 卸载仅移除内存缓存，不生成流送帧 |
| `qexed.test.world_tick` | `tick()` 驱动全部在线玩家的世界 tick | `tick()` 为空操作，由测试自行驱动 `on_tick_for` |

```rust
let plugins = MicroPluginSet::without(["qexed.test.void_chunks"]);
let world = MicroWorld::with_plugins(plugins);
```

常用 API：

- 构造：`MicroWorld::new()`（1 区块空气世界）、`with_chunks(radius)`（`(2r+1)²` 方形空气世界）、`with_view_radius(radius)`（指定玩家视距，用于流送测试）、`with_chunk_source(view_radius, source)` 与 `with_void_chunks(view_radius)`（注入区块来源——真实世界扩展 API 替换默认区块创建，存档读写仍走原链路；返回 `None` 的坐标回退纯空气 void 区块）；
- 方块交互：`set_block(x, y, z, state_name)`、`place(clicked, face, hit, item_state_name)`（自造 `use_item_on` 放置包）、`place_with_facing(..., yaw, pitch)` / `set_player_facing(yaw, pitch)`（设置玩家放置面，yaw 0/90/180/270 = south/west/north/east）、`place_as(player, clicked, face, hit, item_name, Some((yaw, pitch)))`（以指定虚拟玩家身份放置并设置朝向）、`use_item_on_with(...)` / `use_item_on_with_for(...)`（手持指定物品右键，如打火石点 TNT）、`tick()` / `ticks(n)` / `tick_for(n)`（驱动红石/流体/随机刻/邻域更新）、`block(x, y, z)`（读状态名）；手动 tick 流用 `tick_stream()` 返回 `MicroTickStream`（`next_tick()` / `advance(n)` / `advance_20()` / `drive(n, callback)`，不绑定 20 TPS 实时循环；默认 void 世界 1 虚拟玩家 20 tick 实测 median 0.80ms / max 0.95ms，5ms 门禁见 `tests/micro_world_plugins.rs`）；
- 虚拟玩家（`micro_players`）：`spawn_player(name)` 返回 `VirtualPlayer` 句柄（移动/朝向/游戏模式/背包/退出），`send_packet(player, id, payload)` 直接造任意入站帧；
- 区块加载/卸载：`load_chunk(cx, cz)` / `unload_chunk(cx, cz)` / `unload_chunk_with_frames(cx, cz)` / `chunk_loaded(cx, cz)` / `prune_chunks(center, max_chunks)` / `insert_chunk_data(cx, cz, data)`；`chunk_state_snapshot(cx, cz)` 返回 `StrictChunkSnapshot`（全量逐坐标 `block_state_id` 含空气 + FNV-1a 全量哈希 + 区块内全部 BlockEntity 存在性/`id`/完整 NBT），`unload_chunk_roundtrip(cx, cz)` 的 `ChunkUnloadReport` 提供 `states_preserved()` / `block_entities_preserved()` / `preserved()` 共用严格对比函数；`with_plugins_and_save_dir(..., Some(dir))` 可验证卸载落盘与重载恢复；
- 严格时间/场景：`tick_for(n)` / `tick_for_with(n, hook)`（逐 tick 断言钩子）、`place_structure_strict(min, max, build)`（清除区域实体/计划刻/方块事件后摆结构并收敛红石）、`scheduled_ticks()` / `block_events()` / `fluid_queue()` 计划刻与事件队列可观测、`with_seed(plugins, seed)` 确定性种子、`record_frames(min, max, ticks)` 区域按 tick 全量方块录像；
- 帧断言助手：`micro_world::frames::block_updates` / `frames::acks`（`block_update` 与 `block_changed_ack`），以及 `micro_players` 模块的 `level_chunk_headers` / `forget_chunk_coords` / `add_entities` / `removed_entities` / `entity_events` / `entity_data_payloads`（779 逐字段解码摘要）；
- 实体检测：`entities()` / `entities_of(category)` / `primed_tnt()` 返回真实运行时实体快照（`category`、`entity_id`、坐标、类型、TNT 引信剩余 tick），覆盖 TNT / 自然生物 / 掉落物 / 经验球 / 投射物；`set_player_facing_for` / `set_player_position_for` 控制虚拟玩家朝向与位置。

示例测试：

```bash
cargo test -p qexed_play_world --test micro_world_demo
cargo test -p qexed_play_world --test micro_players_demo
cargo test -p qexed_play_world --test micro_world_plugins
```

#### 弱网模拟（`network_sim`）

`qexed_play_world::network_sim` 提供进程内弱网管道（高延迟/抖动/低带宽节流/丢包/乱序/复制/MTU 分片），全部基于虚拟时钟与 `PlayWorld` 进程内直调，无真实 TCP、确定性可重复；不接入任何运行时热路径（零默认开销）。`NetworkProfile`（含 `preset_3g` / `preset_lossy` / `preset_satellite`）+ `SimulatedLink`（单方向链路，`send` 调度、`flush(now)` 投递）+ `VirtualClient`（协议层虚拟客户端：造入站包经上行链路发送、服务端出站帧入下行链路，记录客户端视角收帧时序与 keepalive 悬挂）。场景套件见 `crates/status/qexed_play_world/tests/weak_network.rs`（9 项）：

```bash
cargo test -p qexed_play_world --test weak_network --offline
```

已知限制：服务端无 `block_update` 重发机制，客户端丢帧后只能靠重进（`on_exit` + `spawn_frames_for` 重发）恢复；keepalive RTT 用真实墙钟测量，虚拟时钟注入的延迟不体现在 RTT 数值里。

#### L3：真实客户端 E2E（`qexed_server` 集成测试）

`crates/plugin/qexed_server/tests/` 启动真实 `qexed_server` 进程并以真实/无头客户端进服：`play_break_place.rs`（官方映射客户端破坏/放置）、`play_fence_update.rs`（栅栏邻域更新）、`play_26_3.rs`（26.3 客户端 Play 流程，因依赖已删转译链而 `#[ignore]`，待外部裸字节协议插件恢复）；放置矩阵/朝向等更细的放置行为在 `crates/status/qexed_play_world/tests/placement_matrix.rs` 与 `placement_orientation.rs` 覆盖。旧协议转译链按版本抽测（`versioned_add_entity_e2e`，当前同需外部插件）：

```bash
cargo test -p qexed_server --test versioned_add_entity_e2e -- --nocapture
# 也可用 QEXED_E2E_VERSIONS=1.21.7,26.3,... 指定版本
```

### 数据 crate 接入状态

| crate | 数据规模 | 状态 |
| --- | --- | --- |
| `qexed_block` | 1311 方块 / 37840 状态；逐状态 `VoxelShape` AABB（`shape_boxes`）、`BlockMeta`/`BreakInfo`、方块实体行为、红石、随机刻/计划刻等全部行为层 | 已接入 `qexed_world` |
| `qexed_item` | 1686 物品 / 123 数据组件 | 独立静态层，业务接入推进中 |
| `qexed_entity` | 163 实体 / 40 属性默认值表 / 51 伤害类型 | 独立静态层，业务接入推进中 |

`qexed_world` 通过 `src/data/qexed_bridge.rs` **只读**接入 `qexed_block`：`verify_registry_alignment` 对全部 37,840 状态做两源（生成静态表 vs `reports/block_states.json`）零漂移校验，热路径 `is_air` 已迁移到 `qexed_bridge::is_air_state` 位集查询（`cargo test -p qexed_world --offline --locked` 13 套件通过）；注册表整合 phase 0 的只读校验与 `is_air` 查询已落地，其余查询助手（发光/不透明满方块/破坏信息/方块实体）仍待逐项接入调用点。

### Fuzzing

`fuzz/` 已落地独立 workspace 骨架（不进入服务端本体构建图，cargo-fuzz 惯例），当前依赖 `qexed_nbt` / `qexed_packet` / `qexed_play_world`（原 `qexed_translate` 依赖已随转译层移除，对应 `fuzz_translate` 目标待改接外部插件接口），规划 6 个 fuzz 目标：

| 目标 | 覆盖 |
| --- | --- |
| `fuzz_varint` | VarInt 编解码边界 |
| `fuzz_split_inbound` | 入站帧切分与状态机健壮性 |
| `fuzz_nbt` | 任意字节流 NBT 解码（崩溃/越界/无界循环） |
| `fuzz_outbound_roundtrip` | 出站帧编码往返不变量 |
| `fuzz_handle_inbound` | `PlayWorld` 入站包处理容错 |
| `fuzz_translate` | 跨协议帧双向转译（原面向 `qexed_translate`，现已移除；待外部裸字节插件接口接入） |

两种运行模式（见 `fuzz/Cargo.toml` 注释）：

- **libFuzzer**（nightly，Linux/macOS/WSL）：`cargo build --features libfuzzer --bins` 后 `cargo run --features libfuzzer --bin <target> -- -max_total_time=60`——`libfuzzer-sys` 与 `fuzz_targets/*` 二进制目标仅在 `libfuzzer` feature 下构建；
- **stable / Windows 回退长跑驱动**：`cargo test --manifest-path fuzz/Cargo.toml --features long-run`（`long-run` feature 加大迭代数，纯 Rust 实现，不依赖 libFuzzer/nightly）。

> 状态：6 个 `fuzz_targets/` 目标与 `.github/workflows/fuzz.yml` 已落地。已通过 Windows 回退驱动实测 1,800,000 iters / 54.6s / 0 panic，并在此期间修复 4 个真实健壮性缺陷（`qexed_packet::Vec<T>::deserialize` 无界 reserve、NBT `LIST(END,len>0)`、`qexed_nbt` 数组无界 `with_capacity`、qexed_packet NBT 截断长度 panic）。libFuzzer 模式需 nightly + cargo-fuzz（Linux/macOS/WSL），本环境未实跑；CI 在 Linux stable 上执行回退 smoke，并另设 nightly libFuzzer 每目标 60s 深跑任务。

---

## 测试工具与验证口径

### `qexed_test_world_editer`：独立方块测试世界编辑器

独立于标准 Play 世界的轻量 crate：摆放方块后导出零依赖 `.rs` 结构文件，`qexed_block_test` 等测试 crate 可直接 `include!`。内置 `FrameRecorder` 录像机：按 tick 保存指定区域全部方块信息（如 tick=1 泥土 → tick=55 草方块），`block_at(tick, pos)` / `changes(from, to)` 精确断言，也可 `to_rust_source()` / `write_rs()` 导出为 `.rs` 录像文件。

```rust
use qexed_test_world_editer::{BlockEditor, FrameRecorder};
let mut editor = BlockEditor::new("clock");
editor.set(0, 0, 0, "minecraft:stone");
editor.write_rs("tests/structures/clock.rs", "&'static str")?;
```

### `qexed_test_world_editer`：GameTest 风格测试世界编辑器

与标准原版 Play 世界区分的编辑模式：启动 `qexed_server` 时设置 `QEXED_TEST_WORLD_EDITOR=1`，
世界改为空白区块，玩家以创造模式进服并在快捷栏 0 获得可用的 `minecraft:debug_stick`：

```powershell
$env:QEXED_TEST_WORLD_EDITOR=1
cargo run --release -p qexed_server
```

用标准 Minecraft 26.4.1 客户端进服后，按 Minecraft Wiki 调试棒语义编辑方块状态：
- 左键敲击方块：切换选中的方块状态键；
- 右键使用方块：循环当前键的有效值（潜行反向；当前实现未读取潜行标志，固定正向循环）。

摆好结构后用指令导出零依赖 `.rs` 文件（默认输出到 `test_structures/<名称>.rs`，
可用 `QEXED_TEST_WORLD_EXPORT_DIR` 覆盖），`qexed_block_test` 等 crate 直接 `mod` 使用：

```
/testworld_export <名称> [x1 y1 z1 x2 y2 z2]
```

同时 `qexed_test_world_editer` 库提供 `BlockEditor` 与 `FrameRecorder`，可在测试中直接生成/录制 `.rs` 结构。

### `qexed_protocol_test`

以真实客户端身份探测服务器，协议工具自身覆盖 `qexed_packet_id_table::all_protocols()` 的 54 个协议；其中 `--self-test` 连接内建 `qexed_hand` 时仅 779 可进入 Play（其余协议在 Login 被拒，Status 仍全协议可探测）：

```bash
# 内置 qexed_hand 全版本自测（Status + Login）与在线模式自测
cargo run -p qexed_protocol_test -- --self-test
cargo run -p qexed_protocol_test -- --self-test --online

# 探测外部服务器（--version 游戏版本或 --protocol 协议号）
cargo run -p qexed_protocol_test -- --addr 127.0.0.1:25565 --version 26.4.1 --username Steve
cargo run -p qexed_protocol_test -- --addr 127.0.0.1:25565 --all-protocols --mode status

# 映射版无头原版客户端（默认 26.4.1；支持 39 个官方映射版本名 + 20 个社区 Yarn 版本名）
cargo run -p qexed_protocol_test -- --headless-self-test
cargo run -p qexed_protocol_test -- --headless-self-test --headless-version 1.18.2
cargo run -p qexed_protocol_test -- --headless --addr 127.0.0.1:25566 --mode login --username Steve

# 一次性并行全版本矩阵：54 协议真实 TCP 客户端 + 34 官方映射 + 20 社区映射无头原版客户端
cargo run -p qexed_protocol_test -- --all-versions-parallel --jobs 8 --json
# 可选辅助诊断（默认关闭，较慢）
cargo run -p qexed_protocol_test -- --vanilla-oracle --self-test
cargo run -p qexed_protocol_test -- --all-versions-parallel --matrix-oracle
```

主要选项：`--mode status|login|all`、`--compression`、`--timeout`、`--idle-ms`、`--no-strict-play`、`--no-keep-alive`、`--json`、`--quiet`、`--headless-version <V>`；完整列表见 `--help` 或 `crates/protocol/qexed_protocol_test/README.md`。

验证体系分两层：**自研全版本真实 TCP 客户端**（逐帧按 `(protocol, stage, direction, name)` 查表反查）与**映射版无头原版客户端**（运行该版本原版 `Connection` / `ClientConnection`、Netty 管线与 `STREAM_CODEC`）。34 个具备 Mojang 官方映射的协议（`498..=779`）以官方映射客户端进服，逐版扫过 39 个官方映射版本名；其余 20 个协议（1.7.2–1.14.3）走 Legacy Fabric Yarn / Fabric Yarn 扁平化社区映射，报告明确标注 `mapping="community-yarn"`，与 `mojang-official` 严格区分。`headless_client/` 下还有 `client_agent/`（ASM 9.9 Java Agent，真实 `Main` 进程 + `--quickPlayMultiplayer`、窗口探针、包事件与崩溃捕获）和 `VerifyPlayPacket` / `VerifyChunkSection` / `DecodeChunk` 等官方 codec 逐字节校验工具。

`--vanilla-oracle` / `--matrix-oracle` 的 ASM 反射帧解码仅作辅助诊断，不代表完整无头原版客户端连接证明。历史矩阵实测（依赖已删内建转译链，当前不成立）：`54/54 passed (jobs=8, elapsed=74939ms)`、`no-headless=0`。

### `qexed_bench`

Core SDK 批量基准工具（`crates/plugin/qexed_bench_plugins`）：

```bash
cargo run -p qexed_bench_plugins --bin qexed_bench -- all --strict --json
# 场景：all|zombies|furnaces|redstone|hot-events|registry|tick|empty-tick|plugin-call
# 选项：--count --ticks --active --idle --regions --entries --strict --json
```

`--strict` 使用保守的 smoke 门禁阈值做回归报警，不等同于设计文档的硬件验收目标；`plugin-call` 场景会输出 `plugin-call`、`plugin-call-sdk`、`plugin-call-require` 三条调用路径的开销。三个基准插件（`qexed.bench.zombies` / `qexed.bench.furnaces` / `qexed.bench.redstone`）同时也是 T0 清单与行为槽/引擎中间件的示例。

### `qexed-perf-report`

性能报告生成器（`crates/plugin/qexed_perf_report`），把真实硬件/运行态与 `playworld_bench` 场景结果汇总为机器可读与人类可读报告，并附跨平台轻量 CPU 采样火焰图：

```bash
# 默认进程内运行真实 chunk-encode 轻量场景（32 区块 × 8 轮）并采样，输出到 reports/perf/
cargo run -p qexed_perf_report --bin qexed-perf-report -- --out-dir reports/perf

# 用 qexed-bench-playworld --json --out 的 JSONL / JSON 数组 / 单对象作为场景输入
cargo run -p qexed_perf_report --bin qexed-perf-report -- --input path/to/scenarios.jsonl --out-dir reports/perf
# 进程内运行指定真实场景以采集该场景调用栈（--bench-scenario all|chunk-encode|chunk-stream|...）
cargo run -p qexed_perf_report --bin qexed-perf-report -- --bench-scenario play-tick --bench-ticks 120 --profile-hz 100 --out-dir reports/perf
```

真实能力口径：

- **硬件与运行态**：逻辑核心数（`available_parallelism`）、进程亲和核心数（Windows `GetProcessAffinityMask` / Linux `Cpus_allowed_list`；macOS 为 `null`）、CPU 型号/架构、总内存与进程 RSS/峰值内存（GB，Windows 工作集 / Linux `VmRSS`+`VmHWM` / macOS `task_info`+`getrusage`）、OS 版本、`rustc` 版本与 host、构建 profile、报告生成时间（ISO8601 UTC）。不可用字段保持 `null` 并在 `memory_source` 说明口径，不填伪造值。
- **场景输入规模与延迟门禁**：逐场景记录玩家数、区块数、视距、方块编辑数、tick 数、实体数、元素/迭代/worker 数、生成/预热区块数、RPC 次数、字节数、帧数及 `counters` 中其余数值指标；汇总 avg/p50/p95/p99/p999/max/total 延迟（ms）、TPS 估算、写放大与 2.0× 门禁（cached 模式）、p99 门禁阈值 `strict_limit_ms`、`invariants_ok` 与门禁判定（无阈值时只统计、不判定通过）；门禁口径参考 `crates/plugin/qexed_bench_plugins/PLAYWORLD_BENCH.md`。
- **火焰图**：跨平台轻量采样（Windows `StackWalk64` / Linux、macOS `ITIMER_PROF` + `SIGPROF`）聚合成 folded stack 与 SVG/HTML 火焰图；输出 `report.json`、`report.md`、`report.html`、`flamegraph.folded`、`flamegraph.svg`、`flamegraph.html`（进程内跑 bench 时另有 `bench_scenarios.jsonl`），默认目录 `reports/perf/` 已加入 `.gitignore`。
- **限制（如实说明）**：仅用户态轻量采样，**不是** `perf`/eBPF/DTrace，不含内核栈、硬件性能计数器与精确指令级归因；符号名依赖 PDB/DWARF，无调试符号时退化为地址帧；极短负载（<50ms）样本量有限；无样本时不生成火焰图文件，不伪造结果。详细选项见 `crates/plugin/qexed_perf_report/README.md` 或 `--help`。

### 其它验证入口

- `cargo test --workspace`：单测 + 集成测试（含 `qexed_server/tests/play_break_place.rs` 真实官方映射客户端进服破坏/放置、`velocity_proxy.rs` 真实 Velocity 代理 + RCON、`live_tick.rs`、`paper_config_rcon.rs`、`native_plugin.rs`、`process_call.rs` 等）。
- `qexed_log/tests/no_print_macros.rs`：`cargo test --workspace` 内强制的日志规范守卫。
- 测试相关环境变量：`QEXED_TEST_PROCESS_CHUNK_BIN`（进程插件 fixture 二进制）、`QEXED_V4_WASM_DIR`、`QEXED_REAL_CLIENT_MC_DIR`（真实客户端 Agent E2E）、`QEXED_NATIVE_TEST_LIB`。

---

## 日志与代码规范

Rust 源码中**禁止使用标准库 `println!` / `print!`（含 `std::` 前缀形式）与 `eprintln!` / `eprint!`**。完整规范见 [CONTRIBUTING.md §2](CONTRIBUTING.md#2-终端输出与日志规范强制)。三道强制检查：

1. `cargo test --workspace` 中的 `crates/log/qexed_log/tests/no_print_macros.rs` 守卫；
2. GitHub Actions `.github/workflows/no-println.yml`（push / PR 到 `r1` 及 `workflow_dispatch`）**双重扫描**：`crates/` 与 `plugins/` 下所有 `.rs` 的 `println!`/`print!`/`eprintln!`/`eprint!`，以及 `qexed_server` 运行时依赖闭包内的 `qexed_log::stdout_line` / `stdout_write` / `stderr_line` / `stderr_write` 与直接 `std::io::stdout` / `std::io::stderr` 写入；
3. Clippy：根 `clippy.toml` 与 `plugins/v4-compat/clippy.toml` 的 `disallowed-macros` + `[workspace.lints.clippy] disallowed_macros = "deny"` 及各成员 `[lints] workspace = true`：

```bash
cargo clippy --workspace --all-targets -- -D clippy::disallowed_macros
cargo clippy --manifest-path plugins/v4-compat/Cargo.toml --all-targets -- -D clippy::disallowed_macros
```

替代方案：

- 运行日志：入口先 `qexed_log::init().await?`（读取 `<QEXED_CONFIG_ROOT>/log.toml`，默认 `./log/qexed.log`，控制台 + 轮转文件，模块名经 `qexed_language` 汉化），代码统一用 `log::{trace,debug,info,warn,error}!`；
- CLI 结构化 stdout：用 `qexed_log::stdout_line` / `qexed_log::stdout_write`，保持机器可解析格式。**仅限独立 CLI 工具、示例与测试**；`qexed_server` 运行时闭包（主二进制及其普通依赖）禁止任何直写 stdout/stderr 的调试输出，调试信息一律走 `log::debug!` / `tklog::debug!`；
- `build.rs` 的 Cargo 指令：通过 `writeln!(std::io::stdout().lock(), ...)` 输出。

编辑器：VSCode（`.vscode/settings.json` + `extensions.json`）、Zed（`.zed/settings.json`）已把 rust-analyzer 的 `check.command` 设为 `clippy` 并关联根与 `plugins/v4-compat` 两个 Cargo 项目；Neovim / Helix / RustRover 等请同样设置 `check.command = "clippy"`（需 `rustup component add clippy`）。此外 `.github/workflows/qqbot-pr-message.yml` 在 PR 合并时向 QQ 群发送 Markdown 通知（`scripts/qq_group_md.sh`，见 `docs/github/warning-about-qqbot.md`）。

---

## 已知限制与边界

- **项目仍处早期研发**：`version 0.0.1`，API 与线格式实现持续演进；两个入口的定位不同，`qexed_hand` 单独运行时不含插件、世界与玩法逻辑。
- **原生可玩世界当前仅 779 放行**：自维护转译层 `qexed_translate` 已移除，非 779 在 Login/Configuration/Play 握手阶段以 `Unsupported protocol version` 断开；`qexed_play_world` 虽保留 `764..=779` 线格式构造能力，但 764..=778 进服需外部裸字节插件/代理承担转译。
- **没有 Bukkit/Paper JVM 桥（T3）**：不能加载 `plugin.yml` / `org.bukkit.*` 的 Java jar；现有 Paper 插件生态需重写为 Rust T0 / 原生 / 进程插件。WASM 玩法由独立的 GPL 进程 `qexed_v4_compat` 承载，不是本体 WASM 加载器。
- **玩法是轻量实现，不是完整原版**：合成/熔炉/红石/实体 AI 等尚未纳入 Play 循环；仅生存模式放置消耗物品，掉落、死亡消息、伤害来源、放置目标等有明确简化（见 `.opencode/docs/plugin-system-design.md` §26.6 与 `.opencode/docs/rpg-plugin-capabilities.md` 的 P0–P3 路线图）。
- **持久化默认关闭**：只有显式存档目录（`QEXED_PLAY_SAVE_DIR` / `QEXED_SAVE_DIR` 或显式 `QEXED_ROOT`）才写 `playerdata` 与 `.mca`，否则纯内存。
- **无头原版客户端测试有外部前置**：需要 JDK >= 25、Gradle、对应版本的官方映射运行库或社区 Yarn 映射运行库；社区映射方案不冒充 Mojang 官方映射，1.9/1.9.1/1.9.2/1.9.3 还使用 1.9.4 Yarn 回退 + 结构发现。
- 结构放置、下界地形约 0.92% 方块差异、部分多插件并发传送与菜单配置细节等仍是已知待办，记录于 `.opencode/status.md`、`.opencode/todo.md` 与 `.opencode/sync-issues.md`。

---

## 许可

- 本体 workspace：MIT（根 `LICENSE`；`qexed_config` / `qexed_toml` / `qexed_config_macros` / `qexed_nbt` 各自附带 MIT `LICENSE`）。
- `plugins/v4-compat`：GPL-3.0-or-later（独立工作区，不进入服务端本体构建图）。
- [qexed-example-demo-plugins](https://github.com/qexed/qexed-example-demo-plugins)：仓库默认 MITNC 1.1，其中 `qexed_plugin_sdk` / `qexed_plugin_api` 为 MIT。
- [qexed-pumpkin-worldgen](https://github.com/qexed/qexed-pumpkin-worldgen)：GPL-3.0-only 的独立进程世界生成插件。

协议数据、注册表与 codec 依据 minecraft-data、Mojang 官方映射 jar、VanillaGradle 与 Legacy Fabric Yarn / Fabric Yarn 社区映射；设计取舍与验证记录见 `.opencode/docs/plugin-system-design.md`、`.opencode/status.md` 及各 crate 的模块文档。
