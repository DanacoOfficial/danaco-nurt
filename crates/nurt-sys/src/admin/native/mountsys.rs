// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sys::admin::native::mountsys
// Responsibility:   Mounts and unmounts through the system calls of the kernel and reads the mount table.
// Dependencies:     libc, nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Mounts and unmounts through the system calls of the kernel and reads the
//! mount table.
//!
//! A new mount goes through `fsopen(2)`, `fsconfig(2)`, `fsmount(2)` and
//! `move_mount(2)`; when the kernel has no such calls, or refuses the
//! sequence for a file system that does not use the new interface, the
//! classic `mount(2)` takes over. Bind mounts and remounts use `mount(2)`.
//! A unmount is `umount2(2)`.
//!
//! The program `mount` keeps the cases that it resolves with help of the
//! system: a file system type that is not given, a mount helper
//! (`/sbin/mount.nfs`, `mount.cifs`, `mount.fuse`), a file that needs a loop
//! device and the propagation options.

use std::ffi::CString;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::path::{Path, PathBuf};

use libc::{c_char, c_long, c_ulong, c_void};
use nurt_contracts::error::{Error, ErrorCode};

use super::{MountRequest, NativeError, NativeResult};
use crate::admin::mounts::MountState;

const MS_RDONLY: c_ulong = 1;
const MS_NOSUID: c_ulong = 2;
const MS_NODEV: c_ulong = 4;
const MS_NOEXEC: c_ulong = 8;
const MS_SYNCHRONOUS: c_ulong = 16;
const MS_REMOUNT: c_ulong = 32;
const MS_MANDLOCK: c_ulong = 64;
const MS_DIRSYNC: c_ulong = 128;
const MS_NOSYMFOLLOW: c_ulong = 256;
const MS_NOATIME: c_ulong = 1024;
const MS_NODIRATIME: c_ulong = 2048;
const MS_BIND: c_ulong = 4096;
const MS_MOVE: c_ulong = 8192;
const MS_REC: c_ulong = 16384;
const MS_SILENT: c_ulong = 32768;
const MS_RELATIME: c_ulong = 1 << 21;
const MS_STRICTATIME: c_ulong = 1 << 24;
const MS_LAZYTIME: c_ulong = 1 << 25;

const MOUNT_ATTR_RDONLY: c_long = 0x1;
const MOUNT_ATTR_NOSUID: c_long = 0x2;
const MOUNT_ATTR_NODEV: c_long = 0x4;
const MOUNT_ATTR_NOEXEC: c_long = 0x8;
const MOUNT_ATTR_NOATIME: c_long = 0x10;
const MOUNT_ATTR_STRICTATIME: c_long = 0x20;
const MOUNT_ATTR_NODIRATIME: c_long = 0x80;

const FSOPEN_CLOEXEC: c_long = 1;
const FSCONFIG_SET_FLAG: c_long = 0;
const FSCONFIG_SET_STRING: c_long = 1;
const FSCONFIG_CMD_CREATE: c_long = 6;
const FSMOUNT_CLOEXEC: c_long = 1;
const MOVE_MOUNT_F_EMPTY_PATH: c_long = 4;
const AT_FDCWD: c_long = -100;
const NO_AUX: c_long = 0;

/// Directories where `mount(8)` looks for the helper of a file system type.
const HELPER_DIRECTORIES: [&str; 6] = [
    "/sbin",
    "/usr/sbin",
    "/sbin/fs.d",
    "/sbin/fs",
    "/etc/fs",
    "/etc",
];

/// Mount table of the process.
pub(super) const MOUNTINFO: &str = "/proc/self/mountinfo";

