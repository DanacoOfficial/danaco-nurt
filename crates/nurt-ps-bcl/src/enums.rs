// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-bcl::enums
// Responsibility:   Enum types of the base class library and System.Enum.
// Dependencies:     nurt-ps-runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Enum types: the value tables, the generic enum module and the static
//! methods of `System.Enum`.

use nurt_ps_runtime::context::CallContext;
use nurt_ps_runtime::error::RuntimeError;
use nurt_ps_runtime::types::MemberInfo;
use nurt_ps_runtime::value::{EnumValue, Value, arg, fold_case};

use crate::base::{BclType, MemberResult, Module, defs, type_ref};
use crate::util::{enum_arg, enum_value, no_overload, plain_i128, set_ref, text_arg};

type Table = &'static [(&'static str, i128)];

pub(crate) const STRING_COMPARISON: Table = &[
    ("CurrentCulture", 0),
    ("CurrentCultureIgnoreCase", 1),
    ("InvariantCulture", 2),
    ("InvariantCultureIgnoreCase", 3),
    ("Ordinal", 4),
    ("OrdinalIgnoreCase", 5),
];
pub(crate) const MIDPOINT_ROUNDING: Table = &[
    ("ToEven", 0),
    ("AwayFromZero", 1),
    ("ToZero", 2),
    ("ToNegativeInfinity", 3),
    ("ToPositiveInfinity", 4),
];
pub(crate) const DAY_OF_WEEK: Table = &[
    ("Sunday", 0),
    ("Monday", 1),
    ("Tuesday", 2),
    ("Wednesday", 3),
    ("Thursday", 4),
    ("Friday", 5),
    ("Saturday", 6),
];
pub(crate) const DATE_TIME_KIND: Table = &[("Unspecified", 0), ("Utc", 1), ("Local", 2)];
pub(crate) const STRING_SPLIT_OPTIONS: Table =
    &[("None", 0), ("RemoveEmptyEntries", 1), ("TrimEntries", 2)];
pub(crate) const CONSOLE_COLOR: Table = &[
    ("Black", 0),
    ("DarkBlue", 1),
    ("DarkGreen", 2),
    ("DarkCyan", 3),
    ("DarkRed", 4),
    ("DarkMagenta", 5),
    ("DarkYellow", 6),
    ("Gray", 7),
    ("DarkGray", 8),
    ("Blue", 9),
    ("Green", 10),
    ("Cyan", 11),
    ("Red", 12),
    ("Magenta", 13),
    ("Yellow", 14),
    ("White", 15),
];
pub(crate) const SPECIAL_FOLDER: Table = &[
    ("Desktop", 0),
    ("Programs", 2),
    ("MyDocuments", 5),
    ("Personal", 5),
    ("Favorites", 6),
    ("Startup", 7),
    ("Recent", 8),
    ("SendTo", 9),
    ("StartMenu", 11),
    ("MyMusic", 13),
    ("MyVideos", 14),
    ("DesktopDirectory", 16),
    ("MyComputer", 17),
    ("NetworkShortcuts", 19),
    ("Fonts", 20),
    ("Templates", 21),
    ("CommonStartMenu", 22),
    ("CommonPrograms", 23),
    ("CommonStartup", 24),
    ("CommonDesktopDirectory", 25),
    ("ApplicationData", 26),
    ("PrinterShortcuts", 27),
    ("LocalApplicationData", 28),
    ("InternetCache", 32),
    ("Cookies", 33),
    ("History", 34),
    ("CommonApplicationData", 35),
    ("Windows", 36),
    ("System", 37),
    ("ProgramFiles", 38),
    ("MyPictures", 39),
    ("UserProfile", 40),
    ("SystemX86", 41),
    ("ProgramFilesX86", 42),
    ("CommonProgramFiles", 43),
    ("CommonProgramFilesX86", 44),
    ("CommonTemplates", 45),
    ("CommonDocuments", 46),
    ("CommonAdminTools", 47),
    ("AdminTools", 48),
    ("CommonMusic", 53),
    ("CommonPictures", 54),
    ("CommonVideos", 55),
    ("Resources", 56),
    ("LocalizedResources", 57),
    ("CommonOemLinks", 58),
    ("CDBurning", 59),
];
pub(crate) const SPECIAL_FOLDER_OPTION: Table =
    &[("None", 0), ("DoNotVerify", 16384), ("Create", 32768)];
