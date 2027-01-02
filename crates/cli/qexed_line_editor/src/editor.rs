//! 行编辑状态机：与具体终端 I/O 完全解耦，可通过单键或字节序列驱动。

use std::sync::Arc;

use crate::color::{ANSI_RESET, color_disabled_by_env, minecraft_to_ansi, visible_width};
use crate::complete::{Completer, common_prefix, tokenize_prefix};
use crate::history::History;
use crate::keys::Key;
use crate::term::{
    FALLBACK_COLUMNS, TermReader, TermWriter, TermWriteAdapter, cursor_position,
    format_candidates_for_width, terminal_size, usable_width, visual_rows,
};

use std::fmt::Write as _;
use std::io::Write as _;

/// 一次 [`LineEditor::read_line`] 的结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadOutcome {
    /// 用户提交了非空或空行（不含行尾换行）。
    Line(String),
    /// Ctrl+C：中断当前行，清空缓冲，调用方可继续读取下一行。
    Interrupted,
    /// EOF（Ctrl+D 在空行，或输入流结束）。
    Eof,
}

/// 交互式行编辑器。
pub struct LineEditor<R, W> {
    reader: R,
    writer: W,
    prompt: String,
    buffer: Vec<char>,
    cursor: usize,
    history: History,
    history_cursor: Option<usize>,
    draft: String,
    completer: Option<Arc<dyn Completer>>,
    kill_ring: String,
    /// 上一次探测到的终端尺寸 `(列, 行)`；`None` 表示尚未探测。
    last_size: Option<(u16, u16)>,
    /// 可注入的终端尺寸提供者（默认 `terminal_size()`），便于无终端单测。
    width_provider: Option<Box<dyn Fn() -> Option<(u16, u16)>>>,
    /// 是否启用 TUI 自身着色（需 writer 支持 ANSI 且未设置 `NO_COLOR`）。
    color_enabled: bool,
    /// 当前展示在提示符上方的多候选列表（供 resize 后按新列宽重排）。
    shown_candidates: Vec<String>,
    /// 候选列表在旧列宽下占用的物理行数。
    candidate_rows: usize,
    /// 提示符+输入行在旧列宽下占用的物理行数。
    draw_rows: usize,
    /// 光标相对提示符块首行的行偏移（0 开始）。
    cursor_row: usize,
    /// 光标所在物理行的列偏移（0 开始）。
    cursor_col: usize,
    /// 光标是否已位于提示符块首行且旧块已清空。
    at_block_start: bool,
}

impl<R: TermReader, W: TermWriter> LineEditor<R, W> {
    /// 构造编辑器。
    pub fn new(reader: R, writer: W, prompt: impl Into<String>) -> Self {
        Self {
            reader,
            writer,
            prompt: prompt.into(),
            buffer: Vec::new(),
            cursor: 0,
            history: History::new(History::DEFAULT_LIMIT),
            history_cursor: None,
            draft: String::new(),
            completer: None,
            kill_ring: String::new(),
            last_size: None,
            width_provider: None,
            color_enabled: false,
            shown_candidates: Vec::new(),
            candidate_rows: 0,
            draw_rows: 0,
            cursor_row: 0,
            cursor_col: 0,
            at_block_start: false,
        }
    }

    /// 注入历史（可来自持久化文件）。
    pub fn with_history(mut self, history: History) -> Self {
        self.history = history;
        self
    }

    /// 注入补全器。
    pub fn with_completer(mut self, completer: Arc<dyn Completer>) -> Self {
        self.completer = Some(completer);
        self
    }

    /// 注入终端尺寸提供者（返回 `(列, 行)`，非 TTY 返回 `None`）。
    /// 未注入时默认调用 [`terminal_size`]。
    pub fn with_width_provider(
        mut self,
        provider: impl Fn() -> Option<(u16, u16)> + 'static,
    ) -> Self {
        self.width_provider = Some(Box::new(provider));
        self
    }

    /// 启用提示符与 Tab 候选列表的 ANSI 着色；非 ANSI 输出汇或 `NO_COLOR` 下自动退化为纯文本。
    pub fn with_color_enabled(mut self, enabled: bool) -> Self {
        self.color_enabled = enabled;
        self
    }

