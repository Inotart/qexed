//! CPU 调用栈采样后端（跨平台）：
//! - Windows x86_64：`CreateToolhelp32Snapshot` + `GetThreadTimes`（CPU 时间增量筛选）+ `SuspendThread`
//!   + `GetThreadContext` + `StackWalk64` + `SymFromAddrW` 采样真实业务线程调用栈。
//! - Linux / macOS：`setitimer(ITIMER_PROF)` + `SIGPROF` 中断真实 CPU 消费线程，
//!   信号处理中 `backtrace()` 记录地址，采样结束后通过 `backtrace_symbols` 解析符号。
//! - 其它平台：仅阶段打点（`BackendKind::PhaseOnly`），报告中如实标注无调用栈采样。

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crate::profiler::current_phase;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BackendKind {
    #[allow(dead_code)]
    WindowsStackWalk,
    #[allow(dead_code)]
    UnixSigprof,
    #[allow(dead_code)]
    PhaseOnly,
}

pub(crate) fn backend_kind() -> BackendKind {
    #[cfg(all(windows, target_arch = "x86_64"))]
    {
        BackendKind::WindowsStackWalk
    }
    #[cfg(unix)]
    {
        BackendKind::UnixSigprof
    }
    #[cfg(not(any(all(windows, target_arch = "x86_64"), unix)))]
    {
        BackendKind::PhaseOnly
    }
}

pub(crate) fn backend_description() -> &'static str {
    match backend_kind() {
        BackendKind::WindowsStackWalk => {
            "Win32 GetThreadTimes(CPU 增量) + SuspendThread/GetThreadContext/StackWalk64 + SymFromAddrW"
        }
        BackendKind::UnixSigprof => "POSIX ITIMER_PROF/SIGPROF + backtrace() + backtrace_symbols",
        BackendKind::PhaseOnly => "仅阶段打点（当前平台未提供调用栈采样后端）",
    }
}

pub(crate) fn current_thread_id() -> u64 {
    #[cfg(all(windows, target_arch = "x86_64"))]
    {
        windows::current_thread_id() as u64
    }
    #[cfg(unix)]
    {
        unix::current_thread_id()
    }
    #[cfg(not(any(all(windows, target_arch = "x86_64"), unix)))]
    {
        0
    }
}

/// 登记真实被测负载线程（Windows 工具快照耗时较长时，让负载线程主动登记自身真实 TID，
/// 使采样器可在快照完成前就按真实 CPU 时间增量采集其调用栈；不产生任何伪造样本）。
pub(crate) fn register_workload_thread() {
    #[cfg(all(windows, target_arch = "x86_64"))]
    windows::register_current_thread_id();
    #[cfg(not(all(windows, target_arch = "x86_64")))]
    {}
}

/// 在采样线程启动前初始化符号引擎（避免初始化开销计入被测负载）。
pub(crate) fn prepare() {
    #[cfg(all(windows, target_arch = "x86_64"))]
    windows::prepare();
    #[cfg(unix)]
    unix::prepare();
}

pub(crate) fn sample_loop(
    stop: Arc<AtomicBool>,
    hz: u32,
    max_samples: usize,
) -> Vec<(String, Vec<u64>)> {
    let sampler_tid = current_thread_id();
    match backend_kind() {
        BackendKind::WindowsStackWalk => {
            #[cfg(all(windows, target_arch = "x86_64"))]
            {
                windows::sample_loop(stop, hz, max_samples, sampler_tid as u32)
            }
            #[cfg(not(all(windows, target_arch = "x86_64")))]
            {
                let _ = (stop, hz, max_samples, sampler_tid);
                Vec::new()
            }
        }
        BackendKind::UnixSigprof => {
            #[cfg(unix)]
            {
                unix::sample_loop(stop, hz, max_samples, sampler_tid)
            }
            #[cfg(not(unix))]
            {
                let _ = (stop, hz, max_samples, sampler_tid);
                Vec::new()
            }
        }
        BackendKind::PhaseOnly => {
            let period = Duration::from_secs_f64(1.0 / hz.max(1) as f64);
            let mut out = Vec::new();
            while !stop.load(Ordering::Relaxed) && out.len() < max_samples {
                out.push((current_phase(), Vec::new()));
                std::thread::sleep(period);
            }
            out
        }
    }
}

