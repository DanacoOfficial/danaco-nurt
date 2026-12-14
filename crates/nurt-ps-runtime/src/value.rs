// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-runtime::value
// Responsibility:   Values of the PowerShell interpreter.
// Dependencies:     nurt_ps_syntax, indexmap, num_bigint, parking_lot, rust_decimal
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Values of the PowerShell interpreter.
//!
//! [`Value`] is the emulation of a .NET object reference. Numbers, strings,
//! characters, dates and time spans are values; arrays, hashtables,
//! `PSObject`s, emulated .NET instances, script blocks and references are
//! shared through [`Arc`] and keep .NET reference semantics: `$b = $a` makes
//! both names refer to the same array, and `$a[0] = 1` is visible through
//! `$b`. Every shared container is guarded by a lock so that values can move
//! between the threads of `ForEach-Object -Parallel` and thread jobs.
//!
//! The [`PartialEq`] implementation compares identity, not PowerShell
//! equality: primitives are equal when type and value are equal, shared
//! values when they are the same object. The `-eq` operator and the
//! conversions are implemented by the runtime.

use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};

use indexmap::IndexMap;
use num_bigint::BigInt;
use nurt_ps_syntax::ast::ScriptBlockAst;
use parking_lot::RwLock;
use rust_decimal::Decimal;

use crate::instance::NetInstance;
use crate::psobject::PsObject;
use crate::types::TypeRef;

/// Folds `text` for comparisons without regard to case, the way .NET
/// `StringComparer.OrdinalIgnoreCase` compares: each character is mapped to
/// its simple upper-case form.
#[must_use]
pub fn fold_case(text: &str) -> String {
    let mut folded = String::with_capacity(text.len());
    for character in text.chars() {
        let mut upper = character.to_uppercase();
        match (upper.next(), upper.next()) {
            (Some(single), None) => folded.push(single),
            _ => folded.push(character),
        }
    }
    folded
}

/// Number of 100-nanosecond ticks in one second, the unit of .NET
/// `DateTime` and `TimeSpan`.
pub const TICKS_PER_SECOND: i64 = 10_000_000;

/// Number of ticks between 0001-01-01T00:00:00 and the Unix epoch
/// 1970-01-01T00:00:00.
pub const UNIX_EPOCH_TICKS: i64 = 621_355_968_000_000_000;

/// `DateTime.Kind`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DateTimeKind {
    /// `Unspecified`.
    #[default]
    Unspecified,
    /// `Utc`.
    Utc,
    /// `Local`.
    Local,
}

/// A .NET `DateTime`: ticks since 0001-01-01T00:00:00 in the clock given by
/// `kind`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PsDateTime {
    /// 100-nanosecond ticks since 0001-01-01T00:00:00.
    pub ticks: i64,
    /// Clock of the value; ignored by comparisons, as in .NET.
    pub kind: DateTimeKindOrd,
}

/// [`DateTimeKind`] wrapped so that it does not take part in the ordering of
/// [`PsDateTime`]; .NET compares dates by ticks only.
#[derive(Clone, Copy, Debug, Default)]
pub struct DateTimeKindOrd(pub DateTimeKind);

impl PartialEq for DateTimeKindOrd {
    /// Returns true because the values are always equal.
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

impl Eq for DateTimeKindOrd {}

impl std::hash::Hash for DateTimeKindOrd {
    fn hash<H: std::hash::Hasher>(&self, _state: &mut H) {}
}

impl PartialOrd for DateTimeKindOrd {
    /// Compares the values as equal.
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for DateTimeKindOrd {
    /// Returns the equal ordering.
    fn cmp(&self, _other: &Self) -> std::cmp::Ordering {
        std::cmp::Ordering::Equal
    }
}

impl PsDateTime {
    /// Creates a date from ticks and a kind.
    #[must_use]
    pub const fn new(ticks: i64, kind: DateTimeKind) -> Self {
        PsDateTime {
            ticks,
            kind: DateTimeKindOrd(kind),
        }
    }

