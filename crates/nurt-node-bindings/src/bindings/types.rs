// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/types.rs
// Responsibility:   The internalBinding('types') binding: the type predicates of util.types.
// Dependencies:     nurt_js, crate::environment
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `types` binding.
//!
//! `lib/internal/util/types.js` spreads this binding into `util.types`. Every
//! function takes one value and answers from the internal class of the object
//! that the engine reports ([`ObjectClass`]); a primitive answers `false`. The
//! list is the one of `src/node_types.cc`.

use nurt_js::{CallInfo, JsResult, ObjectClass, PropertyKey, Scope, ScopeExt, Value, ValueKind};

use crate::environment::Environment;

type ClassTest = fn(ObjectClass) -> bool;

const PREDICATES: &[(&str, ClassTest)] = &[
    ("isDate", |class| class == ObjectClass::Date),
    ("isArgumentsObject", |class| class == ObjectClass::Arguments),
    ("isBigIntObject", |class| class == ObjectClass::BigIntObject),
    ("isBooleanObject", |class| {
        class == ObjectClass::BooleanObject
    }),
    ("isNumberObject", |class| class == ObjectClass::NumberObject),
    ("isStringObject", |class| class == ObjectClass::StringObject),
    ("isSymbolObject", |class| class == ObjectClass::SymbolObject),
    ("isBoxedPrimitive", is_boxed_primitive),
    ("isNativeError", |class| class == ObjectClass::Error),
    ("isRegExp", |class| class == ObjectClass::RegExp),
    ("isAsyncFunction", |class| {
        matches!(
            class,
            ObjectClass::AsyncFunction | ObjectClass::AsyncGeneratorFunction
        )
    }),
    ("isGeneratorFunction", |class| {
        matches!(
            class,
            ObjectClass::GeneratorFunction | ObjectClass::AsyncGeneratorFunction
        )
    }),
    ("isGeneratorObject", |class| {
        class == ObjectClass::GeneratorObject
    }),
    ("isPromise", |class| class == ObjectClass::Promise),
    ("isMap", |class| class == ObjectClass::Map),
    ("isSet", |class| class == ObjectClass::Set),
    ("isMapIterator", |class| class == ObjectClass::MapIterator),
    ("isSetIterator", |class| class == ObjectClass::SetIterator),
    ("isWeakMap", |class| class == ObjectClass::WeakMap),
    ("isWeakSet", |class| class == ObjectClass::WeakSet),
    ("isArrayBuffer", |class| class == ObjectClass::ArrayBuffer),
    ("isDataView", |class| class == ObjectClass::DataView),
    ("isSharedArrayBuffer", |class| {
        class == ObjectClass::SharedArrayBuffer
    }),
    ("isProxy", |class| class == ObjectClass::Proxy),
    ("isModuleNamespaceObject", |class| {
        class == ObjectClass::ModuleNamespace
    }),
    ("isAnyArrayBuffer", |class| {
        matches!(
            class,
            ObjectClass::ArrayBuffer | ObjectClass::SharedArrayBuffer
        )
    }),
];

/// Returns whether the object class is a boxed primitive.
fn is_boxed_primitive(class: ObjectClass) -> bool {
    matches!(
        class,
        ObjectClass::BigIntObject
            | ObjectClass::BooleanObject
            | ObjectClass::NumberObject
            | ObjectClass::StringObject
            | ObjectClass::SymbolObject
    )
}

/// Defines the predicates of `util.types` on the exports object.
///
/// The predicates are own enumerable properties, as `SetMethod` of Node.js
/// creates them, because the module `internal/util/types` of the library
/// copies the binding with the spread syntax, which copies only enumerable
/// properties.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    for (name, test) in PREDICATES {
        let test: ClassTest = *test;
        let function = scope.function_from(
            name,
            1,
            move |scope: &mut dyn Scope, call: &CallInfo<'_>| {
                let value = call.arg(scope, 0);
                let answer = scope.object_class(value).is_some_and(test);
                Ok(scope.boolean(answer))
            },
        )?;
        scope.set(exports, PropertyKey::Name(name), function)?;
    }
    let function = scope.function_from("isExternal", 1, is_external)?;
    scope.set(exports, PropertyKey::Name("isExternal"), function)?;
    Ok(())
}

/// Returns whether the given value is an external value.
fn is_external(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let value = call.arg(scope, 0);
    let answer = scope.kind(value) == ValueKind::External;
    Ok(scope.boolean(answer))
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
