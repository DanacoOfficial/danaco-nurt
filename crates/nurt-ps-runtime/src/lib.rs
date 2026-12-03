// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-runtime
// Responsibility:   Values, objects, types, commands and execution of the PowerShell 7 interpreter.
// Dependencies:     nurt_ps_syntax
// Author:           Danaco Official
// Version:          0.1.6, 2026-12-03
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Values, objects, types, commands and execution of the PowerShell 7
//! interpreter of Danaco Nurt.
//!
//! The crate defines the interfaces shared by the crates of the interpreter:
//!
//! - [`value::Value`], [`psobject::PsObject`] and [`instance::NetInstance`]:
//!   the object model;
//! - [`types::PsType`], [`types::TypeProvider`] and [`types::TypeRegistry`]:
//!   the .NET types visible to scripts, emulated in Rust;
//! - [`cmdlet::Cmdlet`], [`cmdlet::CmdletContext`],
//!   [`cmdlet::SessionAccess`] and [`registry::CommandRegistry`]: cmdlets
//!   written in Rust;
//! - [`context::CallContext`] and [`context::PsHost`]: services of the
//!   runtime and the host user interface;
//! - [`gateway::SystemGateway`]: system operations executed through the
//!   Nurt engine, with the operation journal and undo;
//! - [`error::RuntimeError`]: exceptions and error records.

#![deny(missing_docs)]
#![forbid(unsafe_code)]

pub mod cmdlet;
pub mod context;
pub mod error;
pub mod gateway;
pub mod instance;
pub mod module;
pub mod psobject;
pub mod registry;
pub mod types;
pub mod value;

pub use crate::cmdlet::{
    BoundParameters, Cmdlet, CmdletContext, CmdletInfo, CmdletInstance, ParameterSpec, Platforms,
    SessionAccess,
};
pub use crate::context::{CallContext, HostStream, Platform, PsHost};
pub use crate::error::{ErrorCategory, RuntimeError};
pub use crate::gateway::{GatewayOptions, GatewayResult, SystemGateway};
pub use crate::instance::NetInstance;
pub use crate::psobject::{PsMember, PsObject};
pub use crate::registry::CommandRegistry;
pub use crate::types::{
    MemberInfo, MemberKind, PsType, TypeKind, TypeProvider, TypeRef, TypeRegistry,
};
pub use crate::value::{PsArray, PsDateTime, PsHashtable, PsTimeSpan, Value};

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
