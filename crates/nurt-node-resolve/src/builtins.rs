// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-resolve/src/builtins.rs
// Responsibility:   List of the built-in modules of Node.js and the rules of their names.
// Dependencies:     std
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Built-in modules.
//!
//! [`Builtins`] knows the public built-in modules of the pinned line of Node.js
//! and the rules by which a request names one:
//!
//! * most modules are reachable with and without the `node:` prefix;
//! * the modules that are only reachable with the prefix (`node:test`,
//!   `node:test/reporters`, `node:sea`, `node:sqlite` and the other
//!   experimental ones) are rejected without it;
//! * some modules exist only when an experimental option is enabled
//!   (`--experimental-sqlite` for `node:sqlite`).
//!
//! The list mirrors `lib/` of the pinned release, minus the internal modules.

use std::collections::BTreeSet;

/// Public modules that are reachable with and without the `node:` prefix.
const SCHEMELESS: &[&str] = &[
    "_http_agent",
    "_http_client",
    "_http_common",
    "_http_incoming",
    "_http_outgoing",
    "_http_server",
    "_tls_common",
    "_tls_wrap",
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
    "inspector/promises",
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
];

/// Public modules that are only reachable with the `node:` prefix and exist
/// without any option.
const SCHEME_ONLY: &[&str] = &["sea", "test", "test/reporters"];

/// Modules that exist only when an experimental option is enabled. The flag
/// is the option; `true` in the second column marks a module that is also
/// reachable only with the prefix.
const OPTION_GATED: &[(&str, bool, &str)] = &[
    ("bench", true, "--experimental-bench"),
    ("bench/reporters", true, "--experimental-bench"),
    ("dtls", true, "--experimental-dtls"),
    ("ffi", true, "--experimental-ffi"),
    ("quic", true, "--experimental-quic"),
    ("sqlite", true, "--experimental-sqlite"),
    ("stream/iter", false, "--experimental-stream-iter"),
    ("vfs", true, "--experimental-vfs"),
    ("zlib/iter", false, "--experimental-stream-iter"),
];

/// Options of the gated modules that are enabled unless the command line
/// disables them (`--no-experimental-sqlite`).
const DEFAULT_ENABLED_OPTIONS: &[&str] = &["--experimental-sqlite"];

/// Rules of the names of built-in modules.
#[derive(Clone, Debug)]
pub struct Builtins {
    enabled_options: BTreeSet<String>,
}

impl Default for Builtins {
    /// Creates the default set of built-in modules.
    fn default() -> Builtins {
        Builtins::new()
    }
}

impl Builtins {
    /// Built-in modules with the default options: `node:sqlite` exists,
    /// the other gated modules do not.
    pub fn new() -> Builtins {
        Builtins {
            enabled_options: DEFAULT_ENABLED_OPTIONS
                .iter()
                .map(|option| (*option).to_string())
                .collect(),
        }
    }

    /// Built-in modules after the command line enabled the options in
    /// `enable` (for example `--experimental-vfs`) and disabled those in
    /// `disable` (for example `--experimental-sqlite`, given as
    /// `--no-experimental-sqlite`).
    pub fn with_options<E, D, S>(enable: E, disable: D) -> Builtins
    where
        E: IntoIterator<Item = S>,
        D: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let mut builtins = Builtins::new();
        for option in enable {
            builtins.enabled_options.insert(option.into());
        }
        for option in disable {
            let name: String = option.into();
            builtins.enabled_options.remove(&name);
        }
        builtins
    }

    /// `true` when `id` (without prefix) names a module that exists.
    pub fn can_be_required(&self, id: &str) -> bool {
        if SCHEMELESS.contains(&id) || SCHEME_ONLY.contains(&id) {
            return true;
        }
        OPTION_GATED
            .iter()
            .any(|(name, _, option)| *name == id && self.enabled_options.contains(*option))
    }

    /// `true` when `id` names a module that exists and may be requested
    /// without the `node:` prefix.
    pub fn can_be_required_without_scheme(&self, id: &str) -> bool {
        if SCHEMELESS.contains(&id) {
            return true;
        }
        OPTION_GATED.iter().any(|(name, scheme_only, option)| {
            *name == id && !*scheme_only && self.enabled_options.contains(*option)
        })
    }

    /// The identifier that a request names, or `None`.
    ///
    /// A request with the `node:` prefix names the module of the remainder;
    /// a request without it names the module only when the module may be
    /// requested without the prefix. The identifier has no prefix.
    pub fn normalize_requirable_id(&self, request: &str) -> Option<String> {
        if let Some(id) = request.strip_prefix("node:") {
            return self.can_be_required(id).then(|| id.to_string());
        }
        self.can_be_required_without_scheme(request)
            .then(|| request.to_string())
    }

    /// `module.isBuiltin(request)`.
    pub fn is_builtin(&self, request: &str) -> bool {
        self.normalize_requirable_id(request).is_some()
    }

    /// The names that `module.builtinModules` lists: the modules that may be
    /// requested without the prefix, and the prefix-only modules with the
    /// prefix, in alphabetical order.
    pub fn all_module_ids(&self) -> Vec<String> {
        let mut ids: BTreeSet<String> = SCHEMELESS.iter().map(|id| (*id).to_string()).collect();
        for id in SCHEME_ONLY {
            ids.insert(format!("node:{id}"));
        }
        for (name, scheme_only, option) in OPTION_GATED {
            if !self.enabled_options.contains(*option) {
                continue;
            }
            if *scheme_only {
                ids.insert(format!("node:{name}"));
            } else {
                ids.insert((*name).to_string());
            }
        }
        ids.into_iter().collect()
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
