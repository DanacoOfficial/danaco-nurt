// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/third_party/nurt-node-lib/tests/registry.rs
// Responsibility:   Registry of the built-in modules: ids, builtinModules, exposure policy, kinds and payloads.
// Dependencies:     nurt_node_lib
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Registry of the built-in modules: the ids of the project scope are
//! present, `builtinModules` equals the list of the pinned Node version, the
//! exposure policy equals the table of `realm.js`, and the payload matches
//! the build mode.

// Tests stop at the first unexpected value by unwrapping or panicking.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::cognitive_complexity,
    reason = "tests report a failure by panicking and list their cases in one body"
)]

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use nurt_node_lib::{BuiltinKind, Payload};

fn manifest_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn golden(name: &str) -> Vec<String> {
    let path = manifest_dir().join("tests").join("data").join(name);
    fs::read_to_string(&path)
        .unwrap()
        .lines()
        .map(str::to_owned)
        .collect()
}

fn walk(directory: &Path, prefix: &str, ids: &mut Vec<String>) {
    for entry in fs::read_dir(directory).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name().into_string().unwrap();
        if entry.file_type().unwrap().is_dir() {
            walk(&entry.path(), &format!("{prefix}{name}/"), ids);
        } else if let Some(stem) = name.strip_suffix(".js") {
            ids.push(format!("{prefix}{stem}"));
        }
    }
}

/// The ids of the modules of the project scope: the public modules of
/// status P and Z, the modules of status W and N that still have a file in
/// `lib/`, and the internal scripts that the bootstrap and the host run.
const SCOPE_IDS: &[&str] = &[
    "assert",
    "assert/strict",
    "async_hooks",
    "buffer",
    "child_process",
    "cluster",
    "console",
    "constants",
    "crypto",
    "dgram",
    "diagnostics_channel",
    "dns",
    "dns/promises",
    "domain",
    "events",
    "fs",
    "fs/promises",
    "http",
    "http2",
    "https",
    "inspector",
    "module",
    "net",
    "os",
    "path",
    "path/posix",
    "path/win32",
    "perf_hooks",
    "process",
    "punycode",
    "querystring",
    "readline",
    "readline/promises",
    "repl",
    "stream",
    "stream/consumers",
    "stream/promises",
    "stream/web",
    "string_decoder",
    "sys",
    "test",
    "test/reporters",
    "timers",
    "timers/promises",
    "tls",
    "trace_events",
    "tty",
    "url",
    "util",
    "util/types",
    "v8",
    "vm",
    "wasi",
    "worker_threads",
    "zlib",
    "internal/per_context/primordials",
    "internal/per_context/domexception",
    "internal/per_context/messageport",
    "internal/bootstrap/realm",
    "internal/bootstrap/node",
    "internal/bootstrap/web/exposed-wildcard",
    "internal/bootstrap/web/exposed-window-or-worker",
    "internal/bootstrap/switches/is_main_thread",
    "internal/bootstrap/switches/is_not_main_thread",
    "internal/bootstrap/switches/does_own_process_state",
    "internal/bootstrap/switches/does_not_own_process_state",
    "internal/main/check_syntax",
    "internal/main/eval_stdin",
    "internal/main/eval_string",
    "internal/main/print_help",
    "internal/main/repl",
    "internal/main/run_main_module",
    "internal/main/test_runner",
    "internal/main/watch_mode",
    "internal/main/worker_thread",
    "internal/errors",
    "internal/util",
    "internal/util/inspect",
    "internal/util/types",
    "internal/validators",
    "internal/options",
    "internal/modules/cjs/loader",
    "internal/modules/esm/loader",
    "internal/process/pre_execution",
    "internal/process/task_queues",
    "internal/timers",
    "internal/url",
    "internal/streams/readable",
    "internal/fs/utils",
];

#[test]
fn version_equals_the_pinned_file() {
    let file = fs::read_to_string(manifest_dir().join("NODE_VERSION")).unwrap();
    assert_eq!(nurt_node_lib::node_version(), file.trim());
    assert_eq!(nurt_node_lib::version_tag(), format!("v{}", file.trim()));
}

