// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-bcl::psmisc
// Responsibility:   SecureString, PSCredential, NetworkCredential, WildcardPattern and the language Parser.
// Dependencies:     nurt-ps-runtime, nurt-ps-syntax, parking_lot
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Types of `System.Security` and `System.Management.Automation` that
//! scripts use directly.
//!
//! A `SecureString` keeps its characters in the memory of the process; it
//! is not encrypted. `Parser` returns a syntax tree object that exposes
//! its text and extent; the node classes of the tree are not emulated.

use std::path::PathBuf;
use std::sync::Arc;

use nurt_ps_runtime::context::CallContext;
use nurt_ps_runtime::error::RuntimeError;
use nurt_ps_runtime::psobject::PsObject;
use nurt_ps_runtime::types::MemberInfo;
use nurt_ps_runtime::value::{ScriptBlockValue, Value, arg};
use nurt_ps_syntax::ParsedScript;
use parking_lot::Mutex;

use crate::base::{BclObject, BclType, MemberResult, Module, ValueResult, defs, make, state_of};
use crate::util::{
    arg_null, arg_range, from_u16, no_overload, set_ref, text_arg, to_char, to_usize, u16s,
};

/// State of a `SecureString`.
pub(crate) struct SecureData {
    chars: Mutex<Vec<u16>>,
    read_only: Mutex<bool>,
}

/// A new `SecureString` holding `text`.
///
/// # Errors
///
/// `E_DOTNET_UNAVAILABLE` when the type table lacks the type.
pub fn new_secure_string(text: &str) -> ValueResult {
    make(
        "System.Security.SecureString",
        SecureData {
            chars: Mutex::new(u16s(text)),
            read_only: Mutex::new(false),
        },
    )
}

/// The text of a `SecureString` value; `None` for another value.
#[must_use]
pub fn secure_string_text(value: &Value) -> Option<String> {
    state_of::<SecureData>(value).map(|s| from_u16(&s.chars.lock()))
}

/// Builds the error that reports that the instance is read-only.
fn read_only_error() -> RuntimeError {
    RuntimeError::invalid_operation("Instance is read-only.")
}

/// `System.Security.SecureString`.
pub(crate) struct SecureStringModule;

impl Module for SecureStringModule {
    /// Constructs the object from the arguments.
    fn construct(&self, _ty: &BclType, args: &[Value], cx: &mut dyn CallContext) -> ValueResult {
        match args {
            [] => new_secure_string(""),
            [Value::Array(array), length] => {
                let n = to_usize(cx, length, "length")?;
                let items = array.to_vec();
                let mut units = Vec::new();
                for item in items.iter().take(n) {
                    units.push(to_char(cx, item)?);
                }
                new_secure_string(&from_u16(&units))
            }
            _ => Err(crate::util::no_ctor("System.Security.SecureString")),
        }
    }

    /// Returns the value of the property with the name.
    fn obj_get(&self, obj: &BclObject, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        let Some(s) = obj.data::<SecureData>() else {
            return Ok(None);
        };
        Ok(match name {
            "length" => Some(Value::Int32(num_traits::AsPrimitive::<i32>::as_(
                s.chars.lock().len(),
            ))),
            _ => None,
        })
    }

