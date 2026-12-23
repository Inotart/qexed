## M1: 完善 qexed_protocol_test 全版本真实客户端测试工具 | status: completed
### T1.1: 实现全版本真实客户端库与 CLI | status: completed
- [x] S1.1.1: 实现版本分类、线格式辅助与真实客户端状态机（status/login/configuration/play）
- [x] S1.1.2: 实现本地服务器 harness 与全版本套件驱动
- [x] S1.1.3: 实现 CLI（连接外部服务器 / --all-protocols / --self-test）
- [x] S1.1.4: 编写全版本集成测试与 README
- [x] S1.1.5: 编译、运行全部测试与 CLI 实测验证

## M2: 接入原版 Minecraft 无头客户端测试（VanillaGradle） | status: completed
### T2.1: 搭建 VanillaGradle 无头客户端 | status: completed
- [x] S2.1.1: 配置 org.spongepowered.gradle.vanilla 并验证能构建运行
- [x] S2.1.2: 实现无头原版客户端（Status/Login/加密/压缩/Configuration/Play）
### T2.2: 集成到 qexed_protocol_test 库与 CLI | status: completed
- [x] S2.2.1: Rust 侧启动/管理无头客户端并解析 JSON 报告
- [x] S2.2.2: 新增集成测试、CLI 选项与 README 更新
### T2.3: 全量验证 | status: completed
- [x] S2.3.1: 无头原版客户端实测进服并通过 cargo check/test --workspace

## M3: 按 VanillaGradle 官方映射支持矩阵落地映射版无头客户端并修复 1.18.2 进服失败 | status: completed
### T3.1: 校准 VanillaGradle 支持边界 | status: completed
- [x] S3.1.1: 研读 WorkBuddy 调研结论：0.2.x 覆盖 1.14.4/19w36a+（官方映射起点），0.3.x 仅 26.1-snapshot-1+，1.14.4 以下无官方映射
- [x] S3.1.2: 本机实测 VanillaGradle 0.2.1 成功准备 1.18.2 JOINED 官方映射客户端
### T3.2: 修复 1.18.2（协议 758）维度 NBT 缺陷 | status: completed
- [x] S3.2.1: 为 757/758 提供含 min_y=-64、height=384、logical_height=384 与 #infiniburn 的 dimensionCodec 与 dimension NBT
- [x] S3.2.2: 添加独立 golden 与 NBT 字段回归测试，保持 1.16/1.17 布局不变（10/10 通过）
### T3.3: 1.18.2 映射版无头原版客户端端到端验证 | status: completed
- [x] S3.3.1: 构建 1.18.2 官方映射运行库并编译 HeadlessVanillaClient118（gradle installRuntimeLibs BUILD SUCCESSFUL）
- [x] S3.3.2: Rust 侧启动 1.18.2 无头原版客户端实测进服，验证真实原版解码器接受 Join Game（CLI --headless-version 1.18.2 outcome=Play）
- [x] S3.3.3: 添加 1.18.2 端到端集成测试并保留回归（headless_vanilla_1_18_2_accepts_dimension_nbt_and_joins 通过）
### T3.4: 文档与全量验证 | status: completed
- [x] S3.4.1: 更新 README、context.md、status.md，明确 VanillaGradle 支持边界与真实覆盖范围，停止将反射 oracle 当作全版本证明
- [x] S3.4.2: 运行 cargo check/test --workspace、Java 构建与 CLI 实测，核对 TODO 与验证清单

## M4: 修复 1.17 维度 NBT 并实现一次性并行全版本矩阵测试 | status: completed
### T4.1: 1.17（755/756）原版解码器定位与修复 | status: completed
- [x] S4.1.1: 以 1.17.1 官方映射运行库确认 DimensionType.CODEC 强制 min_y/height 且 infiniburn 仍无 # 前缀
- [x] S4.1.2: 新增 1.17 专用 CODEC_117_NBT(823 B)/DIM_117_NBT(293 B)，同步 qexed_translate 与 qexed_door golden 与独立回归测试
- [x] S4.1.3: 构建 HeadlessVanillaClient117 并实测 1.17.1 原版客户端进服成功（actor 验证 outcome=Play, min_y=0/height=256/logical_height=256）
### T4.2: 一次性并行全版本矩阵测试 | status: completed
- [x] S4.2.1: 实现 matrix.rs 与 CLI --all-versions-parallel（有界并发、gradle 准备串行化、54 协议真实客户端 + 原版 codec 诊断 + 映射版无头客户端）
- [x] S4.2.2: 并行 actor 实测 26.4.1 / 1.18.2 / 1.17.1 / 54 协议矩阵并完成全量 cargo check/test --workspace（54/54 passed, 16.4s, headless=Play @ 755/756/758/779）

