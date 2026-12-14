// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/modules.rs
// Responsibility:   The internalBinding('modules') binding: the reader of package.json files and the compile cache switches.
// Dependencies:     nurt_js, crate::environment, crate::errors
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `modules` binding.
//!
//! `lib/internal/modules/package_json_reader.js` reads `package.json` files
//! through this binding. A file is parsed once with the JSON parser of the
//! engine and kept in a cache that lives as long as the runtime. A found file
//! is returned as the array of `src/node_modules.cc`:
//! `[name, main, type, imports, exports, path, private]`, where `type` is
//! `"none"`, `"commonjs"` or `"module"`, and `imports` and `exports` are the
//! text of the field (plain text for a string, JSON text for an object or an
//! array) or `null` when the field is absent.
//!
//! * `readPackageJSON(path, isESM, base, specifier)`: the file at `path`;
//! * `getNearestParentPackageJSON(path)`: the first `package.json` from the
//!   directory of `path` upward, not looking inside a `node_modules` directory
//!   itself;
//! * `getNearestParentPackageJSONType(path)`: its `type`;
//! * `getRootPackageJSON(path)`: the outermost `package.json` above `path`;
//! * `getPackageScopeConfig(url)`: the package scope of a `file:` URL; when no
//!   file exists, the path of the `package.json` at the root of the walk;
//! * `getPackageType(url)`: the `type` of that scope, `undefined` when none;
//! * `moduleFormats`, `cachedCodeTypes`, `compileCacheStatus`: constants;
//! * the compile cache is disabled: `enableCompileCache` answers the status
//!   `DISABLED`, `getCompileCacheDir` is `undefined`, `getCompileCacheEntry`
//!   is `undefined`, `saveCompileCacheEntry` and `flushCompileCache` do nothing.
//!
//! An unreadable file counts as absent. A file with invalid JSON fails with
//! `ERR_INVALID_PACKAGE_CONFIG`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;

use nurt_js::{CallInfo, ErrorKind, JsResult, Scope, ScopeExt, Thrown, Value, ValueKind};

use crate::environment::Environment;
use crate::errors;

const CACHE_KEY: &str = "nurt.node.package_json_cache";

/// Status values of `compileCacheStatus`, in the order of the array.
pub const COMPILE_CACHE_STATUS: [&str; 4] = ["FAILED", "ENABLED", "ALREADY_ENABLED", "DISABLED"];

struct PackageRecord {
    path: String,
    name: Option<String>,
    main: Option<String>,
    kind: &'static str,
    imports: Option<String>,
    exports: Option<String>,
    private: Option<bool>,
}

#[derive(Default)]
struct PackageCache {
    files: RefCell<HashMap<String, Option<Rc<PackageRecord>>>>,
}

/// Defines the properties of the binding on the exports object.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    scope.store_host_data(CACHE_KEY, PackageCache::default());
    scope.set_method(exports, "readPackageJSON", 4, read_package_json)?;
    scope.set_method(exports, "getNearestParentPackageJSON", 1, nearest_parent)?;
    scope.set_method(
        exports,
        "getNearestParentPackageJSONType",
        1,
        nearest_parent_type,
    )?;
    scope.set_method(exports, "getRootPackageJSON", 1, root_package)?;
    scope.set_method(exports, "getPackageScopeConfig", 1, package_scope_config)?;
    scope.set_method(exports, "getPackageType", 1, package_type)?;
    scope.set_method(exports, "enableCompileCache", 1, enable_compile_cache)?;
    scope.set_method(exports, "getCompileCacheDir", 0, answer_undefined)?;
    scope.set_method(exports, "getCompileCacheEntry", 4, answer_undefined)?;
    scope.set_method(exports, "saveCompileCacheEntry", 2, answer_undefined)?;
    scope.set_method(exports, "flushCompileCache", 1, answer_undefined)?;
    scope.set_method(exports, "setLazyPathHelpers", 1, answer_undefined)?;

    let formats = scope.new_object()?;
    scope.set_number(formats, "kCommonJS", 0.0)?;
    scope.set_number(formats, "kModule", 1.0)?;
    scope.set_named(exports, "moduleFormats", formats)?;

    let code_types = scope.new_object()?;
    scope.set_number(code_types, "kStrippedTypeScript", 0.0)?;
    scope.set_number(code_types, "kTransformedTypeScript", 1.0)?;
    scope.set_number(code_types, "kTransformedTypeScriptWithSourceMaps", 2.0)?;
    scope.set_named(exports, "cachedCodeTypes", code_types)?;

    let mut names = Vec::with_capacity(COMPILE_CACHE_STATUS.len());
    for name in COMPILE_CACHE_STATUS {
        names.push(scope.string(name)?);
    }
    let status = scope.new_array_from(&names)?;
    scope.set_named(exports, "compileCacheStatus", status)?;
    Ok(())
}

