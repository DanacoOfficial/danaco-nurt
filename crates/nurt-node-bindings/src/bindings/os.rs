// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/os.rs
// Responsibility:   The internalBinding('os') binding: system information for the os module.
// Dependencies:     nurt_js, libc, windows-sys, crate::environment, crate::uv
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `os` binding.
//!
//! The functions answer `lib/os.js` in the shapes of Node:
//!
//! | Function | Result |
//! |---|---|
//! | `getOSInformation()` | `[type, version, release, machine]` (`uname` on Unix; `Windows_NT`, the product name, `major.minor.build` and the architecture on Windows) |
//! | `getHostname(ctx)` | the host name |
//! | `getHomeDirectory(ctx)` | `HOME` (`USERPROFILE` on Windows), else the home of the user database |
//! | `getUptime(ctx)` | seconds since the boot |
//! | `getLoadAvg(array)` | fills a `Float64Array` of three load averages (zeros on Windows) |
//! | `getFreeMem()`, `getTotalMem()` | bytes |
//! | `getCPUs()` | a flat array of model, speed and the times user, nice, sys, idle, irq per processor |
//! | `getInterfaceAddresses(ctx)` | a flat array of name, address, netmask, family, mac, internal, scope id per address (Unix; empty on Windows) |
//! | `getUserInfo(options, ctx)` | `{ uid, gid, username, homedir, shell }` |
//! | `getPriority(pid, ctx)`, `setPriority(pid, priority, ctx)` | the scheduling priority |
//! | `getAvailableParallelism()` | the count of usable processors |
//! | `isBigEndian` | `false` on little-endian machines |
//!
//! A failure fills `ctx` with `errno`, `code`, `message` and `syscall` and
//! returns `undefined` (or a non-zero number for `setPriority`), which
//! `lib/os.js` turns into `ERR_SYSTEM_ERROR`.

#![allow(
    unsafe_code,
    reason = "the module calls the system information functions of the operating system"
)]

use nurt_js::{CallInfo, JsResult, PropertyKey, Scope, ScopeExt, Value, ValueKind};

use crate::environment::Environment;
use crate::uv;

/// Registers the binding.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    scope.set_bool(exports, "isBigEndian", cfg!(target_endian = "big"))?;
    scope.set_method(exports, "getOSInformation", 0, get_os_information)?;
    scope.set_method(exports, "getHostname", 1, get_hostname)?;
    scope.set_method(exports, "getHomeDirectory", 1, get_home_directory)?;
    scope.set_method(exports, "getUptime", 1, get_uptime)?;
    scope.set_method(exports, "getLoadAvg", 1, get_load_avg)?;
    scope.set_method(exports, "getFreeMem", 0, |scope, _call| Ok(scope.number(free_memory() as f64)))?;
    scope.set_method(exports, "getTotalMem", 0, |scope, _call| Ok(scope.number(total_memory() as f64)))?;
    scope.set_method(exports, "getCPUs", 0, get_cpus)?;
    scope.set_method(exports, "getInterfaceAddresses", 1, get_interface_addresses)?;
    scope.set_method(exports, "getUserInfo", 2, get_user_info)?;
    scope.set_method(exports, "getPriority", 2, get_priority)?;
    scope.set_method(exports, "setPriority", 3, set_priority)?;
    scope.set_method(exports, "getAvailableParallelism", 0, |scope, _call| {
        let count = std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get);
        Ok(scope.number(count as f64))
    })?;
    Ok(())
}

/// Fills `ctx` of `lib/os.js` with the error `code` of the call `syscall`.
fn fill_context(scope: &mut dyn Scope, context: Value, code: i32, syscall: &str) -> JsResult<()> {
    if !matches!(scope.kind(context), ValueKind::Object) {
        return Ok(());
    }
    scope.set_number(context, "errno", f64::from(code))?;
    scope.set_string(context, "code", &uv::name(code))?;
    scope.set_string(context, "message", &uv::message(code))?;
    scope.set_string(context, "syscall", syscall)
}

/// Fails the call with the error.
fn fail_with(scope: &mut dyn Scope, call: &CallInfo<'_>, index: usize, error: &std::io::Error, syscall: &str) -> JsResult<Value> {
    let context = call.arg(scope, index);
    fill_context(scope, context, uv::from_io_error(error), syscall)?;
    Ok(scope.undefined())
}

