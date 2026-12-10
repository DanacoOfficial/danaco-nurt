// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ext::native_call
// Responsibility:   Commands of a native extension bound to functions of a library by the manifest (`[stage.call]`).
// Dependencies:     libloading, nurt_contracts, serde_json
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Commands of a native extension bound to functions of a library by the
//! manifest (`[stage.call]`, feature `native`, configuration key `ext.native`).
//!
//! The manifest declares the library, the symbol and the C signature of each
//! command; [`NativeCalls`] loads the library, finds the symbols and calls
//! them with the arguments of the command. The signatures that can be called
//! are those of [`CallClass`]: arguments that all take one machine word, or
//! arguments that are all `f64`. The caller of the command, the catalog and
//! the report treat the call as an external effect that cannot be undone; see
//! `docs/site/security.md` and `docs/reference/extensions.md`.
#![allow(
    unsafe_code,
    reason = "a bound function is foreign code reached through its address"
)]

use std::ffi::{CStr, CString, c_char};
use std::mem::transmute;

use libloading::Library;
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::stage::ExecCtx;
use serde_json::{Map, Value as Json, json};

use crate::error::{error, stage_failed};
use crate::locations::ExtLocations;
use crate::manifest::{CParam, CReturn, CallClass, ExtKind};
use crate::stage::{ExtRuntime, GuestCall, GuestOutput};
use crate::store::InstalledExt;

/// Longest text or buffer passed to a function, in bytes.
pub const MAX_TEXT_BYTES: usize = 16 * 1024 * 1024;

/// A function bound to a command.
#[derive(Debug, Clone)]
struct BoundFunction {
    command: String,
    address: usize,
    params: Vec<(String, CParam)>,
    returns: CReturn,
    class: CallClass,
}

/// The commands of a native extension bound to functions of one library.
pub struct NativeCalls {
    functions: Vec<BoundFunction>,
    _library: Library,
}

impl std::fmt::Debug for NativeCalls {
    /// Writes the debug form of the native call set.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NativeCalls")
            .field("functions", &self.functions.len())
            .finish_non_exhaustive()
    }
}

/// Creates the error of a native library that cannot be used.
fn unusable(name: &str, problem: impl std::fmt::Display) -> Error {
    error(
        ErrorCode::NotFound,
        format!("the library of extension `{name}` is not usable: {problem}"),
    )
}

impl NativeCalls {
    /// Loads the library of an installed extension whose commands are bound
    /// to functions, and finds the function of each command.
    ///
    /// # Errors
    ///
    /// Fails with `E_UNSUPPORTED` when native libraries are not allowed or the
    /// extension is not a native extension with bound commands, with
    /// `E_NOT_FOUND` when the library cannot be loaded or lacks a symbol, and
    /// with `E_CATALOG` for a signature that cannot be called.
    pub fn load(extension: &InstalledExt, locations: &ExtLocations) -> Result<Self> {
        let name = extension.name();
        if !locations.native_allowed() {
            return Err(error(
                ErrorCode::Unsupported,
                "native extensions are disabled; set `ext.native = true` to allow them",
            ));
        }
        let bound = extension
            .manifest
            .stage
            .iter()
            .all(|stage| stage.call.is_some());
        if extension.manifest.ext.kind != ExtKind::Native
            || extension.manifest.stage.is_empty()
            || !bound
        {
            return Err(error(
                ErrorCode::Unsupported,
                format!("`{name}` is not a native extension with commands bound to functions"),
            ));
        }
        // SAFETY: loading a library runs its initialisers. The library is
        // named by the manifest of an installed extension and loads only when
        // the configuration allows native extensions.
        let library = unsafe {
            match (
                extension.manifest.ext.system_library.as_deref(),
                extension.artifact(),
            ) {
                (Some(file), _) => Library::new(file),
                (None, Some(path)) => Library::new(path),
                (None, None) => {
                    return Err(error(
                        ErrorCode::Catalog,
                        format!("`{name}` names no library"),
                    ));
                }
            }
        }
        .map_err(|problem| unusable(name, problem))?;
        let mut functions = Vec::new();
        for entry in &extension.manifest.stage {
            let Some(call) = &entry.call else { continue };
            let class = call.class().map_err(|message| {
                error(
                    ErrorCode::Catalog,
                    format!("`{name}.{}`: {message}", entry.name),
                )
            })?;
            // SAFETY: the symbol is read as the address of the function; the
            // address is only called through the signature that the manifest
            // declares for it.
            let symbol = unsafe { library.get::<*const ()>(call.symbol.as_bytes()) }
                .map_err(|problem| unusable(name, problem))?;
            let address = *symbol as usize;
            let params = entry
                .params
                .iter()
                .map(|param| param.name.clone())
                .zip(call.args.iter().copied())
                .collect();
            functions.push(BoundFunction {
                command: format!("{name}.{}", entry.name),
                address,
                params,
                returns: call.returns,
                class,
            });
        }
        Ok(Self {
            functions,
            _library: library,
        })
    }

