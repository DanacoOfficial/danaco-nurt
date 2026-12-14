// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-bcl::misc
// Responsibility:   System.Object, interfaces and types without members of their own.
// Dependencies:     nurt-ps-runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `System.Object` and the types that exist only so that scripts can name
//! them in casts, `-is` tests and generic arguments.

use nurt_ps_runtime::context::CallContext;
use nurt_ps_runtime::types::MemberInfo;
use nurt_ps_runtime::value::Value;

use crate::base::{BclType, MemberResult, Module, ValueResult, defs, make};

/// A type with no members: base classes and interfaces.
pub(crate) struct DefaultModule;

impl Module for DefaultModule {}

/// `System.Object`.
pub(crate) struct ObjectModule;

impl Module for ObjectModule {
    /// Constructs the object from the arguments.
    fn construct(&self, _ty: &BclType, args: &[Value], _cx: &mut dyn CallContext) -> ValueResult {
        if args.is_empty() {
            make("System.Object", ())
        } else {
            Err(crate::util::no_ctor("System.Object"))
        }
    }

    /// Returns whether the value is an instance, which holds for every value that is not null.
    fn is_instance(&self, _ty: &BclType, value: &Value) -> Option<bool> {
        Some(!value.is_null())
    }

    /// Calls the static method with the name.
    fn static_call(
        &self,
        _ty: &BclType,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        match (name, args) {
            ("referenceequals", [left, right]) => Ok(Some(Value::Bool(left == right))),
            ("equals", [left, right]) => Ok(Some(Value::Bool(cx.equals(left, right, true)))),
            _ => Ok(None),
        }
    }

    /// Returns the descriptions of the static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                (
                    "Equals",
                    "bool Equals(System.Object objA, System.Object objB)",
                ),
                (
                    "ReferenceEquals",
                    "bool ReferenceEquals(System.Object objA, System.Object objB)",
                ),
            ],
            true,
        )
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("Equals", "bool Equals(System.Object obj)"),
                ("GetHashCode", "int GetHashCode()"),
                ("GetType", "type GetType()"),
                ("ToString", "string ToString()"),
            ],
            false,
        )
    }
}

/// `System.Collections.IEnumerable` and the other collection interfaces.
pub(crate) struct EnumerableInterface {
    /// Whether the interface is a dictionary interface.
    pub(crate) dictionary: bool,
}

impl Module for EnumerableInterface {
    /// Returns whether the value is an instance of the type.
    fn is_instance(&self, _ty: &BclType, value: &Value) -> Option<bool> {
        match value {
            Value::Hashtable(_) => Some(true),
            Value::Array(_) => Some(!self.dictionary),
            Value::String(_) => Some(!self.dictionary),
            _ => None,
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
