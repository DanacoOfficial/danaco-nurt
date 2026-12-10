// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/uv.rs
// Responsibility:   libuv error codes, names and messages, and the mapping from operating system errors.
// Dependencies:     std, libc, nurt_js
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Error codes of libuv as Node.js reports them.
//!
//! Node reports a failed system call as a negative integer (`err.errno`) and
//! as a name (`err.code`, for example `ENOENT`). On Unix the integer is the
//! negated `errno` of the platform; on Windows libuv uses fixed values. The
//! table [`entries`] resolves both forms for the platform that the crate is
//! built for.
//!
//! [`UvException`] builds the error object of Node's `UVException`: the
//! message `ENOENT: no such file or directory, open '/x'` and the own
//! properties `errno`, `code`, `syscall`, `path` and `dest`, in this order.

use std::io;

use nurt_js::{ErrorSpec, PlainValue, Thrown};

/// Code of the end of a stream (`UV_EOF`).
pub const UV_EOF: i32 = -4095;

/// Code of an error that libuv cannot classify (`UV_UNKNOWN`).
pub const UV_UNKNOWN: i32 = -4094;

/// Row of the table of libuv errors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UvEntry {
    /// Name without the prefix, for example `"ENOENT"`.
    pub name: &'static str,
    /// Text of `uv_strerror`, for example `"no such file or directory"`.
    pub message: &'static str,
    /// Code on the platform that the crate is built for.
    pub code: i32,
}

/// Static row: name, message and the fixed code that libuv uses on Windows and
/// for names that the platform does not define.
struct Row {
    name: &'static str,
    message: &'static str,
    fixed: i32,
}

