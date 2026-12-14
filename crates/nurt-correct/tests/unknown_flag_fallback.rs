// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-correct/tests/unknown_flag_fallback.rs
// Responsibility:   Tests of a command of the bash table whose flag has no equivalent: it runs as the program, without a shell, when the program exists.
// Dependencies:     nurt_contracts, nurt_correct
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

// A failed unwrap, expectation or panic is how a test reports a failure.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Tests of a command of the bash table whose flag has no equivalent: it runs
//! as the program, without a shell, when the program exists, and fails with
//! the error of the translation when it does not.

use nurt_contracts::config::{CorrectionConfig, SyntaxConfig};
use nurt_contracts::error::ErrorCode;
use nurt_correct::bash::{NamedPrograms, TranslateContext, translate_with_programs};
use nurt_correct::lexical::{ArgumentShape, CatalogView, front};
use nurt_correct::tables::load_embedded;

/// Programs that the tests assume the system has.
fn system() -> NamedPrograms {
    NamedPrograms(
        ["grep", "rm", "find", "du", "date"]
            .iter()
            .map(|name| (*name).to_owned())
            .collect(),
    )
}

fn translated(
    input: &str,
    programs: &NamedPrograms,
) -> Result<(String, Vec<String>, Vec<String>), ErrorCode> {
    match translate_with_programs(input, &TranslateContext::default(), programs) {
        Some(Ok(translation)) => Ok((
            translation.text(),
            translation
                .rules
                .iter()
                .map(|rule| rule.rule.to_string())
                .collect(),
            translation
                .assumptions
                .iter()
                .map(|assumption| assumption.text.clone())
                .collect(),
        )),
        Some(Err(error)) => Err(error.code()),
        None => panic!("`{input}` is not a bash habit"),
    }
}

#[test]
fn a_flag_without_equivalent_runs_the_program_as_written() {
    let (text, rules, _) = translated("grep --null-data a /srv/app/a.txt", &system()).unwrap();
    assert_eq!(
        text,
        "run [\"grep\", \"--null-data\", \"a\", \"/srv/app/a.txt\"]"
    );
    assert_eq!(rules, ["B61"]);
}

#[test]
fn a_missing_operand_runs_the_program_as_written() {
    let (text, rules, _) = translated("du -h", &system()).unwrap();
    assert_eq!(text, "run [\"du\", \"-h\"]");
    assert_eq!(rules, ["B61"]);
}

#[test]
fn too_many_operands_run_the_program_as_written() {
    let (text, rules, _) = translated("date '+%Y-%m-%d'", &system()).unwrap();
    assert_eq!(text, "run [\"date\", \"+%Y-%m-%d\"]");
    assert_eq!(rules, ["B61"]);
}

#[test]
fn an_unknown_find_predicate_runs_find_as_written() {
    let (text, rules, _) = translated("find /srv/app -type f -perm 600", &system()).unwrap();
    assert_eq!(
        text,
        "run [\"find\", \"/srv/app\", \"-type\", \"f\", \"-perm\", \"600\"]"
    );
    assert_eq!(rules, ["B61"]);
}

#[test]
fn the_forms_of_df_and_du_have_a_nurt_form() {
    let programs = NamedPrograms(vec!["df".to_owned(), "du".to_owned()]);
    // Both forms have a Nurt form in 0.1.7; the program is not run.
    for (input, expected) in [
        ("df -h /srv", "disks \"/srv\""),
        (
            "du -h /srv",
            "list \"/srv\" depth: 1 type: directory view: sizes",
        ),
    ] {
        let (text, _, _) = translated(input, &programs).unwrap();
        assert_eq!(text, expected, "{input}");
    }
}

#[test]
fn a_missing_operand_without_the_program_keeps_the_error() {
    assert_eq!(
        translated("du -h", &NamedPrograms::default()).unwrap_err(),
        ErrorCode::Uncorrectable
    );
}

#[test]
fn the_report_names_the_fallback() {
    let (_, _, assumptions) = translated("rm -z /srv/app/a.txt", &system()).unwrap();
    assert_eq!(assumptions.len(), 1);
    assert!(assumptions[0].starts_with("fallback: run: external program, not translated"));
}

#[test]
fn a_program_that_does_not_exist_keeps_the_error() {
    let none = NamedPrograms::default();
    assert_eq!(
        translated("grep --null-data a /srv/app/a.txt", &none).unwrap_err(),
        ErrorCode::Uncorrectable
    );
}

#[test]
fn a_flag_with_an_equivalent_is_still_translated() {
    let (text, rules, assumptions) = translated("rm -rf /srv/app/build", &system()).unwrap();
    assert_eq!(text, "remove \"/srv/app/build\"");
    assert_eq!(rules[0], "B01");
    assert!(assumptions.is_empty());
}

#[test]
fn a_stage_after_a_pipe_does_not_run_as_a_program() {
    assert_eq!(
        translated("cat /srv/app/a.txt | grep --null-data a", &system()).unwrap_err(),
        ErrorCode::Uncorrectable
    );
}

#[test]
fn an_unquoted_pattern_is_not_expanded_by_the_fallback() {
    assert_eq!(
        translated("rm -z /srv/app/*.tmp", &system()).unwrap_err(),
        ErrorCode::Uncorrectable
    );
}

/// A catalog view that has the programs of `system`.
struct World;

impl CatalogView for World {
    fn is_command(&self, name: &str) -> bool {
        ["find", "search"].contains(&name)
    }

    fn command_names(&self) -> &[&str] {
        &["find", "search"]
    }

    fn is_mutating(&self, _: &str) -> bool {
        false
    }

    fn can_take_argument(&self, _: &str, _: usize, _: ArgumentShape) -> bool {
        false
    }

    fn is_program(&self, name: &str) -> bool {
        system().0.iter().any(|known| known == name)
    }
}

#[test]
fn the_front_part_of_correction_runs_the_program() {
    let tables = load_embedded().expect("embedded tables");
    let result = front(
        "grep --null-data a /srv/app/a.txt",
        &SyntaxConfig::default(),
        &CorrectionConfig::default(),
        &tables,
        &World,
    )
    .expect("a program");
    assert_eq!(
        result.source,
        "run [\"grep\", \"--null-data\", \"a\", \"/srv/app/a.txt\"]"
    );
    let rules: Vec<String> = result
        .corrections
        .iter()
        .map(|correction| correction.rule.to_string())
        .collect();
    assert_eq!(rules, ["B61"]);
    assert_eq!(result.assumptions.len(), 1);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