#[test]
fn every_id_of_the_project_scope_is_present() {
    for id in SCOPE_IDS {
        assert!(nurt_node_lib::exists(id), "missing module {id}");
        let builtin = nurt_node_lib::find(id).unwrap();
        assert_eq!(builtin.id(), *id);
        assert_eq!(builtin.file_name(), format!("node:{id}"));
    }
}

#[test]
fn ids_are_sorted_unique_and_equal_to_the_directory() {
    let ids: Vec<&str> = nurt_node_lib::builtin_ids().collect();
    let mut sorted = ids.clone();
    sorted.sort_by_key(|id| id.as_bytes().to_vec());
    sorted.dedup();
    assert_eq!(ids, sorted);
    assert_eq!(ids.len(), nurt_node_lib::builtin_count());

    let mut on_disk = Vec::new();
    walk(&manifest_dir().join("lib"), "", &mut on_disk);
    on_disk.sort_by_key(|id| id.as_bytes().to_vec());
    assert_eq!(ids, on_disk);

    let expected = golden("vendored-ids.txt");
    assert_eq!(ids, expected);
}

/// The bundle of `undici` is the only module of `deps/` that is embedded: it
/// provides `fetch`, `WebSocket` and the classes of the Fetch standard.
#[test]
fn only_undici_is_embedded_from_deps() {
    let from_deps: Vec<&str> = nurt_node_lib::builtin_ids()
        .filter(|id| id.starts_with("internal/deps/"))
        .collect();
    assert_eq!(from_deps, ["internal/deps/undici/undici"]);
}

#[test]
fn builtin_modules_equals_the_list_of_node() {
    let list = nurt_node_lib::builtin_modules();
    assert_eq!(list, golden("builtin-modules.txt"));
    let unique: BTreeSet<&String> = list.iter().collect();
    assert_eq!(unique.len(), list.len());
    for name in [
        "fs",
        "path",
        "events",
        "zlib",
        "node:test",
        "node:test/reporters",
        "node:sea",
    ] {
        assert!(list.iter().any(|item| item == name), "{name} is not listed");
    }
    for name in [
        "test",
        "sea",
        "node:fs",
        "internal/errors",
        "sqlite",
        "node:sqlite",
    ] {
        assert!(!list.iter().any(|item| item == name), "{name} is listed");
    }
}

#[test]
fn exposure_follows_the_policy_of_realm_js() {
    assert!(nurt_node_lib::can_be_required_by_users("fs"));
    assert!(nurt_node_lib::can_be_required_without_scheme("fs"));
    assert!(nurt_node_lib::can_be_required_by_users("test"));
    assert!(!nurt_node_lib::can_be_required_without_scheme("test"));
    assert!(!nurt_node_lib::can_be_required_by_users("internal/errors"));
    assert!(!nurt_node_lib::can_be_required_by_users("sqlite"));
    assert!(!nurt_node_lib::can_be_required_by_users("no/such/module"));

    assert_eq!(nurt_node_lib::normalize_requirable_id("fs"), Some("fs"));
    assert_eq!(
        nurt_node_lib::normalize_requirable_id("node:fs"),
        Some("fs")
    );
    assert_eq!(nurt_node_lib::normalize_requirable_id("test"), None);
    assert_eq!(
        nurt_node_lib::normalize_requirable_id("node:test"),
        Some("test")
    );
    assert_eq!(
        nurt_node_lib::normalize_requirable_id("node:internal/errors"),
        None
    );
    assert_eq!(nurt_node_lib::normalize_requirable_id("node:nope"), None);
    assert!(nurt_node_lib::is_builtin("node:path"));
    assert!(!nurt_node_lib::is_builtin("node:nope"));

    let scheme_only = nurt_node_lib::scheme_only_ids();
    assert_eq!(scheme_only, ["sea", "test", "test/reporters"]);

    for builtin in nurt_node_lib::builtins() {
        assert_eq!(
            builtin.can_be_required_by_users(),
            nurt_node_lib::can_be_required_by_users(builtin.id())
        );
    }
}