/// An option that sets or clears a flag of the mount: name, flag, and whether
/// the option sets it.
const FLAG_OPTIONS: &[(&str, c_ulong, bool)] = &[
    ("ro", MS_RDONLY, true),
    ("rw", MS_RDONLY, false),
    ("nosuid", MS_NOSUID, true),
    ("suid", MS_NOSUID, false),
    ("nodev", MS_NODEV, true),
    ("dev", MS_NODEV, false),
    ("noexec", MS_NOEXEC, true),
    ("exec", MS_NOEXEC, false),
    ("sync", MS_SYNCHRONOUS, true),
    ("async", MS_SYNCHRONOUS, false),
    ("dirsync", MS_DIRSYNC, true),
    ("mand", MS_MANDLOCK, true),
    ("nomand", MS_MANDLOCK, false),
    ("noatime", MS_NOATIME, true),
    ("atime", MS_NOATIME, false),
    ("nodiratime", MS_NODIRATIME, true),
    ("diratime", MS_NODIRATIME, false),
    ("relatime", MS_RELATIME, true),
    ("norelatime", MS_RELATIME, false),
    ("strictatime", MS_STRICTATIME, true),
    ("nostrictatime", MS_STRICTATIME, false),
    ("lazytime", MS_LAZYTIME, true),
    ("nolazytime", MS_LAZYTIME, false),
    ("silent", MS_SILENT, true),
    ("loud", MS_SILENT, false),
    ("remount", MS_REMOUNT, true),
    ("bind", MS_BIND, true),
    ("rbind", MS_BIND | MS_REC, true),
    ("move", MS_MOVE, true),
    ("nosymfollow", MS_NOSYMFOLLOW, true),
    ("symfollow", MS_NOSYMFOLLOW, false),
];

/// Options that only `mount(8)` itself and `/etc/fstab` use.
fn is_userspace_option(name: &str) -> bool {
    matches!(
        name,
        "defaults"
            | "auto"
            | "noauto"
            | "nofail"
            | "user"
            | "nouser"
            | "users"
            | "owner"
            | "group"
            | "_netdev"
    ) || name.starts_with("x-")
        || name.starts_with("X-")
        || name.starts_with("comment=")
}

/// The reason why the program has to mount for option `name`, when it has.
fn needs_program(name: &str) -> Option<String> {
    let key = name.split('=').next().unwrap_or(name);
    match key {
        "loop" | "offset" | "sizelimit" | "encryption" => {
            Some("the option `loop` needs a loop device".to_owned())
        }
        "private" | "rprivate" | "shared" | "rshared" | "slave" | "rslave" | "unbindable"
        | "runbindable" => Some("mount propagation is set by the program".to_owned()),
        _ => None,
    }
}

/// The options of a mount split into flags and file system data.
///
/// An option that clears a flag (`rw`, `suid`, `atime`) removes it from
/// `set`: the kernel takes the flags that stay on, so a flag that is absent
/// is off.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Options {
    /// Flags that the options set.
    pub set: c_ulong,
    /// Options for the file system, one per element.
    pub data: Vec<String>,
}

/// Splits `options`; `Err` is the reason why the program has to mount.
pub(super) fn parse_options(options: &[String]) -> Result<Options, String> {
    let mut parsed = Options::default();
    for option in options {
        let name = option.as_str();
        if let Some(&(_, flag, sets)) = FLAG_OPTIONS.iter().find(|(known, _, _)| *known == name) {
            if sets {
                parsed.set |= flag;
            } else {
                parsed.set &= !flag;
            }
        } else if is_userspace_option(name) {
            continue;
        } else if let Some(reason) = needs_program(name) {
            return Err(reason);
        } else {
            parsed.data.push(name.to_owned());
        }
    }
    Ok(parsed)
}

/// The helper program of a file system type below one of `directories`.
///
/// `mount(8)` runs `mount.<type>`, and for a type with a subtype
/// (`fuse.sshfs`) also `mount.<type before the dot>`.
pub(super) fn helper_in(directories: &[&Path], fstype: &str) -> Option<PathBuf> {
    let mut names = vec![format!("mount.{fstype}")];
    if let Some((family, _)) = fstype.split_once('.') {
        names.push(format!("mount.{family}"));
    }
    directories
        .iter()
        .flat_map(|directory| names.iter().map(move |name| directory.join(name)))
        .find(|candidate| candidate.is_file())
}

/// Returns the helper program of the file system type, if one exists.
fn helper_of(fstype: &str) -> Option<PathBuf> {
    let directories: Vec<&Path> = HELPER_DIRECTORIES.iter().map(Path::new).collect();
    helper_in(&directories, fstype)
}

/// Escaped form of a label as `udev` writes it in `/dev/disk/by-label`.
fn udev_escape(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"#+-.:=@_".contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("\\x{byte:02x}"));
        }
    }
    out
}

