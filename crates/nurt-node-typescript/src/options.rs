// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-node-typescript/src/options.rs
// Responsibility:   Command-line flags, module kinds and file extensions of TypeScript support.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Options of TypeScript support: the flags of the command line, the kinds of
//! module and the file extensions that Node.js 26 handles as TypeScript.

use std::path::Path;

/// The value of the field `type` of the nearest `package.json`.
///
/// The field decides the module system of `.ts` files in the same way as it
/// does for `.js` files. A value other than `module` and `commonjs`, and a
/// missing field, give [`PackageType::None`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PackageType {
    /// The nearest `package.json` has no usable `type` field, or no
    /// `package.json` exists.
    #[default]
    None,
    /// `"type": "module"`.
    Module,
    /// `"type": "commonjs"`.
    CommonJs,
}

impl PackageType {
    /// Maps the string value of the `type` field of `package.json`.
    ///
    /// `None` stands for a missing field, and so does any string other than
    /// `module` and `commonjs`.
    #[must_use]
    pub fn from_package_json_type(value: Option<&str>) -> Self {
        match value {
            Some("module") => Self::Module,
            Some("commonjs") => Self::CommonJs,
            _ => Self::None,
        }
    }
}

/// The module system in which the stripped code runs.
///
/// The kind is a property of the file, not an input of the parser: Node.js
/// strips types with the same parse mode for all three kinds and decides the
/// module system before (`.mts`, `.cts`, `.ts` with `type`) or after (`.ts`
/// without `type`) the stripping.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ModuleKind {
    /// ES module (`.mts`, or `.ts` below `"type": "module"`).
    Module,
    /// CommonJS module (`.cts`, or `.ts` below `"type": "commonjs"`).
    CommonJs,
    /// `.ts` without a `type` field: the loader strips the types first and
    /// then detects the module system from the stripped code, as Node.js
    /// does.
    #[default]
    Detect,
}

impl ModuleKind {
    /// Name of the module format of Node.js for this kind, as used by the
    /// ES module loader (`module-typescript`, `commonjs-typescript`).
    ///
    /// Returns `None` for [`ModuleKind::Detect`], whose format is known only
    /// after the stripping.
    #[must_use]
    pub const fn format_name(self) -> Option<&'static str> {
        match self {
            Self::Module => Some("module-typescript"),
            Self::CommonJs => Some("commonjs-typescript"),
            Self::Detect => None,
        }
    }
}

/// A file extension that Node.js 26 handles by type stripping.
///
/// The extension `.tsx` is not part of the set: it is not supported.
/// Extensions are compared as written, in lower case, as `path.extname`
/// does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TypeScriptExtension {
    /// `.ts`: the module system follows `type` in `package.json`.
    Ts,
    /// `.mts`: always an ES module.
    Mts,
    /// `.cts`: always CommonJS.
    Cts,
}

impl TypeScriptExtension {
    /// Returns the extension of `path` when it is `.ts`, `.mts` or `.cts`.
    ///
    /// A file name that consists of the extension only (`.ts`) has the
    /// extension `""` for `path.extname` and is not TypeScript there; in this
    /// function the name `.ts` is treated the same way.
    #[must_use]
    pub fn from_path(path: &Path) -> Option<Self> {
        match path.extension()?.to_str()? {
            "ts" => Some(Self::Ts),
            "mts" => Some(Self::Mts),
            "cts" => Some(Self::Cts),
            _ => None,
        }
    }

    /// The extension with the leading dot, for messages.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ts => ".ts",
            Self::Mts => ".mts",
            Self::Cts => ".cts",
        }
    }

    /// The module kind of a file with this extension below a package of the
    /// given type.
    #[must_use]
    pub const fn module_kind(self, package_type: PackageType) -> ModuleKind {
        match self {
            Self::Mts => ModuleKind::Module,
            Self::Cts => ModuleKind::CommonJs,
            Self::Ts => match package_type {
                PackageType::Module => ModuleKind::Module,
                PackageType::CommonJs => ModuleKind::CommonJs,
                PackageType::None => ModuleKind::Detect,
            },
        }
    }
}

/// A command-line flag that concerns TypeScript support.
///
/// Boolean options of Node.js take the form `--name` and `--no-name`; when
/// the same option is given more than once, the last occurrence wins.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TypeScriptFlag {
    /// `--strip-types` and `--experimental-strip-types`: turn type stripping
    /// on. Stripping is on by default, so the flag changes nothing unless it
    /// follows `--no-strip-types`.
    EnableStripTypes,
    /// `--no-strip-types` and `--no-experimental-strip-types`: turn type
    /// stripping off.
    DisableStripTypes,
    /// `--experimental-strip-private-modules`: allow type stripping for files
    /// of private packages below `node_modules`.
    EnableStripPrivateModules,
    /// `--no-experimental-strip-private-modules`: restore the default.
    DisableStripPrivateModules,
}

impl TypeScriptFlag {
    /// Recognizes one command-line argument.
    ///
    /// Returns `None` for every argument that is not one of the flags above,
    /// including values with `=`: these options take no value.
    #[must_use]
    pub fn parse(argument: &str) -> Option<Self> {
        match argument {
            "--strip-types" | "--experimental-strip-types" => Some(Self::EnableStripTypes),
            "--no-strip-types" | "--no-experimental-strip-types" => Some(Self::DisableStripTypes),
            "--experimental-strip-private-modules" => Some(Self::EnableStripPrivateModules),
            "--no-experimental-strip-private-modules" => Some(Self::DisableStripPrivateModules),
            _ => None,
        }
    }

    /// Whether `argument` names a flag that Node.js 26 removed.
    ///
    /// `--experimental-transform-types` was removed in Node.js 26.0.0. The
    /// command-line parser of the host rejects it as a bad option with exit
    /// code 9, as Node.js does.
    #[must_use]
    pub fn is_removed_flag(argument: &str) -> bool {
        argument == "--experimental-transform-types"
    }
}

/// Settings of TypeScript support that come from the command line.
///
/// The default is the behavior of Node.js 26 without flags: type stripping on,
/// no stripping inside `node_modules`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TypeScriptOptions {
    /// Type stripping is on. When it is off, `.ts`, `.mts` and `.cts` files
    /// are refused with `ERR_UNKNOWN_FILE_EXTENSION`.
    pub strip_types: bool,
    /// Files of private packages below `node_modules` may be stripped.
    pub strip_private_modules: bool,
}

impl Default for TypeScriptOptions {
    /// Returns the options that strip types and leave private modules untouched.
    fn default() -> Self {
        Self {
            strip_types: true,
            strip_private_modules: false,
        }
    }
}

impl TypeScriptOptions {
    /// Applies one flag.
    pub fn apply(&mut self, flag: TypeScriptFlag) {
        match flag {
            TypeScriptFlag::EnableStripTypes => self.strip_types = true,
            TypeScriptFlag::DisableStripTypes => self.strip_types = false,
            TypeScriptFlag::EnableStripPrivateModules => self.strip_private_modules = true,
            TypeScriptFlag::DisableStripPrivateModules => self.strip_private_modules = false,
        }
    }

    /// Builds the options from command-line arguments, in order. Arguments
    /// that are not TypeScript flags are ignored.
    #[must_use]
    pub fn from_arguments<'a, I>(arguments: I) -> Self
    where
        I: IntoIterator<Item = &'a str>,
    {
        let mut options = Self::default();
        for argument in arguments {
            if let Some(flag) = TypeScriptFlag::parse(argument) {
                options.apply(flag);
            }
        }
        options
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
