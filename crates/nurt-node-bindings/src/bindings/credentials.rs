// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/credentials.rs
// Responsibility:   The internalBinding('credentials') binding: environment access and POSIX user and group identity.
// Dependencies:     nurt_js, libc, crate::environment, crate::errors, crate::uv
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `credentials` binding.
//!
//! On every platform: `safeGetenv(name)`, `getTempDir()` and
//! `implementsPosixCredentials`. On POSIX platforms the identity functions of
//! `src/node_credentials.cc` follow: `getuid`, `geteuid`, `getgid`, `getegid`,
//! `getgroups`, `setuid`, `seteuid`, `setgid`, `setegid`, `setgroups` and
//! `initgroups`. A setter takes a number or a name; an unknown name fails with
//! `ERR_UNKNOWN_CREDENTIAL`, a refusal of the system with the error name of the
//! system call (`EPERM`).

use nurt_js::{CallInfo, JsResult, Scope, ScopeExt, Value};

use crate::environment::Environment;

/// Defines the functions and the constant of the binding on the exports object.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    scope.set_method(exports, "safeGetenv", 1, safe_getenv)?;
    scope.set_method(exports, "getTempDir", 0, get_temp_dir)?;
    scope.set_bool(exports, "implementsPosixCredentials", cfg!(unix))?;
    #[cfg(unix)]
    posix::register(scope, exports)?;
    Ok(())
}

/// Returns the value of the environment variable, if it is safe to read.
fn safe_getenv(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let name = call.arg(scope, 0);
    let name = scope.to_rust_string(name)?;
    match std::env::var_os(&name) {
        Some(value) => scope.string(&value.to_string_lossy()),
        None => Ok(scope.undefined()),
    }
}

/// Returns the directory for temporary files.
fn get_temp_dir(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    let directory = std::env::temp_dir();
    let text = directory.to_string_lossy();
    let trimmed = if text.len() > 1 && (text.ends_with('/') || text.ends_with('\\')) {
        &text[..text.len() - 1]
    } else {
        &text[..]
    };
    scope.string(trimmed)
}

#[cfg(unix)]
mod posix {
    use std::ffi::CString;
    use std::io;

    use nurt_js::{CallInfo, ErrorKind, JsResult, Scope, ScopeExt, Thrown, Value, ValueKind};

    use crate::errors;
    use crate::uv;

