// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-runtime::lang_types
// Responsibility:   Types of the language: primitives, arrays, hashtables, script blocks, exceptions.
// Dependencies:     nurt_ps_syntax, rust_decimal
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The types the language itself needs.
//!
//! [`LanguageTypes`] supplies the primitives, `object[]`, the hashtables,
//! `PSCustomObject`, `PSObject`, `ScriptBlock`, `PSReference`, the exception
//! hierarchy and a small set of members for strings, numbers, dates and time
//! spans. It is registered after the providers of `nurt-ps-bcl`, which take
//! precedence, so these members are the fallback that keeps scripts running
//! when the base class library is not loaded.

use std::cmp::Ordering;
use std::sync::Arc;

use crate::context::CallContext;
use crate::convert::{
    Prim, float_of, int_of, parse_datetime_text, parse_number_text, parse_timespan_text, prim_of,
};
use crate::error::{ErrorCategory, RuntimeError};
use crate::numfmt::{self, Num};
use crate::types::{MemberInfo, PsType, TypeKind, TypeProvider, TypeRef};
use crate::value::{
    DateTimeKind, EnumValue, PsArray, PsDateTime, PsTimeSpan, TICKS_PER_SECOND, Value, arg,
    fold_case,
};

/// Exceptions and their base classes.
const EXCEPTIONS: &[(&str, &str)] = &[
    ("System.Exception", ""),
    ("System.SystemException", "System.Exception"),
    ("System.ArgumentException", "System.SystemException"),
    ("System.ArgumentNullException", "System.ArgumentException"),
    (
        "System.ArgumentOutOfRangeException",
        "System.ArgumentException",
    ),
    ("System.InvalidOperationException", "System.SystemException"),
    ("System.InvalidCastException", "System.SystemException"),
    ("System.FormatException", "System.SystemException"),
    ("System.NotSupportedException", "System.SystemException"),
    ("System.NotImplementedException", "System.SystemException"),
    ("System.NullReferenceException", "System.SystemException"),
    ("System.IndexOutOfRangeException", "System.SystemException"),
    ("System.ArithmeticException", "System.SystemException"),
    ("System.DivideByZeroException", "System.ArithmeticException"),
    ("System.OverflowException", "System.ArithmeticException"),
    ("System.TimeoutException", "System.SystemException"),
    (
        "System.PlatformNotSupportedException",
        "System.NotSupportedException",
    ),
    (
        "System.ObjectDisposedException",
        "System.InvalidOperationException",
    ),
    (
        "System.OperationCanceledException",
        "System.SystemException",
    ),
    (
        "System.UnauthorizedAccessException",
        "System.SystemException",
    ),
    ("System.IO.IOException", "System.SystemException"),
    ("System.IO.FileNotFoundException", "System.IO.IOException"),
    (
        "System.IO.DirectoryNotFoundException",
        "System.IO.IOException",
    ),
    ("System.IO.PathTooLongException", "System.IO.IOException"),
    ("System.IO.EndOfStreamException", "System.IO.IOException"),
    (
        "System.Collections.Generic.KeyNotFoundException",
        "System.SystemException",
    ),
    (
        "System.Net.WebException",
        "System.InvalidOperationException",
    ),
    ("System.Net.Http.HttpRequestException", "System.Exception"),
    (
        "System.Security.SecurityException",
        "System.SystemException",
    ),
    (
        "System.Reflection.TargetInvocationException",
        "System.Exception",
    ),
    (
        "System.Text.RegularExpressions.RegexParseException",
        "System.ArgumentException",
    ),
    (
        "System.Management.Automation.RuntimeException",
        "System.SystemException",
    ),
    (
        "System.Management.Automation.CmdletInvocationException",
        "System.Management.Automation.RuntimeException",
    ),
    (
        "System.Management.Automation.ParameterBindingException",
        "System.Management.Automation.RuntimeException",
    ),
    (
        "System.Management.Automation.ParameterBindingValidationException",
        "System.Management.Automation.ParameterBindingException",
    ),
    (
        "System.Management.Automation.ParameterBindingArgumentTransformationException",
        "System.Management.Automation.ParameterBindingException",
    ),
    (
        "System.Management.Automation.CommandNotFoundException",
        "System.Management.Automation.RuntimeException",
    ),
    (
        "System.Management.Automation.MethodException",
        "System.Management.Automation.RuntimeException",
    ),
    (
        "System.Management.Automation.MethodInvocationException",
        "System.Management.Automation.MethodException",
    ),
    (
        "System.Management.Automation.PSInvalidCastException",
        "System.InvalidCastException",
    ),
    (
        "System.Management.Automation.SessionStateException",
        "System.SystemException",
    ),
    (
        "System.Management.Automation.ItemNotFoundException",
        "System.Management.Automation.SessionStateException",
    ),
    (
        "System.Management.Automation.SessionStateUnauthorizedAccessException",
        "System.Management.Automation.SessionStateException",
    ),
    (
        "System.Management.Automation.DriveNotFoundException",
        "System.Management.Automation.SessionStateException",
    ),
    (
        "System.Management.Automation.ProviderNotFoundException",
        "System.Management.Automation.SessionStateException",
    ),
    (
        "System.Management.Automation.PipelineStoppedException",
        "System.Management.Automation.RuntimeException",
    ),
    (
        "System.Management.Automation.ActionPreferenceStopException",
        "System.Management.Automation.RuntimeException",
    ),
    (
        "System.Management.Automation.ValidationMetadataException",
        "System.Management.Automation.RuntimeException",
    ),
    (
        "System.Management.Automation.ArgumentTransformationMetadataException",
        "System.Management.Automation.RuntimeException",
    ),
    (
        "System.Management.Automation.PropertyNotFoundException",
        "System.Management.Automation.RuntimeException",
    ),
    (
        "System.Management.Automation.SetValueException",
        "System.Management.Automation.RuntimeException",
    ),
    (
        "System.Management.Automation.SetValueInvocationException",
        "System.Management.Automation.SetValueException",
    ),
    (
        "System.Management.Automation.GetValueException",
        "System.Management.Automation.RuntimeException",
    ),
    (
        "System.Management.Automation.ParseException",
        "System.Management.Automation.RuntimeException",
    ),
    (
        "System.Management.Automation.ExitException",
        "System.Management.Automation.RuntimeException",
    ),
    (
        "System.Management.Automation.ScriptCallDepthException",
        "System.SystemException",
    ),
];

