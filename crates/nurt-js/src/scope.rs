// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-js/src/scope.rs
// Responsibility:   The Scope trait: every operation on values inside one execution frame.
// Dependencies:     std, crate::value, crate::error, crate::native, crate::module, crate::options, crate::shared
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The [`Scope`] trait: every operation on values inside one execution frame.
//!
//! A scope is the only way to touch a JavaScript value. The backend creates a
//! scope when it enters the engine (for a [`Context::with`](crate::Context::with)
//! call, a native function call, a finalizer, a job or a host callback) and
//! passes it as `&mut dyn Scope`. All values that the scope returns are
//! [`Value`] handles that stay valid until the frame ends.
//!
//! Operations that can run script code or can fail return [`JsResult`]. An
//! `Err` carries the exception in flight; a native function returns it to the
//! engine with `?` and the engine continues the unwinding in JavaScript.
//!
//! Handle tables grow with the number of values created in a frame. A native
//! function that creates many values in a loop opens a handle scope around
//! the body of the loop with [`Scope::handle_scope_open`].

use std::any::Any;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use crate::error::{EngineError, ErrorSpec, JsException, JsResult, Thrown};
use crate::module::ImportAttributes;
use crate::native::{ClassSpec, ExternalBytes, Finalizer, FunctionSpec, NativeFn};
use crate::options::{CodeKind, ScriptOptions};
use crate::shared::SharedBlock;
use crate::value::{
    KeyFilter, ObjectClass, Persistent, PromiseCapability, PromiseState, PropertyDescriptor,
    PropertyKey, TypedArrayKind, Value, ValueKind, ViewInfo, WellKnownSymbol,
};

/// Marker of a handle scope; see [`Scope::handle_scope_open`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HandleScope {
    mark: u32,
}

impl HandleScope {
    /// Builds a marker from the size of the handle table at the time of the
    /// opening. Backends are the only callers.
    pub const fn from_raw(mark: u32) -> HandleScope {
        HandleScope { mark }
    }

    /// Size of the handle table at the time of the opening.
    pub const fn mark(self) -> u32 {
        self.mark
    }
}

/// Address and length of the bytes behind a buffer or a view.
///
/// The address is valid while the buffer is alive, attached and not resized.
/// Reading the pointer is safe; dereferencing it is the caller's `unsafe`
/// block. Code that has no need of a raw pointer uses
/// [`Scope::with_bytes`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RawBytes {
    /// Address of the first byte of the view.
    pub ptr: *mut u8,
    /// Length of the view in bytes.
    pub len: usize,
}

/// Operations on values inside one execution frame.
///
/// The trait is object safe. Native functions, finalizers, module hooks and
/// jobs receive `&mut dyn Scope`; [`ScopeExt`] adds the typed convenience
/// methods.
pub trait Scope {
    // ----- primitives -------------------------------------------------------

    /// The value `undefined`.
    fn undefined(&mut self) -> Value;

    /// The value `null`.
    fn null(&mut self) -> Value;

    /// A boolean.
    fn boolean(&mut self, value: bool) -> Value;

    /// A number.
    fn number(&mut self, value: f64) -> Value;

    /// A string from UTF-8 text.
    fn string(&mut self, text: &str) -> JsResult<Value>;

    /// A string from UTF-16 code units; lone surrogates are kept.
    fn string_from_utf16(&mut self, units: &[u16]) -> JsResult<Value>;

    /// A string whose code units are the bytes of `bytes` (ISO-8859-1).
    fn string_from_latin1(&mut self, bytes: &[u8]) -> JsResult<Value>;

    /// A new symbol with an optional description, as `Symbol(description)`.
    fn symbol(&mut self, description: Option<&str>) -> JsResult<Value>;

    /// The registered symbol of the global registry, as `Symbol.for(key)`.
    fn symbol_for(&mut self, key: &str) -> JsResult<Value>;

    /// A symbol that the language defines.
    fn well_known_symbol(&mut self, symbol: WellKnownSymbol) -> JsResult<Value>;

    /// A bigint from a signed 64-bit integer.
    fn bigint_from_i64(&mut self, value: i64) -> JsResult<Value>;

