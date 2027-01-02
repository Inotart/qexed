# qexed_line_editor

面向 `qexed_server` 的交互式终端行编辑库，参考 bash 的编辑与补全体验。

## 设计要点

- **终端 I/O 解耦**：`TermReader` / `TermWriter` trait 负责原始字节输入输出；
  ANSI 重绘、候选列表、行编辑与历史完全在库内完成，不直接写 stdout/stderr。
  服务端注入 `log::*` 输出通道，避免违反 `qexed_server` 运行时依赖闭包的直写 stdout/stderr 禁令。
- **跨平台**：Unix 使用 `libc` 的 `termios` raw mode + `poll`，Windows 使用 `kernel32` 的
  `SetConsoleMode` + `ENABLE_VIRTUAL_TERMINAL_INPUT`；`enter_raw_mode()` 在非 TTY 时返回 `Err`。
- **补全动态化**：`CompletionSpec` 接收命令名列表与参数补全闭包，由调用方从真实命令表 /
  插件命令注册表 / 在线玩家 / 配置收集候选，库负责前缀过滤、去重排序、公共前缀与列出选项。

## 功能

- 行编辑：左右移动、Home/End、Backspace/Delete、Ctrl+A/E/K/U/W/Y、Ctrl+L、上下历史；
- 历史：去重、容量限制、可选文件持久化；
- Tab：唯一候选直接补全并加空格，多候选补公共前缀并列出选项后重绘当前行；支持引号内空格与转义；
- 安全处理：Ctrl+C 中断当前行、Ctrl+D 空行 EOF、Esc 不吞后续按键。

## 测试

```sh
cargo test -p qexed_line_editor --offline --locked
cargo clippy -p qexed_line_editor --all-targets --offline --locked -- -D warnings
```