/// Whether the exception type `name` is `target` or derives from it.
pub(crate) fn exception_is_a(name: &str, target: &str) -> bool {
    let wanted = fold_case(target);
    if wanted == fold_case("System.Object") {
        return true;
    }
    let mut current = name.to_owned();
    for _ in 0..16 {
        if fold_case(&current) == wanted {
            return true;
        }
        match EXCEPTIONS
            .iter()
            .find(|(entry, _)| fold_case(entry) == fold_case(&current))
        {
            Some((_, base)) if !base.is_empty() => current = (*base).to_owned(),
            _ => return false,
        }
    }
    false
}

/// Which language type a [`LangType`] is.
#[derive(Clone, Debug)]
pub(crate) enum LangKind {
    Primitive(Prim),
    Array { element: TypeRef, rank: u32 },
    Hashtable { ordered: bool },
    CustomObject,
    PsObject,
    ScriptBlock,
    Reference,
    Type,
    ArrayBase,
    ErrorRecord,
    Exception,
    EnumType(&'static [(&'static str, i128)]),
    Plain,
}

/// A type of the language.
#[derive(Debug)]
pub(crate) struct LangType {
    name: String,
    kind: TypeKind,
    base: Option<&'static str>,
    which: LangKind,
    flags: bool,
    types: Option<Arc<crate::types::TypeRegistry>>,
}

/// The array type of `element`.
pub(crate) fn array_type_of(element: TypeRef, rank: u32) -> TypeRef {
    let commas = ",".repeat(rank.saturating_sub(1) as usize);
    Arc::new(LangType {
        name: format!("{}[{commas}]", element.full_name()),
        kind: TypeKind::Array,
        base: Some("System.Array"),
        which: LangKind::Array { element, rank },
        flags: false,
        types: None,
    })
}

const DAY_OF_WEEK: &[(&str, i128)] = &[
    ("Sunday", 0),
    ("Monday", 1),
    ("Tuesday", 2),
    ("Wednesday", 3),
    ("Thursday", 4),
    ("Friday", 5),
    ("Saturday", 6),
];

const DATETIME_KIND: &[(&str, i128)] = &[("Unspecified", 0), ("Utc", 1), ("Local", 2)];

const ACTION_PREFERENCE: &[(&str, i128)] = &[
    ("SilentlyContinue", 0),
    ("Stop", 1),
    ("Continue", 2),
    ("Inquire", 3),
    ("Ignore", 4),
    ("Suspend", 5),
    ("Break", 6),
];

/// Supplier of the language types.
#[derive(Debug, Default)]
pub struct LanguageTypes {
    registry: parking_lot::RwLock<Option<Arc<crate::types::TypeRegistry>>>,
}

impl LanguageTypes {
    /// Creates the provider.
    #[must_use]
    pub fn new() -> Self {
        LanguageTypes::default()
    }

    /// Gives the provider the registry it is part of, which array element
    /// types resolve through.
    pub fn attach(&self, registry: Arc<crate::types::TypeRegistry>) {
        *self.registry.write() = Some(registry);
    }

    /// Builds the type of the name and the kind.
    fn make(
        &self,
        name: &str,
        kind: TypeKind,
        base: Option<&'static str>,
        which: LangKind,
    ) -> TypeRef {
        Arc::new(LangType {
            name: name.to_owned(),
            kind,
            base,
            which,
            flags: false,
            types: self.registry.read().clone(),
        })
    }
}

const PRIMS: &[Prim] = &[
    Prim::Bool,
    Prim::SByte,
    Prim::Byte,
    Prim::Int16,
    Prim::UInt16,
    Prim::Int32,
    Prim::UInt32,
    Prim::Int64,
    Prim::UInt64,
    Prim::Single,
    Prim::Double,
    Prim::Decimal,
    Prim::BigInt,
    Prim::Char,
    Prim::Str,
    Prim::DateTime,
    Prim::TimeSpan,
    Prim::Switch,
    Prim::Object,
    Prim::Void,
];

impl TypeProvider for LanguageTypes {
    /// Returns the name of the type resolver.
    fn name(&self) -> &str {
        "nurt-ps-runtime"
    }

