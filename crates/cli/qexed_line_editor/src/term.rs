//! 终端 I/O 抽象：`TermReader` / `TermWriter`、窗口尺寸探测与显示宽度排版工具。
//!
//! 库本身**不直接写 stdout/stderr**：所有输出都经由 [`TermWriter`]，
//! 由调用方注入日志通道或真实终端通道；输入经由 [`TermReader`]，
//! 可在测试中用内存字节序列完整替代。
//!
//! 终端尺寸、显示宽度与候选排版均为纯函数或只读系统调用，便于无终端单测。

use std::collections::VecDeque;
use std::io::{self, Write};

use crate::keys::{Key, parse_key};

/// 无法获取终端列宽时的保守回退值（80 列）。
pub const FALLBACK_COLUMNS: u16 = 80;

/// 纯字节预读队列：底层一次读取可能返回多个字节（Tab、ANSI 方向键序列、UTF-8 字符），
/// 逐字节消费时优先取已缓冲字节，避免 Windows `WaitForSingleObject` 在仍有按键时误超时。
#[derive(Debug, Default, Clone)]
pub struct ByteQueue {
    bytes: VecDeque<u8>,
}

impl ByteQueue {
    /// 构造空队列。
    pub const fn new() -> Self {
        Self { bytes: VecDeque::new() }
    }

    /// 缓冲字节数。
    pub fn len(&self) -> usize {
        self.bytes.len()
    }

    /// 是否没有已缓冲字节。
    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    /// 追加一次底层读取得到的字节块。
    pub fn push(&mut self, chunk: &[u8]) {
        self.bytes.extend(chunk);
    }

    /// 取出一个已缓冲字节。
    pub fn pop(&mut self) -> Option<u8> {
        self.bytes.pop_front()
    }

    /// 队列为空时调用 `fill` 补充一块字节，再取出首字节；`fill` 返回实际读取字节数。
    pub fn pop_or_fill(&mut self, fill: impl FnOnce(&mut [u8]) -> Option<usize>) -> Option<u8> {
        if self.bytes.is_empty() {
            let mut chunk = [0_u8; 32];
            let count = fill(&mut chunk)?;
            self.bytes.extend(&chunk[..count.min(chunk.len())]);
        }
        self.bytes.pop_front()
    }
}

/// 原始输入源：按字节读取，EOF 返回 `None`。
pub trait TermReader {
    /// 阻塞读取一个字节；输入结束时返回 `None`。
    fn read_byte(&mut self) -> Option<u8>;

    /// 在 `timeout_ms` 毫秒内读取一个字节；超时返回 `None`。
    /// 用于区分单独按下的 Esc 与 ANSI 方向键转义序列。
    fn read_byte_timeout(&mut self, timeout_ms: u64) -> Option<u8> {
        let _ = timeout_ms;
        self.read_byte()
    }

    /// 读取一个完整按键（含 UTF-8 字符与 ANSI/VT 转义序列）。
    fn read_key(&mut self) -> Option<Key> {
        parse_key(self)
    }
}

/// 终端输出汇：ANSI 重绘、候选列表与提示均通过此 trait 发出。
pub trait TermWriter {
    /// 写入原始字节。
    fn write_bytes(&mut self, bytes: &[u8]) -> io::Result<()>;

    /// 刷新缓冲。
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }

    /// 是否支持 ANSI 光标重绘（`\r`、`\x1b[2K`、光标移动）。
    /// 逐行日志通道应返回 `false`；真实终端与内存测试通道返回 `true`。
    fn supports_ansi(&self) -> bool {
        false
    }

    /// 写入一条独立的文本行（多候选列表、非 ANSI 提示）。
    fn write_line(&mut self, line: &str) -> io::Result<()> {
        self.write_bytes(line.as_bytes())?;
        self.write_bytes(b"\n")
    }
}

/// 内存输入源：把字节序列当作按键流，用于无终端的完整测试。
#[derive(Debug, Clone)]
pub struct MemoryReader {
    bytes: Vec<u8>,
    pos: usize,
}

