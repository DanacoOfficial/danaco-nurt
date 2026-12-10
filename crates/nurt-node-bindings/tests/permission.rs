// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/tests/permission.rs
// Responsibility:   Test of the guards that the permission model puts on the file binding.
// Dependencies:     nurt_js, nurt_node_bindings
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Test of `--permission`: a read outside the allowed paths throws
//! `ERR_ACCESS_DENIED` with the permission and the resource, and a read inside
//! them is not stopped by the model.

// Tests stop at the first unexpected value by unwrapping or panicking.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::rc::Rc;

use nurt_js::{JsResult, Runtime, RuntimeOptions, Scope, ScopeExt, ScriptOptions};
use nurt_node_bindings::bindings::builtins;
use nurt_node_bindings::{
    Environment, EventLoop, LoopConfig, LoopCore, NodeFlags, ProcessConfig, ThreadRole,
    internal_binding,
};

/// The configuration of a process that runs with the permission model.
fn config() -> ProcessConfig {
    ProcessConfig {
        argv: vec!["node".to_owned()],
        exec_argv: vec!["--permission".to_owned(), "--allow-fs-read=/etc".to_owned()],
        exec_path: "/usr/local/bin/node".to_owned(),
        argv0: "node".to_owned(),
        title: "node".to_owned(),
        version: "v26.14.0".to_owned(),
        versions: vec![("node".to_owned(), "26.14.0".to_owned())],
        release_name: "node".to_owned(),
        flags: NodeFlags::default(),
    }
}

/// The code, the permission and the resource that a call of `source` throws.
fn thrown(source: &str) -> String {
    let runtime =
        Runtime::with_engine(nurt_js::default_engine(), &RuntimeOptions::default()).unwrap();
    let context = runtime.new_context().unwrap();
    context
        .run(|scope: &mut dyn Scope| -> JsResult<String> {
            let event_loop: Rc<dyn LoopCore> =
                Rc::new(EventLoop::new(LoopConfig::default()).unwrap());
            let environment =
                Environment::new(config(), event_loop, ThreadRole::Main).install(scope);
            builtins::initialize_per_context(scope)?;
            let exports = internal_binding(scope, &environment, "fs")?;
            let global = scope.global();
            scope.set_named(global, "binding", exports)?;
            let script = format!(
                "(() => {{ try {{ {source}; return 'none'; }} catch (e) {{ return [e.code, e.permission, e.resource].join('|'); }} }})()"
            );
            let value = scope.eval_script(&script, &ScriptOptions::new("permission-test.js"))?;
            scope.to_rust_string(value)
        })
        .unwrap()
}

#[test]
fn a_read_outside_the_allowed_paths_is_denied() {
    assert_eq!(
        thrown("binding.readFileUtf8('/usr/lib/os-release', 0)"),
        "ERR_ACCESS_DENIED|FileSystemRead|/usr/lib/os-release"
    );
    assert_ne!(
        thrown("binding.readFileUtf8('/etc/hostname', 0)"),
        "ERR_ACCESS_DENIED|FileSystemRead|/etc/hostname"
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
