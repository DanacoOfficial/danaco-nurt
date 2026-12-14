// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-bcl::ident
// Responsibility:   Guid, Version, SemanticVersion, Uri and UriBuilder.
// Dependencies:     nurt-ps-runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `System.Guid`, `System.Version`, `System.Management.Automation.SemanticVersion`,
//! `System.Uri` and `System.UriBuilder`.

use std::cmp::Ordering;

use nurt_ps_runtime::context::CallContext;
use nurt_ps_runtime::error::RuntimeError;
use nurt_ps_runtime::types::MemberInfo;
use nurt_ps_runtime::value::{Value, arg};
use parking_lot::Mutex;

use crate::base::{BclObject, BclType, MemberResult, Module, ValueResult, defs, make, state_of};
use crate::util::{
    arg_null, byte_array, format_error, hex_lower, no_overload, random_fill, set_ref, string_array,
    text_arg, to_bytes, to_i64,
};

/// State of a `Guid`: the 16 bytes in text order.
pub(crate) struct GuidData(pub(crate) [u8; 16]);

/// Formats the identifier bytes as text in the given format.
fn guid_text(bytes: &[u8; 16], format: char) -> Option<String> {
    let hex = hex_lower(bytes);
    let grouped = format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    );
    Some(match format.to_ascii_uppercase() {
        'D' => grouped,
        'N' => hex,
        'B' => format!("{{{grouped}}}"),
        'P' => format!("({grouped})"),
        'X' => format!(
            "{{0x{},0x{},0x{},{{0x{},0x{},0x{},0x{},0x{},0x{},0x{},0x{}}}}}",
            &hex[0..8],
            &hex[8..12],
            &hex[12..16],
            &hex[16..18],
            &hex[18..20],
            &hex[20..22],
            &hex[22..24],
            &hex[24..26],
            &hex[26..28],
            &hex[28..30],
            &hex[30..32]
        ),
        _ => return None,
    })
}

fn parse_guid(text: &str) -> Option<[u8; 16]> {
    let t = text.trim();
    let inner =
        if (t.starts_with('{') && t.ends_with('}')) || (t.starts_with('(') && t.ends_with(')')) {
            &t[1..t.len() - 1]
        } else {
            t
        };
    let digits: String = if inner.len() == 36 {
        let positions = [8usize, 13, 18, 23];
        if !positions
            .iter()
            .all(|p| inner.as_bytes().get(*p) == Some(&b'-'))
        {
            return None;
        }
        inner.chars().filter(|c| *c != '-').collect()
    } else {
        inner.to_owned()
    };
    if digits.len() != 32 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut out = [0u8; 16];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&digits[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(out)
}

/// A new random (version 4) `Guid` as a value.
pub(crate) fn new_guid() -> ValueResult {
    let mut bytes = [0u8; 16];
    random_fill(&mut bytes);
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    make("System.Guid", GuidData(bytes))
}

/// Builds the identifier value from the bytes.
fn guid_value(bytes: [u8; 16]) -> ValueResult {
    make("System.Guid", GuidData(bytes))
}

fn dotnet_order(bytes: &[u8; 16]) -> [u8; 16] {
    let mut out = *bytes;
    out[0..4].reverse();
    out[4..6].reverse();
    out[6..8].reverse();
    out
}

/// `System.Guid`.
pub(crate) struct GuidModule;

impl Module for GuidModule {
    /// Constructs the identifier from the arguments.
    fn construct(&self, _ty: &BclType, args: &[Value], cx: &mut dyn CallContext) -> ValueResult {
        match args {
            [] => guid_value([0u8; 16]),
            [Value::String(text)] => match parse_guid(text) {
                Some(b) => guid_value(b),
                None => Err(format_error("Unrecognized Guid format.")),
            },
            [Value::Array(_)] => {
                let bytes = to_bytes(cx, &arg(args, 0))?;
                if bytes.len() != 16 {
                    return Err(RuntimeError::argument(
                        "Byte array for GUID must be exactly 16 bytes long. (Parameter 'b')",
                    ));
                }
                let mut array = [0u8; 16];
                array.copy_from_slice(&bytes);
                guid_value(dotnet_order(&array))
            }
            _ => Err(crate::util::no_ctor("System.Guid")),
        }
    }

    /// Converts the value to an identifier.
    fn convert_from(
        &self,
        _ty: &BclType,
        value: &Value,
        _cx: &mut dyn CallContext,
    ) -> MemberResult {
        match value {
            Value::String(text) => match parse_guid(text) {
                Some(b) => Ok(Some(guid_value(b)?)),
                None => Err(RuntimeError::invalid_cast(
                    text,
                    "System.String",
                    "System.Guid",
                )),
            },
            _ => Ok(None),
        }
    }

    /// Returns the value of the static member with the name.
    fn static_get(&self, _ty: &BclType, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        match name {
            "empty" => Ok(Some(guid_value([0u8; 16])?)),
            _ => Ok(None),
        }
    }

    /// Calls the static method with the name.
    fn static_call(
        &self,
        _ty: &BclType,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        match (name, args.len()) {
            ("newguid" | "createversion7", 0) => Ok(Some(new_guid()?)),
            ("parse", 1) => {
                let text = text_arg(cx, &arg(args, 0));
                match parse_guid(&text) {
                    Some(b) => Ok(Some(guid_value(b)?)),
                    None => Err(format_error("Unrecognized Guid format.")),
                }
            }
            ("parseexact", 2) => {
                let text = text_arg(cx, &arg(args, 0));
                match parse_guid(&text) {
                    Some(b) => Ok(Some(guid_value(b)?)),
                    None => Err(format_error("Unrecognized Guid format.")),
                }
            }
            ("tryparse", 2) | ("tryparseexact", 3) => {
                let last = args.len() - 1;
                let text = text_arg(cx, &arg(args, 0));
                match parse_guid(&text) {
                    Some(b) => {
                        set_ref(&arg(args, last), guid_value(b)?);
                        Ok(Some(Value::Bool(true)))
                    }
                    None => {
                        set_ref(&arg(args, last), guid_value([0u8; 16])?);
                        Ok(Some(Value::Bool(false)))
                    }
                }
            }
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
        let Some(g) = obj.data::<GuidData>() else {
            return Ok(None);
        };
        match (name, args.len()) {
            ("tostring", 0) => Ok(Some(Value::string(
                guid_text(&g.0, 'D').unwrap_or_default(),
            ))),
            ("tostring", 1 | 2) => {
                let fmt = text_arg(cx, &arg(args, 0));
                let ch = fmt.chars().next().unwrap_or('D');
                if fmt.chars().count() > 1 {
                    return Err(format_error(
                        "Format String can be only \"D\", \"d\", \"N\", \"n\", \"P\", \"p\", \"B\", \"b\", \"X\" or \"x\".",
                    ));
                }
                match guid_text(&g.0, ch) {
                    Some(t) => Ok(Some(Value::string(t))),
                    None => Err(format_error(
                        "Format String can be only \"D\", \"d\", \"N\", \"n\", \"P\", \"p\", \"B\", \"b\", \"X\" or \"x\".",
                    )),
                }
            }
            ("tobytearray", 0) => Ok(Some(byte_array(cx, &dotnet_order(&g.0)))),
            _ => Ok(None),
        }
    }

    /// Returns the text of the object.
    fn obj_text(&self, obj: &BclObject, _cx: &mut dyn CallContext) -> String {
        match obj.data::<GuidData>() {
            Some(g) => guid_text(&g.0, 'D').unwrap_or_default(),
            None => String::new(),
        }
    }

    /// Returns whether the object equals the other value.
    fn obj_equals(&self, obj: &BclObject, other: &Value, _cx: &mut dyn CallContext) -> bool {
        match (obj.data::<GuidData>(), state_of::<GuidData>(other)) {
            (Some(a), Some(b)) => a.0 == b.0,
            _ => false,
        }
    }

    /// Compares the object with the other value.
    fn obj_compare(
        &self,
        obj: &BclObject,
        other: &Value,
        _cx: &mut dyn CallContext,
    ) -> Option<Ordering> {
        match (obj.data::<GuidData>(), state_of::<GuidData>(other)) {
            (Some(a), Some(b)) => Some(a.0.cmp(&b.0)),
            _ => None,
        }
    }

    /// Returns the key under which the object is hashed.
    fn obj_hash_key(&self, obj: &BclObject) -> Option<String> {
        obj.data::<GuidData>()
            .map(|g| format!("guid:{}", hex_lower(&g.0)))
    }

    /// Returns the descriptions of the static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("Empty", "guid Empty {get;}"),
                ("NewGuid", "guid NewGuid()"),
                ("Parse", "guid Parse(string input)"),
                ("ParseExact", "guid ParseExact(string input, string format)"),
                ("TryParse", "bool TryParse(string input, [ref] guid result)"),
                (
                    "TryParseExact",
                    "bool TryParseExact(string input, string format, [ref] guid result)",
                ),
            ],
            true,
        )
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                (
                    "CompareTo",
                    "int CompareTo(guid value), int CompareTo(System.Object value)",
                ),
                (
                    "Equals",
                    "bool Equals(guid g), bool Equals(System.Object o)",
                ),
                ("GetHashCode", "int GetHashCode()"),
                ("ToByteArray", "byte[] ToByteArray()"),
                (
                    "ToString",
                    "string ToString(), string ToString(string format), string ToString(string format, System.IFormatProvider provider)",
                ),
            ],
            false,
        )
    }
}

