# 贡献指南（Contributing to qexed）

感谢你愿意为 qexed 提交代码、文档或问题反馈。本项目采用 **MIT License**，参与贡献即表示你同意以相同许可证发布你的贡献。

提交 Issue、Pull Request 或参与评审时，请遵守以下约定。

---

## 1. 行为准则

- 技术讨论对事不对人，**禁止任何人身攻击、侮辱、骚扰、歧视或恶意带节奏**。
- 评审意见请给出可操作的原因与依据；对不同意见保持尊重。
- 维护者有权关闭违反本准则的 Issue / PR。

---

## 2. 终端输出与日志规范（强制）

### 2.1 禁止直接使用标准输出宏

仓库内**禁止**使用以下宏直接向终端输出：

- `println!`
- `print!`
- `eprintln!`
- `eprint!`

无论代码位于库、二进制、示例还是测试辅助代码中，都请使用日志门面：

- 普通运行日志：`log::{trace, debug, info, warn, error}!`
- 调试信息：`log::debug!()` 或 `tklog::debug!()`
- 需要接入 `qexed_log::init()` 的日志服务时，日志统一由 `log` / `tklog` 输出。

### 2.2 `bin qexed_server` 运行时禁止绕过日志系统输出

启动 `qexed_server` 所涉及的所有代码（即 `qexed_server` 的普通依赖闭包内的库、主二进制及其被调用的模块）**禁止**：

- 调用 `qexed_log::stdout_line` / `qexed_log::stdout_write` / `qexed_log::stderr_line` / `qexed_log::stderr_write`；
- 直接写 `std::io::stdout` / `std::io::stderr`；
- 以任何形式输出不经 `log` / `tklog` 的调试、探针或诊断文本。

下面日志中的 `[probe] ...` 行属于**违规示例**：

```text
09:52:59 [INFO]  [qexed_server] qexed_server listening on 0.0.0.0:25565
09:52:59 [INFO]  [qexed_server] Done (0.407s)! For help, type "help"
09:52:59 [INFO]  [qexed_server] qexed_server console ready (type `help` or `stop`)
[probe] creative packet slot=36 count=1 payload=[00, 24, 01, cf, 06, 00, 00]
```

正确写法示例：

```rust
// 正确：走 log / tklog 日志系统
log::debug!("creative packet slot={slot} count={count}");
tklog::debug!("creative packet payload={payload:02x?}");
```

`qexed_log::stdout_line` 等函数**仅限独立 CLI 工具、示例或测试**用于机器可解析的结构化输出，不得出现在 `qexed_server` 运行时链路中。提交前可运行：

```bash
cargo test -p qexed_log --test no_print_macros --locked
```

CI 的 `no-println` 工作流也会执行同样的扫描（包括 `qexed_server` 依赖闭包检查）。

---

## 3. 不要提交本机环境或服务端生成的文件

请勿把你本机的环境配置、运行产物或服务端自动生成的文件混入 PR，例如：

- `qexed_config` 在 `config/xxx.toml` 等路径生成的配置文件；
- `logs/`、`log/` 运行日志与本地 `log.toml` 变体；
- 本地世界存档、`world/`、区域文件；
- `ops.json`、`serverconfig.json` 等仅属于你本地服的文件；
- `target/`、临时测试输出、IDE/编辑器局部配置、`.env` 等。

提交前请检查 `git status`，只暂存本次改动所需的源码、资源与文档。必要时把它们加入 `.gitignore`，但不要把私人环境配置强行提交进仓库。

---

## 4. 测试样例修改说明

如果 PR 修改了任何测试样例（包括断言、fixture、测试数据、期望输出、测试辅助函数），**必须在 PR 描述中说明为什么修改**：

- 修复了哪个 bug，导致旧断言本身错误或不完整；
- 对应 Minecraft 26.4.1 原版行为 / Wiki / 协议依据；
- 新增了什么覆盖场景；
- 是否会影响其他测试或外部兼容性。

不接受“为了让测试通过而删断言/弱化断言”的提交；如确需调整，请给出充分依据。

弱网（高延迟/丢包/乱序等）场景请使用 `qexed_play_world::network_sim` 的进程内虚拟时钟管道（`weak_network.rs` 套件），不要为弱网测试引入真实 TCP 或真实 sleep。

---

## 5. 纯文本文档 PR

