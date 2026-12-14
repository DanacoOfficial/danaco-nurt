// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-modules
// Responsibility:   Module loader, manifest reader and gallery cmdlets of the PowerShell 7 interpreter.
// Dependencies:     nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Module loader, manifest reader and gallery cmdlets of the PowerShell 7
//! interpreter of Danaco Nurt.
//!
//! - [`loader::ModuleLoaderImpl`] implements
//!   [`nurt_ps_runtime::module::ModuleLoader`]: it searches `$env:PSModulePath`,
//!   chooses the version as `Import-Module` does and returns the plan the
//!   runtime executes;
//! - [`manifest`] reads and validates `.psd1` manifests;
//! - [`requires`] reads the `#requires` statements of scripts;
//! - [`gallery`] provides `Find-Module`, `Install-Module` and `Save-Module`
//!   on the PowerShell Gallery API;
//! - [`version`] and [`wildcard`] hold the version ordering and the wildcard
//!   matching of module names.
//!
//! The crate does not run scripts: the runtime executes the plans.

#![deny(missing_docs)]
#![forbid(unsafe_code)]
#![allow(
    dead_code,
    unused_imports,
    clippy::enum_variant_names,
    clippy::result_large_err,
    clippy::cognitive_complexity,
    clippy::type_complexity,
    reason = "the error of the PowerShell runtime carries the full error record, and the members follow the .NET API one to one; parts wait for the platforms and cmdlets that use them"
)]

mod errors;
pub mod gallery;
pub mod loader;
pub mod manifest;
pub mod requires;
pub mod version;
pub mod wildcard;

pub use crate::gallery::{GalleryConfig, register, register_with};
pub use crate::loader::{ModuleLoaderImpl, ModuleLoaderOptions};
pub use crate::manifest::{Manifest, ManifestError, ManifestValue};
pub use crate::requires::{Requirements, parse_requires};
pub use crate::version::ModuleVersion;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
