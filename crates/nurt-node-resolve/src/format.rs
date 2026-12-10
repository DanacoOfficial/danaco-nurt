// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-resolve/src/format.rs
// Responsibility:   Module formats and the result of the format determination.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Module formats.
//!
//! The format of a file decides how a loader runs it. [`ModuleFormat`] names
//! the formats of Node.js. [`FileFormat`] is the result of the determination
//! for a path: a known format, a request for syntax detection (a file with
//! the extension `.js` or no extension in a package without a `type` field is
//! CommonJS or an ES module, and only its source tells which), or an
//! extension that has no format.

/// Format of a module, with the names that Node.js uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ModuleFormat {
    /// `builtin`: a module of Node.js itself.
    Builtin,
    /// `commonjs`.
    CommonJs,
    /// `module`: an ES module.
    Module,
    /// `json`.
    Json,
    /// `wasm`: a WebAssembly module.
    Wasm,
    /// `addon`: a native addon.
    Addon,
    /// `module-typescript`: an ES module in TypeScript.
    ModuleTypeScript,
    /// `commonjs-typescript`: a CommonJS module in TypeScript.
    CommonJsTypeScript,
}

impl ModuleFormat {
    /// The name of the format.
    pub const fn as_str(self) -> &'static str {
        match self {
            ModuleFormat::Builtin => "builtin",
            ModuleFormat::CommonJs => "commonjs",
            ModuleFormat::Module => "module",
            ModuleFormat::Json => "json",
            ModuleFormat::Wasm => "wasm",
            ModuleFormat::Addon => "addon",
            ModuleFormat::ModuleTypeScript => "module-typescript",
            ModuleFormat::CommonJsTypeScript => "commonjs-typescript",
        }
    }
}

/// Result of the format determination for a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FileFormat {
    /// The format follows from the path and the `package.json` that governs
    /// it.
    Known(ModuleFormat),
    /// The path does not decide the format. The loader reads the source and
    /// detects the syntax: ES module syntax (`import`, `export`, top-level
    /// `await`, `import.meta`, or a top-level declaration of a CommonJS
    /// wrapper variable) makes it an ES module, anything else CommonJS. For
    /// TypeScript the types are stripped first.
    NeedsDetection,
    /// The extension has no format. Loading such a file fails with
    /// `ERR_UNKNOWN_FILE_EXTENSION`.
    Unknown,
}

impl FileFormat {
    /// The format when it is known.
    pub const fn known(self) -> Option<ModuleFormat> {
        match self {
            FileFormat::Known(format) => Some(format),
            _ => None,
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