    /// Calls the method with the name on the object.
    fn obj_call(
        &self,
        obj: &BclObject,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Some(s) = obj.data::<SecureData>() else {
            return Ok(None);
        };
        let mutating = matches!(
            name,
            "appendchar" | "clear" | "insertat" | "removeat" | "setat"
        );
        if mutating && *s.read_only.lock() {
            return Err(read_only_error());
        }
        match (name, args.len()) {
            ("appendchar", 1) => {
                let c = to_char(cx, &arg(args, 0))?;
                s.chars.lock().push(c);
                Ok(Some(Value::AutomationNull))
            }
            ("clear", 0) => {
                s.chars.lock().clear();
                Ok(Some(Value::AutomationNull))
            }
            ("insertat", 2) => {
                let i = to_usize(cx, &arg(args, 0), "index")?;
                let c = to_char(cx, &arg(args, 1))?;
                let mut g = s.chars.lock();
                if i > g.len() {
                    return Err(arg_range("index"));
                }
                g.insert(i, c);
                Ok(Some(Value::AutomationNull))
            }
            ("removeat", 1) => {
                let i = to_usize(cx, &arg(args, 0), "index")?;
                let mut g = s.chars.lock();
                if i >= g.len() {
                    return Err(arg_range("index"));
                }
                g.remove(i);
                Ok(Some(Value::AutomationNull))
            }
            ("setat", 2) => {
                let i = to_usize(cx, &arg(args, 0), "index")?;
                let c = to_char(cx, &arg(args, 1))?;
                let mut g = s.chars.lock();
                match g.get_mut(i) {
                    Some(slot) => {
                        *slot = c;
                        Ok(Some(Value::AutomationNull))
                    }
                    None => Err(arg_range("index")),
                }
            }
            ("copy", 0) => new_secure_string(&from_u16(&s.chars.lock())).map(Some),
            ("makereadonly", 0) => {
                *s.read_only.lock() = true;
                Ok(Some(Value::AutomationNull))
            }
            ("isreadonly", 0) => Ok(Some(Value::Bool(*s.read_only.lock()))),
            _ => Ok(None),
        }
    }

    /// Disposes the secure string and clears its characters.
    fn obj_dispose(&self, obj: &BclObject) {
        if let Some(s) = obj.data::<SecureData>() {
            s.chars.lock().clear();
        }
    }

    /// Returns the text of the object.
    fn obj_text(&self, obj: &BclObject, _cx: &mut dyn CallContext) -> String {
        obj.ty.name.clone()
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("Length", "int Length {get;}"),
                ("AppendChar", "void AppendChar(char c)"),
                ("Clear", "void Clear()"),
                ("Copy", "System.Security.SecureString Copy()"),
                ("Dispose", "void Dispose()"),
                ("InsertAt", "void InsertAt(int index, char c)"),
                ("IsReadOnly", "bool IsReadOnly()"),
                ("MakeReadOnly", "void MakeReadOnly()"),
                ("RemoveAt", "void RemoveAt(int index)"),
                ("SetAt", "void SetAt(int index, char c)"),
            ],
            false,
        )
    }
}

/// State of a `NetworkCredential`.
pub(crate) struct NetCred {
    user: String,
    domain: String,
    password: Value,
}

/// Builds the network credential value from the user name and the password.
fn net_cred(user: &str, password: Value) -> ValueResult {
    let (domain, name) = match user.split_once('\\') {
        Some((d, u)) => (d.to_owned(), u.to_owned()),
        None => (String::new(), user.to_owned()),
    };
    make(
        "System.Net.NetworkCredential",
        NetCred {
            user: name,
            domain,
            password,
        },
    )
}

/// `System.Net.NetworkCredential`.
pub(crate) struct NetworkCredentialModule;

impl Module for NetworkCredentialModule {
    /// Constructs the network credential from the arguments.
    fn construct(&self, _ty: &BclType, args: &[Value], cx: &mut dyn CallContext) -> ValueResult {
        match args {
            [] => net_cred("", Value::string("")),
            [user, password] | [user, password, _] => {
                let secure = state_of::<SecureData>(password).is_some();
                let pw = if secure {
                    password.clone()
                } else {
                    Value::string(text_arg(cx, password))
                };
                let mut value = net_cred(&text_arg(cx, user), pw)?;
                if let Some(domain) = args.get(2) {
                    let text = text_arg(cx, domain);
                    if let Some(old) = state_of::<NetCred>(&value) {
                        value = make(
                            "System.Net.NetworkCredential",
                            NetCred {
                                user: old.user.clone(),
                                domain: text,
                                password: old.password.clone(),
                            },
                        )?;
                    }
                }
                Ok(value)
            }
            _ => Err(crate::util::no_ctor("System.Net.NetworkCredential")),
        }
    }

