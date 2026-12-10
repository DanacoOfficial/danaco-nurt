// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/permission_guard.rs
// Responsibility:   The guards that the permission model puts on the bindings of files, child processes, workers, addons and WASI.
// Dependencies:     nurt_js, crate::bindings::permission
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The guards of the permission model.
//!
//! When the model is on (`--permission`), the registry calls [`guard`] after it
//! has filled the exports of a binding that the model restricts. The guard
//! replaces each restricted function by one that asks the model first and
//! throws `ERR_ACCESS_DENIED` with the `permission` and the `resource` when the
//! model refuses, as `src/node_file.cc` and the other files of Node.js do. A
//! path is read from the first argument of the function (the second one for
//! the target of a link, a rename or a copy); a descriptor is not checked,
//! because the call that opened it was.

use nurt_js::{JsResult, Scope, ScopeExt, ScriptOptions, Value};

use super::fs::constants;
use super::permission;
use crate::environment::Environment;

/// Names of the bindings that the model restricts.
const RESTRICTED: [&str; 7] = [
    "fs",
    "fs_dir",
    "spawn_sync",
    "process_wrap",
    "worker",
    "wasi",
    "process_methods",
];

/// The script that wraps the functions; the bridge object is `bridge`.
const GUARD_SOURCE: &str = r##"
(() => {
  const bridge = globalThis.__nurtPermissionGuard;
  delete globalThis.__nurtPermissionGuard;
  const { binding, name, has, writeMask, readWrite } = bridge;
  const FLAGS = {
    'fs.read': ['FileSystemRead', 'allow-fs-read'],
    'fs.write': ['FileSystemWrite', 'allow-fs-write'],
    child: ['ChildProcess', 'allow-child-process'],
    worker: ['WorkerThreads', 'allow-worker'],
    addon: ['Addon', 'allow-addons'],
    wasi: ['WASI', 'allow-wasi'],
  };
  const text = (value) => {
    if (typeof value === 'string') return value;
    if (ArrayBuffer.isView(value)) {
      const bytes = new Uint8Array(value.buffer, value.byteOffset, value.byteLength);
      return Array.from(bytes, (byte) => String.fromCharCode(byte)).join('');
    }
    return undefined;
  };
  const deny = (scope, resource) => {
    const [permission, flag] = FLAGS[scope];
    const error = new Error('Access to this API has been restricted. Use --' + flag + ' to manage permissions.');
    error.code = 'ERR_ACCESS_DENIED';
    error.permission = permission;
    if (resource !== undefined) error.resource = resource;
    return error;
  };
  const need = (scope, value) => {
    if (scope.startsWith('fs.')) {
      const path = text(value);
      if (path !== undefined && !has(scope, path)) throw deny(scope, path);
    } else if (!has(scope)) {
      throw deny(scope);
    }
  };
  const wrap = (target, method, check) => {
    const original = target && target[method];
    if (typeof original !== 'function') return;
    target[method] = function (...args) {
      check(args);
      return Reflect.apply(original, this, args);
    };
  };
  const guardClass = (key, scope) => {
    const Original = binding[key];
    if (typeof Original !== 'function') return;
    binding[key] = new Proxy(Original, {
      construct(target, args, newTarget) {
        need(scope);
        return Reflect.construct(target, args, newTarget);
      },
    });
  };
  const readFirst = ['access', 'readdir', 'internalModuleStat', 'stat', 'lstat', 'statfs', 'readlink',
    'realpath', 'readFileUtf8', 'existsSync', 'legacyMainResolve', 'getFormatOfExtensionlessFile', 'opendir'];
  const writeFirst = ['rmdir', 'mkdir', 'unlink', 'chmod', 'chown', 'lchown', 'utimes', 'lutimes',
    'mkdtemp', 'rmSync', 'writeFileUtf8', 'truncate'];
  if (name === 'fs' || name === 'fs_dir') {
    for (const method of readFirst) wrap(binding, method, (a) => need('fs.read', a[0]));
    for (const method of writeFirst) wrap(binding, method, (a) => need('fs.write', a[0]));
    wrap(binding, 'rename', (a) => { need('fs.write', a[0]); need('fs.write', a[1]); });
    wrap(binding, 'copyFile', (a) => { need('fs.read', a[0]); need('fs.write', a[1]); });
    wrap(binding, 'link', (a) => { need('fs.read', a[0]); need('fs.write', a[1]); });
    wrap(binding, 'symlink', (a) => need('fs.write', a[1]));
    for (const method of ['cpSyncCheckPaths', 'cpSyncOverrideFile', 'cpSyncCopyDir']) {
      wrap(binding, method, (a) => { need('fs.read', a[0]); need('fs.write', a[1]); });
    }
    for (const method of ['open', 'openFileHandle']) {
      wrap(binding, method, (a) => {
        const flags = Number(a[1]);
        if ((flags & writeMask) !== 0) need('fs.write', a[0]);
        if ((flags & writeMask) === 0 || (flags & readWrite) === readWrite) need('fs.read', a[0]);
      });
    }
  } else if (name === 'spawn_sync') {
    wrap(binding, 'spawn', () => need('child'));
  } else if (name === 'process_wrap') {
    wrap(binding.Process && binding.Process.prototype, 'spawn', () => need('child'));
  } else if (name === 'worker') {
    guardClass('Worker', 'worker');
  } else if (name === 'wasi') {
    guardClass('WASI', 'wasi');
  } else if (name === 'process_methods') {
    wrap(binding, 'dlopen', () => need('addon'));
  }
})();
"##;

/// The value of the constant `name` of `fs.constants`.
fn constant(name: &str) -> f64 {
    constants::entries()
        .into_iter()
        .find(|(entry, _)| *entry == name)
        .map_or(0.0, |(_, value)| value as f64)
}

/// Wraps the restricted functions of the binding `name` when the permission
/// model is on; any other binding, and any binding without the model, is left
/// as it is.
///
/// # Errors
///
/// Fails with the error of the script that wraps the functions.
pub(crate) fn guard(
    scope: &mut dyn Scope,
    environment: &Environment,
    name: &str,
    exports: Value,
) -> JsResult<()> {
    if !RESTRICTED.contains(&name) {
        return Ok(());
    }
    let state = permission::state(scope, environment);
    if !state.borrow().enabled() {
        return Ok(());
    }
    let bridge = scope.new_object()?;
    scope.set_named(bridge, "binding", exports)?;
    scope.set_string(bridge, "name", name)?;
    let write_mask = ((constant("O_WRONLY") as i64)
        | (constant("O_RDWR") as i64)
        | (constant("O_CREAT") as i64)
        | (constant("O_TRUNC") as i64)
        | (constant("O_APPEND") as i64)) as f64;
    scope.set_number(bridge, "writeMask", write_mask)?;
    scope.set_number(bridge, "readWrite", constant("O_RDWR"))?;
    scope.set_method(bridge, "has", 2, move |scope, call| {
        let scope_name = call.arg(scope, 0);
        let scope_name = scope.to_rust_string(scope_name)?;
        let reference = call.arg(scope, 1);
        let reference = match scope.kind(reference) {
            nurt_js::ValueKind::Undefined | nurt_js::ValueKind::Null => None,
            _ => Some(scope.to_rust_string(reference)?),
        };
        let allowed = state.borrow().allows(&scope_name, reference.as_deref());
        Ok(scope.boolean(allowed))
    })?;
    let global = scope.global();
    scope.set_named(global, "__nurtPermissionGuard", bridge)?;
    scope.eval_script(GUARD_SOURCE, &ScriptOptions::new("permission-guard.js"))?;
    Ok(())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