const ROWS: &[Row] = &[
    Row {
        name: "E2BIG",
        message: "argument list too long",
        fixed: -4093,
    },
    Row {
        name: "EACCES",
        message: "permission denied",
        fixed: -4092,
    },
    Row {
        name: "EADDRINUSE",
        message: "address already in use",
        fixed: -4091,
    },
    Row {
        name: "EADDRNOTAVAIL",
        message: "address not available",
        fixed: -4090,
    },
    Row {
        name: "EAFNOSUPPORT",
        message: "address family not supported",
        fixed: -4089,
    },
    Row {
        name: "EAGAIN",
        message: "resource temporarily unavailable",
        fixed: -4088,
    },
    Row {
        name: "EAI_ADDRFAMILY",
        message: "address family not supported",
        fixed: -3000,
    },
    Row {
        name: "EAI_AGAIN",
        message: "temporary failure",
        fixed: -3001,
    },
    Row {
        name: "EAI_BADFLAGS",
        message: "bad ai_flags value",
        fixed: -3002,
    },
    Row {
        name: "EAI_BADHINTS",
        message: "invalid value for hints",
        fixed: -3013,
    },
    Row {
        name: "EAI_CANCELED",
        message: "request canceled",
        fixed: -3003,
    },
    Row {
        name: "EAI_FAIL",
        message: "permanent failure",
        fixed: -3004,
    },
    Row {
        name: "EAI_FAMILY",
        message: "ai_family not supported",
        fixed: -3005,
    },
    Row {
        name: "EAI_MEMORY",
        message: "out of memory",
        fixed: -3006,
    },
    Row {
        name: "EAI_NODATA",
        message: "no address",
        fixed: -3007,
    },
    Row {
        name: "EAI_NONAME",
        message: "unknown node or service",
        fixed: -3008,
    },
    Row {
        name: "EAI_OVERFLOW",
        message: "argument buffer overflow",
        fixed: -3009,
    },
    Row {
        name: "EAI_PROTOCOL",
        message: "resolved protocol is unknown",
        fixed: -3014,
    },
    Row {
        name: "EAI_SERVICE",
        message: "service not available for socket type",
        fixed: -3010,
    },
    Row {
        name: "EAI_SOCKTYPE",
        message: "socket type not supported",
        fixed: -3011,
    },
    Row {
        name: "EALREADY",
        message: "connection already in progress",
        fixed: -4084,
    },
    Row {
        name: "EBADF",
        message: "bad file descriptor",
        fixed: -4083,
    },
    Row {
        name: "EBUSY",
        message: "resource busy or locked",
        fixed: -4082,
    },
    Row {
        name: "ECANCELED",
        message: "operation canceled",
        fixed: -4081,
    },
    Row {
        name: "ECHARSET",
        message: "invalid Unicode character",
        fixed: -4080,
    },
    Row {
        name: "ECONNABORTED",
        message: "software caused connection abort",
        fixed: -4079,
    },
    Row {
        name: "ECONNREFUSED",
        message: "connection refused",
        fixed: -4078,
    },
    Row {
        name: "ECONNRESET",
        message: "connection reset by peer",
        fixed: -4077,
    },
    Row {
        name: "EDESTADDRREQ",
        message: "destination address required",
        fixed: -4076,
    },
    Row {
        name: "EEXIST",
        message: "file already exists",
        fixed: -4075,
    },
    Row {
        name: "EFAULT",
        message: "bad address in system call argument",
        fixed: -4074,
    },
    Row {
        name: "EFBIG",
        message: "file too large",
        fixed: -4036,
    },
    Row {
        name: "EHOSTDOWN",
        message: "host is down",
        fixed: -4031,
    },
    Row {
        name: "EHOSTUNREACH",
        message: "host is unreachable",
        fixed: -4073,
    },
    Row {
        name: "EILSEQ",
        message: "illegal byte sequence",
        fixed: -4027,
    },
    Row {
        name: "EINTR",
        message: "interrupted system call",
        fixed: -4072,
    },
    Row {
        name: "EINVAL",
        message: "invalid argument",
        fixed: -4071,
    },
    Row {
        name: "EIO",
        message: "i/o error",
        fixed: -4070,
    },
    Row {
        name: "EISCONN",
        message: "socket is already connected",
        fixed: -4069,
    },
    Row {
        name: "EISDIR",
        message: "illegal operation on a directory",
        fixed: -4068,
    },
    Row {
        name: "ELOOP",
        message: "too many symbolic links encountered",
        fixed: -4067,
    },
    Row {
        name: "EMFILE",
        message: "too many open files",
        fixed: -4066,
    },
    Row {
        name: "EMLINK",
        message: "too many links",
        fixed: -4032,
    },
    Row {
        name: "EMSGSIZE",
        message: "message too long",
        fixed: -4065,
    },
    Row {
        name: "ENAMETOOLONG",
        message: "name too long",
        fixed: -4064,
    },
    Row {
        name: "ENETDOWN",
        message: "network is down",
        fixed: -4063,
    },
    Row {
        name: "ENETUNREACH",
        message: "network is unreachable",
        fixed: -4062,
    },
    Row {
        name: "ENFILE",
        message: "file table overflow",
        fixed: -4061,
    },
    Row {
        name: "ENOBUFS",
        message: "no buffer space available",
        fixed: -4060,
    },
    Row {
        name: "ENODATA",
        message: "no data available",
        fixed: -4024,
    },
    Row {
        name: "ENODEV",
        message: "no such device",
        fixed: -4059,
    },
    Row {
        name: "ENOENT",
        message: "no such file or directory",
        fixed: -4058,
    },
    Row {
        name: "ENOEXEC",
        message: "exec format error",
        fixed: -4022,
    },
    Row {
        name: "ENOMEM",
        message: "not enough memory",
        fixed: -4057,
    },
    Row {
        name: "ENONET",
        message: "machine is not on the network",
        fixed: -4056,
    },
    Row {
        name: "ENOPROTOOPT",
        message: "protocol not available",
        fixed: -4035,
    },
    Row {
        name: "ENOSPC",
        message: "no space left on device",
        fixed: -4055,
    },
    Row {
        name: "ENOSYS",
        message: "function not implemented",
        fixed: -4054,
    },
    Row {
        name: "ENOTCONN",
        message: "socket is not connected",
        fixed: -4053,
    },
    Row {
        name: "ENOTDIR",
        message: "not a directory",
        fixed: -4052,
    },
    Row {
        name: "ENOTEMPTY",
        message: "directory not empty",
        fixed: -4051,
    },
    Row {
        name: "ENOTSOCK",
        message: "socket operation on non-socket",
        fixed: -4050,
    },
    Row {
        name: "ENOTSUP",
        message: "operation not supported on socket",
        fixed: -4049,
    },
    Row {
        name: "ENOTTY",
        message: "inappropriate ioctl for device",
        fixed: -4029,
    },
    Row {
        name: "ENXIO",
        message: "no such device or address",
        fixed: -4033,
    },
    Row {
        name: "EOF",
        message: "end of file",
        fixed: -4095,
    },
    Row {
        name: "EOVERFLOW",
        message: "value too large for defined data type",
        fixed: -4026,
    },
    Row {
        name: "EPERM",
        message: "operation not permitted",
        fixed: -4048,
    },
    Row {
        name: "EPIPE",
        message: "broken pipe",
        fixed: -4047,
    },
    Row {
        name: "EPROTO",
        message: "protocol error",
        fixed: -4046,
    },
    Row {
        name: "EPROTONOSUPPORT",
        message: "protocol not supported",
        fixed: -4045,
    },
    Row {
        name: "EPROTOTYPE",
        message: "protocol wrong type for socket",
        fixed: -4044,
    },
    Row {
        name: "ERANGE",
        message: "result too large",
        fixed: -4034,
    },
    Row {
        name: "EREMOTEIO",
        message: "remote I/O error",
        fixed: -4030,
    },
    Row {
        name: "EROFS",
        message: "read-only file system",
        fixed: -4043,
    },
    Row {
        name: "ESHUTDOWN",
        message: "cannot send after transport endpoint shutdown",
        fixed: -4042,
    },
    Row {
        name: "ESOCKTNOSUPPORT",
        message: "socket type not supported",
        fixed: -4025,
    },
    Row {
        name: "ESPIPE",
        message: "invalid seek",
        fixed: -4041,
    },
    Row {
        name: "ESRCH",
        message: "no such process",
        fixed: -4040,
    },
    Row {
        name: "ETIMEDOUT",
        message: "connection timed out",
        fixed: -4039,
    },
    Row {
        name: "ETXTBSY",
        message: "text file is busy",
        fixed: -4038,
    },
    Row {
        name: "EUNATCH",
        message: "protocol driver not attached",
        fixed: -4023,
    },
    Row {
        name: "EXDEV",
        message: "cross-device link not permitted",
        fixed: -4037,
    },
    Row {
        name: "UNKNOWN",
        message: "unknown error",
        fixed: -4094,
    },
];