/// 采样结束后统一解析符号，避免 Windows DbgHelp 符号解析开销扰动采样节拍。
pub(crate) fn symbolize(raw: Vec<(String, Vec<u64>)>) -> Vec<(String, Vec<String>)> {
    match backend_kind() {
        BackendKind::WindowsStackWalk => {
            #[cfg(all(windows, target_arch = "x86_64"))]
            {
                windows::symbolize(raw)
            }
            #[cfg(not(all(windows, target_arch = "x86_64")))]
            {
                let _ = raw;
                Vec::new()
            }
        }
        BackendKind::UnixSigprof => {
            #[cfg(unix)]
            {
                unix::symbolize(raw)
            }
            #[cfg(not(unix))]
            {
                let _ = raw;
                Vec::new()
            }
        }
        BackendKind::PhaseOnly => raw
            .into_iter()
            .map(|(phase, _)| (phase, Vec::new()))
            .collect(),
    }
}

#[cfg(all(windows, target_arch = "x86_64"))]
mod windows {
    use super::*;
    use std::collections::HashMap;
    use std::ffi::c_void;
    use std::time::Instant;

    type Handle = *mut c_void;
    const IMAGE_FILE_MACHINE_AMD64: u32 = 0x8664;
    const CONTEXT_AMD64: u32 = 0x0010_0000;
    const CONTEXT_CONTROL: u32 = 0x0000_0001;
    const CONTEXT_INTEGER: u32 = 0x0000_0002;
    const CONTEXT_FLOATING_POINT: u32 = 0x0000_0008;
    const CONTEXT_FULL: u32 =
        CONTEXT_AMD64 | CONTEXT_CONTROL | CONTEXT_INTEGER | CONTEXT_FLOATING_POINT;
    const ADDRESS_MODE_FLAT: u32 = 3;
    const TH32CS_SNAPTHREAD: u32 = 0x0000_0004;
    const THREAD_GET_CONTEXT: u32 = 0x0008;
    const THREAD_SUSPEND_RESUME: u32 = 0x0002;
    const THREAD_QUERY_INFORMATION: u32 = 0x0040;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct ThreadEntry32 {
        size: u32,
        usage: u32,
        thread_id: u32,
        owner_process_id: u32,
        base_pri: i32,
        delta_pri: i32,
        flags: u32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct FileTime {
        low: u32,
        high: u32,
    }

    impl FileTime {
        fn ticks(self) -> u64 {
            ((self.high as u64) << 32) | self.low as u64
        }
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Address64 {
        offset: u64,
        segment: u16,
        mode: u32,
    }

    /// 与 dbghelp.h `KDHELP64` 对齐（112 字节）。
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct KdHelp64 {
        thread: u64,
        th_callback_stack: u32,
        th_callback_bstore: u32,
        next_callback: u32,
        frame_pointer: u32,
        ki_call_user_mode: u64,
        ke_user_callback_dispatcher: u64,
        system_range_start: u64,
        ki_user_exception_dispatcher: u64,
        stack_base: u64,
        stack_limit: u64,
        build_version: u32,
        reserved0: u32,
        reserved1: [u64; 4],
    }

    /// 与 dbghelp.h `STACKFRAME64` x64 对齐（264 字节）。
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct StackFrame64 {
        addr_pc: Address64,
        addr_return: Address64,
        addr_frame: Address64,
        addr_stack: Address64,
        addr_bstore: Address64,
        func_table_entry: *mut c_void,
        params: [u64; 4],
        far: i32,
        virtual_: i32,
        reserved: [u64; 3],
        kd_help: KdHelp64,
    }

    impl Default for StackFrame64 {
        fn default() -> Self {
            let flat = Address64 {
                offset: 0,
                segment: 0,
                mode: ADDRESS_MODE_FLAT,
            };
            Self {
                addr_pc: flat,
                addr_return: flat,
                addr_frame: flat,
                addr_stack: flat,
                addr_bstore: flat,
                func_table_entry: std::ptr::null_mut(),
                params: [0; 4],
                far: 0,
                virtual_: 0,
                reserved: [0; 3],
                kd_help: KdHelp64 {
                    thread: 0,
                    th_callback_stack: 0,
                    th_callback_bstore: 0,
                    next_callback: 0,
                    frame_pointer: 0,
                    ki_call_user_mode: 0,
                    ke_user_callback_dispatcher: 0,
                    system_range_start: 0,
                    ki_user_exception_dispatcher: 0,
                    stack_base: 0,
                    stack_limit: 0,
                    build_version: 0,
                    reserved0: 0,
                    reserved1: [0; 4],
                },
            }
        }
    }

    /// dbghelp.h `SYMBOL_INFOW` 头部（含尾部 8 字节对齐，共 88 字节），后接 UTF-16 名称缓冲。
    #[repr(C)]
    struct SymbolInfoHeader {
        size_of_struct: u32,
        type_index: u32,
        reserved: [u64; 2],
        index: u32,
        size: u32,
        mod_base: u64,
        flags: u32,
        value: u64,
        address: u64,
        register_: u32,
        scope: u32,
        tag: u32,
        name_len: u32,
        max_name_len: u32,
    }

    #[repr(C)]
    struct ModuleInfo {
        base: Handle,
        size: u32,
        entry_point: Handle,
    }

    /// `CONTEXT` x64：1232 字节，16 字节对齐；ContextFlags 位于 +48，Rsp +152，Rbp +160，Rip +248。
    #[repr(C, align(16))]
    struct Context64([u8; 1232]);

    impl Context64 {
        fn new_full() -> Self {
            let mut ctx = Self([0; 1232]);
            ctx.0[48..52].copy_from_slice(&CONTEXT_FULL.to_ne_bytes());
            ctx
        }
        fn get_u64(&self, offset: usize) -> u64 {
            u64::from_ne_bytes(self.0[offset..offset + 8].try_into().unwrap_or([0; 8]))
        }
    }

    unsafe extern "system" {
        fn GetCurrentProcess() -> Handle;
        fn GetCurrentProcessId() -> u32;
        fn GetCurrentThreadId() -> u32;
        fn CreateToolhelp32Snapshot(dw_flags: u32, th32_process_id: u32) -> Handle;
        fn Thread32First(h_snapshot: Handle, lpte: *mut ThreadEntry32) -> i32;
        fn Thread32Next(h_snapshot: Handle, lpte: *mut ThreadEntry32) -> i32;
        fn OpenThread(desired_access: u32, inherit_handle: i32, thread_id: u32) -> Handle;
        fn SuspendThread(h_thread: Handle) -> u32;
        fn ResumeThread(h_thread: Handle) -> u32;
        fn GetThreadContext(h_thread: Handle, lp_context: *mut Context64) -> i32;
        fn GetThreadTimes(
            h_thread: Handle,
            creation_time: *mut FileTime,
            exit_time: *mut FileTime,
            kernel_time: *mut FileTime,
            user_time: *mut FileTime,
        ) -> i32;
        fn CloseHandle(h_object: Handle) -> i32;
        fn EnumProcessModules(
            h_process: Handle,
            lph_module: *mut Handle,
            cb: u32,
            lpcb_needed: *mut u32,
        ) -> i32;
        fn GetModuleInformation(
            h_process: Handle,
            h_module: Handle,
            lpmi: *mut ModuleInfo,
            cb: u32,
        ) -> i32;
        fn GetModuleFileNameW(h_module: Handle, lp_filename: *mut u16, n_size: u32) -> u32;
        fn SymSetOptions(options: u32) -> u32;
        fn SymLoadModuleExW(
            h_process: Handle,
            h_file: Handle,
            image_name: *const u16,
            module_name: *const u16,
            base_of_dll: u64,
            size_of_image: u32,
            data: *const c_void,
            flags: u32,
        ) -> u64;
        fn SymInitializeW(h_process: Handle, user_search_path: *const u16, invade: i32) -> i32;
        fn SymCleanup(h_process: Handle) -> i32;
        fn StackWalk64(
            machine_type: u32,
            h_process: Handle,
            h_thread: Handle,
            stack_frame: *mut StackFrame64,
            context_record: *mut c_void,
            read_memory: *const c_void,
            function_table_access: *const c_void,
            get_module_base: *const c_void,
            translate_address: *const c_void,
        ) -> i32;
        fn SymFunctionTableAccess64(h_process: Handle, addr_base: u64) -> *mut c_void;
        fn SymGetModuleBase64(h_process: Handle, addr_base: u64) -> u64;
        fn SymFromAddrW(
            h_process: Handle,
            address: u64,
            displacement: *mut u64,
            symbol: *mut u8,
        ) -> i32;
    }

    pub(super) fn current_thread_id() -> u32 {
        unsafe { GetCurrentThreadId() }
    }

    fn symbolize_addr(process: Handle, addr: u64, cache: &mut HashMap<u64, String>) -> String {
        if let Some(name) = cache.get(&addr) {
            return name.clone();
        }
        // 使用 u64 缓冲保证 SYMBOL_INFOW 8 字节对齐；size_of_struct 必须为 sizeof(SYMBOL_INFOW)=88。
        let mut words = vec![0_u64; (88 + 256 * 2) / 8 + 2];
        let buf = words.as_mut_ptr().cast::<u8>();
        let header = SymbolInfoHeader {
            size_of_struct: std::mem::size_of::<SymbolInfoHeader>() as u32,
            type_index: 0,
            reserved: [0; 2],
            index: 0,
            size: 0,
            mod_base: 0,
            flags: 0,
            value: 0,
            address: 0,
            register_: 0,
            scope: 0,
            tag: 0,
            name_len: 0,
            max_name_len: 256,
        };
        unsafe {
            std::ptr::write(buf.cast::<SymbolInfoHeader>(), header);
        }
        let ok = unsafe { SymFromAddrW(process, addr, std::ptr::null_mut(), buf) } != 0;
        if !ok {
            return format!("0x{addr:x}");
        }
        let name_len = u32::from_ne_bytes(
            unsafe { std::slice::from_raw_parts(buf.add(76), 4) }
                .try_into()
                .unwrap_or([0; 4]),
        ) as usize;
        let units = name_len.min(256);
        let words_u16: Vec<u16> =
            unsafe { std::slice::from_raw_parts(buf.add(84).cast::<u16>(), units) }
                .iter()
                .copied()
                .take_while(|&u| u != 0)
                .collect();
        let name = String::from_utf16_lossy(&words_u16).trim().to_string();
        let result = if name.is_empty() {
            format!("0x{addr:x}")
        } else {
            name
        };
        cache.insert(addr, result.clone());
        result
    }

    fn collect_thread_ids() -> Vec<u32> {
        let pid = unsafe { GetCurrentProcessId() };
        let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
        let mut ids = Vec::new();
        if snapshot == (-1_isize) as *mut c_void || snapshot.is_null() {
            return ids;
        }
        let mut entry = ThreadEntry32 {
            size: std::mem::size_of::<ThreadEntry32>() as u32,
            ..Default::default()
        };
        let mut ok = unsafe { Thread32First(snapshot, &mut entry) } != 0;
        while ok {
            if entry.owner_process_id == pid {
                ids.push(entry.thread_id);
            }
            entry.size = std::mem::size_of::<ThreadEntry32>() as u32;
            ok = unsafe { Thread32Next(snapshot, &mut entry) } != 0;
        }
        unsafe { CloseHandle(snapshot) };
        ids
    }

    static SNAPSHOT_IDS: std::sync::Mutex<Vec<u32>> = std::sync::Mutex::new(Vec::new());
    static REGISTERED_IDS: std::sync::Mutex<Vec<u32>> = std::sync::Mutex::new(Vec::new());
    static DISCOVERY_IN_FLIGHT: AtomicBool = AtomicBool::new(false);

    fn known_thread_ids() -> Vec<u32> {
        let mut ids = REGISTERED_IDS.lock().map(|g| g.clone()).unwrap_or_default();
        if let Ok(snapshot) = SNAPSHOT_IDS.lock() {
            for tid in snapshot.iter() {
                if !ids.contains(tid) {
                    ids.push(*tid);
                }
            }
        }
        ids
    }

    pub(super) fn register_current_thread_id() {
        let tid = current_thread_id();
        if let Ok(mut ids) = REGISTERED_IDS.lock()
            && !ids.contains(&tid)
        {
            ids.push(tid);
        }
    }

    pub(super) fn prepare() {
        let process = unsafe { GetCurrentProcess() };
        // SYMOPT_UNDNAME(0x2) | SYMOPT_DEFERRED_LOADS(0x4) | SYMOPT_NO_PROMPTS(0x80000)
        unsafe { SymSetOptions(0x2 | 0x4 | 0x8_0000) };
        // CreateToolhelp32Snapshot 在繁忙系统上可能耗时数百毫秒，放在后台异步刷新，
        // 避免延迟有界采样窗口；被测负载线程也可主动登记真实 TID 以立即纳入采样。
        if !DISCOVERY_IN_FLIGHT.swap(true, Ordering::AcqRel) {
            let spawned = std::thread::Builder::new()
                .name("perf-thread-discovery".to_string())
                .spawn(|| {
                    let ids = collect_thread_ids();
                    if let Ok(mut guard) = SNAPSHOT_IDS.lock() {
                        *guard = ids;
                    }
                    DISCOVERY_IN_FLIGHT.store(false, Ordering::Release);
                });
            if spawned.is_err() {
                DISCOVERY_IN_FLIGHT.store(false, Ordering::Release);
            }
        }
        unsafe {
            let search_path = std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(|d| d.to_string_lossy().into_owned()))
                .unwrap_or_default();
            let search_wide: Vec<u16> = search_path
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            let path = if search_wide.len() > 1 {
                search_wide.as_ptr()
            } else {
                std::ptr::null()
            };
            if SymInitializeW(process, path, 0) == 0 {
                return;
            }
            // 显式注册当前进程全部模块及其 SizeOfImage，确保主程序 PDB 与系统 DLL 导出符号可用。
            let mut modules = [std::ptr::null_mut::<c_void>(); 512];
            let mut needed = 0_u32;
            if EnumProcessModules(
                process,
                modules.as_mut_ptr(),
                std::mem::size_of_val(&modules) as u32,
                &mut needed,
            ) == 0
            {
                return;
            }
            let count = (needed as usize / std::mem::size_of::<Handle>()).min(modules.len());
            let mut path_buf = [0_u16; 1024];
            for &hmod in &modules[..count] {
                let mut info = ModuleInfo {
                    base: std::ptr::null_mut(),
                    size: 0,
                    entry_point: std::ptr::null_mut(),
                };
                if GetModuleInformation(
                    process,
                    hmod,
                    &mut info,
                    std::mem::size_of::<ModuleInfo>() as u32,
                ) == 0
                    || info.size == 0
                {
                    continue;
                }
                let len = GetModuleFileNameW(hmod, path_buf.as_mut_ptr(), path_buf.len() as u32);
                if len == 0 || (len as usize) >= path_buf.len() {
                    continue;
                }
                SymLoadModuleExW(
                    process,
                    std::ptr::null_mut(),
                    path_buf.as_ptr(),
                    std::ptr::null(),
                    info.base as u64,
                    info.size,
                    std::ptr::null(),
                    0,
                );
            }
        }
    }

    fn thread_cpu_ticks(thread: Handle) -> Option<u64> {
        let mut creation = FileTime { low: 0, high: 0 };
        let mut exit = FileTime { low: 0, high: 0 };
        let mut kernel = FileTime { low: 0, high: 0 };
        let mut user = FileTime { low: 0, high: 0 };
        let ok =
            unsafe { GetThreadTimes(thread, &mut creation, &mut exit, &mut kernel, &mut user) }
                != 0;
        ok.then(|| kernel.ticks().saturating_add(user.ticks()))
    }

    /// 仅在线程挂起期间采集原始 PC 地址，符号解析放到挂起区间外以降低扰动。
    fn capture_thread(process: Handle, thread: Handle) -> Vec<u64> {
        if unsafe { SuspendThread(thread) } == u32::MAX {
            return Vec::new();
        }
        let mut addrs = Vec::new();
        let mut ctx = Context64::new_full();
        let ok = unsafe { GetThreadContext(thread, &mut ctx) } != 0;
        if ok {
            let rip = ctx.get_u64(248);
            let rsp = ctx.get_u64(152);
            let rbp = ctx.get_u64(160);
            let mut frame = StackFrame64::default();
            frame.addr_pc.offset = rip;
            frame.addr_stack.offset = rsp;
            frame.addr_frame.offset = rbp;
            let fn_access = SymFunctionTableAccess64 as *const () as *const c_void;
            let mod_base = SymGetModuleBase64 as *const () as *const c_void;
            for _ in 0..32 {
                let stepped = unsafe {
                    StackWalk64(
                        IMAGE_FILE_MACHINE_AMD64,
                        process,
                        thread,
                        &mut frame,
                        ctx.0.as_mut_ptr().cast(),
                        std::ptr::null(),
                        fn_access,
                        mod_base,
                        std::ptr::null(),
                    )
                } != 0;
                if !stepped || frame.addr_pc.offset == 0 {
                    break;
                }
                let pc = frame.addr_pc.offset;
                if addrs.last() != Some(&pc) {
                    addrs.push(pc);
                }
                if frame.addr_return.offset == 0 {
                    break;
                }
            }
        }
        unsafe {
            ResumeThread(thread);
        }
        addrs
    }

    /// 按 `GetThreadTimes` 的真实 CPU 增量筛选本 tick 需要采样的线程；首次观测仅建立基线。
    fn poll_candidates(
        thread_ids: &[u32],
        sampler_tid: u32,
        prev_ticks: &mut HashMap<u32, u64>,
        max_delta: &mut u64,
        candidates_total: &mut usize,
    ) -> Vec<(u32, Handle, u64)> {
        let mut candidates: Vec<(u32, Handle, u64)> = Vec::new();
        for &tid in thread_ids {
            if tid == sampler_tid {
                continue;
            }
            let handle = unsafe {
                OpenThread(
                    THREAD_GET_CONTEXT | THREAD_SUSPEND_RESUME | THREAD_QUERY_INFORMATION,
                    0,
                    tid,
                )
            };
            if handle.is_null() {
                continue;
            }
            if let Some(cpu_ticks) = thread_cpu_ticks(handle) {
                let delta = match prev_ticks.get(&tid) {
                    Some(&old) => cpu_ticks.saturating_sub(old),
                    None => {
                        prev_ticks.insert(tid, cpu_ticks);
                        0
                    }
                };
                prev_ticks.insert(tid, cpu_ticks);
                *max_delta = (*max_delta).max(delta);
                if delta > 0 {
                    candidates.push((tid, handle, delta));
                } else {
                    unsafe { CloseHandle(handle) };
                }
            } else {
                unsafe { CloseHandle(handle) };
            }
        }
        // 每 tick 只采样 CPU 增量最大的前 4 个线程，控制采样器自身开销。
        candidates.sort_by_key(|c| std::cmp::Reverse(c.2));
        *candidates_total += candidates.len();
        candidates
    }

    pub(super) fn sample_loop(
        stop: Arc<AtomicBool>,
        hz: u32,
        max_samples: usize,
        sampler_tid: u32,
    ) -> Vec<(String, Vec<u64>)> {
        let process = unsafe { GetCurrentProcess() };
        let thread_ids = known_thread_ids();
        let period = Duration::from_secs_f64(1.0 / hz.max(1) as f64);
        let mut next = Instant::now();
        let mut prev_ticks: HashMap<u32, u64> = HashMap::new();
        let mut out = Vec::new();
        let debug = std::env::var_os("QEXED_PERF_DEBUG").is_some();
        let (mut ticks, mut max_delta, mut candidates_total, mut captured) =
            (0_usize, 0_u64, 0_usize, 0_usize);
        let mut capture_ms = 0_u64;

        while !stop.load(Ordering::Relaxed) && out.len() < max_samples {
            ticks += 1;
            let candidates = poll_candidates(
                &thread_ids,
                sampler_tid,
                &mut prev_ticks,
                &mut max_delta,
                &mut candidates_total,
            );
            let capture_start = Instant::now();
            for (_, handle, _) in candidates.into_iter().take(4) {
                let addrs = capture_thread(process, handle);
                unsafe { CloseHandle(handle) };
                if !addrs.is_empty() {
                    captured += 1;
                    out.push((current_phase(), addrs));
                }
            }
            capture_ms += capture_start.elapsed().as_millis() as u64;
            next += period;
            let now = Instant::now();
            if next > now {
                std::thread::sleep(next - now);
            } else {
                next = now + period;
            }
        }
        // 窗口结束时补采一次真实 CPU 增量：Windows 线程 CPU 时间粒度约 15.6ms，
        // 窗口末尾尚未跨过计时粒度的增量若不结算会丢失，导致短时低负载误报零样本。
        if out.len() < max_samples {
            let final_candidates = poll_candidates(
                &thread_ids,
                sampler_tid,
                &mut prev_ticks,
                &mut max_delta,
                &mut candidates_total,
            );
            for (_, handle, _) in final_candidates.into_iter().take(4) {
                let addrs = capture_thread(process, handle);
                unsafe { CloseHandle(handle) };
                if !addrs.is_empty() {
                    captured += 1;
                    out.push((current_phase(), addrs));
                }
            }
        }
        if debug {
            log::debug!(
                "perf-debug: ticks={ticks} threads_seen={} max_delta={max_delta} candidates={candidates_total} captured={captured} samples={} sampler_tid={sampler_tid} capture_ms={capture_ms}",
                prev_ticks.len(),
                out.len()
            );
        }
        out
    }

    pub(super) fn symbolize(raw: Vec<(String, Vec<u64>)>) -> Vec<(String, Vec<String>)> {
        let process = unsafe { GetCurrentProcess() };
        let mut cache: HashMap<u64, String> = HashMap::new();
        let resolved = raw
            .into_iter()
            .map(|(phase, addrs)| {
                let frames = addrs
                    .into_iter()
                    .map(|addr| symbolize_addr(process, addr, &mut cache))
                    .collect();
                (phase, frames)
            })
            .collect();
        unsafe { SymCleanup(process) };
        resolved
    }
}

#[cfg(unix)]
mod unix {
    use super::*;
    use std::ffi::{CStr, c_char, c_int, c_void};

