// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-bcl::culture
// Responsibility:   Culture data and the System.Globalization types.
// Dependencies:     nurt-ps-runtime, parking_lot
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Cultures and the `System.Globalization` types.
//!
//! Danaco Nurt carries the data of a few cultures (`en-US`, `en-GB`, `pl-PL`,
//! `de-DE`, `fr-FR` and the invariant culture). Any other culture name
//! raises `CultureNotFoundException`.

use std::cmp::Ordering;

use nurt_ps_runtime::context::CallContext;
use nurt_ps_runtime::error::RuntimeError;
use nurt_ps_runtime::types::MemberInfo;
use nurt_ps_runtime::value::{Value, fold_case};
use parking_lot::RwLock;

use crate::base::{
    BclObject, BclType, MemberResult, Module, ValueResult, as_obj, defs, make, state_of,
};
use crate::util::{string_array, text_arg};

/// Data of one culture.
pub(crate) struct Culture {
    pub(crate) name: &'static str,
    pub(crate) english: &'static str,
    pub(crate) two_letter: &'static str,
    pub(crate) lcid: i32,
    pub(crate) decimal: &'static str,
    pub(crate) group: &'static str,
    pub(crate) currency: &'static str,
    pub(crate) cur_pos: &'static str,
    pub(crate) cur_neg: &'static str,
    pub(crate) pct_pos: &'static str,
    pub(crate) pct_neg: &'static str,
    pub(crate) months: [&'static str; 12],
    pub(crate) months_abbr: [&'static str; 12],
    pub(crate) months_gen: [&'static str; 12],
    pub(crate) days: [&'static str; 7],
    pub(crate) days_abbr: [&'static str; 7],
    pub(crate) am: &'static str,
    pub(crate) pm: &'static str,
    pub(crate) date_sep: &'static str,
    pub(crate) time_sep: &'static str,
    pub(crate) short_date: &'static str,
    pub(crate) long_date: &'static str,
    pub(crate) short_time: &'static str,
    pub(crate) long_time: &'static str,
    pub(crate) first_day: i32,
}

const EN_MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const EN_MONTHS_ABBR: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
const EN_DAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];
const EN_DAYS_ABBR: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

/// The invariant culture.
pub(crate) static INVARIANT: Culture = Culture {
    name: "",
    english: "Invariant Language (Invariant Country)",
    two_letter: "iv",
    lcid: 127,
    decimal: ".",
    group: ",",
    currency: "\u{a4}",
    cur_pos: "\u{a4}n",
    cur_neg: "(\u{a4}n)",
    pct_pos: "n %",
    pct_neg: "-n %",
    months: EN_MONTHS,
    months_abbr: EN_MONTHS_ABBR,
    months_gen: EN_MONTHS,
    days: EN_DAYS,
    days_abbr: EN_DAYS_ABBR,
    am: "AM",
    pm: "PM",
    date_sep: "/",
    time_sep: ":",
    short_date: "MM/dd/yyyy",
    long_date: "dddd, dd MMMM yyyy",
    short_time: "HH:mm",
    long_time: "HH:mm:ss",
    first_day: 0,
};

/// `en-US`.
pub(crate) static EN_US: Culture = Culture {
    name: "en-US",
    english: "English (United States)",
    two_letter: "en",
    lcid: 1033,
    decimal: ".",
    group: ",",
    currency: "$",
    cur_pos: "$n",
    cur_neg: "-$n",
    pct_pos: "n%",
    pct_neg: "-n%",
    months: EN_MONTHS,
    months_abbr: EN_MONTHS_ABBR,
    months_gen: EN_MONTHS,
    days: EN_DAYS,
    days_abbr: EN_DAYS_ABBR,
    am: "AM",
    pm: "PM",
    date_sep: "/",
    time_sep: ":",
    short_date: "M/d/yyyy",
    long_date: "dddd, MMMM d, yyyy",
    short_time: "h:mm tt",
    long_time: "h:mm:ss tt",
    first_day: 0,
};

static EN_GB: Culture = Culture {
    name: "en-GB",
    english: "English (United Kingdom)",
    two_letter: "en",
    lcid: 2057,
    decimal: ".",
    group: ",",
    currency: "\u{a3}",
    cur_pos: "\u{a3}n",
    cur_neg: "-\u{a3}n",
    pct_pos: "n%",
    pct_neg: "-n%",
    months: EN_MONTHS,
    months_abbr: EN_MONTHS_ABBR,
    months_gen: EN_MONTHS,
    days: EN_DAYS,
    days_abbr: EN_DAYS_ABBR,
    am: "am",
    pm: "pm",
    date_sep: "/",
    time_sep: ":",
    short_date: "dd/MM/yyyy",
    long_date: "dddd, d MMMM yyyy",
    short_time: "HH:mm",
    long_time: "HH:mm:ss",
    first_day: 1,
};

static PL_PL: Culture = Culture {
    name: "pl-PL",
    english: "Polish (Poland)",
    two_letter: "pl",
    lcid: 1045,
    decimal: ",",
    group: "\u{a0}",
    currency: "z\u{142}",
    cur_pos: "n\u{a0}z\u{142}",
    cur_neg: "-n\u{a0}z\u{142}",
    pct_pos: "n%",
    pct_neg: "-n%",
    months: [
        "stycze\u{144}",
        "luty",
        "marzec",
        "kwiecie\u{144}",
        "maj",
        "czerwiec",
        "lipiec",
        "sierpie\u{144}",
        "wrzesie\u{144}",
        "pa\u{17a}dziernik",
        "listopad",
        "grudzie\u{144}",
    ],
    months_abbr: [
        "sty",
        "lut",
        "mar",
        "kwi",
        "maj",
        "cze",
        "lip",
        "sie",
        "wrz",
        "pa\u{17a}",
        "lis",
        "gru",
    ],
    months_gen: [
        "stycznia",
        "lutego",
        "marca",
        "kwietnia",
        "maja",
        "czerwca",
        "lipca",
        "sierpnia",
        "wrze\u{15b}nia",
        "pa\u{17a}dziernika",
        "listopada",
        "grudnia",
    ],
    days: [
        "niedziela",
        "poniedzia\u{142}ek",
        "wtorek",
        "\u{15b}roda",
        "czwartek",
        "pi\u{105}tek",
        "sobota",
    ],
    days_abbr: ["niedz.", "pon.", "wt.", "\u{15b}r.", "czw.", "pt.", "sob."],
    am: "AM",
    pm: "PM",
    date_sep: ".",
    time_sep: ":",
    short_date: "dd.MM.yyyy",
    long_date: "d MMMM yyyy",
    short_time: "HH:mm",
    long_time: "HH:mm:ss",
    first_day: 1,
};

static DE_DE: Culture = Culture {
    name: "de-DE",
    english: "German (Germany)",
    two_letter: "de",
    lcid: 1031,
    decimal: ",",
    group: ".",
    currency: "\u{20ac}",
    cur_pos: "n\u{a0}\u{20ac}",
    cur_neg: "-n\u{a0}\u{20ac}",
    pct_pos: "n\u{a0}%",
    pct_neg: "-n\u{a0}%",
    months: [
        "Januar",
        "Februar",
        "M\u{e4}rz",
        "April",
        "Mai",
        "Juni",
        "Juli",
        "August",
        "September",
        "Oktober",
        "November",
        "Dezember",
    ],
    months_abbr: [
        "Jan", "Feb", "M\u{e4}r", "Apr", "Mai", "Jun", "Jul", "Aug", "Sep", "Okt", "Nov", "Dez",
    ],
    months_gen: [
        "Januar",
        "Februar",
        "M\u{e4}rz",
        "April",
        "Mai",
        "Juni",
        "Juli",
        "August",
        "September",
        "Oktober",
        "November",
        "Dezember",
    ],
    days: [
        "Sonntag",
        "Montag",
        "Dienstag",
        "Mittwoch",
        "Donnerstag",
        "Freitag",
        "Samstag",
    ],
    days_abbr: ["So", "Mo", "Di", "Mi", "Do", "Fr", "Sa"],
    am: "AM",
    pm: "PM",
    date_sep: ".",
    time_sep: ":",
    short_date: "dd.MM.yyyy",
    long_date: "dddd, d. MMMM yyyy",
    short_time: "HH:mm",
    long_time: "HH:mm:ss",
    first_day: 1,
};

static FR_FR: Culture = Culture {
    name: "fr-FR",
    english: "French (France)",
    two_letter: "fr",
    lcid: 1036,
    decimal: ",",
    group: "\u{202f}",
    currency: "\u{20ac}",
    cur_pos: "n\u{a0}\u{20ac}",
    cur_neg: "-n\u{a0}\u{20ac}",
    pct_pos: "n\u{202f}%",
    pct_neg: "-n\u{202f}%",
    months: [
        "janvier",
        "f\u{e9}vrier",
        "mars",
        "avril",
        "mai",
        "juin",
        "juillet",
        "ao\u{fb}t",
        "septembre",
        "octobre",
        "novembre",
        "d\u{e9}cembre",
    ],
    months_abbr: [
        "janv.",
        "f\u{e9}vr.",
        "mars",
        "avr.",
        "mai",
        "juin",
        "juil.",
        "ao\u{fb}t",
        "sept.",
        "oct.",
        "nov.",
        "d\u{e9}c.",
    ],
    months_gen: [
        "janvier",
        "f\u{e9}vrier",
        "mars",
        "avril",
        "mai",
        "juin",
        "juillet",
        "ao\u{fb}t",
        "septembre",
        "octobre",
        "novembre",
        "d\u{e9}cembre",
    ],
    days: [
        "dimanche", "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi",
    ],
    days_abbr: ["dim.", "lun.", "mar.", "mer.", "jeu.", "ven.", "sam."],
    am: "AM",
    pm: "PM",
    date_sep: "/",
    time_sep: ":",
    short_date: "dd/MM/yyyy",
    long_date: "dddd d MMMM yyyy",
    short_time: "HH:mm",
    long_time: "HH:mm:ss",
    first_day: 1,
};

static OVERRIDE: RwLock<Option<&'static Culture>> = RwLock::new(None);

/// The culture named `name`, compared without regard to case; `None` for
/// an unknown name.
pub(crate) fn by_name(name: &str) -> Option<&'static Culture> {
    let folded = name.trim().replace('_', "-").to_lowercase();
    match folded.as_str() {
        "" | "invariant" => Some(&INVARIANT),
        "en-us" | "en" => Some(&EN_US),
        "en-gb" => Some(&EN_GB),
        "pl-pl" | "pl" => Some(&PL_PL),
        "de-de" | "de" => Some(&DE_DE),
        "fr-fr" | "fr" => Some(&FR_FR),
        _ => None,
    }
}

/// `CurrentCulture`: the override, else the culture of `LC_ALL` or `LANG`,
/// else `en-US`.
pub(crate) fn current(cx: &dyn CallContext) -> &'static Culture {
    if let Some(found) = *OVERRIDE.read() {
        return found;
    }
    for variable in ["LC_ALL", "LANG"] {
        if let Some(value) = cx.env_var(variable) {
            let head = value.split('.').next().unwrap_or("");
            let head = head.split('@').next().unwrap_or("");
            if head.is_empty() || head == "C" || head == "POSIX" {
                continue;
            }
            if let Some(found) = by_name(head) {
                return found;
            }
        }
    }
    &EN_US
}

/// Builds the error that reports that the culture was not found.
fn culture_not_found(name: &str) -> RuntimeError {
    RuntimeError::new(
        "System.Globalization.CultureNotFoundException",
        format!(
            "Culture is not supported. (Parameter 'name')\n{name} is an invalid culture identifier."
        ),
    )
}

/// State of a `CultureInfo` object.
pub(crate) struct CultureData(pub(crate) &'static Culture);

/// A culture from an argument: `$null` is the current culture, a
/// `CultureInfo` object or a name.
pub(crate) fn culture_arg(
    cx: &mut dyn CallContext,
    value: &Value,
) -> Result<&'static Culture, RuntimeError> {
    if value.is_null() {
        return Ok(current(cx));
    }
    if let Some(data) = state_of::<CultureData>(value) {
        return Ok(data.0);
    }
    if let Value::String(text) = value {
        return by_name(text).ok_or_else(|| culture_not_found(text));
    }
    let text = text_arg(cx, value);
    by_name(&text).ok_or_else(|| culture_not_found(&text))
}

/// Wraps a culture as a `CultureInfo` object.
pub(crate) fn culture_value(culture: &'static Culture) -> ValueResult {
    make("System.Globalization.CultureInfo", CultureData(culture))
}

/// Compares two strings the way an invariant culture orders them: letters
/// by base letter first, lower case before upper case on a tie.
pub(crate) fn culture_compare(left: &str, right: &str) -> Ordering {
    let key = |text: &str| -> Vec<char> {
        text.chars()
            .map(|c| c.to_lowercase().next().unwrap_or(c))
            .collect()
    };
    let (kl, kr) = (key(left), key(right));
    let primary = kl.cmp(&kr);
    if primary != Ordering::Equal {
        return primary;
    }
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
    left.chars().count().cmp(&right.chars().count())
}

/// `TextInfo.ToTitleCase`: the first letter of each word in upper case, the
/// rest in lower case; an all upper-case word is kept.
pub(crate) fn title_case(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut word = String::new();
    let flush = |word: &mut String, out: &mut String| {
        if word.is_empty() {
            return;
        }
        let letters: Vec<char> = word.chars().filter(|c| c.is_alphabetic()).collect();
        let all_upper = letters.len() > 1 && letters.iter().all(|c| c.is_uppercase());
        if all_upper {
            out.push_str(word);
        } else {
            let mut first = true;
            for c in word.chars() {
                if first {
                    out.extend(c.to_uppercase());
                    first = false;
                } else {
                    out.extend(c.to_lowercase());
                }
            }
        }
        word.clear();
    };
    for c in text.chars() {
        if c.is_alphanumeric() || c == '\'' {
            word.push(c);
        } else {
            flush(&mut word, &mut out);
            out.push(c);
        }
    }
    flush(&mut word, &mut out);
    out
}

/// Converts the strings into an array value.
fn strings(cx: &mut dyn CallContext, items: &[&str]) -> Value {
    let owned: Vec<String> = items.iter().map(|s| (*s).to_owned()).collect();
    string_array(cx, &owned)
}

/// `System.Globalization.CultureInfo`.
pub(crate) struct CultureModule;

impl Module for CultureModule {
    /// Constructs the culture object from the arguments.
    fn construct(&self, _ty: &BclType, args: &[Value], cx: &mut dyn CallContext) -> ValueResult {
        match args {
            [name] | [name, _] => {
                let text = text_arg(cx, name);
                let found = by_name(&text).ok_or_else(|| culture_not_found(&text))?;
                culture_value(found)
            }
            _ => Err(crate::util::no_ctor("System.Globalization.CultureInfo")),
        }
    }

    /// Converts the value to the culture.
    fn convert_from(&self, _ty: &BclType, value: &Value, cx: &mut dyn CallContext) -> MemberResult {
        match value {
            Value::String(text) => {
                let found = by_name(text).ok_or_else(|| culture_not_found(text))?;
                Ok(Some(culture_value(found)?))
            }
            Value::Instance(_) if state_of::<CultureData>(value).is_some() => {
                Ok(Some(value.clone()))
            }
            _ => {
                let _ = cx;
                Ok(None)
            }
        }
    }

    /// Returns the value of the static member with the name.
    fn static_get(&self, _ty: &BclType, name: &str, cx: &mut dyn CallContext) -> MemberResult {
        match name {
            "invariantculture" => Ok(Some(culture_value(&INVARIANT)?)),
            "currentculture" | "currentuiculture" | "installeduiculture" => {
                Ok(Some(culture_value(current(cx))?))
            }
            "defaultthreadcurrentculture" | "defaultthreadcurrentuiculture" => {
                Ok(Some(Value::Null))
            }
            _ => Ok(None),
        }
    }

    /// Sets the static member with the name to the value.
    fn static_set(
        &self,
        _ty: &BclType,
        name: &str,
        value: Value,
        cx: &mut dyn CallContext,
    ) -> Result<bool, RuntimeError> {
        match name {
            "currentculture" | "currentuiculture" => {
                let found = culture_arg(cx, &value)?;
                *OVERRIDE.write() = Some(found);
                Ok(true)
            }
            "defaultthreadcurrentculture" | "defaultthreadcurrentuiculture" => Ok(true),
            _ => Ok(false),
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
        match (name, args) {
            (
                "getcultureinfo" | "createspecificculture" | "getcultureinfobyietflanguagetag",
                [first],
            ) => {
                let text = text_arg(cx, first);
                let found = by_name(&text).ok_or_else(|| culture_not_found(&text))?;
                Ok(Some(culture_value(found)?))
            }
            ("getcultureinfo" | "createspecificculture", _) => {
                Err(crate::util::no_overload(name, args.len()))
            }
            _ => Ok(None),
        }
    }

    /// Returns the descriptions of the static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("InvariantCulture", "cultureinfo InvariantCulture {get;}"),
                ("CurrentCulture", "cultureinfo CurrentCulture {get;set;}"),
                (
                    "CurrentUICulture",
                    "cultureinfo CurrentUICulture {get;set;}",
                ),
                (
                    "InstalledUICulture",
                    "cultureinfo InstalledUICulture {get;}",
                ),
                ("GetCultureInfo", "cultureinfo GetCultureInfo(string name)"),
                (
                    "CreateSpecificCulture",
                    "cultureinfo CreateSpecificCulture(string name)",
                ),
            ],
            true,
        )
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("Name", "string Name {get;}"),
                ("DisplayName", "string DisplayName {get;}"),
                ("EnglishName", "string EnglishName {get;}"),
                ("NativeName", "string NativeName {get;}"),
                ("IetfLanguageTag", "string IetfLanguageTag {get;}"),
                (
                    "TwoLetterISOLanguageName",
                    "string TwoLetterISOLanguageName {get;}",
                ),
                ("LCID", "int LCID {get;}"),
                ("IsNeutralCulture", "bool IsNeutralCulture {get;}"),
                ("TextInfo", "System.Globalization.TextInfo TextInfo {get;}"),
                (
                    "NumberFormat",
                    "System.Globalization.NumberFormatInfo NumberFormat {get;}",
                ),
                (
                    "DateTimeFormat",
                    "System.Globalization.DateTimeFormatInfo DateTimeFormat {get;}",
                ),
                ("ToString", "string ToString()"),
                ("Equals", "bool Equals(System.Object obj)"),
            ],
            false,
        )
    }

    /// Returns the value of the property with the name.
    fn obj_get(&self, obj: &BclObject, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        let Some(data) = obj.data::<CultureData>() else {
            return Ok(None);
        };
        let c = data.0;
        let value = match name {
            "name" | "ietflanguagetag" => Value::string(c.name),
            "displayname" | "englishname" | "nativename" => Value::string(c.english),
            "twoletterisolanguagename" => Value::string(c.two_letter),
            "lcid" | "keyboardlayoutid" => Value::Int32(c.lcid),
            "isneutralculture" => Value::Bool(false),
            "isreadonly" => Value::Bool(true),
            "textinfo" => make("System.Globalization.TextInfo", AuxData(c))?,
            "numberformat" => make("System.Globalization.NumberFormatInfo", AuxData(c))?,
            "datetimeformat" => make("System.Globalization.DateTimeFormatInfo", AuxData(c))?,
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
        _cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Some(data) = obj.data::<CultureData>() else {
            return Ok(None);
        };
        match (name, args.len()) {
            ("clone", 0) => Ok(Some(culture_value(data.0)?)),
            _ => Ok(None),
        }
    }

    /// Returns the text of the object.
    fn obj_text(&self, obj: &BclObject, _cx: &mut dyn CallContext) -> String {
        match obj.data::<CultureData>() {
            Some(data) => data.0.name.to_owned(),
            None => String::new(),
        }
    }

    /// Returns whether the object equals the other value.
    fn obj_equals(&self, obj: &BclObject, other: &Value, _cx: &mut dyn CallContext) -> bool {
        match (obj.data::<CultureData>(), state_of::<CultureData>(other)) {
            (Some(a), Some(b)) => fold_case(a.0.name) == fold_case(b.0.name),
            _ => false,
        }
    }

    /// Returns the key under which the object is hashed.
    fn obj_hash_key(&self, obj: &BclObject) -> Option<String> {
        obj.data::<CultureData>()
            .map(|d| format!("culture:{}", d.0.name))
    }
}

