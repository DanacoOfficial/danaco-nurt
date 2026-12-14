// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/permission.rs
// Responsibility:   The internalBinding('permission') binding: the permission model of Node.js (--permission) and the guards of the bindings that it restricts.
// Dependencies:     nurt_js, crate::environment, crate::bindings::permission_guard
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `permission` binding.
//!
//! The permission model of Node.js starts with `--permission`. Then a program
//! may read and write files only below the paths of `--allow-fs-read` and
//! `--allow-fs-write` (`*` allows everything, a value ending in `*` is a
//! prefix, several values are separated by commas or given in several flags),
//! and may start child processes, workers, addons and WASI instances only
//! with `--allow-child-process`, `--allow-worker`, `--allow-addons` and
//! `--allow-wasi`. Without `--permission` everything is allowed.
//!
//! The binding answers `has(scope, reference)` and `drop(scope, reference)`.
//! The restricted bindings (`fs`, `fs_dir`, `spawn_sync`, `process_wrap`,
//! `worker`, `wasi` and `process_methods`) are wrapped by
//! the private module `permission_guard` when the model is on, so that a refused call
//! throws `ERR_ACCESS_DENIED` before it reaches the operating system.

use std::cell::RefCell;
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;

use nurt_js::{CallInfo, JsResult, Scope, ScopeExt, Value, ValueKind};

use crate::environment::Environment;

/// Key of the state in the data of the host of the runtime.
const STATE_KEY: &str = "nurt.permission";

/// The paths that a scope allows.
#[derive(Debug, Clone, Default)]
struct Paths {
    everything: bool,
    entries: Vec<String>,
}

impl Paths {
    /// Whether `path`, already resolved, is allowed: an entry that ends in
    /// `*` is a prefix, any other entry allows itself and what is below it.
    fn allows(&self, path: &Path) -> bool {
        self.everything
            || self
                .entries
                .iter()
                .any(|entry| match entry.strip_suffix('*') {
                    Some(prefix) => path
                        .to_string_lossy()
                        .starts_with(&*resolve(prefix).to_string_lossy()),
                    None => path.starts_with(resolve(entry)),
                })
    }

    /// Adds the values of one flag: separated by commas, `*` for everything.
    fn add(&mut self, values: &str) {
        for value in values
            .split(',')
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            if value == "*" {
                self.everything = true;
            } else {
                self.entries.push(value.to_owned());
            }
        }
    }
}

/// What the permission model allows.
#[derive(Debug, Clone, Default)]
pub(crate) struct Permissions {
    enabled: bool,
    read: Paths,
    write: Paths,
    child: bool,
    worker: bool,
    addons: bool,
    wasi: bool,
}

/// `path` made absolute against the current directory, without `.` and `..`.
fn resolve(path: &str) -> PathBuf {
    let given = Path::new(path);
    let absolute = if given.is_absolute() {
        given.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(given)
    };
    let mut resolved = PathBuf::new();
    for part in absolute.components() {
        match part {
            Component::ParentDir => {
                resolved.pop();
            }
            Component::CurDir => {}
            other => resolved.push(other.as_os_str()),
        }
    }
    resolved
}

impl Permissions {
    /// Whether the model is on.
    pub(crate) fn enabled(&self) -> bool {
        self.enabled
    }

    /// The model that the options of the command line state.
    fn from_options(exec_argv: &[String]) -> Self {
        let mut permissions = Self::default();
        let mut arguments = exec_argv.iter();
        while let Some(argument) = arguments.next() {
            let (name, value) = match argument.split_once('=') {
                Some((name, value)) => (name, Some(value.to_owned())),
                None => (argument.as_str(), None),
            };
            match name {
                "--permission" | "--experimental-permission" => permissions.enabled = true,
                "--allow-child-process" => permissions.child = true,
                "--allow-worker" => permissions.worker = true,
                "--allow-addons" => permissions.addons = true,
                "--allow-wasi" => permissions.wasi = true,
                "--allow-fs-read" | "--allow-fs-write" => {
                    let value = value
                        .or_else(|| arguments.next().cloned())
                        .unwrap_or_default();
                    if name == "--allow-fs-read" {
                        permissions.read.add(&value);
                    } else {
                        permissions.write.add(&value);
                    }
                }
                _ => {}
            }
        }
        permissions
    }

    /// Whether `scope` is allowed for `reference` (a path of a file scope);
    /// without a reference a file scope is allowed only when it allows every
    /// path.
    pub(crate) fn allows(&self, scope: &str, reference: Option<&str>) -> bool {
        if !self.enabled {
            return true;
        }
        let paths = |paths: &Paths| match reference {
            Some(reference) => paths.allows(&resolve(reference)),
            None => paths.everything,
        };
        match scope {
            "fs" => self.read.everything && self.write.everything,
            "fs.read" => paths(&self.read),
            "fs.write" => paths(&self.write),
            "child" => self.child,
            "worker" => self.worker,
            "addon" => self.addons,
            "wasi" => self.wasi,
            _ => false,
        }
    }