/// Returns the information about the operating system.
fn get_os_information(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    let [system, version, release, machine] = os_information();
    let items = [
        scope.string(&system)?,
        scope.string(&version)?,
        scope.string(&release)?,
        scope.string(&machine)?,
    ];
    scope.new_array_from(&items)
}

/// Returns the host name.
fn get_hostname(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    match hostname() {
        Ok(name) => scope.string(&name),
        Err(error) => fail_with(scope, call, 0, &error, "uv_os_gethostname"),
    }
}

/// Returns the home directory.
fn get_home_directory(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    match home_directory() {
        Some(home) => scope.string(&home),
        None => fail_with(
            scope,
            call,
            0,
            &std::io::Error::from(std::io::ErrorKind::NotFound),
            "uv_os_homedir",
        ),
    }
}

/// Returns the uptime.
fn get_uptime(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    match uptime() {
        Some(seconds) => Ok(scope.number(seconds)),
        None => fail_with(
            scope,
            call,
            0,
            &std::io::Error::from(std::io::ErrorKind::Unsupported),
            "uv_uptime",
        ),
    }
}

/// Returns the load averages.
fn get_load_avg(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let target = call.arg(scope, 0);
    let values = load_average();
    scope.with_bytes(target, &mut |bytes: &mut [u8]| {
        for (index, value) in values.iter().enumerate() {
            if let Some(slot) = bytes.get_mut(index * 8..index * 8 + 8) {
                slot.copy_from_slice(&value.to_ne_bytes());
            }
        }
    });
    Ok(scope.undefined())
}

/// Returns the information about the processors.
fn get_cpus(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    let mut items = Vec::new();
    for cpu in cpus() {
        items.push(scope.string(&cpu.model)?);
        items.push(scope.number(cpu.speed));
        for time in cpu.times {
            items.push(scope.number(time));
        }
    }
    scope.new_array_from(&items)
}

/// Returns the addresses of the network interfaces.
fn get_interface_addresses(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    let mut items = Vec::new();
    for entry in interface_addresses() {
        items.push(scope.string(&entry.name)?);
        items.push(scope.string(&entry.address)?);
        items.push(scope.string(&entry.netmask)?);
        items.push(scope.string(entry.family)?);
        items.push(scope.string(&entry.mac)?);
        items.push(scope.boolean(entry.internal));
        items.push(scope.number(entry.scope_id.map_or(-1.0, f64::from)));
    }
    scope.new_array_from(&items)
}

/// Returns the information about the user.
fn get_user_info(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let Some(user) = user_info() else {
        return fail_with(
            scope,
            call,
            1,
            &std::io::Error::from(std::io::ErrorKind::NotFound),
            "uv_os_get_passwd",
        );
    };
    let options = call.arg(scope, 0);
    let as_buffer = if matches!(scope.kind(options), ValueKind::Object) {
        let encoding = scope.get(options, PropertyKey::Name("encoding"))?;
        scope.as_string(encoding).is_some_and(|name| name == "buffer")
    } else {
        false
    };
    let text = |scope: &mut dyn Scope, value: &str| -> JsResult<Value> {
        if as_buffer {
            crate::bindings::fs::codec::make_buffer(scope, value.as_bytes().to_vec())
        } else {
            scope.string(value)
        }
    };
    let result = scope.new_object()?;
    scope.set_number(result, "uid", user.uid)?;
    scope.set_number(result, "gid", user.gid)?;
    let username = text(scope, &user.username)?;
    scope.set_named(result, "username", username)?;
    let homedir = text(scope, &user.homedir)?;
    scope.set_named(result, "homedir", homedir)?;
    let shell = match &user.shell {
        Some(shell) => text(scope, shell)?,
        None => scope.null(),
    };
    scope.set_named(result, "shell", shell)?;
    Ok(result)
}

/// Returns the priority of the process.
fn get_priority(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let pid = call.arg(scope, 0);
    let pid = num_traits::AsPrimitive::<i32>::as_(scope.to_number(pid)?);
    match priority(pid) {
        Ok(value) => Ok(scope.number(f64::from(value))),
        Err(error) => fail_with(scope, call, 1, &error, "uv_os_getpriority"),
    }
}