/// State of the helper objects of a culture.
pub(crate) struct AuxData(pub(crate) &'static Culture);

/// Returns the culture held by the auxiliary object.
fn aux(obj: &BclObject) -> Option<&'static Culture> {
    obj.data::<AuxData>().map(|d| d.0)
}

/// `System.Globalization.TextInfo`.
pub(crate) struct TextInfoModule;

impl Module for TextInfoModule {
    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("CultureName", "string CultureName {get;}"),
                ("ListSeparator", "string ListSeparator {get;set;}"),
                ("IsRightToLeft", "bool IsRightToLeft {get;}"),
                (
                    "ToLower",
                    "string ToLower(string str), char ToLower(char c)",
                ),
                (
                    "ToUpper",
                    "string ToUpper(string str), char ToUpper(char c)",
                ),
                ("ToTitleCase", "string ToTitleCase(string str)"),
            ],
            false,
        )
    }

    /// Returns the value of the property with the name.
    fn obj_get(&self, obj: &BclObject, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        let Some(c) = aux(obj) else {
            return Ok(None);
        };
        Ok(match name {
            "culturename" => Some(Value::string(c.name)),
            "listseparator" => Some(Value::string(if c.decimal == "," { ";" } else { "," })),
            "isrighttoleft" => Some(Value::Bool(false)),
            _ => None,
        })
    }

    /// Calls the method with the name on the object.
    fn obj_call(
        &self,
        _obj: &BclObject,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let [first] = args else {
            return Ok(None);
        };
        if !matches!(name, "totitlecase" | "toupper" | "tolower") {
            return Ok(None);
        }
        if let Value::Char(unit) = first {
            let text = String::from_utf16_lossy(&[*unit]);
            let changed = if name == "toupper" {
                text.to_uppercase()
            } else {
                text.to_lowercase()
            };
            let units: Vec<u16> = changed.encode_utf16().collect();
            return Ok(Some(Value::Char(units.first().copied().unwrap_or(*unit))));
        }
        let text = text_arg(cx, first);
        let result = match name {
            "totitlecase" => title_case(&text),
            "toupper" => text.to_uppercase(),
            _ => text.to_lowercase(),
        };
        Ok(Some(Value::string(result)))
    }

    /// Returns the text of the object.
    fn obj_text(&self, obj: &BclObject, _cx: &mut dyn CallContext) -> String {
        match aux(obj) {
            Some(c) => format!("TextInfo - {}", c.name),
            None => String::new(),
        }
    }
}