    /// Returns the value of the property with the name.
    fn obj_get(&self, obj: &BclObject, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        let Some(c) = obj.data::<NetCred>() else {
            return Ok(None);
        };
        Ok(Some(match name {
            "username" => Value::string(c.user.as_str()),
            "domain" => Value::string(c.domain.as_str()),
            "password" => match secure_string_text(&c.password) {
                Some(text) => Value::string(text),
                None => c.password.clone(),
            },
            "securepassword" => match &c.password {
                v if secure_string_text(v).is_some() => v.clone(),
                other => match other.as_str() {
                    Some(t) => new_secure_string(t)?,
                    None => Value::Null,
                },
            },
            _ => return Ok(None),
        }))
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("Domain", "string Domain {get;set;}"),
                ("Password", "string Password {get;set;}"),
                (
                    "SecurePassword",
                    "System.Security.SecureString SecurePassword {get;set;}",
                ),
                ("UserName", "string UserName {get;set;}"),
            ],
            false,
        )
    }
}

/// State of a `PSCredential`.
pub(crate) struct CredData {
    user: String,
    password: Value,
}

/// Builds the credential value from the user name and the password.
fn cred_value(user: String, password: Value) -> ValueResult {
    make(
        "System.Management.Automation.PSCredential",
        CredData { user, password },
    )
}

/// `System.Management.Automation.PSCredential`.
pub(crate) struct CredentialModule;

impl Module for CredentialModule {
    /// Constructs the credential from the arguments.
    fn construct(&self, _ty: &BclType, args: &[Value], cx: &mut dyn CallContext) -> ValueResult {
        match args {
            [user, password] => {
                if user.is_null() {
                    return Err(arg_null("userName"));
                }
                if state_of::<SecureData>(password).is_none() {
                    return Err(RuntimeError::new(
                        "System.Management.Automation.MethodException",
                        "Cannot find an overload for \"PSCredential\" and the argument count: \"2\".",
                    )
                    .with_id("CannotFindAppropriateCtor"));
                }
                cred_value(text_arg(cx, user), password.clone())
            }
            _ => Err(crate::util::no_ctor(
                "System.Management.Automation.PSCredential",
            )),
        }
    }

    /// Returns the value of the static member with the name.
    fn static_get(&self, _ty: &BclType, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        match name {
            "empty" => Ok(Some(cred_value(String::new(), new_secure_string("")?)?)),
            _ => Ok(None),
        }
    }

    /// Returns the value of the property with the name.
    fn obj_get(&self, obj: &BclObject, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        let Some(c) = obj.data::<CredData>() else {
            return Ok(None);
        };
        Ok(Some(match name {
            "username" => Value::string(c.user.as_str()),
            "password" => c.password.clone(),
            _ => return Ok(None),
        }))
    }

    /// Calls the method with the name on the object.
    fn obj_call(
        &self,
        obj: &BclObject,
        name: &str,
        args: &[Value],
        _cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Some(c) = obj.data::<CredData>() else {
            return Ok(None);
        };
        match (name, args.len()) {
            ("getnetworkcredential", 0) => Ok(Some(net_cred(&c.user, c.password.clone())?)),
            _ => Ok(None),
        }
    }

    /// Returns the text of the object.
    fn obj_text(&self, obj: &BclObject, _cx: &mut dyn CallContext) -> String {
        obj.ty.name.clone()
    }

    /// Returns the descriptions of the static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        defs(
            &[(
                "Empty",
                "System.Management.Automation.PSCredential Empty {get;}",
            )],
            true,
        )
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("Password", "System.Security.SecureString Password {get;}"),
                ("UserName", "string UserName {get;}"),
                (
                    "GetNetworkCredential",
                    "System.Net.NetworkCredential GetNetworkCredential()",
                ),
            ],
            false,
        )
    }
}

