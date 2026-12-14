// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-directory::convert
// Responsibility:   Conversion of directory attribute values into values of the language and back.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Conversion of directory attribute values into values of the language and
//! back.
//!
//! Active Directory stores times as 100-nanosecond ticks since 1601
//! (`FILETIME`) or as generalized time, identifiers as binary structures and
//! flags as integers. The conversion gives the language `instant`, `int`,
//! `bool` and `text` values, so that a pipeline can compare and sort them
//! without knowing the encodings.

use nurt_contracts::value::{Bytes, Fields, Instant, Value};

/// Seconds between 1601-01-01 (epoch of `FILETIME`) and 1970-01-01.
const EPOCH_OFFSET_SECONDS: i64 = 11_644_473_600;
/// `FILETIME` ticks in one second.
const TICKS_PER_SECOND: i64 = 10_000_000;
/// Nanoseconds in one `FILETIME` tick.
const NANOS_PER_TICK: i64 = 100;

/// Attributes whose value is a `FILETIME`; zero and the maximum mean "never".
const TICK_ATTRIBUTES: [&str; 6] = [
    "pwdLastSet",
    "lastLogon",
    "lastLogonTimestamp",
    "accountExpires",
    "lockoutTime",
    "badPasswordTime",
];

/// Attributes whose value is an integer.
const INTEGER_ATTRIBUTES: [&str; 12] = [
    "userAccountControl",
    "primaryGroupID",
    "groupType",
    "badPwdCount",
    "logonCount",
    "adminCount",
    "sAMAccountType",
    "instanceType",
    "uSNCreated",
    "uSNChanged",
    "countryCode",
    "codePage",
];

/// Attributes whose value is a generalized time.
const TIME_ATTRIBUTES: [&str; 2] = ["whenCreated", "whenChanged"];

/// Attributes that are lists even when they hold one value.
const LIST_ATTRIBUTES: [&str; 11] = [
    "member",
    "memberOf",
    "objectClass",
    "servicePrincipalName",
    "proxyAddresses",
    "otherTelephone",
    "directReports",
    "managedObjects",
    "otherMailbox",
    "url",
    "msDS-AllowedToDelegateTo",
];

/// `userAccountControl` bit: the account is disabled.
pub const UAC_DISABLED: i64 = 0x0002;
/// `userAccountControl` bit: an ordinary user account.
pub const UAC_NORMAL_ACCOUNT: i64 = 0x0200;
/// `userAccountControl` bit: the account of a workstation or server.
pub const UAC_WORKSTATION: i64 = 0x1000;
/// `userAccountControl` bit: the password does not expire.
pub const UAC_DONT_EXPIRE_PASSWORD: i64 = 0x1_0000;

/// Reports whether the name is in the list, ignoring case.
fn named(name: &str, list: &[&str]) -> bool {
    list.iter().any(|item| item.eq_ignore_ascii_case(name))
}

/// Whether the attribute is a list even with a single value.
#[must_use]
pub fn is_list_attribute(name: &str) -> bool {
    named(name, &LIST_ATTRIBUTES)
}

/// Instant of a `FILETIME` value; `None` for zero, a negative value and the
/// maximum value, which the directory uses for "never".
///
/// ```
/// use nurt_directory::convert::filetime_to_instant;
///
/// let instant = filetime_to_instant(132_539_328_000_000_000).unwrap();
/// assert_eq!(instant.to_string(), "2021-01-01T00:00:00Z");
/// assert!(filetime_to_instant(0).is_none());
/// assert!(filetime_to_instant(i64::MAX).is_none());
/// ```
/// The example shows the use of `filetime_to_instant`.
#[must_use]
pub fn filetime_to_instant(ticks: i64) -> Option<Instant> {
    if ticks <= 0 || ticks == i64::MAX {
        return None;
    }
    let unix_ticks = ticks.checked_sub(EPOCH_OFFSET_SECONDS.checked_mul(TICKS_PER_SECOND)?)?;
    Some(Instant::from_unix_nanos(
        unix_ticks.checked_mul(NANOS_PER_TICK)?,
    ))
}