    /// Removes the allowance of `scope`: all of it, or the entry that names
    /// `reference`.
    fn drop_scope(&mut self, scope: &str, reference: Option<&str>) {
        let remove = |paths: &mut Paths| match reference {
            Some(reference) => paths
                .entries
                .retain(|entry| resolve(entry) != resolve(reference)),
            None => *paths = Paths::default(),
        };
        match scope {
            "fs" => {
                remove(&mut self.read);
                remove(&mut self.write);
            }
            "fs.read" => remove(&mut self.read),
            "fs.write" => remove(&mut self.write),
            "child" => self.child = false,
            "worker" => self.worker = false,
            "addon" => self.addons = false,
            "wasi" => self.wasi = false,
            _ => {}
        }
    }
}

/// The state of the runtime of `scope`, made from the options of the process
/// the first time it is needed.
pub(crate) fn state(scope: &mut dyn Scope, environment: &Environment) -> Rc<RefCell<Permissions>> {
    if let Some(state) = scope.host_data_as::<RefCell<Permissions>>(STATE_KEY) {
        return state;
    }
    let state = Rc::new(RefCell::new(Permissions::from_options(
        &environment.config().exec_argv,
    )));
    scope.set_host_data(STATE_KEY, state.clone());
    state
}

/// The scope and the optional reference of the arguments of `has` and `drop`.
fn arguments(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<(String, Option<String>)> {
    let name = call.arg(scope, 0);
    let name = scope.to_rust_string(name)?;
    let reference = call.arg(scope, 1);
    let reference = match scope.kind(reference) {
        ValueKind::Undefined | ValueKind::Null => None,
        _ => Some(scope.to_rust_string(reference)?),
    };
    Ok((name, reference))
}

/// Defines `has` and `drop` on the exports object.
pub fn register(scope: &mut dyn Scope, environment: &Environment, exports: Value) -> JsResult<()> {
    let state = state(scope, environment);
    let reader = state.clone();
    scope.set_method(exports, "has", 2, move |scope, call| {
        let (name, reference) = arguments(scope, call)?;
        let allowed = reader.borrow().allows(&name, reference.as_deref());
        Ok(scope.boolean(allowed))
    })?;
    scope.set_method(exports, "drop", 2, move |scope, call| {
        let (name, reference) = arguments(scope, call)?;
        state.borrow_mut().drop_scope(&name, reference.as_deref());
        Ok(scope.undefined())
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::Permissions;

    /// The options of the command line make the model: paths by flag, with a
    /// comma list, a prefix and a value in the next argument.
    fn model(arguments: &[&str]) -> Permissions {
        let arguments: Vec<String> = arguments.iter().map(|text| (*text).to_owned()).collect();
        Permissions::from_options(&arguments)
    }

    /// Without `--permission` everything is allowed; with it only what a flag
    /// names, and a path outside an allowed directory, a path that climbs out
    /// of it with `..` and a prefix that is not a directory are refused.
    #[test]
    fn the_flags_decide_what_is_allowed() {
        assert!(model(&[]).allows("fs.write", Some("/etc/passwd")));
        let on = model(&[
            "--permission",
            "--allow-fs-read=/srv/app,/tmp/data*",
            "--allow-fs-write",
            "/srv/out",
            "--allow-child-process",
        ]);
        assert!(on.allows("fs.read", Some("/srv/app/src/a.rs")));
        assert!(on.allows("fs.read", Some("/tmp/data-1/x")));
        assert!(!on.allows("fs.read", Some("/srv/app/../secret")));
        assert!(!on.allows("fs.read", Some("/srv/application")));
        assert!(on.allows("fs.write", Some("/srv/out/a")));
        assert!(!on.allows("fs.write", Some("/srv/app/a")));
        assert!(on.allows("child", None) && !on.allows("worker", None));
        assert!(!on.allows("fs.read", None));
        assert!(model(&["--permission", "--allow-fs-read=*"]).allows("fs.read", None));
    }

    /// `drop` removes the allowance of a scope or of one path.
    #[test]
    fn a_dropped_allowance_is_gone() {
        let mut on = model(&["--permission", "--allow-fs-read=/a,/b", "--allow-worker"]);
        on.drop_scope("fs.read", Some("/a"));
        assert!(!on.allows("fs.read", Some("/a/x")) && on.allows("fs.read", Some("/b/x")));
        on.drop_scope("worker", None);
        assert!(!on.allows("worker", None));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
