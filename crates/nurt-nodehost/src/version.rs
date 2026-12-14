// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-nodehost/src/version.rs
// Responsibility:   Version of Node.js that the node personality reports and the content of process.versions.
// Dependencies:     std
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Version of Node.js that the node personality reports.
//!
//! The constants hold the release line that the library layer targets: the
//! newest line with long-term support on the day the work started. The
//! library layer pins the same version in its own file; when the pin changes,
//! the constants here change with it, in the same commit.

/// Version of Node.js that `process.version` reports, without the `v` prefix.
pub const NODE_VERSION: &str = "26.14.0";

/// Value of `process.versions.modules`, the ABI version of native modules of
/// this release line.
pub const MODULES_ABI_VERSION: &str = "147";

/// Version of libuv whose error table and loop semantics the host follows;
/// the value of `process.versions.uv`.
pub const UV_VERSION: &str = "1.52.1";

/// Version of OpenSSL in the release of Node.js that the library layer
/// targets, whose behaviour the binding `crypto` follows; the value of
/// `process.versions.openssl`. The library of Node.js enables the modules
/// `crypto`, `https` and `tls` when this value is present.
pub const OPENSSL_VERSION: &str = "3.5.9";

/// `process.version`: the version with the `v` prefix.
pub fn version_string() -> String {
    format!("v{NODE_VERSION}")
}

/// Version of Nurt, the value of `process.versions.nurt`.
pub const NURT_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Content of `process.versions` that the host knows, in the order of Node:
/// `node`, `nurt`, the engine, `modules`, `openssl`, `uv`. `engine_name` and
/// `engine_version` come from [`nurt_js::EngineInfo`]; the library layer adds
/// the entries that other components own (`unicode`, `zlib`).
pub fn process_versions(engine_name: &str, engine_version: &str) -> Vec<(String, String)> {
    vec![
        ("node".to_owned(), NODE_VERSION.to_owned()),
        ("nurt".to_owned(), NURT_VERSION.to_owned()),
        (engine_key(engine_name), engine_version.to_owned()),
        ("modules".to_owned(), MODULES_ABI_VERSION.to_owned()),
        ("openssl".to_owned(), OPENSSL_VERSION.to_owned()),
        ("uv".to_owned(), UV_VERSION.to_owned()),
    ]
}

/// Key of the engine in `process.versions`: the name of the engine without
/// the suffix of the variant, so that QuickJS-ng appears as `quickjs`.
fn engine_key(engine_name: &str) -> String {
    let lower = engine_name.to_ascii_lowercase();
    let base = lower.strip_suffix("-ng").unwrap_or(&lower);
    base.to_owned()
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
