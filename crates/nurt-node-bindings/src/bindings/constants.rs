// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/constants.rs
// Responsibility:   The internalBinding('constants') binding: os, fs, trace and internal constants of the platform.
// Dependencies:     nurt_js, libc, crate::environment
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `constants` binding.
//!
//! The object has the groups of `src/node_constants.cc`:
//!
//! * `os`: `UV_UDP_REUSEADDR`, `dlopen`, `errno`, `signals` and `priority`;
//! * `fs`: the flags and masks of `open(2)`, `stat(2)`, `access(2)` and the
//!   copy modes, with the values of the platform;
//! * `crypto` and `zlib`: empty objects, which the bindings `crypto` and `zlib`
//!   extend with their tables when they are registered;
//! * `trace`: the phase characters of the trace event format;
//! * `internal`: `EXTENSIONLESS_FORMAT_JAVASCRIPT` and `EXTENSIONLESS_FORMAT_WASM`.
//!
//! The values come from `libc` on POSIX platforms and from the table of Node
//! for Windows on Windows. A name that the platform lacks (for example
//! `SIGPOLL` on macOS) is absent, as in Node.

use nurt_js::{JsResult, Scope, ScopeExt, Value};

use crate::environment::Environment;

type Table = Vec<(&'static str, i64)>;

/// The default cipher list of Node: the TLS 1.3 suites, then the TLS 1.2
/// suites with forward secrecy, then every strong remaining suite.
pub(crate) const DEFAULT_CIPHER_LIST: &str = "TLS_AES_256_GCM_SHA384:TLS_CHACHA20_POLY1305_SHA256:\
TLS_AES_128_GCM_SHA256:ECDHE-RSA-AES128-GCM-SHA256:ECDHE-ECDSA-AES128-GCM-SHA256:\
ECDHE-RSA-AES256-GCM-SHA384:ECDHE-ECDSA-AES256-GCM-SHA384:DHE-RSA-AES128-GCM-SHA256:\
ECDHE-RSA-AES128-SHA256:DHE-RSA-AES128-SHA256:ECDHE-RSA-AES256-SHA384:DHE-RSA-AES256-SHA384:\
ECDHE-RSA-AES256-SHA256:DHE-RSA-AES256-SHA256:HIGH:!aNULL:!eNULL:!EXPORT:!DES:!RC4:!MD5:!PSK:!SRP:!CAMELLIA";

/// The numeric constants of `crypto.constants` besides the TLS versions, with
/// the values of Node 26.14.0 built with OpenSSL 3.
const CRYPTO_CONSTANTS: [(&str, f64); 50] = [
    ("OPENSSL_VERSION_NUMBER", 810_549_376.0),
    ("SSL_OP_ALL", 2_147_485_776.0),
    ("SSL_OP_ALLOW_NO_DHE_KEX", 1024.0),
    ("SSL_OP_ALLOW_UNSAFE_LEGACY_RENEGOTIATION", 262_144.0),
    ("SSL_OP_CISCO_ANYCONNECT", 32_768.0),
    ("SSL_OP_COOKIE_EXCHANGE", 8192.0),
    ("SSL_OP_CRYPTOPRO_TLSEXT_BUG", 2_147_483_648.0),
    ("SSL_OP_DONT_INSERT_EMPTY_FRAGMENTS", 2048.0),
    ("SSL_OP_LEGACY_SERVER_CONNECT", 4.0),
    ("SSL_OP_NO_COMPRESSION", 131_072.0),
    ("SSL_OP_NO_ENCRYPT_THEN_MAC", 524_288.0),
    ("SSL_OP_NO_QUERY_MTU", 4096.0),
    ("SSL_OP_NO_RENEGOTIATION", 1_073_741_824.0),
    ("SSL_OP_NO_SESSION_RESUMPTION_ON_RENEGOTIATION", 65_536.0),
    ("SSL_OP_NO_SSLv2", 0.0),
    ("SSL_OP_NO_SSLv3", 33_554_432.0),
    ("SSL_OP_NO_TICKET", 16_384.0),
    ("SSL_OP_NO_TLSv1", 67_108_864.0),
    ("SSL_OP_NO_TLSv1_1", 268_435_456.0),
    ("SSL_OP_NO_TLSv1_2", 134_217_728.0),
    ("SSL_OP_NO_TLSv1_3", 536_870_912.0),
    ("SSL_OP_PRIORITIZE_CHACHA", 2_097_152.0),
    ("SSL_OP_TLS_ROLLBACK_BUG", 8_388_608.0),
    ("ENGINE_METHOD_RSA", 1.0),
    ("ENGINE_METHOD_DSA", 2.0),
    ("ENGINE_METHOD_DH", 4.0),
    ("ENGINE_METHOD_RAND", 8.0),
    ("ENGINE_METHOD_EC", 2048.0),
    ("ENGINE_METHOD_CIPHERS", 64.0),
    ("ENGINE_METHOD_DIGESTS", 128.0),
    ("ENGINE_METHOD_PKEY_METHS", 512.0),
    ("ENGINE_METHOD_PKEY_ASN1_METHS", 1024.0),
    ("ENGINE_METHOD_ALL", 65_535.0),
    ("ENGINE_METHOD_NONE", 0.0),
    ("DH_CHECK_P_NOT_SAFE_PRIME", 2.0),
    ("DH_CHECK_P_NOT_PRIME", 1.0),
    ("DH_UNABLE_TO_CHECK_GENERATOR", 4.0),
    ("DH_NOT_SUITABLE_GENERATOR", 8.0),
    ("RSA_PKCS1_PADDING", 1.0),
    ("RSA_SSLV23_PADDING", 2.0),
    ("RSA_NO_PADDING", 3.0),
    ("RSA_PKCS1_OAEP_PADDING", 4.0),
    ("RSA_X931_PADDING", 5.0),
    ("RSA_PKCS1_PSS_PADDING", 6.0),
    ("RSA_PSS_SALTLEN_DIGEST", -1.0),
    ("RSA_PSS_SALTLEN_MAX_SIGN", -2.0),
    ("RSA_PSS_SALTLEN_AUTO", -2.0),
    ("POINT_CONVERSION_COMPRESSED", 2.0),
    ("POINT_CONVERSION_UNCOMPRESSED", 4.0),
    ("POINT_CONVERSION_HYBRID", 6.0),
];

/// Defines the groups of constants on the exports object.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    let os = scope.new_object()?;
    scope.set_number(os, "UV_UDP_REUSEADDR", 4.0)?;
    let dlopen = scope.new_object()?;
    fill(scope, dlopen, &dlopen_table())?;
    scope.set_named(os, "dlopen", dlopen)?;
    let errno = scope.new_object()?;
    fill(scope, errno, &errno_table())?;
    scope.set_named(os, "errno", errno)?;
    let signals = scope.new_object()?;
    fill(scope, signals, &signal_table())?;
    scope.set_named(os, "signals", signals)?;
    let priority = scope.new_object()?;
    fill(scope, priority, &priority_table())?;
    scope.set_named(os, "priority", priority)?;
    scope.set_named(exports, "os", os)?;

    let fs = scope.new_object()?;
    fill(scope, fs, &fs_table())?;
    scope.set_named(exports, "fs", fs)?;

    let crypto = scope.new_object()?;
    for (name, value) in [
        ("TLS1_VERSION", 769.0),
        ("TLS1_1_VERSION", 770.0),
        ("TLS1_2_VERSION", 771.0),
        ("TLS1_3_VERSION", 772.0),
        ("SSL_OP_CIPHER_SERVER_PREFERENCE", 4_194_304.0),
    ] {
        scope.set_number(crypto, name, value)?;
    }
    for (name, value) in CRYPTO_CONSTANTS {
        scope.set_number(crypto, name, value)?;
    }
    scope.set_string(crypto, "defaultCoreCipherList", DEFAULT_CIPHER_LIST)?;
    scope.set_string(crypto, "defaultCipherList", DEFAULT_CIPHER_LIST)?;
    scope.set_named(exports, "crypto", crypto)?;
    let zlib = scope.new_object()?;
    scope.set_named(exports, "zlib", zlib)?;

    let trace = scope.new_object()?;
    fill(scope, trace, &trace_table())?;
    scope.set_named(exports, "trace", trace)?;

    let internal = scope.new_object()?;
    scope.set_number(internal, "EXTENSIONLESS_FORMAT_JAVASCRIPT", 0.0)?;
    scope.set_number(internal, "EXTENSIONLESS_FORMAT_WASM", 1.0)?;
    scope.set_named(exports, "internal", internal)?;
    Ok(())
}

