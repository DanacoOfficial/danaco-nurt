// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-napi/src/loader.rs
// Responsibility:   The loader of native add-ons: opens a .node file, finds its registration and runs it with a new environment.
// Dependencies:     std, libloading, nurt_js, nurt_node_bindings, crate::env, crate::types
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The loader of native add-ons.
//!
//! [`load_addon`] serves `process.dlopen(module, filename)`. It opens the file
//! (`dlopen` with `RTLD_NOW | RTLD_LOCAL` on Unix, `LoadLibraryExW` with
//! `LOAD_WITH_ALTERED_SEARCH_PATH` on Windows) and looks for the registration
//! in this order: the symbol `napi_register_module_v1`, with the optional
//! `node_api_module_get_api_version_v1` for the requested version, then a
//! module registered during loading through `napi_module_register`. A file
//! that offers neither fails with `ERR_DLOPEN_FAILED` and the message
//! `Module did not self-register: '<file>'.`. The library stays loaded until
//! the process ends.

use std::cell::Cell;
use std::ptr;

use nurt_js::{ErrorKind, JsResult, PropertyKey, Scope, Thrown, Value};
use nurt_node_bindings::Environment;

use crate::env::{Env, to_napi};
use crate::types::{NAPI_VERSION_DEFAULT, NAPI_VERSION_MAX, napi_env, napi_module, napi_value};

thread_local! {
    /// The module that `napi_module_register` recorded while a file loads.
    static REGISTERED: Cell<*mut napi_module> = const { Cell::new(ptr::null_mut()) };
}

/// `napi_module_register`: records the module of a file that registers itself
/// from a static constructor.
#[unsafe(no_mangle)]
pub extern "C" fn napi_module_register(module: *mut napi_module) {
    REGISTERED.with(|cell| cell.set(module));
}

type RegisterFn = unsafe extern "C" fn(napi_env, napi_value) -> napi_value;
type VersionFn = unsafe extern "C" fn() -> i32;

/// Builds the `ERR_DLOPEN_FAILED` error with the message.
fn dlopen_failed(message: impl Into<String>) -> Thrown {
    nurt_node_bindings::errors::node_error(ErrorKind::Error, "ERR_DLOPEN_FAILED", message)
}

/// Opens the shared library with immediate binding and local symbols.
#[cfg(unix)]
fn open_library(filename: &str) -> Result<libloading::Library, libloading::Error> {
    use libloading::os::unix::{Library, RTLD_LOCAL, RTLD_NOW};
    // SAFETY: loading an add-on runs its static constructors, which is the
    // purpose of `process.dlopen`.
    let library = unsafe { Library::open(Some(filename), RTLD_NOW | RTLD_LOCAL) }?;
    Ok(library.into())
}

/// Opens the shared library with the altered search path of the loader.
#[cfg(windows)]
fn open_library(filename: &str) -> Result<libloading::Library, libloading::Error> {
    use libloading::os::windows::{LOAD_WITH_ALTERED_SEARCH_PATH, Library};
    // SAFETY: loading an add-on runs its initialization, which is the purpose
    // of `process.dlopen`.
    let library = unsafe { Library::load_with_flags(filename, LOAD_WITH_ALTERED_SEARCH_PATH) }?;
    Ok(library.into())
}

/// Finds the registration function and the requested version of a library.
fn registration(library: &libloading::Library, filename: &str) -> JsResult<(RegisterFn, i32)> {
    // SAFETY: the symbol has the signature that Node-API defines.
    let direct = unsafe { library.get::<RegisterFn>(b"napi_register_module_v1\0") };
    if let Ok(symbol) = direct {
        // SAFETY: the symbol has the signature that Node-API defines.
        let version =
            match unsafe { library.get::<VersionFn>(b"node_api_module_get_api_version_v1\0") } {
                // SAFETY: the function takes no arguments and returns the version.
                Ok(get_version) => unsafe { get_version() },
                Err(_) => NAPI_VERSION_DEFAULT,
            };
        return Ok((*symbol, version));
    }
    let module = REGISTERED.with(|cell| cell.replace(ptr::null_mut()));
    // SAFETY: a non-null pointer is the record that the library registered.
    let register = unsafe { module.as_ref() }.and_then(|record| record.nm_register_func);
    match register {
        Some(register) => Ok((register, NAPI_VERSION_DEFAULT)),
        None => Err(dlopen_failed(format!(
            "Module did not self-register: '{filename}'."
        ))),
    }
}

/// Loads the add-on `filename` into `module`: the registration function
/// receives `module.exports`, and a different returned object replaces it.
pub fn load_addon(
    scope: &mut dyn Scope,
    module: Value,
    filename: &str,
    _flags: i32,
) -> JsResult<()> {
    REGISTERED.with(|cell| cell.set(ptr::null_mut()));
    let library = open_library(filename).map_err(|error| dlopen_failed(error.to_string()))?;
    let (register, version) = registration(&library, filename)?;
    let maximum = i32::try_from(NAPI_VERSION_MAX).unwrap_or(i32::MAX);
    if version > maximum {
        return Err(dlopen_failed(format!(
            "{filename} requires Node-API version {version}, but this version of Node.js only supports version {maximum} add-ons."
        )));
    }
    let environment = Environment::from_scope(scope)?;
    let env = Env::create(version, environment.loop_core().clone());
    // SAFETY: environments are never freed.
    let env_ref = unsafe { &*env };
    let exports = scope.get(module, PropertyKey::Name("exports"))?;
    let raw = env_ref.enter(scope, || {
        // SAFETY: the library exports the function with this signature.
        unsafe { register(env, to_napi(exports)) }
    });
    let returned = env_ref.finish_call(scope, raw)?;
    if !raw.is_null() && !scope.strict_equals(returned, exports) {
        scope.set(module, PropertyKey::Name("exports"), returned)?;
    }
    std::mem::forget(library);
    Ok(())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