pub(crate) const FILE_MODE: Table = &[
    ("CreateNew", 1),
    ("Create", 2),
    ("Open", 3),
    ("OpenOrCreate", 4),
    ("Truncate", 5),
    ("Append", 6),
];
pub(crate) const FILE_ACCESS: Table = &[("Read", 1), ("Write", 2), ("ReadWrite", 3)];
pub(crate) const FILE_SHARE: Table = &[
    ("None", 0),
    ("Read", 1),
    ("Write", 2),
    ("ReadWrite", 3),
    ("Delete", 4),
    ("Inheritable", 16),
];
pub(crate) const SEARCH_OPTION: Table = &[("TopDirectoryOnly", 0), ("AllDirectories", 1)];
pub(crate) const SEEK_ORIGIN: Table = &[("Begin", 0), ("Current", 1), ("End", 2)];
pub(crate) const FILE_ATTRIBUTES: Table = &[
    ("ReadOnly", 1),
    ("Hidden", 2),
    ("System", 4),
    ("Directory", 16),
    ("Archive", 32),
    ("Device", 64),
    ("Normal", 128),
    ("Temporary", 256),
    ("SparseFile", 512),
    ("ReparsePoint", 1024),
    ("Compressed", 2048),
    ("Offline", 4096),
    ("NotContentIndexed", 8192),
    ("Encrypted", 16384),
];
pub(crate) const REGEX_OPTIONS: Table = &[
    ("None", 0),
    ("IgnoreCase", 1),
    ("Multiline", 2),
    ("ExplicitCapture", 4),
    ("Compiled", 8),
    ("Singleline", 16),
    ("IgnorePatternWhitespace", 32),
    ("RightToLeft", 64),
    ("ECMAScript", 256),
    ("CultureInvariant", 512),
    ("NonBacktracking", 1024),
];
pub(crate) const NUMBER_STYLES: Table = &[
    ("None", 0),
    ("AllowLeadingWhite", 1),
    ("AllowTrailingWhite", 2),
    ("AllowLeadingSign", 4),
    ("AllowTrailingSign", 8),
    ("AllowParentheses", 16),
    ("AllowDecimalPoint", 32),
    ("AllowThousands", 64),
    ("AllowExponent", 128),
    ("AllowCurrencySymbol", 256),
    ("AllowHexSpecifier", 512),
    ("Integer", 7),
    ("HexNumber", 515),
    ("Number", 111),
    ("Float", 167),
    ("Currency", 383),
    ("Any", 511),
];
pub(crate) const DATE_TIME_STYLES: Table = &[
    ("None", 0),
    ("AllowLeadingWhite", 1),
    ("AllowTrailingWhite", 2),
    ("AllowInnerWhite", 4),
    ("AllowWhiteSpaces", 7),
    ("NoCurrentDateDefault", 8),
    ("AdjustToUniversal", 16),
    ("AssumeLocal", 32),
    ("AssumeUniversal", 64),
    ("RoundtripKind", 128),
];
pub(crate) const URI_KIND: Table = &[("RelativeOrAbsolute", 0), ("Absolute", 1), ("Relative", 2)];
pub(crate) const URI_PARTIAL: Table = &[("Scheme", 0), ("Authority", 1), ("Path", 2), ("Query", 3)];
pub(crate) const BASE64_OPTIONS: Table = &[("None", 0), ("InsertLineBreaks", 1)];
pub(crate) const ENV_TARGET: Table = &[("Process", 0), ("User", 1), ("Machine", 2)];
pub(crate) const CIPHER_MODE: Table = &[("CBC", 1), ("ECB", 2), ("OFB", 3), ("CFB", 4), ("CTS", 5)];
pub(crate) const PADDING_MODE: Table = &[
    ("None", 1),
    ("PKCS7", 2),
    ("Zeros", 3),
    ("ANSIX923", 4),
    ("ISO10126", 5),
];
pub(crate) const SECURITY_PROTOCOL: Table = &[
    ("SystemDefault", 0),
    ("Ssl3", 48),
    ("Tls", 192),
    ("Tls11", 768),
    ("Tls12", 3072),
    ("Tls13", 12288),
];
pub(crate) const ADDRESS_FAMILY: Table = &[
    ("Unspecified", 0),
    ("Unix", 1),
    ("InterNetwork", 2),
    ("InterNetworkV6", 23),
];
pub(crate) const HTTP_STATUS: Table = &[
    ("Continue", 100),
    ("SwitchingProtocols", 101),
    ("OK", 200),
    ("Created", 201),
    ("Accepted", 202),
    ("NoContent", 204),
    ("ResetContent", 205),
    ("PartialContent", 206),
    ("MovedPermanently", 301),
    ("Found", 302),
    ("SeeOther", 303),
    ("NotModified", 304),
    ("TemporaryRedirect", 307),
    ("PermanentRedirect", 308),
    ("BadRequest", 400),
    ("Unauthorized", 401),
    ("Forbidden", 403),
    ("NotFound", 404),
    ("MethodNotAllowed", 405),
    ("NotAcceptable", 406),
    ("RequestTimeout", 408),
    ("Conflict", 409),
    ("Gone", 410),
    ("UnprocessableEntity", 422),
    ("TooManyRequests", 429),
    ("InternalServerError", 500),
    ("NotImplemented", 501),
    ("BadGateway", 502),
    ("ServiceUnavailable", 503),
    ("GatewayTimeout", 504),
];
pub(crate) const WINDOW_STYLE: Table = &[
    ("Normal", 0),
    ("Hidden", 1),
    ("Minimized", 2),
    ("Maximized", 3),
];
pub(crate) const GC_MODE: Table = &[("Default", 0), ("Forced", 1), ("Optimized", 2)];
pub(crate) const NORMALIZATION_FORM: Table =
    &[("FormC", 1), ("FormD", 2), ("FormKC", 5), ("FormKD", 6)];