    /// Calls the function of `command` with the arguments of a call, an
    /// object from parameter name to value.
    ///
    /// # Errors
    ///
    /// Fails with `E_STAGE_FAILED` for a command that is not bound, with
    /// `E_MISSING_PARAM`, `E_TYPE` and `E_INVALID_VALUE` for an argument that
    /// does not fit its C type.
    pub fn call(&self, command: &str, arguments: &Map<String, Json>) -> Result<Json> {
        let function = self
            .functions
            .iter()
            .find(|function| function.command == command)
            .ok_or_else(|| stage_failed(command, "no function is bound to it"))?;
        function.invoke(arguments)
    }
}

/// An argument ready for the call.
#[derive(Default)]
struct Prepared {
    words: Vec<usize>,
    floats: Vec<f64>,
    texts: Vec<CString>,
    buffers: Vec<String>,
}

/// Creates the error of an argument that has an unexpected type.
fn type_error(command: &str, name: &str, expected: &str, found: &Json) -> Error {
    error(
        ErrorCode::Type,
        format!(
            "`{command}` expects {expected} for `{name}`, found {}",
            json_type(found)
        ),
    )
}

/// Returns the name of the JSON type of the value.
fn json_type(value: &Json) -> &'static str {
    match value {
        Json::Null => "null",
        Json::Bool(_) => "bool",
        Json::Number(_) => "number",
        Json::String(_) => "text",
        Json::Array(_) => "list",
        Json::Object(_) => "map",
    }
}

impl BoundFunction {
    /// Reads an integer argument and checks its range.
    fn integer(
        &self,
        name: &str,
        value: &Json,
        range: std::ops::RangeInclusive<i128>,
    ) -> Result<i128> {
        let number = value
            .as_i64()
            .map(i128::from)
            .or_else(|| value.as_u64().map(i128::from))
            .ok_or_else(|| type_error(&self.command, name, "an integer", value))?;
        if range.contains(&number) {
            Ok(number)
        } else {
            Err(error(
                ErrorCode::InvalidValue,
                format!(
                    "`{}` takes a value from {} to {} for `{name}`, found {number}",
                    self.command,
                    range.start(),
                    range.end()
                ),
            ))
        }
    }

