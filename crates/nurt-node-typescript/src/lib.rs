// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-typescript
// Responsibility:   TypeScript type stripping with the behavior of Node.js 26 for the Node host.
// Dependencies:     swc_ts_fast_strip, swc_common, serde_json
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! TypeScript type stripping with the behavior of Node.js 26.
//!
//! Node.js 26 runs `.ts`, `.mts` and `.cts` files by replacing the type syntax
//! with whitespace. No type is checked, `tsconfig.json` is not read, and no
//! source map is produced, because every remaining token stays at its original
//! line and column. This crate does the same replacement in Rust, with the
//! same parser, the same output and the same errors, so that a TypeScript
//! program runs the same way under `node` and under Nurt.
//!
//! # Interface
//!
//! | Item | Use |
//! |---|---|
//! | [`strip_types`] | the replacement: source text in, [`StrippedSource`] or [`TypeScriptError`] out |
//! | [`TypeScriptError`], [`TypeScriptErrorCode`] | the errors with the codes and messages of Node.js |
//! | [`TypeScriptOptions`], [`TypeScriptFlag`] | the flags `--no-strip-types`, `--experimental-strip-types`, `--experimental-strip-private-modules` |
//! | [`is_typescript_path`], [`decide`] | the decision of a loader about one file |
//! | [`PackageType`], [`ModuleKind`], [`TypeScriptExtension`] | the module system of a file |
//!
//! # Choice of the library
//!
//! Two Rust libraries can parse TypeScript: the crates of SWC and the crates
//! of oxc. The choice is `swc_ts_fast_strip`, the library that Node.js itself
//! uses (through the `amaro` module, in the mode `strip-only`), pinned to the
//! version of Node.js 26.14.0.
//!
//! | Criterion | `swc_ts_fast_strip` 59.0.1 | `oxc_parser` and `oxc_transformer` 0.161.0 |
//! |---|---|---|
//! | Result equal to Node.js | the same code as `amaro` 1.3.0 of Node.js 26.14.0: types replaced by spaces, line terminators and UTF-16 offsets kept, `;` written where removing a statement would join two lines | `oxc_transformer` has no mode that keeps the layout: it removes the types from the tree, and `oxc_codegen` prints new code, which moves tokens and needs a source map |
//! | Errors equal to Node.js | diagnostics with the code `UnsupportedSyntax` or `InvalidSyntax` and the messages that Node.js prints | `enum` and `namespace` are compiled (`typescript/enum.rs`, `typescript/namespace.rs`), not refused, so `ERR_UNSUPPORTED_TYPESCRIPT_SYNTAX` needs an own checker |
//! | Own code needed | the diagnostic handler of this crate | an eraser over the tree with the repair of automatic semicolon insertion and the diagnostics: the work that `swc_ts_fast_strip` already does, to be kept equal to Node.js |
//! | License | Apache-2.0 (allowed by `deny.toml`) | MIT (allowed by `deny.toml`) |
//! | Dependencies | 168 crates in the lock file of `swc_ts_fast_strip` 59.0.1 (all platforms), including the SWC transform and code generator crates that it links for its other mode | `oxc_transformer` 0.161.0 has 23 direct dependencies; the parser and the code generator come on top |
//! | Rust version | none declared in the manifest | 1.98.0 (equal to the workspace) |
//! | Currency | 59.0.1 of 2026-10-15 is the pinned one; the latest is 61.0.0 of 2026-11-20; releases every one to three weeks | version 0.161.0 of 2026-11-30; weekly releases |
//!
//! `swc_ts_fast_strip` has more dependencies than a parser alone because it
//! also contains the `transform` mode, which this crate does not call. The
//! exact pins (`swc_ts_fast_strip =59.0.1`, `swc_common =26.0.0`) are the ones
//! of `amaro` 1.3.0, the module inside Node.js 26.14.0; they are updated
//! together with the pinned Node.js version, never separately, because the
//! SWC crates build only in the combinations that the project publishes.
//!
//! # Behavior
//!
//! * Types, `interface`, `type`, `declare`, `import type`, `export type`,
//!   inline `type` modifiers, generics, `as`, `satisfies`, `!`, access
//!   modifiers, `abstract`, `implements` and optional markers are replaced by
//!   spaces; line terminators stay where they are.
//! * `enum`, `namespace` with runtime code, parameter properties,
//!   `import a = b.c`, `export =`, `<T>expr` and the keyword `module` give
//!   [`TypeScriptErrorCode::UnsupportedSyntax`]. Decorators parse and stay in
//!   the output; the engine rejects them at run time, as V8 does.
//! * A syntax error gives [`TypeScriptErrorCode::InvalidSyntax`].
//! * `tsconfig.json` is not read.
//!
//! # How a loader calls the crate
//!
//! The loaders of the Node host (the CJS loader and the ES module loader)
//! follow the same steps for every file:
//!
//! 1. Build [`TypeScriptOptions`] once from the command line and from
//!    `NODE_OPTIONS`: for every argument call [`TypeScriptFlag::parse`] and
//!    [`TypeScriptOptions::apply`], or use [`TypeScriptOptions::from_arguments`].
//!    The flag `--experimental-transform-types` is rejected by the option
//!    parser of the host, which asks [`TypeScriptFlag::is_removed_flag`].
//! 2. For a file about to be loaded call [`decide`] with the path, the options,
//!    the [`PackageType`] of the nearest `package.json` and a closure that reads
//!    `package.json` at a package root below `node_modules` (see
//!    [`is_inside_private_package`]). `Decision::NotTypeScript` leaves the file
//!    to the normal loader; an error is thrown as it is (its code, class and
//!    message come from [`TypeScriptError`]).
//! 3. For `Decision::Strip` read the file as UTF-8 text and call
//!    [`strip_types`] with `StripOptions { kind, filename: Some(path) }`. The
//!    result replaces the source text; the file name appears in the diagnostics
//!    and as `//# sourceURL` at the end of the code.
//! 4. When the kind is [`ModuleKind::Detect`] (`.ts` without `type`), decide
//!    the module system from the stripped code with the syntax detection of the
//!    loader, as `get_format.js` does; the result is the format
//!    `module-typescript` or `commonjs-typescript`.
//! 5. Cache the stripped text by the hash of the source, the file name and the
//!    crate version; the function is deterministic.
//! 6. For `--eval` and standard input call [`strip_types`] directly, without
//!    a file name or with the name `[eval]`, when the code is TypeScript
//!    (`--input-type=module-typescript`, `--input-type=commonjs-typescript`, or
//!    the detection of Node.js, which strips after a syntax error of the plain
//!    JavaScript parse). The REPL and `--check` do not strip.
//! 7. When the thrown error is an [`TypeScriptErrorCode::UnsupportedSyntax`]
//!    or [`TypeScriptErrorCode::InvalidSyntax`] error, put
//!    [`TypeScriptError::stack_header`] before the stack, as Node.js does.
//!
//! # Examples
//!
//! ```
//! use nurt_node_typescript::{StripOptions, TypeScriptErrorCode, strip_types};
//!
//! let ok = strip_types("let value: string = 'a';", &StripOptions::default()).unwrap();
//! assert_eq!(ok.code.len(), "let value: string = 'a';".len());
//!
//! let error = strip_types("enum Color { Red }", &StripOptions::default()).unwrap_err();
//! assert_eq!(error.code(), TypeScriptErrorCode::UnsupportedSyntax);
//! assert_eq!(
//!     error.message(),
//!     "TypeScript enum is not supported in strip-only mode"
//! );
//! ```

#![deny(missing_docs)]
#![allow(
    clippy::result_large_err,
    reason = "a transform error carries the diagnostics of the compiler"
)]

mod engine;
pub mod error;
pub mod options;
pub mod path;
pub mod strip;

pub use error::{Position, TypeScriptError, TypeScriptErrorCode};
pub use options::{
    ModuleKind, PackageType, TypeScriptExtension, TypeScriptFlag, TypeScriptOptions,
};
pub use path::{
    Decision, decide, is_inside_private_package, is_typescript_path, is_under_node_modules,
};
pub use strip::{StripOptions, StrippedSource, strip_types};

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
