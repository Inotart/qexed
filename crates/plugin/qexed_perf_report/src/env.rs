//! 真实硬件与运行时环境采集（不使用伪造值；不可用的字段保持 None 并说明来源）。
//!
//! - Windows：`GlobalMemoryStatusEx` / `GetProcessMemoryInfo` / `GetProcessAffinityMask` /
//!   `RegOpenKeyExW(HKLM\\HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0)` / `RtlGetVersion`。
//! - Linux：`/proc/meminfo`、`/proc/self/status`、`/proc/cpuinfo`、`/etc/os-release`。
//! - macOS：`sysctlbyname`、`task_info(MACH_TASK_BASIC_INFO)`、`getrusage(RUSAGE_SELF)`。

use serde::Serialize;
use std::process::Command;

const GIB: f64 = 1024.0 * 1024.0 * 1024.0;

#[derive(Debug, Clone, Serialize)]
pub struct Environment {
    /// `std::thread::available_parallelism()` 报告的逻辑核心数。
    pub logical_cores: usize,
    /// 进程亲和掩码覆盖的逻辑核心数（Windows / Linux 可采集；其余为 None）。
    pub affinity_logical_cores: Option<usize>,
    pub cpu_model: Option<String>,
    pub cpu_arch: String,
    pub os: String,
    pub os_version: Option<String>,
    pub total_memory_gb: Option<f64>,
    /// 进程当前常驻物理内存（GB）。Windows 口径为 WorkingSetSize，Linux 为 VmRSS。
    pub process_rss_gb: Option<f64>,
    /// 进程峰值常驻物理内存（GB）。Windows 口径为 PeakWorkingSetSize，Linux 为 VmHWM。
    pub process_peak_rss_gb: Option<f64>,
    /// 内存数据来源说明（含口径限制）。
    pub memory_source: String,
    pub rust_version: Option<String>,
    pub rustc_host: Option<String>,
    pub rustc_verbose: Option<String>,
    /// debug / release。
    pub profile: &'static str,
    /// 报告生成时间（ISO8601，UTC）。
    pub generated_at: String,
    pub cwd: Option<String>,
}

/// 采集当前进程的真实硬件与运行时信息。
pub fn collect() -> Environment {
    let platform = platform::collect();
    let (rust_version, rustc_host, rustc_verbose) = rustc_info();
    Environment {
        logical_cores: std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1),
        affinity_logical_cores: platform.affinity_logical_cores,
        cpu_model: platform.cpu_model,
        cpu_arch: std::env::consts::ARCH.to_string(),
        os: std::env::consts::OS.to_string(),
        os_version: platform.os_version,
        total_memory_gb: platform.total_memory_bytes.map(|b| b as f64 / GIB),
        process_rss_gb: platform.rss_bytes.map(|b| b as f64 / GIB),
        process_peak_rss_gb: platform.peak_rss_bytes.map(|b| b as f64 / GIB),
        memory_source: platform.memory_source,
        rust_version,
        rustc_host,
        rustc_verbose,
        profile: if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        },
        generated_at: chrono::Utc::now().to_rfc3339(),
        cwd: std::env::current_dir()
            .ok()
            .map(|p| p.to_string_lossy().into_owned()),
    }
}

fn rustc_info() -> (Option<String>, Option<String>, Option<String>) {
    let output = Command::new("rustc")
        .args(["--version", "--verbose"])
        .output();
    let Ok(output) = output else {
        return (None, None, None);
    };
    if !output.status.success() {
        return (None, None, None);
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let mut version = None;
    let mut host = None;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("rustc ") {
            version = Some(rest.trim().to_string());
        } else if let Some(rest) = line.strip_prefix("host: ") {
            host = Some(rest.trim().to_string());
        }
    }
    (version, host, Some(text.trim().to_string()))
}

struct PlatformInfo {
    affinity_logical_cores: Option<usize>,
    cpu_model: Option<String>,
    os_version: Option<String>,
    total_memory_bytes: Option<u64>,
    rss_bytes: Option<u64>,
    peak_rss_bytes: Option<u64>,
    memory_source: String,
}

#[cfg(windows)]
mod platform {
    use super::*;
    use std::ffi::c_void;

    #[repr(C)]
    struct MemoryStatusEx {
        dw_length: u32,
        dw_memory_load: u32,
        ull_total_phys: u64,
        ull_avail_phys: u64,
        ull_total_page_file: u64,
        ull_avail_page_file: u64,
        ull_total_virtual: u64,
        ull_avail_virtual: u64,
        ull_avail_extended_virtual: u64,
    }

    #[repr(C)]
    struct ProcessMemoryCounters {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
    }