/// State of a `Version`; unused components are -1.
pub(crate) struct VersionData {
    parts: [i32; 4],
}

/// Formats the version parts as text with the given number of components.
fn version_text(parts: &[i32; 4], count: usize) -> String {
    let used: Vec<String> = parts.iter().take(count).map(|p| p.to_string()).collect();
    used.join(".")
}

/// Returns the number of components that the version has.
fn component_count(parts: &[i32; 4]) -> usize {
    parts.iter().take_while(|p| **p >= 0).count()
}

fn parse_version(text: &str) -> Result<[i32; 4], RuntimeError> {
    let pieces: Vec<&str> = text.trim().split('.').collect();
    if pieces.len() < 2 || pieces.len() > 4 {
        return Err(RuntimeError::argument(
            "Version string portion was too short or too long.",
        ));
    }
    let mut parts = [-1i32; 4];
    for (slot, piece) in parts.iter_mut().zip(&pieces) {
        if piece.is_empty() || !piece.bytes().all(|b| b.is_ascii_digit()) {
            return Err(format_error("Input string was not in a correct format."));
        }
        *slot = piece
            .parse::<i32>()
            .map_err(|_| crate::util::overflow("Int32"))?;
    }
    Ok(parts)
}

/// Builds the version value from the parts.
fn version_value(parts: [i32; 4]) -> ValueResult {
    make("System.Version", VersionData { parts })
}

/// A `Version` of `major.minor.build`.
pub(crate) fn version_value_of(major: i32, minor: i32, build: i32) -> ValueResult {
    version_value([major, minor, build, -1])
}

/// A `Version` of up to four components.
pub(crate) fn version_value_parts(parts: &[i32]) -> ValueResult {
    let mut fixed = [-1i32; 4];
    for (slot, part) in fixed.iter_mut().zip(parts.iter()) {
        *slot = *part;
    }
    version_value(fixed)
}

/// `System.Version`.
pub(crate) struct VersionModule;

impl Module for VersionModule {
    /// Constructs the version from the arguments.
    fn construct(&self, _ty: &BclType, args: &[Value], cx: &mut dyn CallContext) -> ValueResult {
        match args {
            [] => version_value([0, 0, -1, -1]),
            [one] => {
                let text = text_arg(cx, one);
                version_value(parse_version(&text)?)
            }
            [_, _] | [_, _, _] | [_, _, _, _] => {
                let mut parts = [-1i32; 4];
                for (slot, arg) in parts.iter_mut().zip(args) {
                    let n = to_i64(cx, arg)?;
                    if n < 0 {
                        return Err(crate::util::arg_range("major"));
                    }
                    *slot = i32::try_from(n).map_err(|_| crate::util::overflow("Int32"))?;
                }
                version_value(parts)
            }
            _ => Err(crate::util::no_ctor("System.Version")),
        }
    }

    /// Converts the value to a version.
    fn convert_from(
        &self,
        _ty: &BclType,
        value: &Value,
        _cx: &mut dyn CallContext,
    ) -> MemberResult {
        match value {
            Value::String(text) => match parse_version(text) {
                Ok(parts) => Ok(Some(version_value(parts)?)),
                Err(_) => Err(RuntimeError::invalid_cast(
                    text,
                    "System.String",
                    "System.Version",
                )),
            },
            _ => Ok(None),
        }
    }

    /// Calls the static method with the name.
    fn static_call(
        &self,
        _ty: &BclType,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        match (name, args.len()) {
            ("parse", 1) => {
                let text = text_arg(cx, &arg(args, 0));
                Ok(Some(version_value(parse_version(&text)?)?))
            }
            ("tryparse", 2) => {
                let text = text_arg(cx, &arg(args, 0));
                match parse_version(&text) {
                    Ok(parts) => {
                        set_ref(&arg(args, 1), version_value(parts)?);
                        Ok(Some(Value::Bool(true)))
                    }
                    Err(_) => {
                        set_ref(&arg(args, 1), Value::Null);
                        Ok(Some(Value::Bool(false)))
                    }
                }
            }
            _ => Ok(None),
        }
    }

    /// Returns the value of the property with the name.
    fn obj_get(&self, obj: &BclObject, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        let Some(v) = obj.data::<VersionData>() else {
            return Ok(None);
        };
        Ok(Some(match name {
            "major" => Value::Int32(v.parts[0]),
            "minor" => Value::Int32(v.parts[1]),
            "build" => Value::Int32(v.parts[2]),
            "revision" => Value::Int32(v.parts[3]),
            "majorrevision" => Value::Int16((v.parts[3].max(-1) >> 16) as i16),
            "minorrevision" => Value::Int16((v.parts[3].max(-1) & 0xffff) as i16),
            _ => return Ok(None),
        }))
    }