impl MemoryReader {
    /// 由字节序列构造。
    pub fn new(bytes: impl Into<Vec<u8>>) -> Self {
        Self { bytes: bytes.into(), pos: 0 }
    }

    /// 由 UTF-8 文本构造。
    pub fn from_text(text: &str) -> Self {
        Self::new(text.as_bytes().to_vec())
    }

    /// 是否还有未读字节。
    pub fn is_empty(&self) -> bool {
        self.pos >= self.bytes.len()
    }
}

impl TermReader for MemoryReader {
    fn read_byte(&mut self) -> Option<u8> {
        let byte = *self.bytes.get(self.pos)?;
        self.pos += 1;
        Some(byte)
    }
}

/// 内存输出汇：把所有写出的字节收集到 [`Vec`]，便于断言 ANSI 重绘与提示文本。
#[derive(Debug, Clone)]
pub struct MemoryWriter {
    /// 已收集的输出字节。
    pub output: Vec<u8>,
    ansi: bool,
}

impl MemoryWriter {
    /// 构造支持 ANSI 重绘的内存输出汇。
    pub fn ansi() -> Self {
        Self { output: Vec::new(), ansi: true }
    }

    /// 构造逐行输出（不支持 ANSI）的内存输出汇。
    pub fn line_only() -> Self {
        Self { output: Vec::new(), ansi: false }
    }

    /// 将输出按 UTF-8 解码为字符串（非法字节替换为 U+FFFD）。
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.output).into_owned()
    }
}

impl TermWriter for MemoryWriter {
    fn write_bytes(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.output.extend_from_slice(bytes);
        Ok(())
    }

    fn supports_ansi(&self) -> bool {
        self.ansi
    }
}

/// 包裹 [`std::io::Stdin`] 的原始字节读取器（只读 stdin，不触碰输出流）。
#[derive(Debug, Default)]
pub struct StdinReader;

impl StdinReader {
    /// 构造 stdin 读取器。
    pub fn new() -> Self {
        Self
    }
}

/// 在作用域内启用 raw mode，drop 时自动恢复原始终端设置。
///
/// 非 TTY（管道/服务模式）返回 `Err`，调用方据此走非交互降级路径。
pub struct RawModeGuard {
    /// 仅用于 RAII：drop 时恢复原始终端模式。
    #[allow(dead_code)]
    inner: sys::RawModeGuard,
}

/// 尝试进入 raw mode；失败通常意味着 stdin 不是真实终端。
pub fn enter_raw_mode() -> io::Result<RawModeGuard> {
    sys::enter_raw_mode().map(|inner| RawModeGuard { inner })
}

/// 探测 stdin 是否为真实终端；与 [`enter_raw_mode`] 共用同一平台判定，
/// 供调用方在启用交互式行编辑前决定默认模式（不修改终端模式）。
pub fn stdin_is_tty() -> bool {
    sys::stdin_is_tty()
}

/// 探测当前终端尺寸 `(列数, 行数)`；非 TTY 或查询失败时返回 `None`。
///
/// Unix 通过 `ioctl(TIOCGWINSZ)` 查询 stdout/stdin，Windows 通过
/// `GetConsoleScreenBufferInfo` 的 `srWindow` 计算可视窗口尺寸。
/// 窗口缩放后下一次调用即可获得新尺寸（Unix SIGWINCH 后的下一次读取/重绘）。
pub fn terminal_size() -> Option<(u16, u16)> {
    sys::terminal_size()
}

/// 单个终端单元格可容纳的列数上限（预留 1 列避免终端自动换行破坏光标定位）。
pub fn usable_width(cols: u16) -> usize {
    usize::from(cols).saturating_sub(1).max(1)
}

