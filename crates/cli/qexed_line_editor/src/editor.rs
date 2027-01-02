//! 行编辑状态机：与具体终端 I/O 完全解耦，可通过单键或字节序列驱动。

use std::sync::Arc;

use crate::complete::{Completer, common_prefix, format_candidates, tokenize_prefix};
use crate::history::History;
use crate::keys::Key;
use crate::term::{TermReader, TermWriter, TermWriteAdapter};

use std::io::Write;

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

    /// 连续读取按键直到提交一行、中断或 EOF。
    pub fn read_line(&mut self) -> ReadOutcome {
        while let Some(key) = self.reader.read_key() {
            if let Some(outcome) = self.feed_key(key) {
                return outcome;
            }
        }
        ReadOutcome::Eof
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
                    self.redraw();
                }
            }
            Key::Ctrl('c') => {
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

    fn redraw(&mut self) {
        if !self.writer.supports_ansi() {
            return;
        }
        let line = self.line();
        let tail = self.buffer.len() - self.cursor;
        let mut adapter = TermWriteAdapter(&mut self.writer);
        let _ = write!(adapter, "\r\x1b[2K{}{line}", self.prompt);
        if tail > 0 {
            let _ = write!(adapter, "\x1b[{tail}D");
        }
        let _ = adapter.flush();
    }

    fn complete(&mut self) {
        let Some(completer) = self.completer.clone() else {
            return;
        };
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
            self.set_buffer(updated);
            self.cursor = new_cursor;
            self.redraw();
            return;
        }

        // 多候选：先补公共前缀，再按 bash 风格列出选项并重新绘制当前行。
        let prefix = common_prefix(&completion.candidates);
        let mut updated = line.clone();
        if prefix.len() > ctx.current.len() {
            updated.replace_range(start..end, &prefix);
            self.set_buffer(updated.clone());
            let new_byte_cursor = start + prefix.len();
            self.cursor = updated[..new_byte_cursor].chars().count();
        }
        // 首次与重复 Tab 都按 bash 风格列出候选并重新绘制当前行。
        if self.writer.supports_ansi() {
            let _ = self.writer.write_bytes(b"\r\n");
            for listing in format_candidates(&completion.candidates, 80) {
                let _ = self.writer.write_bytes(format!("{listing}\r\n").as_bytes());
            }
            self.redraw();
        } else {
            for listing in format_candidates(&completion.candidates, 80) {
                let _ = self.writer.write_line(&listing);
            }
        }
        let _ = self.writer.flush();
    }
}
