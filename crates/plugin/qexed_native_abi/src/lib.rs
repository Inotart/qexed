//! `qexed_native_abi`：T1 原生 `cdylib` 插件与宿主之间的版本化 C ABI v1。
//!
//! # 设计约定
//!
//! - **无重依赖**：仅使用 `core`，可直接被任意 Rust `cdylib` 或 C/C++ 插件引用。
//! - **稳定布局**：所有跨边界结构体均为 `#[repr(C)]`；不透明插件句柄为
//!   `*mut c_void`，由插件 `create` 分配、`destroy` 释放；字符串一律为 UTF-8
//!   字节切片 `(ptr, len)`，不要求 NUL 结尾。
//! - **版本化**：宿主调用 `qexed_native_abi_version()` 与 `NATIVE_ABI_VERSION`
//!   比对，不匹配则拒绝加载；`NativeHostApi` 自带 `struct_size` / `abi_version`
//!   用于后续扩展。
//! - **输出缓冲两段式**：凡带 `(out_ptr, out_cap)` 的调用统一遵循：
//!   * `out_ptr == null && out_cap == 0`：查询所需字节数，成功返回 `>= 0`；
//!   * `out_cap < 所需字节数` 或 `out_ptr == null`：返回 [`NATIVE_BUFFER_TOO_SMALL`] (`-2`)；
//!   * 成功：写入输出并返回写入字节数（`>= 0`）；
//!   * 其他错误：返回 [`NATIVE_ERR`] (`-1`)。
//!
//!   宿主侧可用 [`call_output_two_phase`] 自动处理查询与扩容；插件侧可用
//!   [`write_output`] 生成符合约定的返回值。
//! - **生命周期**：`create` → `describe`/`register` → `enable` →
//!   `[tick / call / entity_tick_batch / generate_chunk]` → `disable` →
//!   `unload` → `destroy`。宿主在插件生命周期内 **不 dlclose** 动态库，
//!   插件回调不得在 `destroy` 之后访问 `NativeHostApi.user_data`。
//! - **符号表**：必需符号 [`SYM_ABI_VERSION`]、[`SYM_DESCRIBE`]、
//!   [`SYM_CREATE`]、[`SYM_REGISTER`]、[`SYM_ENABLE`]、[`SYM_DISABLE`]、
//!   [`SYM_UNLOAD`]、[`SYM_DESTROY`]；可选符号 [`SYM_TICK`]、[`SYM_CALL`]、
//!   [`SYM_ENTITY_TICK_BATCH`]、[`SYM_GENERATE_CHUNK`]。
//!
//! `NativeEntityState` 与 `qexed_kernel::engine::EntityState` 字段一一对应：
//! `RawId(pub u32)` 使用固定宽度 `u32`，`bool` 使用 `u8`（`0`/`1`）。

use std::ffi::{c_char, c_void};
use std::ptr;

/// 当前原生插件 ABI 版本。
pub const NATIVE_ABI_VERSION: u32 = 1;

/// 成功 / 未明确错误码时的通用成功返回值。
pub const NATIVE_OK: i32 = 0;
/// 通用错误（`>= 0` 表示写入字节数或所需长度；`-1` 表示错误）。
pub const NATIVE_ERR: i64 = -1;
/// 输出缓冲不足，应先以 `out_ptr = null, out_cap = 0` 查询所需长度后重试。
pub const NATIVE_BUFFER_TOO_SMALL: i64 = -2;

/// 日志级别：error。
pub const LOG_LEVEL_ERROR: u8 = 0;
/// 日志级别：warn。
pub const LOG_LEVEL_WARN: u8 = 1;
/// 日志级别：info。
pub const LOG_LEVEL_INFO: u8 = 2;
/// 日志级别：debug。
pub const LOG_LEVEL_DEBUG: u8 = 3;
/// 日志级别：trace。
pub const LOG_LEVEL_TRACE: u8 = 4;

/// `alive` 字段的假值。
pub const ALIVE_FALSE: u8 = 0;
/// `alive` 字段的真值。
pub const ALIVE_TRUE: u8 = 1;

