// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-correct::values
// Responsibility:   Correction of names in typed places.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Correction of names in typed places: commands, parameters, enumeration
//! values (`V01`), record fields (`V02`), expression functions (`V03`) and
//! references to `let` names (`V04`).
//!
//! Every function takes the set of names valid in the place as data: the
//! caller derives it from the catalog, the input record or the program. The
//! same written word can be a synonym of different names in different kinds
//! of places (`length` is the field `size` and the function `len`); the kind
//! of the place decides.

use crate::distance::{NameEntry, NameIndex, NameKind, Nearest, Options, nearest};
use crate::policy::Class;
use crate::record::{Correction, CorrectionKind, RuleId};
use crate::tables::Tables;

/// Functions of the expression language, used when the caller has no other
/// list.
pub const FUNCTIONS: [&str; 72] = [
    "lower",
    "upper",
    "trim",
    "len",
    "abs",
    "round",
    "int",
    "number",
    "min",
    "max",
    "contains",
    "starts_with",
    "ends_with",
    "replace_text",
    "regex",
    "time",
    "now",
    "ago",
    "from_now",
    "parent",
    "join_path",
    "base64_encode",
    "base64_decode",
    "idna_encode",
    "idna_decode",
    "hex",
    "uuid",
    "random",
    "mod",
    "pow",
    "quotient",
    "bit_and",
    "bit_or",
    "bit_xor",
    "bit_not",
    "shift_left",
    "shift_right",
    "choose",
    "to_int",
    "to_number",
    "to_text",
    "format",
    "substring",
    "strip_prefix",
    "strip_suffix",
    "replace_first",
    "split",
    "join",
    "pad_left",
    "pad_right",
    "repeat_text",
    "index_of",
    "upper_first",
    "lower_first",
    "default",
    "require",
    "glob",
    "regex_escape",
    "regex_replace",
    "pid",
    "parent_pid",
    "hostname",
    "elapsed",
    "env",
    "sum",
    "sort",
    "reverse",
    "at",
    "format_time",
    "time_parts",
    "tz",
    "url_encode",
];

/// A name correction found by [`resolve`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameCorrection {
    /// Canonical name.
    pub to: String,
    /// Rule that applies.
    pub rule: RuleId,
    /// Certainty class.
    pub class: Class,
    /// Kind of the corrected element.
    pub kind: CorrectionKind,
    /// Edit distance after folding; 0 for notation and synonyms.
    pub distance: usize,
    /// The name is a command that changes the world or runs a program.
    pub effecting: bool,
}

impl NameCorrection {
    /// The correction record of this correction of the written text `from`.
    #[must_use]
    pub fn correction(&self, from: &str) -> Correction {
        Correction::new(self.rule, self.class, from, self.to.clone(), self.kind)
    }
}

/// Result of resolving a written name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Match {
    /// The name is written exactly as the canonical name.
    Same,
    /// The name is corrected.
    Corrected(NameCorrection),
    /// Two or more names are equally close; nothing is corrected.
    Tie(Vec<String>),
    /// No name is close enough.
    Unknown,
}

/// Builds the comparison set of a place: the given names, the synonyms of
/// the same kind whose target is among them, and, for commands, the habit
/// words.
#[must_use]
pub fn index(
    kind: NameKind,
    names: impl IntoIterator<Item = NameEntry>,
    tables: &Tables,
) -> NameIndex {
    let mut index = NameIndex::new(names);
    let targets: Vec<String> = index.entries().map(|entry| entry.text.clone()).collect();
    for entry in tables.name_entries() {
        let relevant = match &entry.role {
            crate::distance::NameRole::Synonym { to } => entry.kind == kind && targets.contains(to),
            crate::distance::NameRole::Habit => kind == NameKind::Command,
            crate::distance::NameRole::Name => false,
        };
        if relevant {
            index.insert(entry);
        }
    }
    index
}