/// Code of the named error on the platform, or the fixed code of libuv when
/// the platform has no `errno` of that name.
fn resolve(row: &Row) -> i32 {
    platform_errno(row.name).map_or(row.fixed, |errno| -errno)
}

/// Returns the platform error number of the error with the given name.
#[cfg(unix)]
fn platform_errno(name: &str) -> Option<i32> {
    let errno = match name {
        "E2BIG" => libc::E2BIG,
        "EACCES" => libc::EACCES,
        "EADDRINUSE" => libc::EADDRINUSE,
        "EADDRNOTAVAIL" => libc::EADDRNOTAVAIL,
        "EAFNOSUPPORT" => libc::EAFNOSUPPORT,
        "EAGAIN" => libc::EAGAIN,
        "EALREADY" => libc::EALREADY,
        "EBADF" => libc::EBADF,
        "EBUSY" => libc::EBUSY,
        "ECANCELED" => libc::ECANCELED,
        "ECONNABORTED" => libc::ECONNABORTED,
        "ECONNREFUSED" => libc::ECONNREFUSED,
        "ECONNRESET" => libc::ECONNRESET,
        "EDESTADDRREQ" => libc::EDESTADDRREQ,
        "EEXIST" => libc::EEXIST,
        "EFAULT" => libc::EFAULT,
        "EFBIG" => libc::EFBIG,
        "EHOSTDOWN" => libc::EHOSTDOWN,
        "EHOSTUNREACH" => libc::EHOSTUNREACH,
        "EILSEQ" => libc::EILSEQ,
        "EINTR" => libc::EINTR,
        "EINVAL" => libc::EINVAL,
        "EIO" => libc::EIO,
        "EISCONN" => libc::EISCONN,
        "EISDIR" => libc::EISDIR,
        "ELOOP" => libc::ELOOP,
        "EMFILE" => libc::EMFILE,
        "EMLINK" => libc::EMLINK,
        "EMSGSIZE" => libc::EMSGSIZE,
        "ENAMETOOLONG" => libc::ENAMETOOLONG,
        "ENETDOWN" => libc::ENETDOWN,
        "ENETUNREACH" => libc::ENETUNREACH,
        "ENFILE" => libc::ENFILE,
        "ENOBUFS" => libc::ENOBUFS,
        "ENODATA" => libc::ENODATA,
        "ENODEV" => libc::ENODEV,
        "ENOENT" => libc::ENOENT,
        "ENOEXEC" => libc::ENOEXEC,
        "ENOMEM" => libc::ENOMEM,
        "ENOPROTOOPT" => libc::ENOPROTOOPT,
        "ENOSPC" => libc::ENOSPC,
        "ENOSYS" => libc::ENOSYS,
        "ENOTCONN" => libc::ENOTCONN,
        "ENOTDIR" => libc::ENOTDIR,
        "ENOTEMPTY" => libc::ENOTEMPTY,
        "ENOTSOCK" => libc::ENOTSOCK,
        "ENOTSUP" => libc::ENOTSUP,
        "ENOTTY" => libc::ENOTTY,
        "ENXIO" => libc::ENXIO,
        "EOVERFLOW" => libc::EOVERFLOW,
        "EPERM" => libc::EPERM,
        "EPIPE" => libc::EPIPE,
        "EPROTO" => libc::EPROTO,
        "EPROTONOSUPPORT" => libc::EPROTONOSUPPORT,
        "EPROTOTYPE" => libc::EPROTOTYPE,
        "ERANGE" => libc::ERANGE,
        "EROFS" => libc::EROFS,
        "ESHUTDOWN" => libc::ESHUTDOWN,
        "ESOCKTNOSUPPORT" => libc::ESOCKTNOSUPPORT,
        "ESPIPE" => libc::ESPIPE,
        "ESRCH" => libc::ESRCH,
        "ETIMEDOUT" => libc::ETIMEDOUT,
        "ETXTBSY" => libc::ETXTBSY,
        "EXDEV" => libc::EXDEV,
        _ => return linux_only_errno(name),
    };
    Some(errno)
}