    fn colors_active(&self) -> bool {
        self.color_enabled && !color_disabled_by_env() && self.writer.supports_ansi()
    }

    fn colored_prompt(&self) -> String {
        if self.colors_active() {
            format!("\x1b[36m{}\x1b[0m", self.prompt)
        } else {
            self.prompt.clone()
        }
    }

    /// 当前历史引用。
    pub fn history(&self) -> &History {
        &self.history
    }

    /// 当前历史可变引用。
    pub fn history_mut(&mut self) -> &mut History {
        &mut self.history
    }

    /// 当前编辑缓冲的文本。
    pub fn line(&self) -> String {
        self.buffer.iter().collect()
    }

    /// 在外部日志输出之后重新绘制提示符与当前编辑缓冲（供服务端命令响应后恢复 TUI）。
    pub fn redraw_prompt(&mut self) {
        self.redraw();
        let _ = self.writer.flush();
    }

    /// 主动探测窗口尺寸变化；若列数/行数变化则清理旧行并重绘提示符、输入与候选。
    /// 供服务端在执行命令或等待异步日志期间收到尺寸变化通知时调用。
    pub fn refresh_size(&mut self) {
        self.check_resize();
    }

    /// 光标位置（字符索引）。
    pub fn cursor(&self) -> usize {
        self.cursor
    }

    /// 底层输出汇引用（便于调用方 flush 或检查）。
    pub fn writer(&self) -> &W {
        &self.writer
    }

    /// 底层输出汇可变引用。
    pub fn writer_mut(&mut self) -> &mut W {
        &mut self.writer
    }

    /// 连续读取按键直到提交一行、中断或 EOF；每次等待按键前检测窗口尺寸变化。
    pub fn read_line(&mut self) -> ReadOutcome {
        loop {
            self.check_resize();
            let Some(key) = self.reader.read_key() else {
                return ReadOutcome::Eof;
            };
            if let Some(outcome) = self.feed_key(key) {
                return outcome;
            }
        }
    }