/// Sets the priority of the process.
fn set_priority(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let pid = call.arg(scope, 0);
    let pid = num_traits::AsPrimitive::<i32>::as_(scope.to_number(pid)?);
    let value = call.arg(scope, 1);
    let value = num_traits::AsPrimitive::<i32>::as_(scope.to_number(value)?);
    match change_priority(pid, value) {
        Ok(()) => Ok(scope.number(0.0)),
        Err(error) => {
            let code = uv::from_io_error(&error);
            let context = call.arg(scope, 2);
            fill_context(scope, context, code, "uv_os_setpriority")?;
            Ok(scope.number(f64::from(code)))
        }
    }
}

/// One processor of `getCPUs`.
struct Cpu {
    model: String,
    speed: f64,
    times: [f64; 5],
}

/// One address of `getInterfaceAddresses`.
struct Address {
    name: String,
    address: String,
    netmask: String,
    family: &'static str,
    mac: String,
    internal: bool,
    scope_id: Option<u32>,
}

/// The account of `getUserInfo`.
struct User {
    uid: f64,
    gid: f64,
    username: String,
    homedir: String,
    shell: Option<String>,
}

/// Returns the name of the architecture of the machine.
fn machine() -> String {
    match std::env::consts::ARCH {
        "aarch64" => "arm64".to_owned(),
        other => other.to_owned(),
    }
}

/// Converts the C characters to text.
#[cfg(unix)]
fn c_text(field: &[libc::c_char]) -> String {
    let bytes: Vec<u8> = field
        .iter()
        .take_while(|c| **c != 0)
        .map(|c| num_traits::AsPrimitive::<u8>::as_(*c))
        .collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

#[cfg(unix)]
fn os_information() -> [String; 4] {
    // SAFETY: `utsname` holds only integer character arrays, for which all-zero bytes
    // are a valid value; `uname` overwrites them.
    let mut name: libc::utsname = unsafe { std::mem::zeroed() };
    // SAFETY: `uname` fills the structure that the call owns.
    if unsafe { libc::uname(&mut name) } != 0 {
        return [std::env::consts::OS.to_owned(), String::new(), String::new(), machine()];
    }
    [
        c_text(&name.sysname),
        c_text(&name.version),
        c_text(&name.release),
        c_text(&name.machine),
    ]
}

/// Returns the text value of the registry.
#[cfg(windows)]
fn registry_text(name: &str) -> Option<String> {
    use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
    let key: Vec<u16> = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\0".encode_utf16().collect();
    let value: Vec<u16> = format!("{name}\0").encode_utf16().collect();
    let mut buffer = vec![0_u16; 512];
    let mut size = (buffer.len() * 2) as u32;
    // SAFETY: the buffers are valid for the sizes given and outlive the call.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if status != 0 {
        return None;
    }
    let units = (size as usize / 2).saturating_sub(1).min(buffer.len());
    Some(String::from_utf16_lossy(buffer.get(..units).unwrap_or_default()))
}

/// Returns the number value of the registry.
#[cfg(windows)]
fn registry_number(name: &str) -> Option<u32> {
    use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RegGetValueW};
    let key: Vec<u16> = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\0".encode_utf16().collect();
    let value: Vec<u16> = format!("{name}\0").encode_utf16().collect();
    let mut number = 0_u32;
    let mut size = 4_u32;
    // SAFETY: the number and its size are valid for the call.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&mut number as *mut u32).cast(),
            &mut size,
        )
    };
    (status == 0).then_some(number)
}

#[cfg(windows)]
fn os_information() -> [String; 4] {
    let major = registry_number("CurrentMajorVersionNumber").unwrap_or(10);
    let minor = registry_number("CurrentMinorVersionNumber").unwrap_or(0);
    let build = registry_text("CurrentBuildNumber").unwrap_or_default();
    let mut product = registry_text("ProductName").unwrap_or_else(|| "Windows".to_owned());
    if build.parse::<u32>().is_ok_and(|number| number >= 22000) {
        product = product.replace("Windows 10", "Windows 11");
    }
    [
        "Windows_NT".to_owned(),
        product,
        format!("{major}.{minor}.{build}"),
        machine(),
    ]
}

#[cfg(not(any(unix, windows)))]
fn os_information() -> [String; 4] {
    [std::env::consts::OS.to_owned(), String::new(), String::new(), machine()]
}