    /// Reads a text argument.
    fn text<'a>(&self, name: &str, value: &'a Json) -> Result<&'a str> {
        let text = value
            .as_str()
            .ok_or_else(|| type_error(&self.command, name, "a text", value))?;
        if text.len() > MAX_TEXT_BYTES {
            return Err(error(
                ErrorCode::Limit,
                format!(
                    "`{}` takes a text of at most {MAX_TEXT_BYTES} bytes for `{name}`",
                    self.command
                ),
            ));
        }
        Ok(text)
    }

    /// Converts the arguments into the words of the native call.
    fn prepare(&self, arguments: &Map<String, Json>) -> Result<Prepared> {
        let mut prepared = Prepared::default();
        for (name, kind) in &self.params {
            let value = arguments.get(name).ok_or_else(|| {
                error(
                    ErrorCode::MissingParam,
                    format!("`{}` needs a value for `{name}`", self.command),
                )
            })?;
            match kind {
                CParam::I32 => {
                    let number =
                        self.integer(name, value, i128::from(i32::MIN)..=i128::from(i32::MAX))?;
                    prepared.words.push(number as i64 as usize);
                }
                CParam::I64 => {
                    let number =
                        self.integer(name, value, i128::from(i64::MIN)..=i128::from(i64::MAX))?;
                    prepared.words.push(number as i64 as usize);
                }
                CParam::U32 => {
                    let number = self.integer(name, value, 0..=i128::from(u32::MAX))?;
                    prepared.words.push(number as u64 as usize);
                }
                CParam::U64 => {
                    let number = self.integer(name, value, 0..=i128::from(u64::MAX))?;
                    prepared.words.push(number as u64 as usize);
                }
                CParam::Bool => {
                    let flag = value
                        .as_bool()
                        .ok_or_else(|| type_error(&self.command, name, "a bool", value))?;
                    prepared.words.push(usize::from(flag));
                }
                CParam::F64 => {
                    let number = value
                        .as_f64()
                        .ok_or_else(|| type_error(&self.command, name, "a number", value))?;
                    prepared.floats.push(number);
                }
                CParam::Text => {
                    let text = self.text(name, value)?;
                    let owned = CString::new(text).map_err(|_| {
                        error(
                            ErrorCode::InvalidValue,
                            format!("`{}` takes a text without a NUL for `{name}`", self.command),
                        )
                    })?;
                    prepared.words.push(owned.as_ptr() as usize);
                    prepared.texts.push(owned);
                }
                CParam::Buffer => {
                    let owned = self.text(name, value)?.to_owned();
                    prepared.words.push(owned.as_ptr() as usize);
                    prepared.words.push(owned.len());
                    prepared.buffers.push(owned);
                }
            }
        }
        Ok(prepared)
    }

    /// Performs the native call with the arguments and returns the result as JSON.
    fn invoke(&self, arguments: &Map<String, Json>) -> Result<Json> {
        let Prepared {
            words,
            floats,
            texts,
            buffers,
        } = self.prepare(arguments)?;
        let result = match self.class {
            CallClass::Float => {
                // SAFETY: the manifest declares a function of `f64`
                // arguments, at most four, that returns `f64`.
                let number = unsafe { call_floats(self.address, &floats) };
                Json::from(number)
            }
            CallClass::Integer => self.call_words(&words),
        };
        // The texts and buffers whose addresses were passed are released
        // here, after the call.
        drop((texts, buffers));
        Ok(result)
    }

    /// Calls the native function with the words and returns the result.
    fn call_words(&self, words: &[usize]) -> Json {
        let address = self.address;
        // SAFETY: for all calls below the manifest declares at most MAX_CALL_WORDS word-sized
        // arguments (integers, or pointers to texts and buffers alive for the call) and the
        // return type read here; a `text` result is a NUL-terminated string.
        unsafe {
            match self.returns {
                CReturn::Void => {
                    call_with_words::<()>(address, words);
                    Json::Null
                }
                CReturn::I32 => Json::from(call_with_words::<i32>(address, words)),
                CReturn::I64 => Json::from(call_with_words::<i64>(address, words)),
                CReturn::U32 => Json::from(call_with_words::<u32>(address, words)),
                CReturn::U64 => Json::from(call_with_words::<u64>(address, words)),
                CReturn::Bool => Json::from(call_with_words::<u8>(address, words) != 0),
                CReturn::F64 => Json::from(call_with_words::<f64>(address, words)),
                CReturn::Text => {
                    let pointer = call_with_words::<*const c_char>(address, words);
                    if pointer.is_null() {
                        Json::Null
                    } else {
                        Json::from(CStr::from_ptr(pointer).to_string_lossy().into_owned())
                    }
                }
            }
        }
    }
}

