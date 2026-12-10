// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-napi/src/types.rs
// Responsibility:   The C types, status codes and constants of js_native_api_types.h and node_api_types.h.
// Dependencies:     std
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The C types of Node-API.
//!
//! The names follow the C headers, so that the exported functions read as the
//! documentation of Node-API does. Opaque handles are pointers; the layer
//! encodes its own identifiers in them and never dereferences a handle that it
//! did not create.

#![allow(non_camel_case_types, reason = "the names are those of the C headers")]
#![allow(
    dead_code,
    reason = "the module mirrors the complete C headers, including codes that the layer does not return"
)]

use std::ffi::{c_char, c_int, c_uint, c_void};

use crate::env::Env;

/// Environment of an add-on (`napi_env`).
pub type napi_env = *mut Env;
/// A JavaScript value of the current frame (`napi_value`).
pub type napi_value = *mut c_void;
/// A persistent reference (`napi_ref`).
pub type napi_ref = *mut c_void;
/// A handle scope (`napi_handle_scope`).
pub type napi_handle_scope = *mut c_void;
/// An escapable handle scope (`napi_escapable_handle_scope`).
pub type napi_escapable_handle_scope = *mut c_void;
/// Arguments of a callback (`napi_callback_info`).
pub type napi_callback_info = *mut c_void;
/// A deferred promise (`napi_deferred`).
pub type napi_deferred = *mut c_void;
/// A unit of asynchronous work (`napi_async_work`).
pub type napi_async_work = *mut c_void;
/// A threadsafe function (`napi_threadsafe_function`).
pub type napi_threadsafe_function = *mut c_void;
/// An async context (`napi_async_context`).
pub type napi_async_context = *mut c_void;
/// A callback scope (`napi_callback_scope`).
pub type napi_callback_scope = *mut c_void;
/// An async cleanup hook handle (`napi_async_cleanup_hook_handle`).
pub type napi_async_cleanup_hook_handle = *mut c_void;

/// Status of a Node-API call (`napi_status`).
pub type napi_status = c_int;

/// The values of `napi_status`.
pub mod status {
    use super::napi_status;
    /// Success.
    pub const OK: napi_status = 0;
    /// An argument is invalid.
    pub const INVALID_ARG: napi_status = 1;
    /// An object was expected.
    pub const OBJECT_EXPECTED: napi_status = 2;
    /// A string was expected.
    pub const STRING_EXPECTED: napi_status = 3;
    /// A string or a symbol was expected.
    pub const NAME_EXPECTED: napi_status = 4;
    /// A function was expected.
    pub const FUNCTION_EXPECTED: napi_status = 5;
    /// A number was expected.
    pub const NUMBER_EXPECTED: napi_status = 6;
    /// A boolean was expected.
    pub const BOOLEAN_EXPECTED: napi_status = 7;
    /// An array was expected.
    pub const ARRAY_EXPECTED: napi_status = 8;
    /// Any other failure.
    pub const GENERIC_FAILURE: napi_status = 9;
    /// A JavaScript exception is pending.
    pub const PENDING_EXCEPTION: napi_status = 10;
    /// The work was cancelled.
    pub const CANCELLED: napi_status = 11;
    /// `napi_escape_handle` was called twice.
    pub const ESCAPE_CALLED_TWICE: napi_status = 12;
    /// Handle scopes were closed out of order.
    pub const HANDLE_SCOPE_MISMATCH: napi_status = 13;
    /// Callback scopes were closed out of order.
    pub const CALLBACK_SCOPE_MISMATCH: napi_status = 14;
    /// The queue of a threadsafe function is full.
    pub const QUEUE_FULL: napi_status = 15;
    /// The threadsafe function is closing.
    pub const CLOSING: napi_status = 16;
    /// A bigint was expected.
    pub const BIGINT_EXPECTED: napi_status = 17;
    /// A date was expected.
    pub const DATE_EXPECTED: napi_status = 18;
    /// An `ArrayBuffer` was expected.
    pub const ARRAYBUFFER_EXPECTED: napi_status = 19;
    /// A detachable `ArrayBuffer` was expected.
    pub const DETACHABLE_ARRAYBUFFER_EXPECTED: napi_status = 20;
    /// The call would deadlock.
    pub const WOULD_DEADLOCK: napi_status = 21;
    /// External buffers are not allowed.
    pub const NO_EXTERNAL_BUFFERS_ALLOWED: napi_status = 22;
    /// JavaScript cannot run at this point.
    pub const CANNOT_RUN_JS: napi_status = 23;
}