/// 导出符号：`u32 qexed_native_abi_version(void)`。
pub const SYM_ABI_VERSION: &str = "qexed_native_abi_version";
/// 导出符号：`NativePluginInfo qexed_native_describe(void)`。
pub const SYM_DESCRIBE: &str = "qexed_native_describe";
/// 导出符号：`void *qexed_native_create(const NativeHostApi *host_api)`。
pub const SYM_CREATE: &str = "qexed_native_create";
/// 导出符号：`i32 qexed_native_register(void *handle)`。
pub const SYM_REGISTER: &str = "qexed_native_register";
/// 导出符号：`i32 qexed_native_enable(void *handle)`。
pub const SYM_ENABLE: &str = "qexed_native_enable";
/// 导出符号：`i32 qexed_native_disable(void *handle)`。
pub const SYM_DISABLE: &str = "qexed_native_disable";
/// 导出符号：`i32 qexed_native_unload(void *handle)`。
pub const SYM_UNLOAD: &str = "qexed_native_unload";
/// 导出符号：`void qexed_native_destroy(void *handle)`。
pub const SYM_DESTROY: &str = "qexed_native_destroy";
/// 可选导出符号：`void qexed_native_tick(void *handle, u64 tick, u32 delta_ms)`。
pub const SYM_TICK: &str = "qexed_native_tick";
/// 可选导出符号：通用方法调用。
pub const SYM_CALL: &str = "qexed_native_call";
/// 可选导出符号：实体批量 tick。
pub const SYM_ENTITY_TICK_BATCH: &str = "qexed_native_entity_tick_batch";
/// 可选导出符号：区块生成。
pub const SYM_GENERATE_CHUNK: &str = "qexed_native_generate_chunk";

/// `qexed_native_describe` 返回的静态插件描述。
///
/// `id_ptr`/`version_ptr` 指向的字符串在动态库生命周期内必须保持有效（UTF-8）。
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct NativePluginInfo {
    /// ABI 版本，应等于 [`NATIVE_ABI_VERSION`]。
    pub abi_version: u32,
    /// 插件 id UTF-8 字节指针（与 `plugin.toml` 的 `id` 一致）。
    pub id_ptr: *const u8,
    /// 插件 id 字节长度。
    pub id_len: usize,
    /// 插件版本 UTF-8 字节指针。
    pub version_ptr: *const u8,
    /// 插件版本字节长度。
    pub version_len: usize,
    /// 保留标志位（当前为 0）。
    pub flags: u32,
}

/// 与 `qexed_kernel::engine::EntityState` 字段一一对应的 C 布局实体状态。
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NativeEntityState {
    /// 实体唯一 id。
    pub entity_id: u64,
    /// 实体类型 `RawId.0`（固定宽度 `u32`）。
    pub type_raw_id: u32,
    /// 世界坐标 `[x, y, z]`。
    pub pos: [f64; 3],
    /// 偏航角（弧度）。
    pub yaw: f32,
    /// 俯仰角（弧度）。
    pub pitch: f32,
    /// 是否存活（[`ALIVE_TRUE`] / [`ALIVE_FALSE`]）。
    pub alive: u8,
}

/// 宿主日志回调：`0` error / `1` warn / `2` info / `3` debug / `4` trace，其它忽略。
pub type NativeHostLogFn = unsafe extern "C" fn(level: u8, ptr: *const u8, len: usize);

/// 配置项读取回调：路径相对 `<root>/plugins/<id>/config`，输出遵循两段式约定。
pub type NativeHostConfigReadFn = unsafe extern "C" fn(
    user_data: *mut c_void,
    path_ptr: *const u8,
    path_len: usize,
    out_ptr: *mut u8,
    out_cap: usize,
) -> i64;

/// 配置项写入回调：路径相对 `<root>/plugins/<id>/config`，成功返回 `0`。
pub type NativeHostConfigWriteFn = unsafe extern "C" fn(
    user_data: *mut c_void,
    path_ptr: *const u8,
    path_len: usize,
    data_ptr: *const u8,
    data_len: usize,
) -> i32;

/// 调用其它插件的远程服务：输出遵循两段式约定。
pub type NativeHostCallServiceFn = unsafe extern "C" fn(
    user_data: *mut c_void,
    service_ptr: *const u8,
    service_len: usize,
    method_ptr: *const u8,
    method_len: usize,
    req_ptr: *const u8,
    req_len: usize,
    out_ptr: *mut u8,
    out_cap: usize,
) -> i64;