/// Returns the error number of the error that exists only on Linux.
#[cfg(any(target_os = "linux", target_os = "android"))]
fn linux_only_errno(name: &str) -> Option<i32> {
    match name {
        "ENONET" => Some(libc::ENONET),
        "EREMOTEIO" => Some(libc::EREMOTEIO),
        "EUNATCH" => Some(libc::EUNATCH),
        _ => None,
    }
}

/// Returns no error number because the error exists only on Linux.
#[cfg(all(unix, not(any(target_os = "linux", target_os = "android"))))]
fn linux_only_errno(_name: &str) -> Option<i32> {
    None
}

/// Returns no error number because the platform has no named errors.
#[cfg(not(unix))]
fn platform_errno(_name: &str) -> Option<i32> {
    None
}

/// Every error of the table with the code of the current platform, in the
/// alphabetical order of the names.
pub fn entries() -> Vec<UvEntry> {
    ROWS.iter()
        .map(|row| UvEntry {
            name: row.name,
            message: row.message,
            code: resolve(row),
        })
        .collect()
}

/// Code of the error with the given name (without the `UV_` prefix).
pub fn code_of_name(name: &str) -> Option<i32> {
    ROWS.iter().find(|row| row.name == name).map(resolve)
}

/// Row of the table for a code, if the code is known.
pub fn entry_of_code(code: i32) -> Option<UvEntry> {
    ROWS.iter()
        .map(|row| UvEntry {
            name: row.name,
            message: row.message,
            code: resolve(row),
        })
        .find(|entry| entry.code == code)
}