    /// Calls the method with the name on the object.
    fn obj_call(
        &self,
        obj: &BclObject,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Some(v) = obj.data::<VersionData>() else {
            return Ok(None);
        };
        match (name, args.len()) {
            ("tostring", 0) => Ok(Some(Value::string(self.obj_text(obj, cx)))),
            ("tostring", 1) => {
                let count = to_i64(cx, &arg(args, 0))?;
                let available = num_traits::AsPrimitive::<i64>::as_(component_count(&v.parts));
                if !(0..=4).contains(&count) || count > available {
                    return Err(RuntimeError::argument(
                        "Specified argument was out of the range of valid values. (Parameter 'fieldCount')",
                    ));
                }
                Ok(Some(Value::string(version_text(
                    &v.parts,
                    num_traits::AsPrimitive::<usize>::as_(count),
                ))))
            }
            _ => Ok(None),
        }
    }

    /// Returns the text of the object.
    fn obj_text(&self, obj: &BclObject, _cx: &mut dyn CallContext) -> String {
        match obj.data::<VersionData>() {
            Some(v) => version_text(&v.parts, component_count(&v.parts)),
            None => String::new(),
        }
    }

    /// Returns whether the object equals the other value.
    fn obj_equals(&self, obj: &BclObject, other: &Value, _cx: &mut dyn CallContext) -> bool {
        match (obj.data::<VersionData>(), state_of::<VersionData>(other)) {
            (Some(a), Some(b)) => a.parts == b.parts,
            _ => false,
        }
    }

    /// Compares the object with the other value.
    fn obj_compare(
        &self,
        obj: &BclObject,
        other: &Value,
        _cx: &mut dyn CallContext,
    ) -> Option<Ordering> {
        match (obj.data::<VersionData>(), state_of::<VersionData>(other)) {
            (Some(a), Some(b)) => Some(a.parts.cmp(&b.parts)),
            _ => None,
        }
    }

    /// Returns the key under which the object is hashed.
    fn obj_hash_key(&self, obj: &BclObject) -> Option<String> {
        obj.data::<VersionData>()
            .map(|v| format!("version:{}", version_text(&v.parts, 4)))
    }

    /// Returns the descriptions of the static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("Parse", "version Parse(string input)"),
                (
                    "TryParse",
                    "bool TryParse(string input, [ref] version result)",
                ),
            ],
            true,
        )
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("Build", "int Build {get;}"),
                ("Major", "int Major {get;}"),
                ("MajorRevision", "short MajorRevision {get;}"),
                ("Minor", "int Minor {get;}"),
                ("MinorRevision", "short MinorRevision {get;}"),
                ("Revision", "int Revision {get;}"),
                (
                    "CompareTo",
                    "int CompareTo(version value), int CompareTo(System.Object version)",
                ),
                (
                    "Equals",
                    "bool Equals(version obj), bool Equals(System.Object obj)",
                ),
                ("GetHashCode", "int GetHashCode()"),
                (
                    "ToString",
                    "string ToString(), string ToString(int fieldCount)",
                ),
            ],
            false,
        )
    }
}

/// State of a `SemanticVersion`.
pub(crate) struct SemVer {
    major: i32,
    minor: i32,
    patch: i32,
    pre: String,
    build: String,
}

