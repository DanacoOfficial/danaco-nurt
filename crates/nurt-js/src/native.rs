// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-js/src/native.rs
// Responsibility:   Native functions, classes, finalizers and external memory of the engine facade.
// Dependencies:     std, crate::scope, crate::value, crate::error
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Native functions, classes, finalizers and external memory.

use std::rc::Rc;

use crate::error::JsResult;
use crate::scope::Scope;
use crate::value::{PropertyAttributes, Value};

/// Arguments of one call of a native function.
#[derive(Clone, Copy, Debug)]
pub struct CallInfo<'a> {
    /// The function object that is running.
    pub callee: Value,
    /// The `this` value of the call. In a construct call this is a new ordinary
    /// object whose prototype is the `prototype` property of
    /// [`CallInfo::new_target`].
    pub this: Value,
    /// The arguments as passed by the caller.
    pub args: &'a [Value],
    /// `new.target` of the call; `Some` when the function runs as a
    /// constructor.
    pub new_target: Option<Value>,
}

impl CallInfo<'_> {
    /// Number of arguments.
    pub fn len(&self) -> usize {
        self.args.len()
    }

    /// `true` when the call has no arguments.
    pub fn is_empty(&self) -> bool {
        self.args.is_empty()
    }

    /// Argument at `index`, or `None` when the caller passed fewer.
    pub fn get(&self, index: usize) -> Option<Value> {
        self.args.get(index).copied()
    }

    /// Argument at `index`, or `undefined` when the caller passed fewer.
    pub fn arg(&self, scope: &mut dyn Scope, index: usize) -> Value {
        match self.args.get(index) {
            Some(value) => *value,
            None => scope.undefined(),
        }
    }

    /// `true` when the function runs as a constructor (`new f()`).
    pub fn is_construct_call(&self) -> bool {
        self.new_target.is_some()
    }
}