/// `FILETIME` value of an instant; `None` outside the range of the value.
///
/// ```
/// use nurt_directory::convert::{filetime_to_instant, instant_to_filetime};
///
/// let ticks = 132_539_328_000_000_000;
/// let instant = filetime_to_instant(ticks).unwrap();
/// assert_eq!(instant_to_filetime(instant), Some(ticks));
/// ```
/// The example shows the use of `instant_to_filetime`.
#[must_use]
pub fn instant_to_filetime(instant: Instant) -> Option<i64> {
    (instant.as_unix_nanos() / NANOS_PER_TICK)
        .checked_add(EPOCH_OFFSET_SECONDS.checked_mul(TICKS_PER_SECOND)?)
}

/// Instant of a generalized time such as `20261203155959.0Z`; `None` when the
/// text has another form.
///
/// ```
/// use nurt_directory::convert::generalized_time_to_instant;
///
/// let instant = generalized_time_to_instant("20261203155959.0Z").unwrap();
/// assert_eq!(instant.to_string(), "2026-12-03T15:59:59Z");
/// assert!(generalized_time_to_instant("yesterday").is_none());
/// ```
/// The example shows the use of `generalized_time_to_instant`.
#[must_use]
pub fn generalized_time_to_instant(text: &str) -> Option<Instant> {
    let digits = text.get(..14)?;
    if !digits.bytes().all(|byte| byte.is_ascii_digit()) || !text.ends_with('Z') {
        return None;
    }
    let rfc3339 = format!(
        "{}-{}-{}T{}:{}:{}Z",
        &digits[0..4],
        &digits[4..6],
        &digits[6..8],
        &digits[8..10],
        &digits[10..12],
        &digits[12..14]
    );
    rfc3339.parse::<Instant>().ok()
}

/// Text form of a binary security identifier: `S-1-5-21-…`.
///
/// ```
/// use nurt_directory::convert::sid_to_text;
///
/// let sid = [1, 2, 0, 0, 0, 0, 0, 5, 32, 0, 0, 0, 32, 2, 0, 0];
/// assert_eq!(sid_to_text(&sid).unwrap(), "S-1-5-32-544");
/// assert!(sid_to_text(&sid[..5]).is_none());
/// ```
/// The example shows the use of `sid_to_text`.
#[must_use]
pub fn sid_to_text(bytes: &[u8]) -> Option<String> {
    let (header, body) = bytes.split_first_chunk::<8>()?;
    let count = usize::from(header[1]);
    if body.len() != 4 * count {
        return None;
    }
    let authority = header
        .iter()
        .skip(2)
        .fold(0_u64, |value, byte| (value << 8) | u64::from(*byte));
    let mut text = format!("S-{}-{authority}", header[0]);
    for chunk in body.as_chunks::<4>().0 {
        let part = u32::from_le_bytes(*chunk);
        text.push('-');
        text.push_str(&part.to_string());
    }
    Some(text)
}

/// Text form of a binary GUID, in the byte order of the directory.
///
/// ```
/// use nurt_directory::convert::guid_to_text;
///
/// let guid = [
///     0x78, 0x56, 0x34, 0x12, 0xbc, 0x9a, 0xf0, 0xde, 0x01, 0x23, 0x45, 0x67, 0x89, 0xab,
///     0xcd, 0xef,
/// ];
/// assert_eq!(
///     guid_to_text(&guid).unwrap(),
///     "12345678-9abc-def0-0123-456789abcdef"
/// );
/// ```
/// The example shows the use of `guid_to_text`.
#[must_use]
pub fn guid_to_text(bytes: &[u8]) -> Option<String> {
    let bytes: [u8; 16] = bytes.try_into().ok()?;
    let first = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    let second = u16::from_le_bytes([bytes[4], bytes[5]]);
    let third = u16::from_le_bytes([bytes[6], bytes[7]]);
    Some(format!(
        "{first:08x}-{second:04x}-{third:04x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[8], bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15]
    ))
}

