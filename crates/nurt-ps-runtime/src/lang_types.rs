// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-runtime::lang_types
// Responsibility:   Types of the language: primitives, arrays, hashtables, script blocks, exceptions.
// Dependencies:     nurt_ps_syntax, rust_decimal
// Author:           Danaco Official
// Version:          0.1.9, 2026-12-08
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
    fn name(&self) -> &str {
        "nurt-ps-runtime"
    }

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

fn no_overload(name: &str, argc: usize) -> RuntimeError {
    RuntimeError::new(
        "System.Management.Automation.MethodException",
        format!("Cannot find an overload for \"{name}\" and the argument count: \"{argc}\"."),
    )
    .with_id("MethodCountCouldNotFindBest")
    .with_category(ErrorCategory::NotSpecified)
}

fn call_error(name: &str, argc: usize, message: &str) -> RuntimeError {
    RuntimeError::new(
        "System.Management.Automation.MethodInvocationException",
        format!("Exception calling \"{name}\" with \"{argc}\" argument(s): \"{message}\""),
    )
    .with_id("DotNetMethodException")
    .with_category(ErrorCategory::NotSpecified)
}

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

fn arg_long(args: &[Value], index: usize, cx: &mut dyn CallContext) -> Result<i64, RuntimeError> {
    match args.get(index) {
        Some(value) => match cx.convert_to(value, "long")? {
            Value::Int64(n) => Ok(n),
            _ => Ok(0),
        },
        None => Err(no_overload("", args.len())),
    }
}

fn arg_double(args: &[Value], index: usize, cx: &mut dyn CallContext) -> Result<f64, RuntimeError> {
    match args.get(index) {
        Some(value) => match cx.convert_to(value, "double")? {
            Value::Double(n) => Ok(n),
            _ => Ok(0.0),
        },
        None => Err(no_overload("", args.len())),
    }
}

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

fn s(text: String) -> Value {
    Value::String(Arc::from(text))
}

fn chars_to_string(chars: &[char]) -> String {
    chars.iter().collect()
}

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

fn numeric_limits(prim: Prim, name: &str) -> Option<Value> {
    let lower = name.to_ascii_lowercase();
    let range = match prim {
        Prim::SByte => (i128::from(i8::MIN), i128::from(i8::MAX)),
        Prim::Byte => (0, i128::from(u8::MAX)),
        Prim::Int16 => (i128::from(i16::MIN), i128::from(i16::MAX)),
        Prim::UInt16 => (0, i128::from(u16::MAX)),
        Prim::Int32 => (i128::from(i32::MIN), i128::from(i32::MAX)),
        Prim::UInt32 => (0, i128::from(u32::MAX)),
        Prim::Int64 => (i128::from(i64::MIN), i128::from(i64::MAX)),
        Prim::UInt64 => (0, i128::from(u64::MAX)),
        Prim::Double => {
            return match lower.as_str() {
                "maxvalue" => Some(Value::Double(f64::MAX)),
                "minvalue" => Some(Value::Double(f64::MIN)),
                "epsilon" => Some(Value::Double(f64::from_bits(1))),
                "nan" => Some(Value::Double(f64::NAN)),
                "positiveinfinity" => Some(Value::Double(f64::INFINITY)),
                "negativeinfinity" => Some(Value::Double(f64::NEG_INFINITY)),
                _ => None,
            };
        }
        Prim::Single => {
            return match lower.as_str() {
                "maxvalue" => Some(Value::Single(f32::MAX)),
                "minvalue" => Some(Value::Single(f32::MIN)),
                "nan" => Some(Value::Single(f32::NAN)),
                _ => None,
            };
        }
        Prim::Decimal => {
            return match lower.as_str() {
                "maxvalue" => Some(Value::Decimal(rust_decimal::Decimal::MAX)),
                "minvalue" => Some(Value::Decimal(rust_decimal::Decimal::MIN)),
                "zero" => Some(Value::Decimal(rust_decimal::Decimal::ZERO)),
                "one" => Some(Value::Decimal(rust_decimal::Decimal::ONE)),
                _ => None,
            };
        }
        Prim::Char => {
            return match lower.as_str() {
                "maxvalue" => Some(Value::Char(0xFFFF)),
                "minvalue" => Some(Value::Char(0)),
                _ => None,
            };
        }
        Prim::DateTime => {
            return match lower.as_str() {
                "minvalue" => Some(Value::DateTime(PsDateTime::new(
                    0,
                    DateTimeKind::Unspecified,
                ))),
                "maxvalue" => Some(Value::DateTime(PsDateTime::new(
                    3_155_378_975_999_999_999,
                    DateTimeKind::Unspecified,
                ))),
                _ => None,
            };
        }
        Prim::TimeSpan => {
            return match lower.as_str() {
                "zero" => Some(Value::TimeSpan(PsTimeSpan::from_ticks(0))),
                "maxvalue" => Some(Value::TimeSpan(PsTimeSpan::from_ticks(i64::MAX))),
                "minvalue" => Some(Value::TimeSpan(PsTimeSpan::from_ticks(i64::MIN))),
                _ => None,
            };
        }
        _ => return None,
    };
    match lower.as_str() {
        "maxvalue" => Some(prim.make_int(range.1)),
        "minvalue" => Some(prim.make_int(range.0)),
        _ => None,
    }
}

impl LangType {
    fn prim(&self) -> Option<Prim> {
        match &self.which {
            LangKind::Primitive(prim) => Some(*prim),
            _ => None,
        }
    }