    /// Creates a UTC date from seconds and nanoseconds since the Unix epoch.
    #[must_use]
    pub fn from_unix(seconds: i64, nanoseconds: u32) -> Self {
        let ticks = UNIX_EPOCH_TICKS
            .saturating_add(seconds.saturating_mul(TICKS_PER_SECOND))
            .saturating_add(i64::from(nanoseconds / 100));
        PsDateTime::new(ticks, DateTimeKind::Utc)
    }

    /// The kind of the date.
    #[must_use]
    pub const fn kind(self) -> DateTimeKind {
        self.kind.0
    }

    /// Seconds since the Unix epoch, rounded toward negative infinity, and
    /// the remaining nanoseconds, treating the ticks as UTC.
    #[must_use]
    pub fn to_unix(self) -> (i64, u32) {
        let since_epoch = self.ticks - UNIX_EPOCH_TICKS;
        let seconds = since_epoch.div_euclid(TICKS_PER_SECOND);
        let rest = since_epoch.rem_euclid(TICKS_PER_SECOND);
        let nanoseconds = u32::try_from(rest * 100).unwrap_or(0);
        (seconds, nanoseconds)
    }
}

/// A .NET `TimeSpan`: a signed number of 100-nanosecond ticks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PsTimeSpan {
    /// 100-nanosecond ticks.
    pub ticks: i64,
}

impl PsTimeSpan {
    /// Creates a time span from ticks.
    #[must_use]
    pub const fn from_ticks(ticks: i64) -> Self {
        PsTimeSpan { ticks }
    }

    /// Creates a time span from whole seconds.
    #[must_use]
    pub const fn from_seconds(seconds: i64) -> Self {
        PsTimeSpan {
            ticks: seconds.saturating_mul(TICKS_PER_SECOND),
        }
    }
}

/// A shared, mutable cell holding one value: the storage of a variable and
/// the target of `[ref]`.
pub type ValueCell = Arc<RwLock<Value>>;

/// Creates a new cell holding `value`.
#[must_use]
pub fn new_cell(value: Value) -> ValueCell {
    Arc::new(RwLock::new(value))
}

/// A `[ref]` value: `System.Management.Automation.PSReference`.
#[derive(Clone, Debug)]
pub struct PsReference {
    /// The referenced cell; for `[ref]$x` it is the cell of the variable.
    pub cell: ValueCell,
}

/// An array: `System.Object[]` or a typed array such as `System.Int32[]`.
///
/// Arrays have a fixed length in .NET; `+=` creates a new array. The
/// elements can be replaced in place (`$a[0] = 1`).
#[derive(Clone, Debug)]
pub struct PsArray {
    /// Elements.
    pub items: Arc<RwLock<Vec<Value>>>,
    /// Element type of a typed array (`[int[]]`); `None` for `object[]`.
    pub element_type: Option<TypeRef>,
}

impl PsArray {
    /// Creates an `object[]` from `items`.
    #[must_use]
    pub fn new(items: Vec<Value>) -> Self {
        PsArray {
            items: Arc::new(RwLock::new(items)),
            element_type: None,
        }
    }

    /// Creates a typed array; the elements must already be converted.
    #[must_use]
    pub fn typed(items: Vec<Value>, element_type: TypeRef) -> Self {
        PsArray {
            items: Arc::new(RwLock::new(items)),
            element_type: Some(element_type),
        }
    }

    /// Number of elements.
    #[must_use]
    pub fn len(&self) -> usize {
        self.items.read().len()
    }

    /// Whether the array has no element.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.items.read().is_empty()
    }

    /// A copy of the elements.
    #[must_use]
    pub fn to_vec(&self) -> Vec<Value> {
        self.items.read().clone()
    }

    /// Whether `self` and `other` are the same array.
    #[must_use]
    pub fn same(&self, other: &PsArray) -> bool {
        Arc::ptr_eq(&self.items, &other.items)
    }
}