#[derive(Clone)]
enum Item {
    Any,
    One,
    Literal(char),
    Class {
        negate: bool,
        ranges: Vec<(char, char)>,
    },
}

/// Compiles the wildcard pattern into items.
fn compile_wildcard(pattern: &str) -> Result<Vec<Item>, RuntimeError> {
    let chars: Vec<char> = pattern.chars().collect();
    let mut items = Vec::new();
    let mut i = 0usize;
    let peek = |k: usize| chars.get(k).copied();
    while let Some(current) = peek(i) {
        match current {
            '*' => {
                if !matches!(items.last(), Some(Item::Any)) {
                    items.push(Item::Any);
                }
                i += 1;
            }
            '?' => {
                items.push(Item::One);
                i += 1;
            }
            '`' => {
                if let Some(escaped) = peek(i + 1) {
                    items.push(Item::Literal(escaped));
                    i += 2;
                } else {
                    items.push(Item::Literal('`'));
                    i += 1;
                }
            }
            '[' => {
                let mut j = i + 1;
                let mut negate = false;
                if matches!(peek(j), Some('^' | '!')) {
                    negate = true;
                    j += 1;
                }
                let mut ranges = Vec::new();
                let mut closed = false;
                while let Some(first) = peek(j) {
                    if first == ']' && !ranges.is_empty() {
                        closed = true;
                        break;
                    }
                    let mut c = first;
                    if c == '`'
                        && let Some(escaped) = peek(j + 1)
                    {
                        j += 1;
                        c = escaped;
                    }
                    if peek(j + 1) == Some('-')
                        && let Some(end) = peek(j + 2)
                        && end != ']'
                    {
                        ranges.push((c, end));
                        j += 3;
                    } else {
                        ranges.push((c, c));
                        j += 1;
                    }
                }
                if !closed {
                    return Err(RuntimeError::new(
                        "System.Management.Automation.WildcardPatternException",
                        format!("The specified wildcard pattern is not valid: {pattern}"),
                    )
                    .with_id("WildcardPattern_MissingEndBracket"));
                }
                items.push(Item::Class { negate, ranges });
                i = j + 1;
            }
            other => {
                items.push(Item::Literal(other));
                i += 1;
            }
        }
    }
    Ok(items)
}

/// Returns whether the two characters are equal, optionally ignoring the case.
fn same_char(a: char, b: char, ignore_case: bool) -> bool {
    a == b || (ignore_case && a.to_lowercase().eq(b.to_lowercase()))
}

/// Returns whether the character falls into the class of ranges.
fn class_hit(negate: bool, ranges: &[(char, char)], c: char, ignore_case: bool) -> bool {
    let probe = |ch: char| ranges.iter().any(|(lo, hi)| *lo <= ch && ch <= *hi);
    let mut hit = probe(c);
    if !hit && ignore_case {
        hit = c.to_lowercase().any(&probe) || c.to_uppercase().any(&probe);
    }
    hit != negate
}

/// Returns whether the items match the text.
fn match_items(items: &[Item], text: &[char], ignore_case: bool) -> bool {
    let (mut p, mut t) = (0usize, 0usize);
    let (mut star, mut mark) = (usize::MAX, 0usize);
    while let Some(&current) = text.get(t) {
        let step = match items.get(p) {
            Some(Item::One) => true,
            Some(Item::Literal(c)) => same_char(*c, current, ignore_case),
            Some(Item::Class { negate, ranges }) => {
                class_hit(*negate, ranges, current, ignore_case)
            }
            _ => false,
        };
        if step {
            p += 1;
            t += 1;
        } else if matches!(items.get(p), Some(Item::Any)) {
            star = p;
            mark = t;
            p += 1;
        } else if star != usize::MAX {
            p = star + 1;
            mark += 1;
            t = mark;
        } else {
            return false;
        }
    }
    while matches!(items.get(p), Some(Item::Any)) {
        p += 1;
    }
    p == items.len()
}

