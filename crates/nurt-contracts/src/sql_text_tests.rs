// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-contracts/src/sql_text_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (sql_text_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

#[test]
fn counts_statements_with_trigger_bodies() {
    assert_eq!(statement_count("select 1"), 1);
    assert_eq!(statement_count("select 1; select 2;"), 2);
    assert_eq!(statement_count(" ; -- nothing\n ;"), 0);
    assert_eq!(statement_count("select ';'; select \"a;b\""), 2);
    let trigger = "create trigger t after insert on a begin \
                       update a set x = case when 1 then 2 end; delete from b; end; select 1";
    assert_eq!(statement_count(trigger), 2);
}

#[test]
fn begin_opens_a_block_only_in_a_trigger() {
    assert_eq!(statement_count("select begin from t; select 2"), 2);
    assert_eq!(statement_count("create table begin (x); select 1"), 2);
    assert_eq!(statement_count("begin; select 1; commit"), 3);
    let temporary = "create temp trigger t after insert on a begin select 1; end; select 2";
    assert_eq!(statement_count(temporary), 2);
    let guarded = "CREATE TRIGGER IF NOT EXISTS t BEGIN SELECT 1; END; SELECT 2";
    assert_eq!(statement_count(guarded), 2);
}

#[test]
fn nested_case_expressions_do_not_end_the_statement_early() {
    assert_eq!(
        statement_count("select case when 1 then case when 2 then 3 end end; select 2"),
        2
    );
}

#[test]
fn counts_multibyte_identifiers_as_words() {
    assert_eq!(
        statement_count("select za\u{17c}\u{f3}\u{142}\u{107} from tabela; select 2"),
        2
    );
}

#[test]
fn ignores_semicolons_in_quotes_and_comments() {
    assert_eq!(statement_count("select [a;b], `c;d`, 'it''s;'"), 1);
    assert_eq!(statement_count("select 1 /* ; */ -- ;\n; select 2"), 2);
    assert_eq!(statement_count("/* unterminated ;"), 0);
    assert_eq!(statement_count("select 'unterminated ;"), 1);
    assert_eq!(statement_count(""), 0);
}

#[test]
fn returns_the_text_of_each_statement() {
    assert_eq!(
        statement_texts(
            " -- c\n select ';' , 1 ; /* x */ create trigger t after insert on a begin select 1; end; select 2"
        ),
        [
            "select ';' , 1",
            "create trigger t after insert on a begin select 1; end",
            "select 2"
        ]
    );
    assert!(statement_texts(" ; ").is_empty());
}

#[test]
fn classifies_reading_statements() {
    for query in [
        "select 1",
        "values (1)",
        "explain delete from t",
        "with a as (select 1) select * from a",
        "pragma user_version",
        "pragma main.table_info(t)",
        "select replace(a, 'x', 'y') from t",
    ] {
        assert!(!changes_database(query), "{query}");
    }
}

#[test]
fn classifies_changing_statements() {
    for query in [
        "insert into t values (1)",
        "with a as (select 1) insert into t select * from a",
        "with a as (select 1) replace into t select * from a",
        "pragma user_version = 3",
        "pragma journal_mode(wal)",
        "pragma optimize",
        "pragma temp_store_directory = '/tmp'",
        "select load_extension('x')",
        "create trigger t after insert on a begin select 1; end",
        "savepoint s",
        "rollback to s",
        "(select 1)",
    ] {
        assert!(changes_database(query), "{query}");
    }
}

#[test]
fn names_the_kind_of_each_statement() {
    assert_eq!(
        statement_kinds(
            "begin immediate; attach 'a' as b; detach b; commit; end; rollback; vacuum into 'x'; vacuum"
        ),
        [
            StatementKind::Begin,
            StatementKind::Attach,
            StatementKind::Detach,
            StatementKind::Commit,
            StatementKind::Commit,
            StatementKind::Rollback,
            StatementKind::VacuumInto,
            StatementKind::Vacuum,
        ]
    );
    assert_eq!(
        statement_kinds("select load_extension('x')"),
        [StatementKind::Extension]
    );
    assert!(statement_kinds(" ; -- nothing\n ;").is_empty());
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