    /// Resolves the type with the full name and the arguments.
    fn resolve(&self, full_name: &str, arguments: &[TypeRef]) -> Option<TypeRef> {
        if !arguments.is_empty() {
            return None;
        }
        let folded = fold_case(full_name);
        if let Some(prim) = PRIMS.iter().find(|p| fold_case(p.full_name()) == folded) {
            let kind = match prim {
                Prim::Str | Prim::Object => TypeKind::Class,
                _ => TypeKind::ValueType,
            };
            let base = match prim {
                Prim::Object | Prim::Void => None,
                Prim::Str => Some("System.Object"),
                _ => Some("System.ValueType"),
            };
            return Some(self.make(prim.full_name(), kind, base, LangKind::Primitive(*prim)));
        }
        if let Some(element_name) = full_name.strip_suffix("[]") {
            let element = self.resolve(element_name, &[]).or_else(|| {
                self.registry
                    .read()
                    .as_ref()
                    .and_then(|registry| registry.resolve(element_name, &[], &[]))
            })?;
            return Some(array_type_of(element, 1));
        }
        let lower = full_name.to_ascii_lowercase();
        let fixed: Option<(&str, TypeKind, Option<&'static str>, LangKind)> = match lower.as_str() {
            "system.collections.hashtable" => Some((
                "System.Collections.Hashtable",
                TypeKind::Class,
                Some("System.Object"),
                LangKind::Hashtable { ordered: false },
            )),
            "system.collections.specialized.ordereddictionary" => Some((
                "System.Collections.Specialized.OrderedDictionary",
                TypeKind::Class,
                Some("System.Object"),
                LangKind::Hashtable { ordered: true },
            )),
            "system.management.automation.pscustomobject" => Some((
                "System.Management.Automation.PSCustomObject",
                TypeKind::Class,
                Some("System.Object"),
                LangKind::CustomObject,
            )),
            "system.management.automation.psobject" => Some((
                "System.Management.Automation.PSObject",
                TypeKind::Class,
                Some("System.Object"),
                LangKind::PsObject,
            )),
            "system.management.automation.scriptblock" => Some((
                "System.Management.Automation.ScriptBlock",
                TypeKind::Class,
                Some("System.Object"),
                LangKind::ScriptBlock,
            )),
            "system.management.automation.psreference" => Some((
                "System.Management.Automation.PSReference",
                TypeKind::Class,
                Some("System.Object"),
                LangKind::Reference,
            )),
            "system.type" | "system.runtimetype" => Some((
                "System.RuntimeType",
                TypeKind::Class,
                Some("System.Object"),
                LangKind::Type,
            )),
            "system.array" => Some((
                "System.Array",
                TypeKind::Class,
                Some("System.Object"),
                LangKind::ArrayBase,
            )),
            "system.management.automation.errorrecord" => Some((
                "System.Management.Automation.ErrorRecord",
                TypeKind::Class,
                Some("System.Object"),
                LangKind::ErrorRecord,
            )),
            "system.valuetype" => Some((
                "System.ValueType",
                TypeKind::Class,
                Some("System.Object"),
                LangKind::Plain,
            )),
            "system.dayofweek" => Some((
                "System.DayOfWeek",
                TypeKind::Enum,
                Some("System.Enum"),
                LangKind::EnumType(DAY_OF_WEEK),
            )),
            "system.datetimekind" => Some((
                "System.DateTimeKind",
                TypeKind::Enum,
                Some("System.Enum"),
                LangKind::EnumType(DATETIME_KIND),
            )),
            "system.management.automation.actionpreference" => Some((
                "System.Management.Automation.ActionPreference",
                TypeKind::Enum,
                Some("System.Enum"),
                LangKind::EnumType(ACTION_PREFERENCE),
            )),
            _ => None,
        };
        if let Some((name, kind, base, which)) = fixed {
            return Some(self.make(name, kind, base, which));
        }
        if let Some((name, base)) = EXCEPTIONS
            .iter()
            .find(|(entry, _)| fold_case(entry) == folded)
        {
            let base = if base.is_empty() {
                Some("System.Object")
            } else {
                Some(*base)
            };
            return Some(self.make(name, TypeKind::Class, base, LangKind::Exception));
        }
        None
    }

    /// Returns the names of the types of the resolver.
    fn type_names(&self) -> Vec<String> {
        let mut names: Vec<String> = PRIMS.iter().map(|p| p.full_name().to_owned()).collect();
        names.extend(
            [
                "System.Collections.Hashtable",
                "System.Collections.Specialized.OrderedDictionary",
                "System.Management.Automation.PSCustomObject",
                "System.Management.Automation.PSObject",
                "System.Management.Automation.ScriptBlock",
                "System.Management.Automation.PSReference",
                "System.RuntimeType",
                "System.Array",
                "System.Management.Automation.ErrorRecord",
            ]
            .iter()
            .map(|n| (*n).to_owned()),
        );
        names.extend(EXCEPTIONS.iter().map(|(name, _)| (*name).to_owned()));
        names
    }
}

/// The exception type `name`, without a registry.
pub(crate) fn exception_type_direct(name: &str) -> TypeRef {
    let base = EXCEPTIONS
        .iter()
        .find(|(entry, _)| fold_case(entry) == fold_case(name))
        .map(|(_, base)| *base)
        .filter(|base| !base.is_empty());
    Arc::new(LangType {
        name: name.to_owned(),
        kind: TypeKind::Class,
        base: base.or(Some("System.Exception")),
        which: LangKind::Exception,
        flags: false,
        types: None,
    })
}

/// A plain class type named `name`, without a registry.
pub(crate) fn plain_type_direct(name: &str) -> TypeRef {
    Arc::new(LangType {
        name: name.to_owned(),
        kind: TypeKind::Class,
        base: Some("System.Object"),
        which: LangKind::Plain,
        flags: false,
        types: None,
    })
}