/// 按给定显示宽度上限排版 Tab 候选列表，保证每行显示宽度 `<= width.max(1)`。
///
/// 多列时按行优先分列（列间两个空格，与 bash 风格一致）；窄列或存在超长候选时
/// 自动折行或按显示宽度安全截断（末尾 `…`）。候选中的 ANSI 转义序列会被剔除，
/// 中文等宽字符按 2 列计算，组合字符按 0 列计算。供无终端单测直接调用。
pub fn format_candidates_for_width(candidates: &[String], width: usize) -> Vec<String> {
    let width = width.max(1);
    let items: Vec<(String, usize)> = candidates
        .iter()
        .filter(|candidate| !strip_ansi(candidate).is_empty())
        .map(|candidate| {
            let w = crate::color::visible_width(candidate);
            if w > width {
                let truncated = truncate_to_width(candidate, width);
                let tw = crate::color::visible_width(&truncated);
                (truncated, tw)
            } else {
                (candidate.clone(), w)
            }
        })
        .collect();
    if items.is_empty() {
        return Vec::new();
    }

    let max_item = items.iter().map(|(_, w)| *w).max().unwrap_or(1).max(1);
    const GAP: usize = 2;
    let columns = ((width + GAP) / (max_item + GAP)).min(items.len()).max(1);
    if columns == 1 {
        return items.into_iter().map(|(text, _)| text).collect();
    }

    let mut lines = Vec::new();
    for chunk in items.chunks(columns) {
        let mut line = String::new();
        for (index, (text, _)) in chunk.iter().enumerate() {
            if index > 0 {
                line.push_str("  ");
            }
            line.push_str(text);
        }
        lines.push(line.trim_end().to_string());
    }
    lines
}

/// 剔除 ANSI 转义序列（CSI / OSC / 两字节转义），保留可见文本。
pub fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        if ch != '\x1b' {
            out.push(ch);
            continue;
        }
        match chars.next() {
            Some('[') => {
                for final_byte in chars.by_ref() {
                    if ('@'..='~').contains(&final_byte) {
                        break;
                    }
                }
            }
            Some(']') => {
                let mut prev_esc = false;
                for terminator in chars.by_ref() {
                    if terminator == '\x07' || (prev_esc && terminator == '\\') {
                        break;
                    }
                    prev_esc = terminator == '\x1b';
                }
            }
            Some(_) => {}
            None => break,
        }
    }
    out
}

/// 计算文本在终端中占用的显示列数（剔除 ANSI 与控制字符，中日韩全角为 2 列）。
pub fn display_width(text: &str) -> usize {
    strip_ansi(text)
        .chars()
        .filter(|ch| !ch.is_control() && !is_zero_width_char(*ch))
        .map(|ch| usize::from(is_wide_char(ch)) + 1)
        .sum()
}

/// 按可见宽度安全截断文本；超宽时保留末尾省略号 `…` 且不超出 `max_width`。
/// 支持 ANSI 与 Minecraft 格式码：未超宽时原样保留彩色序列，超宽时截断纯文本并附 `…`。
pub fn truncate_to_width(text: &str, max_width: usize) -> String {
    let cleaned = strip_ansi(text);
    let plain = crate::color::strip_formatting_codes(&cleaned);
    if display_width(&plain) <= max_width {
        return cleaned;
    }
    if max_width == 0 {
        return String::new();
    }
    if max_width == 1 {
        return "…".to_string();
    }
    let budget = max_width - 1;
    let mut out = String::new();
    let mut width = 0;
    for ch in plain.chars() {
        if ch.is_control() || is_zero_width_char(ch) {
            continue;
        }
        let w = usize::from(is_wide_char(ch)) + 1;
        if width + w > budget {
            break;
        }
        out.push(ch);
        width += w;
    }
    out.push('…');
    out
}