    /// A bigint from an unsigned 64-bit integer.
    fn bigint_from_u64(&mut self, value: u64) -> JsResult<Value>;

    /// A bigint from a sign and little-endian 64-bit words, the form of
    /// `napi_create_bigint_words`. An empty word list is zero.
    fn bigint_from_words(&mut self, negative: bool, words: &[u64]) -> JsResult<Value>;

    /// The global object of the context.
    fn global(&mut self) -> Value;

    // ----- inspection -------------------------------------------------------

    /// Primitive classification of a value.
    fn kind(&mut self, value: Value) -> ValueKind;

    /// Internal class of an object; `None` when the value is not an object.
    fn object_class(&mut self, value: Value) -> Option<ObjectClass>;

    /// `true` when the value is callable.
    fn is_callable(&mut self, value: Value) -> bool;

    /// `true` when the value is a constructor.
    fn is_constructor(&mut self, value: Value) -> bool;

    /// `true` when the value is an array (`Array.isArray`).
    fn is_array(&mut self, value: Value) -> bool;

    /// `true` when the value is an error object.
    fn is_error(&mut self, value: Value) -> bool;

    /// `strictEquals(a, b)`: the `===` operator. It never throws.
    fn strict_equals(&mut self, a: Value, b: Value) -> bool;

    /// `SameValue(a, b)`: the comparison of `Object.is`.
    fn same_value(&mut self, a: Value, b: Value) -> bool;

    // ----- extraction (no coercion) -----------------------------------------

    /// The boolean of a boolean value; `None` for any other value.
    fn as_bool(&mut self, value: Value) -> Option<bool>;

    /// The number of a number value; `None` for any other value.
    fn as_number(&mut self, value: Value) -> Option<f64>;

    /// The text of a string value as UTF-8, with a lone surrogate replaced by
    /// U+FFFD; `None` for any other value.
    fn as_string(&mut self, value: Value) -> Option<String>;

    /// The code units of a string value; `None` for any other value.
    fn as_utf16(&mut self, value: Value) -> Option<Vec<u16>>;

    /// The string as bytes when every code unit is below 256; `None` for any
    /// other value or when a code unit is larger.
    fn as_latin1(&mut self, value: Value) -> Option<Vec<u8>>;

    /// The length of a string in UTF-16 code units; `None` for any other
    /// value.
    fn string_length(&mut self, value: Value) -> Option<usize>;

    /// The value of a bigint truncated to 64 bits and a flag that tells whether
    /// the conversion lost no information; `None` for any other value. The
    /// result is the bit pattern, so a caller that wants `u64` reinterprets it.
    fn as_bigint_i64(&mut self, value: Value) -> Option<(i64, bool)>;

    /// The sign and the little-endian 64-bit words of a bigint.
    fn bigint_words(&mut self, value: Value) -> Option<(bool, Vec<u64>)>;

    /// The description of a symbol; `Some(None)` for a symbol without one;
    /// `None` when the value is not a symbol.
    fn symbol_description(&mut self, value: Value) -> Option<Option<String>>;

    // ----- coercion ---------------------------------------------------------

    /// `ToBoolean`.
    fn to_boolean(&mut self, value: Value) -> bool;

    /// `ToNumber`; can run script code and throw.
    fn to_number(&mut self, value: Value) -> JsResult<f64>;

    /// `ToString`; can run script code and throw. A symbol throws a
    /// `TypeError`.
    fn to_string(&mut self, value: Value) -> JsResult<Value>;

    /// `ToString` followed by the extraction of the text as UTF-8.
    fn to_rust_string(&mut self, value: Value) -> JsResult<String>;

    /// `ToObject`; throws a `TypeError` for `undefined` and `null`.
    fn to_object(&mut self, value: Value) -> JsResult<Value>;

    // ----- objects and arrays -----------------------------------------------

    /// A new empty ordinary object.
    fn new_object(&mut self) -> JsResult<Value>;

    /// A new object with the given prototype; `None` creates an object with no
    /// prototype.
    fn new_object_with_prototype(&mut self, prototype: Option<Value>) -> JsResult<Value>;