/// Name of the error for a code (`uv_err_name`); an unknown code yields
/// `Unknown system error <code>`.
pub fn name(code: i32) -> String {
    match entry_of_code(code) {
        Some(entry) => entry.name.to_owned(),
        None => format!("Unknown system error {code}"),
    }
}

/// Message of the error for a code (`uv_strerror`); an unknown code yields
/// `Unknown system error <code>`.
pub fn message(code: i32) -> String {
    match entry_of_code(code) {
        Some(entry) => entry.message.to_owned(),
        None => format!("Unknown system error {code}"),
    }
}

/// Returns the code of the error with the given name, or the unknown code.
fn named(name: &str) -> i32 {
    code_of_name(name).unwrap_or(UV_UNKNOWN)
}

/// Translates a Windows error code (`GetLastError`, `WSAGetLastError`) into a
/// libuv code, the table of `uv_translate_sys_error`.
pub fn from_windows_error(code: u32) -> i32 {
    let target = match code {
        0 => return 0,
        2 | 3 | 15 | 53 | 123 | 161 | 1214 => "ENOENT",
        4 => "EMFILE",
        5 | 998 | 1920 | 10013 => "EACCES",
        6 => "EBADF",
        8 | 14 => "ENOMEM",
        17 => "EXDEV",
        19 => "EROFS",
        32 | 33 | 170 => "EBUSY",
        39 | 112 => "ENOSPC",
        50 | 120 | 124 => "ENOTSUP",
        80 | 183 => "EEXIST",
        87 | 1113 | 10022 => "EINVAL",
        109 | 233 | 10058 => return UV_EOF,
        122 | 234 => "EOVERFLOW",
        145 => "ENOTEMPTY",
        206 => "ENAMETOOLONG",
        232 => "EPIPE",
        267 => "ENOTDIR",
        1314 => "EPERM",
        1921 => "ELOOP",
        10004 => "ECANCELED",
        10009 => "EBADF",
        10035 | 10036 => "EAGAIN",
        10048 => "EADDRINUSE",
        10049 => "EADDRNOTAVAIL",
        10051 => "ENETUNREACH",
        10053 => "ECONNABORTED",
        10054 => "ECONNRESET",
        10055 => "ENOBUFS",
        10056 => "EISCONN",
        10057 => "ENOTCONN",
        10060 => "ETIMEDOUT",
        10061 => "ECONNREFUSED",
        10064 => "EHOSTDOWN",
        10065 => "EHOSTUNREACH",
        _ => return UV_UNKNOWN,
    };
    named(target)
}

/// Translates a Rust I/O error into a libuv code. An error that carries an
/// operating system code keeps it (negated `errno` on Unix, the translation of
/// the Windows code otherwise); other errors map by their kind.
pub fn from_io_error(error: &io::Error) -> i32 {
    if let Some(raw) = error.raw_os_error() {
        return from_raw_os_error(raw);
    }
    let target = match error.kind() {
        io::ErrorKind::NotFound => "ENOENT",
        io::ErrorKind::PermissionDenied => "EACCES",
        io::ErrorKind::ConnectionRefused => "ECONNREFUSED",
        io::ErrorKind::ConnectionReset => "ECONNRESET",
        io::ErrorKind::ConnectionAborted => "ECONNABORTED",
        io::ErrorKind::NotConnected => "ENOTCONN",
        io::ErrorKind::AddrInUse => "EADDRINUSE",
        io::ErrorKind::AddrNotAvailable => "EADDRNOTAVAIL",
        io::ErrorKind::BrokenPipe => "EPIPE",
        io::ErrorKind::AlreadyExists => "EEXIST",
        io::ErrorKind::WouldBlock => "EAGAIN",
        io::ErrorKind::InvalidInput | io::ErrorKind::InvalidData => "EINVAL",
        io::ErrorKind::TimedOut => "ETIMEDOUT",
        io::ErrorKind::Interrupted => "EINTR",
        io::ErrorKind::Unsupported => "ENOSYS",
        io::ErrorKind::OutOfMemory => "ENOMEM",
        io::ErrorKind::UnexpectedEof => return UV_EOF,
        _ => "EIO",
    };
    named(target)
}