/// Whether `text` matches the PowerShell wildcard `pattern`.
pub(crate) fn wildcard_match(
    pattern: &str,
    text: &str,
    ignore_case: bool,
) -> Result<bool, RuntimeError> {
    let items = compile_wildcard(pattern)?;
    let chars: Vec<char> = text.chars().collect();
    Ok(match_items(&items, &chars, ignore_case))
}

/// Escapes the wildcard characters of the text.
fn escape_wildcard(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(c, '*' | '?' | '[' | ']' | '`') {
            out.push('`');
        }
        out.push(c);
    }
    out
}

/// Returns whether the text contains wildcard characters.
fn contains_wildcards(text: &str) -> bool {
    text.chars().any(|c| matches!(c, '*' | '?' | '['))
}

/// State of a `WildcardPattern`.
pub(crate) struct WildData {
    pattern: String,
    options: i128,
}

/// Builds the wildcard pattern value with the options.
fn wild_value(pattern: String, options: i128) -> ValueResult {
    make(
        "System.Management.Automation.WildcardPattern",
        WildData { pattern, options },
    )
}

/// `System.Management.Automation.WildcardPattern`.
pub(crate) struct WildcardModule;

impl Module for WildcardModule {
    /// Constructs the wildcard pattern from the arguments.
    fn construct(&self, _ty: &BclType, args: &[Value], cx: &mut dyn CallContext) -> ValueResult {
        match args {
            [pattern] | [pattern, _] => {
                if pattern.is_null() {
                    return Err(arg_null("pattern"));
                }
                let options = match args.get(1) {
                    Some(o) => {
                        crate::util::enum_arg(o, crate::enums::WILDCARD_OPTIONS).unwrap_or(0)
                    }
                    None => 0,
                };
                let text = text_arg(cx, pattern);
                compile_wildcard(&text)?;
                wild_value(text, options)
            }
            _ => Err(crate::util::no_ctor(
                "System.Management.Automation.WildcardPattern",
            )),
        }
    }

    /// Calls the static method with the name.
    fn static_call(
        &self,
        ty: &BclType,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        match (name, args.len()) {
            ("get", 1 | 2) => self.construct(ty, args, cx).map(Some),
            ("escape", 1) => Ok(Some(Value::string(escape_wildcard(&text_arg(
                cx,
                &arg(args, 0),
            ))))),
            ("unescape", 1) => {
                let text = text_arg(cx, &arg(args, 0));
                let mut out = String::new();
                let mut chars = text.chars();
                while let Some(c) = chars.next() {
                    if c == '`' {
                        if let Some(n) = chars.next() {
                            out.push(n);
                        }
                    } else {
                        out.push(c);
                    }
                }
                Ok(Some(Value::string(out)))
            }
            ("containswildcardcharacters", 1) => Ok(Some(Value::Bool(contains_wildcards(
                &text_arg(cx, &arg(args, 0)),
            )))),
            _ => Ok(None),
        }
    }

    /// Calls the method with the name on the object.
    fn obj_call(
        &self,
        obj: &BclObject,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Some(w) = obj.data::<WildData>() else {
            return Ok(None);
        };
        match (name, args.len()) {
            ("ismatch", 1) => {
                let text = text_arg(cx, &arg(args, 0));
                Ok(Some(Value::Bool(wildcard_match(
                    &w.pattern,
                    &text,
                    w.options & 4 != 0,
                )?)))
            }
            ("towql", 0) => {
                let converted: String = w
                    .pattern
                    .chars()
                    .map(|c| match c {
                        '*' => '%',
                        '?' => '_',
                        other => other,
                    })
                    .collect();
                Ok(Some(Value::string(converted)))
            }
            _ => Ok(None),
        }
    }

    /// Returns the text of the object.
    fn obj_text(&self, obj: &BclObject, _cx: &mut dyn CallContext) -> String {
        obj.data::<WildData>()
            .map(|w| w.pattern.clone())
            .unwrap_or_default()
    }