/// The `ErrorRecord` type, without a registry.
pub(crate) fn error_record_type_direct() -> TypeRef {
    Arc::new(LangType {
        name: "System.Management.Automation.ErrorRecord".to_owned(),
        kind: TypeKind::Class,
        base: Some("System.Object"),
        which: LangKind::ErrorRecord,
        flags: false,
        types: None,
    })
}

/// Builds the error for the method without the matching overload.
fn no_overload(name: &str, argc: usize) -> RuntimeError {
    RuntimeError::new(
        "System.Management.Automation.MethodException",
        format!("Cannot find an overload for \"{name}\" and the argument count: \"{argc}\"."),
    )
    .with_id("MethodCountCouldNotFindBest")
    .with_category(ErrorCategory::NotSpecified)
}

/// Builds the error for the failed call of the method.
fn call_error(name: &str, argc: usize, message: &str) -> RuntimeError {
    RuntimeError::new(
        "System.Management.Automation.MethodInvocationException",
        format!("Exception calling \"{name}\" with \"{argc}\" argument(s): \"{message}\""),
    )
    .with_id("DotNetMethodException")
    .with_category(ErrorCategory::NotSpecified)
}

/// Returns the text of the argument at the index.
fn arg_text(
    args: &[Value],
    index: usize,
    cx: &mut dyn CallContext,
) -> Result<String, RuntimeError> {
    match args.get(index) {
        Some(value) => Ok(cx.to_text(value)),
        None => Err(no_overload("", args.len())),
    }
}

/// Returns the integer of the argument at the index.
fn arg_long(args: &[Value], index: usize, cx: &mut dyn CallContext) -> Result<i64, RuntimeError> {
    match args.get(index) {
        Some(value) => match cx.convert_to(value, "long")? {
            Value::Int64(n) => Ok(n),
            _ => Ok(0),
        },
        None => Err(no_overload("", args.len())),
    }
}

/// Returns the floating point number of the argument at the index.
fn arg_double(args: &[Value], index: usize, cx: &mut dyn CallContext) -> Result<f64, RuntimeError> {
    match args.get(index) {
        Some(value) => match cx.convert_to(value, "double")? {
            Value::Double(n) => Ok(n),
            _ => Ok(0.0),
        },
        None => Err(no_overload("", args.len())),
    }
}

/// Returns the characters of the value.
fn char_list(value: &Value, cx: &mut dyn CallContext) -> Vec<char> {
    match value {
        Value::Char(c) => vec![char::from_u32(u32::from(*c)).unwrap_or('\u{FFFD}')],
        Value::Array(array) => {
            let mut chars = Vec::new();
            for item in array.to_vec() {
                chars.extend(char_list(&item, cx));
            }
            chars
        }
        other => cx.to_text(other).chars().collect(),
    }
}

/// Builds a string value from the text.
fn s(text: String) -> Value {
    Value::String(Arc::from(text))
}

/// Joins the characters into a string.
fn chars_to_string(chars: &[char]) -> String {
    chars.iter().collect()
}

/// Finds the needle in the haystack from the start position.
fn find_sub(haystack: &[char], needle: &[char], start: usize) -> Option<usize> {
    if needle.is_empty() {
        return if start <= haystack.len() {
            Some(start)
        } else {
            None
        };
    }
    if needle.len() > haystack.len() {
        return None;
    }
    (start..=haystack.len() - needle.len())
        .find(|&i| haystack.get(i..i + needle.len()) == Some(needle))
}

/// Finds the last position of the needle in the haystack.
fn rfind_sub(haystack: &[char], needle: &[char]) -> Option<usize> {
    if needle.is_empty() {
        return Some(haystack.len());
    }
    if needle.len() > haystack.len() {
        return None;
    }
    (0..=haystack.len() - needle.len())
        .rev()
        .find(|&i| haystack.get(i..i + needle.len()) == Some(needle))
}

/// Compares two texts as the culture-invariant comparison does for
/// operators: without regard to case, lower case before upper case on a tie.
pub(crate) fn compare_text(left: &str, right: &str, case_sensitive: bool) -> Ordering {
    let l = fold_case(left);
    let r = fold_case(right);
    match l.cmp(&r) {
        Ordering::Equal => {
            if case_sensitive {
                for (a, b) in left.chars().zip(right.chars()) {
                    if a != b {
                        return if a.is_lowercase() && b.is_uppercase() {
                            Ordering::Less
                        } else if a.is_uppercase() && b.is_lowercase() {
                            Ordering::Greater
                        } else {
                            a.cmp(&b)
                        };
                    }
                }
            }
            Ordering::Equal
        }
        other => other,
    }
}