/// Returns the host name on Unix.
#[cfg(unix)]
fn hostname() -> std::io::Result<String> {
    let mut buffer = [0 as libc::c_char; 256];
    // SAFETY: the buffer is valid for its length and the call ends it with NUL.
    if unsafe { libc::gethostname(buffer.as_mut_ptr(), buffer.len()) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(c_text(&buffer))
}

/// Returns the host name on Windows.
#[cfg(not(unix))]
fn hostname() -> std::io::Result<String> {
    std::env::var("COMPUTERNAME").map_err(|_| std::io::Error::from(std::io::ErrorKind::NotFound))
}

/// Returns the entry of the password database of the user.
#[cfg(unix)]
fn password_entry() -> Option<(f64, f64, String, String, String)> {
    // SAFETY: `getuid` has no preconditions.
    let uid = unsafe { libc::getuid() };
    // SAFETY: an all-zero `passwd` is a valid value of the C structure.
    let mut entry: libc::passwd = unsafe { std::mem::zeroed() };
    let mut buffer = vec![0 as libc::c_char; 16 * 1024];
    let mut found: *mut libc::passwd = std::ptr::null_mut();
    // SAFETY: every pointer refers to memory owned by this frame and valid for the sizes given.
    let status = unsafe {
        libc::getpwuid_r(uid, &mut entry, buffer.as_mut_ptr(), buffer.len(), &mut found)
    };
    if status != 0 || found.is_null() {
        return None;
    }
    // SAFETY: on success the fields point into `buffer` and end with NUL.
    let text = |pointer: *const libc::c_char| unsafe {
        if pointer.is_null() {
            String::new()
        } else {
            std::ffi::CStr::from_ptr(pointer).to_string_lossy().into_owned()
        }
    };
    Some((
        f64::from(entry.pw_uid),
        f64::from(entry.pw_gid),
        text(entry.pw_name),
        text(entry.pw_dir),
        text(entry.pw_shell),
    ))
}

/// Returns the home directory on Unix.
#[cfg(unix)]
fn home_directory() -> Option<String> {
    std::env::var("HOME")
        .ok()
        .filter(|home| !home.is_empty())
        .or_else(|| password_entry().map(|entry| entry.3))
}

/// Returns the home directory on Windows.
#[cfg(not(unix))]
fn home_directory() -> Option<String> {
    std::env::var("USERPROFILE").ok().filter(|home| !home.is_empty())
}

/// Returns the information about the user on Unix.
#[cfg(unix)]
fn user_info() -> Option<User> {
    let (uid, gid, username, homedir, shell) = password_entry()?;
    Some(User {
        uid,
        gid,
        username,
        homedir,
        shell: Some(shell),
    })
}

/// Returns the information about the user on Windows.
#[cfg(not(unix))]
fn user_info() -> Option<User> {
    Some(User {
        uid: -1.0,
        gid: -1.0,
        username: std::env::var("USERNAME").ok()?,
        homedir: home_directory()?,
        shell: None,
    })
}

/// Returns the uptime on Linux.
#[cfg(target_os = "linux")]
fn uptime() -> Option<f64> {
    let text = std::fs::read_to_string("/proc/uptime").ok()?;
    text.split_whitespace().next()?.parse().ok()
}

/// Returns the uptime on macOS.
#[cfg(all(unix, not(target_os = "linux")))]
fn uptime() -> Option<f64> {
    // SAFETY: `timeval` holds only integers, for which all-zero bytes are a valid value;
    // `sysctlbyname` overwrites it.
    let mut boot: libc::timeval = unsafe { std::mem::zeroed() };
    let mut size = std::mem::size_of::<libc::timeval>();
    let name = c"kern.boottime";
    // SAFETY: the output buffer and its size are valid for the call.
    let status = unsafe {
        libc::sysctlbyname(name.as_ptr(), (&mut boot as *mut libc::timeval).cast(), &mut size, std::ptr::null_mut(), 0)
    };
    if status != 0 {
        return None;
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs_f64();
    Some(now - boot.tv_sec as f64)
}

/// Returns the uptime on Windows.
#[cfg(windows)]
fn uptime() -> Option<f64> {
    // SAFETY: `GetTickCount64` has no preconditions.
    let milliseconds = unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount64() };
    Some((milliseconds / 1000) as f64)
}

/// Returns no uptime on a system that is not supported.
#[cfg(not(any(unix, windows)))]
fn uptime() -> Option<f64> {
    None
}

#[cfg(unix)]
fn load_average() -> [f64; 3] {
    let mut values = [0.0_f64; 3];
    // SAFETY: the array holds the three values the call writes.
    unsafe { libc::getloadavg(values.as_mut_ptr(), 3) };
    values
}

#[cfg(not(unix))]
fn load_average() -> [f64; 3] {
    [0.0; 3]
}

/// Returns the value of the memory information with the key.
#[cfg(target_os = "linux")]
fn meminfo(key: &str) -> Option<u64> {
    let text = std::fs::read_to_string("/proc/meminfo").ok()?;
    text.lines().find_map(|line| {
        let rest = line.strip_prefix(key)?.strip_prefix(':')?;
        let kib: u64 = rest.split_whitespace().next()?.parse().ok()?;
        Some(kib.saturating_mul(1024))
    })
}

/// Returns the free memory in bytes.
#[cfg(target_os = "linux")]
fn free_memory() -> u64 {
    meminfo("MemAvailable").or_else(|| meminfo("MemFree")).unwrap_or(0)
}

/// Returns the total memory in bytes.
#[cfg(target_os = "linux")]
fn total_memory() -> u64 {
    meminfo("MemTotal").unwrap_or(0)
}

/// Returns the value of the kernel parameter as a 64-bit number.
#[cfg(all(unix, not(target_os = "linux")))]
fn sysctl_u64(name: &std::ffi::CStr) -> u64 {
    let mut value = 0_u64;
    let mut size = std::mem::size_of::<u64>();
    // SAFETY: the output and its size are valid for the call.
    let status = unsafe {
        libc::sysctlbyname(name.as_ptr(), (&mut value as *mut u64).cast(), &mut size, std::ptr::null_mut(), 0)
    };
    if status == 0 { value } else { 0 }
}

/// Returns the free memory in bytes on macOS.
#[cfg(all(unix, not(target_os = "linux")))]
fn free_memory() -> u64 {
    // SAFETY: `sysconf` has no preconditions.
    let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) }.max(0) as u64;
    let pages = sysctl_u64(c"vm.page_free_count");
    pages.saturating_mul(page)
}

