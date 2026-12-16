// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-correct/src/tests/values.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (values).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;
use crate::tables::load_embedded;

const ENTRY_FIELDS: [&str; 9] = [
    "path",
    "name",
    "stem",
    "extension",
    "parent",
    "type",
    "size",
    "modified",
    "created",
];
const MODES: [&str; 4] = ["overwrite", "append", "prepend", "create"];
const SIGNALS: [&str; 4] = ["hangup", "interrupt", "kill", "terminate"];

fn corrected(found: Match) -> (String, String, Class) {
    match found {
        Match::Corrected(correction) => {
            (correction.to, correction.rule.to_string(), correction.class)
        }
        other => panic!("expected a correction, found {other:?}"),
    }
}

#[test]
fn corrects_enumeration_values() {
    let tables = load_embedded().unwrap();
    let options = Options::default();
    let types = ["file", "directory", "link", "any"];
    assert_eq!(
        corrected(value("dir", &types, &tables, &options)),
        ("directory".into(), "V01".into(), Class::Certain)
    );
    assert_eq!(
        corrected(value("File", &types, &tables, &options)),
        ("file".into(), "L03".into(), Class::Certain)
    );
    assert_eq!(
        corrected(value("directry", &types, &tables, &options)),
        ("directory".into(), "V01".into(), Class::Fuzzy)
    );
    assert_eq!(
        corrected(value("direc", &types, &tables, &options)),
        ("directory".into(), "L05".into(), Class::Fuzzy)
    );
    assert_eq!(
        corrected(value("ascending", &["asc", "desc"], &tables, &options)),
        ("asc".into(), "V01".into(), Class::Certain)
    );
    assert_eq!(
        corrected(value("up", &["asc", "desc"], &tables, &options)),
        ("asc".into(), "V01".into(), Class::Certain)
    );
    assert_eq!(
        corrected(value("down", &["asc", "desc"], &tables, &options)),
        ("desc".into(), "V01".into(), Class::Certain)
    );
    assert_eq!(
        corrected(value("add", &MODES, &tables, &options)),
        ("append".into(), "T09".into(), Class::Certain)
    );
    assert_eq!(
        corrected(value("truncate", &MODES, &tables, &options)),
        ("overwrite".into(), "T09".into(), Class::Certain)
    );
    assert_eq!(
        corrected(value("term", &SIGNALS, &tables, &options)),
        ("terminate".into(), "V01".into(), Class::Certain)
    );
    assert_eq!(value("file", &types, &tables, &options), Match::Same);
    assert_eq!(value("socket", &types, &tables, &options), Match::Unknown);
}

#[test]
fn ignores_synonyms_whose_target_is_not_allowed() {
    let tables = load_embedded().unwrap();
    let options = Options::default();
    assert_eq!(
        value("add", &["merge", "rebase"], &tables, &options),
        Match::Unknown
    );
}

#[test]
fn mode_values_never_come_from_a_prefix() {
    let tables = load_embedded().unwrap();
    let options = Options::default();
    assert_eq!(mode_value("app", &MODES, &tables, &options), Match::Unknown);
    assert_eq!(mode_value("append", &MODES, &tables, &options), Match::Same);
    assert_eq!(
        corrected(mode_value("truncate", &MODES, &tables, &options)),
        ("overwrite".into(), "T09".into(), Class::Certain)
    );
}

#[test]
fn resolves_names_with_multibyte_characters() {
    let tables = load_embedded().unwrap();
    let options = Options::default();
    let names = ["żółw", "żółć"];
    assert_eq!(
        resolve_in("ŻÓŁW", NameKind::Field, &names, &tables, &options),
        Match::Corrected(NameCorrection {
            to: "żółw".to_owned(),
            rule: RuleId::L03,
            class: Class::Certain,
            kind: CorrectionKind::Field,
            distance: 0,
            effecting: false,
        })
    );
    assert_eq!(
        resolve_in("żółx", NameKind::Field, &names, &tables, &options),
        Match::Tie(vec!["żółw".to_owned(), "żółć".to_owned()])
    );
    assert_eq!(
        resolve_in("", NameKind::Field, &names, &tables, &options),
        Match::Unknown
    );
}

#[test]
fn corrects_record_fields() {
    let tables = load_embedded().unwrap();
    let options = Options::default();
    for (written, expected) in [
        ("mtime", "modified"),
        ("modtime", "modified"),
        ("LastWriteTime", "modified"),
        ("filename", "name"),
        ("bytes", "size"),
        ("length", "size"),
        ("ext", "extension"),
        ("kind", "type"),
    ] {
        let (to, rule, class) = corrected(field(written, &ENTRY_FIELDS, &tables, &options));
        assert_eq!(
            (to.as_str(), rule.as_str(), class),
            (expected, "V02", Class::Certain),
            "{written}"
        );
    }
    assert_eq!(
        corrected(field("modifed", &ENTRY_FIELDS, &tables, &options)),
        ("modified".into(), "V02".into(), Class::Fuzzy)
    );
    assert_eq!(
        corrected(field(
            "line_number",
            &["path", "no", "text"],
            &tables,
            &options
        ))
        .0,
        "no"
    );
}

