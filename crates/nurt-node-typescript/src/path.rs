// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-node-typescript/src/path.rs
// Responsibility:   Decides whether and how a file is handled as TypeScript.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The decision of a loader about one file: is it TypeScript, which module
//! kind does it have, and is it allowed below `node_modules`.
//!
//! The rules are those of `lib/internal/modules/typescript.js`,
//! `lib/internal/modules/esm/get_format.js` and `BindingData::FindNodeModulesPackage`
//! of Node.js 26.14.0.

use std::path::Path;

use crate::error::TypeScriptError;
use crate::options::{ModuleKind, PackageType, TypeScriptExtension, TypeScriptOptions};

/// Whether the extension of `path` is one that Node.js 26 handles as
/// TypeScript: `.ts`, `.mts` or `.cts`.
///
/// This is the test on the name only. A loader that must also honor the
/// command-line flags and `node_modules` calls [`decide`].
#[must_use]
pub fn is_typescript_path(path: &Path) -> bool {
    TypeScriptExtension::from_path(path).is_some()
}

/// Whether `path` lies below a directory named `node_modules`.
///
/// This is the test of `isUnderNodeModules` in Node.js, the regular
/// expression `^(?:.*)[\\/]node_modules[\\/]`: the name must be bounded by a
/// separator on both sides, so a relative path that starts with `node_modules`
/// does not match. Both `/` and `\` are separators on every platform.
#[must_use]
pub fn is_under_node_modules(path: &Path) -> bool {
    let text = path.to_string_lossy();
    let bytes = text.as_bytes();
    let is_separator = |byte: u8| byte == b'/' || byte == b'\\';
    text.match_indices("node_modules").any(|(index, name)| {
        let before = index
            .checked_sub(1)
            .and_then(|position| bytes.get(position));
        let after = bytes.get(index + name.len());
        before.is_some_and(|byte| is_separator(*byte))
            && after.is_some_and(|byte| is_separator(*byte))
    })
}

/// Whether a file below `node_modules` belongs to a private package, by the
/// rule of Node.js 26.14.0 for `--experimental-strip-private-modules`.
///
/// The walk starts at `path` and goes up. At every directory named
/// `node_modules` the package root is the directory directly below it, or the
/// one below the scope directory when the first starts with `@`. Only the
/// `package.json` at the package root counts; nested `package.json` files
/// inside a package are ignored. `lookup` is called with each package root
/// and returns:
///
/// * `Some(true)` when `package.json` exists and has `"private": true`,
/// * `Some(false)` when it exists and the package is not private (the field is
///   missing or false),
/// * `None` when the root has no readable `package.json`.
///
/// A package that is not private anywhere in the chain denies the file (a
/// publishable package may bundle a private one). A root without
/// `package.json` is skipped (for example the store of pnpm). The file is
/// accepted when at least one package was found and all found are private.
pub fn is_inside_private_package(path: &Path, lookup: &dyn Fn(&Path) -> Option<bool>) -> bool {
    let mut current = Some(path);
    let mut child: Option<&Path> = None;
    let mut grandchild: Option<&Path> = None;
    let mut found_private = false;
    while let Some(directory) = current {
        let Some(parent) = directory.parent() else {
            break;
        };
        if directory
            .file_name()
            .is_some_and(|name| name == "node_modules")
        {
            let scoped = child
                .and_then(Path::file_name)
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with('@'));
            let root = if scoped { grandchild } else { child };
            let Some(root) = root else {
                return false;
            };
            match lookup(root) {
                Some(true) => found_private = true,
                Some(false) => return false,
                None => {}
            }
        }
        grandchild = child;
        child = Some(directory);
        current = Some(parent);
    }
    found_private
}

/// The result of [`decide`] for a file that the options allow.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Decision {
    /// The extension is not TypeScript; the loader handles the file as it
    /// handles any other file.
    NotTypeScript,
    /// The loader strips the types with [`crate::strip_types`].
    Strip {
        /// The extension of the file.
        extension: TypeScriptExtension,
        /// The module kind: [`ModuleKind::Detect`] means that the loader
        /// decides after the stripping, from the stripped code.
        kind: ModuleKind,
        /// The file lies below `node_modules` in a private package and the
        /// flag `--experimental-strip-private-modules` allowed it. Node.js
        /// emits the experimental warning `Type stripping in node_modules`
        /// in this case.
        in_node_modules: bool,
    },
}

/// Decides how a loader handles `path`.
///
/// * `options` holds the flags of the command line.
/// * `package_type` is the `type` of the nearest `package.json` of the file.
/// * `package_is_private` answers the question of
///   [`is_inside_private_package`]; it is called only for files below
///   `node_modules`, when `options.strip_private_modules` is set.
///
/// # Errors
///
/// * `ERR_UNKNOWN_FILE_EXTENSION` when the extension is TypeScript and
///   `options.strip_types` is off.
/// * `ERR_UNSUPPORTED_NODE_MODULES_TYPE_STRIPPING` when the file lies below
///   `node_modules` and `options.strip_private_modules` is off, or the file is
///   not inside a private package.
pub fn decide(
    path: &Path,
    options: &TypeScriptOptions,
    package_type: PackageType,
    package_is_private: &dyn Fn(&Path) -> Option<bool>,
) -> Result<Decision, TypeScriptError> {
    let Some(extension) = TypeScriptExtension::from_path(path) else {
        return Ok(Decision::NotTypeScript);
    };
    if !options.strip_types {
        return Err(TypeScriptError::unknown_extension(extension.as_str(), path));
    }
    let in_node_modules = is_under_node_modules(path);
    if in_node_modules
        && !(options.strip_private_modules && is_inside_private_package(path, package_is_private))
    {
        return Err(TypeScriptError::node_modules(path));
    }
    Ok(Decision::Strip {
        extension,
        kind: extension.module_kind(package_type),
        in_node_modules,
    })
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