/// Invokes the method of the string.
fn string_method(
    text: &str,
    name: &str,
    args: &[Value],
    cx: &mut dyn CallContext,
) -> Result<Option<Value>, RuntimeError> {
    let chars: Vec<char> = text.chars().collect();
    let lower = name.to_ascii_lowercase();
    let result = match (lower.as_str(), args.len()) {
        ("tostring", 0) | ("clone", 0) | ("trimnull", 0) => s(text.to_owned()),
        ("toupper", 0) | ("toupperinvariant", 0) => s(text.to_uppercase()),
        ("tolower", 0) | ("tolowerinvariant", 0) => s(text.to_lowercase()),
        ("trim", 0) => s(text.trim().to_owned()),
        ("trimstart", 0) => s(text.trim_start().to_owned()),
        ("trimend", 0) => s(text.trim_end().to_owned()),
        ("trim", _) | ("trimstart", _) | ("trimend", _) => {
            let mut set = Vec::new();
            for arg in args {
                set.extend(char_list(arg, cx));
            }
            let trimmed = match lower.as_str() {
                "trim" => text.trim_matches(|c| set.contains(&c)),
                "trimstart" => text.trim_start_matches(|c| set.contains(&c)),
                _ => text.trim_end_matches(|c| set.contains(&c)),
            };
            s(trimmed.to_owned())
        }
        ("substring", 1) | ("substring", 2) => {
            let start = arg_long(args, 0, cx)?;
            let length = if args.len() == 2 {
                arg_long(args, 1, cx)?
            } else {
                num_traits::AsPrimitive::<i64>::as_(chars.len()) - start
            };
            if start < 0 || num_traits::AsPrimitive::<usize>::as_(start) > chars.len() {
                return Err(call_error(
                    name,
                    args.len(),
                    "startIndex cannot be larger than length of string. (Parameter 'startIndex')",
                ));
            }
            if length < 0
                || num_traits::AsPrimitive::<usize>::as_(start)
                    + num_traits::AsPrimitive::<usize>::as_(length)
                    > chars.len()
            {
                return Err(call_error(
                    name,
                    args.len(),
                    "Index and length must refer to a location within the string. (Parameter 'length')",
                ));
            }
            s(chars_to_string(
                chars
                    .get(
                        num_traits::AsPrimitive::<usize>::as_(start)
                            ..num_traits::AsPrimitive::<usize>::as_(start)
                                + num_traits::AsPrimitive::<usize>::as_(length),
                    )
                    .unwrap_or_default(),
            ))
        }
        ("replace", 2) | ("replace", 3) => {
            let from = arg_text(args, 0, cx)?;
            let to = arg_text(args, 1, cx)?;
            if from.is_empty() {
                return Err(call_error(
                    name,
                    args.len(),
                    "String cannot be of zero length. (Parameter 'oldValue')",
                ));
            }
            s(text.replace(&from, &to))
        }
        ("contains", 1) => {
            let needle = arg_text(args, 0, cx)?;
            Value::Bool(text.contains(&needle))
        }
        ("startswith", 1) | ("startswith", 2) => {
            let needle = arg_text(args, 0, cx)?;
            Value::Bool(text.starts_with(&needle))
        }
        ("endswith", 1) | ("endswith", 2) => {
            let needle = arg_text(args, 0, cx)?;
            Value::Bool(text.ends_with(&needle))
        }
        ("indexof", 1) | ("indexof", 2) => {
            let needle: Vec<char> = arg_text(args, 0, cx)?.chars().collect();
            let start = if args.len() == 2 {
                num_traits::AsPrimitive::<usize>::as_(arg_long(args, 1, cx)?.max(0))
            } else {
                0
            };
            match find_sub(&chars, &needle, start.min(chars.len())) {
                Some(index) => Value::Int32(num_traits::AsPrimitive::<i32>::as_(index)),
                None => Value::Int32(-1),
            }
        }
        ("lastindexof", 1) => {
            let needle: Vec<char> = arg_text(args, 0, cx)?.chars().collect();
            match rfind_sub(&chars, &needle) {
                Some(index) => Value::Int32(num_traits::AsPrimitive::<i32>::as_(index)),
                None => Value::Int32(-1),
            }
        }
        ("padleft", 1) | ("padleft", 2) | ("padright", 1) | ("padright", 2) => {
            let width = num_traits::AsPrimitive::<usize>::as_(arg_long(args, 0, cx)?.max(0));
            let pad = if args.len() == 2 {
                char_list(&arg(args, 1), cx).first().copied().unwrap_or(' ')
            } else {
                ' '
            };
            let missing = width.saturating_sub(chars.len());
            let padding: String = std::iter::repeat_n(pad, missing).collect();
            if lower == "padleft" {
                s(format!("{padding}{text}"))
            } else {
                s(format!("{text}{padding}"))
            }
        }
        ("insert", 2) => {
            let index = arg_long(args, 0, cx)?;
            let value = arg_text(args, 1, cx)?;
            if index < 0 || num_traits::AsPrimitive::<usize>::as_(index) > chars.len() {
                return Err(call_error(
                    name,
                    2,
                    "Index was out of range. Must be non-negative and less than or equal to the size of the collection. (Parameter 'startIndex')",
                ));
            }
            let (head, tail) = chars.split_at(num_traits::AsPrimitive::<usize>::as_(index));
            s(format!(
                "{}{}{}",
                chars_to_string(head),
                value,
                chars_to_string(tail)
            ))
        }
        ("remove", 1) | ("remove", 2) => {
            let start = arg_long(args, 0, cx)?;
            let count = if args.len() == 2 {
                arg_long(args, 1, cx)?
            } else {
                num_traits::AsPrimitive::<i64>::as_(chars.len()) - start
            };
            if start < 0
                || count < 0
                || num_traits::AsPrimitive::<usize>::as_(start + count) > chars.len()
            {
                return Err(call_error(
                    name,
                    args.len(),
                    "Index and count must refer to a location within the string. (Parameter 'count')",
                ));
            }
            let mut kept = chars
                .get(..num_traits::AsPrimitive::<usize>::as_(start))
                .unwrap_or_default()
                .to_vec();
            kept.extend_from_slice(
                chars
                    .get(num_traits::AsPrimitive::<usize>::as_(start + count)..)
                    .unwrap_or_default(),
            );
            s(chars_to_string(&kept))
        }
        ("split", _) => {
            let mut separators: Vec<String> = Vec::new();
            let mut limit: Option<usize> = None;
            let mut remove_empty = false;
            for arg in args {
                match arg {
                    Value::Array(array) => {
                        for item in array.to_vec() {
                            separators.push(cx.to_text(&item));
                        }
                    }
                    Value::Char(_) | Value::String(_) => separators.push(cx.to_text(arg)),
                    Value::Enum(e) => remove_empty = e.value & 1 != 0,
                    other => {
                        if let Some(n) = int_of(other) {
                            limit = Some(num_traits::AsPrimitive::<usize>::as_(n.max(0)));
                        }
                    }
                }
            }
            let parts: Vec<String> = if separators.is_empty() {
                let mut result = Vec::new();
                let mut current = String::new();
                for c in text.chars() {
                    if c.is_whitespace() {
                        result.push(std::mem::take(&mut current));
                    } else {
                        current.push(c);
                    }
                }
                result.push(current);
                result
            } else {
                let mut result = Vec::new();
                let mut rest = text;
                loop {
                    if let Some(max) = limit
                        && result.len() + 1 >= max
                    {
                        break;
                    }
                    let found = separators
                        .iter()
                        .filter(|sep| !sep.is_empty())
                        .filter_map(|sep| rest.find(sep.as_str()).map(|at| (at, sep.len())))
                        .min_by_key(|(at, _)| *at);
                    match found {
                        Some((at, len)) => {
                            result.push(rest[..at].to_owned());
                            rest = &rest[at + len..];
                        }
                        None => break,
                    }
                }
                result.push(rest.to_owned());
                result
            };
            let items: Vec<Value> = parts
                .into_iter()
                .filter(|part| !remove_empty || !part.is_empty())
                .map(s)
                .collect();
            Value::Array(PsArray::typed(items, string_type(cx)?))
        }
        ("tochararray", 0) => {
            let items: Vec<Value> = text
                .chars()
                .map(|c| Value::Char(num_traits::AsPrimitive::<u16>::as_(c as u32)))
                .collect();
            let element = cx.types().resolve("System.Char", &[], &[]);
            match element {
                Some(element) => Value::Array(PsArray::typed(items, element)),
                None => Value::array(items),
            }
        }
        ("equals", 1) | ("equals", 2) => {
            let other = arg_text(args, 0, cx)?;
            if args.len() == 2 {
                let comparison = cx.to_text(&arg(args, 1)).to_ascii_lowercase();
                if comparison.contains("ignorecase") {
                    return Ok(Some(Value::Bool(fold_case(text) == fold_case(&other))));
                }
            }
            Value::Bool(text == other)
        }
        ("compareto", 1) => {
            let other = arg_text(args, 0, cx)?;
            Value::Int32(match compare_text(text, &other, true) {
                Ordering::Less => -1,
                Ordering::Equal => 0,
                Ordering::Greater => 1,
            })
        }
        ("gethashcode", 0) => {
            let mut hash: i32 = 17;
            for c in text.chars() {
                hash = hash.wrapping_mul(31).wrapping_add(c as i32);
            }
            Value::Int32(hash)
        }
        ("normalize", _) => s(text.to_owned()),
        _ => return Ok(None),
    };
    Ok(Some(result))
}

