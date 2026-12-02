use std::collections::HashMap;
use std::mem::{size_of, zeroed};
use std::sync::{Mutex, OnceLock};

type Handle = *mut core::ffi::c_void;
const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;
const PROCESS_QUERY_INFORMATION: u32 = 0x0400;
const PROCESS_VM_READ: u32 = 0x0010;
const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
const PROCESS_TERMINATE: u32 = 0x0001;
const INVALID_HANDLE_VALUE: Handle = -1isize as Handle;

#[repr(C)]
struct FileTime {
    low: u32,
    high: u32,
}
#[repr(C)]
struct ProcessEntry32W {
    size: u32,
    usage: u32,
    process_id: u32,
    default_heap_id: usize,
    module_id: u32,
    threads: u32,
    parent_process_id: u32,
    base_priority: i32,
    flags: u32,
    exe_file: [u16; 260],
}
#[repr(C)]
struct ProcessMemoryCountersEx {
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
    private_usage: usize,
}

#[derive(Clone, Default)]
pub struct Row {
    pub pid: u32,
    pub name: String,
    pub path: String,
    pub memory_mb: f64,
    pub cpu_percent: f64,
}
#[derive(Default)]
struct Cache {
    rows: Vec<Row>,
    cpu_previous: HashMap<u32, u64>,
    total_previous: u64,
}
static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateToolhelp32Snapshot(flags: u32, process_id: u32) -> Handle;
    fn Process32FirstW(snapshot: Handle, entry: *mut ProcessEntry32W) -> i32;
    fn Process32NextW(snapshot: Handle, entry: *mut ProcessEntry32W) -> i32;
    fn OpenProcess(access: u32, inherit: i32, process_id: u32) -> Handle;
    fn CloseHandle(handle: Handle) -> i32;
    fn QueryFullProcessImageNameW(
        process: Handle,
        flags: u32,
        name: *mut u16,
        size: *mut u32,
    ) -> i32;
    fn TerminateProcess(process: Handle, exit_code: u32) -> i32;
    fn GetCurrentProcessId() -> u32;
    fn GetProcessTimes(
        process: Handle,
        creation: *mut FileTime,
        exit: *mut FileTime,
        kernel: *mut FileTime,
        user: *mut FileTime,
    ) -> i32;
    fn GetSystemTimes(idle: *mut FileTime, kernel: *mut FileTime, user: *mut FileTime) -> i32;
}
#[link(name = "psapi")]
unsafe extern "system" {
    fn GetProcessMemoryInfo(
        process: Handle,
        counters: *mut ProcessMemoryCountersEx,
        size: u32,
    ) -> i32;
}

fn ft(value: &FileTime) -> u64 {
    ((value.high as u64) << 32) | value.low as u64
}
fn process_name(value: &[u16]) -> String {
    let end = value.iter().position(|c| *c == 0).unwrap_or(value.len());
    String::from_utf16_lossy(&value[..end])
}

pub fn snapshot() -> Vec<Row> {
    CACHE
        .get_or_init(|| Mutex::new(Cache::default()))
        .lock()
        .map(|c| c.rows.clone())
        .unwrap_or_default()
}

