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
