// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-resolve
// Responsibility:   Module resolution of the Node.js compatibility layer: package.json, CommonJS and ES modules.
// Dependencies:     serde_json, url, percent-encoding
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Module resolution of the Node.js compatibility layer of Danaco Nurt.
//!
//! The crate answers one question: which file or built-in module does a
//! request name? It implements the two algorithms of Node.js in pure Rust,
//! without a JavaScript engine, so that the loaders of the node personality
//! and the package manager use the same code:
//!
//! * [`Resolver::cjs_resolve`]: `require.resolve`, the algorithm of the
//!   section "All together" of the CommonJS documentation (`LOAD_AS_FILE`,
//!   `LOAD_AS_DIRECTORY`, `LOAD_NODE_MODULES`, `LOAD_PACKAGE_IMPORTS`,
//!   `LOAD_PACKAGE_EXPORTS`, `LOAD_PACKAGE_SELF`, `NODE_PATH`, `~/.node_modules`
//!   and `~/.node_libraries`);
//! * [`Resolver::esm_resolve`]: `ESM_RESOLVE` of the section "Resolution
//!   Algorithm Specification" of the ES module documentation, with
//!   `PACKAGE_RESOLVE`, `PACKAGE_EXPORTS_RESOLVE`, `PACKAGE_IMPORTS_RESOLVE`,
//!   `PACKAGE_TARGET_RESOLVE` and `ESM_FILE_FORMAT`.
//!
//! The pieces they share are public as well: the parsed `package.json`
//! ([`PackageJson`], read through [`Resolver::read_package_json`] with a
//! cache), the package scope of a file ([`Resolver::package_scope`]), the
//! built-in modules ([`Builtins`]), the export conditions ([`Conditions`]),
//! the conversion between paths and `file:` URLs ([`path_to_file_url`],
//! [`file_url_to_path`]) and the errors with the codes and the messages of
//! Node.js ([`ResolveError`]).
//!
//! # File system and platforms
//!
//! Every read goes through the trait [`ResolverFs`]. [`StdFs`] implements it
//! on `std::fs` (read-only, so the journal of Nurt is not involved);
//! [`MemoryFs`] implements it in memory for tests. [`PathStyle`] carries the
//! path conventions (POSIX, macOS, Windows with drive letters, UNC roots and
//! case folding) as a value, so one build resolves paths of any platform.
//!
//! # Outcomes that the loader finishes
//!
//! Resolution does not read module sources. A `.js` file without a `type`
//! field in its package, a file without an extension and a TypeScript file
//! without a `type` field give [`FileFormat::NeedsDetection`]: the loader
//! reads the source and decides between CommonJS and an ES module.

#![deny(missing_docs)]
#![allow(
    clippy::result_large_err,
    reason = "a resolution error carries the code, the message and the paths that Node reports"
)]

pub mod builtins;
pub mod cjs;
pub mod error;
pub mod esm;
pub mod exports;
pub mod file_url;
pub mod format;
pub mod fs;
pub mod memory;
pub mod options;
pub mod package_json;
pub mod platform;
pub mod resolver;

pub use builtins::Builtins;
pub use cjs::{CjsParent, CjsResolution, CjsResolveOptions};
pub use error::{ErrorCode, ErrorKind, ResolveError};
pub use esm::{EsmResolution, is_wasm_binary};
pub use exports::pattern_key_compare;
pub use file_url::{file_url_to_path, path_to_file_url};
pub use format::{FileFormat, ModuleFormat};
pub use fs::{FileKind, ResolverFs, StdFs};
pub use memory::MemoryFs;
pub use options::{Conditions, ResolveOptions};
pub use package_json::{ImportContext, PackageJson, PackageType};
pub use platform::PathStyle;
pub use resolver::{ResolveWarning, Resolver};

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