/// Parses the text into a semantic version.
fn parse_semver(text: &str) -> Option<SemVer> {
    let t = text.trim();
    let (core_and_pre, build) = match t.split_once('+') {
        Some((a, b)) => (a, b.to_owned()),
        None => (t, String::new()),
    };
    let (core, pre) = match core_and_pre.split_once('-') {
        Some((a, b)) => (a, b.to_owned()),
        None => (core_and_pre, String::new()),
    };
    let numbers: Vec<&str> = core.split('.').collect();
    if numbers.is_empty()
        || numbers.len() > 3
        || numbers
            .iter()
            .any(|n| n.is_empty() || !n.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    let get = |i: usize| numbers.get(i).map_or(Some(0), |n| n.parse::<i32>().ok());
    let valid_id = |s: &str| {
        s.split('.')
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
    };
    if (!pre.is_empty() && !valid_id(&pre)) || (!build.is_empty() && !valid_id(&build)) {
        return None;
    }
    Some(SemVer {
        major: get(0)?,
        minor: get(1)?,
        patch: get(2)?,
        pre,
        build,
    })
}

/// Formats the semantic version as text.
fn semver_text(v: &SemVer) -> String {
    let mut out = format!("{}.{}.{}", v.major, v.minor, v.patch);
    if !v.pre.is_empty() {
        out.push('-');
        out.push_str(&v.pre);
    }
    if !v.build.is_empty() {
        out.push('+');
        out.push_str(&v.build);
    }
    out
}

/// Compares the two semantic versions by precedence.
fn semver_cmp(a: &SemVer, b: &SemVer) -> Ordering {
    let core = (a.major, a.minor, a.patch).cmp(&(b.major, b.minor, b.patch));
    if core != Ordering::Equal {
        return core;
    }
    match (a.pre.is_empty(), b.pre.is_empty()) {
        (true, true) => return Ordering::Equal,
        (true, false) => return Ordering::Greater,
        (false, true) => return Ordering::Less,
        _ => {}
    }
    let (ia, ib): (Vec<&str>, Vec<&str>) = (a.pre.split('.').collect(), b.pre.split('.').collect());
    for (x, y) in ia.iter().zip(ib.iter()) {
        let order = match (x.parse::<u64>(), y.parse::<u64>()) {
            (Ok(nx), Ok(ny)) => nx.cmp(&ny),
            (Ok(_), Err(_)) => Ordering::Less,
            (Err(_), Ok(_)) => Ordering::Greater,
            (Err(_), Err(_)) => x.cmp(y),
        };
        if order != Ordering::Equal {
            return order;
        }
    }
    ia.len().cmp(&ib.len())
}

/// Builds the semantic version value.
fn semver_value(v: SemVer) -> ValueResult {
    make("System.Management.Automation.SemanticVersion", v)
}

/// `System.Management.Automation.SemanticVersion`.
pub(crate) struct SemVerModule;

impl Module for SemVerModule {
    /// Constructs the semantic version from the arguments.
    fn construct(&self, _ty: &BclType, args: &[Value], cx: &mut dyn CallContext) -> ValueResult {
        match args {
            [one] => {
                let text = text_arg(cx, one);
                match parse_semver(&text) {
                    Some(v) => semver_value(v),
                    None => Err(RuntimeError::argument(
                        "The specified value is not a valid semantic version. (Parameter 'version')",
                    )),
                }
            }
            [major, rest @ ..] if rest.len() <= 4 => {
                let mut numbers = vec![num_traits::AsPrimitive::<i32>::as_(to_i64(cx, major)?)];
                let mut pre = String::new();
                let mut build = String::new();
                for (i, arg) in rest.iter().enumerate() {
                    match i {
                        0 | 1 => {
                            numbers.push(num_traits::AsPrimitive::<i32>::as_(to_i64(cx, arg)?))
                        }
                        2 => pre = text_arg(cx, arg),
                        _ => build = text_arg(cx, arg),
                    }
                }
                while numbers.len() < 3 {
                    numbers.push(0);
                }
                let at = |i: usize| numbers.get(i).copied().unwrap_or(0);
                semver_value(SemVer {
                    major: at(0),
                    minor: at(1),
                    patch: at(2),
                    pre,
                    build,
                })
            }
            _ => Err(crate::util::no_ctor(
                "System.Management.Automation.SemanticVersion",
            )),
        }
    }

    /// Converts the value to a semantic version.
    fn convert_from(
        &self,
        _ty: &BclType,
        value: &Value,
        _cx: &mut dyn CallContext,
    ) -> MemberResult {
        match value {
            Value::String(text) => match parse_semver(text) {
                Some(v) => Ok(Some(semver_value(v)?)),
                None => Err(RuntimeError::invalid_cast(
                    text,
                    "System.String",
                    "System.Management.Automation.SemanticVersion",
                )),
            },
            _ => Ok(None),
        }
    }

    /// Calls the static method with the name.
    fn static_call(
        &self,
        _ty: &BclType,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        match (name, args.len()) {
            ("parse", 1) => {
                let text = text_arg(cx, &arg(args, 0));
                match parse_semver(&text) {
                    Some(v) => Ok(Some(semver_value(v)?)),
                    None => Err(RuntimeError::argument(
                        "The specified value is not a valid semantic version. (Parameter 'version')",
                    )),
                }
            }
            ("tryparse", 2) => {
                let text = text_arg(cx, &arg(args, 0));
                match parse_semver(&text) {
                    Some(v) => {
                        set_ref(&arg(args, 1), semver_value(v)?);
                        Ok(Some(Value::Bool(true)))
                    }
                    None => {
                        set_ref(&arg(args, 1), Value::Null);
                        Ok(Some(Value::Bool(false)))
                    }
                }
            }
            _ => Ok(None),
        }
    }

    /// Returns the value of the property with the name.
    fn obj_get(&self, obj: &BclObject, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        let Some(v) = obj.data::<SemVer>() else {
            return Ok(None);
        };
        Ok(Some(match name {
            "major" => Value::Int32(v.major),
            "minor" => Value::Int32(v.minor),
            "patch" => Value::Int32(v.patch),
            "prereleaselabel" => {
                if v.pre.is_empty() {
                    Value::Null
                } else {
                    Value::string(v.pre.as_str())
                }
            }
            "buildlabel" => {
                if v.build.is_empty() {
                    Value::Null
                } else {
                    Value::string(v.build.as_str())
                }
            }
            _ => return Ok(None),
        }))
    }

    /// Returns the text of the object.
    fn obj_text(&self, obj: &BclObject, _cx: &mut dyn CallContext) -> String {
        obj.data::<SemVer>().map(semver_text).unwrap_or_default()
    }

    /// Returns whether the object equals the other value.
    fn obj_equals(&self, obj: &BclObject, other: &Value, _cx: &mut dyn CallContext) -> bool {
        match (obj.data::<SemVer>(), state_of::<SemVer>(other)) {
            (Some(a), Some(b)) => semver_cmp(a, b) == Ordering::Equal,
            _ => false,
        }
    }

    /// Compares the object with the other value.
    fn obj_compare(
        &self,
        obj: &BclObject,
        other: &Value,
        _cx: &mut dyn CallContext,
    ) -> Option<Ordering> {
        match (obj.data::<SemVer>(), state_of::<SemVer>(other)) {
            (Some(a), Some(b)) => Some(semver_cmp(a, b)),
            _ => None,
        }
    }

    /// Returns the key under which the object is hashed.
    fn obj_hash_key(&self, obj: &BclObject) -> Option<String> {
        obj.data::<SemVer>()
            .map(|v| format!("semver:{}", semver_text(v)))
    }

    /// Returns the descriptions of the static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("Parse", "semver Parse(string version)"),
                (
                    "TryParse",
                    "bool TryParse(string version, [ref] semver result)",
                ),
            ],
            true,
        )
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("Major", "int Major {get;}"),
                ("Minor", "int Minor {get;}"),
                ("Patch", "int Patch {get;}"),
                ("PreReleaseLabel", "string PreReleaseLabel {get;}"),
                ("BuildLabel", "string BuildLabel {get;}"),
                ("CompareTo", "int CompareTo(System.Object value)"),
                ("Equals", "bool Equals(System.Object value)"),
                ("ToString", "string ToString()"),
            ],
            false,
        )
    }
}