/// Returns the string type.
fn string_type(cx: &mut dyn CallContext) -> Result<TypeRef, RuntimeError> {
    cx.types()
        .resolve("System.String", &[], &[])
        .ok_or_else(|| RuntimeError::dotnet_unavailable("System.String"))
}

/// Formats a number with a .NET format string.
pub(crate) fn number_to_string(value: &Value, format: &str) -> Result<String, RuntimeError> {
    let number = match value {
        Value::Single(v) => Num::Float(f64::from(*v), true),
        Value::Double(v) => Num::Float(*v, false),
        Value::Decimal(v) => Num::Dec(*v),
        Value::BigInt(v) => match v.to_string().parse::<i128>() {
            Ok(n) => Num::Int(n, 128, true),
            Err(_) => return Ok(v.to_string()),
        },
        other => {
            let n = int_of(other).unwrap_or(0);
            let (bits, signed) = match other {
                Value::SByte(_) => (8, true),
                Value::Byte(_) => (8, false),
                Value::Int16(_) => (16, true),
                Value::UInt16(_) => (16, false),
                Value::Int32(_) => (32, true),
                Value::UInt32(_) => (32, false),
                Value::Int64(_) => (64, true),
                _ => (64, false),
            };
            Num::Int(n, bits, signed)
        }
    };
    numfmt::format_number(format, number).map_err(|message| {
        RuntimeError::new("System.FormatException", message).with_id("FormatException")
    })
}

/// Compares the two values numerically.
fn compare_values(left: &Value, right: &Value) -> Option<Ordering> {
    match (int_of(left), int_of(right)) {
        (Some(a), Some(b)) => Some(a.cmp(&b)),
        _ => {
            let a = float_of(left)?;
            let b = float_of(right)?;
            a.partial_cmp(&b)
        }
    }
}