    fn static_prim(
        &self,
        prim: Prim,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        let lower = name.to_ascii_lowercase();
        if prim == Prim::Str {
            return Ok(Some(match (lower.as_str(), args.len()) {
                ("isnullorempty", 1) => Value::Bool(match &arg(args, 0) {
                    Value::Null | Value::AutomationNull => true,
                    Value::String(text) => text.is_empty(),
                    _ => false,
                }),
                ("isnullorwhitespace", 1) => Value::Bool(match &arg(args, 0) {
                    Value::Null | Value::AutomationNull => true,
                    Value::String(text) => text.trim().is_empty(),
                    _ => false,
                }),
                ("join", _) if !args.is_empty() => {
                    let separator = cx.to_text(&arg(args, 0));
                    let mut parts = Vec::new();
                    let rest: Vec<Value> = if args.len() == 2 {
                        match &arg(args, 1) {
                            Value::Array(array) => array.to_vec(),
                            other => match other {
                                Value::Instance(instance) => instance
                                    .enumerate(cx)
                                    .unwrap_or_else(|| vec![other.clone()]),
                                _ => vec![other.clone()],
                            },
                        }
                    } else {
                        args.get(1..).unwrap_or_default().to_vec()
                    };
                    for item in &rest {
                        parts.push(cx.to_text(item));
                    }
                    s(parts.join(&separator))
                }
                ("concat", _) => {
                    let mut result = String::new();
                    for arg in args {
                        result.push_str(&cx.to_text(arg));
                    }
                    s(result)
                }
                ("format", _) if !args.is_empty() => {
                    let format = cx.to_text(&arg(args, 0));
                    let rest: Vec<Value> = if args.len() == 2 {
                        match &arg(args, 1) {
                            Value::Array(array) => array.to_vec(),
                            other => vec![other.clone()],
                        }
                    } else {
                        args.get(1..).unwrap_or_default().to_vec()
                    };
                    let text = crate::operators::format_string(&format, &rest, cx)?;
                    s(text)
                }
                ("compare", 2) | ("compare", 3) => {
                    let a = cx.to_text(&arg(args, 0));
                    let b = cx.to_text(&arg(args, 1));
                    let ignore = args.len() == 3 && cx.to_bool(&arg(args, 2));
                    Value::Int32(match compare_text(&a, &b, !ignore) {
                        Ordering::Less => -1,
                        Ordering::Equal => 0,
                        Ordering::Greater => 1,
                    })
                }
                ("equals", 2) => {
                    Value::Bool(cx.to_text(&arg(args, 0)) == cx.to_text(&arg(args, 1)))
                }
                ("copy", 1) => s(cx.to_text(&arg(args, 0))),
                _ => return Ok(None),
            }));
        }
        if prim == Prim::Char {
            let c = args
                .first()
                .map(|v| char_list(v, cx).first().copied().unwrap_or('\0'));
            return Ok(Some(match (lower.as_str(), c) {
                ("isdigit", Some(c)) => Value::Bool(
                    c.is_ascii_digit()
                        || (c.is_numeric() && c.is_alphanumeric() && !c.is_alphabetic()),
                ),
                ("isletter", Some(c)) => Value::Bool(c.is_alphabetic()),
                ("isletterordigit", Some(c)) => Value::Bool(c.is_alphanumeric()),
                ("iswhitespace", Some(c)) => Value::Bool(c.is_whitespace()),
                ("isupper", Some(c)) => Value::Bool(c.is_uppercase()),
                ("islower", Some(c)) => Value::Bool(c.is_lowercase()),
                ("ispunctuation", Some(c)) => Value::Bool(c.is_ascii_punctuation()),
                ("toupper", Some(c)) => Value::Char(num_traits::AsPrimitive::<u16>::as_(
                    c.to_uppercase().next().unwrap_or(c) as u32,
                )),
                ("tolower", Some(c)) => Value::Char(num_traits::AsPrimitive::<u16>::as_(
                    c.to_lowercase().next().unwrap_or(c) as u32,
                )),
                _ => return Ok(None),
            }));
        }
        if prim == Prim::DateTime {
            return Ok(Some(match (lower.as_str(), args.len()) {
                ("now", 0) => Value::DateTime(local_now()),
                ("utcnow", 0) => {
                    Value::DateTime(PsDateTime::new(local_now().ticks, DateTimeKind::Utc))
                }
                ("today", 0) => {
                    let now = local_now();
                    Value::DateTime(PsDateTime::new(
                        now.ticks - now.ticks.rem_euclid(numfmt::TICKS_PER_DAY),
                        DateTimeKind::Local,
                    ))
                }
                ("parse", 1) | ("parse", 2) => {
                    let text = cx.to_text(&arg(args, 0));
                    match parse_datetime_text(&text) {
                        Some(date) => Value::DateTime(date),
                        None => {
                            return Err(call_error(
                                name,
                                args.len(),
                                &format!("String '{text}' was not recognized as a valid DateTime."),
                            ));
                        }
                    }
                }
                ("daysinmonth", 2) => {
                    let year = num_traits::AsPrimitive::<i32>::as_(arg_long(args, 0, cx)?);
                    let month = num_traits::AsPrimitive::<u32>::as_(arg_long(args, 1, cx)?);
                    if !(1..=12).contains(&month) {
                        return Err(call_error(
                            name,
                            2,
                            "Year, Month, and Day parameters describe an un-representable DateTime.",
                        ));
                    }
                    Value::Int32(num_traits::AsPrimitive::<i32>::as_(numfmt::days_in_month(
                        year, month,
                    )))
                }
                ("isleapyear", 1) => {
                    Value::Bool(numfmt::is_leap_year(num_traits::AsPrimitive::<i32>::as_(
                        arg_long(args, 0, cx)?,
                    )))
                }
                _ => return Ok(None),
            }));
        }
        if prim == Prim::TimeSpan {
            let unit = |factor: f64, cx: &mut dyn CallContext| -> Result<Value, RuntimeError> {
                let amount = arg_double(args, 0, cx)?;
                Ok(Value::TimeSpan(PsTimeSpan::from_ticks(
                    num_traits::AsPrimitive::<i64>::as_((amount * factor).round()),
                )))
            };
            return Ok(Some(match (lower.as_str(), args.len()) {
                ("fromdays", 1) => unit(numfmt::TICKS_PER_DAY as f64, cx)?,
                ("fromhours", 1) => unit(3600.0 * TICKS_PER_SECOND as f64, cx)?,
                ("fromminutes", 1) => unit(60.0 * TICKS_PER_SECOND as f64, cx)?,
                ("fromseconds", 1) => unit(TICKS_PER_SECOND as f64, cx)?,
                ("frommilliseconds", 1) => unit(10_000.0, cx)?,
                ("fromticks", 1) => Value::TimeSpan(PsTimeSpan::from_ticks(arg_long(args, 0, cx)?)),
                ("parse", 1) => {
                    let text = cx.to_text(&arg(args, 0));
                    match parse_timespan_text(&text) {
                        Some(span) => Value::TimeSpan(span),
                        None => {
                            return Err(call_error(
                                name,
                                1,
                                &format!("String '{text}' was not recognized as a valid TimeSpan."),
                            ));
                        }
                    }
                }
                _ => return Ok(None),
            }));
        }
        if prim == Prim::Bool && lower == "parse" && args.len() == 1 {
            let text = cx.to_text(&arg(args, 0));
            return match text.trim().to_ascii_lowercase().as_str() {
                "true" => Ok(Some(Value::Bool(true))),
                "false" => Ok(Some(Value::Bool(false))),
                _ => Err(call_error(
                    name,
                    1,
                    &format!("String '{text}' was not recognized as a valid Boolean."),
                )),
            };
        }
        if prim.is_numeric() {
            match (lower.as_str(), args.len()) {
                ("parse", 1) | ("parse", 2) => {
                    let text = cx.to_text(&arg(args, 0));
                    let parsed = parse_number_text(&text);
                    return match parsed {
                        Some(_) => Ok(Some(cx.convert_to(&Value::from(text), prim.full_name())?)),
                        None => Err(call_error(
                            name,
                            args.len(),
                            &format!("The input string '{text}' was not in a correct format."),
                        )),
                    };
                }
                ("tryparse", 2) | ("tryparse", 3) => {
                    let text = cx.to_text(&arg(args, 0));
                    let target = args.last();
                    let converted = parse_number_text(&text)
                        .and_then(|_| cx.convert_to(&Value::from(text), prim.full_name()).ok());
                    return match (converted, target) {
                        (Some(value), Some(Value::Reference(reference))) => {
                            *reference.cell.write() = value;
                            Ok(Some(Value::Bool(true)))
                        }
                        (None, Some(Value::Reference(reference))) => {
                            *reference.cell.write() = cx
                                .convert_to(&Value::Int32(0), prim.full_name())
                                .unwrap_or(Value::Int32(0));
                            Ok(Some(Value::Bool(false)))
                        }
                        _ => Ok(Some(Value::Bool(false))),
                    };
                }
                ("isnan", 1) => {
                    return Ok(Some(Value::Bool(
                        float_of(&arg(args, 0)).is_some_and(f64::is_nan),
                    )));
                }
                ("isinfinity", 1) => {
                    return Ok(Some(Value::Bool(
                        float_of(&arg(args, 0)).is_some_and(f64::is_infinite),
                    )));
                }
                ("isnegative", 1) => {
                    return Ok(Some(Value::Bool(
                        float_of(&arg(args, 0)).is_some_and(|f| f < 0.0),
                    )));
                }
                _ => {}
            }
        }
        Ok(None)
    }
}