/// Key of a hashtable entry, compared the way .NET `Object.Equals` compares
/// keys: the type takes part (`1` and `1L` are different keys) and strings
/// are compared without regard to case unless the table is case-sensitive.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum HashKey {
    /// `$null` is not a valid key in .NET; kept so that the runtime can
    /// report the error with the key.
    Null,
    /// A boolean.
    Bool(bool),
    /// An integer with the name of its .NET type (`System.Int32`).
    Integer(&'static str, i128),
    /// A floating-point number with the name of its type and its bits.
    Float(&'static str, u64),
    /// A decimal, normalized.
    Decimal(String),
    /// A big integer as decimal text.
    BigInt(String),
    /// A character (UTF-16 code unit).
    Char(u16),
    /// A string; folded with [`fold_case`] in a case-insensitive table.
    String(String),
    /// A date by ticks.
    DateTime(i64),
    /// A time span by ticks.
    TimeSpan(i64),
    /// An enum value: enum type name and number.
    Enum(String, i128),
    /// A key provided by an emulated .NET instance (`Guid`, `Version`).
    Instance(String),
    /// A reference object compared by identity: its address.
    Identity(usize),
}

impl HashKey {
    /// The key of `value` in a table that compares strings with or without
    /// regard to case.
    #[must_use]
    pub fn from_value(value: &Value, case_sensitive: bool) -> HashKey {
        match value {
            Value::Null | Value::AutomationNull => HashKey::Null,
            Value::Bool(v) | Value::Switch(v) => HashKey::Bool(*v),
            Value::SByte(v) => HashKey::Integer("System.SByte", i128::from(*v)),
            Value::Byte(v) => HashKey::Integer("System.Byte", i128::from(*v)),
            Value::Int16(v) => HashKey::Integer("System.Int16", i128::from(*v)),
            Value::UInt16(v) => HashKey::Integer("System.UInt16", i128::from(*v)),
            Value::Int32(v) => HashKey::Integer("System.Int32", i128::from(*v)),
            Value::UInt32(v) => HashKey::Integer("System.UInt32", i128::from(*v)),
            Value::Int64(v) => HashKey::Integer("System.Int64", i128::from(*v)),
            Value::UInt64(v) => HashKey::Integer("System.UInt64", i128::from(*v)),
            Value::Single(v) => HashKey::Float("System.Single", f64::from(*v).to_bits()),
            Value::Double(v) => HashKey::Float("System.Double", v.to_bits()),
            Value::Decimal(v) => HashKey::Decimal(v.normalize().to_string()),
            Value::BigInt(v) => HashKey::BigInt(v.to_string()),
            Value::Char(v) => HashKey::Char(*v),
            Value::String(v) if case_sensitive => HashKey::String(v.to_string()),
            Value::String(v) => HashKey::String(fold_case(v)),
            Value::DateTime(v) => HashKey::DateTime(v.ticks),
            Value::TimeSpan(v) => HashKey::TimeSpan(v.ticks),
            Value::Enum(v) => HashKey::Enum(v.enum_type.full_name().to_owned(), v.value),
            Value::Object(object) => match object.base_value() {
                Some(base) => HashKey::from_value(&base, case_sensitive),
                None => HashKey::Identity(Arc::as_ptr(object) as *const () as usize),
            },
            Value::Instance(instance) => {
                instance
                    .hash_key()
                    .map(HashKey::Instance)
                    .unwrap_or(HashKey::Identity(
                        Arc::as_ptr(instance) as *const () as usize
                    ))
            }
            Value::Array(array) => HashKey::Identity(Arc::as_ptr(&array.items) as usize),
            Value::Hashtable(table) => HashKey::Identity(Arc::as_ptr(&table.data) as usize),
            Value::ScriptBlock(block) => HashKey::Identity(Arc::as_ptr(block) as usize),
            Value::Type(ty) => HashKey::Instance(format!("type:{}", fold_case(ty.full_name()))),
            Value::Reference(reference) => HashKey::Identity(Arc::as_ptr(&reference.cell) as usize),
        }
    }
}

/// Contents of a hashtable.
#[derive(Clone, Debug, Default)]
pub struct HashtableData {
    /// Whether the table is `[ordered]`
    /// (`System.Collections.Specialized.OrderedDictionary`); a plain
    /// `@{}` is `System.Collections.Hashtable`.
    pub ordered: bool,
    /// Whether string keys are compared with regard to case.
    pub case_sensitive: bool,
    /// Entries in insertion order: key and the original key value with the
    /// stored value. .NET enumerates a plain `Hashtable` in hash order,
    /// which is not stable across processes; insertion order is used for
    /// both kinds.
    pub entries: IndexMap<HashKey, (Value, Value)>,
}

/// A hashtable: `@{}` or `[ordered]@{}`.
#[derive(Clone, Debug, Default)]
pub struct PsHashtable {
    /// Shared contents.
    pub data: Arc<RwLock<HashtableData>>,
}

impl PsHashtable {
    /// Creates an empty table that compares string keys without regard to
    /// case.
    #[must_use]
    pub fn new(ordered: bool) -> Self {
        PsHashtable {
            data: Arc::new(RwLock::new(HashtableData {
                ordered,
                case_sensitive: false,
                entries: IndexMap::new(),
            })),
        }
    }

    /// Sets the value of `key`, adding the entry when it is missing.
    pub fn insert(&self, key: Value, value: Value) {
        let mut data = self.data.write();
        let hash = HashKey::from_value(&key, data.case_sensitive);
        data.entries.insert(hash, (key, value));
    }

    /// The value of `key`.
    #[must_use]
    pub fn get(&self, key: &Value) -> Option<Value> {
        let data = self.data.read();
        let hash = HashKey::from_value(key, data.case_sensitive);
        data.entries.get(&hash).map(|(_, value)| value.clone())
    }

    /// The value of a string key.
    #[must_use]
    pub fn get_str(&self, key: &str) -> Option<Value> {
        self.get(&Value::from(key))
    }

    /// Removes `key` and returns its value.
    pub fn remove(&self, key: &Value) -> Option<Value> {
        let mut data = self.data.write();
        let hash = HashKey::from_value(key, data.case_sensitive);
        data.entries.shift_remove(&hash).map(|(_, value)| value)
    }

    /// Whether `key` is present.
    #[must_use]
    pub fn contains_key(&self, key: &Value) -> bool {
        let data = self.data.read();
        data.entries
            .contains_key(&HashKey::from_value(key, data.case_sensitive))
    }

    /// A copy of the entries in order.
    #[must_use]
    pub fn entries(&self) -> Vec<(Value, Value)> {
        self.data.read().entries.values().cloned().collect()
    }

    /// Number of entries.
    #[must_use]
    pub fn len(&self) -> usize {
        self.data.read().entries.len()
    }

    /// Whether the table has no entry.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.data.read().entries.is_empty()
    }

    /// Whether the table is `[ordered]`.
    #[must_use]
    pub fn is_ordered(&self) -> bool {
        self.data.read().ordered
    }
}