/// `System.Globalization.NumberFormatInfo`.
pub(crate) struct NumberFormatModule;

impl Module for NumberFormatModule {
    /// Returns the value of the static member with the name.
    fn static_get(&self, _ty: &BclType, name: &str, cx: &mut dyn CallContext) -> MemberResult {
        match name {
            "currentinfo" => Ok(Some(make(
                "System.Globalization.NumberFormatInfo",
                AuxData(current(cx)),
            )?)),
            "invariantinfo" => Ok(Some(make(
                "System.Globalization.NumberFormatInfo",
                AuxData(&INVARIANT),
            )?)),
            _ => Ok(None),
        }
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                (
                    "NumberDecimalSeparator",
                    "string NumberDecimalSeparator {get;}",
                ),
                ("NumberGroupSeparator", "string NumberGroupSeparator {get;}"),
                (
                    "CurrencyDecimalSeparator",
                    "string CurrencyDecimalSeparator {get;}",
                ),
                (
                    "CurrencyGroupSeparator",
                    "string CurrencyGroupSeparator {get;}",
                ),
                ("CurrencySymbol", "string CurrencySymbol {get;}"),
                ("PercentSymbol", "string PercentSymbol {get;}"),
                ("NegativeSign", "string NegativeSign {get;}"),
                ("PositiveSign", "string PositiveSign {get;}"),
                ("NumberDecimalDigits", "int NumberDecimalDigits {get;}"),
                ("NaNSymbol", "string NaNSymbol {get;}"),
                (
                    "PositiveInfinitySymbol",
                    "string PositiveInfinitySymbol {get;}",
                ),
                (
                    "NegativeInfinitySymbol",
                    "string NegativeInfinitySymbol {get;}",
                ),
            ],
            false,
        )
    }

    /// Returns the value of the property with the name.
    fn obj_get(&self, obj: &BclObject, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        let Some(c) = aux(obj) else {
            return Ok(None);
        };
        Ok(match name {
            "numberdecimalseparator" | "currencydecimalseparator" | "percentdecimalseparator" => {
                Some(Value::string(c.decimal))
            }
            "numbergroupseparator" | "currencygroupseparator" | "percentgroupseparator" => {
                Some(Value::string(c.group))
            }
            "currencysymbol" => Some(Value::string(c.currency)),
            "percentsymbol" => Some(Value::string("%")),
            "negativesign" => Some(Value::string("-")),
            "positivesign" => Some(Value::string("+")),
            "numberdecimaldigits" | "currencydecimaldigits" | "percentdecimaldigits" => {
                Some(Value::Int32(2))
            }
            "nansymbol" => Some(Value::string("NaN")),
            "positiveinfinitysymbol" => Some(Value::string("Infinity")),
            "negativeinfinitysymbol" => Some(Value::string("-Infinity")),
            _ => None,
        })
    }
}

