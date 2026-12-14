// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-contracts::record
// Responsibility:   Typed records that flow through pipelines.
// Dependencies:     indexmap, schemars, serde
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Typed records that flow through pipelines.
//!
//! Every record kind of [`RecordKind`] except [`RecordKind::Map`] has a
//! structure here with its fields in a fixed order. A field of type
//! `Option<T>` is filled only when it makes sense or was computed; every
//! other field is always present.
//!
//! A typed record converts to the dynamic [`Record`] with
//! `Record::from(entry)` and back with `Entry::try_from(record)`; the
//! conversion keeps the field order and the language types of the fields
//! (a size stays a size, a path stays a path). [`TypedRecord`] holds a typed
//! record of any kind.
//!
//! # JSON form
//!
//! The JSON form of a typed record is a plain object: sizes in bytes,
//! durations in milliseconds, instants as RFC 3339 text in UTC, paths as
//! text, enumeration values as text, fields of type `any` in the tagged form
//! of [`Value`]. Absent fields are left out. A [`TypedRecord`] is written as
//! `{"kind": "entry", "record": {…}}`.
//!
//! ```
//! use nurt_contracts::record::{Entry, EntryType};
//! use nurt_contracts::value::{Instant, Path, Record, RecordKind, Size, Value};
//!
//! let entry = Entry {
//!     path: Path::from("/home/user/notes.txt"),
//!     name: "notes.txt".to_owned(),
//!     kind: Some(EntryType::File),
//!     size: Some(Size::from_bytes(1200)),
//!     modified: Some("2026-11-21T09:12:00Z".parse::<Instant>().unwrap()),
//!     ..Entry::default()
//! };
//! let json = serde_json::to_value(&entry).unwrap();
//! assert_eq!(json["type"], "file");
//! assert_eq!(json["size"], 1200);
//!
//! let record = Record::from(entry.clone());
//! assert_eq!(record.kind, RecordKind::Entry);
//! assert_eq!(record.get("size"), Some(&Value::Size(Size::from_bytes(1200))));
//! assert_eq!(Entry::try_from(record).unwrap(), entry);
//! ```

use std::fmt;
use std::str::FromStr;

use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::error::{Error, ErrorCode};
use crate::report::{Irreversible, IrreversibleEntry};
use crate::value::{
    Bytes, Duration, Fields, Instant, Path, Range, Record, RecordKind, Size, Value, ValueError,
};

/// Error of a conversion between a dynamic [`Record`] and a typed record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "problem", rename_all = "snake_case")]
#[non_exhaustive]
pub enum RecordError {
    /// The record has another kind than the typed record.
    KindMismatch {
        /// Kind of the typed record.
        expected: RecordKind,
        /// Kind of the dynamic record.
        found: RecordKind,
    },
    /// The kind has no typed structure (`map`).
    Untyped {
        /// Kind of the dynamic record.
        kind: RecordKind,
    },
    /// A required field is missing.
    MissingField {
        /// Field path, for example `files.0.path`.
        field: String,
    },
    /// The record has a field that the kind does not define.
    UnknownField {
        /// Field path.
        field: String,
    },
    /// A field has a value of another type.
    FieldType {
        /// Field path.
        field: String,
        /// Expected type.
        expected: String,
        /// Type found.
        found: String,
    },
}

impl RecordError {
    /// Prefixes the field path with the name of the enclosing field.
    fn within(self, name: &str) -> Self {
        let join = |field: String| {
            if field.is_empty() {
                name.to_owned()
            } else {
                format!("{name}.{field}")
            }
        };
        match self {
            Self::MissingField { field } => Self::MissingField { field: join(field) },
            Self::UnknownField { field } => Self::UnknownField { field: join(field) },
            Self::FieldType {
                field,
                expected,
                found,
            } => Self::FieldType {
                field: join(field),
                expected,
                found,
            },
            other @ (Self::KindMismatch { .. } | Self::Untyped { .. }) => other,
        }
    }
}

impl fmt::Display for RecordError {
    /// Writes the value as text.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::KindMismatch { expected, found } => {
                write!(f, "expected a `{expected}` record, found `{found}`")
            }
            Self::Untyped { kind } => write!(f, "records of kind `{kind}` have no typed form"),
            Self::MissingField { field } => write!(f, "missing field `{field}`"),
            Self::UnknownField { field } => write!(f, "unknown field `{field}`"),
            Self::FieldType {
                field,
                expected,
                found,
            } => write!(f, "field `{field}`: expected {expected}, found {found}"),
        }
    }
}

impl std::error::Error for RecordError {}

impl From<RecordError> for Error {
    /// Converts the value into this type.
    fn from(error: RecordError) -> Self {
        let code = match error {
            RecordError::UnknownField { .. } => ErrorCode::UnknownField,
            _ => ErrorCode::Type,
        };
        let detail = serde_json::to_value(&error).unwrap_or_default();
        Self::new(code, error.to_string()).with_detail("record", detail)
    }
}

/// Names and language types of the fields of a typed record, in the order of
/// its structure.
pub type FieldTypes = &'static [(&'static str, &'static str)];

/// Conversion of a field of a typed record to and from a [`Value`].
///
/// Implemented for the field types of typed records: text, numbers,
/// truth values, units, paths, enumerations, nested objects and records,
/// and `Option`, `Vec` and `IndexMap` of those.
pub trait FieldValue: Sized {
    /// Name of the language type of the values of the field, as listed in
    /// the type names of values (`size`, `text`, `list`, …); `any` when the
    /// field holds a value of any type.
    const TYPE: &'static str = "any";

    /// The field as a value; `None` when the field is absent.
    fn to_field(self) -> Option<Value>;