/// Identifier of a session state: the global state of a runspace or the
/// state of one module. A script block is bound to the session state in
/// which it was created, so a function exported by a module sees the
/// module's `$script:` variables.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SessionStateId(pub u64);

impl SessionStateId {
    /// The global session state of a runspace.
    pub const GLOBAL: SessionStateId = SessionStateId(0);

    /// A new identifier, unique in the process.
    #[must_use]
    pub fn next() -> SessionStateId {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        SessionStateId(NEXT.fetch_add(1, AtomicOrdering::Relaxed))
    }
}

/// A script block value: `System.Management.Automation.ScriptBlock`.
#[derive(Clone, Debug)]
pub struct ScriptBlockValue {
    /// Syntax tree of the block.
    pub ast: Arc<ScriptBlockAst>,
    /// Source text the tree was parsed from; the spans of the tree index
    /// into it, and `ToString()` returns the text inside the braces.
    pub source: Arc<str>,
    /// Script file the block was defined in.
    pub file: Option<PathBuf>,
    /// Session state the block is bound to; `None` until the block is bound
    /// at its first invocation.
    pub session_state: Option<SessionStateId>,
    /// Whether the block is the body of a `filter`.
    pub is_filter: bool,
    /// Variables that `GetNewClosure()` copied from the scope that created
    /// the block, by name as written; the block sees them in its own scope.
    pub captured: Option<Arc<Vec<(String, Value)>>>,
}