/// The paths that can name the device of `source`: `UUID=`, `LABEL=`,
/// `PARTUUID=` and `PARTLABEL=` are looked up below `/dev/disk`, first as
/// written and then in lower case.
pub(super) fn device_paths(source: &str) -> Option<Vec<String>> {
    let (kind, value) = source.split_once('=')?;
    let directory = match kind {
        "UUID" => "by-uuid",
        "LABEL" => "by-label",
        "PARTUUID" => "by-partuuid",
        "PARTLABEL" => "by-partlabel",
        _ => return None,
    };
    let value = value.trim_matches(|c: char| c == '"' || c == '\'');
    let mut names = vec![if kind.ends_with("LABEL") {
        udev_escape(value)
    } else {
        value.to_owned()
    }];
    if !kind.ends_with("LABEL") && value.to_lowercase() != value {
        names.push(value.to_lowercase());
    }
    Some(
        names
            .into_iter()
            .map(|name| format!("/dev/disk/{directory}/{name}"))
            .collect(),
    )
}

/// The source as the kernel takes it; `Err` is the reason why the program
/// has to mount.
fn resolve_source(source: &str, bind: bool) -> Result<String, String> {
    if let Some(paths) = device_paths(source) {
        return paths
            .into_iter()
            .find(|path| Path::new(path).exists())
            .ok_or_else(|| format!("`{source}` is not listed below /dev/disk"));
    }
    if !bind && Path::new(source).is_file() {
        return Err("a regular file is mounted through a loop device".to_owned());
    }
    Ok(source.to_owned())
}

/// Converts the text to a C string.
fn cstring(text: &str) -> Result<CString, NativeError> {
    CString::new(text).map_err(|_| {
        NativeError::Failed(Error::new(
            ErrorCode::InvalidValue,
            format!("`{}` holds a NUL character", text.replace('\0', "")),
        ))
    })
}

/// The error of a system call that failed with `error`.
fn syscall_error(what: &str, error: &std::io::Error) -> NativeError {
    match error.raw_os_error() {
        Some(libc::EPERM | libc::EACCES) => NativeError::denied(format!("{what}: {error}")),
        Some(libc::ENOSYS) => NativeError::unavailable(format!("{what}: {error}")),
        _ => NativeError::Failed(Error::new(
            ErrorCode::StageFailed,
            format!("{what}: {error}"),
        )),
    }
}

/// Mounts `request`.
pub(super) fn mount(request: &MountRequest) -> NativeResult<()> {
    let options = parse_options(&request.options).map_err(NativeError::Unavailable)?;
    let attached = options.set & (MS_BIND | MS_REMOUNT | MS_MOVE) != 0;
    if request.fstype.is_empty() && !attached {
        return Err(NativeError::unavailable(
            "the file system type is not given and the program detects it",
        ));
    }
    if !request.fstype.is_empty()
        && let Some(helper) = helper_of(&request.fstype)
    {
        return Err(NativeError::unavailable(format!(
            "`{}` is the mount helper of `{}`",
            helper.display(),
            request.fstype
        )));
    }
    let source = resolve_source(&request.source, attached).map_err(NativeError::Unavailable)?;
    if !attached {
        match mount_new(&source, &request.target, &request.fstype, &options) {
            Ok(()) => return Ok(()),
            Err(ApiError::Denied(message)) => return Err(NativeError::Denied(message)),
            Err(ApiError::Unsupported | ApiError::Failed(_)) => {}
        }
    }
    mount_classic(&source, request, &options)
}

/// Mounts the file system with the classic call.
fn mount_classic(source: &str, request: &MountRequest, options: &Options) -> NativeResult<()> {
    let source_c = cstring(source)?;
    let target_c = cstring(&request.target)?;
    let fstype_c = if request.fstype.is_empty() {
        None
    } else {
        Some(cstring(&request.fstype)?)
    };
    let data = options.data.join(",");
    let data_c = if data.is_empty() {
        None
    } else {
        Some(cstring(&data)?)
    };
    let fstype_ptr: *const c_char = fstype_c
        .as_ref()
        .map_or(std::ptr::null(), |text| text.as_ptr());
    let data_ptr: *const c_void = data_c
        .as_ref()
        .map_or(std::ptr::null(), |text| text.as_ptr().cast::<c_void>());
    // SAFETY: every pointer is null or refers to a NUL-terminated string that
    // lives until the call returns; `mount` only reads through them.
    let code = unsafe {
        libc::mount(
            source_c.as_ptr(),
            target_c.as_ptr(),
            fstype_ptr,
            options.set,
            data_ptr,
        )
    };
    if code == 0 {
        return Ok(());
    }
    Err(syscall_error(
        &format!("mount of `{source}` at `{}` failed", request.target),
        &std::io::Error::last_os_error(),
    ))
}

