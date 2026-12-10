// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::com::collection
// Responsibility:   The collections of the COM objects: Drives, Files, SubFolders, FolderItems, SpecialFolders, Environment.
// Dependencies:     nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The collections of the COM objects.
//!
//! A collection holds its elements; `foreach` and the pipeline enumerate
//! them, `Count` and `Length` count them and `Item` takes one by position
//! (from 0, as the scripting collections of Windows do for `Files` and
//! `SubFolders`) or, for a collection with names, by name without regard to
//! case.

use nurt_ps_runtime::{CallContext, MemberInfo, RuntimeError, Value};

use super::Node;
use super::paths::int_arg;

/// A collection of values, with names for the lookup by name.
#[derive(Debug)]
pub(crate) struct Collection {
    class: &'static str,
    items: Vec<Value>,
    named: Vec<(String, Value)>,
    missing: Value,
}

impl Collection {
    /// A collection that is enumerated and indexed by position.
    pub(crate) fn new(class: &'static str, items: Vec<Value>) -> Self {
        Collection {
            class,
            items,
            named: Vec::new(),
            missing: Value::Null,
        }
    }

    /// Sets the value that a lookup by name returns for an unknown name.
    pub(crate) fn missing(mut self, missing: Value) -> Self {
        self.missing = missing;
        self
    }

    /// A collection whose elements are also found by name; `items` are the
    /// values that the enumeration returns.
    pub(crate) fn with_names(
        class: &'static str,
        items: Vec<Value>,
        named: Vec<(String, Value)>,
    ) -> Self {
        Collection {
            class,
            items,
            named,
            missing: Value::Null,
        }
    }

    /// Returns the value stored under the key.
    fn lookup(&self, key: &Value, cx: &mut dyn CallContext) -> Value {
        if let Some(position) = int_arg(std::slice::from_ref(key), 0)
            && !matches!(key, Value::String(_))
        {
            return usize::try_from(position)
                .ok()
                .and_then(|index| self.items.get(index).cloned())
                .unwrap_or_else(|| self.missing.clone());
        }
        let wanted = cx.to_text(key);
        self.named
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(&wanted))
            .map_or_else(|| self.missing.clone(), |(_, value)| value.clone())
    }
}

impl Node for Collection {
    /// Returns the class name of the collection.
    fn class(&self) -> &'static str {
        self.class
    }

    /// Returns the members of the collection.
    fn members(&self) -> Vec<MemberInfo> {
        vec![
            MemberInfo::property("Count", "int Count {get;}"),
            MemberInfo::property("Length", "int Length {get;}"),
            MemberInfo::method("Item", "Variant Item (Variant)"),
        ]
    }

    /// Returns the value of the property.
    fn get(&self, name: &str, cx: &mut dyn CallContext) -> Result<Option<Value>, RuntimeError> {
        let _ = cx;
        match name.to_ascii_lowercase().as_str() {
            "count" | "length" => Ok(Some(Value::Int32(
                i32::try_from(self.items.len()).unwrap_or(i32::MAX),
            ))),
            _ => Ok(None),
        }
    }

    /// Calls the method of the collection.
    fn call(
        &self,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        match name.to_ascii_lowercase().as_str() {
            "item" => {
                let key = args
                    .first()
                    .ok_or_else(|| super::paths::missing_argument("Item"))?;
                Ok(Some(self.lookup(key, cx)))
            }
            "count" | "length" => self.get(name, cx),
            _ => Ok(None),
        }
    }

    /// Returns the items of the collection for enumeration.
    fn items(&self, cx: &mut dyn CallContext) -> Option<Vec<Value>> {
        let _ = cx;
        Some(self.items.clone())
    }

    /// Returns the item at the index.
    fn index(
        &self,
        index: &Value,
        cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        Ok(Some(self.lookup(index, cx)))
    }

    /// Returns the text form of the collection.
    fn text(&self) -> String {
        self.class.to_owned()
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
