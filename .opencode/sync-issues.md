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

## SI-3：PR 创建身份 Qexed Doc Bot 凭据缺失（M31 T31.3）

- 状态：blocked（需要用户提供 GitHub App 凭据）
- 现象：本机已创建 PR #42（https://github.com/qexed/qexed/pull/42），但作者为 Inotart 账号；已搜索环境变量、~/.config、~/.ssh、仓库与临时目录，未找到 App ID 6401059 / Client ID Iv23livUMdLeFqFEixg9 对应的 App 私钥或安装令牌（gh auth status 仅登录 Inotart；无 App 凭据）。
- 已做：PR 标题/正文/验证证据/兼容性图片与游戏视频链接均已附上；示例仓库 qexed-example-demo-plugins（0406b97）与 qexed-pumpkin-worldgen（09b9427/8ab89cd）已由 Inotart 推送；origin/r1 代码/文档分离提交已推送。
- 下一步：用户提供 Qexed Doc Bot App 私钥（PEM）后，可用 App JWT 获取 installation token 并由机器人重建/接管 PR；或接受现有 PR。