fn answer_undefined(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Ok(scope.undefined())
}

fn enable_compile_cache(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    let disabled = scope.number(3.0);
    scope.new_array_from(&[disabled])
}

fn cache(scope: &mut dyn Scope) -> JsResult<Rc<PackageCache>> {
    scope
        .host_data_as::<PackageCache>(CACHE_KEY)
        .ok_or_else(|| errors::invalid_state("the modules binding is not registered"))
}

fn invalid_config(path: &str) -> Thrown {
    errors::node_error(
        ErrorKind::Error,
        "ERR_INVALID_PACKAGE_CONFIG",
        format!("Invalid package config {path}."),
    )
}

/// The text of a field: plain text for a string, JSON text for an object or an
/// array, `None` for any other value.
fn field_text(scope: &mut dyn Scope, parsed: Value, name: &str) -> JsResult<Option<String>> {
    let value = scope.get_named(parsed, name)?;
    match scope.kind(value) {
        ValueKind::String => Ok(scope.as_string(value)),
        ValueKind::Object => scope.json_stringify(value),
        _ => Ok(None),
    }
}

fn string_field(scope: &mut dyn Scope, parsed: Value, name: &str) -> JsResult<Option<String>> {
    let value = scope.get_named(parsed, name)?;
    if scope.kind(value) == ValueKind::String {
        return Ok(scope.as_string(value));
    }
    Ok(None)
}

fn parse_record(scope: &mut dyn Scope, path: &str, text: &str) -> JsResult<PackageRecord> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let parsed = match scope.json_parse(text) {
        Ok(parsed) => parsed,
        Err(Thrown::Terminated(kind)) => return Err(Thrown::Terminated(kind)),
        Err(_) => return Err(invalid_config(path)),
    };
    if scope.kind(parsed) != ValueKind::Object || scope.is_array(parsed) {
        return Ok(PackageRecord {
            path: path.to_string(),
            name: None,
            main: None,
            kind: "none",
            imports: None,
            exports: None,
            private: None,
        });
    }
    let kind = match string_field(scope, parsed, "type")?.as_deref() {
        Some("module") => "module",
        Some("commonjs") => "commonjs",
        _ => "none",
    };
    let private_value = scope.get_named(parsed, "private")?;
    let private = scope.as_bool(private_value);
    Ok(PackageRecord {
        path: path.to_string(),
        name: string_field(scope, parsed, "name")?,
        main: string_field(scope, parsed, "main")?,
        kind,
        imports: field_text(scope, parsed, "imports")?,
        exports: field_text(scope, parsed, "exports")?,
        private,
    })
}

/// Reads and parses `path`, or returns the cached record. `None` when the file
/// does not exist or cannot be read.
fn load(scope: &mut dyn Scope, path: &str) -> JsResult<Option<Rc<PackageRecord>>> {
    let store = cache(scope)?;
    if let Some(found) = store.files.borrow().get(path) {
        return Ok(found.clone());
    }
    let record = match std::fs::read(path) {
        Ok(bytes) => {
            let text = String::from_utf8_lossy(&bytes);
            Some(Rc::new(parse_record(scope, path, &text)?))
        }
        Err(_) => None,
    };
    store
        .files
        .borrow_mut()
        .insert(path.to_string(), record.clone());
    Ok(record)
}

fn optional_string(scope: &mut dyn Scope, text: Option<&str>) -> JsResult<Value> {
    match text {
        Some(text) => scope.string(text),
        None => Ok(scope.undefined()),
    }
}

fn nullable_string(scope: &mut dyn Scope, text: Option<&str>) -> JsResult<Value> {
    match text {
        Some(text) => scope.string(text),
        None => Ok(scope.null()),
    }
}

