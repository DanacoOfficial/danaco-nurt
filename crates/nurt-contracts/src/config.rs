// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-contracts::config
// Responsibility:   Configuration `nurt-config/1`: keys, defaults, levels, precedence and trust.
// Dependencies:     indexmap, schemars, serde, serde_json
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Configuration `nurt-config/1`: keys, defaults, levels, precedence and trust.
//!
//! A configuration is assembled from seven levels, from the weakest to the
//! strongest (see [`ConfigLevel`]): built-in defaults, the system file, the
//! user file, the project file `.nurt.toml`, the file named by `NURT_CONFIG`,
//! `NURT_*` environment variables and run-time settings. A higher level
//! overrides a lower one key by key: tables merge, scalars and arrays are
//! replaced as a whole.
//!
//! A project file comes from a repository and is not trusted. It may set only
//! `scope.base`, `scope.project_roots`, `report.*` and `run.*`; `nurt-trash.*` and `nurt-log.*` is
//! honoured only for projects listed in `scope.trusted_projects`. Trust keys
//! (`scope.trust*`) and `service.*` in a project file are ignored and reported
//! as `trust_config_ignored`, so that a repository can never trust itself. The
//! rule is the pure function [`allowed_at`]; [`resolve`] applies it while
//! merging the levels and records the level that set every key.
//!
//! Protection floors (`nurt-log.floor.*`, `nurt-trash.floor.*`) are configuration keys like any
//! other; raising lower limits to the floor is part of the retention rules of
//! the log, which receives the effective values together with their
//! levels from [`Resolved::source`].
//!
//! # Examples
//!
//! ```
//! use nurt_contracts::config::{Config, ConfigLayer, ConfigLevel, resolve};
//!
//! let user: serde_json::Map<String, serde_json::Value> =
//!     serde_json::from_str(r#"{"nurt-log": {"max_ops": 50}}"#).unwrap();
//! let layers = [ConfigLayer::new(ConfigLevel::User, "nurt.toml", user)];
//! let resolved = resolve(&layers, false).unwrap();
//!
//! assert_eq!(resolved.config.nurt_log.max_ops.to_string(), "50");
//! assert_eq!(resolved.source("nurt-log.max_ops"), ConfigLevel::User);
//! assert_eq!(resolved.source("nurt-trash.max_age"), ConfigLevel::Builtin);
//! assert_eq!(Config::default().nurt_log.max_ops.to_string(), "30");
//! ```

use std::collections::HashSet;
use std::fmt;
use std::str::FromStr;

use indexmap::IndexMap;
use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::de::{self, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value as Json, json};

use crate::envelope::Privilege;
use crate::kinds::SyntaxVariant;

/// Format identifier of configuration files.
pub const CONFIG_FORMAT: &str = "nurt-config/1";

/// File name of the system and user configuration files.
pub const CONFIG_FILE_NAME: &str = "nurt.toml";

/// File name of the project configuration file.
pub const PROJECT_FILE_NAME: &str = ".nurt.toml";

/// Environment variable naming an additional configuration file.
pub const CONFIG_FILE_VAR: &str = "NURT_CONFIG";

/// Separator of list values in environment variables (`:`; `;` on Windows).
pub const ENV_LIST_SEPARATOR: char = if cfg!(windows) { ';' } else { ':' };

/// Lowest step limit applied to values that come from a project file, even
/// when no explicit floor is configured.
pub const PROJECT_FLOOR_MAX_OPS: StepLimit = StepLimit::Limited(10);

/// Lowest age limit applied to values that come from a project file, even
/// when no explicit floor is configured (five minutes).
pub const PROJECT_FLOOR_MAX_AGE: AgeLimit =
    AgeLimit::Limited(DurationSetting::from_millis(5 * 60 * 1000));

/// Keys a project file may set (`*` stands for every key of the section).
pub const PROJECT_KEYS: &[&str] = &["scope.base", "scope.project_roots", "report.*", "run.*"];

/// Keys a project file may set only when the project is trusted.
pub const TRUSTED_PROJECT_KEYS: &[&str] = &["nurt-trash.*", "nurt-log.*"];

/// Keys that a project file can never set; they are ignored and reported as
/// `trust_config_ignored`. `scope.trust*` is also refused at the run-time
/// level.
pub const TRUST_KEYS: &[&str] = &["scope.trust*", "service.*", "privilege.*"];

/// Tables whose keys are chosen by the user (names of variables, languages,
/// mount points) rather than fixed by the format.
pub const OPEN_TABLES: &[&str] = &["run.env_defaults", "code.servers", "nurt-trash.volume"];

/// Error of parsing a configuration value from its text form.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SettingParseError {
    /// Description of the problem, with the accepted forms.
    pub message: String,
}

