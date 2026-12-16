// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-lib/src/policy.rs
// Responsibility:   Exposure policy of the public built-in modules: scheme-only ids and ids gated by an option.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Exposure policy of the public built-in modules.
//!
//! The table is the one of `builtinModulePolicies` in
//! `lib/internal/bootstrap/realm.js` of the pinned Node version. A module that
//! is *scheme-only* is reachable only as `node:<id>`; a module that is gated by
//! an option is not reachable until the option is on.

/// Exposure policy of one public module.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BuiltinPolicy {
    /// Id of the module, for example `"test"`.
    pub id: &'static str,
    /// The module can be required only with the `node:` prefix.
    pub scheme_only: bool,
    /// Command-line option that has to be on for the module to be public;
    /// `None` when no option gates it.
    pub option: Option<&'static str>,
}

/// Policies of the modules that are not plain public modules.
pub const POLICIES: &[BuiltinPolicy] = &[
    BuiltinPolicy {
        id: "bench",
        scheme_only: true,
        option: Some("--experimental-bench"),
    },
    BuiltinPolicy {
        id: "bench/reporters",
        scheme_only: true,
        option: Some("--experimental-bench"),
    },
    BuiltinPolicy {
        id: "dtls",
        scheme_only: true,
        option: Some("--experimental-dtls"),
    },
    BuiltinPolicy {
        id: "ffi",
        scheme_only: true,
        option: Some("--experimental-ffi"),
    },
    BuiltinPolicy {
        id: "sea",
        scheme_only: true,
        option: None,
    },
    BuiltinPolicy {
        id: "sqlite",
        scheme_only: true,
        option: Some("--experimental-sqlite"),
    },
    BuiltinPolicy {
        id: "quic",
        scheme_only: true,
        option: Some("--experimental-quic"),
    },
    BuiltinPolicy {
        id: "stream/iter",
        scheme_only: false,
        option: Some("--experimental-stream-iter"),
    },
    BuiltinPolicy {
        id: "test",
        scheme_only: true,
        option: None,
    },
    BuiltinPolicy {
        id: "test/reporters",
        scheme_only: true,
        option: None,
    },
    BuiltinPolicy {
        id: "vfs",
        scheme_only: true,
        option: Some("--experimental-vfs"),
    },
    BuiltinPolicy {
        id: "zlib/iter",
        scheme_only: false,
        option: Some("--experimental-stream-iter"),
    },
];

/// Policy of the module with the given id; `None` for a plain public module
/// and for ids that are not public.
pub fn policy(id: &str) -> Option<&'static BuiltinPolicy> {
    POLICIES.iter().find(|entry| entry.id == id)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