impl PsType for LangType {
    fn full_name(&self) -> &str {
        &self.name
    }

    fn kind(&self) -> TypeKind {
        self.kind
    }

    fn base_type(&self) -> Option<TypeRef> {
        let base = self.base?;
        let registry = self.types.as_ref()?;
        registry.resolve(base, &[], &[])
    }

    fn element_type(&self) -> Option<TypeRef> {
        match &self.which {
            LangKind::Array { element, .. } => Some(element.clone()),
            _ => None,
        }
    }

    fn is_instance(&self, value: &Value) -> bool {
        match &self.which {
            LangKind::Primitive(Prim::Object) => !value.is_null(),
            LangKind::PsObject => !value.is_null(),
            LangKind::ArrayBase => matches!(value, Value::Array(_)),
            LangKind::Array { element, .. } => match value {
                Value::Array(array) => match &array.element_type {
                    Some(actual) => actual.full_name() == element.full_name(),
                    None => element.full_name() == "System.Object",
                },
                _ => false,
            },
            LangKind::Exception => match value {
                Value::Instance(instance) => {
                    let mut current = Some(instance.ps_type());
                    while let Some(ty) = current {
                        if exception_is_a(ty.full_name(), &self.name) {
                            return true;
                        }
                        current = ty.base_type();
                    }
                    false
                }
                _ => false,
            },
            _ => {
                let target = fold_case(&self.name);
                match value {
                    Value::Instance(instance) => {
                        let mut current = Some(instance.ps_type());
                        while let Some(ty) = current {
                            if fold_case(ty.full_name()) == target {
                                return true;
                            }
                            current = ty.base_type();
                        }
                        false
                    }
                    other => other
                        .type_name()
                        .is_some_and(|name| fold_case(&name) == target),
                }
            }
        }
    }