impl SettingParseError {
    /// Creates the error with the message.
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for SettingParseError {
    /// Writes the value as text.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for SettingParseError {}

/// Value read by the deserializers of the text-based setting types.
enum Raw {
    Number(i128),
    Text(String),
}

struct RawVisitor;

impl Visitor<'_> for RawVisitor {
    type Value = Raw;

    /// Describes the value that the visitor expects.
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a number or a string")
    }

    /// Visits an unsigned number and returns it as a raw value.
    fn visit_u64<E: de::Error>(self, value: u64) -> Result<Raw, E> {
        Ok(Raw::Number(i128::from(value)))
    }

    /// Visits a signed number and returns it as a raw value.
    fn visit_i64<E: de::Error>(self, value: i64) -> Result<Raw, E> {
        Ok(Raw::Number(i128::from(value)))
    }

    /// Visits a text and returns it as a raw value.
    fn visit_str<E: de::Error>(self, value: &str) -> Result<Raw, E> {
        Ok(Raw::Text(value.to_owned()))
    }

    /// Visits an owned text and returns it as a raw value.
    fn visit_string<E: de::Error>(self, value: String) -> Result<Raw, E> {
        Ok(Raw::Text(value))
    }
}

/// Implements `Deserialize` through `from_number` and `FromStr`.
macro_rules! deserialize_number_or_text {
    ($ty:ty) => {
        impl<'de> Deserialize<'de> for $ty {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                match deserializer.deserialize_any(RawVisitor)? {
                    Raw::Number(number) => <$ty>::from_number(number),
                    Raw::Text(text) => text.parse::<$ty>(),
                }
                .map_err(de::Error::custom)
            }
        }
    };
}

/// Implements `Serialize` through `Display`.
macro_rules! serialize_as_text {
    ($ty:ty) => {
        impl Serialize for $ty {
            /// Serializes the value.
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.collect_str(self)
            }
        }
    };
}

/// Implements `JsonSchema` with a fixed schema.
macro_rules! fixed_schema {
    ($ty:ty, $name:literal, $schema:expr) => {
        impl JsonSchema for $ty {
            /// Returns the name of the schema of the type.
            fn schema_name() -> std::borrow::Cow<'static, str> {
                std::borrow::Cow::Borrowed($name)
            }

            /// Returns the JSON schema of the type.
            fn json_schema(_generator: &mut SchemaGenerator) -> Schema {
                schema_of($schema)
            }
        }
    };
}

/// Converts the JSON value into a schema.
fn schema_of(value: Json) -> Schema {
    match value {
        Json::Object(map) => Schema::from(map),
        _ => Schema::from(true),
    }
}

const DURATION_PATTERN: &str = "^([0-9]+(ms|s|m|h|d|w))+$";
const SIZE_PATTERN: &str = "^[0-9]+(\\.[0-9]+)?(b|kb|mb|gb|tb|kib|mib|gib|tib)?$";
const PERCENT_PATTERN: &str = "^[0-9]+(\\.[0-9]{1,2})?%$";
const SIZE_OR_PERCENT_PATTERN: &str =
    "^([0-9]+(\\.[0-9]{1,2})?%|[0-9]+(\\.[0-9]+)?(b|kb|mb|gb|tb|kib|mib|gib|tib)?)$";
const SIZE_LIMIT_PATTERN: &str = "^(unlimited|[0-9]+(\\.[0-9]{1,2})?%(free)?|[0-9]+(\\.[0-9]+)?(b|kb|mb|gb|tb|kib|mib|gib|tib)?)$";
const BYTE_LIMIT_PATTERN: &str = "^(unlimited|[0-9]+(\\.[0-9]+)?(b|kb|mb|gb|tb|kib|mib|gib|tib)?)$";
const AGE_LIMIT_PATTERN: &str = "^(unlimited|([0-9]+(ms|s|m|h|d|w))+)$";

const UNLIMITED: &str = "unlimited";

/// Largest number of digits after the decimal point accepted in a size.
const MAX_SIZE_FRACTION_DIGITS: usize = 18;

/// Number of hundredths in one percent, the unit in which [`Percent`] is
/// stored.
const HUNDREDTHS_PER_PERCENT: u32 = 100;

/// Largest number of decimal places of a percentage.
const PERCENT_DECIMALS: usize = 2;

const DURATION_UNITS: [(&str, u64); 6] = [
    ("w", 7 * 24 * 3_600_000),
    ("d", 24 * 3_600_000),
    ("h", 3_600_000),
    ("m", 60_000),
    ("s", 1_000),
    ("ms", 1),
];

const SIZE_UNITS: [(&str, u64); 8] = [
    ("tib", 1 << 40),
    ("gib", 1 << 30),
    ("mib", 1 << 20),
    ("kib", 1 << 10),
    ("tb", 1_000_000_000_000),
    ("gb", 1_000_000_000),
    ("mb", 1_000_000),
    ("kb", 1_000),
];