/// 组合音标、零宽连接符与变体选择符等不占单元格的字符。
fn is_zero_width_char(ch: char) -> bool {
    matches!(
        ch as u32,
        0x0300..=0x036F
            | 0x0483..=0x0489
            | 0x0591..=0x05BD
            | 0x1AB0..=0x1AFF
            | 0x1DC0..=0x1DFF
            | 0x20D0..=0x20FF
            | 0x200B..=0x200F
            | 0x2060..=0x206F
            | 0xFE00..=0xFE0F
            | 0xFE20..=0xFE2F
    )
}

/// Unicode 东亚宽 / 全角及常见 emoji 字符（占 2 列）。
fn is_wide_char(ch: char) -> bool {
    matches!(
        ch as u32,
        0x1100..=0x115F
            | 0x2329..=0x232A
            | 0x2E80..=0x303E
            | 0x3040..=0x3247
            | 0x3250..=0x4DBF
            | 0x4E00..=0xA4CF
            | 0xAC00..=0xD7A3
            | 0xF900..=0xFAFF
            | 0xFE10..=0xFE19
            | 0xFE30..=0xFE6F
            | 0xFF00..=0xFF60
            | 0xFFE0..=0xFFE6
            | 0x1F300..=0x1F64F
            | 0x1F900..=0x1FAFF
            | 0x20000..=0x3FFFD
    )
}

/// 从左上角起累计 `total_width` 列后，光标在终端中的 `(行, 列)`（均从 0 开始）。
/// 按 VT100 延迟换行语义：恰好写满 `cols` 列时仍位于本行最后一列。
pub fn cursor_position(total_width: usize, cols: u16) -> (usize, usize) {
    if total_width == 0 {
        return (0, 0);
    }
    let cols = usize::from(cols).max(1);
    let rem = total_width % cols;
    if rem == 0 {
        (total_width / cols - 1, cols - 1)
    } else {
        (total_width / cols, rem - 1)
    }
}

/// 累计 `total_width` 列实际占用的物理行数（至少 1 行）。
pub fn visual_rows(total_width: usize, cols: u16) -> usize {
    let cols = usize::from(cols).max(1);
    if total_width == 0 {
        1
    } else {
        (total_width - 1) / cols + 1
    }
}

impl TermReader for StdinReader {
    fn read_byte(&mut self) -> Option<u8> {
        sys::read_stdin_byte()
    }

    fn read_byte_timeout(&mut self, timeout_ms: u64) -> Option<u8> {
        sys::read_stdin_byte_timeout(timeout_ms)
    }
}

/// 把任意 [`TermWriter`] 适配为 `Write`（仅用于复用 `write!` 格式化）。
pub struct TermWriteAdapter<'a, W: TermWriter + ?Sized>(pub &'a mut W);

impl<W: TermWriter + ?Sized> Write for TermWriteAdapter<'_, W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.write_bytes(buf)?;
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

#[cfg(unix)]
mod sys {
    use std::io;

    pub struct RawModeGuard {
        fd: i32,
        original: libc::termios,
    }

    pub fn stdin_is_tty() -> bool {
        (unsafe { libc::isatty(0) }) == 1
    }

    pub fn terminal_size() -> Option<(u16, u16)> {
        let mut winsize: libc::winsize = unsafe { std::mem::zeroed() };
        for fd in [libc::STDOUT_FILENO, libc::STDIN_FILENO] {
            if unsafe { libc::isatty(fd) } != 1 {
                continue;
            }
            if unsafe { libc::ioctl(fd, libc::TIOCGWINSZ, &mut winsize) } == 0
                && winsize.ws_col > 0
                && winsize.ws_row > 0
            {
                return Some((winsize.ws_col, winsize.ws_row));
            }
        }
        None
    }

    pub fn enter_raw_mode() -> io::Result<RawModeGuard> {
        if !stdin_is_tty() {
            return Err(io::Error::new(io::ErrorKind::NotConnected, "stdin is not a tty"));
        }
        let fd = 0;
        let mut original: libc::termios = unsafe { std::mem::zeroed() };
        if unsafe { libc::tcgetattr(fd, &mut original) } != 0 {
            return Err(io::Error::last_os_error());
        }
        let mut raw = original;
        unsafe { libc::cfmakeraw(&mut raw) };
        if unsafe { libc::tcsetattr(fd, libc::TCSANOW, &raw) } != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(RawModeGuard { fd, original })
    }