    /// Returns the descriptions of the static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                (
                    "ContainsWildcardCharacters",
                    "bool ContainsWildcardCharacters(string pattern)",
                ),
                ("Escape", "string Escape(string pattern)"),
                (
                    "Get",
                    "System.Management.Automation.WildcardPattern Get(string pattern, System.Management.Automation.WildcardOptions options)",
                ),
                ("Unescape", "string Unescape(string pattern)"),
            ],
            true,
        )
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("IsMatch", "bool IsMatch(string input)"),
                ("ToWql", "string ToWql()"),
            ],
            false,
        )
    }
}

/// State of a parsed script (`ScriptBlockAst`).
pub(crate) struct AstData {
    parsed: ParsedScript,
}

/// Builds the extent object of the text between the start and the end.
fn extent_object(text: &str, start: u32, end: u32, file: Option<&PathBuf>) -> Value {
    Value::Object(Arc::new(PsObject::with_properties(vec![
        ("Text".to_owned(), Value::string(text)),
        (
            "StartOffset".to_owned(),
            Value::Int32(num_traits::AsPrimitive::<i32>::as_(start)),
        ),
        (
            "EndOffset".to_owned(),
            Value::Int32(num_traits::AsPrimitive::<i32>::as_(end)),
        ),
        (
            "File".to_owned(),
            match file {
                Some(f) => Value::string(f.to_string_lossy().into_owned()),
                None => Value::Null,
            },
        ),
    ])))
}

/// Converts the parsed script into the values returned to the caller.
fn parse_to_values(
    cx: &mut dyn CallContext,
    parsed: ParsedScript,
    tokens_ref: Option<&Value>,
    errors_ref: Option<&Value>,
) -> ValueResult {
    if let Some(target) = tokens_ref {
        let tokens: Vec<Value> = parsed
            .tokens
            .iter()
            .map(|t| {
                Value::Object(Arc::new(PsObject::with_properties(vec![
                    ("Kind".to_owned(), Value::string(format!("{:?}", t.kind))),
                    ("Text".to_owned(), Value::string(t.text.as_str())),
                    (
                        "StartLineNumber".to_owned(),
                        Value::Int32(num_traits::AsPrimitive::<i32>::as_(t.span.start.line)),
                    ),
                    (
                        "StartColumnNumber".to_owned(),
                        Value::Int32(num_traits::AsPrimitive::<i32>::as_(t.span.start.column)),
                    ),
                    (
                        "StartOffset".to_owned(),
                        Value::Int32(num_traits::AsPrimitive::<i32>::as_(t.span.start.offset)),
                    ),
                    (
                        "EndOffset".to_owned(),
                        Value::Int32(num_traits::AsPrimitive::<i32>::as_(t.span.end.offset)),
                    ),
                ])))
            })
            .collect();
        set_ref(
            target,
            crate::util::typed_array(cx, "System.Object", tokens),
        );
    }
    if let Some(target) = errors_ref {
        let errors: Vec<Value> = parsed
            .errors
            .iter()
            .map(|e| {
                Value::Object(Arc::new(PsObject::with_properties(vec![
                    ("Message".to_owned(), Value::string(e.message.as_str())),
                    ("ErrorId".to_owned(), Value::string(e.id.as_str())),
                    (
                        "IncompleteInput".to_owned(),
                        Value::Bool(e.incomplete_input),
                    ),
                    (
                        "StartLineNumber".to_owned(),
                        Value::Int32(num_traits::AsPrimitive::<i32>::as_(e.span.start.line)),
                    ),
                    (
                        "StartColumnNumber".to_owned(),
                        Value::Int32(num_traits::AsPrimitive::<i32>::as_(e.span.start.column)),
                    ),
                    (
                        "StartOffset".to_owned(),
                        Value::Int32(num_traits::AsPrimitive::<i32>::as_(e.span.start.offset)),
                    ),
                    (
                        "EndOffset".to_owned(),
                        Value::Int32(num_traits::AsPrimitive::<i32>::as_(e.span.end.offset)),
                    ),
                ])))
            })
            .collect();
        set_ref(target, Value::array(errors));
    }
    make(
        "System.Management.Automation.Language.ScriptBlockAst",
        AstData { parsed },
    )
}