/// Duration written with units, as in the language: `ms`, `s`, `m`, `h`, `d`
/// and `w`, also combined (`1h30m`). Stored in milliseconds and written back
/// with the largest unit that represents it exactly (`90s`, `30m`, `1d`).
///
/// # Examples
///
/// ```
/// use nurt_contracts::config::DurationSetting;
///
/// let wait: DurationSetting = "1h30m".parse().unwrap();
/// assert_eq!(wait.as_millis(), 5_400_000);
/// assert_eq!(wait.to_string(), "90m");
/// assert!("30".parse::<DurationSetting>().is_err());
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct DurationSetting {
    millis: u64,
}

impl DurationSetting {
    /// Duration of the given number of milliseconds.
    #[must_use]
    pub const fn from_millis(millis: u64) -> Self {
        Self { millis }
    }

    /// Duration of the given number of seconds.
    #[must_use]
    pub const fn from_secs(secs: u64) -> Self {
        Self {
            millis: secs.saturating_mul(1000),
        }
    }

    /// Length in milliseconds.
    #[must_use]
    pub const fn as_millis(self) -> u64 {
        self.millis
    }

    /// Length as a standard library duration.
    #[must_use]
    pub const fn as_std(self) -> std::time::Duration {
        std::time::Duration::from_millis(self.millis)
    }

    /// Creates the setting from a number.
    fn from_number(_number: i128) -> Result<Self, SettingParseError> {
        Err(SettingParseError::new(
            "a duration needs a unit: ms, s, m, h, d or w (for example \"30s\")",
        ))
    }
}

impl From<DurationSetting> for std::time::Duration {
    /// Converts the value into this type.
    fn from(value: DurationSetting) -> Self {
        value.as_std()
    }
}

impl FromStr for DurationSetting {
    type Err = SettingParseError;

    /// Parses the value from text.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        parse_duration_millis(text).map(Self::from_millis)
    }
}

impl fmt::Display for DurationSetting {
    /// Writes the value as text.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.millis == 0 {
            return f.write_str("0s");
        }
        let (unit, factor) = DURATION_UNITS
            .iter()
            .copied()
            .find(|(_, factor)| self.millis.is_multiple_of(*factor))
            .unwrap_or(("ms", 1));
        write!(f, "{}{unit}", self.millis / factor)
    }
}

serialize_as_text!(DurationSetting);
deserialize_number_or_text!(DurationSetting);
fixed_schema!(
    DurationSetting,
    "DurationSetting",
    json!({
        "description": "Duration with units ms, s, m, h, d or w, for example \"30m\", \"1500ms\" or \"1h30m\".",
        "type": "string",
        "pattern": DURATION_PATTERN
    })
);

/// Parses the duration in milliseconds from the text.
fn parse_duration_millis(text: &str) -> Result<u64, SettingParseError> {
    let invalid = || {
        SettingParseError::new(format!(
            "invalid duration \"{text}\": expected digits followed by ms, s, m, h, d or w, for example \"30s\" or \"1h30m\""
        ))
    };
    if text.is_empty() {
        return Err(invalid());
    }
    let mut total: u64 = 0;
    let mut rest = text;
    while !rest.is_empty() {
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        let (number, tail) = rest.split_at(digits);
        let letters = tail.bytes().take_while(u8::is_ascii_lowercase).count();
        let (unit, next) = tail.split_at(letters);
        let factor = DURATION_UNITS
            .iter()
            .find(|(name, _)| *name == unit)
            .map(|(_, factor)| *factor)
            .ok_or_else(invalid)?;
        let value: u64 = number.parse().map_err(|_| invalid())?;
        total = value
            .checked_mul(factor)
            .and_then(|part| total.checked_add(part))
            .ok_or_else(invalid)?;
        rest = next;
    }
    Ok(total)
}

/// Size in bytes written with a unit: decimal `b`, `kb`, `mb`, `gb`, `tb`
/// (powers of 1000) or binary `kib`, `mib`, `gib`, `tib` (powers of 1024);
/// a fraction is allowed (`1.5tb`) and a bare integer means bytes. Written
/// back with the largest unit that represents it exactly.
///
/// # Examples
///
/// ```
/// use nurt_contracts::config::SizeSetting;
///
/// let size: SizeSetting = "2gib".parse().unwrap();
/// assert_eq!(size.bytes(), 2 * 1024 * 1024 * 1024);
/// assert_eq!("1.5kb".parse::<SizeSetting>().unwrap().bytes(), 1500);
/// assert_eq!(SizeSetting::from_bytes(1 << 20).to_string(), "1mib");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct SizeSetting {
    bytes: u64,
}