/// Messages of `napi_get_last_error_info`, indexed by status, as Node reports them.
pub const STATUS_MESSAGES: [&[u8]; 24] = [
    b"\0",
    b"Invalid argument\0",
    b"An object was expected\0",
    b"A string was expected\0",
    b"A string or symbol was expected\0",
    b"A function was expected\0",
    b"A number was expected\0",
    b"A boolean was expected\0",
    b"An array was expected\0",
    b"Unknown failure\0",
    b"An exception is pending\0",
    b"The async work item was cancelled\0",
    b"napi_escape_handle already called on scope\0",
    b"Invalid handle scope usage\0",
    b"Invalid callback scope usage\0",
    b"Thread-safe function queue is full\0",
    b"Thread-safe function handle is closing\0",
    b"A bigint was expected\0",
    b"A date was expected\0",
    b"An arraybuffer was expected\0",
    b"A detachable arraybuffer was expected\0",
    b"Main thread would deadlock\0",
    b"External buffers are not allowed\0",
    b"Cannot run JavaScript\0",
];

/// Extended information about the last error (`napi_extended_error_info`).
#[repr(C)]
#[derive(Debug)]
pub struct napi_extended_error_info {
    /// Message of the status.
    pub error_message: *const c_char,
    /// Engine-specific data; always null.
    pub engine_reserved: *mut c_void,
    /// Engine-specific code; always zero.
    pub engine_error_code: u32,
    /// Status of the last call.
    pub error_code: napi_status,
}

/// Version of Node.js (`napi_node_version`).
#[repr(C)]
#[derive(Debug)]
pub struct napi_node_version {
    /// Major version.
    pub major: u32,
    /// Minor version.
    pub minor: u32,
    /// Patch version.
    pub patch: u32,
    /// Release name.
    pub release: *const c_char,
}

/// Native callback (`napi_callback`).
pub type napi_callback =
    Option<unsafe extern "C" fn(env: napi_env, info: napi_callback_info) -> napi_value>;
/// Finalizer (`napi_finalize`).
pub type napi_finalize =
    Option<unsafe extern "C" fn(env: napi_env, data: *mut c_void, hint: *mut c_void)>;
/// Body of asynchronous work (`napi_async_execute_callback`).
pub type napi_async_execute_callback =
    Option<unsafe extern "C" fn(env: napi_env, data: *mut c_void)>;
/// Completion of asynchronous work (`napi_async_complete_callback`).
pub type napi_async_complete_callback =
    Option<unsafe extern "C" fn(env: napi_env, status: napi_status, data: *mut c_void)>;
/// Call of a threadsafe function on the main thread (`napi_threadsafe_function_call_js`).
pub type napi_threadsafe_function_call_js = Option<
    unsafe extern "C" fn(
        env: napi_env,
        js_callback: napi_value,
        context: *mut c_void,
        data: *mut c_void,
    ),
>;
/// Cleanup hook (`napi_cleanup_hook`).
pub type napi_cleanup_hook = Option<unsafe extern "C" fn(arg: *mut c_void)>;
/// Async cleanup hook (`napi_async_cleanup_hook`).
pub type napi_async_cleanup_hook =
    Option<unsafe extern "C" fn(handle: napi_async_cleanup_hook_handle, data: *mut c_void)>;
/// Registration function of a module (`napi_addon_register_func`).
pub type napi_addon_register_func =
    Option<unsafe extern "C" fn(env: napi_env, exports: napi_value) -> napi_value>;
/// Version function of a module (`node_api_addon_get_api_version_func`).
pub type node_api_addon_get_api_version_func = Option<unsafe extern "C" fn() -> i32>;