    fn construct(&self, args: &[Value], cx: &mut dyn CallContext) -> Result<Value, RuntimeError> {
        match &self.which {
            LangKind::Primitive(Prim::Str) => match args {
                [] => Ok(Value::from("")),
                [Value::Array(array)] => {
                    let chars: Vec<char> = array
                        .to_vec()
                        .iter()
                        .flat_map(|v| char_list(v, cx))
                        .collect();
                    Ok(s(chars_to_string(&chars)))
                }
                [c, count] => {
                    let ch = char_list(c, cx).first().copied().unwrap_or(' ');
                    let n = num_traits::AsPrimitive::<usize>::as_(arg_long(std::slice::from_ref(count), 0, cx)?.max(0));
                    Ok(s(std::iter::repeat_n(ch, n).collect()))
                }
                _ => Err(no_overload("new", args.len())),
            },
            LangKind::Primitive(Prim::Object) => Ok(Value::Object(Arc::new(
                crate::psobject::PsObject::wrap(Value::Null, vec!["System.Object".to_owned()]),
            ))),
            LangKind::Primitive(Prim::DateTime) => match args.len() {
                1 => match cx.convert_to(&arg(args, 0), "long") {
                    Ok(Value::Int64(ticks)) => Ok(Value::DateTime(PsDateTime::new(ticks, DateTimeKind::Unspecified))),
                    _ => Err(no_overload("new", 1)),
                },
                3..=7 => {
                    let mut parts = [0i64; 7];
                    for (index, slot) in parts.iter_mut().take(args.len()).enumerate() {
                        *slot = arg_long(args, index, cx)?;
                    }
                    let ticks = numfmt::ticks_from_civil(
                        num_traits::AsPrimitive::<i32>::as_(parts[0]),
                        num_traits::AsPrimitive::<u32>::as_(parts[1]),
                        num_traits::AsPrimitive::<u32>::as_(parts[2]),
                        num_traits::AsPrimitive::<u32>::as_(parts[3]),
                        num_traits::AsPrimitive::<u32>::as_(parts[4]),
                        num_traits::AsPrimitive::<u32>::as_(parts[5]),
                        num_traits::AsPrimitive::<u32>::as_(parts[6] * 10_000),
                    );
                    match ticks {
                        Some(ticks) => Ok(Value::DateTime(PsDateTime::new(ticks, DateTimeKind::Unspecified))),
                        None => Err(call_error(
                            "new",
                            args.len(),
                            "Year, Month, and Day parameters describe an un-representable DateTime.",
                        )),
                    }
                }
                _ => Err(no_overload("new", args.len())),
            },
            LangKind::Primitive(Prim::TimeSpan) => match args.len() {
                0 => Ok(Value::TimeSpan(PsTimeSpan::from_ticks(0))),
                1 => Ok(Value::TimeSpan(PsTimeSpan::from_ticks(arg_long(args, 0, cx)?))),
                3..=5 => {
                    let mut parts = [0i64; 5];
                    let offset = if args.len() == 3 { 1 } else { 0 };
                    for (index, slot) in parts
                        .iter_mut()
                        .skip(offset)
                        .take(args.len())
                        .enumerate()
                    {
                        *slot = arg_long(args, index, cx)?;
                    }
                    let ticks = parts[0] * numfmt::TICKS_PER_DAY
                        + parts[1] * 3600 * TICKS_PER_SECOND
                        + parts[2] * 60 * TICKS_PER_SECOND
                        + parts[3] * TICKS_PER_SECOND
                        + parts[4] * 10_000;
                    Ok(Value::TimeSpan(PsTimeSpan::from_ticks(ticks)))
                }
                _ => Err(no_overload("new", args.len())),
            },
            LangKind::Hashtable { ordered } => {
                let table = crate::value::PsHashtable::new(*ordered);
                if let Some(Value::Hashtable(source)) = args.first() {
                    for (key, value) in source.entries() {
                        table.insert(key, value);
                    }
                }
                Ok(Value::Hashtable(table))
            }
            LangKind::CustomObject => Ok(Value::Object(Arc::new(crate::psobject::PsObject::custom()))),
            LangKind::PsObject => match args.first() {
                Some(value) => cx.convert_to(value, "System.Management.Automation.PSObject"),
                None => Ok(Value::Object(Arc::new(crate::psobject::PsObject::custom()))),
            },
            LangKind::Array { element, .. } => {
                let count = num_traits::AsPrimitive::<usize>::as_(arg_long(args, 0, cx)?.max(0));
                let default = match element.full_name() {
                    "System.String" => Value::Null,
                    other => match prim_of(other) {
                        Some(prim) if prim.is_numeric() => {
                            cx.convert_to(&Value::Int32(0), other).unwrap_or(Value::Null)
                        }
                        Some(Prim::Bool) => Value::Bool(false),
                        _ => Value::Null,
                    },
                };
                Ok(Value::Array(PsArray::typed(vec![default; count], element.clone())))
            }
            LangKind::Exception => {
                let message = match args.first() {
                    Some(value) => cx.to_text(value),
                    None => format!("Exception of type '{}' was thrown.", self.name),
                };
                let error = RuntimeError::new(self.name.clone(), message);
                Ok(crate::errors::exception_value(&error))
            }
            LangKind::Primitive(Prim::Decimal)
            | LangKind::Primitive(Prim::Double)
            | LangKind::Primitive(Prim::Int32)
            | LangKind::Primitive(Prim::Int64)
                if args.is_empty() =>
            {
                cx.convert_to(&Value::Int32(0), &self.name)
            }
            LangKind::Primitive(prim) if prim.is_numeric() && args.len() == 1 => {
                cx.convert_to(&arg(args, 0), &self.name)
            }
            _ => Err(RuntimeError::new(
                "System.Management.Automation.MethodException",
                format!(
                    "A constructor was not found. Cannot find an appropriate constructor for type {}.",
                    self.name
                ),
            )
            .with_id("CannotFindAppropriateCtor")),
        }
    }