/// 插件服务端命令回调：`args_ptr` 为 JSON 数组字符串（UTF-8），输出遵循两段式约定。
pub type NativeCommandCallbackFn = unsafe extern "C" fn(
    user_data: *mut c_void,
    args_ptr: *const u8,
    args_len: usize,
    out_ptr: *mut u8,
    out_cap: usize,
) -> i64;

/// 插件向宿主注册服务端命令：成功返回 `0`，失败返回 `-1`。
pub type NativeHostRegisterCommandFn = unsafe extern "C" fn(
    user_data: *mut c_void,
    name_ptr: *const u8,
    name_len: usize,
    description_ptr: *const u8,
    description_len: usize,
    callback: NativeCommandCallbackFn,
    callback_user_data: *mut c_void,
) -> i32;

/// 插件注册的 tick 回调。
pub type NativeTickCallbackFn =
    unsafe extern "C" fn(user_data: *mut c_void, tick: u64, delta_ms: u32);

/// 插件向宿主注册按间隔触发的 tick 回调：成功返回 `0`，失败返回 `-1`。
pub type NativeHostRegisterTickFn = unsafe extern "C" fn(
    user_data: *mut c_void,
    interval_ms: u32,
    callback: NativeTickCallbackFn,
    callback_user_data: *mut c_void,
) -> i32;

/// 宿主提供给插件的版本化函数表。
///
/// 所有函数指针均可为 `None`（不支持）；插件必须先判空再调用。
/// `user_data` 为宿主私有上下文指针，插件只能原样回传给宿主回调。
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct NativeHostApi {
    /// `sizeof(NativeHostApi)`，用于 ABI 演进检查。
    pub struct_size: u32,
    /// [`NATIVE_ABI_VERSION`]。
    pub abi_version: u32,
    /// 宿主私有上下文指针。
    pub user_data: *mut c_void,
    /// 日志回调。
    pub log: Option<NativeHostLogFn>,
    /// 读取插件配置目录内文件。
    pub config_read: Option<NativeHostConfigReadFn>,
    /// 写入插件配置目录内文件。
    pub config_write: Option<NativeHostConfigWriteFn>,
    /// 调用已注册的远程服务。
    pub call_service: Option<NativeHostCallServiceFn>,
    /// 注册服务端命令。
    pub register_command: Option<NativeHostRegisterCommandFn>,
    /// 注册按间隔触发的 tick 回调。
    pub register_tick: Option<NativeHostRegisterTickFn>,
}

impl NativeHostApi {
    /// 构造 v1 函数表（`struct_size` 与 `abi_version` 自动填入）。
    #[must_use]
    pub const fn new(user_data: *mut c_void) -> Self {
        Self {
            struct_size: std::mem::size_of::<Self>() as u32,
            abi_version: NATIVE_ABI_VERSION,
            user_data,
            log: None,
            config_read: None,
            config_write: None,
            call_service: None,
            register_command: None,
            register_tick: None,
        }
    }

    /// 发送一条日志（回调缺失或级别非法时忽略）。
    ///
    /// # Safety
    /// `ptr` 必须指向 `len` 个可读字节（或 `len == 0` 时允许为空），
    /// 且 `user_data` 必须在插件生命周期内有效。
    pub unsafe fn log(&self, level: u8, text: &str) {
        if level <= LOG_LEVEL_TRACE
            && let Some(log) = self.log
        {
            unsafe { log(level, text.as_ptr(), text.len()) };
        }
    }
}

/// `u32 qexed_native_abi_version(void)`。
pub type NativeAbiVersionFn = unsafe extern "C" fn() -> u32;
/// `NativePluginInfo qexed_native_describe(void)`。
pub type NativeDescribeFn = unsafe extern "C" fn() -> NativePluginInfo;
/// `void *qexed_native_create(const NativeHostApi *host_api)`。
pub type NativeCreateFn = unsafe extern "C" fn(host_api: *const NativeHostApi) -> *mut c_void;
/// `i32 qexed_native_<lifecycle>(void *handle)`。
pub type NativeLifecycleFn = unsafe extern "C" fn(handle: *mut c_void) -> i32;
/// `void qexed_native_destroy(void *handle)`。
pub type NativeDestroyFn = unsafe extern "C" fn(handle: *mut c_void);
/// `void qexed_native_tick(void *handle, u64 tick, u32 delta_ms)`。
pub type NativeTickFn = unsafe extern "C" fn(handle: *mut c_void, tick: u64, delta_ms: u32);
/// `i64 qexed_native_call(void *handle, method, req, out)`。
pub type NativeCallFn = unsafe extern "C" fn(
    handle: *mut c_void,
    method_ptr: *const u8,
    method_len: usize,
    req_ptr: *const u8,
    req_len: usize,
    out_ptr: *mut u8,
    out_cap: usize,
) -> i64;
/// `void qexed_native_entity_tick_batch(void *handle, *mut NativeEntityState, usize)`。
pub type NativeEntityTickBatchFn =
    unsafe extern "C" fn(handle: *mut c_void, entities_ptr: *mut NativeEntityState, len: usize);