/// Calls the function at `address` with `words` as its arguments.
///
/// # Safety
///
/// `address` is a function of `words.len()` word-sized arguments, at most six, returning `R`.
unsafe fn call_with_words<R>(address: usize, words: &[usize]) -> R {
    let pointer = address as *const ();
    let w = |index: usize| words.get(index).copied().unwrap_or(0);
    // SAFETY: the function has the signature that the number of arguments
    // selects, as the caller states.
    unsafe {
        match words.len() {
            0 => transmute::<*const (), unsafe extern "C" fn() -> R>(pointer)(),
            1 => transmute::<*const (), unsafe extern "C" fn(usize) -> R>(pointer)(w(0)),
            2 => {
                transmute::<*const (), unsafe extern "C" fn(usize, usize) -> R>(pointer)(w(0), w(1))
            }
            3 => transmute::<*const (), unsafe extern "C" fn(usize, usize, usize) -> R>(pointer)(
                w(0),
                w(1),
                w(2),
            ),
            4 => transmute::<*const (), unsafe extern "C" fn(usize, usize, usize, usize) -> R>(
                pointer,
            )(w(0), w(1), w(2), w(3)),
            5 => {
                transmute::<*const (), unsafe extern "C" fn(usize, usize, usize, usize, usize) -> R>(
                    pointer,
                )(w(0), w(1), w(2), w(3), w(4))
            }
            _ => transmute::<
                *const (),
                unsafe extern "C" fn(usize, usize, usize, usize, usize, usize) -> R,
            >(pointer)(w(0), w(1), w(2), w(3), w(4), w(5)),
        }
    }
}

/// Calls the function at `address` with `floats` as its arguments.
///
/// # Safety
///
/// `address` is a function of `floats.len()` `f64` arguments, one to four, returning `f64`.
unsafe fn call_floats(address: usize, floats: &[f64]) -> f64 {
    let pointer = address as *const ();
    let f = |index: usize| floats.get(index).copied().unwrap_or(0.0);
    // SAFETY: the function has the signature that the number of arguments
    // selects, as the caller states.
    unsafe {
        match floats.len() {
            0 | 1 => transmute::<*const (), unsafe extern "C" fn(f64) -> f64>(pointer)(f(0)),
            2 => transmute::<*const (), unsafe extern "C" fn(f64, f64) -> f64>(pointer)(f(0), f(1)),
            3 => transmute::<*const (), unsafe extern "C" fn(f64, f64, f64) -> f64>(pointer)(
                f(0),
                f(1),
                f(2),
            ),
            _ => transmute::<*const (), unsafe extern "C" fn(f64, f64, f64, f64) -> f64>(pointer)(
                f(0),
                f(1),
                f(2),
                f(3),
            ),
        }
    }
}

impl ExtRuntime for NativeCalls {
    /// Runs the command of the extension with the arguments of the call.
    fn run(&self, call: GuestCall<'_>, _ctx: &ExecCtx) -> Result<GuestOutput> {
        let arguments = match serde_json::from_str::<Json>(&call.args) {
            Ok(Json::Object(arguments)) => arguments,
            _ => {
                return Err(stage_failed(
                    call.command,
                    "its arguments are not an object",
                ));
            }
        };
        let value = self.call(call.command, &arguments)?;
        let record = json!({"kind": "map", "fields": {"value": value}});
        Ok(GuestOutput {
            records: vec![record.to_string()],
            writes: Vec::new(),
        })
    }
}

