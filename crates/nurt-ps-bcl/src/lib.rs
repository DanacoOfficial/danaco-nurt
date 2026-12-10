// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-bcl
// Responsibility:   Emulation of the .NET base class library for the PowerShell interpreter.
// Dependencies:     nurt-ps-runtime, nurt-ps-syntax
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Emulation of the .NET base class library.
//!
//! Danaco Nurt runs PowerShell scripts without a .NET runtime. This crate
//! supplies the types scripts name most often (`[string]`, `[Math]`,
//! `[System.IO.File]`, `[regex]`, `[System.Collections.Generic.List[int]]`)
//! as a [`TypeProvider`]: [`provider`] returns it, and the session adds it
//! to its [`nurt_ps_runtime::TypeRegistry`] after the types of the language.
//!
//! A type that is not listed in `coverage.md` is not resolved; the runtime
//! reports it with `E_DOTNET_UNAVAILABLE`. Members that are listed but not
//! emulated are named in the same file.
//!
//! Changes to the file system and processes go through the system gateway
//! of the session, so that the operation log can undo them. HTTP
//! requests, name resolution and ping go through the same gateway, so the
//! zones and the consent of the engine apply to them as to the cmdlets.

#![allow(
    dead_code,
    unused_imports,
    clippy::enum_variant_names,
    clippy::result_large_err,
    clippy::cognitive_complexity,
    clippy::type_complexity,
    reason = "the error of the PowerShell runtime carries the full error record, and the members follow the .NET API one to one; parts wait for the platforms and cmdlets that use them"
)]

use std::sync::Arc;

use nurt_ps_runtime::types::{PsType, TypeProvider, TypeRef};

mod array;
mod base;
mod collections;
mod crypto;
mod culture;
mod datefmt;
mod datetime;
mod diag;
mod enums;
mod files;
mod http;
mod ident;
mod io;
mod linq;
mod mathconv;
mod misc;
mod net;
mod number;
mod numfmt;
mod path;
mod psmisc;
mod regex;
mod string;
mod sys;
mod table;
mod text;
mod util;
mod xml;
mod xpath;

#[cfg(test)]
mod testing;
#[cfg(test)]
#[path = "unit_test.rs"]
mod unit_tests;

pub use crate::psmisc::{new_secure_string, secure_string_text};

/// The provider of the emulated base class library.
#[derive(Clone, Copy, Debug, Default)]
pub struct BclTypes;

impl TypeProvider for BclTypes {
    /// Returns the name of the module.
    fn name(&self) -> &str {
        "nurt-ps-bcl"
    }

    /// Resolves the type with the full name and the generic arguments.
    fn resolve(&self, full_name: &str, arguments: &[TypeRef]) -> Option<TypeRef> {
        let found: Option<Arc<crate::base::BclType>> =
            crate::base::resolve_bt(full_name, arguments);
        found.map(|t| -> TypeRef { t })
    }

    /// Returns the names of the types of the module.
    fn type_names(&self) -> Vec<String> {
        table::TABLE.iter().map(|e| e.name.to_owned()).collect()
    }
}

/// The provider as a shared object, ready for `TypeRegistry::add_provider`.
#[must_use]
pub fn provider() -> Arc<dyn TypeProvider> {
    Arc::new(BclTypes)
}

/// Full names of the members of a type, for the coverage report: static
/// members first, then instance members.
#[must_use]
pub fn member_names(ty: &dyn PsType) -> Vec<String> {
    let mut names: Vec<String> = ty.static_members().into_iter().map(|m| m.name).collect();
    names.extend(ty.instance_members().into_iter().map(|m| m.name));
    names
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