#[test]
fn policies_equal_the_table_in_realm_js() {
    let realm = fs::read_to_string(manifest_dir().join("lib/internal/bootstrap/realm.js")).unwrap();
    for entry in nurt_node_lib::POLICIES {
        let option = entry
            .option
            .map_or_else(|| "null".to_owned(), |flag| format!("'{flag}'"));
        let row = format!("['{}', {}, {}],", entry.id, entry.scheme_only, option);
        assert!(realm.contains(&row), "realm.js has no row {row}");
    }
    let rows = realm
        .lines()
        .filter(|line| line.starts_with("  ['") && line.ends_with("],"))
        .count();
    assert_eq!(rows, nurt_node_lib::POLICIES.len());
}

#[test]
fn kinds_follow_the_classification_of_node() {
    let cases = [
        ("internal/bootstrap/realm", BuiltinKind::BootstrapRealm),
        ("internal/bootstrap/node", BuiltinKind::Bootstrap),
        (
            "internal/bootstrap/switches/is_main_thread",
            BuiltinKind::Bootstrap,
        ),
        ("internal/per_context/primordials", BuiltinKind::PerContext),
        ("internal/main/run_main_module", BuiltinKind::Main),
        ("internal/errors", BuiltinKind::Function),
        ("fs", BuiltinKind::Function),
    ];
    for (id, kind) in cases {
        assert_eq!(BuiltinKind::from_id(id), kind, "{id}");
        assert_eq!(nurt_node_lib::find(id).unwrap().kind(), kind, "{id}");
    }
    assert_eq!(
        BuiltinKind::Function.parameters(),
        [
            "exports",
            "require",
            "module",
            "process",
            "internalBinding",
            "primordials"
        ]
    );
    assert_eq!(
        BuiltinKind::BootstrapRealm.parameters(),
        [
            "process",
            "getLinkedBinding",
            "getInternalBinding",
            "primordials"
        ]
    );
    assert_eq!(
        BuiltinKind::Bootstrap.parameters(),
        ["process", "require", "internalBinding", "primordials"]
    );
    assert_eq!(
        BuiltinKind::Main.parameters(),
        BuiltinKind::Bootstrap.parameters()
    );
    assert_eq!(
        BuiltinKind::PerContext.parameters(),
        [
            "exports",
            "primordials",
            "privateSymbols",
            "perIsolateSymbols"
        ]
    );
}

#[test]
fn wrapper_keeps_the_line_numbers_of_the_body() {
    let wrapped = BuiltinKind::Function.wrap("'use strict';\nmodule.exports = 1;");
    assert!(wrapped.starts_with(
        "(function (exports, require, module, process, internalBinding, primordials) {'use strict';"
    ));
    assert!(wrapped.ends_with("module.exports = 1;\n})"));
    assert_eq!(wrapped.lines().count(), 3);
}

#[cfg(not(feature = "source"))]
#[test]
fn payload_is_bytecode_of_one_engine_version() {
    assert!(nurt_node_lib::has_bytecode());
    assert!(nurt_node_lib::bytecode_version().is_some());
    for builtin in nurt_node_lib::builtins() {
        match builtin.payload() {
            Payload::Bytecode(bytes) => assert!(!bytes.is_empty(), "{} is empty", builtin.id()),
            Payload::Source(_) => panic!("{} is text in a bytecode build", builtin.id()),
        }
    }
}

#[cfg(feature = "source")]
#[test]
fn payload_is_the_text_of_the_file() {
    assert!(!nurt_node_lib::has_bytecode());
    assert_eq!(nurt_node_lib::bytecode_version(), None);
    for builtin in nurt_node_lib::builtins() {
        let path = manifest_dir()
            .join("lib")
            .join(format!("{}.js", builtin.id()));
        let text = fs::read_to_string(path).unwrap();
        match builtin.payload() {
            Payload::Source(embedded) => assert_eq!(embedded, text, "{}", builtin.id()),
            Payload::Bytecode(_) => panic!("{} is bytecode in a source build", builtin.id()),
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