/// Fills the target with the entries of the table.
fn fill(scope: &mut dyn Scope, target: Value, table: &Table) -> JsResult<()> {
    for (name, value) in table {
        scope.set_number(target, name, *value as f64)?;
    }
    Ok(())
}

/// Returns the table of the priority constants.
fn priority_table() -> Table {
    vec![
        ("PRIORITY_LOW", 19),
        ("PRIORITY_BELOW_NORMAL", 10),
        ("PRIORITY_NORMAL", 0),
        ("PRIORITY_ABOVE_NORMAL", -7),
        ("PRIORITY_HIGH", -14),
        ("PRIORITY_HIGHEST", -20),
    ]
}

/// Returns the table of the trace constants.
fn trace_table() -> Table {
    vec![
        ("TRACE_EVENT_PHASE_BEGIN", 66),
        ("TRACE_EVENT_PHASE_END", 69),
        ("TRACE_EVENT_PHASE_COMPLETE", 88),
        ("TRACE_EVENT_PHASE_INSTANT", 73),
        ("TRACE_EVENT_PHASE_ASYNC_BEGIN", 83),
        ("TRACE_EVENT_PHASE_ASYNC_STEP_INTO", 84),
        ("TRACE_EVENT_PHASE_ASYNC_STEP_PAST", 112),
        ("TRACE_EVENT_PHASE_ASYNC_END", 70),
        ("TRACE_EVENT_PHASE_NESTABLE_ASYNC_BEGIN", 98),
        ("TRACE_EVENT_PHASE_NESTABLE_ASYNC_END", 101),
        ("TRACE_EVENT_PHASE_NESTABLE_ASYNC_INSTANT", 110),
        ("TRACE_EVENT_PHASE_FLOW_BEGIN", 115),
        ("TRACE_EVENT_PHASE_FLOW_STEP", 116),
        ("TRACE_EVENT_PHASE_FLOW_END", 102),
        ("TRACE_EVENT_PHASE_METADATA", 77),
        ("TRACE_EVENT_PHASE_COUNTER", 67),
        ("TRACE_EVENT_PHASE_SAMPLE", 80),
        ("TRACE_EVENT_PHASE_CREATE_OBJECT", 78),
        ("TRACE_EVENT_PHASE_SNAPSHOT_OBJECT", 79),
        ("TRACE_EVENT_PHASE_DELETE_OBJECT", 68),
        ("TRACE_EVENT_PHASE_MEMORY_DUMP", 118),
        ("TRACE_EVENT_PHASE_MARK", 82),
        ("TRACE_EVENT_PHASE_CLOCK_SYNC", 99),
        ("TRACE_EVENT_PHASE_ENTER_CONTEXT", 40),
        ("TRACE_EVENT_PHASE_LEAVE_CONTEXT", 41),
        ("TRACE_EVENT_PHASE_LINK_IDS", 61),
    ]
}