## M5: 所有具备 Mojang 官方映射的版本（34 协议 / 39 版本名）全部使用官方映射无头原版客户端 | status: completed
### T5.1: 校准官方映射硬边界与逐版本运行库构建 | status: completed
- [x] S5.1.1: 按 `qexed_packet_id_table` 实际数据校准 34 个官方映射协议（498..=779）与 20 个无官方映射协议（4,5,47,107,108,109,110,210,315,316,335,338,340,393,401,404,477,480,485,490），作废此前 38/16 口径
- [x] S5.1.2: 4 个并行 actor 在线 `installRuntimeLibs` 构建全部 39 个官方映射版本名（含次版本别名）的 `joined-<V>.jar`；记录 1.7.2..1.14.3 无官方映射的客观限制（用户已标注「1.7到1.14.4 已处理」），不以自研 TCP 客户端冒充官方映射原版客户端
### T5.2: 按协议族实现官方映射无头原版客户端驱动 | status: completed
- [x] S5.2.1: `HeadlessVanillaClientAny.java` 纯反射驱动覆盖 Mode A（`setProtocol`，1.14.4..1.20.1）、Mode C（`ConnectionProtocol` channel attributes，1.20.2/1.20.3）、Mode B（`ProtocolInfo`，1.20.5+）；26.4/26.4.1（X25519/HKDF）、1.18.2、1.17.1 保留强类型版本专属驱动
- [x] S5.2.2: Rust 侧 `official_mapped_version_names()` 白名单与 `run_headless_client_for_version()` 按版本选驱动并接入 `--all-versions-parallel`；34 协议矩阵中 `headless=Play`，20 协议 `headless=no-mojang-mappings`
### T5.3: 多 actor 逐版本实测与全量验证 | status: completed
- [x] S5.3.1: 39 个官方映射版本名逐版 `--headless-version <V> --headless-self-test --mode login` 全扫 39/39 `outcome=Play ok=true`（`sweep_final.log`），26.4（778）以 `ModernX25519` 进服成功
- [x] S5.3.2: 版本专属 Join Game codec NBT 由官方 joined jar 生成并同步 golden/快照指纹；`cargo check --workspace --all-targets`、`cargo test --workspace`、`cargo build -p qexed_door -p qexed_protocol_test`、`--all-versions-parallel --jobs 8`（54/54 passed, 34 headless=Play, 58.6s）与 README/status/context/readme 文档同步完成

## M6: 更新根目录 readme.md 反映项目当前真实状态 | status: completed
### T6.1: 核查现状并更新文档 | status: completed
- [x] S6.1.1: 依据 Cargo.toml / crates / .opencode 状态修订 `readme.md`（仅改该文件，不提交）
- [x] S6.1.2: Commander 审阅 diff、核对命令与状态依据并验收

## M7: 1.7.2–1.14.3（20 协议）走社区映射方案，补齐映射版无头原版客户端进服证据 | status: completed
### T7.1: 社区映射运行库流水线 | status: completed
- [x] S7.1.1: 下载 20 协议各代表版本官方混淆 client jar 与社区 Yarn 映射（Legacy Fabric Yarn / Fabric Yarn），用 TinyRemapper 产出 named jar 与 community-libs 运行库
- [x] S7.1.2: 兼容 1.7.x / 1.8 / 1.9–1.12.2 / 1.13.x / 1.14.x 各代运行库依赖与启动方式
### T7.2: 社区映射无头原版客户端驱动 | status: completed
- [x] S7.2.1: 实现 `HeadlessVanillaClientCommunity.java` 纯反射加载 Yarn named 原版 `ClientConnection`/`NetworkState`/包 codec，覆盖 Status/Login(RSA-AES)/压缩/Play 与 1.7.x–1.14.x 差异
- [x] S7.2.2: 输出标准 `QEXED_HEADLESS_REPORT:` JSON（标明 community-yarn 映射来源），可独立 CLI 运行与逐版实测
### T7.3: Rust 集成与并行矩阵 | status: completed
- [x] S7.3.1: `headless.rs` 支持社区映射版本选择与运行库准备，`--headless-version` 白名单扩展；矩阵对 20 协议运行社区映射无头原版客户端并明确区分官方/社区映射
- [x] S7.3.2: 同步单元测试/集成测试与 golden 断言（含 1.9.1 G3/G4 `dimension:i32` 边界修复与 golden 同步）
### T7.4: 逐版实测与全量验证 | status: completed
- [x] S7.4.1: 20 个协议逐版 `--headless-self-test` 实测进服成功（20/20 outcome=Play），并记录社区映射版本来源（`sweep_community_final.log`）
- [x] S7.4.2: `cargo check/test --workspace`、`--all-versions-parallel --jobs 8`（54/54 且 34 官方 + 20 社区 headless=Play）与文档同步