pub fn refresh() {
    let mut idle = unsafe { zeroed::<FileTime>() };
    let mut system_kernel = unsafe { zeroed::<FileTime>() };
    let mut system_user = unsafe { zeroed::<FileTime>() };
    if unsafe { GetSystemTimes(&mut idle, &mut system_kernel, &mut system_user) } == 0 {
        return;
    }
    let total = ft(&system_kernel)
        .saturating_add(ft(&system_user))
        .saturating_sub(ft(&idle));
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return;
    }
    let mut entry: ProcessEntry32W = unsafe { zeroed() };
    entry.size = size_of::<ProcessEntry32W>() as u32;
    let mut raw: Vec<(u32, String, String, f64, u64)> = Vec::new();
    let mut more = unsafe { Process32FirstW(snapshot, &mut entry) } != 0;
    while more {
        let process = unsafe {
            OpenProcess(
                PROCESS_QUERY_INFORMATION | PROCESS_VM_READ,
                0,
                entry.process_id,
            )
        };
        if !process.is_null() {
            let mut memory: ProcessMemoryCountersEx = unsafe { zeroed() };
            memory.cb = size_of::<ProcessMemoryCountersEx>() as u32;
            let mut created = unsafe { zeroed::<FileTime>() };
            let mut exited = unsafe { zeroed::<FileTime>() };
            let mut kernel = unsafe { zeroed::<FileTime>() };
            let mut user = unsafe { zeroed::<FileTime>() };
            let has_mem = unsafe { GetProcessMemoryInfo(process, &mut memory, memory.cb) } != 0;
            let has_cpu = unsafe {
                GetProcessTimes(process, &mut created, &mut exited, &mut kernel, &mut user)
            } != 0;
            if has_mem {
                let mut path_buf = [0u16; 32768];
                let mut path_len = path_buf.len() as u32;
                let path = if unsafe {
                    QueryFullProcessImageNameW(process, 0, path_buf.as_mut_ptr(), &mut path_len)
                } != 0
                {
                    String::from_utf16_lossy(&path_buf[..path_len as usize])
                } else {
                    String::new()
                };
                raw.push((
                    entry.process_id,
                    process_name(&entry.exe_file),
                    path,
                    memory.working_set_size as f64 / 1_048_576.0,
                    if has_cpu {
                        ft(&kernel).saturating_add(ft(&user))
                    } else {
                        0
                    },
                ));
            }
            unsafe {
                CloseHandle(process);
            }
        }
        more = unsafe { Process32NextW(snapshot, &mut entry) } != 0;
    }
    unsafe {
        CloseHandle(snapshot);
    }

    if let Ok(mut cache) = CACHE.get_or_init(|| Mutex::new(Cache::default())).lock() {
        let total_delta = total.saturating_sub(cache.total_previous) as f64;
        let mut rows = Vec::with_capacity(raw.len());
        let mut next_cpu = HashMap::with_capacity(raw.len());
        for (pid, name, path, memory_mb, cpu_ticks) in raw {
            let delta = cpu_ticks
                .saturating_sub(*cache.cpu_previous.get(&pid).unwrap_or(&cpu_ticks))
                as f64;
            let cpu = if total_delta > 0.0 {
                (delta * 100.0 / total_delta).clamp(0.0, 100.0)
            } else {
                0.0
            };
            next_cpu.insert(pid, cpu_ticks);
            rows.push(Row {
                pid,
                name,
                path,
                memory_mb,
                cpu_percent: cpu,
            });
        }
        rows.sort_by(|a, b| b.memory_mb.total_cmp(&a.memory_mb));
        cache.rows = rows;
        cache.cpu_previous = next_cpu;
        cache.total_previous = total;
    }
}

pub fn terminate(pid: u32, name: &str) -> Result<(), String> {
    let protected = [
        "system",
        "registry",
        "smss.exe",
        "csrss.exe",
        "wininit.exe",
        "winlogon.exe",
        "services.exe",
        "lsass.exe",
        "svchost.exe",
        "dwm.exe",
        "explorer.exe",
    ];
    if pid == 0
        || pid == 4
        || pid == unsafe { GetCurrentProcessId() }
        || protected.iter().any(|n| n.eq_ignore_ascii_case(name))
    {
        return Err("Этот системный процесс защищён".into());
    }
    let process = unsafe {
        OpenProcess(
            PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION,
            0,
            pid,
        )
    };
    if process.is_null() {
        return Err("Нет доступа к процессу (возможно, нужны права администратора)".into());
    }
    let ok = unsafe { TerminateProcess(process, 1) } != 0;
    unsafe {
        CloseHandle(process);
    }
    if ok {
        Ok(())
    } else {
        Err("Windows не разрешила завершить процесс".into())
    }
}

pub fn top_cpu() -> Vec<Row> {
    let mut rows = snapshot();
    rows.sort_by(|a, b| b.cpu_percent.total_cmp(&a.cpu_percent));
    rows.truncate(5);
    rows
}

pub fn top_memory() -> Vec<Row> {
    let mut rows = snapshot();
    rows.truncate(5);
    rows
}