/// Returns the table of the constants of dynamic loading.
#[cfg(unix)]
fn dlopen_table() -> Table {
    #[allow(unused_mut, reason = "RTLD_DEEPBIND exists with glibc only")]
    let mut table: Table = vec![
        ("RTLD_LAZY", i64::from(libc::RTLD_LAZY)),
        ("RTLD_NOW", i64::from(libc::RTLD_NOW)),
        ("RTLD_GLOBAL", i64::from(libc::RTLD_GLOBAL)),
        ("RTLD_LOCAL", i64::from(libc::RTLD_LOCAL)),
    ];
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    table.push(("RTLD_DEEPBIND", i64::from(libc::RTLD_DEEPBIND)));
    table
}

/// Returns an empty table of the constants of dynamic loading.
#[cfg(windows)]
fn dlopen_table() -> Table {
    Vec::new()
}

/// Returns the table of the error numbers of the system.
#[cfg(unix)]
fn errno_table() -> Table {
    macro_rules! errno_list {
        ($($name:ident),* $(,)?) => {
            vec![$((stringify!($name), i64::from(libc::$name))),*]
        };
    }
    errno_list!(
        E2BIG,
        EACCES,
        EADDRINUSE,
        EADDRNOTAVAIL,
        EAFNOSUPPORT,
        EAGAIN,
        EALREADY,
        EBADF,
        EBADMSG,
        EBUSY,
        ECANCELED,
        ECHILD,
        ECONNABORTED,
        ECONNREFUSED,
        ECONNRESET,
        EDEADLK,
        EDESTADDRREQ,
        EDOM,
        EDQUOT,
        EEXIST,
        EFAULT,
        EFBIG,
        EHOSTUNREACH,
        EIDRM,
        EILSEQ,
        EINPROGRESS,
        EINTR,
        EINVAL,
        EIO,
        EISCONN,
        EISDIR,
        ELOOP,
        EMFILE,
        EMLINK,
        EMSGSIZE,
        EMULTIHOP,
        ENAMETOOLONG,
        ENETDOWN,
        ENETRESET,
        ENETUNREACH,
        ENFILE,
        ENOBUFS,
        ENODATA,
        ENODEV,
        ENOENT,
        ENOEXEC,
        ENOLCK,
        ENOLINK,
        ENOMEM,
        ENOMSG,
        ENOPROTOOPT,
        ENOSPC,
        ENOSR,
        ENOSTR,
        ENOSYS,
        ENOTCONN,
        ENOTDIR,
        ENOTEMPTY,
        ENOTSOCK,
        ENOTSUP,
        ENOTTY,
        ENXIO,
        EOPNOTSUPP,
        EOVERFLOW,
        EPERM,
        EPIPE,
        EPROTO,
        EPROTONOSUPPORT,
        EPROTOTYPE,
        ERANGE,
        EROFS,
        ESPIPE,
        ESRCH,
        ESTALE,
        ETIME,
        ETIMEDOUT,
        ETXTBSY,
        EWOULDBLOCK,
        EXDEV,
    )
}