#[test]
fn corrects_functions_by_the_kind_of_place() {
    let tables = load_embedded().unwrap();
    let options = Options::default();
    assert_eq!(
        corrected(function("lowercase", &FUNCTIONS, &tables, &options)),
        ("lower".into(), "V03".into(), Class::Certain)
    );
    assert_eq!(
        corrected(function("length", &FUNCTIONS, &tables, &options)).0,
        "len"
    );
    assert_eq!(
        corrected(function("startsWith", &FUNCTIONS, &tables, &options)),
        ("starts_with".into(), "L04".into(), Class::Certain)
    );
    assert_eq!(
        corrected(function("contans", &FUNCTIONS, &tables, &options)),
        ("contains".into(), "V03".into(), Class::Fuzzy)
    );
}

#[test]
fn corrects_let_names_at_distance_one() {
    let options = Options::default();
    let found = let_name("chnaged", &["changed", "files"], &options);
    let Match::Corrected(correction) = found else {
        panic!("expected a correction");
    };
    assert_eq!(
        (correction.to.as_str(), correction.kind),
        ("changed", CorrectionKind::Ref)
    );
    assert_eq!(
        correction.correction("@chnaged").to_string(),
        "V04  @chnaged → changed  ref"
    );
    assert_eq!(let_name("changed", &["changed"], &options), Match::Same);
    assert_eq!(let_name("chngd", &["changed"], &options), Match::Unknown);
    assert_eq!(
        let_name(
            "ab",
            &["aa", "bb"],
            &Options {
                require_first_char: false
            }
        ),
        Match::Tie(vec!["aa".into(), "bb".into()])
    );
    assert!(matches!(
        let_name("Changed", &["changed"], &options),
        Match::Corrected(_)
    ));
}

#[test]
fn resolves_commands_with_synonyms_and_habits() {
    let tables = load_embedded().unwrap();
    let options = Options::default();
    let names = [
        "remove", "list", "last", "read", "first", "jobs", "set", "find",
    ];
    let index = index(
        NameKind::Command,
        names.map(|name| NameEntry::command(name, name == "remove" || name == "set")),
        &tables,
    );
    let resolve_command =
        |written: &str| resolve(written, NameKind::Command, &index, &tables, &options);
    assert_eq!(
        corrected(resolve_command("work")),
        ("jobs".into(), "L06".into(), Class::Certain)
    );
    let Match::Corrected(remove) = resolve_command("remvoe") else {
        panic!("expected a correction");
    };
    assert_eq!(
        (remove.rule, remove.class, remove.effecting),
        (RuleId::L01, Class::Fuzzy, true)
    );
    assert_eq!(
        resolve_command("lest"),
        Match::Tie(vec!["last".into(), "list".into(), "test".into()])
    );
    assert_eq!(resolve_command("find"), Match::Same);
    assert_eq!(
        corrected(resolve_command("Read")),
        ("read".into(), "L03".into(), Class::Certain)
    );
    assert_eq!(resolve_command("rnu"), Match::Unknown);
}

/// `name` becomes `symbol` and `type` becomes `cell_type` where the command
/// takes these parameters (items 1.3 and 1.9).
#[test]
fn corrects_parameter_synonyms_to_the_names_of_the_command() {
    let tables = load_embedded().unwrap();
    let options = Options::default();
    let params = ["path", "symbol", "cell_type"];
    assert_eq!(
        corrected(resolve_in(
            "name",
            NameKind::Param,
            &params,
            &tables,
            &options
        )),
        ("symbol".into(), "L06".into(), Class::Certain)
    );
    assert_eq!(
        corrected(resolve_in(
            "type",
            NameKind::Param,
            &params,
            &tables,
            &options
        )),
        ("cell_type".into(), "L06".into(), Class::Certain)
    );
}

#[test]
fn corrects_parameter_names() {
    let tables = load_embedded().unwrap();
    let options = Options::default();
    let params = [
        "path",
        "glob",
        "type",
        "depth",
        "case_sensitive",
        "on_conflict",
    ];
    assert_eq!(
        corrected(resolve_in(
            "case-sensitive",
            NameKind::Param,
            &params,
            &tables,
            &options
        )),
        ("case_sensitive".into(), "L04".into(), Class::Certain)
    );
    assert_eq!(
        corrected(resolve_in(
            "depht",
            NameKind::Param,
            &params,
            &tables,
            &options
        )),
        ("depth".into(), "L02".into(), Class::Fuzzy)
    );
    assert_eq!(
        corrected(resolve_in(
            "on_conf",
            NameKind::Param,
            &params,
            &tables,
            &options
        )),
        ("on_conflict".into(), "L05".into(), Class::Fuzzy)
    );
    assert_eq!(
        corrected(resolve_in(
            "max_depth",
            NameKind::Param,
            &params,
            &tables,
            &options
        )),
        ("depth".into(), "L06".into(), Class::Certain)
    );
    assert_eq!(
        corrected(resolve_in(
            "Glob",
            NameKind::Param,
            &params,
            &tables,
            &options
        )),
        ("glob".into(), "L03".into(), Class::Certain)
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