/// Converts the raw operating system error number into the error code.
#[cfg(unix)]
fn from_raw_os_error(raw: i32) -> i32 {
    -raw
}

/// Converts the raw Windows error number into the error code.
#[cfg(not(unix))]
fn from_raw_os_error(raw: i32) -> i32 {
    from_windows_error(u32::try_from(raw).unwrap_or(u32::MAX))
}

/// Description of a failed system call, the content of Node's `UVException`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UvException {
    /// libuv code, a negative integer.
    pub errno: i32,
    /// Name of the system call, for example `"open"`.
    pub syscall: String,
    /// Path the call operated on.
    pub path: Option<String>,
    /// Second path of a call with two paths (`rename`, `copyfile`, `link`).
    pub dest: Option<String>,
    /// Text that replaces the message of the libuv code.
    pub message: Option<String>,
}

impl UvException {
    /// Description of a call that failed with the libuv code `errno`.
    pub fn new(errno: i32, syscall: impl Into<String>) -> UvException {
        UvException {
            errno,
            syscall: syscall.into(),
            path: None,
            dest: None,
            message: None,
        }
    }

    /// Description of a call that failed with the I/O error `error`.
    pub fn from_io(error: &io::Error, syscall: impl Into<String>) -> UvException {
        UvException::new(from_io_error(error), syscall)
    }

    /// Sets the path.
    #[must_use]
    pub fn with_path(mut self, path: impl Into<String>) -> UvException {
        self.path = Some(path.into());
        self
    }

    /// Sets the second path.
    #[must_use]
    pub fn with_dest(mut self, dest: impl Into<String>) -> UvException {
        self.dest = Some(dest.into());
        self
    }

    /// Replaces the message of the libuv code.
    #[must_use]
    pub fn with_message(mut self, message: impl Into<String>) -> UvException {
        self.message = Some(message.into());
        self
    }

    /// Name of the error, for example `"ENOENT"`.
    pub fn code(&self) -> String {
        name(self.errno)
    }

    /// Text of the error message: `CODE: message, syscall 'path' -> 'dest'`.
    pub fn text(&self) -> String {
        let reason = match &self.message {
            Some(custom) => custom.clone(),
            None => message(self.errno),
        };
        let mut text = format!("{}: {}, {}", self.code(), reason, self.syscall);
        if let Some(path) = &self.path {
            text.push_str(&format!(" '{path}'"));
        }
        if let Some(dest) = &self.dest {
            text.push_str(&format!(" -> '{dest}'"));
        }
        text
    }

    /// Description of the error object, with the properties in the order of
    /// Node: `errno`, `code`, `syscall`, `path`, `dest`.
    pub fn to_error_spec(&self) -> ErrorSpec {
        let mut spec = ErrorSpec::error(self.text())
            .with_property("errno", PlainValue::Int(i64::from(self.errno)))
            .with_property("code", self.code())
            .with_property("syscall", self.syscall.as_str());
        if let Some(path) = &self.path {
            spec = spec.with_property("path", path.as_str());
        }
        if let Some(dest) = &self.dest {
            spec = spec.with_property("dest", dest.as_str());
        }
        spec
    }

    /// The failure that throws the error object.
    pub fn into_thrown(self) -> Thrown {
        Thrown::Error(self.to_error_spec())
    }
}

impl From<UvException> for Thrown {
    /// Converts the exception into a thrown value.
    fn from(exception: UvException) -> Thrown {
        exception.into_thrown()
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
