// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-js
// Responsibility:   Engine-independent JavaScript facade with a QuickJS-ng backend.
// Dependencies:     thiserror, rquickjs (feature engine-quickjs)
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Engine-independent JavaScript facade of Danaco Nurt.
//!
//! The Node layer (the bindings, the host, the N-API surface) is written
//! against this crate only. The crate names no engine type in its public
//! interface, so a second engine joins by implementing [`JsEngine`], with no
//! change above it.
//!
//! # Model
//!
//! * [`Runtime`] owns a heap, a job queue and a module registry, and belongs to
//!   one thread. A `worker_threads` worker creates its own runtime.
//! * [`Context`] is a global object with the built-ins of the language.
//!   [`Context::with`] and [`Context::run`] enter it and hand out a
//!   [`Scope`].
//! * [`Scope`] is the single trait through which values are created, read and
//!   changed. A [`Value`] is a copyable handle that is valid in the frame of
//!   its scope; [`Persistent`] outlives frames and models `napi_ref`.
//! * Native functions are closures of type [`NativeFn`] that receive the scope
//!   of the call and a [`CallInfo`]. They fail with [`Thrown`], which carries a
//!   value, a description of an error with its `code`, or a termination.
//! * ES modules go through a [`ModuleHost`] that the Node layer provides:
//!   the resolver and the loader are synchronous and live outside the engine.
//! * Bytecode: [`Scope::compile_bytecode`] and [`Scope::eval_bytecode`], for
//!   the build step of the Node library.
//! * Limits and interruption: [`RuntimeOptions`], [`Runtime::set_memory_limit`],
//!   [`Runtime::set_stack_limit`], [`InterruptHandle`].
//!
//! # Features the engine does not have
//!
//! The backend closes three gaps of QuickJS-ng with explicit mechanisms.
//!
//! * Weak references. A [`Persistent`] with count zero holds an object through
//!   a `WeakRef` that the backend creates in the context, and
//!   [`Scope::persistent_get`] dereferences it. The referent is released by the
//!   collector, so [`Scope::collect_garbage`] makes a weak handle observable
//!   as empty.
//! * Finalizers. The collector of the engine cannot call JavaScript, so a
//!   finalizer registered with [`Scope::add_finalizer`] is queued when the
//!   object is released and runs in [`Runtime::drain_finalizers`], which the
//!   event loop calls after each phase.
//! * Shared memory. A [`SharedBlock`] is allocated by the host and wrapped by
//!   each runtime as a `SharedArrayBuffer`, which lets workers share bytes.

#![deny(missing_docs)]

mod engine;
mod error;
mod module;
mod native;
mod options;
mod scope;
mod shared;
mod value;

#[cfg(feature = "engine-quickjs")]
mod quickjs;

#[cfg(feature = "engine-quickjs")]
pub use quickjs::QuickJsEngine;

/// The engine that the Cargo features of the crate select.
#[cfg(feature = "engine-quickjs")]
pub fn default_engine() -> &'static dyn JsEngine {
    &QuickJsEngine
}

pub use engine::{
    Context, ContextBackend, InterruptHandle, InterruptHandler, JsEngine, MemoryUsage, Runtime,
    RuntimeBackend,
};
pub use error::{EngineError, ErrorKind, ErrorSpec, JsException, JsResult, Termination, Thrown};
pub use module::{
    ImportAttributes, ModuleHost, ModuleSource, PromiseEvent, PromiseHook, RejectionEvent,
    RejectionHook, SyntheticModule,
};
pub use native::{
    CallInfo, ClassSpec, ExternalBytes, Finalizer, FunctionSpec, MemberKind, MemberName,
    MemberSpec, NativeFn, native_fn,
};
pub use options::{
    Capabilities, CodeKind, DEFAULT_MAX_OLD_SPACE_MIB, DEFAULT_STACK_SIZE_KIB, EngineInfo,
    RuntimeOptions, ScriptOptions,
};
pub use scope::{HandleScope, RawBytes, Scope, ScopeExt};
pub use shared::SharedBlock;
pub use value::{
    KeyFilter, ObjectClass, Persistent, PlainValue, PromiseCapability, PromiseState,
    PropertyAttributes, PropertyDescriptor, PropertyKey, TypedArrayKind, Value, ValueKind,
    ViewInfo, WellKnownSymbol,
};

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