/// Returns the table of the error numbers for the platform.
#[cfg(windows)]
fn errno_table() -> Table {
    vec![
        ("E2BIG", 7),
        ("EACCES", 13),
        ("EADDRINUSE", 100),
        ("EADDRNOTAVAIL", 101),
        ("EAFNOSUPPORT", 102),
        ("EAGAIN", 11),
        ("EALREADY", 103),
        ("EBADF", 9),
        ("EBADMSG", 104),
        ("EBUSY", 16),
        ("ECANCELED", 105),
        ("ECHILD", 10),
        ("ECONNABORTED", 106),
        ("ECONNREFUSED", 107),
        ("ECONNRESET", 108),
        ("EDEADLK", 36),
        ("EDESTADDRREQ", 109),
        ("EDOM", 33),
        ("EEXIST", 17),
        ("EFAULT", 14),
        ("EFBIG", 27),
        ("EHOSTUNREACH", 110),
        ("EIDRM", 111),
        ("EILSEQ", 42),
        ("EINPROGRESS", 112),
        ("EINTR", 4),
        ("EINVAL", 22),
        ("EIO", 5),
        ("EISCONN", 113),
        ("EISDIR", 21),
        ("ELOOP", 114),
        ("EMFILE", 24),
        ("EMLINK", 31),
        ("EMSGSIZE", 115),
        ("ENAMETOOLONG", 38),
        ("ENETDOWN", 116),
        ("ENETRESET", 117),
        ("ENETUNREACH", 118),
        ("ENFILE", 23),
        ("ENOBUFS", 119),
        ("ENODATA", 120),
        ("ENODEV", 19),
        ("ENOENT", 2),
        ("ENOEXEC", 8),
        ("ENOLCK", 39),
        ("ENOLINK", 121),
        ("ENOMEM", 12),
        ("ENOMSG", 122),
        ("ENOPROTOOPT", 123),
        ("ENOSPC", 28),
        ("ENOSR", 124),
        ("ENOSTR", 125),
        ("ENOSYS", 40),
        ("ENOTCONN", 126),
        ("ENOTDIR", 20),
        ("ENOTEMPTY", 41),
        ("ENOTSOCK", 128),
        ("ENOTSUP", 129),
        ("ENOTTY", 25),
        ("ENXIO", 6),
        ("EOPNOTSUPP", 130),
        ("EOVERFLOW", 132),
        ("EPERM", 1),
        ("EPIPE", 32),
        ("EPROTO", 134),
        ("EPROTONOSUPPORT", 135),
        ("EPROTOTYPE", 136),
        ("ERANGE", 34),
        ("EROFS", 30),
        ("ESPIPE", 29),
        ("ESRCH", 3),
        ("ETIME", 137),
        ("ETIMEDOUT", 138),
        ("ETXTBSY", 139),
        ("EWOULDBLOCK", 140),
        ("EXDEV", 18),
    ]
}