/// `System.Globalization.DateTimeFormatInfo`.
pub(crate) struct DateFormatModule;

impl Module for DateFormatModule {
    /// Returns the value of the static member with the name.
    fn static_get(&self, _ty: &BclType, name: &str, cx: &mut dyn CallContext) -> MemberResult {
        match name {
            "currentinfo" => Ok(Some(make(
                "System.Globalization.DateTimeFormatInfo",
                AuxData(current(cx)),
            )?)),
            "invariantinfo" => Ok(Some(make(
                "System.Globalization.DateTimeFormatInfo",
                AuxData(&INVARIANT),
            )?)),
            _ => Ok(None),
        }
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("MonthNames", "string[] MonthNames {get;}"),
                (
                    "AbbreviatedMonthNames",
                    "string[] AbbreviatedMonthNames {get;}",
                ),
                ("DayNames", "string[] DayNames {get;}"),
                ("AbbreviatedDayNames", "string[] AbbreviatedDayNames {get;}"),
                ("ShortDatePattern", "string ShortDatePattern {get;}"),
                ("LongDatePattern", "string LongDatePattern {get;}"),
                ("ShortTimePattern", "string ShortTimePattern {get;}"),
                ("LongTimePattern", "string LongTimePattern {get;}"),
                ("AMDesignator", "string AMDesignator {get;}"),
                ("PMDesignator", "string PMDesignator {get;}"),
                ("DateSeparator", "string DateSeparator {get;}"),
                ("TimeSeparator", "string TimeSeparator {get;}"),
                ("FirstDayOfWeek", "System.DayOfWeek FirstDayOfWeek {get;}"),
            ],
            false,
        )
    }

    /// Returns the value of the property with the name.
    fn obj_get(&self, obj: &BclObject, name: &str, cx: &mut dyn CallContext) -> MemberResult {
        let Some(c) = aux(obj) else {
            return Ok(None);
        };
        let mut months: Vec<&str> = c.months.to_vec();
        months.push("");
        let mut abbr: Vec<&str> = c.months_abbr.to_vec();
        abbr.push("");
        Ok(match name {
            "monthnames" => Some(strings(cx, &months)),
            "abbreviatedmonthnames" => Some(strings(cx, &abbr)),
            "daynames" => Some(strings(cx, &c.days)),
            "abbreviateddaynames" => Some(strings(cx, &c.days_abbr)),
            "shortdatepattern" => Some(Value::string(c.short_date)),
            "longdatepattern" => Some(Value::string(c.long_date)),
            "shorttimepattern" => Some(Value::string(c.short_time)),
            "longtimepattern" => Some(Value::string(c.long_time)),
            "amdesignator" => Some(Value::string(c.am)),
            "pmdesignator" => Some(Value::string(c.pm)),
            "dateseparator" => Some(Value::string(c.date_sep)),
            "timeseparator" => Some(Value::string(c.time_sep)),
            "firstdayofweek" => Some(crate::util::enum_value(
                "System.DayOfWeek",
                i128::from(c.first_day),
            )),
            _ => None,
        })
    }
}

/// Resolves the culture of an optional trailing argument (`provider`).
pub(crate) fn optional_culture(
    cx: &mut dyn CallContext,
    value: Option<&Value>,
) -> Result<&'static Culture, RuntimeError> {
    match value {
        Some(v) => {
            if as_obj(v).is_some() || matches!(v, Value::String(_)) || v.is_null() {
                culture_arg(cx, v)
            } else {
                Ok(current(cx))
            }
        }
        None => Ok(current(cx)),
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