pub(crate) const PLATFORM_ID: Table = &[("Win32NT", 2), ("Unix", 4), ("MacOSX", 6)];
pub(crate) const IP_STATUS: Table = &[
    ("Success", 0),
    ("DestinationNetworkUnreachable", 11002),
    ("DestinationHostUnreachable", 11003),
    ("TimedOut", 11010),
];
pub(crate) const NODE_TYPE: Table = &[
    ("None", 0),
    ("Element", 1),
    ("Attribute", 2),
    ("Text", 3),
    ("CDATA", 4),
    ("EntityReference", 5),
    ("Entity", 6),
    ("ProcessingInstruction", 7),
    ("Comment", 8),
    ("Document", 9),
    ("DocumentType", 10),
    ("DocumentFragment", 11),
    ("Notation", 12),
    ("Whitespace", 13),
    ("SignificantWhitespace", 14),
    ("EndElement", 15),
    ("EndEntity", 16),
    ("XmlDeclaration", 17),
];
pub(crate) const WILDCARD_OPTIONS: Table = &[
    ("None", 0),
    ("Compiled", 1),
    ("IgnoreCase", 4),
    ("CultureInvariant", 8),
];
pub(crate) const DRIVE_TYPE: Table = &[
    ("Unknown", 0),
    ("NoRootDirectory", 1),
    ("Removable", 2),
    ("Fixed", 3),
    ("Network", 4),
    ("CDRom", 5),
    ("Ram", 6),
];

/// The text of an enum value: the name, the names of the set flags joined
/// with `, `, or the number.
pub(crate) fn enum_text(values: Table, flags: bool, number: i128) -> String {
    if let Some((name, _)) = values.iter().find(|(_, v)| *v == number) {
        return (*name).to_owned();
    }
    if flags && number != 0 {
        let mut parts: Vec<(&str, i128)> = values
            .iter()
            .filter(|(_, v)| *v != 0 && (number & *v) == *v)
            .map(|(n, v)| (*n, *v))
            .collect();
        parts.sort_by_key(|(_, v)| *v);
        let covered = parts.iter().fold(0i128, |acc, (_, v)| acc | *v);
        if covered == number && !parts.is_empty() {
            let names: Vec<&str> = parts.iter().map(|(n, _)| *n).collect();
            return names.join(", ");
        }
    }
    number.to_string()
}

/// A generic enum type with a value table.
pub(crate) struct EnumModule {
    /// Names and numbers in declaration order.
    pub(crate) values: Table,
    /// Whether the enum has the `[Flags()]` attribute.
    pub(crate) flags: bool,
}