/// A shared script block.
pub type ScriptBlockRef = Arc<ScriptBlockValue>;

/// A value of an enum type: `[ConsoleColor]::Red`, a script `enum`.
#[derive(Clone, Debug)]
pub struct EnumValue {
    /// The enum type.
    pub enum_type: TypeRef,
    /// Underlying number.
    pub value: i128,
}

/// The argument at `index` of a call, `$null` for an argument that was not
/// given.
#[must_use]
pub fn arg(args: &[Value], index: usize) -> Value {
    args.get(index).cloned().unwrap_or(Value::Null)
}

/// A value of the PowerShell interpreter.
#[derive(Clone, Debug)]
pub enum Value {
    /// `$null`.
    Null,
    /// `[System.Management.Automation.Internal.AutomationNull]::Value`: the
    /// result of a command that wrote nothing. It is `$null` in expressions
    /// and an empty collection in the pipeline and in `foreach`.
    AutomationNull,
    /// `[bool]`.
    Bool(bool),
    /// `[sbyte]`.
    SByte(i8),
    /// `[byte]`.
    Byte(u8),
    /// `[short]`.
    Int16(i16),
    /// `[ushort]`.
    UInt16(u16),
    /// `[int]`.
    Int32(i32),
    /// `[uint]`.
    UInt32(u32),
    /// `[long]`.
    Int64(i64),
    /// `[ulong]`.
    UInt64(u64),
    /// `[float]`, `[single]`.
    Single(f32),
    /// `[double]`.
    Double(f64),
    /// `[decimal]`.
    Decimal(Decimal),
    /// `[bigint]`.
    BigInt(Arc<BigInt>),
    /// `[char]`: one UTF-16 code unit.
    Char(u16),
    /// `[string]`.
    String(Arc<str>),
    /// `[datetime]`.
    DateTime(PsDateTime),
    /// `[timespan]`.
    TimeSpan(PsTimeSpan),
    /// `[switch]`: `System.Management.Automation.SwitchParameter`.
    Switch(bool),
    /// An enum value.
    Enum(EnumValue),
    /// An array.
    Array(PsArray),
    /// A hashtable.
    Hashtable(PsHashtable),
    /// A `PSObject`: a `[pscustomobject]` or a wrapped value with extended
    /// members.
    Object(Arc<PsObject>),
    /// An instance of an emulated .NET type (`StringBuilder`, `FileInfo`,
    /// `Regex`, `Guid`, `ErrorRecord`, a script class instance).
    Instance(Arc<dyn NetInstance>),
    /// A script block.
    ScriptBlock(ScriptBlockRef),
    /// A type: the value of `[int]` or `$x.GetType()`.
    Type(TypeRef),
    /// `[ref]`.
    Reference(PsReference),
}

impl Value {
    /// Whether the value is `$null` or `AutomationNull`.
    #[must_use]
    pub fn is_null(&self) -> bool {
        matches!(self, Value::Null | Value::AutomationNull)
    }

    /// Whether the value is `AutomationNull`.
    #[must_use]
    pub fn is_automation_null(&self) -> bool {
        matches!(self, Value::AutomationNull)
    }