    fn get_static(
        &self,
        name: &str,
        cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        let lower = name.to_ascii_lowercase();
        match &self.which {
            LangKind::Primitive(Prim::Str) if lower == "empty" => Ok(Some(Value::from(""))),
            LangKind::Primitive(prim) => Ok(numeric_limits(*prim, name)),
            LangKind::EnumType(values) => {
                for (entry, number) in *values {
                    if entry.eq_ignore_ascii_case(name) {
                        let enum_type = cx
                            .types()
                            .resolve(&self.name, &[], &[])
                            .ok_or_else(|| RuntimeError::dotnet_unavailable(&self.name))?;
                        return Ok(Some(Value::Enum(EnumValue {
                            enum_type,
                            value: *number,
                        })));
                    }
                }
                Ok(None)
            }
            LangKind::Array { .. } | LangKind::ArrayBase if lower == "empty" => {
                Ok(Some(Value::array(Vec::new())))
            }
            _ => Ok(None),
        }
    }

    fn invoke_static(
        &self,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        let lower = name.to_ascii_lowercase();
        match &self.which {
            LangKind::Primitive(prim) => self.static_prim(*prim, name, args, cx),
            LangKind::ScriptBlock if lower == "create" && args.len() == 1 => {
                let text = cx.to_text(&arg(args, 0));
                Ok(Some(cx.convert_to(&Value::from(text), "scriptblock")?))
            }
            LangKind::ArrayBase | LangKind::Array { .. } => match (lower.as_str(), args.len()) {
                ("indexof", 2) => {
                    if let Value::Array(array) = &arg(args, 0) {
                        for (index, item) in array.to_vec().iter().enumerate() {
                            if cx.equals(item, &arg(args, 1), false) {
                                return Ok(Some(Value::Int32(
                                    num_traits::AsPrimitive::<i32>::as_(index),
                                )));
                            }
                        }
                    }
                    Ok(Some(Value::Int32(-1)))
                }
                ("reverse", 1) => {
                    if let Value::Array(array) = &arg(args, 0) {
                        array.items.write().reverse();
                    }
                    Ok(Some(Value::AutomationNull))
                }
                ("sort", 1) => {
                    if let Value::Array(array) = &arg(args, 0) {
                        let mut items = array.to_vec();
                        let mut failure: Option<RuntimeError> = None;
                        items.sort_by(|a, b| match cx.compare(a, b, false) {
                            Ok(order) => order,
                            Err(error) => {
                                failure.get_or_insert(error);
                                Ordering::Equal
                            }
                        });
                        if let Some(error) = failure {
                            return Err(error);
                        }
                        *array.items.write() = items;
                    }
                    Ok(Some(Value::AutomationNull))
                }
                _ => Ok(None),
            },
            LangKind::Exception if lower == "new" => Ok(Some(self.construct(args, cx)?)),
            _ => Ok(None),
        }
    }

    fn get_instance_property(
        &self,
        target: &Value,
        name: &str,
        cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        let lower = name.to_ascii_lowercase();
        match (&self.which, target) {
            (LangKind::Primitive(Prim::Str), Value::String(text)) => Ok(match lower.as_str() {
                "length" => Some(Value::Int32(num_traits::AsPrimitive::<i32>::as_(
                    text.chars().count(),
                ))),
                _ => None,
            }),
            (LangKind::Primitive(Prim::DateTime), Value::DateTime(date)) => {
                Ok(date_part(*date, &lower, cx))
            }
            (LangKind::Primitive(Prim::TimeSpan), Value::TimeSpan(span)) => {
                Ok(span_part(*span, &lower))
            }
            (LangKind::Primitive(Prim::Char), Value::Char(_)) => Ok(None),
            (LangKind::Primitive(Prim::Switch), Value::Switch(flag)) => Ok(match lower.as_str() {
                "ispresent" => Some(Value::Bool(*flag)),
                _ => None,
            }),
            (LangKind::Array { .. } | LangKind::ArrayBase, Value::Array(array)) => {
                Ok(match lower.as_str() {
                    "length" | "count" | "longlength" => Some(Value::Int32(
                        num_traits::AsPrimitive::<i32>::as_(array.len()),
                    )),
                    "rank" => Some(Value::Int32(1)),
                    "isfixedsize" => Some(Value::Bool(true)),
                    "isreadonly" => Some(Value::Bool(false)),
                    "issynchronized" => Some(Value::Bool(false)),
                    "syncroot" => Some(target.clone()),
                    _ => None,
                })
            }
            (LangKind::Hashtable { .. }, Value::Hashtable(table)) => Ok(match lower.as_str() {
                "count" => Some(Value::Int32(num_traits::AsPrimitive::<i32>::as_(
                    table.len(),
                ))),
                "keys" => Some(Value::array(
                    table.entries().into_iter().map(|(k, _)| k).collect(),
                )),
                "values" => Some(Value::array(
                    table.entries().into_iter().map(|(_, v)| v).collect(),
                )),
                "isreadonly" | "isfixedsize" | "issynchronized" => Some(Value::Bool(false)),
                "syncroot" => Some(target.clone()),
                _ => None,
            }),
            (LangKind::Reference, Value::Reference(reference)) => Ok(match lower.as_str() {
                "value" => Some(reference.cell.read().clone()),
                _ => None,
            }),
            (LangKind::ScriptBlock, Value::ScriptBlock(block)) => Ok(match lower.as_str() {
                "file" => Some(match &block.file {
                    Some(file) => Value::from(file.to_string_lossy().into_owned()),
                    None => Value::Null,
                }),
                "isfilter" => Some(Value::Bool(block.is_filter)),
                _ => None,
            }),
            _ => Ok(None),
        }
    }