/// `i64 qexed_native_generate_chunk(void *handle, seed, dim, x, z, out)`。
pub type NativeGenerateChunkFn = unsafe extern "C" fn(
    handle: *mut c_void,
    seed: i64,
    dim_ptr: *const u8,
    dim_len: usize,
    x: i32,
    z: i32,
    out_ptr: *mut u8,
    out_cap: usize,
) -> i64;

/// 从原始 `(ptr, len)` 构造字节切片；`len == 0` 时允许空指针。
///
/// # Safety
/// 若 `len > 0`，`ptr` 必须指向至少 `len` 个有效可读字节，且在整个返回切片使用期间有效。
#[must_use]
pub unsafe fn slice_from_raw<'a>(ptr: *const u8, len: usize) -> Option<&'a [u8]> {
    if len == 0 {
        return Some(&[]);
    }
    if ptr.is_null() {
        return None;
    }
    Some(unsafe { std::slice::from_raw_parts(ptr, len) })
}

/// 从原始 `(ptr, len)` 构造 UTF-8 字符串；`len == 0` 时允许空指针。
///
/// # Safety
/// 同 [`slice_from_raw`]。
#[must_use]
pub unsafe fn str_from_raw<'a>(ptr: *const u8, len: usize) -> Option<&'a str> {
    unsafe { slice_from_raw(ptr, len) }.and_then(|bytes| std::str::from_utf8(bytes).ok())
}

/// 解析 [`NativePluginInfo`] 中的 `(id, version)`；缺失或非法 UTF-8 时返回 `None`。
///
/// # Safety
/// `info` 中的指针必须在调用期间指向有效的静态字符串。
#[must_use]
pub unsafe fn describe_strings(info: &NativePluginInfo) -> Option<(&str, &str)> {
    let id = unsafe { str_from_raw(info.id_ptr, info.id_len) }?;
    let version = unsafe { str_from_raw(info.version_ptr, info.version_len) }?;
    if id.is_empty() || version.is_empty() {
        return None;
    }
    Some((id, version))
}

/// 按两段式输出约定写入 `data`，返回写入长度或 [`NATIVE_BUFFER_TOO_SMALL`]。
///
/// # Safety
/// 若 `out_cap > 0`，`out_ptr` 必须指向至少 `out_cap` 个可写字节。
#[must_use]
pub unsafe fn write_output(data: &[u8], out_ptr: *mut u8, out_cap: usize) -> i64 {
    if out_ptr.is_null() && out_cap == 0 {
        return i64::try_from(data.len()).unwrap_or(i64::MAX);
    }
    if out_ptr.is_null() || out_cap < data.len() {
        return NATIVE_BUFFER_TOO_SMALL;
    }
    unsafe { ptr::copy_nonoverlapping(data.as_ptr(), out_ptr, data.len()) };
    i64::try_from(data.len()).unwrap_or(i64::MAX)
}