    macro_rules! id_getter {
        ($name:ident, $call:path) => {
            #[allow(
                unsafe_code,
                reason = "the credential getters of libc take no arguments and cannot fail"
            )]
            fn $name(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
                // SAFETY: the function reads a credential of the calling process.
                let id = unsafe { $call() };
                Ok(scope.number(f64::from(id)))
            }
        };
    }

    id_getter!(get_uid, libc::getuid);
    id_getter!(get_euid, libc::geteuid);
    id_getter!(get_gid, libc::getgid);
    id_getter!(get_egid, libc::getegid);

    /// Registers the functions of the binding in the exports.
    pub(super) fn register(scope: &mut dyn Scope, exports: Value) -> JsResult<()> {
        scope.set_method(exports, "getuid", 0, get_uid)?;
        scope.set_method(exports, "geteuid", 0, get_euid)?;
        scope.set_method(exports, "getgid", 0, get_gid)?;
        scope.set_method(exports, "getegid", 0, get_egid)?;
        scope.set_method(exports, "getgroups", 0, get_groups)?;
        scope.set_method(exports, "setuid", 1, set_uid)?;
        scope.set_method(exports, "seteuid", 1, set_euid)?;
        scope.set_method(exports, "setgid", 1, set_gid)?;
        scope.set_method(exports, "setegid", 1, set_egid)?;
        scope.set_method(exports, "setgroups", 1, set_groups)?;
        scope.set_method(exports, "initgroups", 2, init_groups)?;
        Ok(())
    }

    /// Builds the error of a failed system call.
    fn system_failure(syscall: &str) -> Thrown {
        uv::UvException::from_io(&io::Error::last_os_error(), syscall).into_thrown()
    }

    /// Builds the error of an unknown user or group.
    fn unknown_credential(kind: &str, name: &str) -> Thrown {
        errors::node_error(
            ErrorKind::Error,
            "ERR_UNKNOWN_CREDENTIAL",
            format!("{kind} identifier does not exist: {name}"),
        )
    }

    #[allow(
        unsafe_code,
        reason = "getgroups(2) is called with a buffer whose length it is given"
    )]
    /// Returns the groups of the process.
    fn get_groups(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
        // SAFETY: a zero length asks for the count only; the pointer is null.
        let count = unsafe { libc::getgroups(0, std::ptr::null_mut()) };
        if count < 0 {
            return Err(system_failure("getgroups"));
        }
        let mut groups: Vec<libc::gid_t> = vec![0; usize::try_from(count).unwrap_or(0)];
        // SAFETY: the buffer holds `count` elements.
        let filled = unsafe { libc::getgroups(count, groups.as_mut_ptr()) };
        if filled < 0 {
            return Err(system_failure("getgroups"));
        }
        groups.truncate(usize::try_from(filled).unwrap_or(0));
        // SAFETY: getegid has no preconditions.
        let effective = unsafe { libc::getegid() };
        if !groups.contains(&effective) {
            groups.push(effective);
        }
        let mut values = Vec::with_capacity(groups.len());
        for group in groups {
            values.push(scope.number(f64::from(group)));
        }
        scope.new_array_from(&values)
    }

    /// Returns the identifier of the user with the name.
    #[allow(unsafe_code, reason = "getpwnam(3) takes a NUL-terminated name")]
    fn user_id(name: &str) -> Option<libc::uid_t> {
        let name = CString::new(name).ok()?;
        // SAFETY: the pointer is a valid NUL-terminated string; the result is read at once.
        let entry = unsafe { libc::getpwnam(name.as_ptr()) };
        if entry.is_null() {
            return None;
        }
        // SAFETY: a non-null result points to a valid passwd record.
        Some(unsafe { (*entry).pw_uid })
    }

    /// Returns the identifier of the group with the name.
    #[allow(unsafe_code, reason = "getgrnam(3) takes a NUL-terminated name")]
    fn group_id(name: &str) -> Option<libc::gid_t> {
        let name = CString::new(name).ok()?;
        // SAFETY: the pointer is a valid NUL-terminated string; the result is read at once.
        let entry = unsafe { libc::getgrnam(name.as_ptr()) };
        if entry.is_null() {
            return None;
        }
        // SAFETY: a non-null result points to a valid group record.
        Some(unsafe { (*entry).gr_gid })
    }

    /// Reads the identifier of the user or the group from the value.
    fn read_id(
        scope: &mut dyn Scope,
        value: Value,
        kind: &str,
        lookup: fn(&str) -> Option<u32>,
    ) -> JsResult<u32> {
        if scope.kind(value) == ValueKind::Number {
            let number = scope.as_number(value).unwrap_or(0.0);
            return Ok(num_traits::AsPrimitive::<u32>::as_(number));
        }
        let name = scope.to_rust_string(value)?;
        lookup(&name).ok_or_else(|| unknown_credential(kind, &name))
    }

    macro_rules! id_setter {
        ($name:ident, $syscall:literal, $kind:literal, $lookup:ident, $call:path) => {
            #[allow(
                unsafe_code,
                reason = "the credential setters of libc take one identifier"
            )]
            fn $name(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
                let argument = call.arg(scope, 0);
                let id = read_id(scope, argument, $kind, $lookup)?;
                // SAFETY: the call changes a credential of the process and has no memory arguments.
                let status = unsafe { $call(id) };
                if status != 0 {
                    return Err(system_failure($syscall));
                }
                Ok(scope.undefined())
            }
        };
    }

    id_setter!(set_uid, "setuid", "User", user_id, libc::setuid);
    id_setter!(set_euid, "seteuid", "User", user_id, libc::seteuid);
    id_setter!(set_gid, "setgid", "Group", group_id, libc::setgid);
    id_setter!(set_egid, "setegid", "Group", group_id, libc::setegid);

    #[allow(
        unsafe_code,
        reason = "setgroups(2) is called with a buffer and its length"
    )]
    /// Sets the groups of the process.
    fn set_groups(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
        let list = call.arg(scope, 0);
        if !scope.is_array(list) {
            return Err(errors::invalid_arg_type(scope, "groups", &["Array"], list));
        }
        let length = scope.array_length(list)?;
        let mut groups: Vec<libc::gid_t> = Vec::with_capacity(length as usize);
        for index in 0..length {
            let item = scope.get(list, nurt_js::PropertyKey::Index(index))?;
            groups.push(read_id(scope, item, "Group", group_id)?);
        }
        // SAFETY: the pointer and the length describe the vector.
        let status = unsafe { libc::setgroups(groups.len() as _, groups.as_ptr()) };
        if status != 0 {
            return Err(system_failure("setgroups"));
        }
        Ok(scope.undefined())
    }

    #[allow(
        unsafe_code,
        reason = "initgroups(3) takes a NUL-terminated user name and a group"
    )]
    /// Initializes the groups of the process for the user.
    fn init_groups(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
        let user = call.arg(scope, 0);
        let group = call.arg(scope, 1);
        let user_name = if scope.kind(user) == ValueKind::Number {
            let uid = num_traits::AsPrimitive::<u32>::as_(scope.as_number(user).unwrap_or(0.0));
            name_of_user(uid).ok_or_else(|| unknown_credential("User", &uid.to_string()))?
        } else {
            scope.to_rust_string(user)?
        };
        let group_id = read_id(scope, group, "Group", group_id)?;
        let c_name =
            CString::new(user_name.as_str()).map_err(|_| unknown_credential("User", &user_name))?;
        // SAFETY: the name is a valid NUL-terminated string.
        let status = unsafe { libc::initgroups(c_name.as_ptr(), group_id as _) };
        if status != 0 {
            return Err(system_failure("initgroups"));
        }
        Ok(scope.undefined())
    }

    /// Returns the name of the user with the identifier.
    #[allow(unsafe_code, reason = "getpwuid(3) takes a user identifier")]
    fn name_of_user(uid: u32) -> Option<String> {
        // SAFETY: the result is read at once and not kept.
        let entry = unsafe { libc::getpwuid(uid) };
        if entry.is_null() {
            return None;
        }
        // SAFETY: a non-null result points to a valid passwd record with a NUL-terminated name.
        let name = unsafe { std::ffi::CStr::from_ptr((*entry).pw_name) };
        Some(name.to_string_lossy().into_owned())
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
