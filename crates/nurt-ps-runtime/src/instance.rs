// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-runtime::instance
// Responsibility:   Instances of emulated .NET types.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Instances of emulated .NET types.
//!
//! An emulated type (crate `nurt-ps-bcl`, script classes of the runtime, COM
//! objects of `nurt-ps-cmdlets`) implements [`NetInstance`] for its objects.
//! The runtime resolves `$x.Name`, `$x.Name = v`, `$x.Method(…)`, `$x[i]`,
//! enumeration in the pipeline and `Get-Member` through this trait.
//!
//! Member results distinguish "no such member" (`Ok(None)`), after which the
//! runtime looks at extended members and reports the PowerShell error, from
//! a `void` method (`Ok(Some(Value::AutomationNull))`), which writes nothing
//! to the pipeline.

use std::any::Any;
use std::cmp::Ordering;
use std::fmt;

use crate::context::CallContext;
use crate::error::RuntimeError;
use crate::types::{MemberInfo, TypeRef};
use crate::value::Value;

/// An object of an emulated .NET type.
pub trait NetInstance: Send + Sync + fmt::Debug {
    /// Type of the object.
    fn ps_type(&self) -> TypeRef;

    /// The object as [`Any`], for downcasting by the crate that defines it.
    fn as_any(&self) -> &dyn Any;

    /// Value of the property `name` (compared without regard to case);
    /// `Ok(None)` when the type has no such property.
    ///
    /// # Errors
    ///
    /// The exception the property getter raises.
    fn get_property(
        &self,
        name: &str,
        cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError>;

    /// Sets the property `name`; `Ok(false)` when the type has no such
    /// property. The value is already converted by the caller only when the
    /// property type is known to the runtime; the implementation converts it
    /// with [`CallContext::convert`] otherwise.
    ///
    /// # Errors
    ///
    /// `SetValueInvocationException` for a read-only property or the
    /// exception of the setter.
    fn set_property(
        &self,
        name: &str,
        value: Value,
        cx: &mut dyn CallContext,
    ) -> Result<bool, RuntimeError> {
        let _ = (name, value, cx);
        Ok(false)
    }

    /// Calls the method `name` with `args`; `Ok(None)` when the type has no
    /// such method, `Ok(Some(Value::AutomationNull))` for a `void` method.
    /// Overloads are chosen by the implementation from the number and the
    /// types of the arguments.
    ///
    /// # Errors
    ///
    /// `MethodException` for arguments that match no overload, or the
    /// exception the method raises.
    fn invoke_method(
        &self,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError>;

    /// Instance members for `Get-Member`; defaults to the members the type
    /// declares.
    fn members(&self) -> Vec<MemberInfo> {
        self.ps_type().instance_members()
    }

    /// Elements when the object is enumerable (`IEnumerable`, except
    /// strings and dictionaries): the pipeline, `foreach` and `@()` unroll
    /// them. `None` for an object that is not enumerable.
    fn enumerate(&self, cx: &mut dyn CallContext) -> Option<Vec<Value>> {
        let _ = cx;
        None
    }

    /// Entries when the object is a dictionary (`IDictionary`): `$d.Key`
    /// reads an entry and formatting shows `Name`/`Value` columns. `None`
    /// for an object that is not a dictionary.
    fn dictionary_entries(&self) -> Option<Vec<(Value, Value)>> {
        None
    }

    /// `$x[index]`; `Ok(None)` when the object has no indexer.
    ///
    /// # Errors
    ///
    /// The exception of the indexer, such as `IndexOutOfRangeException` for
    /// a typed collection.
    fn index_get(
        &self,
        index: &Value,
        cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        let _ = (index, cx);
        Ok(None)
    }

    /// `$x[index] = value`; `Ok(false)` when the object has no indexer.
    ///
    /// # Errors
    ///
    /// The exception of the indexer.
    fn index_set(
        &self,
        index: &Value,
        value: Value,
        cx: &mut dyn CallContext,
    ) -> Result<bool, RuntimeError> {
        let _ = (index, value, cx);
        Ok(false)
    }

    /// `ToString()`: the text of the object in string conversion and
    /// expandable strings. Defaults to the full type name, as
    /// `Object.ToString()` does.
    fn to_text(&self, cx: &mut dyn CallContext) -> String {
        let _ = cx;
        self.ps_type().full_name().to_owned()
    }

    /// `Equals(other)` for `-eq` and `Compare-Object`; defaults to identity,
    /// which the runtime checks before calling this method.
    fn equals(&self, other: &Value, cx: &mut dyn CallContext) -> bool {
        let _ = (other, cx);
        false
    }

    /// `IComparable.CompareTo(other)`; `None` when the object is not
    /// comparable with `other`.
    fn compare(&self, other: &Value, cx: &mut dyn CallContext) -> Option<Ordering> {
        let _ = (other, cx);
        None
    }

    /// Stable text identifying the value of the object for hashtable keys
    /// (`Guid`, `Version`); `None` for objects compared by identity.
    fn hash_key(&self) -> Option<String> {
        None
    }

    /// `IDisposable.Dispose()`; called by `Dispose()` and by the runtime when
    /// a `using` block ends.
    fn dispose(&self) {}
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