    /// Reads the field from a value of a record, which is `None` when the
    /// field is absent.
    ///
    /// # Errors
    ///
    /// Returns [`RecordError::MissingField`] when a required field is absent
    /// and [`RecordError::FieldType`] when the value has another type; the
    /// field path is empty and is filled in by the enclosing record.
    fn from_field(value: Option<Value>) -> Result<Self, RecordError>;

    /// Whether the field is absent; absent fields are left out of JSON.
    fn is_absent(&self) -> bool {
        false
    }
}

/// Creates the error of a missing field.
fn missing() -> RecordError {
    RecordError::MissingField {
        field: String::new(),
    }
}

/// Creates the error of a field of a wrong type.
fn mismatch(expected: &str, found: &Value) -> RecordError {
    RecordError::FieldType {
        field: String::new(),
        expected: expected.to_owned(),
        found: found.type_name().to_owned(),
    }
}

/// Returns the value, or an error when the field is missing.
fn present(value: Option<Value>) -> Result<Value, RecordError> {
    value.ok_or_else(missing)
}

/// Puts the value into the fields.
fn put<T: FieldValue>(fields: &mut Fields, name: &str, value: T) {
    if let Some(value) = value.to_field() {
        fields.insert(name.to_owned(), value);
    }
}

/// Takes the value of the field.
fn take<T: FieldValue>(fields: &mut Fields, name: &str) -> Result<T, RecordError> {
    T::from_field(fields.shift_remove(name)).map_err(|error| error.within(name))
}

/// Rejects the fields that remain.
fn reject_unknown(fields: &Fields) -> Result<(), RecordError> {
    match fields.keys().next() {
        Some(name) => Err(RecordError::UnknownField {
            field: name.clone(),
        }),
        None => Ok(()),
    }
}

impl FieldValue for Value {
    /// Converts the value into the value of a record field.
    fn to_field(self) -> Option<Value> {
        Some(self)
    }

    /// Reads the value from the value of a record field.
    fn from_field(value: Option<Value>) -> Result<Self, RecordError> {
        present(value)
    }
}

impl FieldValue for String {
    const TYPE: &'static str = "text";

    /// Converts the value into the value of a record field.
    fn to_field(self) -> Option<Value> {
        Some(Value::Text(self))
    }

    /// Reads the value from the value of a record field.
    fn from_field(value: Option<Value>) -> Result<Self, RecordError> {
        match present(value)? {
            Value::Text(text) | Value::Enum(text) | Value::Key(text) => Ok(text),
            Value::Path(text) | Value::Glob(text) => Ok(text),
            other => Err(mismatch("text", &other)),
        }
    }
}

impl FieldValue for bool {
    const TYPE: &'static str = "bool";

    /// Converts the value into the value of a record field.
    fn to_field(self) -> Option<Value> {
        Some(Value::Bool(self))
    }

    /// Reads the value from the value of a record field.
    fn from_field(value: Option<Value>) -> Result<Self, RecordError> {
        match present(value)? {
            Value::Bool(value) => Ok(value),
            other => Err(mismatch("bool", &other)),
        }
    }
}

impl FieldValue for i64 {
    const TYPE: &'static str = "int";

    /// Converts the value into the value of a record field.
    fn to_field(self) -> Option<Value> {
        Some(Value::Int(self))
    }

    /// Reads the value from the value of a record field.
    fn from_field(value: Option<Value>) -> Result<Self, RecordError> {
        match present(value)? {
            Value::Int(value) => Ok(value),
            other => Err(mismatch("int", &other)),
        }
    }
}

impl FieldValue for u64 {
    const TYPE: &'static str = "int";

    /// Converts the value into the value of a record field.
    fn to_field(self) -> Option<Value> {
        Some(Value::from(self))
    }

    /// Reads the value from the value of a record field.
    fn from_field(value: Option<Value>) -> Result<Self, RecordError> {
        match present(value)? {
            Value::Int(value) => {
                u64::try_from(value).map_err(|_| mismatch("count", &Value::Int(value)))
            }
            Value::BigInt(text) => text
                .parse()
                .map_err(|_| mismatch("count", &Value::BigInt(text.clone()))),
            other => Err(mismatch("count", &other)),
        }
    }
}

impl FieldValue for f64 {
    const TYPE: &'static str = "number";

    /// Converts the value into the value of a record field.
    fn to_field(self) -> Option<Value> {
        Some(Value::Number(self))
    }

    /// Reads the value from the value of a record field.
    fn from_field(value: Option<Value>) -> Result<Self, RecordError> {
        match present(value)? {
            Value::Number(value) => Ok(value),
            Value::Int(value) => Ok(value as f64),
            other => Err(mismatch("number", &other)),
        }
    }
}

impl FieldValue for Size {
    const TYPE: &'static str = "size";

    /// Converts the value into the value of a record field.
    fn to_field(self) -> Option<Value> {
        Some(Value::Size(self))
    }

    /// Reads the value from the value of a record field.
    fn from_field(value: Option<Value>) -> Result<Self, RecordError> {
        match present(value)? {
            Value::Size(size) => Ok(size),
            Value::Int(bytes) => u64::try_from(bytes)
                .map(Size::from_bytes)
                .map_err(|_| mismatch("size", &Value::Int(bytes))),
            other => Err(mismatch("size", &other)),
        }
    }
}

impl FieldValue for Duration {
    const TYPE: &'static str = "duration";

    /// Converts the value into the value of a record field.
    fn to_field(self) -> Option<Value> {
        Some(Value::Duration(self))
    }

    /// Reads the value from the value of a record field.
    fn from_field(value: Option<Value>) -> Result<Self, RecordError> {
        match present(value)? {
            Value::Duration(duration) => Ok(duration),
            Value::Int(millis) => Ok(Duration::from_millis(millis)),
            other => Err(mismatch("duration", &other)),
        }
    }
}

impl FieldValue for Instant {
    const TYPE: &'static str = "instant";