仅修改文档、注释、说明文本等不涉及代码逻辑的 PR：

- 仍需保证**人类可读**：结构清楚、语句通顺、标题明确、代码块格式正确；
- 避免大段无意义重复、乱码、机器生成后未经校对的文本；
- 中文/英文均可，且同一文档内尽量保持一致；
- 确保 Markdown 渲染正常（标题层级、表格、代码块闭合）。

---

## 6. 不要提交 AI 工作区文件

以下属于 AI 工具/代理的本地工作区或缓存，**不要提交到仓库**：

- `.codex/`
- `.claude/`
- `.opencode/`
- 类似的 AI 代理状态目录、会话记录、草稿计划等。

> 说明：本项目不禁止使用 AI 辅助编写代码；**禁止的是把 AI 工作区/会话缓存混入仓库**。AI 辅助生成的代码由提交者自行审核并承担正确性与许可证责任。

---

## 7. 许可证要求（MIT）

本项目使用 MIT License。请勿提交任何会让本库许可证“变质”的代码或资源，例如：

- 直接复制 GPLv3 / AGPLv3 等强 Copyleft 许可的代码；
- 引入来源不明、无许可或禁止再分发的代码/数据/二进制；
- 将受限资产（未授权的贴图、声音、数据包等）直接提交进仓库。

引用或改写第三方代码时，请确认其许可证与 MIT 兼容，并在需要时保留版权声明与来源说明。Minecraft 原版数据的使用也请遵守项目既有约定，不要加入侵权资源。

---

## 8. 代码必须人类可读

- 命名清晰，表达意图；避免无意义缩写、复制粘贴残留、死代码和调试探针。
- 注释解释“为什么”而非逐行复述代码；临时 hack 必须写清原因与清理条件。
- 遵循项目已有代码风格与模块分层（生成层与手写层分离，不手改生成物）。
- 提交前清理调试输出、未使用导入/变量、临时 `probe` 与本地路径。
- 大改动请拆分合理提交，保证提交信息能说明改动目的与验证方式。

---

## 9. 跨平台兼容性

代码需考虑 **Windows、macOS、Linux** 等平台的兼容性：

- 优先使用 Rust 标准库与跨平台 API；路径操作使用 `Path`/`PathBuf`，避免硬编码 `/`、盘符或特定 shell 命令。
- 涉及平台差异时使用 `#[cfg(target_os = "...")]` / `#[cfg(unix)]` / `#[cfg(windows)]` 条件编译，并为不支持的平台提供编译通过的回退实现。
- 如必须使用平台限定代码（例如 `asm!`、内联汇编、WinAPI、Unix 系统调用、特定架构优化、外部二进制调用），**必须在同一个提交/PR 中说明**：
  - 为什么必须使用该平台限定方案；
  - 其他平台（Windows/macOS/Linux 等）如何兼容或有条件编译/回退行为；
  - 是否补充了对应测试或 CI 说明。
- 不要依赖仅在某平台可用的路径分隔符、换行符或文件锁语义；读写的文件换行请遵循项目现有约定（源码 LF）。

---

## 10. 提交前检查清单

- [ ] 没有新增 `println!` / `print!` / `eprintln!` / `eprint!`
- [ ] `qexed_server` 运行时链路没有使用 `qexed_log::stdout_line` 等函数或直接写 stdout/stderr；调试信息使用 `log::debug!` / `tklog::debug!`
- [ ] 没有提交本地环境/服务端生成文件（`config/*.toml`、`logs/`、`world/`、`ops.json` 等）
- [ ] 没有提交 `.codex/`、`.claude/`、`.opencode/` 等 AI 工作区文件
- [ ] 测试样例有改动时，PR 描述中写明原因与依据
- [ ] 仅文本改动的 PR 人类可读、格式正确
- [ ] 没有引入 GPLv3/AGPLv3 或来源不明、与 MIT 不兼容的代码/资源
- [ ] 代码可读、无调试残留、无死代码
- [ ] 跨平台兼容；如使用 `asm!` 或平台限定代码，已在同一提交说明兼容方案
- [ ] 本地通过相关测试与 `cargo clippy --workspace --all-targets --locked -- -D warnings`

推送前建议执行：

```bash
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo build --workspace --all-targets --locked
```

---

再次感谢你的贡献！请在 Issue / PR 中保持友善、专业与耐心。
