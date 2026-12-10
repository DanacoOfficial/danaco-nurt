// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-resolve/tests/common/mod.rs
// Responsibility:   Helpers of the integration tests: resolvers on in-memory file systems.
// Dependencies:     nurt_node_resolve
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

#![allow(dead_code, reason = "each test binary uses a subset of the helpers")]
#![allow(clippy::expect_used, reason = "tests report a failure by panicking")]

use std::sync::Arc;

use nurt_node_resolve::{MemoryFs, PathStyle, ResolveError, ResolveOptions, Resolver};

/// Resolver on a POSIX in-memory tree; the working directory is `/app`.
pub(crate) fn build_resolver(build: impl FnOnce(&mut MemoryFs)) -> Resolver {
    build_resolver_with(build, |_| {})
}

/// Like [`build_resolver`], with a change of the options.
pub(crate) fn build_resolver_with(
    build: impl FnOnce(&mut MemoryFs),
    tune: impl FnOnce(&mut ResolveOptions),
) -> Resolver {
    let mut fs = MemoryFs::posix();
    build(&mut fs);
    let mut options = ResolveOptions::new(PathStyle::POSIX, "/app");
    tune(&mut options);
    Resolver::new(Arc::new(fs), options)
}

/// Resolver on a Windows in-memory tree; the working directory is `C:\app`.
pub(crate) fn build_windows_resolver(
    build: impl FnOnce(&mut MemoryFs),
    tune: impl FnOnce(&mut ResolveOptions),
) -> Resolver {
    let mut fs = MemoryFs::new(PathStyle::WINDOWS);
    build(&mut fs);
    let mut options = ResolveOptions::new(PathStyle::WINDOWS, "C:\\app");
    tune(&mut options);
    Resolver::new(Arc::new(fs), options)
}

/// URL that an ES module resolution returns.
pub(crate) fn esm_url(resolver: &Resolver, specifier: &str, parent: &str) -> String {
    resolver
        .esm_resolve(specifier, Some(parent))
        .expect("the specifier resolves")
        .url
        .to_string()
}

/// Error of an ES module resolution that must fail.
pub(crate) fn esm_error(resolver: &Resolver, specifier: &str, parent: &str) -> ResolveError {
    resolver
        .esm_resolve(specifier, Some(parent))
        .expect_err("the specifier does not resolve")
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