    const MAX_SAMPLES: usize = 4096;
    const MAX_DEPTH: usize = 48;

    #[cfg(target_os = "linux")]
    const SIGPROF: c_int = 27;
    #[cfg(target_os = "macos")]
    const SIGPROF: c_int = 25;
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    const SIGPROF: c_int = 27;

    const ITIMER_PROF: c_int = 2;
    const SA_SIGINFO: c_int = 0x0000_0004;
    const SA_RESTART: c_int = 0x1000_0000;

    #[repr(C)]
    struct TimeVal {
        tv_sec: i64,
        tv_usec: i64,
    }

    #[cfg(target_os = "linux")]
    #[repr(C)]
    struct SigAction {
        sa_handler: usize,
        sa_mask: [u8; 128],
        sa_flags: c_int,
        sa_restorer: usize,
    }

    #[cfg(not(target_os = "linux"))]
    #[repr(C)]
    struct SigAction {
        sa_handler: usize,
        sa_mask: u32,
        sa_flags: c_int,
    }

    /// 无锁采样地址表：信号处理函数只通过裸指针写入独立槽位，避免 Rust 2024 `static_mut_refs`
    /// 与信号处理器中持锁死锁；`CLAIMED` + `SAMPLE_DEPTHS` 提供槽位独占与释放/获取同步。
    struct SampleTable(std::cell::UnsafeCell<[[usize; MAX_DEPTH]; MAX_SAMPLES]>);