/// Returns the part of the date with the name.
fn date_part(date: PsDateTime, name: &str, cx: &mut dyn CallContext) -> Option<Value> {
    let civil = numfmt::civil_from_ticks(date.ticks);
    Some(match name {
        "year" => Value::Int32(civil.year),
        "month" => Value::Int32(num_traits::AsPrimitive::<i32>::as_(civil.month)),
        "day" => Value::Int32(num_traits::AsPrimitive::<i32>::as_(civil.day)),
        "hour" => Value::Int32(num_traits::AsPrimitive::<i32>::as_(civil.hour)),
        "minute" => Value::Int32(num_traits::AsPrimitive::<i32>::as_(civil.minute)),
        "second" => Value::Int32(num_traits::AsPrimitive::<i32>::as_(civil.second)),
        "millisecond" => Value::Int32(num_traits::AsPrimitive::<i32>::as_(
            civil.sub_ticks / 10_000,
        )),
        "ticks" => Value::Int64(date.ticks),
        "dayofyear" => Value::Int32(num_traits::AsPrimitive::<i32>::as_(civil.day_of_year)),
        "dayofweek" => {
            let enum_type = cx.types().resolve("System.DayOfWeek", &[], &[])?;
            Value::Enum(EnumValue {
                enum_type,
                value: i128::from(civil.weekday),
            })
        }
        "kind" => {
            let enum_type = cx.types().resolve("System.DateTimeKind", &[], &[])?;
            Value::Enum(EnumValue {
                enum_type,
                value: match date.kind() {
                    DateTimeKind::Unspecified => 0,
                    DateTimeKind::Utc => 1,
                    DateTimeKind::Local => 2,
                },
            })
        }
        "date" => Value::DateTime(PsDateTime::new(
            date.ticks - date.ticks.rem_euclid(numfmt::TICKS_PER_DAY),
            date.kind(),
        )),
        "timeofday" => Value::TimeSpan(PsTimeSpan::from_ticks(
            date.ticks.rem_euclid(numfmt::TICKS_PER_DAY),
        )),
        _ => return None,
    })
}

/// Adds the months to the date.
fn add_months(date: PsDateTime, months: i64) -> Option<PsDateTime> {
    let civil = numfmt::civil_from_ticks(date.ticks);
    let total = i64::from(civil.year) * 12 + i64::from(civil.month) - 1 + months;
    let year = i32::try_from(total.div_euclid(12)).ok()?;
    let month = num_traits::AsPrimitive::<u32>::as_(total.rem_euclid(12) + 1);
    let day = civil.day.min(numfmt::days_in_month(year, month));
    let ticks = numfmt::ticks_from_civil(
        year,
        month,
        day,
        civil.hour,
        civil.minute,
        civil.second,
        civil.sub_ticks,
    )?;
    Some(PsDateTime::new(ticks, date.kind()))
}

/// Invokes the method of the date.
fn date_method(
    date: PsDateTime,
    name: &str,
    args: &[Value],
    cx: &mut dyn CallContext,
) -> Result<Option<Value>, RuntimeError> {
    let lower = name.to_ascii_lowercase();
    let shift =
        |ticks: i64| -> Value { Value::DateTime(PsDateTime::new(date.ticks + ticks, date.kind())) };
    let result = match (lower.as_str(), args.len()) {
        ("adddays", 1) => shift(num_traits::AsPrimitive::<i64>::as_(
            (arg_double(args, 0, cx)? * numfmt::TICKS_PER_DAY as f64).round(),
        )),
        ("addhours", 1) => shift(num_traits::AsPrimitive::<i64>::as_(
            (arg_double(args, 0, cx)? * 3600.0 * TICKS_PER_SECOND as f64).round(),
        )),
        ("addminutes", 1) => shift(num_traits::AsPrimitive::<i64>::as_(
            (arg_double(args, 0, cx)? * 60.0 * TICKS_PER_SECOND as f64).round(),
        )),
        ("addseconds", 1) => shift(num_traits::AsPrimitive::<i64>::as_(
            (arg_double(args, 0, cx)? * TICKS_PER_SECOND as f64).round(),
        )),
        ("addmilliseconds", 1) => shift(num_traits::AsPrimitive::<i64>::as_(
            (arg_double(args, 0, cx)? * 10_000.0).round(),
        )),
        ("addticks", 1) => shift(arg_long(args, 0, cx)?),
        ("addmonths", 1) => match add_months(date, arg_long(args, 0, cx)?) {
            Some(result) => Value::DateTime(result),
            None => {
                return Err(call_error(
                    name,
                    1,
                    "The added or subtracted value results in an un-representable DateTime.",
                ));
            }
        },
        ("addyears", 1) => match add_months(date, arg_long(args, 0, cx)? * 12) {
            Some(result) => Value::DateTime(result),
            None => {
                return Err(call_error(
                    name,
                    1,
                    "The added or subtracted value results in an un-representable DateTime.",
                ));
            }
        },
        ("tostring", 0) => {
            s(numfmt::format_datetime("G", date.ticks, date.kind()).unwrap_or_default())
        }
        ("tostring", 1) | ("tostring", 2) => {
            let format = arg_text(args, 0, cx)?;
            match numfmt::format_datetime(&format, date.ticks, date.kind()) {
                Ok(text) => s(text),
                Err(message) => return Err(call_error(name, args.len(), &message)),
            }
        }
        ("toshortdatestring", 0) => {
            s(numfmt::format_datetime("d", date.ticks, date.kind()).unwrap_or_default())
        }
        ("tolongdatestring", 0) => {
            s(numfmt::format_datetime("D", date.ticks, date.kind()).unwrap_or_default())
        }
        ("toshorttimestring", 0) => {
            s(numfmt::format_datetime("t", date.ticks, date.kind()).unwrap_or_default())
        }
        ("tolongtimestring", 0) => {
            s(numfmt::format_datetime("T", date.ticks, date.kind()).unwrap_or_default())
        }
        ("touniversaltime", 0) => Value::DateTime(PsDateTime::new(date.ticks, DateTimeKind::Utc)),
        ("tolocaltime", 0) => Value::DateTime(PsDateTime::new(date.ticks, DateTimeKind::Local)),
        ("subtract", 1) => match &arg(args, 0) {
            Value::DateTime(other) => {
                Value::TimeSpan(PsTimeSpan::from_ticks(date.ticks - other.ticks))
            }
            Value::TimeSpan(span) => shift(-span.ticks),
            _ => return Err(no_overload(name, 1)),
        },
        ("add", 1) => match &arg(args, 0) {
            Value::TimeSpan(span) => shift(span.ticks),
            _ => return Err(no_overload(name, 1)),
        },
        ("compareto", 1) => match &arg(args, 0) {
            Value::DateTime(other) => Value::Int32(match date.ticks.cmp(&other.ticks) {
                Ordering::Less => -1,
                Ordering::Equal => 0,
                Ordering::Greater => 1,
            }),
            _ => return Err(no_overload(name, 1)),
        },
        ("equals", 1) => Value::Bool(
            matches!(&arg(args, 0), Value::DateTime(other) if other.ticks == date.ticks),
        ),
        ("gethashcode", 0) => Value::Int32(num_traits::AsPrimitive::<i32>::as_(
            date.ticks ^ (date.ticks >> 32),
        )),
        _ => return Ok(None),
    };
    Ok(Some(result))
}