impl SizeSetting {
    /// Size of the given number of bytes.
    #[must_use]
    pub const fn from_bytes(bytes: u64) -> Self {
        Self { bytes }
    }

    /// Size of the given number of binary gibibytes.
    #[must_use]
    pub const fn from_gib(gib: u64) -> Self {
        Self {
            bytes: gib.saturating_mul(1 << 30),
        }
    }

    /// Size of the given number of binary mebibytes.
    #[must_use]
    pub const fn from_mib(mib: u64) -> Self {
        Self {
            bytes: mib.saturating_mul(1 << 20),
        }
    }

    /// Size in bytes.
    #[must_use]
    pub const fn bytes(self) -> u64 {
        self.bytes
    }

    /// Creates the setting from a number.
    fn from_number(number: i128) -> Result<Self, SettingParseError> {
        u64::try_from(number)
            .map(Self::from_bytes)
            .map_err(|_| SettingParseError::new(format!("size {number} is out of range")))
    }
}

impl FromStr for SizeSetting {
    type Err = SettingParseError;

    /// Parses the value from text.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        parse_size_bytes(text).map(Self::from_bytes)
    }
}

impl fmt::Display for SizeSetting {
    /// Writes the value as text.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let unit = SIZE_UNITS
            .iter()
            .copied()
            .filter(|(_, factor)| self.bytes != 0 && self.bytes.is_multiple_of(*factor))
            .max_by_key(|(_, factor)| *factor);
        match unit {
            Some((name, factor)) => write!(f, "{}{name}", self.bytes / factor),
            None => write!(f, "{}b", self.bytes),
        }
    }
}

serialize_as_text!(SizeSetting);
deserialize_number_or_text!(SizeSetting);
fixed_schema!(
    SizeSetting,
    "SizeSetting",
    json!({
        "description": "Size with a unit b, kb, mb, gb, tb (powers of 1000) or kib, mib, gib, tib (powers of 1024), for example \"2gib\"; an integer means bytes.",
        "anyOf": [
            { "type": "string", "pattern": SIZE_PATTERN },
            { "type": "integer", "minimum": 0 }
        ]
    })
);

/// Parses the size in bytes from the text.
fn parse_size_bytes(text: &str) -> Result<u64, SettingParseError> {
    let invalid = || {
        SettingParseError::new(format!(
            "invalid size \"{text}\": expected a number with b, kb, mb, gb, tb, kib, mib, gib or tib, for example \"2gib\""
        ))
    };
    let split = text
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(text.len());
    let (number, unit) = text.split_at(split);
    let factor = if unit.is_empty() {
        1
    } else {
        SIZE_UNITS
            .iter()
            .chain(std::iter::once(&("b", 1)))
            .find(|(name, _)| *name == unit)
            .map(|(_, factor)| *factor)
            .ok_or_else(invalid)?
    };
    let (whole, fraction) = number.split_once('.').unwrap_or((number, ""));
    let all_digits = |part: &str| part.bytes().all(|b| b.is_ascii_digit());
    if whole.is_empty()
        || !all_digits(whole)
        || !all_digits(fraction)
        || (number.contains('.') && fraction.is_empty())
        || fraction.len() > MAX_SIZE_FRACTION_DIGITS
    {
        return Err(invalid());
    }
    let whole: u128 = whole.parse().map_err(|_| invalid())?;
    let fraction_value: u128 = if fraction.is_empty() {
        0
    } else {
        fraction.parse().map_err(|_| invalid())?
    };
    let exponent = u32::try_from(fraction.len()).map_err(|_| invalid())?;
    let scale = 10_u128.pow(exponent);
    let bytes = whole
        .checked_mul(scale)
        .and_then(|scaled| scaled.checked_add(fraction_value))
        .and_then(|scaled| scaled.checked_mul(u128::from(factor)))
        .map(|scaled| scaled / scale)
        .ok_or_else(invalid)?;
    u64::try_from(bytes).map_err(|_| invalid())
}

/// Percentage with up to two decimal places, stored in hundredths of a
/// percent (`1500` is 15 %), written as `15%` or `12.5%`.
///
/// # Examples
///
/// ```
/// use nurt_contracts::config::Percent;
///
/// let share: Percent = "12.5%".parse().unwrap();
/// assert_eq!(share.hundredths(), 1250);
/// assert_eq!(share.to_string(), "12.5%");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Percent {
    hundredths: u32,
}

impl Percent {
    /// Percentage of the given number of whole percent.
    #[must_use]
    pub const fn from_percent(percent: u32) -> Self {
        Self {
            hundredths: percent.saturating_mul(HUNDREDTHS_PER_PERCENT),
        }
    }

    /// Percentage in hundredths of a percent.
    #[must_use]
    pub const fn hundredths(self) -> u32 {
        self.hundredths
    }