    unsafe impl Sync for SampleTable {}

    static SAMPLE_ADDRS: SampleTable =
        SampleTable(std::cell::UnsafeCell::new([[0; MAX_DEPTH]; MAX_SAMPLES]));
    static SAMPLE_DEPTHS: [std::sync::atomic::AtomicU8; MAX_SAMPLES] =
        [const { std::sync::atomic::AtomicU8::new(0) }; MAX_SAMPLES];
    static SAMPLE_PHASE_IDS: [std::sync::atomic::AtomicU32; MAX_SAMPLES] =
        [const { std::sync::atomic::AtomicU32::new(0) }; MAX_SAMPLES];
    static CLAIMED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    static SAMPLER_TID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static PHASE_NAMES: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

    unsafe extern "C" {
        fn pthread_self() -> u64;
        fn backtrace(buf: *mut *mut c_void, size: c_int) -> c_int;
        fn backtrace_symbols(buf: *const *mut c_void, size: c_int) -> *mut *mut c_char;
        fn free(ptr: *mut c_void);
        fn sigaction(signum: c_int, act: *const SigAction, oldact: *mut SigAction) -> c_int;
        fn setitimer(which: c_int, new_value: *const TimeVal, old_value: *mut TimeVal) -> c_int;
    }

    extern "C" fn prof_handler(_sig: c_int) {
        if unsafe { pthread_self() } == SAMPLER_TID.load(Ordering::Relaxed) {
            return;
        }
        let idx = CLAIMED.fetch_add(1, Ordering::Relaxed);
        if idx >= MAX_SAMPLES {
            return;
        }
        let mut buf = [std::ptr::null_mut::<c_void>(); MAX_DEPTH];
        let depth = unsafe { backtrace(buf.as_mut_ptr(), MAX_DEPTH as c_int) };
        if depth <= 0 {
            return;
        }
        let depth = (depth as usize).min(MAX_DEPTH);
        unsafe {
            let base = (*SAMPLE_ADDRS.0.get()).as_mut_ptr().cast::<usize>();
            for i in 0..depth {
                base.add(idx * MAX_DEPTH + i).write(buf[i] as usize);
            }
        }
        SAMPLE_DEPTHS[idx].store(depth as u8, Ordering::Release);
        let phase = current_phase();
        let phase_id = if let Ok(mut names) = PHASE_NAMES.lock() {
            if let Some(pos) = names.iter().position(|n| n == &phase) {
                pos as u32
            } else {
                let id = names.len() as u32;
                names.push(phase);
                id
            }
        } else {
            0
        };
        SAMPLE_PHASE_IDS[idx].store(phase_id, Ordering::Release);
    }