    impl Drop for RawModeGuard {
        fn drop(&mut self) {
            unsafe { libc::tcsetattr(self.fd, libc::TCSANOW, &self.original) };
        }
    }

    pub fn read_stdin_byte() -> Option<u8> {
        let mut byte = 0_u8;
        loop {
            let n = unsafe { libc::read(0, (&mut byte as *mut u8).cast(), 1) };
            if n == 1 {
                return Some(byte);
            }
            if n == 0 {
                return None;
            }
            if io::Error::last_os_error().kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return None;
        }
    }

    pub fn read_stdin_byte_timeout(timeout_ms: u64) -> Option<u8> {
        let mut pfd: libc::pollfd = unsafe { std::mem::zeroed() };
        pfd.fd = 0;
        pfd.events = libc::POLLIN;
        let timeout = i32::try_from(timeout_ms.min(i32::MAX as u64)).unwrap_or(i32::MAX);
        let ready = unsafe { libc::poll(&mut pfd, 1, timeout) };
        if ready > 0 && (pfd.revents & libc::POLLIN) != 0 {
            read_stdin_byte()
        } else {
            None
        }
    }
}

#[cfg(windows)]
mod sys {
    use std::io;
    use std::io::Read;
    use std::sync::Mutex;

    use crate::term::ByteQueue;

    const STD_INPUT_HANDLE: u32 = 0xFFFF_FFF6;
    const STD_OUTPUT_HANDLE: u32 = 0xFFFF_FFF5;
    const ENABLE_ECHO_INPUT: u32 = 0x0004;
    const ENABLE_LINE_INPUT: u32 = 0x0002;
    const ENABLE_PROCESSED_INPUT: u32 = 0x0001;
    const ENABLE_VIRTUAL_TERMINAL_INPUT: u32 = 0x0200;
    const ENABLE_VIRTUAL_TERMINAL_PROCESSING: u32 = 0x0004;
    const WAIT_OBJECT_0: u32 = 0;

    #[repr(C)]
    struct Coord {
        x: i16,
        y: i16,
    }

    #[repr(C)]
    struct SmallRect {
        left: i16,
        top: i16,
        right: i16,
        bottom: i16,
    }

    #[repr(C)]
    struct ConsoleScreenBufferInfo {
        size: Coord,
        cursor_position: Coord,
        attributes: u16,
        window: SmallRect,
        maximum_window_size: Coord,
    }

    unsafe extern "system" {
        fn GetStdHandle(n_std_handle: u32) -> isize;
        fn GetConsoleMode(handle: isize, mode: *mut u32) -> i32;
        fn SetConsoleMode(handle: isize, mode: u32) -> i32;
        fn GetConsoleScreenBufferInfo(
            h_console_output: isize,
            lp_console_screen_buffer_info: *mut ConsoleScreenBufferInfo,
        ) -> i32;
        fn WaitForSingleObject(handle: isize, milliseconds: u32) -> u32;
    }

    static STDIN_QUEUE: Mutex<ByteQueue> = Mutex::new(ByteQueue::new());

    pub struct RawModeGuard {
        handle: isize,
        original: u32,
        stdout_restore: Option<(isize, u32)>,
    }

    pub fn stdin_is_tty() -> bool {
        let handle = unsafe { GetStdHandle(STD_INPUT_HANDLE) };
        if handle == 0 || handle == -1 {
            return false;
        }
        let mut mode = 0_u32;
        unsafe { GetConsoleMode(handle, &mut mode) != 0 }
    }