/// Resolves the written name `written` in a place of `kind`.
///
/// Notation differences give `L03` (case) or `L04` (naming convention),
/// synonyms give the rule of their table entry, fuzzy matches give `L01`
/// (command), `L02` (parameter), `V01` (value), `V02` (field), `V03`
/// (function) or `V04` (`let` name), and prefixes give `L05`.
///
/// # Examples
///
/// ```
/// use nurt_correct::distance::{NameKind, Options};
/// use nurt_correct::tables::load_embedded;
/// use nurt_correct::values::{Match, resolve_in};
///
/// let tables = load_embedded().unwrap();
/// let options = Options::default();
/// let Match::Corrected(found) = resolve_in("dir", NameKind::Value, &["file", "directory", "link", "any"], &tables, &options) else {
///     panic!("expected a correction");
/// };
/// assert_eq!((found.to.as_str(), found.rule.to_string()), ("directory", "V01".to_owned()));
/// ```
/// The example shows the use of `resolve`.
#[must_use]
pub fn resolve(
    written: &str,
    kind: NameKind,
    index: &NameIndex,
    tables: &Tables,
    options: &Options,
) -> Match {
    let correction_kind = correction_kind(kind);
    match nearest(written, index, kind, options) {
        Nearest::Exact { to } if to == written => Match::Same,
        Nearest::Exact { to } => {
            let rule = if written.to_lowercase() == to.to_lowercase() {
                RuleId::L03
            } else {
                RuleId::L04
            };
            Match::Corrected(NameCorrection {
                to,
                rule,
                class: Class::Certain,
                kind: correction_kind,
                distance: 0,
                effecting: false,
            })
        }
        Nearest::Synonym { to } => {
            let entry = tables.synonym_entry(kind, written);
            Match::Corrected(NameCorrection {
                to,
                rule: entry.map_or(RuleId::L06, |entry| entry.rule),
                class: entry.map_or(Class::Certain, |entry| entry.class),
                kind: correction_kind,
                distance: 0,
                effecting: false,
            })
        }
        Nearest::Unique {
            to,
            distance,
            effecting,
        } => Match::Corrected(NameCorrection {
            to,
            rule: fuzzy_rule(kind),
            class: Class::Fuzzy,
            kind: correction_kind,
            distance,
            effecting,
        }),
        Nearest::Prefix { to } => Match::Corrected(NameCorrection {
            to,
            rule: RuleId::L05,
            class: Class::Fuzzy,
            kind: correction_kind,
            distance: 0,
            effecting: false,
        }),
        Nearest::Tie { names } => Match::Tie(names),
        Nearest::None => Match::Unknown,
    }
}

/// Resolves `written` among `names` of `kind`, with the synonyms of the
/// tables.
#[must_use]
pub fn resolve_in(
    written: &str,
    kind: NameKind,
    names: &[&str],
    tables: &Tables,
    options: &Options,
) -> Match {
    let index = index(
        kind,
        names.iter().map(|name| NameEntry::name(*name, kind)),
        tables,
    );
    resolve(written, kind, &index, tables, options)
}

/// `V01`: resolves an enumeration value among the values of one parameter.
#[must_use]
pub fn value(written: &str, values: &[&str], tables: &Tables, options: &Options) -> Match {
    resolve_in(written, NameKind::Value, values, tables, options)
}

/// `V01` for a parameter that selects the mode of an effect (`mode`,
/// `on_conflict`, `recursive`, `type` of `create`): like [`value`], but a
/// prefix never selects a mode.
#[must_use]
pub fn mode_value(written: &str, values: &[&str], tables: &Tables, options: &Options) -> Match {
    match value(written, values, tables, options) {
        Match::Corrected(found) if found.rule == RuleId::L05 => Match::Unknown,
        other => other,
    }
}

/// `V02`: resolves a field among the fields of the input record.
#[must_use]
pub fn field(written: &str, fields: &[&str], tables: &Tables, options: &Options) -> Match {
    resolve_in(written, NameKind::Field, fields, tables, options)
}

/// `V03`: resolves an expression function.
#[must_use]
pub fn function(written: &str, functions: &[&str], tables: &Tables, options: &Options) -> Match {
    resolve_in(written, NameKind::Function, functions, tables, options)
}

/// `V04`: resolves a reference `@x` among the `let` names of the program,
/// at distance 1 or less whatever the length of the name.
#[must_use]
pub fn let_name(written: &str, lets: &[&str], options: &Options) -> Match {
    let index = NameIndex::new(
        lets.iter()
            .map(|name| NameEntry::name(*name, NameKind::Let)),
    );
    let corrected = |to, rule, class, distance| {
        Match::Corrected(NameCorrection {
            to,
            rule,
            class,
            kind: CorrectionKind::Ref,
            distance,
            effecting: false,
        })
    };
    match nearest(written, &index, NameKind::Let, options) {
        Nearest::Exact { to } if to == written => Match::Same,
        Nearest::Exact { to } => corrected(to, RuleId::L03, Class::Certain, 0),
        Nearest::Unique { to, distance, .. } => corrected(to, RuleId::V04, Class::Fuzzy, distance),
        Nearest::Tie { names } => Match::Tie(names),
        _ => Match::Unknown,
    }
}

/// Returns the rule of a fuzzy match of the kind of name.
fn fuzzy_rule(kind: NameKind) -> RuleId {
    match kind {
        NameKind::Command | NameKind::Group => RuleId::L01,
        NameKind::Param => RuleId::L02,
        NameKind::Value => RuleId::V01,
        NameKind::Field => RuleId::V02,
        NameKind::Function => RuleId::V03,
        NameKind::Let => RuleId::V04,
    }
}

/// Returns the kind of the correction of the kind of name.
fn correction_kind(kind: NameKind) -> CorrectionKind {
    match kind {
        NameKind::Command | NameKind::Group => CorrectionKind::Command,
        NameKind::Param => CorrectionKind::Param,
        NameKind::Value => CorrectionKind::Value,
        NameKind::Field => CorrectionKind::Field,
        NameKind::Function => CorrectionKind::Function,
        NameKind::Let => CorrectionKind::Ref,
    }
}

#[cfg(test)]
#[path = "tests/values.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