/// Binary form of the text of a GUID, the inverse of [`guid_to_text`]; braces
/// around the text are accepted.
///
/// ```
/// use nurt_directory::convert::{guid_from_text, guid_to_text};
///
/// let text = "12345678-9abc-def0-0123-456789abcdef";
/// let bytes = guid_from_text(&format!("{{{text}}}")).unwrap();
/// assert_eq!(guid_to_text(&bytes).unwrap(), text);
/// assert!(guid_from_text("1234").is_none());
/// ```
#[must_use]
pub fn guid_from_text(text: &str) -> Option<[u8; 16]> {
    let text = text.trim().trim_start_matches('{').trim_end_matches('}');
    let groups: Vec<&str> = text.split('-').collect();
    let lengths = [8, 4, 4, 4, 12];
    if groups.len() != lengths.len()
        || groups
            .iter()
            .zip(lengths)
            .any(|(group, length)| group.len() != length)
    {
        return None;
    }
    let digits = groups.concat();
    let mut raw = [0_u8; 16];
    for (index, slot) in raw.iter_mut().enumerate() {
        *slot = u8::from_str_radix(digits.get(index * 2..index * 2 + 2)?, 16).ok()?;
    }
    let mut bytes = raw;
    bytes[0..4].copy_from_slice(&[raw[3], raw[2], raw[1], raw[0]]);
    bytes[4..6].copy_from_slice(&[raw[5], raw[4]]);
    bytes[6..8].copy_from_slice(&[raw[7], raw[6]]);
    Some(bytes)
}

/// Binary form of the text of a security identifier, the inverse of
/// [`sid_to_text`].
///
/// ```
/// use nurt_directory::convert::{sid_from_text, sid_to_text};
///
/// let bytes = sid_from_text("S-1-5-21-1-2-3-1001").unwrap();
/// assert_eq!(sid_to_text(&bytes).unwrap(), "S-1-5-21-1-2-3-1001");
/// assert!(sid_from_text("S-1").is_none());
/// ```
/// The example shows the use of `sid_from_text`.
#[must_use]
pub fn sid_from_text(text: &str) -> Option<Vec<u8>> {
    let mut parts = text.trim().split('-');
    if !parts.next()?.eq_ignore_ascii_case("s") {
        return None;
    }
    let revision: u8 = parts.next()?.parse().ok()?;
    let authority: u64 = parts.next()?.parse().ok()?;
    if authority >= 1 << 48 {
        return None;
    }
    let subauthorities: Vec<u32> = parts
        .map(|part| part.parse().ok())
        .collect::<Option<Vec<u32>>>()?;
    if subauthorities.is_empty() || subauthorities.len() > 15 {
        return None;
    }
    let mut bytes = vec![revision, u8::try_from(subauthorities.len()).ok()?];
    bytes.extend_from_slice(&authority.to_be_bytes()[2..]);
    for part in subauthorities {
        bytes.extend_from_slice(&part.to_le_bytes());
    }
    Some(bytes)
}

/// The bytes as `\hh` escapes for a value in a search filter.
///
/// ```
/// use nurt_directory::convert::escape_bytes;
///
/// assert_eq!(escape_bytes(&[0x01, 0xab]), "\\01\\ab");
/// ```
/// The example shows the use of `escape_bytes`.
#[must_use]
pub fn escape_bytes(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("\\{byte:02x}")).collect()
}

/// Value of one attribute value as the language shows it; `None` leaves the
/// value out (a time that means "never").
fn scalar(name: &str, bytes: &[u8]) -> Option<Value> {
    if name.eq_ignore_ascii_case("objectGUID") {
        return Some(guid_to_text(bytes).map_or_else(|| binary(bytes), Value::Text));
    }
    if name.eq_ignore_ascii_case("objectSid") {
        return Some(sid_to_text(bytes).map_or_else(|| binary(bytes), Value::Text));
    }
    let Ok(text) = std::str::from_utf8(bytes) else {
        return Some(binary(bytes));
    };
    if named(name, &TICK_ATTRIBUTES) {
        return match text.trim().parse::<i64>() {
            Ok(ticks) => filetime_to_instant(ticks).map(Value::Instant),
            Err(_) => Some(Value::Text(text.to_owned())),
        };
    }
    if named(name, &INTEGER_ATTRIBUTES) {
        return Some(
            text.trim()
                .parse::<i64>()
                .map_or_else(|_| Value::Text(text.to_owned()), Value::Int),
        );
    }
    if named(name, &TIME_ATTRIBUTES) {
        return Some(
            generalized_time_to_instant(text)
                .map_or_else(|| Value::Text(text.to_owned()), Value::Instant),
        );
    }
    match text {
        "TRUE" => Some(Value::Bool(true)),
        "FALSE" => Some(Value::Bool(false)),
        _ => Some(Value::Text(text.to_owned())),
    }
}

