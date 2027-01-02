//! 原始网络数据包字节 hook（零拷贝优先，与任何 qexed 内部结构体/每包状态解耦）。
//!
//! # 语义
//!
//! - 每次回调只传入宿主独占可写的原始字节缓冲 `&mut Vec<u8>`，**不传协议号、
//!   方向、阶段、会话、包名或任何 qexed 内部结构体**；
//! - 插件可原地改写（长度不超过 `cap`）、缩短（`truncate` / `set_len`）、
//!   或追加（宿主负责扩容）；返回 [`RawHookOutcome::Drop`] 丢弃该帧；
//! - 宿主按注册期声明的阶段集合 [`Stage`] 与当前
//!   [`ConnectionState::stage`](crate::ConnectionState::stage) 路由，
//!   阶段**永不**作为回调参数传递给插件；
//! - 默认无 hook 时零行为变化、零额外分配。
//!
//! # 字节帧挂钩位置
//!
//! | 方向 | 位置 | 字节含义 |
//! |---|---|---|
//! | 入站 | [`crate::PacketStream`] 的 `try_parse_packet`（解密后、解压/转译前） | 已去除传输层 VarInt 长度前缀的帧体字节 |
//! | 出站 | [`crate::PacketSink`] 的 `encode_frame`（压缩后、长度前缀/加密前） | 即将加长度前缀的帧体字节 |
//!
//! 两侧均是「原始网络字节帧体」：`Vec<u8>` 由宿主分配并独占持有，同进程调用
//! 期间 `buf.as_ptr()` / `buf.capacity()` 在原地改写路径上保持不变（零拷贝）。
//! 调用前宿主须保证 `BytesMut` 独占可写（`make_mut` 语义）：`bytes` 1.x 的
//! `BytesMut` 无 `make_mut()` 方法，宿主通过 `split_to` 取得独立帧、
//! 出站独立构造 `body` 后将字节移入宿主独占的 `Vec<u8>` 来满足该约束。
//! 插件**不得**跨边界 `free` 该指针，也不得保存指针供异步使用。
//!
//! # 外部 MIT DLL 的 C ABI 契约
//!
//! 无需引入任何 DLL 依赖；外部 DLL 直接实现以下函数并由宿主通过
//! [`CAbiRawPacketHook`] 适配调用：
//!
//! ```c
//! // 0 = 原地改写成功，-1 = 丢帧，-2 = 需扩容（宿主走两段式兜底）
//! i32 raw_packet_hook(
//!     uint8_t *buf,   // 宿主独占可写缓冲，非空；buf[0..len] 已初始化
//!     size_t   len,   // 当前帧长
//!     size_t   cap,   // 当前缓冲容量
//!     size_t  *out_len // 输出：实际帧长（必须 <= cap）；-2 时输出所需长度
//! );
//! ```
//!
//! 对应 Rust 函数类型：[`RawPacketCAbiFn`]。
//!
//! 约定：
//! 1. 返回 `0`：插件在 `buf[0..cap]` 内原地改写，`*out_len <= len` 可缩短；
//!    宿主随后调用 `Vec::set_len(*out_len)`。若 `*out_len > cap`，宿主返回
//!    [`RawHookError::OutOfBounds`] 错误而不 panic。
//! 2. 返回 `-1`：丢弃该帧（出站不写出，入站跳过继续解析下一帧）。
//! 3. 返回 `-2`：缓冲区不足，插件在 `*out_len` 写出所需长度（受
//!    [`MAX_RAW_HOOK_GROW`] 限制）；宿主分配并清零扩容后以
//!    `len = *out_len`、`cap >= len` **再调用一次**，插件填写内容并返回 `0`
//!    （或 `-1` 丢弃）。第二次仍返回 `-2` 视为错误，避免无限重试。
//! 4. 其他返回值视为 [`RawHookError::UnknownStatus`]。
//! 5. 插件不得 `free` / `realloc` `buf`，不得跨调用持有 `buf` 指针，
//!    不得读取或写入 `buf[0..cap]` 之外的内存（越界由宿主拦截为错误）。
//!
//! # 阶段与生效时机
//!
//! 插件通过核心配置事件收到 `stages` 配置后，调用
//! [`ConnectionState::set_raw_packet_hook`] / [`set_raw_packet_hook_stages`] /
//! [`enable_raw_packet_hook`] / [`disable_raw_packet_hook`] 完成注册与重载。
//! 所有配置变更在**下一帧**分发时立即生效（不修改已取出的 hook 快照），
//! 且绝不进入每包回调参数。