/// Percent-encodes everything but the unreserved characters.
pub(crate) fn escape_data(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// Decodes `%XX` sequences as UTF-8.
pub(crate) fn unescape_data(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while let Some(&byte) = bytes.get(i) {
        if byte == b'%' && i + 2 < bytes.len() {
            let hex = bytes
                .get(i + 1..i + 3)
                .and_then(|pair| std::str::from_utf8(pair).ok())
                .unwrap_or("");
            if let Ok(v) = u8::from_str_radix(hex, 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(byte);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Escapes the text for use in a URI.
fn escape_uri_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric()
            || matches!(
                byte,
                b'-' | b'.'
                    | b'_'
                    | b'~'
                    | b'!'
                    | b'*'
                    | b'\''
                    | b'('
                    | b')'
                    | b';'
                    | b':'
                    | b'@'
                    | b'&'
                    | b'='
                    | b'+'
                    | b'$'
                    | b','
                    | b'/'
                    | b'?'
                    | b'#'
                    | b'['
                    | b']'
                    | b'%'
            )
        {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// A parsed absolute or relative URI.
#[derive(Clone, Debug, Default)]
pub(crate) struct UriParts {
    pub(crate) original: String,
    pub(crate) scheme: String,
    pub(crate) user_info: String,
    pub(crate) host: String,
    pub(crate) port: i32,
    pub(crate) path: String,
    pub(crate) query: String,
    pub(crate) fragment: String,
    pub(crate) absolute: bool,
    pub(crate) has_authority: bool,
}

/// The default port of a scheme, -1 when unknown.
pub(crate) fn default_port(scheme: &str) -> i32 {
    match scheme {
        "http" | "ws" => 80,
        "https" | "wss" => 443,
        "ftp" => 21,
        "ssh" | "sftp" => 22,
        "telnet" => 23,
        "smtp" => 25,
        "ldap" => 389,
        "ldaps" => 636,
        "nntp" => 119,
        "gopher" => 70,
        "net.tcp" => 808,
        _ => -1,
    }
}

/// Splits the rest of the URI into the path, the query and the fragment.
fn split_rest(rest: &str) -> (String, String, String) {
    let (before_fragment, fragment) = match rest.split_once('#') {
        Some((a, b)) => (a, format!("#{b}")),
        None => (rest, String::new()),
    };
    let (path, query) = match before_fragment.split_once('?') {
        Some((a, b)) => (a, format!("?{b}")),
        None => (before_fragment, String::new()),
    };
    (path.to_owned(), query, fragment)
}

/// Parses a URI text; `None` when it is not an absolute URI and `relative`
/// is not allowed.
pub(crate) fn parse_uri(text: &str, allow_relative: bool) -> Option<UriParts> {
    let original = text.to_owned();
    let t = text.trim();
    if t.is_empty() {
        return None;
    }
    let bytes = t.as_bytes();
    if let [drive, colon, slash, ..] = bytes
        && drive.is_ascii_alphabetic()
        && *colon == b':'
        && (*slash == b'\\' || *slash == b'/')
    {
        let path = format!("/{}", t.replace('\\', "/"));
        return Some(UriParts {
            original,
            scheme: "file".to_owned(),
            port: -1,
            path,
            absolute: true,
            has_authority: true,
            ..UriParts::default()
        });
    }
    if t.starts_with('/') && !t.starts_with("//") {
        let (path, query, fragment) = split_rest(t);
        if cfg!(unix) {
            return Some(UriParts {
                original,
                scheme: "file".to_owned(),
                port: -1,
                path,
                query,
                fragment,
                absolute: true,
                has_authority: true,
                ..UriParts::default()
            });
        }
        return if allow_relative {
            Some(UriParts {
                original,
                path,
                query,
                fragment,
                port: -1,
                ..UriParts::default()
            })
        } else {
            None
        };
    }
    let scheme_end = t.find(':');
    let scheme = scheme_end.and_then(|i| {
        let s = &t[..i];
        let valid = !s.is_empty()
            && s.bytes().next().is_some_and(|b| b.is_ascii_alphabetic())
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'));
        if valid { Some(s.to_lowercase()) } else { None }
    });
    let Some(scheme) = scheme else {
        if !allow_relative {
            return None;
        }
        let (path, query, fragment) = split_rest(t);
        return Some(UriParts {
            original,
            path,
            query,
            fragment,
            port: -1,
            ..UriParts::default()
        });
    };
    let rest = &t[scheme.len() + 1..];
    if let Some(after) = rest.strip_prefix("//") {
        let end = after.find(['/', '?', '#']).unwrap_or(after.len());
        let authority = &after[..end];
        let tail = &after[end..];
        let (user_info, host_port) = match authority.rsplit_once('@') {
            Some((u, h)) => (u.to_owned(), h),
            None => (String::new(), authority),
        };
        let (host, port) = if let Some(stripped) = host_port.strip_prefix('[') {
            match stripped.split_once(']') {
                Some((h, p)) => (
                    format!("[{h}]"),
                    p.strip_prefix(':')
                        .and_then(|d| d.parse::<i32>().ok())
                        .unwrap_or(-1),
                ),
                None => return None,
            }
        } else {
            match host_port.rsplit_once(':') {
                Some((h, p)) if !p.is_empty() => match p.parse::<i32>() {
                    Ok(n) if (0..=65535).contains(&n) => (h.to_owned(), n),
                    _ => return None,
                },
                Some((h, _)) => (h.to_owned(), -1),
                None => (host_port.to_owned(), -1),
            }
        };
        if host.is_empty() && scheme != "file" {
            return None;
        }
        let (path, query, fragment) = split_rest(tail);
        let port = if port < 0 {
            default_port(&scheme)
        } else {
            port
        };
        return Some(UriParts {
            original,
            scheme,
            user_info,
            host: host.to_lowercase(),
            port,
            path,
            query,
            fragment,
            absolute: true,
            has_authority: true,
        });
    }
    let (path, query, fragment) = split_rest(rest);
    Some(UriParts {
        original,
        scheme,
        port: -1,
        path,
        query,
        fragment,
        absolute: true,
        has_authority: false,
        ..UriParts::default()
    })
}

/// Removes the dot segments from the path.
fn remove_dot_segments(path: &str) -> String {
    let mut output: Vec<&str> = Vec::new();
    let segments: Vec<&str> = path.split('/').collect();
    for (i, segment) in segments.iter().enumerate() {
        match *segment {
            "." => {
                if i == segments.len() - 1 {
                    output.push("");
                }
            }
            ".." => {
                if output.len() > 1 {
                    output.pop();
                }
                if i == segments.len() - 1 {
                    output.push("");
                }
            }
            other => output.push(other),
        }
    }
    output.join("/")
}

/// Resolves `relative` against an absolute `base` (RFC 3986).
pub(crate) fn resolve_uri(base: &UriParts, relative: &str) -> Option<UriParts> {
    if let Some(abs) = parse_uri(relative, false)
        && abs.absolute
        && !relative.starts_with('/')
    {
        return Some(abs);
    }
    let (rel_path, rel_query, rel_fragment) = if let Some(stripped) = relative.strip_prefix("//") {
        let end = stripped.find(['/', '?', '#']).unwrap_or(stripped.len());
        let authority = &stripped[..end];
        let combined = format!("{}://{}{}", base.scheme, authority, &stripped[end..]);
        return parse_uri(&combined, false);
    } else {
        split_rest(relative)
    };
    let mut result = base.clone();
    result.original = String::new();
    result.fragment = rel_fragment;
    if rel_path.is_empty() {
        if rel_query.is_empty() {
            result.query = base.query.clone();
        } else {
            result.query = rel_query;
        }
        return Some(result);
    }
    result.query = rel_query;
    if rel_path.starts_with('/') {
        result.path = remove_dot_segments(&rel_path);
    } else {
        let dir = match base.path.rfind('/') {
            Some(i) => &base.path[..=i],
            None => "/",
        };
        result.path = remove_dot_segments(&format!("{dir}{rel_path}"));
    }
    Some(result)
}

/// Returns the text of the authority of the URI.
fn authority_text(u: &UriParts) -> String {
    let mut out = String::new();
    if !u.user_info.is_empty() {
        out.push_str(&u.user_info);
        out.push('@');
    }
    out.push_str(&u.host);
    if u.port >= 0 && u.port != default_port(&u.scheme) {
        out.push(':');
        out.push_str(&u.port.to_string());
    }
    out
}

/// Returns the absolute text of the URI.
fn absolute_uri(u: &UriParts) -> String {
    if !u.absolute {
        return u.original.clone();
    }
    let path = if u.path.is_empty() && u.has_authority && u.scheme != "file" {
        "/".to_owned()
    } else {
        escape_uri_text(&u.path)
    };
    if u.has_authority {
        format!(
            "{}://{}{}{}{}",
            u.scheme,
            authority_text(u),
            path,
            escape_uri_text(&u.query),
            escape_uri_text(&u.fragment)
        )
    } else {
        format!(
            "{}:{}{}{}",
            u.scheme,
            path,
            escape_uri_text(&u.query),
            escape_uri_text(&u.fragment)
        )
    }
}

/// Builds the URI value from the parts.
fn uri_value(parts: UriParts) -> ValueResult {
    make("System.Uri", UriData(Mutex::new(parts)))
}

/// State of a `Uri`.
pub(crate) struct UriData(Mutex<UriParts>);

/// Builds the error that reports an invalid URI.
fn uri_error(text: &str) -> RuntimeError {
    let _ = text;
    RuntimeError::new(
        "System.UriFormatException",
        "Invalid URI: The format of the URI could not be determined.",
    )
}

/// Returns the kind number given by the value.
fn kind_of(value: Option<&Value>) -> i128 {
    match value {
        Some(Value::Enum(e)) => e.value,
        Some(other) => crate::util::plain_i128(other).unwrap_or(1),
        None => 1,
    }
}

/// Returns the parts of the URI held by the value.
fn parts_of_uri(value: &Value) -> Option<UriParts> {
    state_of::<UriData>(value).map(|d| d.0.lock().clone())
}

/// `System.Uri`.
pub(crate) struct UriModule;

impl Module for UriModule {
    /// Constructs the URI from the arguments.
    fn construct(&self, _ty: &BclType, args: &[Value], cx: &mut dyn CallContext) -> ValueResult {
        match args {
            [one] | [one, _] if !matches!(args.get(1), Some(Value::String(_))) => {
                let text = text_arg(cx, one);
                let kind = kind_of(args.get(1));
                if kind == 2 {
                    let (path, query, fragment) = split_rest(&text);
                    return uri_value(UriParts {
                        original: text.clone(),
                        path,
                        query,
                        fragment,
                        port: -1,
                        ..UriParts::default()
                    });
                }
                match parse_uri(&text, kind != 1) {
                    Some(p) if p.absolute || kind != 1 => uri_value(p),
                    _ => Err(uri_error(&text)),
                }
            }
            [base, relative] => {
                let base_parts = parts_of_uri(base).ok_or_else(|| uri_error(""))?;
                let rel = text_arg(cx, relative);
                match resolve_uri(&base_parts, &rel) {
                    Some(p) => uri_value(p),
                    None => Err(uri_error(&rel)),
                }
            }
            _ => Err(crate::util::no_ctor("System.Uri")),
        }
    }

    /// Converts the value to a URI.
    fn convert_from(
        &self,
        _ty: &BclType,
        value: &Value,
        _cx: &mut dyn CallContext,
    ) -> MemberResult {
        match value {
            Value::String(text) => match parse_uri(text, true) {
                Some(p) => Ok(Some(uri_value(p)?)),
                None => Err(RuntimeError::invalid_cast(
                    text,
                    "System.String",
                    "System.Uri",
                )),
            },
            _ => Ok(None),
        }
    }

    /// Returns the value of the static member with the name.
    fn static_get(&self, _ty: &BclType, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        Ok(match name {
            "urischemehttp" => Some(Value::string("http")),
            "urischemehttps" => Some(Value::string("https")),
            "urischemefile" => Some(Value::string("file")),
            "urischemeftp" => Some(Value::string("ftp")),
            "urischememailto" => Some(Value::string("mailto")),
            "urischemews" => Some(Value::string("ws")),
            "urischemewss" => Some(Value::string("wss")),
            "schemedelimiter" => Some(Value::string("://")),
            _ => None,
        })
    }

    /// Calls the static method with the name.
    fn static_call(
        &self,
        _ty: &BclType,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        match (name, args.len()) {
            ("escapedatastring", 1) => {
                if arg(args, 0).is_null() {
                    return Err(arg_null("stringToEscape"));
                }
                Ok(Some(Value::string(escape_data(&text_arg(
                    cx,
                    &arg(args, 0),
                )))))
            }
            ("unescapedatastring", 1) => {
                if arg(args, 0).is_null() {
                    return Err(arg_null("stringToUnescape"));
                }
                Ok(Some(Value::string(unescape_data(&text_arg(
                    cx,
                    &arg(args, 0),
                )))))
            }
            ("escapeuristring", 1) => Ok(Some(Value::string(escape_uri_text(&text_arg(
                cx,
                &arg(args, 0),
            ))))),
            ("iswellformeduristring", 2) => {
                let text = text_arg(cx, &arg(args, 0));
                let kind = kind_of(args.get(1));
                let ok = !text.contains(' ')
                    && parse_uri(&text, kind != 1).is_some_and(|p| p.absolute || kind != 1);
                Ok(Some(Value::Bool(ok)))
            }
            ("trycreate", 3) => {
                let last = 2;
                match &arg(args, 0) {
                    Value::Instance(_) => {
                        let base = parts_of_uri(&arg(args, 0));
                        let rel = text_arg(cx, &arg(args, 1));
                        match base.and_then(|b| resolve_uri(&b, &rel)) {
                            Some(p) => {
                                set_ref(&arg(args, last), uri_value(p)?);
                                Ok(Some(Value::Bool(true)))
                            }
                            None => {
                                set_ref(&arg(args, last), Value::Null);
                                Ok(Some(Value::Bool(false)))
                            }
                        }
                    }
                    other => {
                        let text = text_arg(cx, other);
                        let kind = kind_of(args.get(1));
                        match parse_uri(&text, kind != 1) {
                            Some(p) if p.absolute || kind != 1 => {
                                set_ref(&arg(args, last), uri_value(p)?);
                                Ok(Some(Value::Bool(true)))
                            }
                            _ => {
                                set_ref(&arg(args, last), Value::Null);
                                Ok(Some(Value::Bool(false)))
                            }
                        }
                    }
                }
            }
            ("checkschemename", 1) => {
                let text = text_arg(cx, &arg(args, 0));
                let ok = !text.is_empty()
                    && text.bytes().next().is_some_and(|b| b.is_ascii_alphabetic())
                    && text
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'));
                Ok(Some(Value::Bool(ok)))
            }
            _ => Ok(None),
        }
    }

    /// Returns the value of the property with the name.
    fn obj_get(&self, obj: &BclObject, name: &str, cx: &mut dyn CallContext) -> MemberResult {
        let Some(data) = obj.data::<UriData>() else {
            return Ok(None);
        };
        let u = data.0.lock().clone();
        let not_absolute = || {
            RuntimeError::invalid_operation("This operation is not supported for a relative URI.")
        };
        let value = match name {
            "originalstring" => Value::string(u.original.as_str()),
            "isabsoluteuri" => Value::Bool(u.absolute),
            "scheme" => {
                if !u.absolute {
                    return Err(not_absolute());
                }
                Value::string(u.scheme.as_str())
            }
            "host" | "dnssafehost" => {
                if !u.absolute {
                    return Err(not_absolute());
                }
                Value::string(u.host.as_str())
            }
            "port" => {
                if !u.absolute {
                    return Err(not_absolute());
                }
                Value::Int32(u.port)
            }
            "isdefaultport" => Value::Bool(u.port == default_port(&u.scheme)),
            "absolutepath" | "localpath" => {
                if !u.absolute {
                    return Err(not_absolute());
                }
                let path = if u.path.is_empty() && u.scheme != "file" {
                    "/".to_owned()
                } else {
                    u.path.clone()
                };
                if name == "localpath" {
                    Value::string(unescape_data(&path))
                } else {
                    Value::string(escape_uri_text(&path))
                }
            }
            "query" => Value::string(escape_uri_text(&u.query)),
            "fragment" => Value::string(escape_uri_text(&u.fragment)),
            "pathandquery" => {
                if !u.absolute {
                    return Err(not_absolute());
                }
                let path = if u.path.is_empty() {
                    "/".to_owned()
                } else {
                    u.path.clone()
                };
                Value::string(escape_uri_text(&format!("{path}{}", u.query)))
            }
            "absoluteuri" => {
                if !u.absolute {
                    return Err(not_absolute());
                }
                Value::string(absolute_uri(&u))
            }
            "authority" => Value::string(authority_text(&u)),
            "userinfo" => Value::string(u.user_info.as_str()),
            "isfile" => Value::Bool(u.scheme == "file"),
            "isunc" => Value::Bool(false),
            "isloopback" => Value::Bool(matches!(
                u.host.as_str(),
                "localhost" | "127.0.0.1" | "[::1]"
            )),
            "userescaped" => Value::Bool(false),
            "segments" => {
                let path = if u.path.is_empty() && u.has_authority {
                    "/".to_owned()
                } else {
                    u.path.clone()
                };
                let mut segments: Vec<String> = Vec::new();
                let mut current = String::new();
                for ch in path.chars() {
                    current.push(ch);
                    if ch == '/' {
                        segments.push(std::mem::take(&mut current));
                    }
                }
                if !current.is_empty() {
                    segments.push(current);
                }
                string_array(cx, &segments)
            }
            _ => return Ok(None),
        };
        Ok(Some(value))
    }

    /// Calls the method with the name on the object.
    fn obj_call(
        &self,
        obj: &BclObject,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Some(data) = obj.data::<UriData>() else {
            return Ok(None);
        };
        let u = data.0.lock().clone();
        match (name, args.len()) {
            ("getleftpart", 1) => {
                let part = crate::util::plain_i128(&arg(args, 0)).unwrap_or(0);
                let authority = authority_text(&u);
                let text = match part {
                    0 => format!("{}:{}", u.scheme, if u.has_authority { "//" } else { "" }),
                    1 => format!("{}://{}", u.scheme, authority),
                    2 => format!("{}://{}{}", u.scheme, authority, escape_uri_text(&u.path)),
                    _ => format!(
                        "{}://{}{}{}",
                        u.scheme,
                        authority,
                        escape_uri_text(&u.path),
                        escape_uri_text(&u.query)
                    ),
                };
                Ok(Some(Value::string(text)))
            }
            ("makerelativeuri", 1) => {
                let other =
                    parts_of_uri(&arg(args, 0)).ok_or_else(|| no_overload("MakeRelativeUri", 1))?;
                if other.scheme != u.scheme || other.host != u.host || other.port != u.port {
                    return Ok(Some(uri_value(other)?));
                }
                let base_dir: Vec<&str> = u
                    .path
                    .rsplit_once('/')
                    .map_or("", |(d, _)| d)
                    .split('/')
                    .collect();
                let target: Vec<&str> = other.path.split('/').collect();
                let mut common = 0;
                while common < base_dir.len()
                    && common + 1 < target.len()
                    && base_dir.get(common) == target.get(common)
                {
                    common += 1;
                }
                let ups = base_dir.len() - common;
                let mut rel = "../".repeat(ups);
                rel.push_str(&target.get(common..).unwrap_or_default().join("/"));
                rel.push_str(&other.query);
                rel.push_str(&other.fragment);
                Ok(Some(uri_value(UriParts {
                    original: rel.clone(),
                    path: rel,
                    port: -1,
                    ..UriParts::default()
                })?))
            }
            ("isbaseof", 1) => {
                let other =
                    parts_of_uri(&arg(args, 0)).ok_or_else(|| no_overload("IsBaseOf", 1))?;
                let dir = u.path.rsplit_once('/').map_or("", |(d, _)| d);
                Ok(Some(Value::Bool(
                    other.scheme == u.scheme
                        && other.host == u.host
                        && other.port == u.port
                        && other.path.starts_with(&format!("{dir}/")),
                )))
            }
            ("tostring", 0) => Ok(Some(Value::string(self.obj_text(obj, cx)))),
            _ => Ok(None),
        }
    }

    /// Returns the text of the object.
    fn obj_text(&self, obj: &BclObject, _cx: &mut dyn CallContext) -> String {
        match obj.data::<UriData>() {
            Some(d) => {
                let u = d.0.lock();
                if u.absolute {
                    unescape_data(&absolute_uri(&u))
                } else {
                    u.original.clone()
                }
            }
            None => String::new(),
        }
    }

    /// Returns whether the object equals the other value.
    fn obj_equals(&self, obj: &BclObject, other: &Value, _cx: &mut dyn CallContext) -> bool {
        match (obj.data::<UriData>(), parts_of_uri(other)) {
            (Some(a), Some(b)) => {
                let a = a.0.lock().clone();
                if a.absolute && b.absolute {
                    absolute_uri(&a) == absolute_uri(&b)
                } else {
                    a.original == b.original
                }
            }
            _ => false,
        }
    }

    /// Returns the key under which the object is hashed.
    fn obj_hash_key(&self, obj: &BclObject) -> Option<String> {
        obj.data::<UriData>().map(|d| {
            let u = d.0.lock();
            format!("uri:{}", absolute_uri(&u))
        })
    }

    /// Returns the descriptions of the static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("UriSchemeHttp", "string UriSchemeHttp {get;}"),
                ("UriSchemeHttps", "string UriSchemeHttps {get;}"),
                ("UriSchemeFile", "string UriSchemeFile {get;}"),
                (
                    "EscapeDataString",
                    "string EscapeDataString(string stringToEscape)",
                ),
                (
                    "UnescapeDataString",
                    "string UnescapeDataString(string stringToUnescape)",
                ),
                (
                    "EscapeUriString",
                    "string EscapeUriString(string stringToEscape)",
                ),
                (
                    "IsWellFormedUriString",
                    "bool IsWellFormedUriString(string uriString, System.UriKind uriKind)",
                ),
                (
                    "TryCreate",
                    "bool TryCreate(string uriString, System.UriKind uriKind, [ref] uri result), bool TryCreate(uri baseUri, string relativeUri, [ref] uri result)",
                ),
                ("CheckSchemeName", "bool CheckSchemeName(string schemeName)"),
            ],
            true,
        )
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("AbsolutePath", "string AbsolutePath {get;}"),
                ("AbsoluteUri", "string AbsoluteUri {get;}"),
                ("Authority", "string Authority {get;}"),
                ("DnsSafeHost", "string DnsSafeHost {get;}"),
                ("Fragment", "string Fragment {get;}"),
                ("Host", "string Host {get;}"),
                ("IsAbsoluteUri", "bool IsAbsoluteUri {get;}"),
                ("IsDefaultPort", "bool IsDefaultPort {get;}"),
                ("IsFile", "bool IsFile {get;}"),
                ("IsLoopback", "bool IsLoopback {get;}"),
                ("IsUnc", "bool IsUnc {get;}"),
                ("LocalPath", "string LocalPath {get;}"),
                ("OriginalString", "string OriginalString {get;}"),
                ("PathAndQuery", "string PathAndQuery {get;}"),
                ("Port", "int Port {get;}"),
                ("Query", "string Query {get;}"),
                ("Scheme", "string Scheme {get;}"),
                ("Segments", "string[] Segments {get;}"),
                ("UserInfo", "string UserInfo {get;}"),
                ("Equals", "bool Equals(System.Object comparand)"),
                ("GetLeftPart", "string GetLeftPart(System.UriPartial part)"),
                ("IsBaseOf", "bool IsBaseOf(uri uri)"),
                ("MakeRelativeUri", "uri MakeRelativeUri(uri uri)"),
                ("ToString", "string ToString()"),
            ],
            false,
        )
    }
}

/// State of a `UriBuilder`.
pub(crate) struct BuilderData(Mutex<UriParts>);

/// Returns the URI text of the builder parts.
fn builder_uri_text(u: &UriParts) -> String {
    let mut copy = u.clone();
    copy.absolute = true;
    copy.has_authority = true;
    if copy.path.is_empty() {
        copy.path = "/".to_owned();
    }
    absolute_uri(&copy)
}

/// Builds the URI builder value from the parts.
fn builder_value(parts: UriParts) -> ValueResult {
    make("System.UriBuilder", BuilderData(Mutex::new(parts)))
}

/// `System.UriBuilder`.
pub(crate) struct UriBuilderModule;

impl Module for UriBuilderModule {
    /// Constructs the URI builder from the arguments.
    fn construct(&self, _ty: &BclType, args: &[Value], cx: &mut dyn CallContext) -> ValueResult {
        let base = UriParts {
            scheme: "http".to_owned(),
            host: "localhost".to_owned(),
            port: -1,
            path: "/".to_owned(),
            absolute: true,
            has_authority: true,
            ..UriParts::default()
        };
        match args {
            [] => builder_value(base),
            [one] => {
                let parts = match parts_of_uri(one) {
                    Some(p) => p,
                    None => {
                        let text = text_arg(cx, one);
                        parse_uri(&text, false).ok_or_else(|| uri_error(&text))?
                    }
                };
                builder_value(parts)
            }
            [scheme, host, rest @ ..] if rest.len() <= 2 => {
                let mut parts = base;
                parts.scheme = text_arg(cx, scheme).to_lowercase();
                parts.host = text_arg(cx, host);
                if let Some(port) = rest.first() {
                    parts.port = i32::try_from(to_i64(cx, port)?)
                        .map_err(|_| crate::util::arg_range("port"))?;
                }
                if let Some(path) = rest.get(1) {
                    parts.path = text_arg(cx, path);
                }
                builder_value(parts)
            }
            _ => Err(crate::util::no_ctor("System.UriBuilder")),
        }
    }

    /// Returns the value of the property with the name.
    fn obj_get(&self, obj: &BclObject, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        let Some(d) = obj.data::<BuilderData>() else {
            return Ok(None);
        };
        let u = d.0.lock().clone();
        Ok(Some(match name {
            "scheme" => Value::string(u.scheme.as_str()),
            "host" => Value::string(u.host.as_str()),
            "port" => Value::Int32(u.port),
            "path" => Value::string(u.path.as_str()),
            "query" => Value::string(u.query.as_str()),
            "fragment" => Value::string(u.fragment.as_str()),
            "username" => Value::string(u.user_info.split(':').next().unwrap_or("")),
            "password" => Value::string(u.user_info.split_once(':').map_or("", |(_, p)| p)),
            "uri" => {
                let text = builder_uri_text(&u);
                match parse_uri(&text, false) {
                    Some(p) => uri_value(p)?,
                    None => return Err(uri_error(&text)),
                }
            }
            _ => return Ok(None),
        }))
    }

    /// Sets the property with the name to the value.
    fn obj_set(
        &self,
        obj: &BclObject,
        name: &str,
        value: Value,
        cx: &mut dyn CallContext,
    ) -> Result<bool, RuntimeError> {
        let Some(d) = obj.data::<BuilderData>() else {
            return Ok(false);
        };
        let mut u = d.0.lock();
        match name {
            "scheme" => u.scheme = text_arg(cx, &value).to_lowercase(),
            "host" => u.host = text_arg(cx, &value),
            "port" => {
                let n = to_i64(cx, &value)?;
                if !(-1..=65535).contains(&n) {
                    return Err(crate::util::arg_range("value"));
                }
                u.port = num_traits::AsPrimitive::<i32>::as_(n);
            }
            "path" => {
                let text = text_arg(cx, &value);
                u.path = if text.starts_with('/') {
                    text
                } else {
                    format!("/{text}")
                };
            }
            "query" => {
                let text = text_arg(cx, &value);
                u.query = if text.is_empty() || text.starts_with('?') {
                    text
                } else {
                    format!("?{text}")
                };
            }
            "fragment" => {
                let text = text_arg(cx, &value);
                u.fragment = if text.is_empty() || text.starts_with('#') {
                    text
                } else {
                    format!("#{text}")
                };
            }
            "username" => {
                let password = u
                    .user_info
                    .split_once(':')
                    .map_or(String::new(), |(_, p)| p.to_owned());
                let user = text_arg(cx, &value);
                u.user_info = if password.is_empty() {
                    user
                } else {
                    format!("{user}:{password}")
                };
            }
            "password" => {
                let user = u.user_info.split(':').next().unwrap_or("").to_owned();
                let password = text_arg(cx, &value);
                u.user_info = if password.is_empty() {
                    user
                } else {
                    format!("{user}:{password}")
                };
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// Returns the text of the object.
    fn obj_text(&self, obj: &BclObject, _cx: &mut dyn CallContext) -> String {
        match obj.data::<BuilderData>() {
            Some(d) => builder_uri_text(&d.0.lock()),
            None => String::new(),
        }
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("Fragment", "string Fragment {get;set;}"),
                ("Host", "string Host {get;set;}"),
                ("Password", "string Password {get;set;}"),
                ("Path", "string Path {get;set;}"),
                ("Port", "int Port {get;set;}"),
                ("Query", "string Query {get;set;}"),
                ("Scheme", "string Scheme {get;set;}"),
                ("Uri", "uri Uri {get;}"),
                ("UserName", "string UserName {get;set;}"),
                ("ToString", "string ToString()"),
            ],
            false,
        )
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
