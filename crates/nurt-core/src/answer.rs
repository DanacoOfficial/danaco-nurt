// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-core::answer
// Responsibility:   The answer in sentences that opens the text of the result of a command written in natural language, in the language of the command.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The answer in sentences.
//!
//! The result of a command written as a sentence starts with a short answer
//! in the language of the sentence (Polish or English); the details of the
//! result follow below it. The answer is built from the records of the report
//! alone, with fixed forms and no model of a language, and it never exceeds
//! [`MAX_ANSWER_CHARS`] characters.

use nurt_contracts::envelope::{Language, Response};
use nurt_contracts::report::Report;
use nurt_contracts::value::{Record, Value};

use crate::engine::{Engine, Prepared};
use crate::intent::{Tongue, interpret, tongue_of};

/// Largest number of characters of the answer.
pub const MAX_ANSWER_CHARS: usize = 300;

/// The answer to a result in the language `tongue`; `None` for a report that
/// holds nothing to answer with.
#[must_use]
pub fn answer_of(report: &Report, tongue: Tongue) -> Option<String> {
    let polish = tongue == Tongue::Polish;
    let text = if let Some(error) = &report.error {
        if error.candidates.len() > 1 {
            say(
                polish,
                "Zdanie ma kilka znaczeń; wybierz jeden z programów.",
                "The sentence has several meanings; choose one of the programs.",
            )
        } else {
            let found = format!("{}: {}", error.code().as_str(), error.message);
            if polish {
                format!("Polecenie nie powiodło się ({found}).")
            } else {
                format!("The command failed ({found}).")
            }
        }
    } else {
        about_records(report, polish)?
    };
    Some(text.chars().take(MAX_ANSWER_CHARS).collect())
}

/// The fixed form for the language.
fn say(polish: bool, pl: &str, en: &str) -> String {
    (if polish { pl } else { en }).to_owned()
}

/// The answer about the records of a report.
fn about_records(report: &Report, polish: bool) -> Option<String> {
    let page = report.records.as_ref()?;
    let count = page
        .matched
        .unwrap_or_else(|| u64::try_from(page.rows.len()).unwrap_or(u64::MAX));
    let Some(first) = page.rows.first() else {
        return Some(say(polish, "Nic nie znaleziono.", "Nothing was found."));
    };
    if let (1, Some(value)) = (page.rows.len(), first.get("value")) {
        return Some(if polish {
            format!("Wynik: {}.", shown(value))
        } else {
            format!("The result is {}.", shown(value))
        });
    }
    if let Some(groups) = about_groups(&page.rows, polish) {
        return Some(groups);
    }
    let path = first.get("path").map(shown);
    Some(match (polish, path) {
        (true, Some(path)) => format!(
            "Liczba wyników: {count}; pierwszy: {path}{}.",
            size_of(first)
        ),
        (false, Some(path)) => format!("Results: {count}; the first is {path}{}.", size_of(first)),
        (true, None) => format!("Liczba rekordów: {count}."),
        (false, None) => format!("Records: {count}."),
    })
}

/// The answer about groups: their number, the total and the largest.
fn about_groups(rows: &[Record], polish: bool) -> Option<String> {
    let mut total = 0_i64;
    let mut largest: Option<(i64, String)> = None;
    for row in rows {
        let Some(Value::Int(count)) = row.get("count") else {
            return None;
        };
        let key = row
            .fields
            .iter()
            .find(|(name, _)| name.as_str() != "count")
            .map(|(_, value)| shown(value))?;
        total += count;
        if largest.as_ref().is_none_or(|(best, _)| count > best) {
            largest = Some((*count, key));
        }
    }
    let (count, key) = largest?;
    let groups = rows.len();
    Some(if polish {
        format!("Liczba grup: {groups}; razem {total}; największa: {key} ({count}).")
    } else {
        format!("Groups: {groups}; {total} in total; the largest is {key} ({count}).")
    })
}

/// The size of a record as ` (1.2 MiB)`, or nothing when it has none.
fn size_of(record: &Record) -> String {
    match record.get("size") {
        Some(Value::Size(size)) => format!(" ({})", human(size.bytes())),
        _ => String::new(),
    }
}

/// A number of bytes with a binary unit.
fn human(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KiB", "MiB", "GiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS.get(unit).copied().unwrap_or("B"))
    }
}

/// A value as a word of a sentence.
fn shown(value: &Value) -> String {
    match value {
        Value::Text(text) | Value::Path(text) | Value::Enum(text) => text.clone(),
        Value::Int(number) => number.to_string(),
        Value::Number(number) => format!("{number}"),
        Value::Size(size) => human(size.bytes()),
        other => serde_json::to_string(other).unwrap_or_default(),
    }
}