/// Returns the table of the signals of the system.
#[cfg(unix)]
fn signal_table() -> Table {
    macro_rules! signal_list {
        ($($name:ident),* $(,)?) => {
            vec![$((stringify!($name), i64::from(libc::$name))),*]
        };
    }
    #[allow(
        unused_mut,
        reason = "the platform specific signals are appended below"
    )]
    let mut table: Table = signal_list!(
        SIGHUP, SIGINT, SIGQUIT, SIGILL, SIGTRAP, SIGABRT, SIGBUS, SIGFPE, SIGKILL, SIGUSR1,
        SIGSEGV, SIGUSR2, SIGPIPE, SIGALRM, SIGTERM, SIGCHLD, SIGCONT, SIGSTOP, SIGTSTP, SIGTTIN,
        SIGTTOU, SIGURG, SIGXCPU, SIGXFSZ, SIGVTALRM, SIGPROF, SIGWINCH, SIGIO, SIGSYS,
    );
    table.push(("SIGIOT", i64::from(libc::SIGABRT)));
    #[cfg(target_os = "linux")]
    {
        table.push(("SIGPOLL", i64::from(libc::SIGPOLL)));
        table.push(("SIGPWR", i64::from(libc::SIGPWR)));
        table.push(("SIGSTKFLT", i64::from(libc::SIGSTKFLT)));
    }
    #[cfg(target_os = "macos")]
    table.push(("SIGINFO", i64::from(libc::SIGINFO)));
    table
}

/// Returns the table of the signals for the platform.
#[cfg(windows)]
fn signal_table() -> Table {
    vec![
        ("SIGHUP", 1),
        ("SIGINT", 2),
        ("SIGILL", 4),
        ("SIGABRT", 22),
        ("SIGFPE", 8),
        ("SIGKILL", 9),
        ("SIGSEGV", 11),
        ("SIGTERM", 15),
        ("SIGBREAK", 21),
        ("SIGWINCH", 28),
    ]
}