    /// The text of a [`Value::String`], without conversion.
    #[must_use]
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::String(text) => Some(text),
            _ => None,
        }
    }

    /// Whether the value is a number of any numeric type.
    #[must_use]
    pub fn is_numeric(&self) -> bool {
        matches!(
            self,
            Value::SByte(_)
                | Value::Byte(_)
                | Value::Int16(_)
                | Value::UInt16(_)
                | Value::Int32(_)
                | Value::UInt32(_)
                | Value::Int64(_)
                | Value::UInt64(_)
                | Value::Single(_)
                | Value::Double(_)
                | Value::Decimal(_)
                | Value::BigInt(_)
        )
    }

    /// Full name of the .NET type of the value, as `$x.GetType().FullName`
    /// returns it; `None` for `$null`.
    #[must_use]
    pub fn type_name(&self) -> Option<String> {
        let name = match self {
            Value::Null | Value::AutomationNull => return None,
            Value::Bool(_) => "System.Boolean",
            Value::SByte(_) => "System.SByte",
            Value::Byte(_) => "System.Byte",
            Value::Int16(_) => "System.Int16",
            Value::UInt16(_) => "System.UInt16",
            Value::Int32(_) => "System.Int32",
            Value::UInt32(_) => "System.UInt32",
            Value::Int64(_) => "System.Int64",
            Value::UInt64(_) => "System.UInt64",
            Value::Single(_) => "System.Single",
            Value::Double(_) => "System.Double",
            Value::Decimal(_) => "System.Decimal",
            Value::BigInt(_) => "System.Numerics.BigInteger",
            Value::Char(_) => "System.Char",
            Value::String(_) => "System.String",
            Value::DateTime(_) => "System.DateTime",
            Value::TimeSpan(_) => "System.TimeSpan",
            Value::Switch(_) => "System.Management.Automation.SwitchParameter",
            Value::Enum(value) => return Some(value.enum_type.full_name().to_owned()),
            Value::Array(array) => {
                return Some(match &array.element_type {
                    Some(element) => format!("{}[]", element.full_name()),
                    None => "System.Object[]".to_owned(),
                });
            }
            Value::Hashtable(table) => {
                if table.is_ordered() {
                    "System.Collections.Specialized.OrderedDictionary"
                } else {
                    "System.Collections.Hashtable"
                }
            }
            Value::Object(object) => return Some(object.type_name()),
            Value::Instance(instance) => return Some(instance.ps_type().full_name().to_owned()),
            Value::ScriptBlock(_) => "System.Management.Automation.ScriptBlock",
            Value::Type(_) => "System.RuntimeType",
            Value::Reference(_) => "System.Management.Automation.PSReference",
        };
        Some(name.to_owned())
    }

    /// Creates an `object[]` array.
    #[must_use]
    pub fn array(items: Vec<Value>) -> Value {
        Value::Array(PsArray::new(items))
    }

    /// Creates a value from text.
    #[must_use]
    pub fn string(text: impl Into<Arc<str>>) -> Value {
        Value::String(text.into())
    }
}

impl From<&str> for Value {
    /// Converts the text to a string value.
    fn from(text: &str) -> Self {
        Value::String(Arc::from(text))
    }
}

impl From<String> for Value {
    /// Converts the owned text to a string value.
    fn from(text: String) -> Self {
        Value::String(Arc::from(text))
    }
}

impl From<bool> for Value {
    /// Converts the boolean to a value.
    fn from(value: bool) -> Self {
        Value::Bool(value)
    }
}

impl From<i32> for Value {
    /// Converts the 32-bit integer to a value.
    fn from(value: i32) -> Self {
        Value::Int32(value)
    }
}

impl From<i64> for Value {
    /// Converts the 64-bit integer to a value.
    fn from(value: i64) -> Self {
        Value::Int64(value)
    }
}

impl From<f64> for Value {
    /// Converts the floating point number to a value.
    fn from(value: f64) -> Self {
        Value::Double(value)
    }
}

impl From<Vec<Value>> for Value {
    /// Converts the items to an array value.
    fn from(items: Vec<Value>) -> Self {
        Value::array(items)
    }
}

