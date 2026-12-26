# 同步问题（阻断项）

## SI-1：浅屿闲游 5 服 Paper 插件无法迁移到 qexed（M30 S30.4.2）

- 状态：blocked（未解决）
- 实测：`E:\浅屿闲游` 的 5 个目标服共 144 个 Paper 插件 jar（57 个插件名，见 `E:\浅屿闲游\test_reports\2026-11-27\qexed_migration_report.md`），已迁移 0 个。
- 原因：`qexed` 当前插件运行时仅支持 T0 静态 Rust 插件与 `runtime = "process"` 粗粒度外部进程插件；设计文档 `.opencode/docs/plugin-system-design.md` 中的 Bukkit/Paper JVM 桥（T3 JVM）尚未实现，不能加载 `plugin.yml` / `org.bukkit.*` 的 Java jar。
- 已尝试/已做：完整回滚副本 `E:\浅屿闲游\.qexed-rollback-20261226-222903`、`stack_ctl.py --engine qexed`、重建 `qexed_server.exe`、安装 `qexed.world.pumpkin`、5 服启动 + Velocity/Geyser 联调 + 26.1 客户端 E2E 全部通过。
- 下一步（需用户决策或新建里程碑）：
  1. 实现 Bukkit/Paper API 子集桥（T3 JVM），再按 B1/B2/B3 批次逐个加载现有 jar；或
  2. 将 57 个插件按批次用 Rust T0/进程插件重写（工作量极大，且需覆盖 `QexedCore`/`pyrpc`/`Database` 等跨服与存储底座）；或
  3. 暂按报告第 1 节回滚到 Paper，仅保留 qexed 协议投影与切换脚本成果。
- 风险：当前 5 服 qexed 进程处于运行状态，仅基础世界/连通性可用，RPG 玩法插件未生效；生产开放前必须解决或回滚。

## SI-2：真实网易基岩客户端直连未实机验证

- 状态：unverified（环境限制）
- 原因：Velocity/ViaVersion 最高协议 775；实际链路 Bedrock→Geyser→Velocity→775→qexed 后端，本轮已用 26.1（775）原版无头客户端经真实 Velocity 代理验证 775→779 投影与 modern forwarding，但未启动网易基岩客户端做画面级回归。