    /// Checks that the value lies in the range.
    fn in_range(self, min: u32, max: u32, what: &str) -> Result<Self, SettingParseError> {
        if self.hundredths >= min * HUNDREDTHS_PER_PERCENT
            && self.hundredths <= max * HUNDREDTHS_PER_PERCENT
        {
            Ok(self)
        } else {
            Err(SettingParseError::new(format!(
                "{what} {self} is out of range {min}%..{max}%"
            )))
        }
    }
}

impl FromStr for Percent {
    type Err = SettingParseError;

    /// Parses the value from text.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let invalid = || {
            SettingParseError::new(format!(
                "invalid percentage \"{text}\": expected for example \"15%\" or \"12.5%\""
            ))
        };
        let number = text.strip_suffix('%').ok_or_else(invalid)?;
        let (whole, fraction) = number.split_once('.').unwrap_or((number, ""));
        let digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
        if !digits(whole)
            || (number.contains('.') && !digits(fraction))
            || fraction.len() > PERCENT_DECIMALS
        {
            return Err(invalid());
        }
        let whole: u32 = whole.parse().map_err(|_| invalid())?;
        let fraction_value: u32 = match fraction.len() {
            0 => 0,
            1 => fraction.parse::<u32>().map_err(|_| invalid())? * 10,
            _ => fraction.parse().map_err(|_| invalid())?,
        };
        let hundredths = whole
            .checked_mul(HUNDREDTHS_PER_PERCENT)
            .and_then(|value| value.checked_add(fraction_value))
            .ok_or_else(invalid)?;
        Ok(Self { hundredths }).and_then(|value| value.in_range(0, 100, "percentage"))
    }
}

impl fmt::Display for Percent {
    /// Writes the value as text.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let whole = self.hundredths / HUNDREDTHS_PER_PERCENT;
        let rest = self.hundredths % HUNDREDTHS_PER_PERCENT;
        if rest == 0 {
            write!(f, "{whole}%")
        } else if rest.is_multiple_of(10) {
            write!(f, "{whole}.{}%", rest / 10)
        } else {
            write!(f, "{whole}.{rest:02}%")
        }
    }
}

impl Percent {
    /// Creates the setting from a number.
    fn from_number(_number: i128) -> Result<Self, SettingParseError> {
        Err(SettingParseError::new(
            "a percentage is written as a string, for example \"15%\"",
        ))
    }
}

serialize_as_text!(Percent);
deserialize_number_or_text!(Percent);
fixed_schema!(
    Percent,
    "Percent",
    json!({
        "description": "Percentage with up to two decimal places, for example \"15%\".",
        "type": "string",
        "pattern": PERCENT_PATTERN
    })
);

/// Absolute size or percentage of the volume capacity (space reserve and
/// thresholds).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SizeOrPercent {
    /// Absolute size.
    Size(SizeSetting),
    /// Percentage of the volume capacity.
    Percent(Percent),
}

impl SizeOrPercent {
    /// Creates the setting from a number.
    fn from_number(number: i128) -> Result<Self, SettingParseError> {
        SizeSetting::from_number(number).map(Self::Size)
    }
}

impl FromStr for SizeOrPercent {
    type Err = SettingParseError;

    /// Parses the value from text.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        if text.ends_with('%') {
            text.parse().map(Self::Percent)
        } else {
            text.parse().map(Self::Size)
        }
    }
}

impl fmt::Display for SizeOrPercent {
    /// Writes the value as text.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Size(size) => size.fmt(f),
            Self::Percent(percent) => percent.fmt(f),
        }
    }
}

serialize_as_text!(SizeOrPercent);
deserialize_number_or_text!(SizeOrPercent);
fixed_schema!(
    SizeOrPercent,
    "SizeOrPercent",
    json!({
        "description": "Size (for example \"5gib\") or percentage of the volume capacity (for example \"15%\").",
        "anyOf": [
            { "type": "string", "pattern": SIZE_OR_PERCENT_PATTERN },
            { "type": "integer", "minimum": 0 }
        ]
    })
);

/// Step limit of the log: the number of committed changing operations,
/// `1..=100000`, or `unlimited`. Written as an integer or the word
/// `unlimited`; `0` is not accepted.
///
/// # Examples
///
/// ```
/// use nurt_contracts::config::StepLimit;
///
/// assert_eq!("30".parse::<StepLimit>().unwrap(), StepLimit::Limited(30));
/// assert_eq!("unlimited".parse::<StepLimit>().unwrap(), StepLimit::Unlimited);
/// assert!("0".parse::<StepLimit>().is_err());
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StepLimit {
    /// Limit in steps, `1..=100000`.
    Limited(u32),
    /// No step limit.
    Unlimited,
}

impl StepLimit {
    /// Largest accepted step limit.
    pub const MAX: u32 = 100_000;

