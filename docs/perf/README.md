# docs/perf — CI 性能报告产物

本目录内的 `report.md`、`report.json`、`flamegraph.svg` 由 GitHub Actions 工作流
`.github/workflows/perf-report.yml` 自动采集并由 `github-actions[bot]` 在 PR 合并后
直接提交更新，**由 CI 自动更新**，请勿手工编辑（手工修改会在下次发布时被覆盖）。

- 零自定义 Secrets：全程使用 Actions 内置的 `GITHUB_TOKEN`（身份为
  `github-actions[bot]` / `41898282+github-actions[bot]@users.noreply.github.com`，
  不是 `qexed[bot]`），无需配置 PEM 私钥或任何 Secret。
- PR 阶段：安全采集工作流以 `contents: read` 运行并把报告与 `pr_number.txt` /
  `pr_head_sha.txt` 上传 Artifact；两段式 `workflow_run` 在可信上下文中以
  `pull-requests: write` 把报告发布到 PR 评论区（含唯一标记
  `<!-- QEXED_PERF_REPORT -->`，同一 PR 复用并更新该评论，不刷屏），兼容 fork PR，
  不 checkout PR head 代码，不修改仓库内任何已跟踪文件。
- 合并后：Bot 通过 Git Data API 在 `r1` 分支创建 commit（不创建 PR，author/committer
  均为 `github-actions[bot]`，提交信息含 `[skip-perf]` 防循环），把 `reports/perf/`
  产物写入本目录；blob SHA 相同则幂等跳过。
- 数据口径：采集运行在 CI runner（ubuntu-latest），其 CPU / 核心数 / 内存与本机及运行中的
  5 服不同，不可作为本机基准；火焰图为跨平台用户态轻量采样，非 perf / eBPF / DTrace，
  不含内核栈与硬件性能计数器；极短负载样本量有限，无样本时不生成火焰图文件。
- 完整原始产物（含 `report.html`、`flamegraph.folded`）见对应 Actions 运行的 Artifact
  `qexed-perf-report`。
