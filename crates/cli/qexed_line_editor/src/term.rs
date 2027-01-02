//! 终端 I/O 抽象：`TermReader` / `TermWriter` 与平台 raw mode 守卫。
//!
//! 库本身**不直接写 stdout/stderr**：所有输出都经由 [`TermWriter`]，
//! 由调用方注入日志通道或真实终端通道；输入经由 [`TermReader`]，
//! 可在测试中用内存字节序列完整替代。

use std::io::{self, Write};

use crate::keys::{Key, parse_key};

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

    pub fn enter_raw_mode() -> io::Result<RawModeGuard> {
        let fd = 0;
        if unsafe { libc::isatty(fd) } != 1 {
            return Err(io::Error::new(io::ErrorKind::NotConnected, "stdin is not a tty"));
        }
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

    const STD_INPUT_HANDLE: u32 = 0xFFFF_FFF6;
    const ENABLE_ECHO_INPUT: u32 = 0x0004;
    const ENABLE_LINE_INPUT: u32 = 0x0002;
    const ENABLE_PROCESSED_INPUT: u32 = 0x0001;
    const ENABLE_VIRTUAL_TERMINAL_INPUT: u32 = 0x0200;
    const WAIT_OBJECT_0: u32 = 0;

    unsafe extern "system" {
        fn GetStdHandle(n_std_handle: u32) -> isize;
        fn GetConsoleMode(handle: isize, mode: *mut u32) -> i32;
        fn SetConsoleMode(handle: isize, mode: u32) -> i32;
        fn WaitForSingleObject(handle: isize, milliseconds: u32) -> u32;
    }

    pub struct RawModeGuard {
        handle: isize,
        original: u32,
    }

    pub fn enter_raw_mode() -> io::Result<RawModeGuard> {
        let handle = unsafe { GetStdHandle(STD_INPUT_HANDLE) };
        if handle == 0 || handle == -1 {
            return Err(io::Error::new(io::ErrorKind::NotConnected, "no console input handle"));
        }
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
        Ok(RawModeGuard { handle, original })
    }

    impl Drop for RawModeGuard {
        fn drop(&mut self) {
            unsafe { SetConsoleMode(self.handle, self.original) };
        }
    }

    pub fn read_stdin_byte() -> Option<u8> {
        let mut byte = [0_u8; 1];
        let mut stdin = std::io::stdin().lock();
        match stdin.read(&mut byte) {
            Ok(1) => Some(byte[0]),
            _ => None,
        }
    }

    pub fn read_stdin_byte_timeout(timeout_ms: u64) -> Option<u8> {
        let handle = unsafe { GetStdHandle(STD_INPUT_HANDLE) };
        let timeout = u32::try_from(timeout_ms.min(u32::MAX as u64)).unwrap_or(u32::MAX);
        if unsafe { WaitForSingleObject(handle, timeout) } == WAIT_OBJECT_0 {
            read_stdin_byte()
        } else {
            None
        }
    }
}