/// Returns the total memory in bytes on macOS.
#[cfg(all(unix, not(target_os = "linux")))]
fn total_memory() -> u64 {
    sysctl_u64(c"hw.memsize")
}

/// Returns the memory status on Windows.
#[cfg(windows)]
fn memory_status() -> Option<windows_sys::Win32::System::SystemInformation::MEMORYSTATUSEX> {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    // SAFETY: `MEMORYSTATUSEX` holds only integers, for which all-zero bytes are a valid
    // value; `dwLength` is set right below and `GlobalMemoryStatusEx` fills the rest.
    let mut status: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    status.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
    // SAFETY: the structure is initialized with its length as the call requires.
    (unsafe { GlobalMemoryStatusEx(&mut status) } != 0).then_some(status)
}

/// Returns the free memory in bytes on Windows.
#[cfg(windows)]
fn free_memory() -> u64 {
    memory_status().map_or(0, |status| status.ullAvailPhys)
}

/// Returns the total memory in bytes on Windows.
#[cfg(windows)]
fn total_memory() -> u64 {
    memory_status().map_or(0, |status| status.ullTotalPhys)
}

/// Returns no free memory on a system that is not supported.
#[cfg(not(any(unix, windows)))]
fn free_memory() -> u64 {
    0
}

/// Returns no total memory on a system that is not supported.
#[cfg(not(any(unix, windows)))]
fn total_memory() -> u64 {
    0
}