    fn set_instance_property(
        &self,
        target: &Value,
        name: &str,
        value: Value,
        _cx: &mut dyn CallContext,
    ) -> Result<bool, RuntimeError> {
        match (&self.which, target) {
            (LangKind::Reference, Value::Reference(reference))
                if name.eq_ignore_ascii_case("value") =>
            {
                *reference.cell.write() = value;
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    fn invoke_instance_method(
        &self,
        target: &Value,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        let lower = name.to_ascii_lowercase();
        match (&self.which, target) {
            (LangKind::Primitive(Prim::Str), Value::String(text)) => {
                string_method(text, name, args, cx)
            }
            (LangKind::Primitive(Prim::DateTime), Value::DateTime(date)) => {
                date_method(*date, name, args, cx)
            }
            (LangKind::Primitive(Prim::TimeSpan), Value::TimeSpan(span)) => {
                span_method(*span, name, args, cx)
            }
            (LangKind::Primitive(Prim::Bool), Value::Bool(flag)) => Ok(match lower.as_str() {
                "tostring" => Some(Value::from(if *flag { "True" } else { "False" })),
                "equals" if args.len() == 1 => Some(Value::Bool(
                    matches!(&arg(args, 0), Value::Bool(other) if other == flag),
                )),
                _ => None,
            }),
            (LangKind::Primitive(Prim::Switch), Value::Switch(flag)) => Ok(match lower.as_str() {
                "tobool" => Some(Value::Bool(*flag)),
                "tostring" => Some(Value::from(if *flag { "True" } else { "False" })),
                _ => None,
            }),
            (LangKind::Primitive(Prim::Char), Value::Char(c)) => Ok(match lower.as_str() {
                "tostring" => Some(s(cx.to_text(target))),
                "equals" if args.len() == 1 => Some(Value::Bool(
                    matches!(&arg(args, 0), Value::Char(other) if other == c),
                )),
                "compareto" if args.len() == 1 => match &arg(args, 0) {
                    Value::Char(other) => Some(Value::Int32(match c.cmp(other) {
                        Ordering::Less => -1,
                        Ordering::Equal => 0,
                        Ordering::Greater => 1,
                    })),
                    _ => None,
                },
                _ => None,
            }),
            (LangKind::Primitive(prim), number) if prim.is_numeric() => {
                match (lower.as_str(), args.len()) {
                    ("tostring", 0) => Ok(Some(s(cx.to_text(number)))),
                    ("tostring", 1) | ("tostring", 2) => {
                        let format = arg_text(args, 0, cx)?;
                        match number_to_string(number, &format) {
                            Ok(text) => Ok(Some(s(text))),
                            Err(error) => Err(call_error(name, args.len(), &error.message)),
                        }
                    }
                    ("equals", 1) => Ok(Some(Value::Bool(cx.equals(number, &arg(args, 0), false)))),
                    ("compareto", 1) => match compare_values(number, &arg(args, 0)) {
                        Some(order) => Ok(Some(Value::Int32(match order {
                            Ordering::Less => -1,
                            Ordering::Equal => 0,
                            Ordering::Greater => 1,
                        }))),
                        None => Err(call_error(name, 1, "Object must be of the same type.")),
                    },
                    ("gethashcode", 0) => Ok(Some(Value::Int32(
                        num_traits::AsPrimitive::<i32>::as_(int_of(number).unwrap_or(0)),
                    ))),
                    _ => Ok(None),
                }
            }
            (LangKind::Array { .. } | LangKind::ArrayBase, Value::Array(array)) => {
                match (lower.as_str(), args.len()) {
                    ("getvalue", 1) => {
                        let index = arg_long(args, 0, cx)?;
                        let items = array.items.read();
                        match usize::try_from(index).ok().and_then(|i| items.get(i)) {
                            Some(item) => Ok(Some(item.clone())),
                            None => Err(call_error(
                                name,
                                1,
                                "Index was outside the bounds of the array.",
                            )),
                        }
                    }
                    ("setvalue", 2) => {
                        let index = arg_long(args, 1, cx)?;
                        let mut items = array.items.write();
                        match usize::try_from(index).ok().filter(|i| *i < items.len()) {
                            Some(i) => {
                                if let Some(slot) = items.get_mut(i) {
                                    *slot = arg(args, 0);
                                }
                                Ok(Some(Value::AutomationNull))
                            }
                            None => Err(call_error(
                                name,
                                2,
                                "Index was outside the bounds of the array.",
                            )),
                        }
                    }
                    ("clone", 0) => Ok(Some(Value::Array(PsArray {
                        items: Arc::new(parking_lot::RwLock::new(array.to_vec())),
                        element_type: array.element_type.clone(),
                    }))),
                    ("contains", 1) => {
                        for item in array.to_vec() {
                            if cx.equals(&item, &arg(args, 0), false) {
                                return Ok(Some(Value::Bool(true)));
                            }
                        }
                        Ok(Some(Value::Bool(false)))
                    }
                    ("indexof", 1) => {
                        for (index, item) in array.to_vec().iter().enumerate() {
                            if cx.equals(item, &arg(args, 0), false) {
                                return Ok(Some(Value::Int32(
                                    num_traits::AsPrimitive::<i32>::as_(index),
                                )));
                            }
                        }
                        Ok(Some(Value::Int32(-1)))
                    }
                    ("getlength", 1) => Ok(Some(Value::Int32(
                        num_traits::AsPrimitive::<i32>::as_(array.len()),
                    ))),
                    ("getenumerator", 0) => Ok(Some(target.clone())),
                    ("add", 1) | ("remove", 1) | ("insert", 2) | ("removeat", 1) | ("clear", 0) => {
                        Err(call_error(
                            name,
                            args.len(),
                            "Collection was of a fixed size.",
                        ))
                    }
                    _ => Ok(None),
                }
            }
            (LangKind::Hashtable { .. }, Value::Hashtable(table)) => {
                match (lower.as_str(), args.len()) {
                    ("containskey", 1) | ("contains", 1) => {
                        Ok(Some(Value::Bool(table.contains_key(&arg(args, 0)))))
                    }
                    ("containsvalue", 1) => {
                        for (_, value) in table.entries() {
                            if cx.equals(&value, &arg(args, 0), false) {
                                return Ok(Some(Value::Bool(true)));
                            }
                        }
                        Ok(Some(Value::Bool(false)))
                    }
                    ("add", 2) => {
                        if arg(args, 0).is_null() {
                            return Err(call_error(
                                name,
                                2,
                                "Key cannot be null. (Parameter 'key')",
                            ));
                        }
                        if table.contains_key(&arg(args, 0)) {
                            let key = cx.to_text(&arg(args, 0));
                            return Err(call_error(
                                name,
                                2,
                                &format!(
                                    "Item has already been added. Key in dictionary: '{key}'  Key being added: '{key}'"
                                ),
                            ));
                        }
                        table.insert(arg(args, 0), arg(args, 1));
                        Ok(Some(Value::AutomationNull))
                    }
                    ("remove", 1) => {
                        table.remove(&arg(args, 0));
                        Ok(Some(Value::AutomationNull))
                    }
                    ("clear", 0) => {
                        table.data.write().entries.clear();
                        Ok(Some(Value::AutomationNull))
                    }
                    ("clone", 0) => {
                        let copy = crate::value::PsHashtable::new(table.is_ordered());
                        for (key, value) in table.entries() {
                            copy.insert(key, value);
                        }
                        Ok(Some(Value::Hashtable(copy)))
                    }
                    ("getenumerator", 0) => {
                        let entries: Vec<Value> = table
                            .entries()
                            .into_iter()
                            .map(|(key, value)| {
                                let entry = crate::psobject::PsObject::custom();
                                entry.insert_type_name("System.Collections.DictionaryEntry");
                                entry.set_note("Key", key);
                                entry.set_note("Value", value);
                                entry.set_note("Name", Value::Null);
                                Value::Object(Arc::new(entry))
                            })
                            .collect();
                        Ok(Some(Value::array(entries)))
                    }
                    _ => Ok(None),
                }
            }
            (LangKind::ScriptBlock, Value::ScriptBlock(block)) => match lower.as_str() {
                "invoke" => {
                    let output = cx.invoke_script_block(block, None, None, args.to_vec())?;
                    Ok(Some(Value::array(output)))
                }
                "invokereturnasis" => {
                    let output = cx.invoke_script_block(block, None, None, args.to_vec())?;
                    Ok(Some(match output.len() {
                        0 => Value::AutomationNull,
                        1 => output.into_iter().next().unwrap_or(Value::Null),
                        _ => Value::array(output),
                    }))
                }
                "tostring" => Ok(Some(s(cx.to_text(target)))),
                "getnewclosure" => {
                    let mut closure = (**block).clone();
                    closure.captured = Some(Arc::new(cx.local_variables()));
                    Ok(Some(Value::ScriptBlock(Arc::new(closure))))
                }
                _ => Ok(None),
            },
            (LangKind::Type, Value::Type(ty)) => Ok(match lower.as_str() {
                "tostring" => Some(s(ty.full_name().to_owned())),
                "isinstanceoftype" if args.len() == 1 => {
                    Some(Value::Bool(ty.is_instance(&arg(args, 0))))
                }
                "isassignablefrom" if args.len() == 1 => match &arg(args, 0) {
                    Value::Type(other) => {
                        let mut current = Some(other.clone());
                        let mut found = false;
                        while let Some(candidate) = current {
                            if candidate.full_name().eq_ignore_ascii_case(ty.full_name()) {
                                found = true;
                                break;
                            }
                            current = candidate.base_type();
                        }
                        Some(Value::Bool(found))
                    }
                    _ => Some(Value::Bool(false)),
                },
                "getelementtype" => ty.element_type().map(Value::Type),
                "getenumnames" => ty.enum_values().map(|values| {
                    Value::array(values.into_iter().map(|(n, _)| Value::from(n)).collect())
                }),
                _ => None,
            }),
            _ => Ok(None),
        }
    }

    fn static_members(&self) -> Vec<MemberInfo> {
        match &self.which {
            LangKind::Primitive(Prim::Str) => vec![
                MemberInfo::method("Join", "string Join(string separator, string[] value)")
                    .into_static(),
                MemberInfo::method("IsNullOrEmpty", "bool IsNullOrEmpty(string value)")
                    .into_static(),
                MemberInfo::method(
                    "IsNullOrWhiteSpace",
                    "bool IsNullOrWhiteSpace(string value)",
                )
                .into_static(),
                MemberInfo::method("Format", "string Format(string format, Object[] args)")
                    .into_static(),
                MemberInfo::method("Concat", "string Concat(Object[] args)").into_static(),
                MemberInfo::property("Empty", "static string Empty {get;}").into_static(),
            ],
            LangKind::Primitive(prim) if prim.is_numeric() => vec![
                MemberInfo::method("Parse", "static Parse(string s)").into_static(),
                MemberInfo::method("TryParse", "static bool TryParse(string s, [ref] result)")
                    .into_static(),
                MemberInfo::property("MaxValue", "static MaxValue {get;}").into_static(),
                MemberInfo::property("MinValue", "static MinValue {get;}").into_static(),
            ],
            _ => Vec::new(),
        }
    }

    fn instance_members(&self) -> Vec<MemberInfo> {
        match &self.which {
            LangKind::Primitive(Prim::Str) => vec![
                MemberInfo::property("Length", "int Length {get;}"),
                MemberInfo::method("Contains", "bool Contains(string value)"),
                MemberInfo::method("EndsWith", "bool EndsWith(string value)"),
                MemberInfo::method("IndexOf", "int IndexOf(string value)"),
                MemberInfo::method("Insert", "string Insert(int startIndex, string value)"),
                MemberInfo::method("PadLeft", "string PadLeft(int totalWidth)"),
                MemberInfo::method("PadRight", "string PadRight(int totalWidth)"),
                MemberInfo::method("Remove", "string Remove(int startIndex)"),
                MemberInfo::method(
                    "Replace",
                    "string Replace(string oldValue, string newValue)",
                ),
                MemberInfo::method("Split", "string[] Split(char separator)"),
                MemberInfo::method("StartsWith", "bool StartsWith(string value)"),
                MemberInfo::method("Substring", "string Substring(int startIndex)"),
                MemberInfo::method("ToCharArray", "char[] ToCharArray()"),
                MemberInfo::method("ToLower", "string ToLower()"),
                MemberInfo::method("ToString", "string ToString()"),
                MemberInfo::method("ToUpper", "string ToUpper()"),
                MemberInfo::method("Trim", "string Trim()"),
                MemberInfo::method("TrimEnd", "string TrimEnd()"),
                MemberInfo::method("TrimStart", "string TrimStart()"),
            ],
            LangKind::Primitive(Prim::DateTime) => vec![
                MemberInfo::property("Date", "datetime Date {get;}"),
                MemberInfo::property("Day", "int Day {get;}"),
                MemberInfo::property("DayOfWeek", "System.DayOfWeek DayOfWeek {get;}"),
                MemberInfo::property("Hour", "int Hour {get;}"),
                MemberInfo::property("Month", "int Month {get;}"),
                MemberInfo::property("Year", "int Year {get;}"),
                MemberInfo::method("AddDays", "datetime AddDays(double value)"),
                MemberInfo::method("ToString", "string ToString(string format)"),
            ],
            LangKind::Primitive(Prim::TimeSpan) => vec![
                MemberInfo::property("Days", "int Days {get;}"),
                MemberInfo::property("Hours", "int Hours {get;}"),
                MemberInfo::property("TotalSeconds", "double TotalSeconds {get;}"),
                MemberInfo::method("ToString", "string ToString(string format)"),
            ],
            LangKind::Array { .. } | LangKind::ArrayBase => vec![
                MemberInfo::property("Length", "int Length {get;}"),
                MemberInfo::property("Count", "int Count {get;}"),
                MemberInfo::method("Clone", "System.Object Clone()"),
                MemberInfo::method("GetValue", "System.Object GetValue(int index)"),
                MemberInfo::method("SetValue", "void SetValue(System.Object value, int index)"),
            ],
            LangKind::Hashtable { .. } => vec![
                MemberInfo::property("Count", "int Count {get;}"),
                MemberInfo::property("Keys", "System.Collections.ICollection Keys {get;}"),
                MemberInfo::property("Values", "System.Collections.ICollection Values {get;}"),
                MemberInfo::method("Add", "void Add(System.Object key, System.Object value)"),
                MemberInfo::method("Clear", "void Clear()"),
                MemberInfo::method("Clone", "System.Object Clone()"),
                MemberInfo::method("ContainsKey", "bool ContainsKey(System.Object key)"),
                MemberInfo::method("ContainsValue", "bool ContainsValue(System.Object value)"),
                MemberInfo::method("Remove", "void Remove(System.Object key)"),
            ],
            _ => Vec::new(),
        }
    }

    fn enum_values(&self) -> Option<Vec<(String, i128)>> {
        match &self.which {
            LangKind::EnumType(values) => {
                Some(values.iter().map(|(n, v)| ((*n).to_owned(), *v)).collect())
            }
            _ => None,
        }
    }

    fn is_flags(&self) -> bool {
        self.flags
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