/// Creates a binary value from the bytes.
fn binary(bytes: &[u8]) -> Value {
    Value::Bytes(Bytes::new(bytes.to_vec()))
}

/// The value of an attribute for the language: a scalar for a single-valued
/// attribute and a list for a multi-valued one. `None` when the attribute
/// has no value to show.
///
/// ```
/// use nurt_contracts::value::Value;
/// use nurt_directory::convert::property;
///
/// let one = property("userAccountControl", &[b"512".to_vec()]).unwrap();
/// assert_eq!(one, Value::Int(512));
/// let many = property("memberOf", &[b"CN=a".to_vec()]).unwrap();
/// assert_eq!(many, Value::List(vec![Value::Text("CN=a".to_owned())]));
/// assert!(property("accountExpires", &[b"0".to_vec()]).is_none());
/// ```
/// The example shows the use of `property`.
#[must_use]
pub fn property(name: &str, values: &[Vec<u8>]) -> Option<Value> {
    let converted: Vec<Value> = values
        .iter()
        .filter_map(|bytes| scalar(name, bytes))
        .collect();
    if converted.is_empty() {
        return None;
    }
    if converted.len() > 1 || is_list_attribute(name) {
        Some(Value::List(converted))
    } else {
        converted.into_iter().next()
    }
}

/// Whether an account is enabled according to `userAccountControl`.
///
/// ```
/// use nurt_directory::convert::is_enabled;
///
/// assert!(is_enabled(512));
/// assert!(!is_enabled(514));
/// ```
/// The example shows the use of `is_enabled`.
#[must_use]
pub const fn is_enabled(user_account_control: i64) -> bool {
    user_account_control & UAC_DISABLED == 0
}

/// `userAccountControl` with the disabled bit set or cleared.
///
/// ```
/// use nurt_directory::convert::with_disabled;
///
/// assert_eq!(with_disabled(512, true), 514);
/// assert_eq!(with_disabled(514, false), 512);
/// ```
/// The example shows the use of `with_disabled`.
#[must_use]
pub const fn with_disabled(user_account_control: i64, disabled: bool) -> i64 {
    if disabled {
        user_account_control | UAC_DISABLED
    } else {
        user_account_control & !UAC_DISABLED
    }
}

/// The text of a value as it is written into the directory: text as it is,
/// integers in decimal, booleans as `TRUE` and `FALSE`.
///
/// Returns `None` for a value that has no form in the directory (a map, a
/// list in a list, a null).
///
/// ```
/// use nurt_contracts::value::Value;
/// use nurt_directory::convert::directory_text;
///
/// assert_eq!(directory_text(&Value::Int(7)).unwrap(), "7");
/// assert_eq!(directory_text(&Value::Bool(true)).unwrap(), "TRUE");
/// assert!(directory_text(&Value::Null).is_none());
/// ```
/// The example shows the use of `directory_text`.
#[must_use]
pub fn directory_text(value: &Value) -> Option<String> {
    match value {
        Value::Text(text) | Value::Path(text) => Some(text.clone()),
        Value::Int(number) => Some(number.to_string()),
        Value::Bool(true) => Some("TRUE".to_owned()),
        Value::Bool(false) => Some("FALSE".to_owned()),
        _ => None,
    }
}

/// The values of an attribute as they are written into the directory: one
/// text for a scalar and one text for each item of a list.
///
/// Returns `None` when a value has no form in the directory.
///
/// ```
/// use nurt_contracts::value::Value;
/// use nurt_directory::convert::directory_values;
///
/// let list = Value::List(vec![Value::Text("a".to_owned()), Value::Int(2)]);
/// assert_eq!(directory_values(&list).unwrap(), ["a", "2"]);
/// assert_eq!(directory_values(&Value::Null).unwrap(), Vec::<String>::new());
/// ```
/// The example shows the use of `directory_values`.
#[must_use]
pub fn directory_values(value: &Value) -> Option<Vec<String>> {
    match value {
        Value::Null => Some(Vec::new()),
        Value::List(items) => items.iter().map(directory_text).collect(),
        other => directory_text(other).map(|text| vec![text]),
    }
}

