// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-contracts::reproducible
// Responsibility:   Reproducible directories: the directories that a build recreates and that the trash does not keep.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Reproducible directories: the directories that a build recreates and that
//! the trash does not keep.
//!
//! A directory of installed dependencies or of build output is large and is
//! recreated by the next build, so `remove` deletes it at once, without a
//! copy in the trash, and the result says that the directory can be recreated.
//! A directory is reproducible when it is
//!
//! - named `node_modules`, or
//! - marked as a cache by a `CACHEDIR.TAG` file that starts with the
//!   signature of the cache directory tagging specification, as the build
//!   directory of `cargo` is wherever the project configures it, or
//! - named `target` and lies next to a `Cargo.toml` or a `pom.xml`.

use std::io::Read;

use crate::fs::{AbsPath, FileKind, Follow, Fs};

/// Name of the directory of installed dependencies.
const DEPENDENCY_DIRECTORY: &str = "node_modules";

/// Name of the build output directory of `cargo` and `maven`.
const BUILD_DIRECTORY: &str = "target";

/// Files next to a `target` directory that show it holds build output.
const BUILD_MANIFESTS: [&str; 2] = ["Cargo.toml", "pom.xml"];

/// Name of the tag file of a cache directory.
const CACHE_TAG: &str = "CACHEDIR.TAG";

/// Signature that starts a tag file of a cache directory.
const CACHE_TAG_SIGNATURE: &[u8] = b"Signature: 8a477f597d28d172789f06886806bc55";

/// Whether `path` is a directory that a build recreates (see the module
/// description). A link to a directory is not one, and a path that cannot be
/// read is not one.
#[must_use]
pub fn is_reproducible_directory(fs: &dyn Fs, path: &AbsPath) -> bool {
    let is_directory = fs
        .metadata(path, Follow::NoFollow)
        .is_ok_and(|meta| meta.kind == FileKind::Directory);
    is_directory
        && (has_name(path, DEPENDENCY_DIRECTORY)
            || has_cache_tag(fs, path)
            || is_build_output(fs, path))
}

/// Whether the last component of `path` is `name`.
fn has_name(path: &AbsPath, name: &str) -> bool {
    path.file_name().is_some_and(|found| found == name)
}

/// Whether the directory `path` holds a tag file of a cache directory.
fn has_cache_tag(fs: &dyn Fs, path: &AbsPath) -> bool {
    let Ok(tag) = path.join_name(CACHE_TAG) else {
        return false;
    };
    let Ok(mut handle) = fs.open_read(&tag) else {
        return false;
    };
    let mut start = vec![0_u8; CACHE_TAG_SIGNATURE.len()];
    handle.read_exact(&mut start).is_ok() && start == CACHE_TAG_SIGNATURE
}

/// Whether `path` is named `target` and lies next to a build manifest.
fn is_build_output(fs: &dyn Fs, path: &AbsPath) -> bool {
    if !has_name(path, BUILD_DIRECTORY) {
        return false;
    }
    let Some(parent) = path.parent() else {
        return false;
    };
    BUILD_MANIFESTS.iter().any(|manifest| {
        parent
            .join_name(manifest)
            .is_ok_and(|found| fs.metadata(&found, Follow::NoFollow).is_ok())
    })
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