    /// Creates the setting from a number.
    fn from_number(number: i128) -> Result<Self, SettingParseError> {
        match u32::try_from(number) {
            Ok(steps) if (1..=Self::MAX).contains(&steps) => Ok(Self::Limited(steps)),
            _ => Err(SettingParseError::new(format!(
                "step limit {number} is out of range 1..{}; use \"unlimited\" for no limit",
                Self::MAX
            ))),
        }
    }
}

impl FromStr for StepLimit {
    type Err = SettingParseError;

    /// Parses the value from text.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        if text == UNLIMITED {
            return Ok(Self::Unlimited);
        }
        let number: i128 = text.parse().map_err(|_| {
            SettingParseError::new(format!(
                "invalid step limit \"{text}\": expected an integer 1..{} or \"unlimited\"",
                Self::MAX
            ))
        })?;
        Self::from_number(number)
    }
}

impl fmt::Display for StepLimit {
    /// Writes the value as text.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Limited(steps) => write!(f, "{steps}"),
            Self::Unlimited => f.write_str(UNLIMITED),
        }
    }
}

impl Serialize for StepLimit {
    /// Serializes the value.
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Limited(steps) => serializer.serialize_u32(*steps),
            Self::Unlimited => serializer.serialize_str(UNLIMITED),
        }
    }
}

deserialize_number_or_text!(StepLimit);
fixed_schema!(
    StepLimit,
    "StepLimit",
    json!({
        "description": "Number of steps 1..100000, or \"unlimited\".",
        "anyOf": [
            { "type": "integer", "minimum": 1, "maximum": StepLimit::MAX },
            { "const": UNLIMITED }
        ]
    })
);

/// Age limit of the log: a duration in the range `10s..=365d`, or
/// `unlimited`.
///
/// # Examples
///
/// ```
/// use nurt_contracts::config::AgeLimit;
///
/// assert_eq!("30m".parse::<AgeLimit>().unwrap().to_string(), "30m");
/// assert!("5s".parse::<AgeLimit>().is_err());
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AgeLimit {
    /// Limit, `10s..=365d`.
    Limited(DurationSetting),
    /// No age limit.
    Unlimited,
}

impl AgeLimit {
    /// Shortest accepted age limit (ten seconds).
    pub const MIN: DurationSetting = DurationSetting::from_secs(10);
    /// Longest accepted age limit (365 days).
    pub const MAX: DurationSetting = DurationSetting::from_secs(365 * 24 * 3600);

    /// Creates the setting from a number.
    fn from_number(number: i128) -> Result<Self, SettingParseError> {
        DurationSetting::from_number(number).map(Self::Limited)
    }
}

impl FromStr for AgeLimit {
    type Err = SettingParseError;

    /// Parses the value from text.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        if text == UNLIMITED {
            return Ok(Self::Unlimited);
        }
        let age: DurationSetting = text.parse()?;
        if age < Self::MIN || age > Self::MAX {
            return Err(SettingParseError::new(format!(
                "age limit {age} is out of range {}..{}; use \"unlimited\" for no limit",
                Self::MIN,
                Self::MAX
            )));
        }
        Ok(Self::Limited(age))
    }
}

impl fmt::Display for AgeLimit {
    /// Writes the value as text.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Limited(age) => age.fmt(f),
            Self::Unlimited => f.write_str(UNLIMITED),
        }
    }
}

serialize_as_text!(AgeLimit);
deserialize_number_or_text!(AgeLimit);
fixed_schema!(
    AgeLimit,
    "AgeLimit",
    json!({
        "description": "Duration 10s..365d (for example \"30m\"), or \"unlimited\".",
        "type": "string",
        "pattern": AGE_LIMIT_PATTERN
    })
);

/// Size budget of the log on one volume: absolute size (at least 1 MiB),
/// percentage of the capacity (`1%..=90%`), percentage of the free space
/// including log data (`1%free..=100%free`), or `unlimited`.
///
/// # Examples
///
/// ```
/// use nurt_contracts::config::{Percent, SizeLimit};
///
/// assert_eq!("10%".parse::<SizeLimit>().unwrap(), SizeLimit::OfCapacity(Percent::from_percent(10)));
/// assert_eq!("50%free".parse::<SizeLimit>().unwrap().to_string(), "50%free");
/// assert!("95%".parse::<SizeLimit>().is_err());
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SizeLimit {
    /// Absolute logical bytes.
    Bytes(SizeSetting),
    /// Percentage of the volume capacity, clamped to
    /// `nurt-trash.max_size_min..=nurt-trash.max_size_max`.
    OfCapacity(Percent),
    /// Percentage of the free space including log data, clamped like
    /// [`SizeLimit::OfCapacity`].
    OfFree(Percent),
    /// No size budget; only the space reserve limits the log.
    Unlimited,
}