/// Why the new mount interface did not mount.
#[derive(Debug)]
enum ApiError {
    /// The kernel has no such call or does not use it for the file system.
    Unsupported,
    /// The call lacks rights.
    Denied(String),
    /// The sequence failed; the message holds the log of the kernel.
    Failed(String),
}

/// Result of one call of the new interface.
fn check(code: c_long, what: &str) -> Result<c_long, ApiError> {
    if code >= 0 {
        return Ok(code);
    }
    let error = std::io::Error::last_os_error();
    Err(match error.raw_os_error() {
        Some(libc::ENOSYS | libc::EINVAL) => ApiError::Unsupported,
        Some(libc::EPERM | libc::EACCES) => ApiError::Denied(format!("{what}: {error}")),
        _ => ApiError::Failed(format!("{what}: {error}")),
    })
}

/// Converts the text to a C string for the mount interface.
fn api_text(text: &str) -> Result<CString, ApiError> {
    CString::new(text).map_err(|_| ApiError::Failed("a NUL character in the options".to_owned()))
}

/// Sets a flag of the context of the mount.
fn config_flag(context: &OwnedFd, key: &str) -> Result<(), ApiError> {
    let key_c = api_text(key)?;
    // SAFETY: `key_c` is a NUL-terminated string that outlives the call; the
    // command `FSCONFIG_SET_FLAG` takes a null value and an auxiliary 0.
    let code = unsafe {
        libc::syscall(
            libc::SYS_fsconfig,
            c_long::from(context.as_raw_fd()),
            FSCONFIG_SET_FLAG,
            key_c.as_ptr(),
            std::ptr::null::<c_void>(),
            NO_AUX,
        )
    };
    check(code, &format!("fsconfig of `{key}`")).map(drop)
}

/// Sets a string parameter of the context of the mount.
fn config_string(context: &OwnedFd, key: &str, value: &str) -> Result<(), ApiError> {
    let key_c = api_text(key)?;
    let value_c = api_text(value)?;
    // SAFETY: both pointers refer to NUL-terminated strings that outlive the
    // call; the command `FSCONFIG_SET_STRING` reads them as strings.
    let code = unsafe {
        libc::syscall(
            libc::SYS_fsconfig,
            c_long::from(context.as_raw_fd()),
            FSCONFIG_SET_STRING,
            key_c.as_ptr(),
            value_c.as_ptr(),
            NO_AUX,
        )
    };
    check(code, &format!("fsconfig of `{key}`")).map(drop)
}

/// Creates the file system of the context.
fn config_create(context: &OwnedFd) -> Result<(), ApiError> {
    // SAFETY: the command `FSCONFIG_CMD_CREATE` takes no key and no value.
    let code = unsafe {
        libc::syscall(
            libc::SYS_fsconfig,
            c_long::from(context.as_raw_fd()),
            FSCONFIG_CMD_CREATE,
            std::ptr::null::<c_char>(),
            std::ptr::null::<c_void>(),
            NO_AUX,
        )
    };
    check(code, "creation of the superblock").map(drop)
}

/// Messages of the kernel about the file system context: the lines that start
/// with `e `, `w ` or `i `.
fn context_log(context: &OwnedFd) -> String {
    let mut buffer = [0u8; 1024];
    // SAFETY: `buffer` is writable for its whole length, which is the size
    // passed to `read`.
    let count = unsafe {
        libc::read(
            context.as_raw_fd(),
            buffer.as_mut_ptr().cast::<c_void>(),
            buffer.len(),
        )
    };
    let Ok(count) = usize::try_from(count) else {
        return String::new();
    };
    String::from_utf8_lossy(buffer.get(..count).unwrap_or_default())
        .lines()
        .filter_map(|line| line.get(2..).filter(|_| line.get(1..2) == Some(" ")))
        .collect::<Vec<_>>()
        .join("; ")
}

