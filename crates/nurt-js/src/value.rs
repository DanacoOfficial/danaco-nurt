// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-js/src/value.rs
// Responsibility:   Value handles and the plain data types of the engine facade.
// Dependencies:     std
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Value handles and the plain data types of the engine facade.
//!
//! A [`Value`] is a small copyable handle. It names a slot in the handle table
//! of the frame of a [`Scope`](crate::Scope) and has no lifetime parameter, so
//! that code written against the facade is the same for every backend. A
//! [`Persistent`] names a slot in the table of the runtime and outlives
//! frames.

use std::marker::PhantomData;
use std::rc::Rc;

/// Handle to a JavaScript value.
///
/// A handle is valid in the frame of the scope that produced it and in the
/// frames nested inside that frame (the callbacks that run while the frame is
/// open). Using a handle after its frame ended is a programming error that the
/// backend reports as a thrown `Error` with the code `ERR_INVALID_HANDLE`.
/// Two handles to the same JavaScript value are not equal as handles; compare
/// values with [`Scope::strict_equals`](crate::Scope::strict_equals) or
/// [`Scope::same_value`](crate::Scope::same_value).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Value {
    slot: u32,
    epoch: u32,
}

impl Value {
    /// Builds a handle from the slot index and the epoch of the frame table.
    /// Backends are the only callers.
    pub const fn from_raw(slot: u32, epoch: u32) -> Value {
        Value { slot, epoch }
    }

    /// Index of the slot in the handle table.
    pub const fn slot(self) -> u32 {
        self.slot
    }

    /// Epoch of the handle table that issued the handle; a stale handle has an
    /// epoch that differs from the one of its slot.
    pub const fn epoch(self) -> u32 {
        self.epoch
    }
}

/// Handle to a value that a runtime keeps alive across frames.
///
/// A persistent handle carries a reference count. While the count is above
/// zero the runtime holds the value strongly. At count zero the value is held
/// weakly when it is an object or a function, and is collected when nothing
/// else refers to it; a value of any other kind (a primitive, a symbol)
/// stays strong. This is the model of `napi_ref`. A persistent handle belongs
/// to the thread of its runtime and is not `Send`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Persistent {
    id: u64,
    _thread_bound: PhantomData<Rc<()>>,
}

impl Persistent {
    /// Builds a handle from the identifier issued by the runtime. Backends are
    /// the only callers.
    pub const fn from_raw(id: u64) -> Persistent {
        Persistent {
            id,
            _thread_bound: PhantomData,
        }
    }

    /// Identifier of the entry in the table of the runtime.
    pub const fn id(self) -> u64 {
        self.id
    }
}

/// Primitive classification of a value, the set of `napi_valuetype`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ValueKind {
    /// The value `undefined`.
    Undefined,
    /// The value `null`.
    Null,
    /// A boolean.
    Boolean,
    /// A number.
    Number,
    /// A string.
    String,
    /// A symbol.
    Symbol,
    /// A bigint.
    BigInt,
    /// An object that is not callable and not an external value.
    Object,
    /// A callable object.
    Function,
    /// An external value created by [`Scope::new_external`](crate::Scope::new_external).
    External,
}

/// Element type of a typed array.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TypedArrayKind {
    /// `Int8Array`.
    Int8,
    /// `Uint8Array`.
    Uint8,
    /// `Uint8ClampedArray`.
    Uint8Clamped,
    /// `Int16Array`.
    Int16,
    /// `Uint16Array`.
    Uint16,
    /// `Int32Array`.
    Int32,
    /// `Uint32Array`.
    Uint32,
    /// `Float16Array`.
    Float16,
    /// `Float32Array`.
    Float32,
    /// `Float64Array`.
    Float64,
    /// `BigInt64Array`.
    BigInt64,
    /// `BigUint64Array`.
    BigUint64,
}