/// Returns the part of the time span with the name.
fn span_part(span: PsTimeSpan, name: &str) -> Option<Value> {
    let ticks = i128::from(span.ticks);
    let per_day = i128::from(numfmt::TICKS_PER_DAY);
    let per_second = i128::from(TICKS_PER_SECOND);
    Some(match name {
        "days" => Value::Int32(num_traits::AsPrimitive::<i32>::as_(ticks / per_day)),
        "hours" => Value::Int32(((ticks / (per_second * 3600)) % 24) as i32),
        "minutes" => Value::Int32(((ticks / (per_second * 60)) % 60) as i32),
        "seconds" => Value::Int32(((ticks / per_second) % 60) as i32),
        "milliseconds" => Value::Int32(((ticks / 10_000) % 1000) as i32),
        "ticks" => Value::Int64(span.ticks),
        "totaldays" => Value::Double(ticks as f64 / per_day as f64),
        "totalhours" => Value::Double(ticks as f64 / (per_second * 3600) as f64),
        "totalminutes" => Value::Double(ticks as f64 / (per_second * 60) as f64),
        "totalseconds" => Value::Double(ticks as f64 / per_second as f64),
        "totalmilliseconds" => Value::Double(ticks as f64 / 10_000.0),
        _ => return None,
    })
}

/// Invokes the method of the time span.
fn span_method(
    span: PsTimeSpan,
    name: &str,
    args: &[Value],
    cx: &mut dyn CallContext,
) -> Result<Option<Value>, RuntimeError> {
    let lower = name.to_ascii_lowercase();
    let result = match (lower.as_str(), args.len()) {
        ("tostring", 0) => s(numfmt::timespan_text(span.ticks)),
        ("tostring", 1) => {
            let format = arg_text(args, 0, cx)?;
            match numfmt::format_timespan(&format, span.ticks) {
                Ok(text) => s(text),
                Err(message) => return Err(call_error(name, 1, &message)),
            }
        }
        ("add", 1) | ("subtract", 1) => match &arg(args, 0) {
            Value::TimeSpan(other) => {
                let ticks = if lower == "add" {
                    span.ticks.checked_add(other.ticks)
                } else {
                    span.ticks.checked_sub(other.ticks)
                };
                match ticks {
                    Some(ticks) => Value::TimeSpan(PsTimeSpan::from_ticks(ticks)),
                    None => {
                        return Err(call_error(
                            name,
                            1,
                            "The TimeSpan could not be added or subtracted because the result is too large.",
                        ));
                    }
                }
            }
            _ => return Err(no_overload(name, 1)),
        },
        ("negate", 0) => Value::TimeSpan(PsTimeSpan::from_ticks(-span.ticks)),
        ("duration", 0) => Value::TimeSpan(PsTimeSpan::from_ticks(span.ticks.abs())),
        ("compareto", 1) => match &arg(args, 0) {
            Value::TimeSpan(other) => Value::Int32(match span.ticks.cmp(&other.ticks) {
                Ordering::Less => -1,
                Ordering::Equal => 0,
                Ordering::Greater => 1,
            }),
            _ => return Err(no_overload(name, 1)),
        },
        ("equals", 1) => Value::Bool(
            matches!(&arg(args, 0), Value::TimeSpan(other) if other.ticks == span.ticks),
        ),
        ("gethashcode", 0) => Value::Int32(num_traits::AsPrimitive::<i32>::as_(
            span.ticks ^ (span.ticks >> 32),
        )),
        _ => return Ok(None),
    };
    Ok(Some(result))
}

/// Returns the current local date and time.
fn local_now() -> PsDateTime {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let mut date = PsDateTime::from_unix(
        num_traits::AsPrimitive::<i64>::as_(now.as_secs()),
        now.subsec_nanos(),
    );
    date.kind = crate::value::DateTimeKindOrd(DateTimeKind::Local);
    date
}

mod type_members;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