/// The attributes of the new mount for the flags that `options` set.
fn attributes_of(set: c_ulong) -> c_long {
    [
        (MS_RDONLY, MOUNT_ATTR_RDONLY),
        (MS_NOSUID, MOUNT_ATTR_NOSUID),
        (MS_NODEV, MOUNT_ATTR_NODEV),
        (MS_NOEXEC, MOUNT_ATTR_NOEXEC),
        (MS_NOATIME, MOUNT_ATTR_NOATIME),
        (MS_STRICTATIME, MOUNT_ATTR_STRICTATIME),
        (MS_NODIRATIME, MOUNT_ATTR_NODIRATIME),
    ]
    .iter()
    .filter(|(flag, _)| set & flag != 0)
    .fold(0, |attributes, (_, attribute)| attributes | attribute)
}

/// Flags that belong to the superblock and reach the file system as flags.
fn superblock_flags(set: c_ulong) -> Vec<&'static str> {
    [
        (MS_RDONLY, "ro"),
        (MS_SYNCHRONOUS, "sync"),
        (MS_DIRSYNC, "dirsync"),
        (MS_MANDLOCK, "mand"),
        (MS_LAZYTIME, "lazytime"),
    ]
    .iter()
    .filter(|(flag, _)| set & flag != 0)
    .map(|(_, name)| *name)
    .collect()
}

/// Configures the context with the source and the options.
fn configure(context: &OwnedFd, source: &str, options: &Options) -> Result<(), ApiError> {
    if !source.is_empty() {
        config_string(context, "source", source)?;
    }
    for flag in superblock_flags(options.set) {
        config_flag(context, flag)?;
    }
    for option in &options.data {
        match option.split_once('=') {
            Some((key, value)) => config_string(context, key, value)?,
            None => config_flag(context, option)?,
        }
    }
    config_create(context)
}

/// Attaches the mounted file system to the target.
fn attach(context: &OwnedFd, target: &str, options: &Options) -> Result<(), ApiError> {
    // SAFETY: `fsmount` takes the descriptor of a configured context and two
    // flag words; it returns a descriptor or -1.
    let raw = unsafe {
        libc::syscall(
            libc::SYS_fsmount,
            c_long::from(context.as_raw_fd()),
            FSMOUNT_CLOEXEC,
            attributes_of(options.set),
        )
    };
    let raw = check(raw, "fsmount")?;
    let Ok(descriptor) = i32::try_from(raw) else {
        return Err(ApiError::Failed(
            "fsmount returned a bad descriptor".to_owned(),
        ));
    };
    // SAFETY: the kernel returned a new descriptor that nothing else owns.
    let mount = unsafe { OwnedFd::from_raw_fd(descriptor) };
    let target_c = api_text(target)?;
    let empty = api_text("")?;
    // SAFETY: both paths are NUL-terminated strings that outlive the call; the
    // flag `MOVE_MOUNT_F_EMPTY_PATH` makes the first path name the descriptor.
    let code = unsafe {
        libc::syscall(
            libc::SYS_move_mount,
            c_long::from(mount.as_raw_fd()),
            empty.as_ptr(),
            AT_FDCWD,
            target_c.as_ptr(),
            MOVE_MOUNT_F_EMPTY_PATH,
        )
    };
    check(code, &format!("move_mount to `{target}`")).map(drop)
}

/// Mounts through `fsopen(2)`, `fsconfig(2)`, `fsmount(2)` and
/// `move_mount(2)`.
fn mount_new(source: &str, target: &str, fstype: &str, options: &Options) -> Result<(), ApiError> {
    let fstype_c = api_text(fstype)?;
    // SAFETY: `fsopen` takes a NUL-terminated file system name that outlives
    // the call and a flag word; it returns a descriptor or -1.
    let raw = unsafe { libc::syscall(libc::SYS_fsopen, fstype_c.as_ptr(), FSOPEN_CLOEXEC) };
    let raw = check(raw, &format!("fsopen of `{fstype}`"))?;
    let Ok(descriptor) = i32::try_from(raw) else {
        return Err(ApiError::Failed(
            "fsopen returned a bad descriptor".to_owned(),
        ));
    };
    // SAFETY: the kernel returned a new descriptor that nothing else owns.
    let context = unsafe { OwnedFd::from_raw_fd(descriptor) };
    let outcome =
        configure(&context, source, options).and_then(|()| attach(&context, target, options));
    match outcome {
        Err(ApiError::Failed(message)) => {
            let log = context_log(&context);
            Err(ApiError::Failed(if log.is_empty() {
                message
            } else {
                format!("{message} ({log})")
            }))
        }
        other => other,
    }
}