    /// Converts the value into the value of a record field.
    fn to_field(self) -> Option<Value> {
        Some(Value::Instant(self))
    }

    /// Reads the value from the value of a record field.
    fn from_field(value: Option<Value>) -> Result<Self, RecordError> {
        match present(value)? {
            Value::Instant(instant) => Ok(instant),
            Value::Text(text) => text
                .parse()
                .map_err(|_| mismatch("instant", &Value::Text(text))),
            other => Err(mismatch("instant", &other)),
        }
    }
}

impl FieldValue for Path {
    const TYPE: &'static str = "path";

    /// Converts the value into the value of a record field.
    fn to_field(self) -> Option<Value> {
        Some(Value::Path(self.into_string()))
    }

    /// Reads the value from the value of a record field.
    fn from_field(value: Option<Value>) -> Result<Self, RecordError> {
        match present(value)? {
            Value::Path(text) | Value::Text(text) => Ok(Path::from(text)),
            other => Err(mismatch("path", &other)),
        }
    }
}

impl FieldValue for Bytes {
    const TYPE: &'static str = "bytes";

    /// Converts the value into the value of a record field.
    fn to_field(self) -> Option<Value> {
        Some(Value::Bytes(self))
    }

    /// Reads the value from the value of a record field.
    fn from_field(value: Option<Value>) -> Result<Self, RecordError> {
        match present(value)? {
            Value::Bytes(bytes) => Ok(bytes),
            other => Err(mismatch("bytes", &other)),
        }
    }
}

impl FieldValue for Range {
    const TYPE: &'static str = "range";

    /// Converts the value into the value of a record field.
    fn to_field(self) -> Option<Value> {
        Some(Value::Range(self))
    }

    /// Reads the value from the value of a record field.
    fn from_field(value: Option<Value>) -> Result<Self, RecordError> {
        match present(value)? {
            Value::Range(range) => Ok(range),
            Value::Int(line) => Ok(Range::single(line)),
            other => Err(mismatch("range", &other)),
        }
    }
}

/// Implements [`FieldValue`] for a type of the effect report through its
/// plain JSON form, so that records and reports share one definition.
macro_rules! report_field {
    ($ty:ty, $name:literal) => {
        impl FieldValue for $ty {
            /// Converts the value into the value of a record field.
            fn to_field(self) -> Option<Value> {
                serde_json::to_value(&self).ok().map(Value::from_plain_json)
            }

            /// Reads the value from the value of a record field.
            fn from_field(value: Option<Value>) -> Result<Self, RecordError> {
                let value = present(value)?;
                serde_json::from_value(value.to_plain_json()).map_err(|_| mismatch($name, &value))
            }
        }
    };
}

report_field!(Irreversible, "irreversible reason");
report_field!(IrreversibleEntry, "irreversible entry");

impl<T: FieldValue> FieldValue for Option<T> {
    const TYPE: &'static str = T::TYPE;

    /// Converts the value into the value of a record field.
    fn to_field(self) -> Option<Value> {
        self.and_then(T::to_field)
    }

    /// Reads the value from the value of a record field.
    fn from_field(value: Option<Value>) -> Result<Self, RecordError> {
        match value {
            None | Some(Value::Null) => Ok(None),
            Some(value) => T::from_field(Some(value)).map(Some),
        }
    }

    /// Reports whether the value is absent.
    fn is_absent(&self) -> bool {
        self.is_none()
    }
}

impl<T: FieldValue> FieldValue for Vec<T> {
    const TYPE: &'static str = "list";

    /// Converts the value into the value of a record field.
    fn to_field(self) -> Option<Value> {
        let items = self
            .into_iter()
            .map(|item| item.to_field().unwrap_or_default())
            .collect();
        Some(Value::List(items))
    }

    /// Reads the value from the value of a record field.
    fn from_field(value: Option<Value>) -> Result<Self, RecordError> {
        match present(value)? {
            Value::List(items) => items
                .into_iter()
                .enumerate()
                .map(|(index, item)| {
                    T::from_field(Some(item)).map_err(|error| error.within(&index.to_string()))
                })
                .collect(),
            other => Err(mismatch("list", &other)),
        }
    }
}

impl<T: FieldValue> FieldValue for IndexMap<String, T> {
    const TYPE: &'static str = "map";

    /// Converts the value into the value of a record field.
    fn to_field(self) -> Option<Value> {
        let entries = self
            .into_iter()
            .map(|(key, item)| (key, item.to_field().unwrap_or_default()))
            .collect();
        Some(Value::Map(entries))
    }

    /// Reads the value from the value of a record field.
    fn from_field(value: Option<Value>) -> Result<Self, RecordError> {
        let entries = match present(value)? {
            Value::Map(entries) => entries,
            Value::Record(record) => record.fields,
            other => return Err(mismatch("map", &other)),
        };
        entries
            .into_iter()
            .map(|(key, item)| {
                let item = T::from_field(Some(item)).map_err(|error| error.within(&key))?;
                Ok((key, item))
            })
            .collect()
    }
}