impl SizeLimit {
    /// Smallest accepted absolute budget (1 MiB).
    pub const MIN_BYTES: u64 = 1 << 20;

    /// Smallest share of the capacity or of the free space, in percent.
    const SHARE_MIN_PERCENT: u32 = 1;

    /// Largest share of the volume capacity, in percent.
    const CAPACITY_SHARE_MAX_PERCENT: u32 = 90;

    /// Largest share of the free space, in percent.
    const FREE_SHARE_MAX_PERCENT: u32 = 100;

    /// Creates the setting from a number.
    fn from_number(number: i128) -> Result<Self, SettingParseError> {
        SizeSetting::from_number(number).and_then(Self::bytes)
    }

    /// Creates the limit from the size, checking its lower bound.
    fn bytes(size: SizeSetting) -> Result<Self, SettingParseError> {
        if size.bytes() < Self::MIN_BYTES {
            return Err(SettingParseError::new(format!(
                "size budget {size} is below the minimum {}",
                SizeSetting::from_bytes(Self::MIN_BYTES)
            )));
        }
        Ok(Self::Bytes(size))
    }
}

impl FromStr for SizeLimit {
    type Err = SettingParseError;

    /// Parses the value from text.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        if text == UNLIMITED {
            Ok(Self::Unlimited)
        } else if let Some(percent) = text.strip_suffix("free") {
            let share: Percent = percent.parse()?;
            share
                .in_range(
                    Self::SHARE_MIN_PERCENT,
                    Self::FREE_SHARE_MAX_PERCENT,
                    "free space share",
                )
                .map(Self::OfFree)
        } else if text.ends_with('%') {
            let share: Percent = text.parse()?;
            share
                .in_range(
                    Self::SHARE_MIN_PERCENT,
                    Self::CAPACITY_SHARE_MAX_PERCENT,
                    "capacity share",
                )
                .map(Self::OfCapacity)
        } else {
            text.parse().and_then(Self::bytes)
        }
    }
}

impl fmt::Display for SizeLimit {
    /// Writes the value as text.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Bytes(size) => size.fmt(f),
            Self::OfCapacity(percent) => percent.fmt(f),
            Self::OfFree(percent) => write!(f, "{percent}free"),
            Self::Unlimited => f.write_str(UNLIMITED),
        }
    }
}

serialize_as_text!(SizeLimit);
deserialize_number_or_text!(SizeLimit);
fixed_schema!(
    SizeLimit,
    "SizeLimit",
    json!({
        "description": "Size (for example \"20gib\"), percentage of the volume capacity (\"10%\"), percentage of the free space (\"50%free\") or \"unlimited\".",
        "anyOf": [
            { "type": "string", "pattern": SIZE_LIMIT_PATTERN },
            { "type": "integer", "minimum": SizeLimit::MIN_BYTES }
        ]
    })
);

/// Size limit that can be switched off: absolute size or `unlimited`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ByteLimit {
    /// Absolute size.
    Bytes(SizeSetting),
    /// No limit.
    Unlimited,
}

impl ByteLimit {
    /// Creates the setting from a number.
    fn from_number(number: i128) -> Result<Self, SettingParseError> {
        SizeSetting::from_number(number).map(Self::Bytes)
    }
}

impl FromStr for ByteLimit {
    type Err = SettingParseError;

    /// Parses the value from text.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        if text == UNLIMITED {
            Ok(Self::Unlimited)
        } else {
            text.parse().map(Self::Bytes)
        }
    }
}

impl fmt::Display for ByteLimit {
    /// Writes the value as text.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Bytes(size) => size.fmt(f),
            Self::Unlimited => f.write_str(UNLIMITED),
        }
    }
}

serialize_as_text!(ByteLimit);
deserialize_number_or_text!(ByteLimit);
fixed_schema!(
    ByteLimit,
    "ByteLimit",
    json!({
        "description": "Size (for example \"256mib\") or \"unlimited\".",
        "anyOf": [
            { "type": "string", "pattern": BYTE_LIMIT_PATTERN },
            { "type": "integer", "minimum": 0 }
        ]
    })
);

/// Handling of an operation larger than the size budget of the trash.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Oversize {
    /// Perform the operation without keeping the previous content; the report
    /// marks it as irreversible (`too_large_for_trash`).
    #[default]
    Skip,
    /// Keep the entry above the budget; other entries expire first.
    Keep,
}

/// Clock that measures the age of log entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AgeClock {
    /// Wall-clock time; entries age while the computer sleeps or is off.
    #[default]
    Wall,
    /// Time the computer is running; sleep and power-off do not count.
    Active,
}