/// Unmounts `target`.
pub(super) fn unmount(target: &str) -> NativeResult<()> {
    let target_c = cstring(target)?;
    // SAFETY: `target_c` is a NUL-terminated string that outlives the call.
    let code = unsafe { libc::umount2(target_c.as_ptr(), 0) };
    if code == 0 {
        return Ok(());
    }
    Err(syscall_error(
        &format!("unmount of `{target}` failed"),
        &std::io::Error::last_os_error(),
    ))
}

/// The text of an octal escape such as `\040` in a field of the mount table.
fn unescape(field: &str) -> String {
    let bytes = field.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        let octal = bytes
            .get(at + 1..at + 4)
            .filter(|digits| byte == b'\\' && digits.iter().all(|d| (b'0'..=b'7').contains(d)));
        if let Some(digits) = octal {
            let value = digits
                .iter()
                .fold(0u32, |sum, digit| sum * 8 + u32::from(digit - b'0'));
            out.push(u8::try_from(value & 0xff).unwrap_or(b'?'));
            at += 4;
        } else {
            out.push(byte);
            at += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The options of the mount, then those of the superblock, each once.
fn merged_options(mount: &str, superblock: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for option in mount.split(',').chain(superblock.split(',')) {
        if !option.is_empty() && !out.iter().any(|known| known == option) {
            out.push(option.to_owned());
        }
    }
    out
}

/// The mount at `target` in the text of `/proc/self/mountinfo`; the last line
/// for the mount point wins, as the topmost mount does.
pub(super) fn parse_mountinfo(text: &str, target: &str) -> Option<MountState> {
    text.lines()
        .filter_map(|line| mount_of_line(line, target))
        .next_back()
}

/// Returns the state of the mount that a line of the table describes.
fn mount_of_line(line: &str, target: &str) -> Option<MountState> {
    let fields: Vec<&str> = line.split(' ').collect();
    let dash = fields.iter().position(|field| *field == "-")?;
    let [_, _, _, root_field, mount_point, mount_options, ..] = fields.as_slice() else {
        return None;
    };
    if dash < 6 || unescape(mount_point) != target {
        return None;
    }
    let fstype = (*fields.get(dash + 1)?).to_owned();
    let source = unescape(fields.get(dash + 2)?);
    let superblock = fields.get(dash + 3).copied().unwrap_or_default();
    let root = unescape(root_field);
    let device = if root == "/" {
        source
    } else {
        format!("{source}[{root}]")
    };
    Some(MountState {
        device,
        fstype,
        options: merged_options(mount_options, superblock),
        persistent: false,
    })
}

/// The mount at `target`, read from the mount table of the process.
pub(super) fn state(table: &Path, target: &str) -> NativeResult<Option<MountState>> {
    let text = match std::fs::read_to_string(table) {
        Ok(text) => text,
        Err(error) => {
            return Err(NativeError::unavailable(format!(
                "cannot read `{}`: {error}",
                table.display()
            )));
        }
    };
    let canonical = std::fs::canonicalize(target)
        .ok()
        .and_then(|path| path.to_str().map(str::to_owned))
        .unwrap_or_else(|| target.trim_end_matches('/').to_owned());
    Ok(parse_mountinfo(&text, &canonical))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &str = "\
22 28 0:21 / /proc rw,nosuid,nodev,noexec,relatime shared:13 - proc proc rw
36 28 8:1 / / rw,relatime shared:1 - ext4 /dev/sda1 rw,errors=remount-ro
40 36 8:17 / /srv/data\\040disk rw,noatime - xfs /dev/sdb1 rw,attr2,inode64
41 36 8:17 /sub /mnt/bind rw,noatime - xfs /dev/sdb1 rw,attr2,inode64
42 36 0:40 / /mnt/stack rw - tmpfs tmpfs rw
43 36 0:41 / /mnt/stack rw,nosuid - tmpfs second rw,size=1k
";

    /// Converts the items to owned texts for the tests.
    fn texts(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_owned()).collect()
    }

    /// Covers the case: options split into flags and data.
    #[test]
    fn options_split_into_flags_and_data() {
        let parsed = parse_options(&texts(&[
            "ro",
            "noatime",
            "nosuid",
            "uid=1000",
            "umask=022",
        ]))
        .expect("options");
        assert_eq!(parsed.set, MS_RDONLY | MS_NOATIME | MS_NOSUID);
        assert_eq!(parsed.data, texts(&["uid=1000", "umask=022"]));
    }

    /// Covers the case: a later option overrides an earlier one.
    #[test]
    fn a_later_option_overrides_an_earlier_one() {
        let parsed = parse_options(&texts(&["ro", "rw"])).expect("options");
        assert_eq!(parsed.set & MS_RDONLY, 0);
        let parsed = parse_options(&texts(&["rw", "ro"])).expect("options");
        assert_eq!(parsed.set & MS_RDONLY, MS_RDONLY);
    }

    /// Covers the case: the options of fstab and mount are dropped.
    #[test]
    fn the_options_of_fstab_and_mount_are_dropped() {
        let parsed = parse_options(&texts(&[
            "defaults",
            "nofail",
            "x-systemd.automount",
            "_netdev",
            "user",
            "comment=remark",
        ]))
        .expect("options");
        assert_eq!(parsed, Options::default());
    }

    /// Covers the case: rbind sets bind and recursion.
    #[test]
    fn rbind_sets_bind_and_recursion() {
        let parsed = parse_options(&texts(&["rbind"])).expect("options");
        assert_eq!(parsed.set, MS_BIND | MS_REC);
    }

    /// Covers the case: loop and propagation go to the program.
    #[test]
    fn loop_and_propagation_go_to_the_program() {
        for option in [
            "loop",
            "loop=/dev/loop3",
            "offset=512",
            "rprivate",
            "shared",
        ] {
            let reason = parse_options(&texts(&[option])).expect_err(option);
            assert!(!reason.is_empty());
        }
    }

    /// Covers the case: attributes follow the flags.
    #[test]
    fn attributes_follow_the_flags() {
        assert_eq!(attributes_of(0), 0);
        assert_eq!(
            attributes_of(MS_RDONLY | MS_NOSUID | MS_NOATIME),
            MOUNT_ATTR_RDONLY | MOUNT_ATTR_NOSUID | MOUNT_ATTR_NOATIME
        );
        assert_eq!(superblock_flags(MS_RDONLY | MS_SYNCHRONOUS), ["ro", "sync"]);
        assert!(superblock_flags(MS_NOATIME).is_empty());
    }

    /// Covers the case: labels and uuids are looked up below dev disk.
    #[test]
    fn labels_and_uuids_are_looked_up_below_dev_disk() {
        assert_eq!(
            device_paths("UUID=3E6B-12AF"),
            Some(texts(&[
                "/dev/disk/by-uuid/3E6B-12AF",
                "/dev/disk/by-uuid/3e6b-12af"
            ]))
        );
        assert_eq!(
            device_paths("LABEL=backup disk"),
            Some(texts(&["/dev/disk/by-label/backup\\x20disk"]))
        );
        assert_eq!(
            device_paths("PARTUUID=\"abc-01\""),
            Some(texts(&["/dev/disk/by-partuuid/abc-01"]))
        );
        assert_eq!(device_paths("/dev/sdb1"), None);
        assert_eq!(device_paths("server:/export"), None);
    }

    /// Covers the case: a helper is found for the type and for its family.
    #[test]
    fn a_helper_is_found_for_the_type_and_for_its_family() {
        let dir = tempfile::tempdir().expect("temporary directory");
        std::fs::write(dir.path().join("mount.nfs"), "").expect("file");
        std::fs::write(dir.path().join("mount.fuse"), "").expect("file");
        let directories = [dir.path()];
        assert!(helper_in(&directories, "nfs").is_some());
        assert!(helper_in(&directories, "fuse.sshfs").is_some());
        assert!(helper_in(&directories, "ext4").is_none());
        assert!(helper_in(&directories, "xfs").is_none());
    }

    /// Covers the case: octal escapes of the mount table are decoded.
    #[test]
    fn octal_escapes_of_the_mount_table_are_decoded() {
        assert_eq!(unescape("/srv/data\\040disk"), "/srv/data disk");
        assert_eq!(unescape("a\\134b"), "a\\b");
        assert_eq!(unescape("plain"), "plain");
        assert_eq!(unescape("\\04"), "\\04");
    }

    /// Covers the case: the mount of a device is read.
    #[test]
    fn the_mount_of_a_device_is_read() {
        let state = parse_mountinfo(TABLE, "/").expect("the root mount");
        assert_eq!(state.device, "/dev/sda1");
        assert_eq!(state.fstype, "ext4");
        assert_eq!(
            state.options,
            texts(&["rw", "relatime", "errors=remount-ro"])
        );
        assert!(!state.persistent);
    }

    /// Covers the case: a mount point with a space is found.
    #[test]
    fn a_mount_point_with_a_space_is_found() {
        let state = parse_mountinfo(TABLE, "/srv/data disk").expect("mount");
        assert_eq!(state.device, "/dev/sdb1");
        assert_eq!(state.fstype, "xfs");
        assert_eq!(state.options, texts(&["rw", "noatime", "attr2", "inode64"]));
    }

    /// Covers the case: a bind of a subtree names its root.
    #[test]
    fn a_bind_of_a_subtree_names_its_root() {
        let state = parse_mountinfo(TABLE, "/mnt/bind").expect("mount");
        assert_eq!(state.device, "/dev/sdb1[/sub]");
    }

    /// Covers the case: the topmost mount of a mount point wins.
    #[test]
    fn the_topmost_mount_of_a_mount_point_wins() {
        let state = parse_mountinfo(TABLE, "/mnt/stack").expect("mount");
        assert_eq!(state.device, "second");
        assert_eq!(state.options, texts(&["rw", "nosuid", "size=1k"]));
    }

    /// Covers the case: a directory without a mount has no state.
    #[test]
    fn a_directory_without_a_mount_has_no_state() {
        assert_eq!(parse_mountinfo(TABLE, "/mnt/none"), None);
        assert_eq!(parse_mountinfo("garbage line", "/"), None);
        assert_eq!(parse_mountinfo("", "/"), None);
    }

    /// Covers the case: a missing table makes the interface unavailable.
    #[test]
    fn a_missing_table_makes_the_interface_unavailable() {
        let dir = tempfile::tempdir().expect("temporary directory");
        let error = state(&dir.path().join("absent"), "/").expect_err("an error");
        assert!(matches!(error, NativeError::Unavailable(_)), "{error:?}");
    }

    /// Covers the case: the state is read from a table file.
    #[test]
    fn the_state_is_read_from_a_table_file() {
        let dir = tempfile::tempdir().expect("temporary directory");
        let table = dir.path().join("mountinfo");
        std::fs::write(&table, TABLE).expect("file");
        let state = state(&table, "/").expect("table").expect("a mount");
        assert_eq!(state.fstype, "ext4");
    }

    /// Covers the case: a file system without a type goes to the program.
    #[test]
    fn a_file_system_without_a_type_goes_to_the_program() {
        let request = MountRequest {
            source: "/dev/sdb1".to_owned(),
            target: "/mnt/x".to_owned(),
            fstype: String::new(),
            options: Vec::new(),
        };
        let error = mount(&request).expect_err("an error");
        assert!(matches!(error, NativeError::Unavailable(_)), "{error:?}");
    }

    /// Covers the case: a loop option goes to the program.
    #[test]
    fn a_loop_option_goes_to_the_program() {
        let request = MountRequest {
            source: "/dev/sdb1".to_owned(),
            target: "/mnt/x".to_owned(),
            fstype: "ext4".to_owned(),
            options: texts(&["loop"]),
        };
        let error = mount(&request).expect_err("an error");
        assert!(matches!(error, NativeError::Unavailable(_)), "{error:?}");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