impl Module for EnumModule {
    /// Returns the value of the static member with the name.
    fn static_get(&self, ty: &BclType, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        let wanted = fold_case(name);
        Ok(self
            .values
            .iter()
            .find(|(n, _)| fold_case(n) == wanted)
            .map(|(_, v)| enum_value(&ty.name, *v)))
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
            ("parse", 1 | 2) => {
                let ignore_case = args.len() == 2 && crate::util::to_bool(cx, &arg(args, 1));
                let text = text_arg(cx, &arg(args, 0));
                match parse_text(self.values, &text, ignore_case) {
                    Some(n) => Ok(Some(enum_value(&ty.name, n))),
                    None => Err(not_found(&text)),
                }
            }
            ("tryparse", 2 | 3) => {
                let ignore_case = args.len() == 3 && crate::util::to_bool(cx, &arg(args, 1));
                let text = text_arg(cx, &arg(args, 0));
                let last = args.len() - 1;
                match parse_text(self.values, &text, ignore_case) {
                    Some(n) => {
                        set_ref(&arg(args, last), enum_value(&ty.name, n));
                        Ok(Some(Value::Bool(true)))
                    }
                    None => {
                        set_ref(&arg(args, last), enum_value(&ty.name, 0));
                        Ok(Some(Value::Bool(false)))
                    }
                }
            }
            _ => Ok(None),
        }
    }

    /// Calls the method with the name on the target.
    fn call(
        &self,
        ty: &BclType,
        target: &Value,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Value::Enum(EnumValue { value, .. }) = target else {
            return Ok(None);
        };
        match (name, args.len()) {
            ("hasflag", 1) => {
                let flag = enum_arg(&arg(args, 0), self.values).unwrap_or(0);
                Ok(Some(Value::Bool((*value & flag) == flag)))
            }
            ("tostring", 0) => Ok(Some(Value::string(enum_text(
                self.values,
                self.flags,
                *value,
            )))),
            ("tostring", 1) => {
                let fmt = text_arg(cx, &arg(args, 0));
                let text = match fmt.to_ascii_lowercase().as_str() {
                    "d" => value.to_string(),
                    "x" => {
                        let t = format!("{value:x}");
                        if fmt == "X" { t.to_uppercase() } else { t }
                    }
                    _ => enum_text(self.values, self.flags, *value),
                };
                Ok(Some(Value::string(text)))
            }
            ("gettypecode", 0) => Ok(Some(Value::Int32(9))),
            _ => {
                let _ = ty;
                Ok(None)
            }
        }
    }

    /// Returns the names and the values of the enumeration.
    fn enum_values(&self) -> Option<Vec<(String, i128)>> {
        Some(
            self.values
                .iter()
                .map(|(n, v)| ((*n).to_owned(), *v))
                .collect(),
        )
    }

    /// Returns whether the enumeration is a set of flags.
    fn is_flags(&self) -> bool {
        self.flags
    }

    /// Returns the descriptions of the static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        let mut members: Vec<MemberInfo> = self
            .values
            .iter()
            .map(|(n, _)| {
                MemberInfo::property(n, &format!("static enum {n} {{get;}}")).into_static()
            })
            .collect();
        members
            .push(MemberInfo::method("Parse", "System.Object Parse(string value)").into_static());
        members.push(
            MemberInfo::method(
                "TryParse",
                "bool TryParse(string value, [ref] System.Object result)",
            )
            .into_static(),
        );
        members
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("HasFlag", "bool HasFlag(System.Enum flag)"),
                (
                    "ToString",
                    "string ToString(), string ToString(string format)",
                ),
                ("CompareTo", "int CompareTo(System.Object target)"),
                ("Equals", "bool Equals(System.Object obj)"),
            ],
            false,
        )
    }
}

/// Builds the error that reports that the requested value was not found.
fn not_found(text: &str) -> RuntimeError {
    RuntimeError::argument(format!("Requested value '{text}' was not found."))
}

/// Parses the text into a value of the enumeration.
fn parse_text(values: Table, text: &str, ignore_case: bool) -> Option<i128> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(n) = trimmed.parse::<i128>() {
        return Some(n);
    }
    let mut total: i128 = 0;
    for part in trimmed.split(',') {
        let part = part.trim();
        let hit = values.iter().find(|(n, _)| {
            if ignore_case {
                fold_case(n) == fold_case(part)
            } else {
                *n == part
            }
        })?;
        total |= hit.1;
    }
    Some(total)
}

/// `System.Enum`: the static helpers that take an enum type.
pub(crate) struct EnumBaseModule;

/// Returns the names and the values of the enumeration of the type value.
fn enum_table(ty: &Value) -> Option<Vec<(String, i128)>> {
    match ty {
        Value::Type(t) => t.enum_values(),
        _ => None,
    }
}

/// Returns the full name of the type value.
fn type_name_of(ty: &Value) -> Option<String> {
    match ty {
        Value::Type(t) => Some(t.full_name().to_owned()),
        _ => None,
    }
}

/// Builds the error that reports that the type is not an enumeration.
fn not_an_enum() -> RuntimeError {
    RuntimeError::argument("Type provided must be an Enum. (Parameter 'enumType')")
}