/// Defines an enumeration of field values with stable names.
macro_rules! text_enum {
    (
        $(#[$meta:meta])*
        $name:ident {
            $( $(#[$vmeta:meta])* $variant:ident = $text:literal ),+ $(,)?
        }
    ) => {
        $(#[$meta])*
        #[derive(
            Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, JsonSchema,
        )]
        #[non_exhaustive]
        pub enum $name {
            $( $(#[$vmeta])* #[serde(rename = $text)] $variant, )+
        }

        impl $name {
            /// Every value in a stable order.
            pub const ALL: &'static [$name] = &[$($name::$variant),+];

            /// Stable name of the value in programs and in JSON.
            #[must_use]
            pub const fn as_str(self) -> &'static str {
                match self {
                    $($name::$variant => $text,)+
                }
            }
        }

        impl fmt::Display for $name {
            /// Writes the value as text.
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(self.as_str())
            }
        }

        impl FromStr for $name {
            type Err = ValueError;

            /// Parses the value from text.
            fn from_str(text: &str) -> Result<Self, Self::Err> {
                match text {
                    $($text => Ok($name::$variant),)+
                    _ => Err(ValueError::new(stringify!($name), text, "unknown value")),
                }
            }
        }

        impl FieldValue for $name {
            const TYPE: &'static str = "enum";

            /// Converts the value into the value of a record field.
            fn to_field(self) -> Option<Value> {
                Some(Value::Enum(self.as_str().to_owned()))
            }

            /// Reads the value from the value of a record field.
            fn from_field(value: Option<Value>) -> Result<Self, RecordError> {
                match present(value)? {
                    Value::Enum(text) | Value::Text(text) => {
                        text.parse().map_err(|_| mismatch(stringify!($name), &Value::Enum(text)))
                    }
                    other => Err(mismatch(stringify!($name), &other)),
                }
            }
        }
    };
}

/// Name of a field in JSON and in the dynamic record.
macro_rules! field_name {
    ($field:ident) => {
        stringify!($field)
    };
    ($field:ident $json:literal) => {
        $json
    };
}

/// Defines a structure of named fields with conversion to and from fields.
macro_rules! define_struct {
    (
        $(#[$meta:meta])*
        $name:ident {
            $( $(#[$fmeta:meta])* $field:ident $(as $json:literal)? : $ty:ty ),+ $(,)?
        }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
        pub struct $name {
            $(
                $(#[$fmeta])*
                $(#[serde(rename = $json)])?
                #[serde(skip_serializing_if = "FieldValue::is_absent")]
                pub $field: $ty,
            )+
        }

        impl $name {
            /// Names of the fields in JSON and in the dynamic record, each
            /// with the name of its language type (`any` for a field of any
            /// type).
            pub const FIELD_TYPES: FieldTypes = &[
                $( (field_name!($field $($json)?), <$ty as FieldValue>::TYPE), )+
            ];

            /// Converts the record into fields.
            fn into_fields(self) -> Fields {
                let mut fields = Fields::new();
                $( put(&mut fields, field_name!($field $($json)?), self.$field); )+
                fields
            }

            /// Builds the record from fields.
            fn from_fields(mut fields: Fields) -> Result<Self, RecordError> {
                let value = Self {
                    $( $field: take(&mut fields, field_name!($field $($json)?))?, )+
                };
                reject_unknown(&fields)?;
                Ok(value)
            }
        }
    };
}

/// Defines a nested object of a record; its value is a map.
macro_rules! object_struct {
    ($(#[$meta:meta])* $name:ident $body:tt) => {
        define_struct! { $(#[$meta])* $name $body }

        impl FieldValue for $name {
            const TYPE: &'static str = "map";

            /// Converts the value into the value of a record field.
            fn to_field(self) -> Option<Value> {
                Some(Value::Map(self.into_fields()))
            }

            /// Reads the value from the value of a record field.
            fn from_field(value: Option<Value>) -> Result<Self, RecordError> {
                match present(value)? {
                    Value::Map(fields) => Self::from_fields(fields),
                    other => Err(mismatch("map", &other)),
                }
            }
        }
    };
}

/// Defines the typed structure of a record kind.
macro_rules! record_struct {
    ($(#[$meta:meta])* $name:ident ($kind:ident) $body:tt) => {
        define_struct! { $(#[$meta])* $name $body }

        impl $name {
            /// Kind of this record.
            pub const KIND: RecordKind = RecordKind::$kind;
        }

        impl From<$name> for Record {
            /// Converts the value into this type.
            fn from(record: $name) -> Self {
                Record {
                    kind: RecordKind::$kind,
                    fields: record.into_fields(),
                }
            }
        }

        impl TryFrom<Record> for $name {
            type Error = RecordError;

            /// Converts the value into this type, reporting an error when it is invalid.
            fn try_from(record: Record) -> Result<Self, Self::Error> {
                if record.kind != RecordKind::$kind {
                    return Err(RecordError::KindMismatch {
                        expected: RecordKind::$kind,
                        found: record.kind,
                    });
                }
                Self::from_fields(record.fields)
            }
        }

        impl FieldValue for $name {
            /// Converts the value into the value of a record field.
            fn to_field(self) -> Option<Value> {
                Some(Value::Record(Record::from(self)))
            }

            /// Reads the value from the value of a record field.
            fn from_field(value: Option<Value>) -> Result<Self, RecordError> {
                match present(value)? {
                    Value::Record(record) => Self::try_from(record),
                    other => Err(mismatch(RecordKind::$kind.as_str(), &other)),
                }
            }
        }
    };
}

text_enum! {
    /// Type of a file system entry or of an archive member.
    EntryType {
        /// Regular file.
        #[default]
        File = "file",
        /// Directory; keys of the Windows registry are shown as directories.
        Directory = "directory",
        /// Symbolic link, junction or other link.
        Link = "link",
        /// Named pipe (FIFO).
        Fifo = "fifo",
        /// Character or block device node; `major` and `minor` hold its numbers.
        Device = "device",
        /// Socket or another special object.
        Other = "other",
    }
}

text_enum! {
    /// Kind of a link.
    LinkType {
        /// Symbolic link.
        #[default]
        Symbolic = "symbolic",
        /// Windows junction of a directory.
        Junction = "junction",
        /// Hard link.
        Hard = "hard",
    }
}

text_enum! {
    /// Line endings of a text.
    LineEnding {
        /// Line feed, `\n`.
        #[default]
        Lf = "lf",
        /// Carriage return and line feed, `\r\n`.
        Crlf = "crlf",
        /// Carriage return, `\r`.
        Cr = "cr",
        /// Several kinds of line endings.
        Mixed = "mixed",
        /// No line ending in the text.
        None = "none",
    }
}

text_enum! {
    /// Engine that evaluated a regular expression.
    RegexEngine {
        /// Linear-time engine.
        #[default]
        Linear = "linear",
        /// Backtracking engine with a step limit, used for look-around and
        /// back-references.
        Backtracking = "backtracking",
    }
}

text_enum! {
    /// Type of a value in a structured document.
    ValueType {
        /// Text.
        #[default]
        Text = "text",
        /// Integer.
        Int = "int",
        /// Number with a fraction or an exponent.
        Number = "number",
        /// Truth value.
        Bool = "bool",
        /// Null.
        Null = "null",
        /// Sequence.
        List = "list",
        /// Mapping.
        Map = "map",
        /// Date or time.
        Date = "date",
        /// Binary data.
        Bytes = "bytes",
    }
}

text_enum! {
    /// Kind of a symbol of source code.
    SymbolKind {
        /// Function.
        #[default]
        Function = "function",
        /// Method.
        Method = "method",
        /// Class.
        Class = "class",
        /// Structure.
        Struct = "struct",
        /// Interface or trait.
        Interface = "interface",
        /// Enumeration.
        Enum = "enum",
        /// Variable.
        Variable = "variable",
        /// Constant.
        Constant = "constant",
        /// Field or property.
        Field = "field",
        /// Module, package or namespace.
        Module = "module",
        /// Type alias or type definition.
        Type = "type",
        /// Macro.
        Macro = "macro",
        /// Any other symbol.
        Other = "other",
    }
}

text_enum! {
    /// Source of code intelligence.
    SymbolSource {
        /// Language server.
        #[default]
        Lsp = "lsp",
        /// Built-in syntax analysis.
        Syntax = "syntax",
    }
}

text_enum! {
    /// Role of a reference to a symbol.
    ReferenceRole {
        /// The definition.
        #[default]
        Definition = "definition",
        /// A use.
        Reference = "reference",
        /// An import.
        Import = "import",
        /// A use in a test.
        Test = "test",
        /// The role is not known.
        Unknown = "unknown",
    }
}

text_enum! {
    /// Severity of a diagnostic.
    DiagnosticSeverity {
        /// Error.
        #[default]
        Error = "error",
        /// Warning.
        Warning = "warning",
        /// Information.
        Info = "info",
        /// Hint.
        Hint = "hint",
    }
}

text_enum! {
    /// Type of a notebook cell.
    CellType {
        /// Code.
        #[default]
        Code = "code",
        /// Markdown text.
        Markdown = "markdown",
        /// Raw content.
        Raw = "raw",
    }
}

text_enum! {
    /// Status of a file in a difference.
    HunkStatus {
        /// Content changed.
        #[default]
        Modified = "modified",
        /// File added.
        Added = "added",
        /// File deleted.
        Deleted = "deleted",
        /// File renamed.
        Renamed = "renamed",
        /// Binary file changed.
        Binary = "binary",
        /// File copied from another file.
        Copied = "copied",
    }
}

text_enum! {
    /// Subject of a finding of a review.
    FindingTarget {
        /// Content of a file.
        #[default]
        File = "file",
        /// Message of a commit.
        Message = "message",
    }
}

text_enum! {
    /// Unit in which a difference compares content.
    DiffUnit {
        /// Lines.
        #[default]
        Lines = "lines",
        /// Words within lines.
        Words = "words",
    }
}

text_enum! {
    /// Action of a change of one file.
    ChangeAction {
        /// Created.
        #[default]
        Create = "create",
        /// Content modified.
        Modify = "modify",
        /// Deleted.
        Delete = "delete",
        /// Renamed or moved.
        Rename = "rename",
        /// Attributes changed.
        Attributes = "attributes",
        /// Link created.
        Link = "link",
        /// Truncated or extended.
        Truncate = "truncate",
        /// State of a target outside the file system changed, for example a
        /// service; `before` and `after` hold the states.
        State = "state",
    }
}

text_enum! {
    /// Outcome of a repository operation.
    GitEffectState {
        /// Completed.
        #[default]
        Completed = "completed",
        /// Stopped with conflicts to resolve.
        Conflicts = "conflicts",
        /// Stopped before completion, for example by a hook.
        Stopped = "stopped",
        /// The branch was moved forward without a merge.
        FastForward = "fast_forward",
        /// The repository was already up to date.
        UpToDate = "up_to_date",
        /// There was nothing to do.
        NothingToDo = "nothing_to_do",
        /// The operation in progress was abandoned and the repository
        /// returned to the state before it.
        Aborted = "aborted",
    }
}

text_enum! {
    /// Operation left in progress in a repository.
    GitInProgress {
        /// No operation is in progress.
        #[default]
        None = "none",
        /// A merge is in progress.
        Merge = "merge",
        /// A rebase is in progress.
        Rebase = "rebase",
        /// A cherry-pick is in progress.
        CherryPick = "cherry_pick",
        /// A revert is in progress.
        Revert = "revert",
        /// A bisection is in progress.
        Bisect = "bisect",
    }
}

text_enum! {
    /// How a program was started.
    Launcher {
        /// Directly.
        #[default]
        Direct = "direct",
        /// Through the Windows command interpreter, for batch files.
        Cmd = "cmd",
    }
}

text_enum! {
    /// Signal that ended a process, with names common to all systems.
    Signal {
        /// Termination request.
        #[default]
        Terminate = "terminate",
        /// Forced termination.
        Kill = "kill",
        /// Interrupt.
        Interrupt = "interrupt",
        /// Hang-up.
        Hangup = "hangup",
        /// Quit.
        Quit = "quit",
        /// Abort.
        Abort = "abort",
        /// Segmentation fault.
        Segv = "segv",
        /// Bus error.
        Bus = "bus",
        /// Arithmetic error.
        Fpe = "fpe",
        /// Illegal instruction.
        Ill = "ill",
        /// Broken pipe.
        Pipe = "pipe",
        /// Any other signal.
        Other = "other",
    }
}

text_enum! {
    /// Who ended a process.
    KilledBy {
        /// The time limit.
        #[default]
        Timeout = "timeout",
        /// The idle limit.
        Idle = "idle",
        /// A resource limit.
        Limit = "limit",
        /// The command `stop`.
        Stop = "stop",
        /// Cancellation of the call.
        Cancel = "cancel",
    }
}

text_enum! {
    /// Resource limit that ended a process.
    LimitHit {
        /// Processor time.
        #[default]
        Cpu = "cpu",
        /// Memory.
        Memory = "memory",
    }
}

text_enum! {
    /// How file changes of a run are detected.
    Tracking {
        /// Not detected.
        #[default]
        None = "none",
        /// By comparing scans before and after.
        Scan = "scan",
        /// By file system events.
        Events = "events",
    }
}

text_enum! {
    /// What the list of changes of a run holds. The tracker watches
    /// directories, not the process: the list is what was observed in the
    /// watched directories while the program ran.
    ChangesScope {
        /// Changes observed in the watched directories while the program ran.
        #[default]
        Directory = "directory",
        /// As `directory`, in a directory shared with other processes, such
        /// as the temporary directory of the system, or one in which other
        /// sessions made changes meanwhile; the list may hold changes of
        /// other processes.
        Shared = "shared",
    }
}

text_enum! {
    /// Previous content kept before a run.
    Preimage {
        /// Nothing kept.
        #[default]
        None = "none",
        /// Clones of the files.
        Clone = "clone",
        /// Copies of the files.
        Copy = "copy",
        /// Part of the files, within the budget.
        Partial = "partial",
    }
}

text_enum! {
    /// State of a background job.
    JobState {
        /// Running.
        #[default]
        Running = "running",
        /// Suspended.
        Suspended = "suspended",
        /// Exited with code 0.
        Exited = "exited",
        /// Exited with another code.
        Failed = "failed",
        /// Stopped by `stop`.
        Stopped = "stopped",
        /// Ended by the time limit.
        TimedOut = "timed_out",
        /// Ended by the idle limit.
        Stalled = "stalled",
        /// Ended by a resource limit.
        Limit = "limit",
        /// The supervisor disappeared; the state of the process is not known.
        Lost = "lost",
    }
}

text_enum! {
    /// State of a process.
    ProcessState {
        /// Running.
        #[default]
        Running = "running",
        /// Sleeping.
        Sleeping = "sleeping",
        /// Stopped.
        Stopped = "stopped",
        /// Ended but not yet collected.
        Zombie = "zombie",
        /// Idle.
        Idle = "idle",
        /// Any other state.
        Other = "other",
    }
}

text_enum! {
    /// Transport protocol of a port.
    Protocol {
        /// TCP.
        #[default]
        Tcp = "tcp",
        /// UDP.
        Udp = "udp",
    }
}

text_enum! {
    /// State of a TCP connection; `none` for UDP.
    PortState {
        /// Listening.
        #[default]
        Listen = "listen",
        /// Established.
        Established = "established",
        /// Waiting after close.
        TimeWait = "time_wait",
        /// Waiting for the local close.
        CloseWait = "close_wait",
        /// Connection request sent.
        SynSent = "syn_sent",
        /// Connection request received.
        SynReceived = "syn_received",
        /// Closing after the local close.
        FinWait = "fin_wait",
        /// Both sides closing.
        Closing = "closing",
        /// Waiting for the last acknowledgement.
        LastAck = "last_ack",
        /// Closed.
        Closed = "closed",
        /// No connection state.
        None = "none",
    }
}

text_enum! {
    /// Address family.
    AddressFamily {
        /// IPv4.
        #[default]
        Ipv4 = "ipv4",
        /// IPv6.
        Ipv6 = "ipv6",
    }
}

text_enum! {
    /// Type of a disk.
    DiskType {
        /// Fixed disk.
        #[default]
        Fixed = "fixed",
        /// Removable disk.
        Removable = "removable",
        /// Network file system.
        Network = "network",
        /// File system in memory.
        Ram = "ram",
        /// Any other type.
        Other = "other",
    }
}

text_enum! {
    /// Operating system.
    OsKind {
        /// Linux.
        #[default]
        Linux = "linux",
        /// Apple macOS.
        Macos = "macos",
        /// Windows.
        Windows = "windows",
    }
}

text_enum! {
    /// State of the background service of the instance.
    ServiceAvailability {
        /// Running.
        #[default]
        Running = "running",
        /// Installed and stopped.
        Stopped = "stopped",
        /// Not installed.
        NotInstalled = "not_installed",
    }
}

text_enum! {
    /// Scope of an environment variable.
    EnvironmentScope {
        /// The process environment.
        #[default]
        Process = "process",
        /// The persistent environment of the user (Windows).
        User = "user",
        /// The persistent environment of the machine (Windows).
        Machine = "machine",
    }
}

text_enum! {
    /// State of a service.
    ServiceState {
        /// Running.
        #[default]
        Running = "running",
        /// Stopped.
        Stopped = "stopped",
        /// Starting.
        Starting = "starting",
        /// Stopping.
        Stopping = "stopping",
        /// Failed.
        Failed = "failed",
        /// Paused.
        Paused = "paused",
        /// The state is not known.
        Unknown = "unknown",
    }
}

text_enum! {
    /// Start type of a service.
    StartType {
        /// Started at boot.
        #[default]
        Automatic = "automatic",
        /// Started on request.
        Manual = "manual",
        /// Never started.
        Disabled = "disabled",
        /// Started by activation, such as a socket or a timer.
        OnDemand = "on_demand",
        /// Started only as a dependency.
        Static = "static",
        /// The start type is not known.
        Unknown = "unknown",
    }
}

text_enum! {
    /// Service manager.
    ServiceManager {
        /// The systemd manager.
        #[default]
        Systemd = "systemd",
        /// Windows service control manager.
        Windows = "windows",
        /// The launchd manager.
        Launchd = "launchd",
    }
}

mod value_enums;
pub use self::value_enums::*;
mod command_records;
pub use self::command_records::*;
mod change_records;
pub use self::change_records::*;
mod typed_records;
pub use self::typed_records::*;
#[cfg(test)]
mod tests {
    use super::*;

    /// Creates the entry used by the tests.
    fn entry() -> Entry {
        Entry {
            path: Path::from("/home/user/a.txt"),
            name: "a.txt".to_owned(),
            kind: Some(EntryType::File),
            size: Some(Size::from_bytes(3)),
            modified: Some(Instant::UNIX_EPOCH),
            ..Entry::default()
        }
    }

    /// Returns the error of converting the record into an entry.
    fn field_error(record: Record) -> RecordError {
        Entry::try_from(record).unwrap_err()
    }

    /// Covers the case: name that is not unicode survives as raw bytes in records and json.
    #[test]
    fn name_that_is_not_unicode_survives_as_raw_bytes_in_records_and_json() {
        let raw = Bytes::new(vec![b'z', 0xff, b'.', b't', b'x', b't']);
        let source = Entry {
            raw_name: Some(raw.clone()),
            ..entry()
        };
        let record = Record::from(source.clone());
        assert_eq!(record.get("raw_name"), Some(&Value::Bytes(raw.clone())));
        assert_eq!(Entry::try_from(record).unwrap(), source);
        let json = serde_json::to_value(&source).unwrap();
        assert_eq!(json["raw_name"], serde_json::json!(raw.to_base64()));
        assert_eq!(serde_json::from_value::<Entry>(json).unwrap(), source);
    }

    /// Covers the case: conversion reports missing unknown and mistyped fields.
    #[test]
    fn conversion_reports_missing_unknown_and_mistyped_fields() {
        let missing = field_error(Record::new(RecordKind::Entry));
        assert_eq!(
            missing,
            RecordError::MissingField {
                field: "path".to_owned()
            }
        );
        let mut record = Record::from(entry());
        record.set("bogus", Value::Int(1));
        assert_eq!(
            field_error(record),
            RecordError::UnknownField {
                field: "bogus".to_owned()
            }
        );
        let mut record = Record::from(entry());
        record.set("size", Value::Text("big".to_owned()));
        assert_eq!(
            field_error(record),
            RecordError::FieldType {
                field: "size".to_owned(),
                expected: "size".to_owned(),
                found: "text".to_owned()
            }
        );
        let mut record = Record::from(entry());
        record.set("modified", Value::Text("yesterday".to_owned()));
        assert!(matches!(field_error(record), RecordError::FieldType { .. }));
        assert_eq!(
            Entry::try_from(Record::new(RecordKind::Line)).unwrap_err(),
            RecordError::KindMismatch {
                expected: RecordKind::Entry,
                found: RecordKind::Line
            }
        );
    }

    /// Covers the case: errors inside nested records carry the full field path.
    #[test]
    fn errors_inside_nested_records_carry_the_full_field_path() {
        let record = Record::new(RecordKind::Effect)
            .with("status", Value::Enum("ok".to_owned()))
            .with("kind", Value::Text("replace".to_owned()))
            .with(
                "changes",
                Value::List(vec![Value::Record(Record::new(RecordKind::Change))]),
            );
        assert_eq!(
            Effect::try_from(record).unwrap_err(),
            RecordError::MissingField {
                field: "changes.0.path".to_owned()
            }
        );
    }

    /// Covers the case: field types name the language type of every field.
    #[test]
    fn field_types_name_the_language_type_of_every_field() {
        let entry = TypedRecord::field_types(RecordKind::Entry).unwrap();
        let type_of = |name: &str| {
            entry
                .iter()
                .find(|(field, _)| *field == name)
                .map(|(_, ty)| *ty)
        };
        assert_eq!(type_of("size"), Some("size"));
        assert_eq!(type_of("modified"), Some("instant"));
        assert_eq!(type_of("created"), Some("instant"));
        assert_eq!(type_of("exists"), Some("bool"));
        assert_eq!(type_of("path"), Some("path"));
        assert_eq!(type_of("name"), Some("text"));
        assert_eq!(type_of("links"), Some("int"));
        assert_eq!(type_of("type"), Some("enum"));
        assert_eq!(type_of("no_such_field"), None);
        let job = TypedRecord::field_types(RecordKind::Job).unwrap();
        assert!(job.contains(&("elapsed", "duration")));
        assert!(job.contains(&("command", "list")));
        assert_eq!(TypedRecord::field_types(RecordKind::Map), None);
    }

    /// Covers the case: every typed kind has field types.
    #[test]
    fn every_typed_kind_has_field_types() {
        for kind in TypedRecord::KINDS {
            assert!(TypedRecord::field_types(*kind).is_some(), "{kind}");
        }
    }

    /// Covers the case: counts above the signed range use big integers and negative counts are rejected.
    #[test]
    fn counts_above_the_signed_range_use_big_integers_and_negative_counts_are_rejected() {
        let source = Entry {
            links: Some(u64::MAX),
            ..entry()
        };
        let record = Record::from(source.clone());
        assert_eq!(
            record.get("links"),
            Some(&Value::BigInt(u64::MAX.to_string()))
        );
        assert_eq!(Entry::try_from(record).unwrap(), source);
        let mut record = Record::from(entry());
        record.set("links", Value::Int(-1));
        assert_eq!(
            field_error(record),
            RecordError::FieldType {
                field: "links".to_owned(),
                expected: "count".to_owned(),
                found: "int".to_owned()
            }
        );
    }

    /// Covers the case: sizes accept non negative integers and null means absent.
    #[test]
    fn sizes_accept_non_negative_integers_and_null_means_absent() {
        let mut record = Record::from(entry());
        record.set("size", Value::Int(7));
        record.set("exists", Value::Null);
        let read = Entry::try_from(record).unwrap();
        assert_eq!(read.size, Some(Size::from_bytes(7)));
        assert_eq!(read.exists, None);
        let mut record = Record::from(entry());
        record.set("size", Value::Int(-1));
        assert!(matches!(field_error(record), RecordError::FieldType { .. }));
        assert_eq!(Record::from(entry()).get("stem"), None);
    }

    /// Covers the case: an entry that does not exist has no type size or time.
    #[test]
    fn an_entry_that_does_not_exist_has_no_type_size_or_time() {
        let missing = Entry {
            path: Path::from("/home/user/gone.txt"),
            name: "gone.txt".to_owned(),
            exists: Some(false),
            ..Entry::default()
        };
        let record = Record::from(missing.clone());
        for field in ["type", "size", "modified", "stem", "extension"] {
            assert_eq!(record.get(field), None, "{field}");
        }
        assert_eq!(record.get("exists"), Some(&Value::Bool(false)));
        assert_eq!(Entry::try_from(record).unwrap(), missing);
        let json = serde_json::to_value(&missing).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "path": "/home/user/gone.txt",
                "name": "gone.txt",
                "exists": false
            })
        );
        assert_eq!(serde_json::from_value::<Entry>(json).unwrap(), missing);
    }

    /// Covers the case: typed records cover every kind except map and round trip through json.
    #[test]
    fn typed_records_cover_every_kind_except_map_and_round_trip_through_json() {
        assert_eq!(TypedRecord::KINDS.len() + 1, RecordKind::ALL.len());
        assert!(!TypedRecord::KINDS.contains(&RecordKind::Map));
        let typed = TypedRecord::from(entry());
        assert_eq!(typed.kind(), RecordKind::Entry);
        let json = serde_json::to_value(&typed).unwrap();
        assert_eq!(json["kind"], "entry");
        assert_eq!(json["record"]["type"], "file");
        assert_eq!(serde_json::from_value::<TypedRecord>(json).unwrap(), typed);
        assert_eq!(
            TypedRecord::try_from(Record::new(RecordKind::Map)).unwrap_err(),
            RecordError::Untyped {
                kind: RecordKind::Map
            }
        );
        assert_eq!(Record::from(typed), Record::from(entry()));
    }

    /// Covers the case: enumerations parse their stable names only.
    #[test]
    fn enumerations_parse_their_stable_names_only() {
        assert_eq!(
            "directory".parse::<EntryType>().unwrap(),
            EntryType::Directory
        );
        assert!("dir".parse::<EntryType>().is_err());
        assert!("File".parse::<EntryType>().is_err());
        assert_eq!(EntryType::ALL.len(), 6);
        assert_eq!("fifo".parse::<EntryType>().unwrap(), EntryType::Fifo);
        assert_eq!("device".parse::<EntryType>().unwrap(), EntryType::Device);
        assert_eq!(RegistryView::Bits32.as_str(), "32");
        assert_eq!("64".parse::<RegistryView>().unwrap(), RegistryView::Bits64);
    }

    /// Covers the case: record errors map to the codes of the contract.
    #[test]
    fn record_errors_map_to_the_codes_of_the_contract() {
        let unknown = Error::from(RecordError::UnknownField {
            field: "x".to_owned(),
        });
        assert_eq!(unknown.code(), ErrorCode::UnknownField);
        let missing = Error::from(RecordError::MissingField {
            field: "x".to_owned(),
        });
        assert_eq!(missing.code(), ErrorCode::Type);
    }

    /// Covers the case: compact duration rounds and does not overflow.
    #[test]
    fn compact_duration_rounds_and_does_not_overflow() {
        assert_eq!(compact_duration(-5), "0s");
        assert_eq!(compact_duration(499), "0s");
        assert_eq!(compact_duration(500), "1s");
        assert_eq!(compact_duration(65_000), "1m 05s");
        assert_eq!(compact_duration(7_380_000), "2h 03m");
        assert_eq!(compact_duration(i64::MAX), compact_duration(i64::MAX - 1));
    }

    /// Covers the case: hunk lines need a diff prefix.
    #[test]
    fn hunk_lines_need_a_diff_prefix() {
        let valid = Hunk {
            lines: vec!["+a".to_owned(), "-b".to_owned(), " c".to_owned()],
            ..Hunk::default()
        };
        assert_eq!(valid.first_invalid_line(), None);
        let invalid = Hunk {
            lines: vec![" c".to_owned(), String::new()],
            ..Hunk::default()
        };
        assert_eq!(invalid.first_invalid_line(), Some(1));
    }

    /// Covers the case: hunk lines admit the no newline marker only in full.
    #[test]
    fn hunk_lines_admit_the_no_newline_marker_only_in_full() {
        let marked = Hunk {
            lines: vec![
                "-a".to_owned(),
                NO_NEWLINE_MARKER.to_owned(),
                "+a".to_owned(),
            ],
            ..Hunk::default()
        };
        assert_eq!(marked.first_invalid_line(), None);
        let altered = Hunk {
            lines: vec!["\\ No newline".to_owned()],
            ..Hunk::default()
        };
        assert_eq!(altered.first_invalid_line(), Some(0));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
