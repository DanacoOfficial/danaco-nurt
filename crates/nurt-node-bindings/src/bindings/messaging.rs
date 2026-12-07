// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/messaging.rs
// Responsibility:   The internalBinding('messaging') binding: structuredClone, DOMException access and the message port classes without ports.
// Dependencies:     nurt_js, crate::bindings::builtins, crate::environment, crate::errors
// Author:           Danaco Official
// Version:          0.1.7, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `messaging` binding.
//!
//! * `structuredClone(value, options)`: the structured clone algorithm of the
//!   HTML specification for primitives, `Boolean`, `Number`, `String` and `BigInt`
//!   objects, `Date`, `RegExp`, `Map`, `Set`, arrays, plain objects (class
//!   instances become plain objects), errors of the standard classes,
//!   `ArrayBuffer` (copied, or moved when it is in `options.transfer`),
//!   `SharedArrayBuffer` (shared), typed arrays and `DataView`. Cycles are kept.
//!   A function, a symbol, a promise, a weak collection or a proxy fails with a
//!   `DOMException` named `DataCloneError`. The algorithm is a JavaScript
//!   function in [`CLONE_SOURCE`] that the binding compiles once per runtime; a
//!   native helper reports the internal class of an object, which a script cannot
//!   read reliably.
//! * `DOMException` and `QuotaExceededError`: the classes that the per-context
//!   script `internal/per_context/domexception` exports, read on access.
//!   `exposeLazyDOMExceptionProperty(target)` defines `target.DOMException` as a
//!   lazy accessor.
//! * `setDeserializerCreateObjectFunction(fn)` accepts a function and ignores it.
//! * `MessageChannel` and `MessagePort` are classes that make `lib/internal/worker/io.js`
//!   load; constructing a channel fails with `ERR_METHOD_NOT_IMPLEMENTED`, and
//!   constructing a port fails with `ERR_CONSTRUCT_CALL_INVALID`, because ports
//!   come with `worker_threads` (package W16.15). The functions
//!   `broadcastChannel`, `drainMessagePort`, `moveMessagePortToContext`,
//!   `receiveMessageOnPort`, `stopMessagePort` and `checkMessagePort` fail with
//!   `ERR_METHOD_NOT_IMPLEMENTED` as well.

use nurt_js::{
    CallInfo, ClassSpec, ErrorKind, JsResult, ObjectClass, Persistent, PropertyDescriptor,
    PropertyKey, Scope, ScopeExt, ScriptOptions, TypedArrayKind, Value, ValueKind, native_fn,
};

use crate::bindings::builtins;
use crate::environment::Environment;
use crate::errors;

const CLONE_KEY: &str = "nurt.node.structured_clone";