impl TypedArrayKind {
    /// Size of one element in bytes.
    pub const fn element_size(self) -> usize {
        match self {
            TypedArrayKind::Int8 | TypedArrayKind::Uint8 | TypedArrayKind::Uint8Clamped => 1,
            TypedArrayKind::Int16 | TypedArrayKind::Uint16 | TypedArrayKind::Float16 => 2,
            TypedArrayKind::Int32 | TypedArrayKind::Uint32 | TypedArrayKind::Float32 => 4,
            TypedArrayKind::Float64 | TypedArrayKind::BigInt64 | TypedArrayKind::BigUint64 => 8,
        }
    }

    /// Name of the global constructor, for example `"Uint8Array"`.
    pub const fn constructor_name(self) -> &'static str {
        match self {
            TypedArrayKind::Int8 => "Int8Array",
            TypedArrayKind::Uint8 => "Uint8Array",
            TypedArrayKind::Uint8Clamped => "Uint8ClampedArray",
            TypedArrayKind::Int16 => "Int16Array",
            TypedArrayKind::Uint16 => "Uint16Array",
            TypedArrayKind::Int32 => "Int32Array",
            TypedArrayKind::Uint32 => "Uint32Array",
            TypedArrayKind::Float16 => "Float16Array",
            TypedArrayKind::Float32 => "Float32Array",
            TypedArrayKind::Float64 => "Float64Array",
            TypedArrayKind::BigInt64 => "BigInt64Array",
            TypedArrayKind::BigUint64 => "BigUint64Array",
        }
    }
}

/// Internal class of an object, the information behind `util.types.*`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ObjectClass {
    /// An ordinary object, or any object without a more specific class.
    Plain,
    /// An `Array`.
    Array,
    /// An error object (`util.types.isNativeError`).
    Error,
    /// A `Date`.
    Date,
    /// A `RegExp`.
    RegExp,
    /// A `Promise`.
    Promise,
    /// A `Map`.
    Map,
    /// A `Set`.
    Set,
    /// A `WeakMap`.
    WeakMap,
    /// A `WeakSet`.
    WeakSet,
    /// A `WeakRef`.
    WeakRef,
    /// An `ArrayBuffer`.
    ArrayBuffer,
    /// A `SharedArrayBuffer`.
    SharedArrayBuffer,
    /// A typed array of the given element type.
    TypedArray(TypedArrayKind),
    /// A `DataView`.
    DataView,
    /// A `Proxy`.
    Proxy,
    /// An `arguments` object.
    Arguments,
    /// A boxed boolean.
    BooleanObject,
    /// A boxed number.
    NumberObject,
    /// A boxed string.
    StringObject,
    /// A boxed symbol.
    SymbolObject,
    /// A boxed bigint.
    BigIntObject,
    /// An iterator of a `Map`.
    MapIterator,
    /// An iterator of a `Set`.
    SetIterator,
    /// A generator object.
    GeneratorObject,
    /// A module namespace object.
    ModuleNamespace,
    /// An ordinary function or a class constructor.
    Function,
    /// An `async` function.
    AsyncFunction,
    /// A generator function.
    GeneratorFunction,
    /// An `async` generator function.
    AsyncGeneratorFunction,
}

/// Key of a property in the accessors of [`Scope`](crate::Scope).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PropertyKey<'a> {
    /// A string key.
    Name(&'a str),
    /// An array index; the engine stores it as the canonical numeric key.
    Index(u32),
    /// A key given as a value: a symbol, or any value that the engine converts
    /// to a property key.
    Value(Value),
}

/// Attributes of a data property.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct PropertyAttributes {
    /// The value can be changed by assignment.
    pub writable: bool,
    /// The property appears in enumeration.
    pub enumerable: bool,
    /// The property can be deleted and its attributes redefined.
    pub configurable: bool,
}

impl PropertyAttributes {
    /// All attributes off (`napi_default`).
    pub const NONE: PropertyAttributes = PropertyAttributes {
        writable: false,
        enumerable: false,
        configurable: false,
    };

    /// All attributes on, as for a property created by assignment.
    pub const ALL: PropertyAttributes = PropertyAttributes {
        writable: true,
        enumerable: true,
        configurable: true,
    };