    /// 处理单个按键；仅在提交/中断/EOF 时返回 `Some`。
    pub fn feed_key(&mut self, key: Key) -> Option<ReadOutcome> {
        match key {
            Key::Char(c) => {
                self.buffer.insert(self.cursor, c);
                self.cursor += 1;
                self.redraw();
            }
            Key::Enter => {
                self.move_to_block_end();
                let line = self.line();
                if self.writer.supports_ansi() {
                    let _ = self.writer.write_bytes(b"\r\n");
                } else {
                    let _ = self.writer.write_line(&format!("{}{line}", self.prompt));
                }
                let _ = self.writer.flush();
                self.history.add(&line);
                self.history_cursor = None;
                self.draft.clear();
                self.buffer.clear();
                self.cursor = 0;
                self.shown_candidates.clear();
                self.candidate_rows = 0;
                return Some(ReadOutcome::Line(line));
            }
            Key::Backspace => {
                if self.cursor > 0 {
                    self.cursor -= 1;
                    self.buffer.remove(self.cursor);
                    self.redraw();
                }
            }
            Key::Delete => {
                if self.cursor < self.buffer.len() {
                    self.buffer.remove(self.cursor);
                    self.redraw();
                }
            }
            Key::Left => {
                if self.cursor > 0 {
                    self.cursor -= 1;
                    self.redraw();
                }
            }
            Key::Right => {
                if self.cursor < self.buffer.len() {
                    self.cursor += 1;
                    self.redraw();
                }
            }
            Key::Home | Key::Ctrl('a') => {
                if self.cursor != 0 {
                    self.cursor = 0;
                    self.redraw();
                }
            }
            Key::End | Key::Ctrl('e') => {
                if self.cursor != self.buffer.len() {
                    self.cursor = self.buffer.len();
                    self.redraw();
                }
            }
            Key::Ctrl('k') => {
                let tail: String = self.buffer.drain(self.cursor..).collect();
                self.kill_ring = tail;
                self.redraw();
            }
            Key::Ctrl('u') => {
                let head: String = self.buffer.drain(..self.cursor).collect();
                self.cursor = 0;
                self.kill_ring = head;
                self.redraw();
            }
            Key::Ctrl('w') => {
                let start = self.word_start_before_cursor();
                let word: String = self.buffer.drain(start..self.cursor).collect();
                self.cursor = start;
                self.kill_ring = word;
                self.redraw();
            }
            Key::Ctrl('y') => {
                let chars: Vec<char> = self.kill_ring.chars().collect();
                for ch in chars {
                    self.buffer.insert(self.cursor, ch);
                    self.cursor += 1;
                }
                if !self.kill_ring.is_empty() {
                    self.redraw();
                }
            }
            Key::Ctrl('l') => {
                if self.writer.supports_ansi() {
                    let _ = self.writer.write_bytes(b"\x1b[2J\x1b[H");
                    self.draw_rows = 0;
                    self.cursor_row = 0;
                    self.cursor_col = 0;
                    self.candidate_rows = 0;
                    self.shown_candidates.clear();
                    self.at_block_start = true;
                    self.redraw();
                }
            }
            Key::Ctrl('c') => {
                self.move_to_block_end();
                if self.writer.supports_ansi() {
                    let _ = self.writer.write_bytes(b"^C\r\n");
                } else {
                    let _ = self.writer.write_line("^C");
                }
                let _ = self.writer.flush();
                self.buffer.clear();
                self.cursor = 0;
                self.history_cursor = None;
                self.draft.clear();
                self.shown_candidates.clear();
                self.candidate_rows = 0;
                return Some(ReadOutcome::Interrupted);
            }
            Key::Ctrl('d') => {
                if self.buffer.is_empty() {
                    if self.writer.supports_ansi() {
                        let _ = self.writer.write_bytes(b"\r\n");
                    }
                    let _ = self.writer.flush();
                    return Some(ReadOutcome::Eof);
                }
                if self.cursor < self.buffer.len() {
                    self.buffer.remove(self.cursor);
                    self.redraw();
                }
            }
            Key::Up => self.history_previous(),
            Key::Down => self.history_next(),
            Key::Tab => self.complete(),
            Key::Esc | Key::PageUp | Key::PageDown | Key::Ctrl(_) | Key::Unknown => {}
        }
        None
    }

    fn word_start_before_cursor(&self) -> usize {
        let mut start = self.cursor;
        while start > 0 && self.buffer[start - 1].is_whitespace() {
            start -= 1;
        }
        while start > 0 && !self.buffer[start - 1].is_whitespace() {
            start -= 1;
        }
        start
    }

    fn history_previous(&mut self) {
        if self.history.is_empty() {
            return;
        }
        let next = match self.history_cursor {
            None => {
                self.draft = self.line();
                self.history.len() - 1
            }
            Some(index) => index.saturating_sub(1),
        };
        self.set_line_from_history(next);
    }

    fn history_next(&mut self) {
        let Some(index) = self.history_cursor else {
            return;
        };
        if index + 1 < self.history.len() {
            self.set_line_from_history(index + 1);
        } else {
            self.history_cursor = None;
            let draft = std::mem::take(&mut self.draft);
            self.set_buffer(draft);
        }
    }

    fn set_line_from_history(&mut self, index: usize) {
        self.history_cursor = Some(index);
        let entry = self.history.entries()[index].clone();
        self.set_buffer(entry);
    }

    fn set_buffer(&mut self, text: String) {
        self.buffer = text.chars().collect();
        self.cursor = self.buffer.len();
        self.redraw();
    }

    /// 探测窗口尺寸，变化时清理旧行并重绘提示符、输入与候选。
    fn check_resize(&mut self) {
        if self.sync_size() && self.writer.supports_ansi() {
            self.handle_resize();
            self.draw_prompt();
        }
    }

    fn current_size(&self) -> Option<(u16, u16)> {
        match &self.width_provider {
            Some(provider) => provider(),
            None => terminal_size(),
        }
    }

    fn current_cols(&self) -> u16 {
        self.last_size.map(|(cols, _)| cols).unwrap_or(FALLBACK_COLUMNS)
    }