    #[repr(C)]
    struct OsVersionInfoW {
        dw_os_version_info_size: u32,
        dw_major_version: u32,
        dw_minor_version: u32,
        dw_build_number: u32,
        dw_platform_id: u32,
        sz_csd_version: [u16; 128],
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GlobalMemoryStatusEx(lp_buffer: *mut MemoryStatusEx) -> i32;
        fn GetProcessAffinityMask(
            h_process: *mut c_void,
            lp_process_affinity_mask: *mut usize,
            lp_system_affinity_mask: *mut usize,
        ) -> i32;
        fn RtlGetVersion(lp_version_information: *mut OsVersionInfoW) -> i32;
    }

    #[link(name = "psapi")]
    unsafe extern "system" {
        fn GetProcessMemoryInfo(
            process: *mut c_void,
            psmem_counters: *mut ProcessMemoryCounters,
            cb: u32,
        ) -> i32;
    }

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegOpenKeyExW(
            h_key: *mut c_void,
            lp_sub_key: *const u16,
            ul_options: u32,
            sam_desired: u32,
            phk_result: *mut *mut c_void,
        ) -> i32;
        fn RegQueryValueExW(
            h_key: *mut c_void,
            lp_value_name: *const u16,
            lp_reserved: *mut u32,
            lp_type: *mut u32,
            lp_data: *mut u8,
            lpcb_data: *mut u32,
        ) -> i32;
        fn RegCloseKey(h_key: *mut c_void) -> i32;
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn cpu_model() -> Option<String> {
        // HKLM\HARDWARE\DESCRIPTION\System\CentralProcessor\0 -> ProcessorNameString (REG_SZ)
        let hklm = 0x8000_0002_usize as *mut c_void;
        let sub_key = wide("HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0");
        let value_name = wide("ProcessorNameString");
        let mut key: *mut c_void = std::ptr::null_mut();
        // KEY_READ = STANDARD_RIGHTS_READ(0x20000) | KEY_QUERY_VALUE(1) | KEY_ENUMERATE_SUB_KEYS(2) | KEY_NOTIFY(8)
        let rc = unsafe { RegOpenKeyExW(hklm, sub_key.as_ptr(), 0, 0x0002_0019, &mut key) };
        if rc != 0 || key.is_null() {
            return None;
        }
        let mut buf = [0_u8; 512];
        let mut len = buf.len() as u32;
        let mut value_type = 0_u32;
        let rc = unsafe {
            RegQueryValueExW(
                key,
                value_name.as_ptr(),
                std::ptr::null_mut(),
                &mut value_type,
                buf.as_mut_ptr(),
                &mut len,
            )
        };
        unsafe { RegCloseKey(key) };
        if rc != 0 || value_type != 1 || len as usize > buf.len() {
            return None;
        }
        let units = (len as usize / 2).min(256);
        let words: Vec<u16> = buf[..units * 2]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| u16::from_le_bytes(*b))
            .take_while(|&u| u != 0)
            .collect();
        let model = String::from_utf16_lossy(&words).trim().to_string();
        (!model.is_empty()).then_some(model)
    }

    fn os_version() -> Option<String> {
        let mut info = OsVersionInfoW {
            dw_os_version_info_size: std::mem::size_of::<OsVersionInfoW>() as u32,
            dw_major_version: 0,
            dw_minor_version: 0,
            dw_build_number: 0,
            dw_platform_id: 0,
            sz_csd_version: [0; 128],
        };
        // RtlGetVersion 不受应用清单 GetVersionEx 兼容性谎报影响。
        let rc = unsafe { RtlGetVersion(&mut info) };
        (rc == 0).then_some(format!(
            "Windows {}.{}.{}",
            info.dw_major_version, info.dw_minor_version, info.dw_build_number
        ))
    }

    pub(super) fn collect() -> PlatformInfo {
        let mut mem = MemoryStatusEx {
            dw_length: std::mem::size_of::<MemoryStatusEx>() as u32,
            dw_memory_load: 0,
            ull_total_phys: 0,
            ull_avail_phys: 0,
            ull_total_page_file: 0,
            ull_avail_page_file: 0,
            ull_total_virtual: 0,
            ull_avail_virtual: 0,
            ull_avail_extended_virtual: 0,
        };
        let total_memory_bytes = (unsafe { GlobalMemoryStatusEx(&mut mem) } != 0)
            .then_some(mem.ull_total_phys)
            .filter(|&v| v > 0);

        let mut counters = ProcessMemoryCounters {
            cb: std::mem::size_of::<ProcessMemoryCounters>() as u32,
            page_fault_count: 0,
            peak_working_set_size: 0,
            working_set_size: 0,
            quota_peak_paged_pool_usage: 0,
            quota_paged_pool_usage: 0,
            quota_peak_non_paged_pool_usage: 0,
            quota_non_paged_pool_usage: 0,
            pagefile_usage: 0,
            peak_pagefile_usage: 0,
        };
        // GetCurrentProcess() 返回伪句柄 -1。
        let current_process = (-1_isize) as *mut c_void;
        let ok = unsafe { GetProcessMemoryInfo(current_process, &mut counters, counters.cb) } != 0;
        let (rss_bytes, peak_rss_bytes) = if ok {
            (
                Some(counters.working_set_size as u64),
                Some(counters.peak_working_set_size as u64),
            )
        } else {
            (None, None)
        };

        let mut process_mask = 0_usize;
        let mut system_mask = 0_usize;
        let affinity_logical_cores = (unsafe {
            GetProcessAffinityMask(current_process, &mut process_mask, &mut system_mask)
        } != 0
            && process_mask != 0)
            .then(|| process_mask.count_ones() as usize)
            .filter(|&n| n >= std::thread::available_parallelism().map_or(1, |p| p.get()));

        PlatformInfo {
            affinity_logical_cores,
            cpu_model: cpu_model(),
            os_version: os_version(),
            total_memory_bytes,
            rss_bytes,
            peak_rss_bytes,
            memory_source: if ok {
                "Win32 GlobalMemoryStatusEx(ullTotalPhys) + GetProcessMemoryInfo(WorkingSetSize/PeakWorkingSetSize); RSS 为工作集口径，含可共享页".to_string()
            } else {
                "Win32 GlobalMemoryStatusEx(ullTotalPhys); GetProcessMemoryInfo 失败，进程 RSS/峰值不可用".to_string()
            },
        }
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use super::*;

    fn read_small(path: &str) -> Option<String> {
        std::fs::read_to_string(path).ok()
    }

    fn proc_kb(text: &str, key: &str) -> Option<u64> {
        text.lines()
            .find_map(|line| line.strip_prefix(key))
            .and_then(|rest| rest.split_whitespace().next())
            .and_then(|v| v.parse::<u64>().ok())
            .map(|kb| kb * 1024)
    }

    fn cpu_model(cpuinfo: &str) -> Option<String> {
        for key in ["model name", "Hardware", "Processor"] {
            if let Some(value) = cpuinfo.lines().find_map(|line| {
                line.strip_prefix(key)
                    .and_then(|rest| rest.strip_prefix(':'))
                    .map(str::trim)
            }) && !value.is_empty()
            {
                return Some(value.to_string());
            }
        }
        None
    }

    pub(super) fn collect() -> PlatformInfo {
        let meminfo = read_small("/proc/meminfo").unwrap_or_default();
        let status = read_small("/proc/self/status").unwrap_or_default();
        let cpuinfo = read_small("/proc/cpuinfo").unwrap_or_default();

        let total_memory_bytes = proc_kb(&meminfo, "MemTotal:");
        let rss_bytes = proc_kb(&status, "VmRSS:");
        let peak_rss_bytes = proc_kb(&status, "VmHWM:");

        let affinity_logical_cores = status
            .lines()
            .find_map(|line| line.strip_prefix("Cpus_allowed_list:"))
            .and_then(|list| parse_cpu_list(list.trim()));

        let os_version = read_small("/etc/os-release").and_then(|text| {
            text.lines()
                .find_map(|line| line.strip_prefix("PRETTY_NAME="))
                .map(|v| v.trim().trim_matches('"').to_string())
        });

        PlatformInfo {
            affinity_logical_cores,
            cpu_model: cpu_model(&cpuinfo),
            os_version,
            total_memory_bytes,
            rss_bytes,
            peak_rss_bytes,
            memory_source: "Linux /proc/meminfo(MemTotal) + /proc/self/status(VmRSS/VmHWM/Cpus_allowed_list); RSS 为常驻物理内存".to_string(),
        }
    }

    fn parse_cpu_list(spec: &str) -> Option<usize> {
        let mut count = 0_usize;
        for part in spec.split(',') {
            if let Some((a, b)) = part.split_once('-') {
                let start: usize = a.parse().ok()?;
                let end: usize = b.parse().ok()?;
                count += end.saturating_sub(start) + 1;
            } else if !part.trim().is_empty() {
                part.trim().parse::<usize>().ok()?;
                count += 1;
            }
        }
        (count > 0).then_some(count)
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use super::*;
    use std::ffi::{CStr, c_char, c_int, c_void};

    #[repr(C)]
    struct TaskBasicInfo {
        virtual_size: u64,
        resident_size: u64,
        resident_size_max: u64,
        user_time: u64,
        system_time: u64,
        policy: c_int,
        suspend_count: c_int,
    }

    #[repr(C)]
    struct Rusage {
        ru_utime: TimeVal,
        ru_stime: TimeVal,
        ru_maxrss: c_int,
        _rest: [u8; 128],
    }

    #[repr(C)]
    struct TimeVal {
        tv_sec: i64,
        tv_usec: i32,
    }

    #[link(name = "System")]
    unsafe extern "C" {
        fn sysctlbyname(
            name: *const c_char,
            oldp: *mut c_void,
            oldlenp: *mut usize,
            newp: *const c_void,
            newlen: usize,
        ) -> c_int;
        fn mach_task_self() -> u32;
        fn task_info(
            target_task: u32,
            flavor: u32,
            task_info_out: *mut c_void,
            task_info_out_cnt: *mut u32,
        ) -> c_int;
        fn getrusage(who: c_int, r_usage: *mut Rusage) -> c_int;
    }

    fn sysctl_u64(name: &str) -> Option<u64> {
        let mut out = 0_u64;
        let mut len = std::mem::size_of::<u64>();
        let rc = unsafe {
            sysctlbyname(
                name.as_ptr().cast(),
                (&mut out as *mut u64).cast(),
                &mut len,
                std::ptr::null(),
                0,
            )
        };
        (rc == 0 && len == std::mem::size_of::<u64>()).then_some(out)
    }

    fn sysctl_string(name: &str) -> Option<String> {
        let mut len = 0_usize;
        let rc = unsafe {
            sysctlbyname(
                name.as_ptr().cast(),
                std::ptr::null_mut(),
                &mut len,
                std::ptr::null(),
                0,
            )
        };
        if rc != 0 || len == 0 || len > 4096 {
            return None;
        }
        let mut buf = vec![0_u8; len];
        let rc = unsafe {
            sysctlbyname(
                name.as_ptr().cast(),
                buf.as_mut_ptr().cast(),
                &mut len,
                std::ptr::null(),
                0,
            )
        };
        if rc != 0 {
            return None;
        }
        buf.truncate(len);
        CStr::from_bytes_until_nul(&buf)
            .ok()
            .map(|s| s.to_string_lossy().trim().to_string())
    }

    pub(super) fn collect() -> PlatformInfo {
        let rss_bytes = {
            let mut info = TaskBasicInfo {
                virtual_size: 0,
                resident_size: 0,
                resident_size_max: 0,
                user_time: 0,
                system_time: 0,
                policy: 0,
                suspend_count: 0,
            };
            let mut count = std::mem::size_of::<TaskBasicInfo>() as u32;
            // MACH_TASK_BASIC_INFO = 5
            let rc = unsafe {
                task_info(
                    mach_task_self(),
                    5,
                    (&mut info as *mut TaskBasicInfo).cast(),
                    &mut count,
                )
            };
            (rc == 0).then_some(info.resident_size)
        };
        let peak_rss_bytes = {
            let mut usage = Rusage {
                ru_utime: TimeVal {
                    tv_sec: 0,
                    tv_usec: 0,
                },
                ru_stime: TimeVal {
                    tv_sec: 0,
                    tv_usec: 0,
                },
                ru_maxrss: 0,
                _rest: [0; 128],
            };
            // RUSAGE_SELF = 0；macOS 上 ru_maxrss 单位为字节。
            let rc = unsafe { getrusage(0, &mut usage) };
            (rc == 0 && usage.ru_maxrss > 0).then(|| usage.ru_maxrss as u64)
        };
        PlatformInfo {
            affinity_logical_cores: None,
            cpu_model: sysctl_string("machdep.cpu.brand_string"),
            os_version: sysctl_string("kern.osproductversion").map(|v| format!("macOS {v}")),
            total_memory_bytes: sysctl_u64("hw.memsize"),
            rss_bytes,
            peak_rss_bytes,
            memory_source: "BSD sysctlbyname(hw.memsize) + mach task_info(TaskBasicInfo.resident_size) + getrusage(RUSAGE_SELF.ru_maxrss)".to_string(),
        }
    }
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
mod platform {
    use super::*;

    pub(super) fn collect() -> PlatformInfo {
        PlatformInfo {
            affinity_logical_cores: None,
            cpu_model: None,
            os_version: None,
            total_memory_bytes: None,
            rss_bytes: None,
            peak_rss_bytes: None,
            memory_source: "当前平台未提供内存/亲和核采集实现，相关字段为 null".to_string(),
        }
    }
}