/// Property attribute: writable.
pub const NAPI_WRITABLE: c_int = 1;
/// Property attribute: enumerable.
pub const NAPI_ENUMERABLE: c_int = 1 << 1;
/// Property attribute: configurable.
pub const NAPI_CONFIGURABLE: c_int = 1 << 2;
/// Property attribute: a static member of a class.
pub const NAPI_STATIC: c_int = 1 << 10;

/// Description of a property (`napi_property_descriptor`).
#[repr(C)]
#[derive(Debug)]
pub struct napi_property_descriptor {
    /// Name as UTF-8 text, or null when `name` is used.
    pub utf8name: *const c_char,
    /// Name as a string or symbol value.
    pub name: napi_value,
    /// Method body.
    pub method: napi_callback,
    /// Getter.
    pub getter: napi_callback,
    /// Setter.
    pub setter: napi_callback,
    /// Value of a data property.
    pub value: napi_value,
    /// Attributes (`napi_property_attributes`).
    pub attributes: c_int,
    /// Data passed to the callbacks.
    pub data: *mut c_void,
}

/// Type tag (`napi_type_tag`).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct napi_type_tag {
    /// Lower 64 bits.
    pub lower: u64,
    /// Upper 64 bits.
    pub upper: u64,
}

/// Registration record of `napi_module_register` (`napi_module`).
#[repr(C)]
#[derive(Debug)]
pub struct napi_module {
    /// Version of the record.
    pub nm_version: c_int,
    /// Flags.
    pub nm_flags: c_uint,
    /// File name.
    pub nm_filename: *const c_char,
    /// Registration function.
    pub nm_register_func: napi_addon_register_func,
    /// Module name.
    pub nm_modname: *const c_char,
    /// Private data.
    pub nm_priv: *mut c_void,
    /// Reserved.
    pub reserved: [*mut c_void; 4],
}

/// The values of `napi_valuetype`.
pub mod valuetype {
    use std::ffi::c_int;
    /// `undefined`.
    pub const UNDEFINED: c_int = 0;
    /// `null`.
    pub const NULL: c_int = 1;
    /// A boolean.
    pub const BOOLEAN: c_int = 2;
    /// A number.
    pub const NUMBER: c_int = 3;
    /// A string.
    pub const STRING: c_int = 4;
    /// A symbol.
    pub const SYMBOL: c_int = 5;
    /// An object.
    pub const OBJECT: c_int = 6;
    /// A function.
    pub const FUNCTION: c_int = 7;
    /// An external value.
    pub const EXTERNAL: c_int = 8;
    /// A bigint.
    pub const BIGINT: c_int = 9;
}

/// Key collection mode: include the prototype chain.
pub const NAPI_KEY_INCLUDE_PROTOTYPES: c_int = 0;
/// Key filter: writable properties only.
pub const NAPI_KEY_WRITABLE: c_int = 1;
/// Key filter: enumerable properties only.
pub const NAPI_KEY_ENUMERABLE: c_int = 1 << 1;
/// Key filter: configurable properties only.
pub const NAPI_KEY_CONFIGURABLE: c_int = 1 << 2;
/// Key filter: no string keys.
pub const NAPI_KEY_SKIP_STRINGS: c_int = 1 << 3;
/// Key filter: no symbol keys.
pub const NAPI_KEY_SKIP_SYMBOLS: c_int = 1 << 4;
/// Key conversion: numbers to strings.
pub const NAPI_KEY_NUMBERS_TO_STRINGS: c_int = 1;

/// Threadsafe function call mode: blocking.
pub const NAPI_TSFN_BLOCKING: c_int = 1;
/// Threadsafe function release mode: abort.
pub const NAPI_TSFN_ABORT: c_int = 1;

/// The length marker of a NUL-terminated string (`NAPI_AUTO_LENGTH`).
pub const NAPI_AUTO_LENGTH: usize = usize::MAX;

/// The highest Node-API version that the layer implements.
pub const NAPI_VERSION_MAX: u32 = 10;
/// The version of an add-on that does not declare one.
pub const NAPI_VERSION_DEFAULT: i32 = 8;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