/// `System.Management.Automation.Language.Parser`.
pub(crate) struct ParserModule;

impl Module for ParserModule {
    /// Calls the static method with the name.
    fn static_call(
        &self,
        _ty: &BclType,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        match (name, args.len()) {
            ("parseinput", 3 | 4) => {
                let source = text_arg(cx, &arg(args, 0));
                let parsed = nurt_ps_syntax::parse_input(&source);
                let last = args.len();
                Ok(Some(parse_to_values(
                    cx,
                    parsed,
                    args.get(last - 2),
                    args.get(last - 1),
                )?))
            }
            ("parsefile", 3) => {
                let path_text = text_arg(cx, &arg(args, 0));
                let path = crate::util::fs_path(cx, &path_text);
                let bytes = crate::files::read_file_bytes(&path)?;
                let source = crate::io::decode_file(&bytes, crate::text::EncData::UTF8);
                let mut parsed = nurt_ps_syntax::parse_input(&source);
                parsed.file = Some(path);
                Ok(Some(parse_to_values(cx, parsed, args.get(1), args.get(2))?))
            }
            ("parseinput" | "parsefile", n) => Err(no_overload(name, n)),
            _ => Ok(None),
        }
    }

    /// Returns the descriptions of the static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                (
                    "ParseInput",
                    "System.Management.Automation.Language.ScriptBlockAst ParseInput(string input, [ref] System.Management.Automation.Language.Token[] tokens, [ref] System.Management.Automation.Language.ParseError[] errors)",
                ),
                (
                    "ParseFile",
                    "System.Management.Automation.Language.ScriptBlockAst ParseFile(string fileName, [ref] System.Management.Automation.Language.Token[] tokens, [ref] System.Management.Automation.Language.ParseError[] errors)",
                ),
            ],
            true,
        )
    }
}

/// `ScriptBlockAst` objects returned by the parser.
pub(crate) struct AstModule;

impl Module for AstModule {
    /// Returns the value of the property with the name.
    fn obj_get(&self, obj: &BclObject, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        let Some(a) = obj.data::<AstData>() else {
            return Ok(None);
        };
        let p = &a.parsed;
        Ok(Some(match name {
            "extent" => extent_object(
                &p.source,
                0,
                num_traits::AsPrimitive::<u32>::as_(p.source.len()),
                p.file.as_ref(),
            ),
            "parent" => Value::Null,
            "paramblock" => Value::Null,
            _ => return Ok(None),
        }))
    }

    /// Calls the method with the name on the object.
    fn obj_call(
        &self,
        obj: &BclObject,
        name: &str,
        args: &[Value],
        _cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Some(a) = obj.data::<AstData>() else {
            return Ok(None);
        };
        match (name, args.len()) {
            ("getscriptblock", 0) => {
                let block = ScriptBlockValue {
                    ast: a.parsed.ast.clone(),
                    source: a.parsed.source.clone(),
                    file: a.parsed.file.clone(),
                    session_state: None,
                    is_filter: false,
                    captured: None,
                };
                Ok(Some(Value::ScriptBlock(Arc::new(block))))
            }
            _ => Ok(None),
        }
    }

    /// Returns the text of the object.
    fn obj_text(&self, obj: &BclObject, _cx: &mut dyn CallContext) -> String {
        obj.data::<AstData>()
            .map(|a| a.parsed.source.to_string())
            .unwrap_or_default()
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                (
                    "Extent",
                    "System.Management.Automation.Language.IScriptExtent Extent {get;}",
                ),
                (
                    "Parent",
                    "System.Management.Automation.Language.Ast Parent {get;}",
                ),
                ("GetScriptBlock", "scriptblock GetScriptBlock()"),
                ("ToString", "string ToString()"),
            ],
            false,
        )
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