use std::io;

use qexed_packet_id_table::Stage;

use crate::error::TcpConnectError;

/// 外部 MIT DLL 实现的 C ABI 函数签名。
///
/// `buf` 为宿主独占可写缓冲，`len` 为当前帧长，`cap` 为容量，
/// `out_len` 为输出实际帧长（或 `-2` 时所需长度）。返回值见模块文档。
pub type RawPacketCAbiFn =
    unsafe extern "C" fn(buf: *mut u8, len: usize, cap: usize, out_len: *mut usize) -> i32;

/// `RawPacketCAbiFn` 返回 `0`：`*out_len` 长度内原地改写成功。
pub const RAW_HOOK_ABI_OK: i32 = 0;
/// `RawPacketCAbiFn` 返回 `-1`：丢弃当前帧。
pub const RAW_HOOK_ABI_DROP: i32 = -1;
/// `RawPacketCAbiFn` 返回 `-2`：需宿主扩容并二次调用。
pub const RAW_HOOK_ABI_NEED_GROW: i32 = -2;

/// 宿主为 `-2` 两段式扩容兜底允许的最大帧长（64 MiB），防止恶意 `*out_len` 触发巨量分配。
pub const MAX_RAW_HOOK_GROW: usize = 64 * 1024 * 1024;

/// 原始字节 hook 的返回值。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RawHookOutcome {
    /// 字节未变化。
    Keep,
    /// 已在 `buf` 中原地改写（长度可变）。
    Modified,
    /// 丢弃当前帧。
    Drop,
    /// C ABI 边界保护：非法状态或越界长度，宿主转为错误而非 panic。
    Error(RawHookError),
}

/// 原始字节 hook 的边界保护错误。
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum RawHookError {
    #[error("raw packet hook returned out-of-bounds length {out_len} (capacity {cap})")]
    OutOfBounds { out_len: usize, cap: usize },
    #[error("raw packet hook returned unknown status {0}")]
    UnknownStatus(i32),
    #[error("raw packet hook growth request {requested} exceeds limit {limit}")]
    GrowthLimitExceeded { requested: usize, limit: usize },
    #[error("raw packet hook still requires growth after host retry")]
    GrowthRetryExhausted,
}

impl From<RawHookError> for TcpConnectError {
    fn from(err: RawHookError) -> Self {
        TcpConnectError::Io(io::Error::other(err))
    }
}

/// 原始网络字节 hook：**唯一参数是宿主独占可写的原始字节缓冲**。
///
/// 回调签名刻意不包含协议号、方向、阶段、会话、包名等任何状态；
/// 阶段仅在注册期通过 [`crate::ConnectionState::set_raw_packet_hook`] 声明。
pub trait RawPacketHook: Send + Sync {
    /// 原地检查/改写/丢弃原始帧体字节。
    fn on_raw_packet(&self, buf: &mut Vec<u8>) -> RawHookOutcome;
}

/// 将符合 [`RawPacketCAbiFn`] 的外部 DLL 函数适配为 [`RawPacketHook`]。
///
/// 实现了 `-1` 丢帧与 `-2` 两段式扩容兜底；越界/非法状态码均返回
/// [`RawHookOutcome::Error`]，由宿主转换为 [`TcpConnectError`] 而非 panic。
#[derive(Clone, Copy)]
pub struct CAbiRawPacketHook {
    abi: RawPacketCAbiFn,
}