impl Engine {
    /// Opens the text of the response of a command written as a sentence with
    /// the answer in the language of the sentence, and names the program that
    /// ran in a line `ran:` when the report cannot (a program that a sentence
    /// or the facts of the session gave without a correction). A command that
    /// is not a sentence of the rules of intents, and a response without text,
    /// are left as they are.
    pub(crate) fn add_answer(&self, response: &mut Response, prepared: &Prepared) {
        let ran = response
            .report
            .ran
            .clone()
            .or_else(|| prepared.shown_program.clone());
        let mut lines: Vec<String> = Vec::new();
        let sentence = prepared.asked_program.as_deref();
        let is_sentence =
            sentence.is_some_and(|text| is_sentence_run(response, text, ran.as_deref()));
        // The call decides; without the option a sentence is answered and any
        // other program is not.
        if prepared.options.answer().unwrap_or(is_sentence) {
            let tongue = match (sentence, prepared.options.language) {
                (Some(text), _) if is_sentence => tongue_of(text),
                (_, Some(Language::Pl)) => Tongue::Polish,
                _ => Tongue::English,
            };
            let mut answer = answer_of(&response.report, tongue);
            // A sentence about the files of a directory searches its whole
            // tree; the answer says so, since `in the directory` may mean its
            // first level only.
            if let Some(text) = answer.as_mut()
                && response.report.error.is_none()
                && ran.as_deref().is_some_and(searches_the_whole_tree)
            {
                text.push_str(if tongue == Tongue::Polish {
                    " Wynik obejmuje podkatalogi; tylko pierwszy poziom daje depth: 1."
                } else {
                    " The result includes subdirectories; depth: 1 gives the first level only."
                });
            }
            lines.extend(answer);
        }
        if let (None, Some(program)) = (&response.report.ran, &prepared.shown_program) {
            lines.push(format!("ran: {program}"));
        }
        if lines.is_empty() {
            return;
        }
        if let Some(rendered) = response.rendered.as_mut() {
            rendered.text = format!("{}\n{}", lines.join("\n"), rendered.text);
        }
    }
}

/// Whether the program finds files in the whole tree of a directory: a
/// `find` with a glob of every depth and no `depth`.
fn searches_the_whole_tree(program: &str) -> bool {
    program.starts_with("find ") && program.contains("glob: \"**/") && !program.contains("depth:")
}

/// Whether the response is the result of a sentence: the program that ran, or
/// the programs offered as choices, are readings of the rules of intents.
fn is_sentence_run(response: &Response, sentence: &str, ran: Option<&str>) -> bool {
    let readings = interpret(sentence);
    let report = &response.report;
    match (ran, &report.error) {
        (Some(ran), _) => readings.iter().any(|reading| reading.program == ran),
        (None, Some(error)) => {
            error.candidates.len() > 1
                && error
                    .candidates
                    .iter()
                    .all(|candidate| readings.iter().any(|r| r.program == candidate.program))
        }
        (None, None) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nurt_contracts::report::{RecordsPage, ReportStatus};
    use nurt_contracts::value::RecordKind;

    /// A report with the rows.
    fn report(rows: Vec<Record>, matched: Option<u64>) -> Report {
        let mut report = Report::new(ReportStatus::Ok, "find");
        report.records = Some(RecordsPage {
            record_type: RecordKind::Entry,
            matched,
            header: None,
            rows,
        });
        report
    }

    /// The first row of a list names the path and the size, in both languages.
    #[test]
    fn a_list_answers_with_its_number_and_its_first_row() {
        let row = Record::new(RecordKind::Entry)
            .with("path", Value::Path("/a/big.bin".to_owned()))
            .with(
                "size",
                Value::Size(nurt_contracts::value::Size::from_bytes(2048)),
            );
        let report = report(vec![row], Some(7));
        assert_eq!(
            answer_of(&report, Tongue::Polish).as_deref(),
            Some("Liczba wyników: 7; pierwszy: /a/big.bin (2.0 KiB).")
        );
        assert_eq!(
            answer_of(&report, Tongue::English).as_deref(),
            Some("Results: 7; the first is /a/big.bin (2.0 KiB).")
        );
    }

    /// A count and an empty result have their own sentences.
    #[test]
    fn a_count_and_an_empty_result_have_sentences() {
        let value = Record::new(RecordKind::Map).with("value", Value::Int(818));
        assert_eq!(
            answer_of(&report(vec![value], None), Tongue::English).as_deref(),
            Some("The result is 818.")
        );
        assert_eq!(
            answer_of(&report(Vec::new(), None), Tongue::Polish).as_deref(),
            Some("Nic nie znaleziono.")
        );
    }

    /// Groups give their number, the total and the largest.
    #[test]
    fn groups_name_the_largest() {
        let group = |key: &str, count: i64| {
            Record::new(RecordKind::Group)
                .with("key", Value::from(key))
                .with("count", Value::Int(count))
        };
        let report = report(vec![group("src", 7), group("docs", 2)], None);
        assert_eq!(
            answer_of(&report, Tongue::English).as_deref(),
            Some("Groups: 2; 9 in total; the largest is src (7).")
        );
    }

    /// The answer is never longer than the limit.
    #[test]
    fn the_answer_is_limited() {
        let row = Record::new(RecordKind::Entry).with("path", Value::Path("x".repeat(1000)));
        let answer = answer_of(&report(vec![row], None), Tongue::English).unwrap();
        assert_eq!(answer.chars().count(), MAX_ANSWER_CHARS);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