    pub fn terminal_size() -> Option<(u16, u16)> {
        for handle_kind in [STD_OUTPUT_HANDLE, STD_INPUT_HANDLE] {
            let handle = unsafe { GetStdHandle(handle_kind) };
            if handle == 0 || handle == -1 {
                continue;
            }
            let mut info: ConsoleScreenBufferInfo = unsafe { std::mem::zeroed() };
            if unsafe { GetConsoleScreenBufferInfo(handle, &mut info) } != 0 {
                let cols = i32::from(info.window.right) - i32::from(info.window.left) + 1;
                let rows = i32::from(info.window.bottom) - i32::from(info.window.top) + 1;
                if cols > 0
                    && rows > 0
                    && let (Ok(cols), Ok(rows)) = (u16::try_from(cols), u16::try_from(rows))
                {
                    return Some((cols, rows));
                }
            }
        }
        None
    }

    pub fn enter_raw_mode() -> io::Result<RawModeGuard> {
        if !stdin_is_tty() {
            return Err(io::Error::new(io::ErrorKind::NotConnected, "stdin is not a console"));
        }
        let handle = unsafe { GetStdHandle(STD_INPUT_HANDLE) };
        let mut original = 0_u32;
        if unsafe { GetConsoleMode(handle, &mut original) } == 0 {
            return Err(io::Error::new(io::ErrorKind::NotConnected, "stdin is not a console"));
        }
        let raw = (original
            & !(ENABLE_ECHO_INPUT | ENABLE_LINE_INPUT | ENABLE_PROCESSED_INPUT))
            | ENABLE_VIRTUAL_TERMINAL_INPUT;
        if unsafe { SetConsoleMode(handle, raw) } == 0 {
            return Err(io::Error::last_os_error());
        }
        // Windows Terminal 默认启用 VT 输出；传统 conhost 需显式开启，
        // 否则 LogWriter 的 `\r\x1b[2K` 清行序列会被当作普通字符打印。
        let stdout_restore = enable_stdout_vt();
        Ok(RawModeGuard { handle, original, stdout_restore })
    }

    fn enable_stdout_vt() -> Option<(isize, u32)> {
        let handle = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) };
        if handle == 0 || handle == -1 {
            return None;
        }
        let mut original = 0_u32;
        if unsafe { GetConsoleMode(handle, &mut original) } == 0
            || original & ENABLE_VIRTUAL_TERMINAL_PROCESSING != 0
        {
            return None;
        }
        if unsafe { SetConsoleMode(handle, original | ENABLE_VIRTUAL_TERMINAL_PROCESSING) } == 0 {
            return None;
        }
        Some((handle, original))
    }

    impl Drop for RawModeGuard {
        fn drop(&mut self) {
            unsafe { SetConsoleMode(self.handle, self.original) };
            if let Some((handle, original)) = self.stdout_restore {
                unsafe { SetConsoleMode(handle, original) };
            }
        }
    }

    pub fn read_stdin_byte() -> Option<u8> {
        let mut queue = STDIN_QUEUE.lock().unwrap_or_else(|err| err.into_inner());
        queue.pop_or_fill(|chunk| {
            let mut stdin = io::stdin().lock();
            match stdin.read(chunk) {
                Ok(count) => Some(count),
                Err(err) if err.kind() == io::ErrorKind::Interrupted => stdin.read(chunk).ok(),
                Err(_) => None,
            }
        })
    }

    pub fn read_stdin_byte_timeout(timeout_ms: u64) -> Option<u8> {
        // 已缓冲的字节无需等待控制台句柄（否则 ANSI 连续序列会白等 30ms 超时）。
        if !STDIN_QUEUE.lock().unwrap_or_else(|err| err.into_inner()).is_empty() {
            return read_stdin_byte();
        }
        let handle = unsafe { GetStdHandle(STD_INPUT_HANDLE) };
        let timeout = u32::try_from(timeout_ms.min(u32::MAX as u64)).unwrap_or(u32::MAX);
        if unsafe { WaitForSingleObject(handle, timeout) } == WAIT_OBJECT_0 {
            read_stdin_byte()
        } else {
            None
        }
    }
}
