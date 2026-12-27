# Qexed 
基于Rust的一个MC服务端

> 目前的版本命名规划是根据重做次数的，R1是V6的下一次重做版本，V1是第7个版本。
> 旧版本 Qexed 在归档仓库里面 [qexed/qexed-archive](https://github.com/qexed/qexed-archive)

Qexed 是一个 Rust Cargo workspace（`edition = 2024`，version `0.0.1`，MIT，作者 InotArt），
以「协议 779（26.4.1）为权威语义层 + 多版本网络协议测试/转译」为主要方向，
提供可运行的 `qexed_door` 协议入口与 `qexed_protocol_test` 测试工具；**目前尚不可用于正式游玩**。
> QQ交流群：1139174607

目前目标:
| 目标 | 描述 | 备注 | 已完成 |
| --- | --- | --- | --- | 
| Config | 配置文件系统 | `qexed_toml` / `qexed_config` / `qexed_config_macros` 已实现（默认值合并、保注释、机密拆分、`app_config` 宏），由 `qexed_doc`、`qexed_language`、`qexed_network` 使用；`qexed_door` 启动仍以环境变量为主 | [√] |
| Config | 配置文件系统API | 基础 API（`qexed_config::Config`、`*_at` 方法、`app_config` 宏）已具备；面向插件的配置 API 待插件系统 | [-] |
| NetWork-Api | 网络APi | `qexed_network` 已实现 TCP 绑定、VarInt 帧读写、协议版本协商、连接状态与 `PacketTranslator` 转译钩子，并已被 status 层使用；面向插件的网络 API 待插件系统 | [-] |
| Packet | 数据包结构定义器 | `qexed_packet` / `qexed_packet_macros` / `qexed_nbt` / `qexed_packet_id_table` / `qexed_version`，含基础编解码与 54 协议全版本包 ID 表 | [√] |
| Protocol | 各版本的MC数据包协议 | `qexed_protocol` 覆盖协议 `4..=779`（1.7.2..26.4.1）共 54 协议、305 个 `(name, stage, direction)` 组合；复杂包部分为 OPAQUE 字节透传，仅作协议测试基准 | [-] |
| Protocol-Test | 使用原版客户端测试服务端网络协议正确性 | `qexed_protocol_test` 提供 54 协议自研真实 TCP 客户端；34 个具备 Mojang 官方映射的协议（498..=779，1.14.4..26.4.1）全部以官方映射无头原版客户端端到端实测进服（39 个版本名逐版全扫），其余 20 个协议（1.7.2–1.14.3）全部以社区 Yarn 映射无头原版客户端实测进服（20 个版本逐版全扫，标注 `community-yarn`） | [√] |
| Protocol-Translate | 各版本网络数据包翻译器 | `qexed_translate` 以 779 为权威语义层提供增量转译链与静态映射表，已接入 `qexed_door`；仍处极早期，主要覆盖登录/配置与部分 Play 帧，`759..=763`（1.19–1.20）已换用对应版本官方 codec 生成的注册表 NBT 并通过官方映射无头原版客户端进服验证 | [-] |
| Protocol-Api | MC数据包协议API | 未开始，需配套 `插件系统` 设计 | [] |
| Language | 多语言输出日志(i18n) | `qexed_language` 库已实现（内嵌 zh-CN/en 兜底、本地缓存与语言服务器拉取、schema 汉化），尚未接入服务端启动与日志输出 | [-] |
| ChunkSummon | 区块生成功能 | 规划中，尚未完成 | [] |
| Plugin-Core | 插件核心系统 | 未开始 | [] |
| Plugin-Manager | 插件管理器 | 未开始 | [] |
| Doc | 配置文档与 schema 生成 | `qexed_doc` / `qexed_doc_macros` 已实现 autodoc schema、TypeScript 与值校验导出 | [√] |
| 其他已有功能 | / | 暂未规划，优先旧版本已有目标 | [] |

## 仓库结构

Workspace 成员按目录分组（`crates/*/*`）：

| 目录 | 主要 crate | 用途 |
| --- | --- | --- |
| `crates/config/` | `qexed_toml`、`qexed_config`、`qexed_config_macros` | TOML 保格式合并、机密字段拆分、声明式配置框架与属性宏 |
| `crates/data_analysis/` | `qexed_nbt`、`qexed_packet`、`qexed_packet_macros`、`qexed_packet_id_table`、`qexed_version` | NBT 读写、包编解码与宏、全版本包 ID / 版本数据表 |
| `crates/doc/` | `qexed_doc`、`qexed_doc_macros` | 配置文档 schema、TypeScript 与值校验 |
| `crates/language/` | `qexed_language` | 多语言翻译与 schema 汉化 |
| `crates/log/` | `qexed_log` | 全局日志服务（tklog + `log` 门面）、CLI stdout 通道、禁用 `println!`/`print!` 守卫 |
| `crates/network/` | `qexed_network` | TCP 绑定、帧读写、协议版本协商与转译钩子 |
| `crates/plugin/` | `qexed_plugin`、`qexed_sdk_core`、`qexed_native_abi`、`qexed_native_example`、`qexed_server` | 插件加载器/管理器与 Core SDK、T1 原生 `cdylib` C ABI v1 与示例插件、插件化服务端入口 |
| `crates/protocol/` | `qexed_protocol`、`qexed_protocol_test` | 全版本包定义；协议测试库与 CLI（`headless_client/` 为 VanillaGradle Java 工程） |
| `crates/status/` | `qexed_door`、`qexed_auth`、`qexed_status`、`qexed_login`、`qexed_configuration`、`qexed_play`、`qexed_translate` | TCP 入口与连接流程编排、认证、各阶段处理、相邻版本转译层 |

## 插件运行时

插件清单 `plugin.toml` 的 `runtime` 字段决定加载方式（`PluginManager::new` 默认注册 `ProcessLoader` 与 `NativeLoader`，T0 静态插件由服务端内建工厂注册）：

| runtime | 说明 |
| --- | --- |
| `"static"` | T0 静态 Rust 插件，编译期接入、零 FFI 开销，如原版世界与 26.4.1 Play 插件 |
| `"process"` | 外部进程插件，通用帧协议 v1 + 子进程隔离，任意语言/许可证 |
| `"native"` | T1 原生 `cdylib` 插件，基于 `qexed_native_abi` v1 C ABI 同进程调用；受信任插件，将动态库与 `plugin.toml` 放入 `<QEXED_ROOT>/plugins/<dir>/` 即自动加载，示例见 `crates/plugin/qexed_native_example` |
| WASM（v4-compat） | 独立工作区 `plugins/v4-compat`，承载旧版 29 个 WASM 示例插件（见下节） |

## v4 示例插件

29 个 v4 示例/玩法插件与 `qexed_plugin_sdk`、`qexed_plugin_api` 已迁至独立仓库
<https://github.com/qexed/qexed-example-demo-plugins>。其中 `qexed_plugin_sdk` 与 `qexed_plugin_api`
以 MIT 许可发布，其余插件按该仓库默认 MITNC 1.1 许可。

构建 29 个 WASM 插件：

```powershell
git clone https://github.com/qexed/qexed-example-demo-plugins.git
cd qexed-example-demo-plugins
rustup target add wasm32-unknown-unknown
cargo build --release --target wasm32-unknown-unknown
```

`plugins/v4-compat` 测试通过环境变量 `QEXED_V4_WASM_DIR` 指向上述仓库的
`target/wasm32-unknown-unknown/release`；未设置且本地缺少 29 个 `.wasm` 时相关测试会优雅跳过。

## 日志规范（禁止使用标准库 `println!` / `print!`）

Rust 源码中**禁止使用标准库 `println!` / `print!` 输出到 stdout**：不得出现
`println!(...)`、`std::println!(...)`、`print!(...)`、`std::print!(...)`。
由以下三道检查强制保证：

- `cargo test --workspace` 中的 `crates/log/qexed_log/tests/no_print_macros.rs` 守卫；
- GitHub Actions workflow `.github/workflows/no-println.yml`，在 `push` / `pull_request` 到 `r1`
  （以及手动 `workflow_dispatch`）时扫描 `crates/` 与 `plugins/` 下所有 `.rs` 源码（跳过 `target/`）；
- Clippy 编译期检查：根 `clippy.toml` 与 `plugins/v4-compat/clippy.toml` 中的 `disallowed-macros`
  （`std::println`、`std::print`）配合根 `[workspace.lints.clippy] disallowed_macros = "deny"`
  及各成员 `[lints] workspace = true`（`plugins/v4-compat/Cargo.toml` 为 `[lints.clippy]`），
  本地运行：

```powershell
cargo clippy --workspace --all-targets -- -D clippy::disallowed_macros
cargo clippy --manifest-path plugins/v4-compat/Cargo.toml --all-targets -- -D clippy::disallowed_macros
```

### 编辑器提示

使用 rust-analyzer（需先 `rustup component add clippy`）：VSCode 已配置 `.vscode/settings.json`
（推荐扩展见 `.vscode/extensions.json`），Zed 已配置 `.zed/settings.json`，均将
`check.command` 设为 `clippy` 并关联根与 `plugins/v4-compat` 两个 Cargo 项目；
Neovim / Helix / RustRover 等请在 rust-analyzer 初始化选项中设置 `check.command = "clippy"`。
由于 `clippy.toml` 的 `disallowed-macros` 与 `deny` lint，输入 `println!` / `std::println!` /
`print!` / `std::print!` 时编辑器会立即显示红色 **error** 诊断。

替代方案：

- 服务端与库运行日志：入口先 `qexed_log::init().await?`（读取 `<QEXED_CONFIG_ROOT>/log.toml`，
  默认 `./log/qexed.log`，控制台与轮转文件同时输出），代码统一用
  `log::{trace,debug,info,warn,error}!`；
- CLI 结构化 stdout（JSON、协议行、benchmark 输出）：用 `qexed_log::stdout_line` /
  `qexed_log::stdout_write`，保持机器可解析格式；
- `build.rs` 的 Cargo 指令（`cargo:rerun-if-changed=...`）：通过
  `writeln!(std::io::stdout().lock(), ...)` 输出。

## 构建与测试

```powershell
cargo check --workspace --all-targets
cargo test --workspace
cargo build -p qexed_protocol_test --bin qexed_protocol_test
```

运行协议入口 `qexed_door`（配置通过环境变量，如 `QEXED_BIND` 默认 `0.0.0.0:25565`、
`QEXED_ONLINE_MODE` 默认 `false`、`QEXED_COMPRESSION_THRESHOLD` 默认 `256`，
完整列表见 `crates/status/qexed_door/src/main.rs`）：

```powershell
cargo run -p qexed_door
```

## 协议测试用法

`qexed_protocol_test` 覆盖数据表中的全部 54 个协议（`4..=779`，1.7.2..26.4.1）：

```powershell
# 内置 qexed_door 全版本离线自测（Status + Login，54 协议）与在线模式自测
cargo run -p qexed_protocol_test -- --self-test
cargo run -p qexed_protocol_test -- --self-test --online

# 探测外部服务器（可用 --version 游戏版本或 --protocol 协议号）
cargo run -p qexed_protocol_test -- --addr 127.0.0.1:25565 --version 26.4.1 --username Steve
cargo run -p qexed_protocol_test -- --addr 127.0.0.1:25565 --all-protocols --mode status

# 映射版无头原版客户端（默认 26.4.1；--headless-version 支持 39 个官方映射版本名与 20 个社区 Yarn 映射版本名）
cargo run -p qexed_protocol_test -- --headless-self-test
cargo run -p qexed_protocol_test -- --headless-self-test --headless-version 1.18.2
cargo run -p qexed_protocol_test -- --headless-self-test --headless-version 1.17.1
cargo run -p qexed_protocol_test -- --headless-self-test --headless-version 1.9.1
cargo run -p qexed_protocol_test -- --headless --addr 127.0.0.1:25566 --headless-version 1.18.2 --mode login --username Steve

# 一次性并行全版本矩阵：54 协议真实客户端 + 34 协议官方映射 + 20 协议社区 Yarn 映射无头原版客户端（oracle 诊断默认关闭）
cargo run -p qexed_protocol_test -- --all-versions-parallel
cargo run -p qexed_protocol_test -- --all-versions-parallel --jobs 8 --json
# 可选诊断（默认关闭，较慢）：ASM 反射帧解码 oracle
cargo run -p qexed_protocol_test -- --vanilla-oracle --self-test
cargo run -p qexed_protocol_test -- --all-versions-parallel --matrix-oracle
```

无头原版客户端对 1.14.4+ 通过 `org.spongepowered.gradle.vanilla` 拉取 Mojang 官方映射运行库，
需要 JDK >= 25（可用 `QEXED_JAVA_HOME` 指定）与 Gradle；首次运行由 Rust 侧自动执行
`gradle installRuntimeLibs`，可用 `QEXED_HEADLESS_CLIENT_DIR` 覆盖工程目录。
1.7.2–1.14.3 无 Mojang 官方映射，使用 Mojang 官方混淆 client jar + Legacy Fabric Yarn / Fabric Yarn
扁平化社区映射（`headless_client/tools/community/prepare.ps1` 与 TinyRemapper 生成
`build/community-libs/<V>/flat-named-<V>.jar`），由 `HeadlessVanillaClientCommunity.java` 纯反射驱动原版
`ClientConnection` 与包 codec；报告明确标注 `mapping="community-yarn"`，不冒充官方映射。

驱动分工：`HeadlessVanillaClientAny.java` 通用反射驱动加载对应版本官方映射 `joined-<V>.jar`
的原版 `Connection`、Netty 管线、加密/压缩与包 codec（Mode A `setProtocol` 1.14.4..1.20.1、
Mode C `ConnectionProtocol` channel attributes 1.20.2/1.20.3、Mode B `ProtocolInfo` 1.20.5+）；
26.4 / 26.4.1（X25519/HKDF）、1.18.2、1.17.1 使用强类型版本专属驱动
`HeadlessVanillaClient.java` / `HeadlessVanillaClient118.java` / `HeadlessVanillaClient117.java`。
Join Game 注册表 NBT 由官方 joined jar 经 `gen_codec.py` / `GenCodecForVersion.java` 生成到
`crates/status/qexed_translate/assets/codec/<V>.nbt`。

`--headless-self-test --headless-version <V>` 支持 `official_mapped_version_names()` 中的 39 个官方映射版本名
（实测 39/39 Play，26.4（778）亦以 `ModernX25519` 进服成功）及 `community_mapped_versions()` 中的
20 个社区 Yarn 映射版本名（实测 20/20 Play）。`--all-versions-parallel --jobs 8` 实测
`54/54 passed (jobs=8, elapsed=74939ms)`：34 个官方映射 `headless=Play`、20 个社区映射
`headless=Play[community-yarn]`、`no-headless=0`。
更多参数（`--mode`、`--compression`、`--no-strict-play` 等）可运行
`cargo run -p qexed_protocol_test -- --help` 或查阅 `crates/protocol/qexed_protocol_test/README.md`。

## 已知限制与支持边界

- **服务端尚不可用于正式游玩**：`qexed_door` 是协议流程入口（默认断开文案 `This server is not accepting players yet.`），没有世界、区块生成与玩法逻辑。
- **协议与翻译层极早期**：779 为权威语义层，部分复杂包以 OPAQUE 尾字段字节透传；转译链主要覆盖登录/Configuration 与部分 Play 帧，`759..=763`（1.19–1.20）已换用对应版本官方 codec 生成的注册表 NBT 并通过官方映射无头原版客户端进服验证。
- **映射覆盖边界**：54 协议中 **34 个（498..=779，1.14.4..26.4.1）具备 Mojang 官方映射**，已全部以官方映射无头原版客户端端到端实测进服（`outcome=Play ok=true`）；39 个官方映射版本名逐版全扫 39/39 Play，26.4（778）亦以 `ModernX25519` 进服成功。其余 **20 个协议**（4, 5, 47, 107, 108, 109, 110, 210, 315, 316, 335, 338, 340, 393, 401, 404, 477, 480, 485, 490；1.7.2–1.14.3）无 Mojang 官方映射，按用户要求走社区 Yarn 映射方案：以 Legacy Fabric Yarn / Fabric Yarn 扁平化映射无头原版客户端实测进服，20 个代表版本逐版全扫 20/20 Play，报告与矩阵均明确标注 `community-yarn`，与 `mojang-official` 严格区分。Mojang 官方映射自 1.14.4 起发布；VanillaGradle 0.2.x 最低 `19w36a`（特例 `1.14.4`），0.3.x 最低 `26.1-snapshot-1`。`--vanilla-oracle` / `--matrix-oracle` 的 ASM 反射帧解码仅作辅助诊断；`--all-versions-parallel` 覆盖 54 协议映射版无头原版客户端（34 官方 + 20 社区），但不代表 54 协议全部为官方映射覆盖。
- **未开始的部分**：插件系统（`Plugin-Core` / `Plugin-Manager` / `Protocol-Api`）、区块生成（`ChunkSummon`）；`qexed_language` 尚未接入服务端日志输出。

文档：<https://doc.qexed.com> · 仓库：<https://github.com/qexed/qexed>
