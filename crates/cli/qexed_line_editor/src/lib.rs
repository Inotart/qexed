//! `qexed_line_editor`：与真实终端 I/O 解耦的交互式命令行输入库（参考 bash）。
//!
//! - [`term::TermReader`] / [`term::TermWriter`] 抽象键盘输入与 ANSI 重绘输出；
//!   库内不直接写 stdout/stderr，服务端可注入 `log::*` 合规输出通道；
//! - [`editor::LineEditor`] 提供行编辑、历史与 Tab 补全状态机，可用内存字节序列完整测试；
//! - [`complete::CompletionSpec`] 从动态命令表与参数补全回调收集候选；
//! - [`term::enter_raw_mode`] 提供跨平台（Windows `SetConsoleMode` + VT 输入，
//!   Unix `termios` raw mode）的 RAII raw mode 守卫；非 TTY 时返回 `Err` 以走降级路径。

pub mod color;
pub mod complete;
pub mod editor;
pub mod history;
pub mod keys;
pub mod term;

pub use color::{ANSI_RESET, color_disabled_by_env, minecraft_to_ansi, strip_formatting_codes, visible_width};
pub use complete::{
    Completer, Completion, CompletionSpec, TokenContext, common_prefix, filter_candidates,
    format_candidates, merge_candidates, tokenize_prefix,
};
pub use editor::{LineEditor, ReadOutcome};
pub use history::History;
pub use keys::Key;
pub use term::{
    ByteQueue, FALLBACK_COLUMNS, MemoryReader, MemoryWriter, RawModeGuard, StdinReader, TermReader,
    TermWriter, TermWriteAdapter, cursor_position, display_width, enter_raw_mode,
    format_candidates_for_width, stdin_is_tty, strip_ansi, terminal_size, truncate_to_width,
    usable_width, visual_rows,
};