/// The structured clone algorithm. It is the body of a function with the
/// parameters `value`, `options`, `DOMException` and `classOf`.
pub const CLONE_SOURCE: &str = r##"
'use strict';
const fail = (text) => new DOMException(text, 'DataCloneError');
const describe = (input) => {
  if (typeof input === 'function') return String(input);
  if (typeof input === 'symbol') return String(input);
  let name = 'Object';
  try {
    const ctor = input.constructor;
    if (typeof ctor === 'function' && ctor.name) name = ctor.name;
  } catch {
  }
  return `#<${name}>`;
};
const transferMap = new Map();
const transferList = options === undefined || options === null ? undefined : options.transfer;
if (transferList !== undefined && transferList !== null) {
  for (const item of transferList) {
    if (classOf(item) !== 'ArrayBuffer') {
      throw fail('Value not transferable');
    }
    if (transferMap.has(item)) {
      throw fail('ArrayBuffer at index ' + transferMap.size + ' is a duplicate of an earlier ArrayBuffer.');
    }
    if (item.detached) {
      throw fail('An ArrayBuffer is detached and could not be cloned.');
    }
    transferMap.set(item, true);
  }
}
const memory = new Map();
const hasOwn = Object.prototype.hasOwnProperty;
const errorNames = ['Error', 'EvalError', 'RangeError', 'ReferenceError', 'SyntaxError', 'TypeError', 'URIError'];
const define = (target, key, content) => {
  Object.defineProperty(target, key, { __proto__: null, value: content, writable: true, configurable: true, enumerable: false });
};
const clone = (input) => {
  if (input === null || (typeof input !== 'object' && typeof input !== 'function')) {
    if (typeof input === 'symbol') throw fail(describe(input) + ' could not be cloned.');
    return input;
  }
  if (memory.has(input)) return memory.get(input);
  const kind = classOf(input);
  let output;
  switch (kind) {
    case 'Array': {
      output = new Array(input.length);
      memory.set(input, output);
      for (const key of Object.keys(input)) output[key] = clone(input[key]);
      return output;
    }
    case 'Plain':
    case 'Arguments': {
      output = {};
      memory.set(input, output);
      for (const key of Object.keys(input)) output[key] = clone(input[key]);
      return output;
    }
    case 'Date':
      output = new Date(Date.prototype.getTime.call(input));
      break;
    case 'RegExp':
      output = new RegExp(input.source, input.flags);
      break;
    case 'BooleanObject':
      output = Object(Boolean.prototype.valueOf.call(input));
      break;
    case 'NumberObject':
      output = Object(Number.prototype.valueOf.call(input));
      break;
    case 'StringObject':
      output = Object(String.prototype.valueOf.call(input));
      break;
    case 'BigIntObject':
      output = Object(BigInt.prototype.valueOf.call(input));
      break;
    case 'Map': {
      output = new Map();
      memory.set(input, output);
      const entries = [...Map.prototype.entries.call(input)];
      for (const pair of entries) output.set(clone(pair[0]), clone(pair[1]));
      return output;
    }
    case 'Set': {
      output = new Set();
      memory.set(input, output);
      const values = [...Set.prototype.values.call(input)];
      for (const item of values) output.add(clone(item));
      return output;
    }
    case 'ArrayBuffer': {
      if (input.detached) throw fail('An ArrayBuffer is detached and could not be cloned.');
      if (transferMap.has(input)) {
        output = typeof input.transfer === 'function' ? input.transfer() : input.slice(0);
      } else {
        output = input.slice(0);
      }
      break;
    }
    case 'SharedArrayBuffer':
      output = input;
      break;
    case 'DataView': {
      const buffer = clone(input.buffer);
      output = new DataView(buffer, input.byteOffset, input.byteLength);
      break;
    }
    case 'Error': {
      let name = input.name;
      if (typeof name !== 'string' || !errorNames.includes(name)) name = 'Error';
      const Constructor = globalThis[name];
      output = hasOwn.call(input, 'message') ? new Constructor(String(input.message)) : new Constructor();
      memory.set(input, output);
      if (typeof input.stack === 'string') define(output, 'stack', input.stack);
      if (hasOwn.call(input, 'cause')) define(output, 'cause', clone(input.cause));
      return output;
    }
    default: {
      if (kind.endsWith('Array') && kind !== 'Array') {
        const buffer = clone(input.buffer);
        const Constructor = globalThis[kind];
        output = new Constructor(buffer, input.byteOffset, input.length);
        break;
      }
      throw fail(describe(input) + ' could not be cloned.');
    }
  }
  memory.set(input, output);
  return output;
};
const result = clone(value);
for (const item of transferMap.keys()) {
  if (!memory.has(item)) clone(item);
}
return result;
"##;

struct CloneFunction {
    function: Persistent,
}

/// Defines the properties of the binding on the exports object.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    scope.set_method(exports, "structuredClone", 2, structured_clone)?;
    scope.set_method(
        exports,
        "exposeLazyDOMExceptionProperty",
        1,
        expose_lazy_dom_exception,
    )?;
    scope.set_method(exports, "setDeserializerCreateObjectFunction", 1, ignore)?;
    define_lazy_export(scope, exports, "DOMException")?;
    define_lazy_export(scope, exports, "QuotaExceededError")?;

    for name in [
        "broadcastChannel",
        "drainMessagePort",
        "moveMessagePortToContext",
        "receiveMessageOnPort",
        "stopMessagePort",
        "checkMessagePort",
    ] {
        scope.set_method(exports, name, 1, not_implemented)?;
    }
    let channel = native_fn(|_scope: &mut dyn Scope, _call: &CallInfo<'_>| {
        Err(errors::method_not_implemented("MessageChannel"))
    });
    let channel_class = scope.new_class(ClassSpec::new("MessageChannel", 0, channel))?;
    scope.set_named(exports, "MessageChannel", channel_class)?;
    let port = native_fn(|_scope: &mut dyn Scope, _call: &CallInfo<'_>| {
        Err(errors::node_error(
            ErrorKind::TypeError,
            "ERR_CONSTRUCT_CALL_INVALID",
            "Constructor cannot be called",
        ))
    });
    let port_class = scope.new_class(ClassSpec::new("MessagePort", 0, port))?;
    scope.set_named(exports, "MessagePort", port_class)?;
    Ok(())
}

fn ignore(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Ok(scope.undefined())
}

fn not_implemented(_scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Err(errors::method_not_implemented("MessagePort"))
}

/// Defines an enumerable accessor that reads a per-context export on access.
fn define_lazy_export(scope: &mut dyn Scope, target: Value, name: &'static str) -> JsResult<()> {
    let getter = scope.function_from(
        name,
        0,
        move |scope: &mut dyn Scope, _call: &CallInfo<'_>| {
            builtins::per_context_export(scope, name)
        },
    )?;
    let descriptor = PropertyDescriptor::accessor(Some(getter), None, true, true);
    scope.define_property(target, PropertyKey::Name(name), &descriptor)?;
    Ok(())
}