/// Body of a native function.
///
/// The callback receives the scope of its own call and the arguments. It
/// returns the result value or the failure to throw. In a construct call the
/// callback usually returns [`CallInfo::this`]; a returned object replaces the
/// result of the `new` expression, and any other returned value is ignored.
/// The closure is shared and runs on the thread of its runtime, so it needs
/// neither `Send` nor `Sync`; state that changes lives in `Cell` and `RefCell`.
pub type NativeFn = Rc<dyn Fn(&mut dyn Scope, &CallInfo<'_>) -> JsResult<Value>>;

/// Wraps a closure as a [`NativeFn`].
pub fn native_fn<F>(callback: F) -> NativeFn
where
    F: Fn(&mut dyn Scope, &CallInfo<'_>) -> JsResult<Value> + 'static,
{
    Rc::new(callback)
}

/// Description of a function created by
/// [`Scope::new_function`](crate::Scope::new_function).
#[derive(Clone)]
pub struct FunctionSpec {
    /// Value of the `name` property.
    pub name: String,
    /// Value of the `length` property, the number of declared parameters.
    pub length: u32,
    /// `true` when `new` is allowed on the function. A function that is not a
    /// constructor throws a `TypeError` when called with `new`.
    pub constructor: bool,
    /// Body of the function.
    pub callback: NativeFn,
}

impl FunctionSpec {
    /// Spec of a function that cannot be used with `new`.
    pub fn new(name: impl Into<String>, length: u32, callback: NativeFn) -> FunctionSpec {
        FunctionSpec {
            name: name.into(),
            length,
            constructor: false,
            callback,
        }
    }
}

/// Name of a class member.
#[derive(Clone, Debug)]
pub enum MemberName {
    /// A string name.
    Name(String),
    /// A symbol, given as a value of the frame that builds the class.
    Symbol(Value),
}

/// Kind of a class member.
#[derive(Clone)]
pub enum MemberKind {
    /// A data property with a fixed value.
    Value(Value),
    /// A method.
    Method(NativeFn),
    /// An accessor with an optional getter and setter.
    Accessor {
        /// Getter, called with no arguments.
        get: Option<NativeFn>,
        /// Setter, called with the assigned value.
        set: Option<NativeFn>,
    },
}

/// One member of a class description.
#[derive(Clone)]
pub struct MemberSpec {
    /// Name of the member.
    pub name: MemberName,
    /// `true` for a member of the constructor, `false` for a member of the
    /// prototype.
    pub is_static: bool,
    /// Attributes of the property; for an accessor only `enumerable` and
    /// `configurable` apply.
    pub attributes: PropertyAttributes,
    /// Kind and content of the member.
    pub kind: MemberKind,
}

impl MemberSpec {
    /// Method on the prototype, non-enumerable, writable and configurable.
    pub fn method(name: impl Into<String>, callback: NativeFn) -> MemberSpec {
        MemberSpec {
            name: MemberName::Name(name.into()),
            is_static: false,
            attributes: PropertyAttributes::METHOD,
            kind: MemberKind::Method(callback),
        }
    }

    /// Static method on the constructor, non-enumerable, writable and
    /// configurable.
    pub fn static_method(name: impl Into<String>, callback: NativeFn) -> MemberSpec {
        MemberSpec {
            name: MemberName::Name(name.into()),
            is_static: true,
            attributes: PropertyAttributes::METHOD,
            kind: MemberKind::Method(callback),
        }
    }

    /// Accessor on the prototype, non-enumerable and configurable.
    pub fn accessor(
        name: impl Into<String>,
        get: Option<NativeFn>,
        set: Option<NativeFn>,
    ) -> MemberSpec {
        MemberSpec {
            name: MemberName::Name(name.into()),
            is_static: false,
            attributes: PropertyAttributes::new(false, false, true),
            kind: MemberKind::Accessor { get, set },
        }
    }

    /// Data property on the prototype.
    pub fn value(
        name: impl Into<String>,
        value: Value,
        attributes: PropertyAttributes,
    ) -> MemberSpec {
        MemberSpec {
            name: MemberName::Name(name.into()),
            is_static: false,
            attributes,
            kind: MemberKind::Value(value),
        }
    }
}

/// Description of a class created by
/// [`Scope::new_class`](crate::Scope::new_class), the contents of
/// `napi_define_class`.
#[derive(Clone)]
pub struct ClassSpec {
    /// Value of the `name` property of the constructor.
    pub name: String,
    /// Value of the `length` property of the constructor.
    pub length: u32,
    /// Body of the constructor. The function is a constructor and is called
    /// without `new` as well; [`CallInfo::is_construct_call`] tells the cases
    /// apart.
    pub constructor: NativeFn,
    /// Parent class; the prototype of the new prototype object is the
    /// `prototype` property of the parent, and the prototype of the new
    /// constructor is the parent constructor.
    pub parent: Option<Value>,
    /// Members of the prototype and of the constructor.
    pub members: Vec<MemberSpec>,
}

impl ClassSpec {
    /// Class with no parent and no members.
    pub fn new(name: impl Into<String>, length: u32, constructor: NativeFn) -> ClassSpec {
        ClassSpec {
            name: name.into(),
            length,
            constructor,
            parent: None,
            members: Vec::new(),
        }
    }

    /// Appends a member.
    #[must_use]
    pub fn with_member(mut self, member: MemberSpec) -> ClassSpec {
        self.members.push(member);
        self
    }
}

/// Code that runs when an object has been collected, with access to a scope.
///
/// The engine does not run a finalizer inside the collector. It queues the
/// finalizer, and [`Runtime::drain_finalizers`](crate::Runtime::drain_finalizers)
/// runs the queue at a point where script code may run. A finalizer therefore
/// can call into JavaScript, but the object it belongs to no longer exists.
pub type Finalizer = Box<dyn FnOnce(&mut dyn Scope)>;

#[allow(
    unsafe_code,
    reason = "the trait states the address stability that the backend relies on when it hands the memory to the engine"
)]
/// Memory that the host owns and that an `ArrayBuffer` exposes without a copy.
///
/// The engine calls `bytes` once, when it creates the buffer, and drops the
/// value when the buffer is collected or detached. `Drop` runs inside the
/// collector, so it must not call into JavaScript; code that needs a scope
/// uses [`Finalizer`] through
/// [`Scope::add_finalizer`](crate::Scope::add_finalizer).
///
/// # Safety
///
/// The slice from [`ExternalBytes::bytes`] keeps its address and length and stays valid until drop.
pub unsafe trait ExternalBytes: 'static {
    /// The memory region of the buffer.
    fn bytes(&mut self) -> &mut [u8];
}

#[allow(
    unsafe_code,
    reason = "implements the unsafe marker trait for an owner with stable storage"
)]
// SAFETY: a `Vec<u8>` keeps its heap block at a fixed address until it is
// dropped or grown, and the engine does not grow it.
unsafe impl ExternalBytes for Vec<u8> {
    /// Returns the bytes of the vector for mutation.
    fn bytes(&mut self) -> &mut [u8] {
        self.as_mut_slice()
    }
}

#[allow(
    unsafe_code,
    reason = "implements the unsafe marker trait for an owner with stable storage"
)]
// SAFETY: a boxed slice keeps its heap block at a fixed address until it is
// dropped.
unsafe impl ExternalBytes for Box<[u8]> {
    /// Returns the bytes of the slice for mutation.
    fn bytes(&mut self) -> &mut [u8] {
        self
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