/// Returns the information about the processors on Linux.
#[cfg(target_os = "linux")]
fn cpus() -> Vec<Cpu> {
    let info = std::fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
    let mut models = Vec::new();
    let mut speeds = Vec::new();
    for line in info.lines() {
        if let Some((key, value)) = line.split_once(':') {
            match key.trim() {
                "model name" | "Processor" | "cpu model" => models.push(value.trim().to_owned()),
                "cpu MHz" => speeds.push(value.trim().parse::<f64>().unwrap_or(0.0).floor()),
                _ => {}
            }
        }
    }
    // SAFETY: `sysconf` has no preconditions.
    let ticks = unsafe { libc::sysconf(libc::_SC_CLK_TCK) }.max(1) as f64;
    let stat = std::fs::read_to_string("/proc/stat").unwrap_or_default();
    let mut out = Vec::new();
    for line in stat.lines() {
        let mut fields = line.split_whitespace();
        let Some(name) = fields.next() else { continue };
        if !name.starts_with("cpu") || name == "cpu" {
            continue;
        }
        let numbers: Vec<f64> = fields.map(|field| field.parse().unwrap_or(0.0)).collect();
        let tick = |index: usize| numbers.get(index).copied().unwrap_or(0.0) * 1000.0 / ticks;
        let index = out.len();
        out.push(Cpu {
            model: models.get(index).or_else(|| models.first()).cloned().unwrap_or_else(|| "unknown".to_owned()),
            speed: speeds.get(index).or_else(|| speeds.first()).copied().unwrap_or(0.0),
            times: [tick(0), tick(1), tick(2), tick(3), tick(5)],
        });
    }
    out
}

/// Returns the information about the processors on the other systems.
#[cfg(not(target_os = "linux"))]
fn cpus() -> Vec<Cpu> {
    let count = std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get);
    let model = cpu_model();
    (0..count)
        .map(|_| Cpu {
            model: model.clone(),
            speed: 0.0,
            times: [0.0; 5],
        })
        .collect()
}

/// Returns the model of the processor on macOS.
#[cfg(all(unix, not(target_os = "linux")))]
fn cpu_model() -> String {
    let mut buffer = [0_u8; 256];
    let mut size = buffer.len();
    let name = c"machdep.cpu.brand_string";
    // SAFETY: the buffer and its size are valid for the call.
    let status = unsafe {
        libc::sysctlbyname(name.as_ptr(), buffer.as_mut_ptr().cast(), &mut size, std::ptr::null_mut(), 0)
    };
    if status != 0 {
        return "unknown".to_owned();
    }
    String::from_utf8_lossy(buffer.get(..size.min(buffer.len())).unwrap_or_default())
        .trim_end_matches('\0')
        .to_owned()
}

/// Returns the model of the processor on Windows.
#[cfg(not(unix))]
fn cpu_model() -> String {
    std::env::var("PROCESSOR_IDENTIFIER").unwrap_or_else(|_| "unknown".to_owned())
}

/// Formats the address of a network interface.
#[cfg(unix)]
fn format_address(address: *const libc::sockaddr) -> Option<(String, &'static str, Option<u32>)> {
    if address.is_null() {
        return None;
    }
    // SAFETY: `getifaddrs` gives addresses of the size of their family.
    unsafe {
        match i32::from((*address).sa_family) {
            libc::AF_INET => {
                let v4 = &*(address.cast::<libc::sockaddr_in>());
                let ip = std::net::Ipv4Addr::from(u32::from_be(v4.sin_addr.s_addr));
                Some((ip.to_string(), "IPv4", None))
            }
            libc::AF_INET6 => {
                let v6 = &*(address.cast::<libc::sockaddr_in6>());
                let ip = std::net::Ipv6Addr::from(v6.sin6_addr.s6_addr);
                Some((ip.to_string(), "IPv6", Some(v6.sin6_scope_id)))
            }
            _ => None,
        }
    }
}

/// Returns the hardware address of the interface on Linux.
#[cfg(target_os = "linux")]
fn hardware_address(name: &str) -> String {
    std::fs::read_to_string(format!("/sys/class/net/{name}/address"))
        .map(|text| text.trim().to_owned())
        .unwrap_or_else(|_| "00:00:00:00:00:00".to_owned())
}

/// Returns an empty hardware address on the other systems.
#[cfg(all(unix, not(target_os = "linux")))]
fn hardware_address(_name: &str) -> String {
    "00:00:00:00:00:00".to_owned()
}