    fn symbolize_addr(addr: usize, cached: &mut std::collections::HashMap<usize, String>) -> String {
        if let Some(name) = cached.get(&addr) {
            return name.clone();
        }
        let ptrs = [addr as *mut c_void];
        let symbols = unsafe { backtrace_symbols(ptrs.as_ptr(), 1) };
        let name = if symbols.is_null() {
            format!("0x{addr:x}")
        } else {
            let text = unsafe { CStr::from_ptr(*symbols) }
                .to_string_lossy()
                .into_owned();
            unsafe { free(symbols.cast()) };
            // 典型格式：`binary(func+0x12) [0x...]` 或 `binary [0x...]`
            let parsed = text
                .split_once('(')
                .and_then(|(_, rest)| rest.split_once('+'))
                .map(|(func, _)| func.to_string())
                .unwrap_or_else(|| text.trim().to_string());
            if parsed.is_empty() {
                format!("0x{addr:x}")
            } else {
                parsed
            }
        };
        cached.insert(addr, name.clone());
        name
    }

    pub(super) fn current_thread_id() -> u64 {
        unsafe { pthread_self() }
    }

    pub(super) fn prepare() {}

    pub(super) fn sample_loop(
        stop: Arc<AtomicBool>,
        hz: u32,
        max_samples: usize,
        sampler_tid: u64,
    ) -> Vec<(String, Vec<u64>)> {
        CLAIMED.store(0, Ordering::SeqCst);
        SAMPLER_TID.store(sampler_tid, Ordering::SeqCst);
        if let Ok(mut names) = PHASE_NAMES.lock() {
            names.clear();
            names.push(String::new());
        }
        let mut action = SigAction {
            sa_handler: prof_handler as *const () as usize,
            #[cfg(target_os = "linux")]
            sa_mask: [0; 128],
            #[cfg(not(target_os = "linux"))]
            sa_mask: 0,
            sa_flags: SA_SIGINFO | SA_RESTART,
            #[cfg(target_os = "linux")]
            sa_restorer: 0,
        };
        if unsafe { sigaction(SIGPROF, &action, std::ptr::null_mut()) } != 0 {
            return Vec::new();
        }
        let interval = Duration::from_secs_f64(1.0 / hz.max(1) as f64);
        let timer = TimeVal {
            tv_sec: interval.as_secs() as i64,
            tv_usec: interval.subsec_micros() as i64,
        };
        if unsafe { setitimer(ITIMER_PROF, &timer, std::ptr::null_mut()) } != 0 {
            action.sa_handler = 0; // SIG_DFL
            unsafe { sigaction(SIGPROF, &action, std::ptr::null_mut()) };
            return Vec::new();
        }
        while !stop.load(Ordering::Relaxed) && CLAIMED.load(Ordering::Relaxed) < max_samples {
            std::thread::sleep(Duration::from_millis(1));
        }
        let zero = TimeVal {
            tv_sec: 0,
            tv_usec: 0,
        };
        unsafe { setitimer(ITIMER_PROF, &zero, std::ptr::null_mut()) };
        action.sa_handler = 0;
        unsafe { sigaction(SIGPROF, &action, std::ptr::null_mut()) };

        let count = CLAIMED
            .load(Ordering::Acquire)
            .min(max_samples)
            .min(MAX_SAMPLES);
        let phase_names = PHASE_NAMES.lock().map(|g| g.clone()).unwrap_or_default();
        let mut out = Vec::with_capacity(count);
        for idx in 0..count {
            let depth = SAMPLE_DEPTHS[idx].load(Ordering::Acquire) as usize;
            let phase_id = SAMPLE_PHASE_IDS[idx].load(Ordering::Acquire) as usize;
            let phase = phase_names.get(phase_id).cloned().unwrap_or_default();
            let mut addrs = Vec::with_capacity(depth);
            unsafe {
                let base = (*SAMPLE_ADDRS.0.get()).as_ptr().cast::<usize>();
                for i in 0..depth.min(MAX_DEPTH) {
                    addrs.push(*base.add(idx * MAX_DEPTH + i) as u64);
                }
            }
            if !addrs.is_empty() {
                out.push((phase, addrs));
            }
        }
        out
    }

    pub(super) fn symbolize(raw: Vec<(String, Vec<u64>)>) -> Vec<(String, Vec<String>)> {
        let mut cache = std::collections::HashMap::new();
        raw.into_iter()
            .map(|(phase, addrs)| {
                let frames = addrs
                    .into_iter()
                    .map(|addr| symbolize_addr(addr as usize, &mut cache))
                    .collect();
                (phase, frames)
            })
            .collect()
    }
}