impl Module for EnumBaseModule {
    /// Calls the static method with the name.
    fn static_call(
        &self,
        _ty: &BclType,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        if args.is_empty() {
            return Ok(None);
        }
        let table = |idx: usize| -> Result<(Vec<(String, i128)>, String), RuntimeError> {
            let subject = arg(args, idx);
            let values = enum_table(&subject).ok_or_else(not_an_enum)?;
            let name = type_name_of(&subject).unwrap_or_default();
            Ok((values, name))
        };
        match (name, args.len()) {
            ("getnames", 1) => {
                let (values, _) = table(0)?;
                let names: Vec<String> = values.iter().map(|(n, _)| n.clone()).collect();
                Ok(Some(crate::util::string_array(cx, &names)))
            }
            ("getvalues", 1) => {
                let (values, type_name) = table(0)?;
                let items: Vec<Value> = values
                    .iter()
                    .map(|(_, v)| enum_value(&type_name, *v))
                    .collect();
                Ok(Some(Value::array(items)))
            }
            ("getname", 2) => {
                let (values, _) = table(0)?;
                let number = plain_i128(&arg(args, 1)).unwrap_or(-1);
                Ok(Some(match values.iter().find(|(_, v)| *v == number) {
                    Some((n, _)) => Value::string(n.as_str()),
                    None => Value::Null,
                }))
            }
            ("isdefined", 2) => {
                let (values, _) = table(0)?;
                let found = match arg(args, 1) {
                    Value::String(text) => values.iter().any(|(n, _)| n.as_str() == &*text),
                    other => match plain_i128(&other) {
                        Some(number) => values.iter().any(|(_, v)| *v == number),
                        None => false,
                    },
                };
                Ok(Some(Value::Bool(found)))
            }
            ("parse", 2 | 3) => {
                let (values, type_name) = table(0)?;
                let ignore_case = args.len() == 3 && crate::util::to_bool(cx, &arg(args, 2));
                let text = text_arg(cx, &arg(args, 1));
                let pairs: Vec<(String, i128)> = values;
                let found = parse_owned(&pairs, &text, ignore_case);
                match found {
                    Some(n) => Ok(Some(enum_value(&type_name, n))),
                    None => Err(not_found(&text)),
                }
            }
            ("tryparse", 3 | 4) => {
                let (values, type_name) = table(0)?;
                let ignore_case = args.len() == 4 && crate::util::to_bool(cx, &arg(args, 2));
                let text = text_arg(cx, &arg(args, 1));
                let last = args.len() - 1;
                match parse_owned(&values, &text, ignore_case) {
                    Some(n) => {
                        set_ref(&arg(args, last), enum_value(&type_name, n));
                        Ok(Some(Value::Bool(true)))
                    }
                    None => Ok(Some(Value::Bool(false))),
                }
            }
            ("toobject", 2) => {
                let type_name = type_name_of(&arg(args, 0)).ok_or_else(not_an_enum)?;
                let number = plain_i128(&arg(args, 1)).ok_or_else(|| no_overload("ToObject", 2))?;
                Ok(Some(enum_value(&type_name, number)))
            }
            ("getunderlyingtype", 1) => Ok(type_ref("System.Int32").map(Value::Type)),
            _ => Ok(None),
        }
    }

    /// Returns the descriptions of the static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("GetNames", "string[] GetNames(type enumType)"),
                ("GetValues", "array GetValues(type enumType)"),
                (
                    "GetName",
                    "string GetName(type enumType, System.Object value)",
                ),
                (
                    "IsDefined",
                    "bool IsDefined(type enumType, System.Object value)",
                ),
                (
                    "Parse",
                    "System.Object Parse(type enumType, string value), System.Object Parse(type enumType, string value, bool ignoreCase)",
                ),
                (
                    "TryParse",
                    "bool TryParse(type enumType, string value, [ref] System.Object result)",
                ),
                (
                    "ToObject",
                    "System.Object ToObject(type enumType, System.Object value)",
                ),
                ("GetUnderlyingType", "type GetUnderlyingType(type enumType)"),
            ],
            true,
        )
    }
}

/// Parses the text into a value using the given names and values.
fn parse_owned(values: &[(String, i128)], text: &str, ignore_case: bool) -> Option<i128> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(n) = trimmed.parse::<i128>() {
        return Some(n);
    }
    let mut total: i128 = 0;
    for part in trimmed.split(',') {
        let part = part.trim();
        let hit = values.iter().find(|(n, _)| {
            if ignore_case {
                fold_case(n) == fold_case(part)
            } else {
                n == part
            }
        })?;
        total |= hit.1;
    }
    Some(total)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