    /// 刷新上次探测的尺寸；返回 `true` 表示与上次不同（首次探测返回 `false`）。
    fn sync_size(&mut self) -> bool {
        let size = self.current_size();
        match (self.last_size, size) {
            (None, _) => {
                self.last_size = size;
                false
            }
            (Some(previous), Some(current)) if previous != current => {
                self.last_size = Some(current);
                true
            }
            _ => {
                self.last_size = size;
                false
            }
        }
    }

    fn redraw(&mut self) {
        let resized = self.sync_size();
        if !self.writer.supports_ansi() {
            return;
        }
        if resized {
            self.handle_resize();
        }
        self.draw_prompt();
    }

    /// 列宽变化时清理旧的候选列表与提示符块，并按新列宽重排候选。
    /// 无候选列表时仅重置块起点，由随后的 `draw_prompt` 清理旧提示符行。
    fn handle_resize(&mut self) {
        if self.candidate_rows == 0 {
            self.at_block_start = false;
            return;
        }
        let cols = self.current_cols();
        let listing = format_candidates_for_width(&self.shown_candidates, usable_width(cols));
        let new_prompt_rows = visual_rows(visible_width(&self.colored_prompt()) + visible_width(&self.line()), cols);
        let mut out = String::new();
        if self.cursor_row > 0 {
            let _ = write!(out, "\x1b[{}A", self.cursor_row);
        }
        let _ = write!(out, "\x1b[{}A", self.candidate_rows);
        let clear = self.candidate_rows
            + self.draw_rows.max(listing.len().max(1) + new_prompt_rows);
        append_clear_rows(&mut out, clear);
        {
            let mut adapter = TermWriteAdapter(&mut self.writer);
            let _ = adapter.write_all(out.as_bytes());
            for item in &listing {
                let _ = write!(adapter, "{item}\r\n");
            }
            let _ = adapter.flush();
        }
        self.candidate_rows = listing.len();
        self.at_block_start = true;
    }

    /// 把光标移动到提示符块最后一行行首（在下方新增候选列表/新行前调用）。
    fn move_to_block_end(&mut self) {
        if self.cursor_row + 1 < self.draw_rows {
            let delta = self.draw_rows - 1 - self.cursor_row;
            let _ = write!(TermWriteAdapter(&mut self.writer), "\x1b[{delta}B\r");
            self.cursor_row = self.draw_rows - 1;
        }
    }

    /// 按当前列宽清理旧提示符块（支持超宽输入自动换行的多行块）并重绘。
    fn draw_prompt(&mut self) {
        if !self.writer.supports_ansi() {
            return;
        }
        let cols = self.current_cols();
        let prompt = self.colored_prompt();
        let full = format!("{prompt}{}", self.line());
        let total = visible_width(&full);
        let rows = visual_rows(total, cols);
        let mut out = String::new();
        if self.at_block_start {
            append_clear_rows(&mut out, rows);
        } else {
            if self.cursor_row > 0 {
                let _ = write!(out, "\x1b[{}A", self.cursor_row);
            }
            append_clear_rows(&mut out, self.draw_rows.max(rows));
        }
        out.push_str(&full);

        // 使用逐行绝对定位替代 `\x1b[{tail}D`：后者在光标跨越自动换行行时不生效。
        let prefix: String = self.buffer[..self.cursor].iter().collect();
        let target_total = visible_width(&prompt) + visible_width(&prefix);
        let (end_row, end_col) = cursor_position(total, cols);
        let (target_row, target_col) = cursor_position(target_total, cols);
        if end_row != target_row || end_col != target_col {
            if end_row > target_row {
                let _ = write!(out, "\x1b[{}A", end_row - target_row);
            } else if target_row > end_row {
                let _ = write!(out, "\x1b[{}B", target_row - end_row);
            }
            out.push('\r');
            if target_col > 0 {
                let _ = write!(out, "\x1b[{target_col}C");
            }
        }
        let _ = self.writer.write_bytes(out.as_bytes());
        let _ = self.writer.flush();
        self.draw_rows = rows;
        self.cursor_row = target_row;
        self.cursor_col = target_col;
        self.at_block_start = false;
    }