/// Returns the table of the constants of the file system.
#[cfg(unix)]
fn fs_table() -> Table {
    #[allow(unused_mut, reason = "the platform specific flags are appended below")]
    let mut table: Table = vec![
        ("UV_FS_SYMLINK_DIR", 1),
        ("UV_FS_SYMLINK_JUNCTION", 2),
        ("O_RDONLY", i64::from(libc::O_RDONLY)),
        ("O_WRONLY", i64::from(libc::O_WRONLY)),
        ("O_RDWR", i64::from(libc::O_RDWR)),
        ("UV_DIRENT_UNKNOWN", 0),
        ("UV_DIRENT_FILE", 1),
        ("UV_DIRENT_DIR", 2),
        ("UV_DIRENT_LINK", 3),
        ("UV_DIRENT_FIFO", 4),
        ("UV_DIRENT_SOCKET", 5),
        ("UV_DIRENT_CHAR", 6),
        ("UV_DIRENT_BLOCK", 7),
        ("EXTENSIONLESS_FORMAT_JAVASCRIPT", 0),
        ("EXTENSIONLESS_FORMAT_WASM", 1),
        ("S_IFMT", i64::from(libc::S_IFMT)),
        ("S_IFREG", i64::from(libc::S_IFREG)),
        ("S_IFDIR", i64::from(libc::S_IFDIR)),
        ("S_IFCHR", i64::from(libc::S_IFCHR)),
        ("S_IFBLK", i64::from(libc::S_IFBLK)),
        ("S_IFIFO", i64::from(libc::S_IFIFO)),
        ("S_IFLNK", i64::from(libc::S_IFLNK)),
        ("S_IFSOCK", i64::from(libc::S_IFSOCK)),
        ("O_CREAT", i64::from(libc::O_CREAT)),
        ("O_EXCL", i64::from(libc::O_EXCL)),
        ("UV_FS_O_FILEMAP", 0),
        ("O_NOCTTY", i64::from(libc::O_NOCTTY)),
        ("O_TRUNC", i64::from(libc::O_TRUNC)),
        ("O_APPEND", i64::from(libc::O_APPEND)),
        ("O_DIRECTORY", i64::from(libc::O_DIRECTORY)),
        ("O_NOFOLLOW", i64::from(libc::O_NOFOLLOW)),
        ("O_SYNC", i64::from(libc::O_SYNC)),
        ("O_DSYNC", i64::from(libc::O_DSYNC)),
        ("O_NONBLOCK", i64::from(libc::O_NONBLOCK)),
        ("S_IRWXU", i64::from(libc::S_IRWXU)),
        ("S_IRUSR", i64::from(libc::S_IRUSR)),
        ("S_IWUSR", i64::from(libc::S_IWUSR)),
        ("S_IXUSR", i64::from(libc::S_IXUSR)),
        ("S_IRWXG", i64::from(libc::S_IRWXG)),
        ("S_IRGRP", i64::from(libc::S_IRGRP)),
        ("S_IWGRP", i64::from(libc::S_IWGRP)),
        ("S_IXGRP", i64::from(libc::S_IXGRP)),
        ("S_IRWXO", i64::from(libc::S_IRWXO)),
        ("S_IROTH", i64::from(libc::S_IROTH)),
        ("S_IWOTH", i64::from(libc::S_IWOTH)),
        ("S_IXOTH", i64::from(libc::S_IXOTH)),
        ("F_OK", 0),
        ("R_OK", 4),
        ("W_OK", 2),
        ("X_OK", 1),
        ("UV_FS_COPYFILE_EXCL", 1),
        ("COPYFILE_EXCL", 1),
        ("UV_FS_COPYFILE_FICLONE", 2),
        ("COPYFILE_FICLONE", 2),
        ("UV_FS_COPYFILE_FICLONE_FORCE", 4),
        ("COPYFILE_FICLONE_FORCE", 4),
    ];
    #[cfg(target_os = "linux")]
    {
        table.push(("O_NOATIME", i64::from(libc::O_NOATIME)));
        table.push(("O_DIRECT", i64::from(libc::O_DIRECT)));
    }
    #[cfg(target_os = "macos")]
    table.push(("O_SYMLINK", i64::from(libc::O_SYMLINK)));
    table
}

/// Returns the table of the constants of the file system for the platform.
#[cfg(windows)]
fn fs_table() -> Table {
    vec![
        ("UV_FS_SYMLINK_DIR", 1),
        ("UV_FS_SYMLINK_JUNCTION", 2),
        ("O_RDONLY", 0),
        ("O_WRONLY", 1),
        ("O_RDWR", 2),
        ("UV_DIRENT_UNKNOWN", 0),
        ("UV_DIRENT_FILE", 1),
        ("UV_DIRENT_DIR", 2),
        ("UV_DIRENT_LINK", 3),
        ("UV_DIRENT_FIFO", 4),
        ("UV_DIRENT_SOCKET", 5),
        ("UV_DIRENT_CHAR", 6),
        ("UV_DIRENT_BLOCK", 7),
        ("EXTENSIONLESS_FORMAT_JAVASCRIPT", 0),
        ("EXTENSIONLESS_FORMAT_WASM", 1),
        ("S_IFMT", 61440),
        ("S_IFREG", 32768),
        ("S_IFDIR", 16384),
        ("S_IFCHR", 8192),
        ("S_IFLNK", 40960),
        ("O_CREAT", 256),
        ("O_EXCL", 1024),
        ("UV_FS_O_FILEMAP", 536870912),
        ("O_TRUNC", 512),
        ("O_APPEND", 8),
        ("S_IRUSR", 256),
        ("S_IWUSR", 128),
        ("F_OK", 0),
        ("R_OK", 4),
        ("W_OK", 2),
        ("X_OK", 1),
        ("UV_FS_COPYFILE_EXCL", 1),
        ("COPYFILE_EXCL", 1),
        ("UV_FS_COPYFILE_FICLONE", 2),
        ("COPYFILE_FICLONE", 2),
        ("UV_FS_COPYFILE_FICLONE_FORCE", 4),
        ("COPYFILE_FICLONE_FORCE", 4),
    ]
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