    /// Writable and configurable but not enumerable, as for built-in methods.
    pub const METHOD: PropertyAttributes = PropertyAttributes {
        writable: true,
        enumerable: false,
        configurable: true,
    };

    /// Builds attributes from the three flags.
    pub const fn new(writable: bool, enumerable: bool, configurable: bool) -> PropertyAttributes {
        PropertyAttributes {
            writable,
            enumerable,
            configurable,
        }
    }
}

/// Descriptor given to [`Scope::define_property`](crate::Scope::define_property).
///
/// A field set to `None` is absent from the descriptor, as in
/// `Object.defineProperty`. A data descriptor sets `value` and `writable`; an
/// accessor descriptor sets `get` and `set`; the two forms do not mix.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct PropertyDescriptor {
    /// Value of a data property.
    pub value: Option<Value>,
    /// Getter function of an accessor property, or `undefined`.
    pub get: Option<Value>,
    /// Setter function of an accessor property, or `undefined`.
    pub set: Option<Value>,
    /// Writable flag of a data property.
    pub writable: Option<bool>,
    /// Enumerable flag.
    pub enumerable: Option<bool>,
    /// Configurable flag.
    pub configurable: Option<bool>,
}

impl PropertyDescriptor {
    /// Descriptor of a data property with all attributes given.
    pub const fn data(value: Value, attributes: PropertyAttributes) -> PropertyDescriptor {
        PropertyDescriptor {
            value: Some(value),
            get: None,
            set: None,
            writable: Some(attributes.writable),
            enumerable: Some(attributes.enumerable),
            configurable: Some(attributes.configurable),
        }
    }

    /// Descriptor of an accessor property. `get` and `set` are function
    /// values; `None` leaves the half absent.
    pub const fn accessor(
        get: Option<Value>,
        set: Option<Value>,
        enumerable: bool,
        configurable: bool,
    ) -> PropertyDescriptor {
        PropertyDescriptor {
            value: None,
            get,
            set,
            writable: None,
            enumerable: Some(enumerable),
            configurable: Some(configurable),
        }
    }
}

/// Selection of keys for [`Scope::own_keys`](crate::Scope::own_keys), the
/// options of `napi_get_all_property_names`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct KeyFilter {
    /// Stop at the object itself; when `false`, the keys of the prototype chain
    /// follow, nearest prototype first.
    pub own_only: bool,
    /// Include string keys.
    pub strings: bool,
    /// Include symbol keys.
    pub symbols: bool,
    /// Keep only enumerable properties.
    pub only_enumerable: bool,
    /// Keep only writable properties.
    pub only_writable: bool,
    /// Keep only configurable properties.
    pub only_configurable: bool,
    /// Return integer keys as numbers; when `false`, as strings.
    pub index_keys_as_numbers: bool,
}

impl KeyFilter {
    /// Own enumerable string keys with integer keys as strings, the keys of
    /// `Object.keys`.
    pub const OWN_ENUMERABLE_STRINGS: KeyFilter = KeyFilter {
        own_only: true,
        strings: true,
        symbols: false,
        only_enumerable: true,
        only_writable: false,
        only_configurable: false,
        index_keys_as_numbers: false,
    };

    /// Every own key, strings and symbols, regardless of attributes, the keys
    /// of `Reflect.ownKeys`.
    pub const OWN_ALL: KeyFilter = KeyFilter {
        own_only: true,
        strings: true,
        symbols: true,
        only_enumerable: false,
        only_writable: false,
        only_configurable: false,
        index_keys_as_numbers: false,
    };

    /// Enumerable string keys along the prototype chain, the keys of a
    /// `for...in` loop.
    pub const FOR_IN: KeyFilter = KeyFilter {
        own_only: false,
        strings: true,
        symbols: false,
        only_enumerable: true,
        only_writable: false,
        only_configurable: false,
        index_keys_as_numbers: false,
    };
}

/// State of a promise.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PromiseState {
    /// Neither fulfilled nor rejected.
    Pending,
    /// Fulfilled with a value.
    Fulfilled,
    /// Rejected with a reason.
    Rejected,
}