/// Returns the addresses of the network interfaces on Unix.
#[cfg(unix)]
fn interface_addresses() -> Vec<Address> {
    let mut head = std::mem::MaybeUninit::<*mut libc::ifaddrs>::uninit();
    // SAFETY: `head` is a valid location for the list pointer; on success the
    // list is released below with `freeifaddrs`.
    if unsafe { libc::getifaddrs(head.as_mut_ptr()) } != 0 {
        return Vec::new();
    }
    // SAFETY: a successful `getifaddrs` has written the head of the list,
    // which is null when the list is empty.
    let list = unsafe { head.assume_init() };
    let mut out = Vec::new();
    let mut cursor = list;
    // SAFETY: `cursor` is null or an element of the list returned by
    // `getifaddrs`, which stays valid until `freeifaddrs`; `as_ref` yields
    // `None` for the null end of the list.
    while let Some(entry) = unsafe { cursor.as_ref() } {
        cursor = entry.ifa_next;
        let up = entry.ifa_flags & (libc::IFF_UP as u32) != 0;
        if !up {
            continue;
        }
        let Some((address, family, scope_id)) = format_address(entry.ifa_addr) else {
            continue;
        };
        let netmask = format_address(entry.ifa_netmask).map_or_else(
            || if family == "IPv4" { "0.0.0.0".to_owned() } else { "::".to_owned() },
            |(mask, _, _)| mask,
        );
        // SAFETY: the name is a NUL-terminated string of the list entry.
        let name = unsafe { std::ffi::CStr::from_ptr(entry.ifa_name) }
            .to_string_lossy()
            .into_owned();
        let internal = entry.ifa_flags & (libc::IFF_LOOPBACK as u32) != 0;
        out.push(Address {
            mac: hardware_address(&name),
            name,
            address,
            netmask,
            family,
            internal,
            scope_id: if family == "IPv6" { scope_id } else { None },
        });
    }
    // SAFETY: the list came from `getifaddrs` and is released once.
    unsafe { libc::freeifaddrs(list) };
    out
}

/// Returns no addresses of the network interfaces on the other systems.
#[cfg(not(unix))]
fn interface_addresses() -> Vec<Address> {
    Vec::new()
}

/// Returns the priority of the process on Unix.
#[cfg(unix)]
fn priority(pid: i32) -> std::io::Result<i32> {
    // SAFETY: errno is reset first so that a result of -1 can be told apart from an error.
    unsafe {
        *errno_location() = 0;
        let value = libc::getpriority(libc::PRIO_PROCESS, num_traits::AsPrimitive::<libc::id_t>::as_(pid));
        if value == -1 && *errno_location() != 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(value)
    }
}

#[cfg(target_os = "linux")]
/// Address of `errno` of the calling thread.
///
/// # Safety
///
/// The caller uses the pointer on the current thread only.
unsafe fn errno_location() -> *mut libc::c_int {
    // SAFETY: the caller uses the pointer on the current thread only.
    unsafe { libc::__errno_location() }
}

#[cfg(all(unix, not(target_os = "linux")))]
/// Address of `errno` of the calling thread.
///
/// # Safety
///
/// The caller uses the pointer on the current thread only.
unsafe fn errno_location() -> *mut libc::c_int {
    // SAFETY: the caller uses the pointer on the current thread only.
    unsafe { libc::__error() }
}

/// Changes the priority of the process on Unix.
#[cfg(unix)]
fn change_priority(pid: i32, value: i32) -> std::io::Result<()> {
    // SAFETY: `setpriority` has no memory arguments.
    if unsafe { libc::setpriority(libc::PRIO_PROCESS, num_traits::AsPrimitive::<libc::id_t>::as_(pid), value) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

/// Returns the zero priority on the other systems.
#[cfg(not(unix))]
fn priority(_pid: i32) -> std::io::Result<i32> {
    Ok(0)
}

/// Reports that the priority cannot be changed on the other systems.
#[cfg(not(unix))]
fn change_priority(_pid: i32, _value: i32) -> std::io::Result<()> {
    Err(std::io::Error::from(std::io::ErrorKind::Unsupported))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: the system answers.
    #[test]
    fn the_system_answers() {
        let [system, _, _, machine] = os_information();
        assert!(!system.is_empty());
        assert!(!machine.is_empty());
        assert!(total_memory() >= free_memory());
        assert!(!cpus().is_empty());
        assert!(hostname().is_ok());
    }

    /// Covers the case: the loopback interface is internal.
    #[cfg(unix)]
    #[test]
    fn the_loopback_interface_is_internal() {
        let addresses = interface_addresses();
        assert!(addresses.iter().all(|entry| !entry.name.is_empty()));
        if let Some(loopback) = addresses.iter().find(|entry| entry.address == "127.0.0.1") {
            assert!(loopback.internal);
            assert_eq!(loopback.family, "IPv4");
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