impl CAbiRawPacketHook {
    /// 包装外部 C ABI 函数指针。
    pub const fn new(abi: RawPacketCAbiFn) -> Self {
        Self { abi }
    }

    /// 调用一次 ABI；返回 `(status, out_len)`。
    ///
    /// # Safety
    ///
    /// `buf` 必须指向至少 `cap` 字节的已分配可写内存，且 `len <= cap`，
    /// `out_len` 必须可写。调用者（宿主）保证插件不跨边界释放该指针。
    unsafe fn call(
        &self,
        buf: *mut u8,
        len: usize,
        cap: usize,
    ) -> (i32, usize) {
        let mut out_len = len;
        // SAFETY: 由本方法调用方保证 buf/out_len 有效且 len <= cap；
        // ABI 契约约定 DLL 只在 buf[0..cap] 内写入并设置 *out_len。
        let status = unsafe { (self.abi)(buf, len, cap, &mut out_len) };
        (status, out_len)
    }
}

impl RawPacketHook for CAbiRawPacketHook {
    fn on_raw_packet(&self, buf: &mut Vec<u8>) -> RawHookOutcome {
        let len = buf.len();
        let cap = buf.capacity();
        // SAFETY: Vec 独占可写且 buf.len() <= buf.capacity()，out_len 为栈上局部变量。
        let (status, out_len) = unsafe { self.call(buf.as_mut_ptr(), len, cap) };
        match status {
            RAW_HOOK_ABI_OK => {
                if out_len > cap {
                    return RawHookOutcome::Error(RawHookError::OutOfBounds { out_len, cap });
                }
                // SAFETY: out_len <= cap，且宿主已确保该范围已初始化。
                unsafe { buf.set_len(out_len) };
                if out_len == len {
                    RawHookOutcome::Keep
                } else {
                    RawHookOutcome::Modified
                }
            }
            RAW_HOOK_ABI_DROP => RawHookOutcome::Drop,
            RAW_HOOK_ABI_NEED_GROW => {
                if out_len > MAX_RAW_HOOK_GROW {
                    return RawHookOutcome::Error(RawHookError::GrowthLimitExceeded {
                        requested: out_len,
                        limit: MAX_RAW_HOOK_GROW,
                    });
                }
                // 宿主分配兜底：清零扩容至插件请求长度，再给插件一次机会写入。
                buf.resize(out_len, 0);
                let grown_len = buf.len();
                let grown_cap = buf.capacity();
                // SAFETY: Vec 独占可写且 grown_len <= grown_cap。
                let (retry_status, retry_len) =
                    unsafe { self.call(buf.as_mut_ptr(), grown_len, grown_cap) };
                match retry_status {
                    RAW_HOOK_ABI_OK => {
                        if retry_len > grown_cap {
                            return RawHookOutcome::Error(RawHookError::OutOfBounds {
                                out_len: retry_len,
                                cap: grown_cap,
                            });
                        }
                        // SAFETY: retry_len <= grown_cap，范围内已初始化。
                        unsafe { buf.set_len(retry_len) };
                        RawHookOutcome::Modified
                    }
                    RAW_HOOK_ABI_DROP => RawHookOutcome::Drop,
                    RAW_HOOK_ABI_NEED_GROW => RawHookOutcome::Error(
                        RawHookError::GrowthRetryExhausted,
                    ),
                    other => RawHookOutcome::Error(RawHookError::UnknownStatus(other)),
                }
            }
            other => RawHookOutcome::Error(RawHookError::UnknownStatus(other)),
        }
    }
}

/// 规范化注册期阶段集合：按 [`Stage::ALL`] 顺序去重，保持路由判定为 O(5) 且无重复调用。
pub(crate) fn normalize_stages(stages: &[Stage]) -> Vec<Stage> {
    let mut normalized = Vec::with_capacity(stages.len().min(Stage::ALL.len()));
    for stage in Stage::ALL {
        if stages.contains(stage) {
            normalized.push(*stage);
        }
    }
    normalized
}