/// Strategy of keeping the previous content of an overwritten file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum OverwriteStrategy {
    /// Keep the old file by exchanging names (or a backup name or hard link),
    /// falling back to a clone or a copy.
    #[default]
    Exchange,
    /// Keep a clone when the volume supports it, otherwise a copy.
    CloneOrCopy,
}

/// Detection of file changes made by a program started with `run`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum TrackChanges {
    /// Scan of the watched paths, accelerated by file system events.
    #[default]
    Auto,
    /// Scan of the watched paths before and after the program.
    Scan,
    /// File system events only.
    Events,
    /// No detection.
    #[serde(rename = "none")]
    Disabled,
}

/// Keeping the previous content of files before a program runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum PreimageMode {
    /// Clone or copy the declared and watched files within the configured
    /// budget and limits.
    #[default]
    Auto,
    /// Do not keep previous content; changed files are reported as
    /// irreversible.
    Off,
}

/// Supervision of programs that continue in the background after the command
/// line interface exits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Supervisor {
    /// A long-lived process supervises background programs: the embedding
    /// process, or a detached supervisor started by the command line.
    #[default]
    Auto,
    /// Background programs are available only inside a long-lived process.
    #[serde(rename = "none")]
    Disabled,
}

/// Language of messages and help.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Language {
    /// English.
    #[default]
    En,
    /// Polish.
    Pl,
}

/// Colour output for people.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ColorMode {
    /// Colours when the output is a terminal and `NO_COLOR` is not set.
    #[default]
    Auto,
    /// Always colours.
    Always,
    /// Never colours.
    Never,
}

/// Line ending of newly created text files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LineEnding {
    /// `\n`.
    #[default]
    Lf,
    /// `\r\n`.
    Crlf,
}

/// YAML version assumed when a document does not declare one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, JsonSchema)]
pub enum YamlVersion {
    /// YAML 1.1 (`yes`, `no`, `on`, `off` are booleans).
    #[serde(rename = "1.1")]
    V1_1,
    /// YAML 1.2.
    #[default]
    #[serde(rename = "1.2")]
    V1_2,
}

/// Source of information about installed programs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ProgramSource {
    /// Programs found in `PATH`.
    Path,
    /// Databases of package managers.
    Package,
    /// Applications registered with the operating system.
    App,
    /// Manual pages and `whatis`.
    Man,
    /// External catalogs in the format `nurt-program-catalog/1`.
    Catalog,
}

/// Verification of SSH host keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum KnownHosts {
    /// Only hosts present in the known hosts files.
    #[default]
    Strict,
    /// Unknown hosts are accepted and recorded; changed keys are refused.
    AcceptNew,
}

/// Holder of the secret key for OpenPGP signatures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum OpenPgpSource {
    /// A running gpg-agent.
    GpgAgent,
    /// The key file named by `git.signing.key_file`.
    KeyFile,
}

/// Installation mode of the background service.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ServiceMode {
    /// Service of the user account (on Linux with lingering enabled, so that
    /// it runs without a login session).
    #[default]
    User,
    /// System service; recommended for servers.
    System,
}

/// Level of diagnostic logs of the program.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LogLevel {
    /// Errors only.
    Error,
    /// Errors and warnings.
    #[default]
    Warn,
    /// Informational messages.
    Info,
    /// Debugging messages.
    Debug,
    /// All messages.
    Trace,
}

/// Mode of the language server allowance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ServerAllowMode {
    /// Every configured server may be started.
    #[default]
    All,
    /// No server is started; code commands use syntax analysis only.
    Off,
}

/// Language servers that may be started: all, none, or the listed languages.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum ServerAllow {
    /// `"all"` or `"off"`.
    Mode(ServerAllowMode),
    /// Names of languages whose servers may be started.
    Languages(Vec<String>),
}

impl Default for ServerAllow {
    /// Creates the default value.
    fn default() -> Self {
        Self::Mode(ServerAllowMode::All)
    }
}

/// External catalog of programs: a path, or a table with options.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum CatalogSource {
    /// Path of a catalog file or directory.
    Path(String),
    /// Catalog with options.
    Entry(CatalogEntry),
}

/// External catalog of programs with options.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct CatalogEntry {
    /// Path of the catalog file or directory.
    pub path: String,
    /// Order among catalogs; a higher priority wins when catalogs describe
    /// the same program. Default `0`.
    #[serde(default)]
    pub priority: i32,
    /// Whether the catalog is used. Default `true`.
    #[serde(default = "default_true")]
    pub enabled: bool,
}

/// Returns true as the default value.
const fn default_true() -> bool {
    true
}

/// Converts the items into a list of strings.
fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| (*item).to_owned()).collect()
}

mod remote_section;
pub use self::remote_section::*;
mod resolution;
pub use self::resolution::*;
mod sandbox_section;
pub use self::sandbox_section::*;
mod sections;
pub use self::sections::*;
#[cfg(test)]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