fn serialize(scope: &mut dyn Scope, record: &PackageRecord) -> JsResult<Value> {
    let name = optional_string(scope, record.name.as_deref())?;
    let main = optional_string(scope, record.main.as_deref())?;
    let kind = scope.string(record.kind)?;
    let imports = nullable_string(scope, record.imports.as_deref())?;
    let exports = nullable_string(scope, record.exports.as_deref())?;
    let path = scope.string(&record.path)?;
    let private = match record.private {
        Some(flag) => scope.boolean(flag),
        None => scope.undefined(),
    };
    scope.new_array_from(&[name, main, kind, imports, exports, path, private])
}

fn path_argument(scope: &mut dyn Scope, call: &CallInfo<'_>, name: &str) -> JsResult<String> {
    let value = call.arg(scope, 0);
    if scope.kind(value) != ValueKind::String {
        return Err(errors::invalid_arg_type(scope, name, &["string"], value));
    }
    scope.to_rust_string(value)
}

/// The path of a `file:` URL, or the text itself when it is not a URL.
fn url_to_path(text: &str) -> String {
    let Some(rest) = text.strip_prefix("file://") else {
        return text.to_string();
    };
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    let mut bytes = Vec::with_capacity(rest.len());
    let raw = rest.as_bytes();
    let mut index = 0;
    while let Some(&byte) = raw.get(index) {
        if byte == b'%' && index + 2 < raw.len() {
            let pair = raw
                .get(index + 1..index + 3)
                .and_then(|digits| std::str::from_utf8(digits).ok());
            if let Some(value) = pair.and_then(|digits| u8::from_str_radix(digits, 16).ok()) {
                bytes.push(value);
                index += 3;
                continue;
            }
        }
        bytes.push(byte);
        index += 1;
    }
    let decoded = String::from_utf8_lossy(&bytes).into_owned();
    if cfg!(windows) {
        let trimmed = decoded.strip_prefix('/').unwrap_or(&decoded);
        return trimmed.replace('/', "\\");
    }
    decoded
}

/// Whether the last component of `directory` is `node_modules`.
fn is_node_modules(directory: &Path) -> bool {
    directory
        .file_name()
        .is_some_and(|name| name == "node_modules")
}

/// Walks from `start` upward and returns the first `package.json` found, the
/// outermost one when `outermost` is set, and the last path that was tried.
fn walk(
    scope: &mut dyn Scope,
    start: &Path,
    outermost: bool,
) -> JsResult<(Option<Rc<PackageRecord>>, String)> {
    let mut directory = Some(start);
    let mut found: Option<Rc<PackageRecord>> = None;
    let mut last_tried = String::new();
    while let Some(current) = directory {
        if is_node_modules(current) {
            break;
        }
        let candidate = current.join("package.json");
        last_tried = candidate.to_string_lossy().into_owned();
        if let Some(record) = load(scope, &last_tried)? {
            found = Some(record);
            if !outermost {
                break;
            }
        }
        directory = current.parent();
    }
    Ok((found, last_tried))
}

fn read_package_json(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let path = path_argument(scope, call, "jsonPath")?;
    match load(scope, &path)? {
        Some(record) => serialize(scope, &record),
        None => Ok(scope.undefined()),
    }
}

fn nearest_parent(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let path = path_argument(scope, call, "checkPath")?;
    let start = Path::new(&path)
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default();
    match walk(scope, &start, false)?.0 {
        Some(record) => serialize(scope, &record),
        None => Ok(scope.undefined()),
    }
}

fn nearest_parent_type(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let path = path_argument(scope, call, "checkPath")?;
    let start = Path::new(&path)
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default();
    let kind = walk(scope, &start, false)?
        .0
        .map_or("none", |record| record.kind);
    scope.string(kind)
}

fn root_package(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let path = path_argument(scope, call, "checkPath")?;
    let start = Path::new(&path)
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default();
    match walk(scope, &start, true)?.0 {
        Some(record) => serialize(scope, &record),
        None => Ok(scope.undefined()),
    }
}

fn package_scope_config(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let url = path_argument(scope, call, "resolved")?;
    let path = url_to_path(&url);
    let start = Path::new(&path)
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default();
    let (found, last_tried) = walk(scope, &start, false)?;
    match found {
        Some(record) => serialize(scope, &record),
        None => scope.string(&last_tried),
    }
}

fn package_type(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let url = path_argument(scope, call, "url")?;
    let path = url_to_path(&url);
    let start = Path::new(&path)
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default();
    match walk(scope, &start, false)?.0 {
        Some(record) => scope.string(record.kind),
        None => Ok(scope.undefined()),
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