/// The three handles of a promise capability.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PromiseCapability {
    /// The promise.
    pub promise: Value,
    /// Function that fulfills the promise.
    pub resolve: Value,
    /// Function that rejects the promise.
    pub reject: Value,
}

/// Symbols that the language defines.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WellKnownSymbol {
    /// `Symbol.asyncIterator`.
    AsyncIterator,
    /// `Symbol.hasInstance`.
    HasInstance,
    /// `Symbol.isConcatSpreadable`.
    IsConcatSpreadable,
    /// `Symbol.iterator`.
    Iterator,
    /// `Symbol.match`.
    Match,
    /// `Symbol.matchAll`.
    MatchAll,
    /// `Symbol.replace`.
    Replace,
    /// `Symbol.search`.
    Search,
    /// `Symbol.species`.
    Species,
    /// `Symbol.split`.
    Split,
    /// `Symbol.toPrimitive`.
    ToPrimitive,
    /// `Symbol.toStringTag`.
    ToStringTag,
    /// `Symbol.unscopables`.
    Unscopables,
}

impl WellKnownSymbol {
    /// Name of the static property of `Symbol`, for example `"iterator"`.
    pub const fn property_name(self) -> &'static str {
        match self {
            WellKnownSymbol::AsyncIterator => "asyncIterator",
            WellKnownSymbol::HasInstance => "hasInstance",
            WellKnownSymbol::IsConcatSpreadable => "isConcatSpreadable",
            WellKnownSymbol::Iterator => "iterator",
            WellKnownSymbol::Match => "match",
            WellKnownSymbol::MatchAll => "matchAll",
            WellKnownSymbol::Replace => "replace",
            WellKnownSymbol::Search => "search",
            WellKnownSymbol::Species => "species",
            WellKnownSymbol::Split => "split",
            WellKnownSymbol::ToPrimitive => "toPrimitive",
            WellKnownSymbol::ToStringTag => "toStringTag",
            WellKnownSymbol::Unscopables => "unscopables",
        }
    }
}

/// Description of an `ArrayBuffer` view, a typed array or a `DataView`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ViewInfo {
    /// Element type; `None` for a `DataView`.
    pub kind: Option<TypedArrayKind>,
    /// The `ArrayBuffer` or `SharedArrayBuffer` that backs the view.
    pub buffer: Value,
    /// Offset of the view in the buffer, in bytes.
    pub byte_offset: usize,
    /// Length of the view in bytes.
    pub byte_length: usize,
    /// Length of the view in elements; equal to `byte_length` for a `DataView`.
    pub length: usize,
}

/// Plain value for the properties of an [`ErrorSpec`](crate::ErrorSpec).
#[derive(Clone, Debug, PartialEq)]
pub enum PlainValue {
    /// `undefined`.
    Undefined,
    /// `null`.
    Null,
    /// A boolean.
    Bool(bool),
    /// An integer, stored as a number.
    Int(i64),
    /// A floating point number.
    Number(f64),
    /// A string.
    Str(String),
}

impl From<&str> for PlainValue {
    /// Converts the text slice.
    fn from(value: &str) -> PlainValue {
        PlainValue::Str(value.to_owned())
    }
}

impl From<String> for PlainValue {
    /// Converts the string.
    fn from(value: String) -> PlainValue {
        PlainValue::Str(value)
    }
}

impl From<i64> for PlainValue {
    /// Converts the 64-bit integer.
    fn from(value: i64) -> PlainValue {
        PlainValue::Int(value)
    }
}

impl From<i32> for PlainValue {
    /// Converts the 32-bit integer.
    fn from(value: i32) -> PlainValue {
        PlainValue::Int(i64::from(value))
    }
}

impl From<bool> for PlainValue {
    /// Converts the boolean.
    fn from(value: bool) -> PlainValue {
        PlainValue::Bool(value)
    }
}

impl From<f64> for PlainValue {
    /// Converts the floating-point number.
    fn from(value: f64) -> PlainValue {
        PlainValue::Number(value)
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