    fn complete(&mut self) {
        let Some(completer) = self.completer.clone() else {
            return;
        };
        let resized = self.sync_size();
        let cols = self.current_cols();
        if resized && self.writer.supports_ansi() {
            self.handle_resize();
            self.draw_prompt();
        }
        let line = self.line();
        let byte_cursor: usize = self.buffer[..self.cursor].iter().map(|c| c.len_utf8()).sum();
        let completion = completer.complete(&line, byte_cursor);
        if completion.candidates.is_empty() {
            return;
        }

        let ctx = tokenize_prefix(&line, byte_cursor);
        let mut start = completion.start;
        let end = completion.end;
        // 引号内的补全只替换引号包围的内容，保留开引号。
        if line[start..].chars().next().is_some_and(|c| c == '"' || c == '\'') {
            start += 1;
        }
        if completion.candidates.len() == 1 {
            let candidate = &completion.candidates[0];
            let needs_quote = !ctx.quoted && candidate.chars().any(char::is_whitespace);
            let replacement = if needs_quote {
                format!("\"{candidate}\"")
            } else {
                candidate.clone()
            };
            let trailing_space = line[end..].chars().next().is_none_or(char::is_whitespace);
            let mut updated = String::with_capacity(line.len() + replacement.len() + 1);
            updated.push_str(&line[..start]);
            updated.push_str(&replacement);
            if trailing_space {
                updated.push(' ');
            }
            updated.push_str(&line[end..]);
            let new_cursor = updated[..start + replacement.len() + usize::from(trailing_space)]
                .chars()
                .count();
            self.buffer = updated.chars().collect();
            self.cursor = new_cursor;
            self.shown_candidates.clear();
            self.candidate_rows = 0;
            self.redraw();
            return;
        }

        // 多候选：先补公共前缀，再按当前列宽列出选项并重新绘制当前行。
        let prefix = common_prefix(&completion.candidates);
        let mut updated = line.clone();
        if prefix.len() > ctx.current.len() {
            updated.replace_range(start..end, &prefix);
            let new_byte_cursor = start + prefix.len();
            self.buffer = updated.chars().collect();
            self.cursor = updated[..new_byte_cursor].chars().count();
        }
        let styled_candidates: Vec<String> = if self.colors_active() {
            completion
                .candidates
                .iter()
                .map(|candidate| colorize_candidate(candidate, &prefix))
                .collect()
        } else {
            completion.candidates.clone()
        };
        let listing = format_candidates_for_width(&styled_candidates, usable_width(cols));
        if self.writer.supports_ansi() {
            self.move_to_block_end();
            {
                let mut adapter = TermWriteAdapter(&mut self.writer);
                let _ = adapter.write_all(b"\r\n");
                for item in &listing {
                    let _ = write!(adapter, "{item}\r\n");
                }
                let _ = adapter.flush();
            }
            self.shown_candidates = styled_candidates;
            self.candidate_rows = listing.len();
            self.redraw();
        } else {
            for item in &listing {
                let _ = self.writer.write_line(item);
            }
            let _ = self.writer.flush();
        }
    }
}

/// 从当前行开始连续清理 `rows` 个物理行，结束后光标回到首行行首。
fn append_clear_rows(out: &mut String, rows: usize) {
    for index in 0..rows {
        if index > 0 {
            out.push_str("\x1b[1B");
        }
        out.push_str("\r\x1b[2K");
    }
    if rows > 1 {
        let _ = write!(out, "\x1b[{}A\r", rows - 1);
    }
}

/// 为单个候选着色：公共前缀高亮，其余青色；候选自身含 Minecraft 颜色码时先转 ANSI。
/// 排版始终用 [`visible_width`] 忽略这些 SGR 序列，保证列宽不越界。
fn colorize_candidate(candidate: &str, common: &str) -> String {
    let text = minecraft_to_ansi(candidate);
    if text.contains('\x1b') {
        return format!("{text}{ANSI_RESET}");
    }
    if common.is_empty() {
        return format!("\x1b[36m{text}{ANSI_RESET}");
    }
    if let Some(rest) = text.strip_prefix(common) {
        format!("\x1b[96m{common}\x1b[36m{rest}{ANSI_RESET}")
    } else {
        format!("\x1b[36m{text}{ANSI_RESET}")
    }
}