    /// A new empty array.
    fn new_array(&mut self) -> JsResult<Value>;

    /// A new array holding `items`.
    fn new_array_from(&mut self, items: &[Value]) -> JsResult<Value>;

    /// The length of an array or array-like object.
    fn array_length(&mut self, array: Value) -> JsResult<u32>;

    /// `object[key]`, including accessors and the prototype chain.
    fn get(&mut self, object: Value, key: PropertyKey<'_>) -> JsResult<Value>;

    /// `object[key] = value` with the semantics of strict mode: a failed
    /// assignment throws.
    fn set(&mut self, object: Value, key: PropertyKey<'_>, value: Value) -> JsResult<()>;

    /// `key in object`.
    fn has(&mut self, object: Value, key: PropertyKey<'_>) -> JsResult<bool>;

    /// `Object.hasOwn(object, key)`.
    fn has_own(&mut self, object: Value, key: PropertyKey<'_>) -> JsResult<bool>;

    /// `delete object[key]`; the result is `false` for a non-configurable
    /// property.
    fn delete(&mut self, object: Value, key: PropertyKey<'_>) -> JsResult<bool>;

    /// `Object.defineProperty` that reports failure with `false` instead of
    /// throwing for a non-configurable or non-extensible target.
    fn define_property(
        &mut self,
        object: Value,
        key: PropertyKey<'_>,
        descriptor: &PropertyDescriptor,
    ) -> JsResult<bool>;

    /// `Object.getOwnPropertyDescriptor`; `None` when the property is absent.
    fn get_own_property_descriptor(
        &mut self,
        object: Value,
        key: PropertyKey<'_>,
    ) -> JsResult<Option<PropertyDescriptor>>;

    /// The keys of an object selected by `filter`, as an ordered list of string
    /// and symbol values (integer keys first, as the language orders them).
    fn own_keys(&mut self, object: Value, filter: KeyFilter) -> JsResult<Vec<Value>>;

    /// The prototype of an object, or `null`.
    fn get_prototype(&mut self, object: Value) -> JsResult<Value>;

    /// Sets the prototype of an object (`Object.setPrototypeOf`).
    fn set_prototype(&mut self, object: Value, prototype: Value) -> JsResult<()>;

    /// `Object.freeze`.
    fn freeze(&mut self, object: Value) -> JsResult<()>;

    /// `Object.seal`.
    fn seal(&mut self, object: Value) -> JsResult<()>;

    /// `value instanceof constructor`.
    fn instance_of(&mut self, value: Value, constructor: Value) -> JsResult<bool>;

    // ----- functions and classes --------------------------------------------

    /// A function object backed by a native callback.
    fn new_function(&mut self, spec: FunctionSpec) -> JsResult<Value>;

    /// A class: a constructor, a prototype and the members of both; see
    /// [`ClassSpec`].
    fn new_class(&mut self, spec: ClassSpec) -> JsResult<Value>;

    /// Calls `function` with `this` and the arguments; an exception of the
    /// callee is the `Err`.
    fn call(&mut self, function: Value, this: Value, args: &[Value]) -> JsResult<Value>;

    /// Calls `function` as a constructor (`new function(...args)`).
    fn construct(&mut self, function: Value, args: &[Value]) -> JsResult<Value>;

    // ----- errors -----------------------------------------------------------

    /// Builds an error object from a description. The object is not thrown;
    /// to throw it, return `Err(Thrown::Value(error))`.
    fn new_error(&mut self, spec: &ErrorSpec) -> JsResult<Value>;

    /// Detached description of a thrown value: for an error object its name,
    /// message, stack and code; for any other value its string conversion.
    fn describe_exception(&mut self, value: Value) -> JsException;

    /// Detached description of a failure in flight.
    fn describe_thrown(&mut self, thrown: &Thrown) -> EngineError;

    // ----- numbers and dates ------------------------------------------------

    /// A `Date` with the given time value in milliseconds since the epoch.
    fn new_date(&mut self, milliseconds: f64) -> JsResult<Value>;

    /// The time value of a `Date`; `None` when the value is not a date.
    fn date_value(&mut self, value: Value) -> Option<f64>;

    // ----- JSON -------------------------------------------------------------

    /// `JSON.parse(text)`.
    fn json_parse(&mut self, text: &str) -> JsResult<Value>;

    /// `JSON.stringify(value)`; `None` when the result is `undefined`.
    fn json_stringify(&mut self, value: Value) -> JsResult<Option<String>>;

    // ----- buffers ----------------------------------------------------------

    /// A new `ArrayBuffer` of `len` zero bytes.
    fn new_array_buffer(&mut self, len: usize) -> JsResult<Value>;

    /// A new `ArrayBuffer` that takes over `bytes` without a copy.
    fn new_array_buffer_from_vec(&mut self, bytes: Vec<u8>) -> JsResult<Value>;

    /// A new `ArrayBuffer` over memory that the host owns; `owner` is dropped
    /// when the buffer is collected or detached (see [`ExternalBytes`]).
    fn new_external_array_buffer(&mut self, owner: Box<dyn ExternalBytes>) -> JsResult<Value>;

    /// A new `SharedArrayBuffer` over `block`.
    fn new_shared_array_buffer(&mut self, block: &SharedBlock) -> JsResult<Value>;

    /// The block behind a `SharedArrayBuffer`; `None` for any other value.
    fn shared_block(&mut self, value: Value) -> Option<SharedBlock>;

    /// Detaches an `ArrayBuffer`: its length becomes zero and its memory is
    /// released (`napi_detach_arraybuffer`).
    fn detach_array_buffer(&mut self, buffer: Value) -> JsResult<()>;

    /// `true` when the `ArrayBuffer` is detached.
    fn is_detached(&mut self, buffer: Value) -> bool;

    /// A typed array over `buffer`. `byte_offset` has to be a multiple of the
    /// element size or the call throws a `RangeError`.
    fn new_typed_array(
        &mut self,
        kind: TypedArrayKind,
        buffer: Value,
        byte_offset: usize,
        length: usize,
    ) -> JsResult<Value>;

    /// A `DataView` over `buffer`.
    fn new_data_view(
        &mut self,
        buffer: Value,
        byte_offset: usize,
        byte_length: usize,
    ) -> JsResult<Value>;

    /// Description of a typed array or a `DataView`; `None` for any other
    /// value.
    fn view_info(&mut self, value: Value) -> Option<ViewInfo>;

    /// Length in bytes of an `ArrayBuffer` or `SharedArrayBuffer`; `None` for
    /// any other value.
    fn buffer_length(&mut self, value: Value) -> Option<usize>;

    /// Address and length of the bytes behind an `ArrayBuffer`, a
    /// `SharedArrayBuffer`, a typed array or a `DataView`; for a view the
    /// address is the one of the view, offset included. `None` for any other
    /// value and for a detached buffer.
    fn raw_bytes(&mut self, value: Value) -> Option<RawBytes>;

    /// Runs `access` over the bytes of a buffer or a view. The slice is valid
    /// only inside the call, and `access` must not call back into the scope.
    /// Returns `false` when the value has no bytes.
    fn with_bytes(&mut self, value: Value, access: &mut dyn FnMut(&mut [u8])) -> bool;

    // ----- promises, jobs ---------------------------------------------------

    /// A pending promise with its resolving functions.
    fn new_promise(&mut self) -> JsResult<PromiseCapability>;

    /// `Promise.resolve(value)`.
    fn promise_resolve(&mut self, value: Value) -> JsResult<Value>;

    /// `Promise.reject(reason)`.
    fn promise_reject(&mut self, reason: Value) -> JsResult<Value>;

    /// State of a promise; `None` when the value is not a promise.
    fn promise_state(&mut self, promise: Value) -> Option<PromiseState>;

    /// Result or reason of a settled promise; `None` when the value is not a
    /// promise or is pending.
    fn promise_result(&mut self, promise: Value) -> Option<Value>;

    /// `promise.then(on_fulfilled, on_rejected)` with native callbacks; the
    /// result is the derived promise. A callback that is `None` passes the
    /// outcome through.
    fn promise_then(
        &mut self,
        promise: Value,
        on_fulfilled: Option<NativeFn>,
        on_rejected: Option<NativeFn>,
    ) -> JsResult<Value>;

    /// Marks a rejected promise as handled without creating a reaction visible
    /// to scripts, so that the rejection tracker reports no
    /// `unhandledRejection` for it.
    fn promise_mark_handled(&mut self, promise: Value) -> JsResult<()>;

    /// Queues a native callback as a microtask (`queueMicrotask`); it runs in
    /// the order of the job queue of the engine, the same queue as promise
    /// reactions.
    fn enqueue_microtask(&mut self, callback: NativeFn) -> JsResult<()>;

    // ----- evaluation -------------------------------------------------------

    /// Runs the text as a script in the global scope and returns the
    /// completion value.
    fn eval_script(&mut self, source: &str, options: &ScriptOptions) -> JsResult<Value>;

    /// Compiles a function with the given parameter names and body, without
    /// running the body. The text of the function is the body, so line numbers
    /// in stack traces are those of the body; this is the wrapper of
    /// CommonJS modules, `(exports, require, module, __filename, __dirname)`.
    fn compile_function(
        &mut self,
        parameters: &[&str],
        body: &str,
        options: &ScriptOptions,
    ) -> JsResult<Value>;

    /// Checks the syntax of the text without running it; the `Err` is the
    /// `SyntaxError`. With [`CodeKind::Module`] the text is parsed as a module.
    fn check_syntax(
        &mut self,
        source: &str,
        kind: CodeKind,
        options: &ScriptOptions,
    ) -> JsResult<()>;

    /// Compiles the text to bytecode that [`eval_bytecode`](Scope::eval_bytecode)
    /// or the module loader can run later. The bytes are valid for the engine
    /// version in [`EngineInfo::bytecode_version`](crate::EngineInfo::bytecode_version).
    fn compile_bytecode(
        &mut self,
        source: &str,
        kind: CodeKind,
        options: &ScriptOptions,
    ) -> JsResult<Vec<u8>>;

    /// Runs bytecode of a script and returns its completion value. A bytecode
    /// of a module throws a `TypeError`.
    fn eval_bytecode(&mut self, bytecode: &[u8]) -> JsResult<Value>;

    // ----- realms -----------------------------------------------------------

    /// Creates a realm: a second context of the same runtime, with its own
    /// global object and its own built-ins. The result is an anchor object.
    /// The anchor keeps the realm alive and is the argument of the other
    /// `realm` methods; the engine collects the realm together with the anchor
    /// and every object that refers to it, so a realm that the program drops
    /// does not leak. Host functions, classes and persistent handles are shared
    /// by all realms of the runtime.
    fn new_realm(&mut self) -> JsResult<Value>;

    /// The global object of the realm of `anchor`.
    fn realm_global(&mut self, anchor: Value) -> JsResult<Value>;

    /// Runs the text as a script in the global scope of the realm of `anchor`
    /// and returns the completion value.
    fn eval_script_in_realm(
        &mut self,
        anchor: Value,
        source: &str,
        options: &ScriptOptions,
    ) -> JsResult<Value>;

    /// Compiles a function in the realm of `anchor`, as
    /// [`compile_function`](Scope::compile_function) does in the current one.
    fn compile_function_in_realm(
        &mut self,
        anchor: Value,
        parameters: &[&str],
        body: &str,
        options: &ScriptOptions,
    ) -> JsResult<Value>;

    /// The flag behind the interrupt handle of the runtime; while it is set the
    /// engine terminates the running script.
    fn interrupt_flag(&mut self) -> Arc<AtomicBool>;

    /// Counters of the memory of the runtime, as
    /// [`Runtime::memory_usage`](crate::Runtime::memory_usage) reports them.
    fn memory_usage(&mut self) -> crate::MemoryUsage;

    // ----- modules ----------------------------------------------------------

    /// Declares, links and evaluates the ES module with source `source` and the
    /// canonical name `url` (the name that [`ModuleHost`](crate::ModuleHost)
    /// would return). Returns the evaluation promise: it settles when the
    /// module and its dependencies, including top-level `await`, finished.
    fn eval_module(&mut self, source: &str, url: &str) -> JsResult<Value>;

    /// Declares, links and evaluates a module from bytecode.
    fn eval_module_bytecode(&mut self, bytecode: &[u8], url: &str) -> JsResult<Value>;

    /// Loads, links and evaluates the module that `specifier` names relative to
    /// `referrer` through the installed host, the operation behind `import()`.
    /// Returns a promise of the module namespace object.
    fn import_module(
        &mut self,
        specifier: &str,
        referrer: &str,
        attributes: &ImportAttributes,
    ) -> JsResult<Value>;

    /// The namespace object of a module that is already loaded; `None` when
    /// the module is unknown to the runtime.
    fn module_namespace(&mut self, url: &str) -> JsResult<Option<Value>>;

    /// Re-reads the exports of the synthetic module `url` from its `exports`
    /// object and updates the live bindings (`syncBuiltinESMExports`).
    fn sync_synthetic_exports(&mut self, url: &str) -> JsResult<()>;

    // ----- external values, wrapping, tags ----------------------------------

    /// A value of kind [`ValueKind::External`] that holds host data
    /// (`napi_create_external`). The data is dropped when the value is
    /// collected; the drop runs inside the collector and must not call into
    /// JavaScript.
    fn new_external(&mut self, data: Rc<dyn Any>) -> JsResult<Value>;

    /// The data of an external value; `None` for any other value.
    fn external_data(&mut self, value: Value) -> Option<Rc<dyn Any>>;

    /// Associates host data with an object (`napi_wrap`). Throws when the
    /// object is already wrapped. The data is dropped when the object is
    /// collected or [`remove_wrap`](Scope::remove_wrap) returns it.
    fn wrap(&mut self, object: Value, data: Rc<dyn Any>) -> JsResult<()>;

    /// The data that [`wrap`](Scope::wrap) attached; `None` when the object is
    /// not wrapped.
    fn wrapped(&mut self, object: Value) -> JsResult<Option<Rc<dyn Any>>>;

    /// Detaches and returns the data of [`wrap`](Scope::wrap) (`napi_remove_wrap`).
    fn remove_wrap(&mut self, object: Value) -> JsResult<Option<Rc<dyn Any>>>;

    /// Tags an object with a 128-bit tag (`napi_type_tag_object`). Returns
    /// `false` when the object already has a tag.
    fn type_tag(&mut self, object: Value, tag: [u64; 2]) -> JsResult<bool>;

    /// `true` when the object carries exactly this tag
    /// (`napi_check_object_type_tag`).
    fn check_type_tag(&mut self, object: Value, tag: [u64; 2]) -> JsResult<bool>;

    /// Registers code that runs after the object has been collected
    /// (`napi_add_finalizer`). The runtime runs it in
    /// [`Runtime::drain_finalizers`](crate::Runtime::drain_finalizers).
    fn add_finalizer(&mut self, object: Value, finalizer: Finalizer) -> JsResult<()>;

    // ----- persistent handles -----------------------------------------------

    /// Creates a persistent handle with the given initial reference count
    /// (`napi_create_reference`). With count zero the handle is weak for
    /// objects and functions.
    fn persist(&mut self, value: Value, initial_count: u32) -> JsResult<Persistent>;

    /// The value of a persistent handle in the current frame; `None` when the
    /// handle is weak and the value was collected, or the handle is deleted.
    fn persistent_get(&mut self, handle: Persistent) -> Option<Value>;

    /// Increments the count and returns the new count; a weak handle becomes
    /// strong. Returns `None` for a deleted handle.
    fn persistent_ref(&mut self, handle: Persistent) -> Option<u32>;

    /// Decrements the count and returns the new count; at zero the handle
    /// becomes weak for objects and functions. Returns `None` for a deleted
    /// handle or a count that is already zero.
    fn persistent_unref(&mut self, handle: Persistent) -> Option<u32>;

    /// Deletes a persistent handle and releases what it held.
    fn persistent_delete(&mut self, handle: Persistent);

    // ----- handle scopes ----------------------------------------------------

    /// Opens a handle scope. Handles created after the call are released by
    /// [`handle_scope_close`](Scope::handle_scope_close). The scope reserves
    /// one slot below its handles for [`handle_scope_escape`](Scope::handle_scope_escape).
    fn handle_scope_open(&mut self) -> HandleScope;

    /// Closes a handle scope and every scope opened after it; the handles of
    /// the scope become invalid.
    fn handle_scope_close(&mut self, scope: HandleScope);

    /// Moves a value out of a handle scope: the returned handle stays valid
    /// after the scope is closed. A scope escapes one value at most; a second
    /// call throws an `Error` with the code `ERR_ESCAPE_TWICE`.
    fn handle_scope_escape(&mut self, scope: HandleScope, value: Value) -> JsResult<Value>;

    // ----- host data and runtime services -----------------------------------

    /// Host data that was stored for `key` in the runtime.
    fn host_data(&mut self, key: &'static str) -> Option<Rc<dyn Any>>;

    /// Stores host data for `key` in the runtime; an existing entry is
    /// replaced and returned. The entries are dropped with the runtime.
    fn set_host_data(&mut self, key: &'static str, data: Rc<dyn Any>) -> Option<Rc<dyn Any>>;

    /// Runs a garbage collection.
    fn collect_garbage(&mut self);
}

/// Typed convenience methods over [`Scope`], available on every scope
/// including `dyn Scope`.
pub trait ScopeExt: Scope {
    /// The host data of `key` downcast to `T`; `None` when the entry is absent
    /// or has another type.
    fn host_data_as<T: Any>(&mut self, key: &'static str) -> Option<Rc<T>> {
        self.host_data(key)
            .and_then(|data| data.downcast::<T>().ok())
    }

    /// Stores `data` for `key` in the runtime.
    fn store_host_data<T: Any>(&mut self, key: &'static str, data: T) -> Option<Rc<dyn Any>> {
        self.set_host_data(key, Rc::new(data))
    }

    /// `object[name]` for a string key.
    fn get_named(&mut self, object: Value, name: &str) -> JsResult<Value> {
        self.get(object, PropertyKey::Name(name))
    }

    /// `object[name] = value` for a string key.
    fn set_named(&mut self, object: Value, name: &str, value: Value) -> JsResult<()> {
        self.set(object, PropertyKey::Name(name), value)
    }

    /// Creates a function that is not a constructor from a closure.
    fn function_from<F>(&mut self, name: &str, length: u32, callback: F) -> JsResult<Value>
    where
        F: Fn(&mut dyn Scope, &crate::native::CallInfo<'_>) -> JsResult<Value> + 'static,
    {
        self.new_function(FunctionSpec::new(
            name,
            length,
            crate::native::native_fn(callback),
        ))
    }

    /// Defines a method `name` on `object`: writable, configurable, not
    /// enumerable, as for the methods of built-in objects.
    fn set_method<F>(&mut self, object: Value, name: &str, length: u32, callback: F) -> JsResult<()>
    where
        F: Fn(&mut dyn Scope, &crate::native::CallInfo<'_>) -> JsResult<Value> + 'static,
    {
        let function = self.function_from(name, length, callback)?;
        let descriptor =
            PropertyDescriptor::data(function, crate::value::PropertyAttributes::METHOD);
        self.define_property(object, PropertyKey::Name(name), &descriptor)
            .map(|_| ())
    }

    /// Creates a string value and stores it as `object[name]`.
    fn set_string(&mut self, object: Value, name: &str, text: &str) -> JsResult<()> {
        let value = self.string(text)?;
        self.set(object, PropertyKey::Name(name), value)
    }

    /// Creates a number value and stores it as `object[name]`.
    fn set_number(&mut self, object: Value, name: &str, number: f64) -> JsResult<()> {
        let value = self.number(number);
        self.set(object, PropertyKey::Name(name), value)
    }

    /// Creates a boolean value and stores it as `object[name]`.
    fn set_bool(&mut self, object: Value, name: &str, flag: bool) -> JsResult<()> {
        let value = self.boolean(flag);
        self.set(object, PropertyKey::Name(name), value)
    }
}

impl<S: Scope + ?Sized> ScopeExt for S {}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