fn expose_lazy_dom_exception(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let target = call.arg(scope, 0);
    let getter = scope.function_from(
        "get DOMException",
        0,
        |scope: &mut dyn Scope, _call: &CallInfo<'_>| {
            builtins::per_context_export(scope, "DOMException")
        },
    )?;
    let setter = scope.function_from(
        "set DOMException",
        1,
        |scope: &mut dyn Scope, call: &CallInfo<'_>| {
            let value = call.arg(scope, 0);
            let descriptor = PropertyDescriptor::data(
                value,
                nurt_js::PropertyAttributes {
                    writable: true,
                    enumerable: false,
                    configurable: true,
                },
            );
            scope.define_property(call.this, PropertyKey::Name("DOMException"), &descriptor)?;
            Ok(scope.undefined())
        },
    )?;
    let descriptor = PropertyDescriptor::accessor(Some(getter), Some(setter), false, true);
    scope.define_property(target, PropertyKey::Name("DOMException"), &descriptor)?;
    Ok(scope.undefined())
}

/// The name of the internal class of an object, as the script of
/// [`CLONE_SOURCE`] expects it. The `serdes` binding uses the same names.
pub(crate) fn class_name(class: Option<ObjectClass>) -> &'static str {
    match class {
        Some(ObjectClass::Plain) => "Plain",
        Some(ObjectClass::Array) => "Array",
        Some(ObjectClass::Arguments) => "Arguments",
        Some(ObjectClass::Error) => "Error",
        Some(ObjectClass::Date) => "Date",
        Some(ObjectClass::RegExp) => "RegExp",
        Some(ObjectClass::Map) => "Map",
        Some(ObjectClass::Set) => "Set",
        Some(ObjectClass::ArrayBuffer) => "ArrayBuffer",
        Some(ObjectClass::SharedArrayBuffer) => "SharedArrayBuffer",
        Some(ObjectClass::DataView) => "DataView",
        Some(ObjectClass::BooleanObject) => "BooleanObject",
        Some(ObjectClass::NumberObject) => "NumberObject",
        Some(ObjectClass::StringObject) => "StringObject",
        Some(ObjectClass::BigIntObject) => "BigIntObject",
        Some(ObjectClass::TypedArray(kind)) => typed_array_name(kind),
        Some(ObjectClass::Promise) => "Promise",
        Some(ObjectClass::WeakMap) => "WeakMap",
        Some(ObjectClass::WeakSet) => "WeakSet",
        Some(ObjectClass::WeakRef) => "WeakRef",
        Some(ObjectClass::Proxy) => "Proxy",
        Some(ObjectClass::SymbolObject) => "SymbolObject",
        Some(ObjectClass::Function)
        | Some(ObjectClass::AsyncFunction)
        | Some(ObjectClass::GeneratorFunction)
        | Some(ObjectClass::AsyncGeneratorFunction) => "Function",
        Some(_) => "Other",
        None => "Primitive",
    }
}

fn typed_array_name(kind: TypedArrayKind) -> &'static str {
    kind.constructor_name()
}

fn clone_function(scope: &mut dyn Scope) -> JsResult<Value> {
    if let Some(holder) = scope.host_data_as::<CloneFunction>(CLONE_KEY)
        && let Some(function) = scope.persistent_get(holder.function) {
            return Ok(function);
        }
    let function = scope.compile_function(
        &["value", "options", "DOMException", "classOf"],
        CLONE_SOURCE,
        &ScriptOptions::new("node:internal/structured_clone").strict(),
    )?;
    let handle = scope.persist(function, 1)?;
    scope.store_host_data(CLONE_KEY, CloneFunction { function: handle });
    Ok(function)
}

fn structured_clone(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    if call.is_empty() {
        return Err(errors::missing_args(&["value"]));
    }
    let function = clone_function(scope)?;
    let value = call.arg(scope, 0);
    let options = call.arg(scope, 1);
    if !matches!(
        scope.kind(options),
        ValueKind::Undefined | ValueKind::Null | ValueKind::Object | ValueKind::Function
    ) {
        return Err(errors::invalid_arg_type(
            scope,
            "options",
            &["Object"],
            options,
        ));
    }
    let dom_exception = builtins::per_context_export(scope, "DOMException")?;
    let class_of = scope.function_from(
        "classOf",
        1,
        |scope: &mut dyn Scope, call: &CallInfo<'_>| {
            let value = call.arg(scope, 0);
            let class = scope.object_class(value);
            scope.string(class_name(class))
        },
    )?;
    let receiver = scope.undefined();
    scope.call(
        function,
        receiver,
        &[value, options, dom_exception, class_of],
    )
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