// Two attributes rather than `all(test, ...)`: Clippy admits `unwrap` and
// `panic` in helpers of tests only under a plain `cfg(test)`.
#[cfg(test)]
#[cfg(target_os = "linux")]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::manifest::Manifest;

    /// Creates an installed extension with the stages and the library for the tests.
    fn extension(stages: &str, library: &str) -> InstalledExt {
        let text = format!(
            "[ext]\nname = \"cmath\"\nversion = \"1.0.0\"\napi = \"nurt:ext@1.0\"\nkind = \"native\"\n{library}\n{stages}"
        );
        InstalledExt {
            manifest: Manifest::parse(&text).unwrap(),
            dir: PathBuf::from("/nonexistent"),
        }
    }

    /// Returns the text of a stage with the parameters for the tests.
    fn stage(
        name: &str,
        params: &[(&str, &str)],
        symbol: &str,
        args: &str,
        returns: &str,
    ) -> String {
        let mut text =
            format!("\n[[stage]]\nname = \"{name}\"\nsummary = \"Test.\"\nsource = true\n");
        for (index, (param, kind)) in params.iter().enumerate() {
            text.push_str(&format!(
                "\n[[stage.param]]\nname = \"{param}\"\ntype = \"{kind}\"\nrequired = true\nposition = {}\n",
                index + 1
            ));
        }
        text.push_str(&format!(
            "\n[stage.call]\nsymbol = \"{symbol}\"\nargs = {args}\nreturns = \"{returns}\"\n"
        ));
        text
    }

    /// Loads the native calls of the stages for the tests.
    fn loaded(stages: &[String]) -> NativeCalls {
        let allowed = ExtLocations::new(std::env::temp_dir()).with_native(true);
        let extension = extension(&stages.concat(), "system_library = \"libc.so.6\"");
        NativeCalls::load(&extension, &allowed).unwrap()
    }

    /// Parses the text into the map of arguments for the tests.
    fn arguments(text: &str) -> Map<String, Json> {
        match serde_json::from_str::<Json>(text).unwrap() {
            Json::Object(map) => map,
            other => panic!("not an object: {other}"),
        }
    }

    /// Covers the case: functions of the c library are called with integers and texts.
    #[test]
    fn functions_of_the_c_library_are_called_with_integers_and_texts() {
        let calls = loaded(&[
            stage("labs", &[("x", "int")], "labs", "[\"i64\"]", "i64"),
            stage("abs", &[("x", "int")], "abs", "[\"i32\"]", "i32"),
            stage("strlen", &[("text", "text")], "strlen", "[\"text\"]", "u64"),
            stage(
                "strnlen",
                &[("text", "text")],
                "strnlen",
                "[\"buffer\"]",
                "u64",
            ),
            stage("getpid", &[], "getpid", "[]", "i32"),
            stage("toupper", &[("c", "int")], "toupper", "[\"i32\"]", "i32"),
        ]);
        let accented = "za\u{17c}\u{f3}\u{142}\u{107}";
        assert_eq!(
            calls.call("cmath.labs", &arguments(r#"{"x":-5}"#)).unwrap(),
            json!(5)
        );
        assert_eq!(
            calls.call("cmath.abs", &arguments(r#"{"x":-7}"#)).unwrap(),
            json!(7)
        );
        assert_eq!(
            calls
                .call(
                    "cmath.strlen",
                    &arguments(&format!("{{\"text\":\"{accented}\"}}"))
                )
                .unwrap(),
            json!(accented.len())
        );
        assert_eq!(
            calls
                .call("cmath.strnlen", &arguments(r#"{"text":"abcdef"}"#))
                .unwrap(),
            json!(6)
        );
        assert_eq!(
            calls.call("cmath.getpid", &Map::new()).unwrap(),
            json!(std::process::id())
        );
        assert_eq!(
            calls
                .call("cmath.toupper", &arguments(r#"{"c":97}"#))
                .unwrap(),
            json!(65)
        );
    }

    /// Covers the case: a function of floating point arguments is called.
    #[test]
    fn a_function_of_floating_point_arguments_is_called() {
        let allowed = ExtLocations::new(std::env::temp_dir()).with_native(true);
        let stages = [
            stage(
                "pow",
                &[("x", "number"), ("y", "number")],
                "pow",
                "[\"f64\", \"f64\"]",
                "f64",
            ),
            stage("cbrt", &[("x", "number")], "cbrt", "[\"f64\"]", "f64"),
        ]
        .concat();
        let extension = extension(&stages, "system_library = \"libm.so.6\"");
        let calls = NativeCalls::load(&extension, &allowed).unwrap();
        assert_eq!(
            calls
                .call("cmath.pow", &arguments(r#"{"x":2,"y":10}"#))
                .unwrap(),
            json!(1024.0)
        );
        assert_eq!(
            calls.call("cmath.cbrt", &arguments(r#"{"x":27}"#)).unwrap(),
            json!(3.0)
        );
    }

    /// Covers the case: a text result is copied from the library.
    #[test]
    fn a_text_result_is_copied_from_the_library() {
        let calls = loaded(&[stage(
            "getenv",
            &[("name", "text")],
            "getenv",
            "[\"text\"]",
            "text",
        )]);
        let result = calls
            .call(
                "cmath.getenv",
                &arguments(r#"{"name":"NURT_NO_SUCH_VARIABLE_X"}"#),
            )
            .unwrap();
        assert_eq!(result, Json::Null);
    }

    /// Covers the case: arguments that do not fit their type are refused before the call.
    #[test]
    fn arguments_that_do_not_fit_their_type_are_refused_before_the_call() {
        let calls = loaded(&[
            stage("abs", &[("x", "int")], "abs", "[\"i32\"]", "i32"),
            stage("strlen", &[("text", "text")], "strlen", "[\"text\"]", "u64"),
        ]);
        let code = |result: Result<Json>| result.unwrap_err().code();
        assert_eq!(
            code(calls.call("cmath.abs", &arguments(r#"{"x":3000000000}"#))),
            ErrorCode::InvalidValue
        );
        assert_eq!(
            code(calls.call("cmath.abs", &arguments(r#"{"x":"a"}"#))),
            ErrorCode::Type
        );
        assert_eq!(
            code(calls.call("cmath.abs", &Map::new())),
            ErrorCode::MissingParam
        );
        assert_eq!(
            code(calls.call("cmath.strlen", &arguments("{\"text\":\"a\\u0000b\"}"))),
            ErrorCode::InvalidValue
        );
        assert_eq!(
            code(calls.call("cmath.other", &Map::new())),
            ErrorCode::StageFailed
        );
    }

    /// Covers the case: a missing symbol or library is not found.
    #[test]
    fn a_missing_symbol_or_library_is_not_found() {
        let allowed = ExtLocations::new(std::env::temp_dir()).with_native(true);
        let missing_symbol = extension(
            &stage("nothing", &[], "nurt_no_such_symbol_x", "[]", "void"),
            "system_library = \"libc.so.6\"",
        );
        assert_eq!(
            NativeCalls::load(&missing_symbol, &allowed)
                .unwrap_err()
                .code(),
            ErrorCode::NotFound
        );
        let missing_library = extension(
            &stage("nothing", &[], "abs", "[]", "void"),
            "system_library = \"libnurt_no_such_library_x.so\"",
        );
        assert_eq!(
            NativeCalls::load(&missing_library, &allowed)
                .unwrap_err()
                .code(),
            ErrorCode::NotFound
        );
    }

    /// Covers the case: native libraries need the permission of the configuration.
    #[test]
    fn native_libraries_need_the_permission_of_the_configuration() {
        let denied = ExtLocations::new(std::env::temp_dir());
        let extension = extension(
            &stage("getpid", &[], "getpid", "[]", "i32"),
            "system_library = \"libc.so.6\"",
        );
        assert_eq!(
            NativeCalls::load(&extension, &denied).unwrap_err().code(),
            ErrorCode::Unsupported
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