/// 以两段式协议调用带输出缓冲的 FFI 函数，返回输出字节或错误码。
///
/// 先以 `(null, 0)` 查询所需长度；若插件返回 [`NATIVE_BUFFER_TOO_SMALL`]
/// 而非所需长度，则退化为渐进扩容（上限 4 MiB）。
///
/// # Safety
/// 闭包必须遵守两段式输出约定，并正确维护 `out_ptr`/`out_cap` 的有效性。
pub unsafe fn call_output_two_phase<F>(mut call: F) -> Result<Vec<u8>, i64>
where
    F: FnMut(*mut u8, usize) -> i64,
{
    let needed = call(ptr::null_mut(), 0);
    let mut cap = match needed {
        NATIVE_ERR | NATIVE_BUFFER_TOO_SMALL => 4096usize,
        n if n > 0 => usize::try_from(n).unwrap_or(usize::MAX).max(1),
        _ => 0,
    };
    if cap == 0 {
        return Ok(Vec::new());
    }
    loop {
        let mut buf = vec![0u8; cap];
        let written = call(buf.as_mut_ptr(), buf.len());
        if written >= 0 {
            let len = usize::try_from(written).unwrap_or(usize::MAX);
            if len <= buf.len() {
                buf.truncate(len);
                return Ok(buf);
            }
            return Err(NATIVE_ERR);
        }
        if written != NATIVE_BUFFER_TOO_SMALL {
            return Err(written);
        }
        if cap >= 4 * 1024 * 1024 {
            return Err(NATIVE_BUFFER_TOO_SMALL);
        }
        cap = (cap * 2).min(4 * 1024 * 1024);
    }
}

/// 将 UTF-8 字节转为 `c_char` 指针（仅供 C 侧互操作辅助）。
#[must_use]
pub const fn as_c_char_ptr(ptr: *const u8) -> *const c_char {
    ptr.cast::<c_char>()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abi_layout_matches_c_repr_expectations() {
        assert_eq!(NATIVE_ABI_VERSION, 1);
        assert_eq!(std::mem::size_of::<NativeEntityState>(), 56);
        assert_eq!(
            std::mem::offset_of!(NativeEntityState, type_raw_id),
            8
        );
        assert_eq!(std::mem::offset_of!(NativeEntityState, pos), 16);
        assert_eq!(std::mem::offset_of!(NativeEntityState, yaw), 40);
        assert_eq!(std::mem::offset_of!(NativeEntityState, pitch), 44);
        assert_eq!(std::mem::offset_of!(NativeEntityState, alive), 48);
        let api = NativeHostApi::new(ptr::null_mut());
        assert_eq!(api.abi_version, NATIVE_ABI_VERSION);
        assert_eq!(usize::try_from(api.struct_size).unwrap(), std::mem::size_of::<NativeHostApi>());
    }

    #[test]
    fn write_output_and_two_phase_round_trip() {
        let payload = b"hello native";
        let mut buffer = vec![0u8; payload.len()];
        assert_eq!(
            unsafe { write_output(payload, buffer.as_mut_ptr(), 3) },
            NATIVE_BUFFER_TOO_SMALL
        );
        assert_eq!(
            unsafe { write_output(payload, buffer.as_mut_ptr(), buffer.len()) },
            payload.len() as i64
        );
        assert_eq!(&buffer, payload);
        assert_eq!(
            unsafe { write_output(payload, ptr::null_mut(), 0) },
            payload.len() as i64
        );

        let result = unsafe { call_output_two_phase(|out, cap| write_output(payload, out, cap)) };
        assert_eq!(result.unwrap(), payload);

        let err = unsafe { call_output_two_phase(|_, _| NATIVE_ERR) };
        assert_eq!(err.unwrap_err(), NATIVE_ERR);

        // 仅支持缓冲不足提示（不返回所需长度）的插件也能通过扩容完成。
        let mut inner = vec![0u8; 12];
        let grow = unsafe {
            call_output_two_phase(|out, cap| {
                if cap < inner.len() {
                    NATIVE_BUFFER_TOO_SMALL
                } else {
                    write_output(&inner, out, cap)
                }
            })
        };
        assert_eq!(grow.unwrap().len(), inner.len());
        inner.clear();
    }

    #[test]
    fn raw_strings_and_describe_validation() {
        let id = b"qexed.native.example";
        let version = b"0.1.0";
        let info = NativePluginInfo {
            abi_version: NATIVE_ABI_VERSION,
            id_ptr: id.as_ptr(),
            id_len: id.len(),
            version_ptr: version.as_ptr(),
            version_len: version.len(),
            flags: 0,
        };
        assert_eq!(unsafe { describe_strings(&info) }, Some(("qexed.native.example", "0.1.0")));
        assert_eq!(unsafe { str_from_raw(ptr::null(), 0) }, Some(""));
        assert_eq!(unsafe { str_from_raw(ptr::null(), 3) }, None);
        let empty = NativePluginInfo { id_len: 0, ..info };
        assert_eq!(unsafe { describe_strings(&empty) }, None);
    }
}