/// The attributes of a map argument as directory texts, in the order given.
///
/// Returns `None` when a value has no form in the directory.
#[must_use]
pub fn directory_map(fields: &Fields) -> Option<Vec<(String, Vec<String>)>> {
    fields
        .iter()
        .map(|(name, value)| directory_values(value).map(|values| (name.clone(), values)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: filetime round trips.
    #[test]
    fn filetime_round_trips() {
        let ticks = 133_000_000_000_000_000;
        let instant = filetime_to_instant(ticks).unwrap();
        assert_eq!(instant_to_filetime(instant), Some(ticks));
        assert!(filetime_to_instant(-5).is_none());
    }

    /// Covers the case: times and flags become typed values.
    #[test]
    fn times_and_flags_become_typed_values() {
        let never = property("accountExpires", &[b"9223372036854775807".to_vec()]);
        assert!(never.is_none());
        let created = property("whenCreated", &[b"20260101000000.0Z".to_vec()]).unwrap();
        assert!(matches!(created, Value::Instant(_)));
        assert_eq!(
            property("groupType", &[b"-2147483646".to_vec()]).unwrap(),
            Value::Int(-2_147_483_646)
        );
        assert_eq!(
            property("msExchHideFromAddressLists", &[b"TRUE".to_vec()]).unwrap(),
            Value::Bool(true)
        );
    }

    /// Covers the case: identifiers become text.
    #[test]
    fn identifiers_become_text() {
        let sid = [
            1, 5, 0, 0, 0, 0, 0, 5, 21, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0, 233, 3, 0, 0,
        ];
        assert_eq!(
            property("objectSid", &[sid.to_vec()]).unwrap(),
            Value::Text("S-1-5-21-1-2-3-1001".to_owned())
        );
        let guid = [0_u8; 16];
        assert_eq!(
            property("objectGUID", &[guid.to_vec()]).unwrap(),
            Value::Text("00000000-0000-0000-0000-000000000000".to_owned())
        );
        let other = property("thumbnailPhoto", &[vec![0xff, 0xfe]]).unwrap();
        assert!(matches!(other, Value::Bytes(_)));
    }

    /// Covers the case: several values make a list.
    #[test]
    fn several_values_make_a_list() {
        let value = property("mail", &[b"a@x".to_vec(), b"b@x".to_vec()]).unwrap();
        assert_eq!(
            value,
            Value::List(vec![
                Value::Text("a@x".to_owned()),
                Value::Text("b@x".to_owned())
            ])
        );
    }

    /// Covers the case: language values are written as directory texts.
    #[test]
    fn language_values_are_written_as_directory_texts() {
        let mut fields = Fields::new();
        fields.insert("description".to_owned(), Value::Text("x".to_owned()));
        fields.insert("badPwdCount".to_owned(), Value::Int(0));
        fields.insert("flag".to_owned(), Value::Bool(false));
        fields.insert("gone".to_owned(), Value::Null);
        let map = directory_map(&fields).unwrap();
        assert_eq!(map[1], ("badPwdCount".to_owned(), vec!["0".to_owned()]));
        assert_eq!(map[2].1, ["FALSE"]);
        assert!(map[3].1.is_empty());
        fields.insert("bad".to_owned(), Value::Map(Fields::new()));
        assert!(directory_map(&fields).is_none());
    }

    /// Covers the case: the disabled bit is changed alone.
    #[test]
    fn the_disabled_bit_is_changed_alone() {
        assert_eq!(
            with_disabled(UAC_NORMAL_ACCOUNT | UAC_DONT_EXPIRE_PASSWORD, true),
            66_050
        );
        assert!(!is_enabled(with_disabled(512, true)));
        assert!(is_enabled(with_disabled(
            UAC_WORKSTATION | UAC_DISABLED,
            false
        )));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