impl PartialEq for Value {
    /// Returns whether the two values are equal.
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Value::Null, Value::Null) | (Value::AutomationNull, Value::AutomationNull) => true,
            (Value::Bool(a), Value::Bool(b)) | (Value::Switch(a), Value::Switch(b)) => a == b,
            (Value::SByte(a), Value::SByte(b)) => a == b,
            (Value::Byte(a), Value::Byte(b)) => a == b,
            (Value::Int16(a), Value::Int16(b)) => a == b,
            (Value::UInt16(a), Value::UInt16(b)) => a == b,
            (Value::Int32(a), Value::Int32(b)) => a == b,
            (Value::UInt32(a), Value::UInt32(b)) => a == b,
            (Value::Int64(a), Value::Int64(b)) => a == b,
            (Value::UInt64(a), Value::UInt64(b)) => a == b,
            (Value::Single(a), Value::Single(b)) => a.to_bits() == b.to_bits(),
            (Value::Double(a), Value::Double(b)) => a.to_bits() == b.to_bits(),
            (Value::Decimal(a), Value::Decimal(b)) => a == b,
            (Value::BigInt(a), Value::BigInt(b)) => a == b,
            (Value::Char(a), Value::Char(b)) => a == b,
            (Value::String(a), Value::String(b)) => a == b,
            (Value::DateTime(a), Value::DateTime(b)) => a == b,
            (Value::TimeSpan(a), Value::TimeSpan(b)) => a == b,
            (Value::Enum(a), Value::Enum(b)) => {
                a.value == b.value && a.enum_type.full_name() == b.enum_type.full_name()
            }
            (Value::Array(a), Value::Array(b)) => a.same(b),
            (Value::Hashtable(a), Value::Hashtable(b)) => Arc::ptr_eq(&a.data, &b.data),
            (Value::Object(a), Value::Object(b)) => Arc::ptr_eq(a, b),
            (Value::Instance(a), Value::Instance(b)) => {
                std::ptr::addr_eq(Arc::as_ptr(a), Arc::as_ptr(b))
            }
            (Value::ScriptBlock(a), Value::ScriptBlock(b)) => Arc::ptr_eq(a, b),
            (Value::Type(a), Value::Type(b)) => a.full_name() == b.full_name(),
            (Value::Reference(a), Value::Reference(b)) => Arc::ptr_eq(&a.cell, &b.cell),
            _ => false,
        }
    }
}

impl fmt::Display for Value {
    /// Short diagnostic text of the value; PowerShell string conversion is
    /// done by the runtime.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Null | Value::AutomationNull => Ok(()),
            Value::String(text) => f.write_str(text),
            Value::Bool(value) | Value::Switch(value) => {
                f.write_str(if *value { "True" } else { "False" })
            }
            Value::Int32(value) => write!(f, "{value}"),
            Value::Int64(value) => write!(f, "{value}"),
            other => match other.type_name() {
                Some(name) => f.write_str(&name),
                None => Ok(()),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{HashKey, PsDateTime, PsHashtable, Value, fold_case};

    /// Covers the case: folding ignores case.
    #[test]
    fn folding_ignores_case() {
        assert_eq!(fold_case("Path"), fold_case("PATH"));
        assert_ne!(fold_case("Path"), fold_case("Paths"));
    }

    /// Covers the case: hashtable keys ignore case and keep types apart.
    #[test]
    fn hashtable_keys_ignore_case_and_keep_types_apart() {
        let table = PsHashtable::new(false);
        table.insert(Value::from("Name"), Value::from(1));
        table.insert(Value::Int32(1), Value::from("int"));
        table.insert(Value::Int64(1), Value::from("long"));
        assert_eq!(table.get_str("NAME"), Some(Value::Int32(1)));
        assert_eq!(table.get(&Value::Int32(1)), Some(Value::from("int")));
        assert_eq!(table.get(&Value::Int64(1)), Some(Value::from("long")));
        assert_eq!(table.len(), 3);
        assert_ne!(
            HashKey::from_value(&Value::Int32(1), false),
            HashKey::from_value(&Value::Int64(1), false)
        );
    }

    /// Covers the case: unix time round trips.
    #[test]
    fn unix_time_round_trips() {
        let date = PsDateTime::from_unix(1_700_000_000, 500);
        assert_eq!(date.to_unix(), (1_700_000_000, 500));
        let before = PsDateTime::from_unix(-1, 0);
        assert_eq!(before.to_unix(), (-1, 0));
    }

    /// Covers the case: shared arrays are the same value.
    #[test]
    fn shared_arrays_are_the_same_value() {
        let array = Value::array(vec![Value::from(1)]);
        let copy = array.clone();
        assert_eq!(array, copy);
        assert_ne!(array, Value::array(vec![Value::from(1)]));
        assert_eq!(array.type_name().as_deref(), Some("System.Object[]"));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
