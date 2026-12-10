// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-bind/tests/filter_regex.rs
// Responsibility:   Regular expression literals of `filter` bind without correction and without an ambiguity.
// Dependencies:     bind_support, nurt_bind, nurt_contracts, nurt_correct, nurt_syntax
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

// A failed unwrap, expectation or panic is how a test reports a failure.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! A valid regular expression literal in a condition of `filter`, and in the
//! parameter `filter` of `run` and `jobs`, binds as written in every syntax
//! variant: it is not corrected and it does not make the program ambiguous.

mod bind_support;

use bind_support::{catalog, linux};
use nurt_bind::bind_with_correction;
use nurt_contracts::config::Config;
use nurt_contracts::kinds::SyntaxVariant;
use nurt_correct::tables::load_embedded;
use nurt_syntax::parse::{ParseOptions, parse};
use nurt_syntax::print::try_print;

const PROGRAMS: &[&str] = &[
    r#"find "/srv/app" |> filter name ~ /^(main|lib)\.rs$/"#,
    r#"find "/srv/app" |> filter name ~ /[a-z]+\d*\.rs/"#,
    r#"find "/srv/app" |> filter name ~ /a.*b?/"#,
    r#"find "/srv/app" |> filter path ~ /\.(rs|toml)$/"#,
    r#"find "/srv/app" |> filter name ~ /^[^.]+$/"#,
    r#"find "/srv/app" |> filter name ~ /x|y|z/"#,
    r#"find "/srv/app" |> filter name !~ /(test|spec)\d+/"#,
    r#"find "/srv/app" |> filter name ~ /^a/i"#,
    r#"find "/srv/app" |> filter name ~ /\d{2,4}$/"#,
    r#"find "/srv/app" |> filter name ~ /(a|b)+?c*/"#,
    r#"find "/srv/app" |> filter name ~ /[[:alpha:]]+/"#,
    r#"find "/srv/app" |> filter name ~ /x/ims"#,
    r#"find "/srv/app" |> filter name ~ /\.(log|tmp)$/ |> remove"#,
    r#"find "/srv/app" |> filter name ~ /#\d+/"#,
    r#"find "/srv/app" |> filter name ~ /a\/b/"#,
    r#"find "/srv/app" |> filter name ~ /->|=>/"#,
    r#"find "/srv/app" |> filter name ~ /^find-|^list-/"#,
    r#"find "/srv/app" |> filter name ~ /\bfind\b/"#,
    r#"find "/srv/app" |> filter name ~ /(?i)readme/"#,
    r#"find "/srv/app" |> filter name ~ /\$HOME|\{.*\}/"#,
    r#"find "/srv/app" |> filter name ~ /"x"|'y'/"#,
    r#"find "/srv/app" |> filter name ~ /;|&&|\|\|/"#,
    r#"find "/srv/app" |> filter name ~ /a|>b/"#,
    r#"find "/srv/app" |> filter name ~ /^(a|b|c)$/ and size > 1kb"#,
    r#"find "/srv/app" |> filter not (name ~ /^\./)"#,
    r#"find "/srv/app" |> filter name ~ /x/ or name ~ /y|z/"#,
    r#"find "/srv/app" |> filter name ~ /a/ |> filter name ~ /b|c/ |> count"#,
    r#"find "/srv/app" |> filter name ~ /(\d+)-(\w+)\.(rs|toml)/ |> select name"#,
    r#"find "/srv/app" |> filter path ~ /^\/srv\/app\/(src|tests)\//"#,
    r#"processes |> filter name ~ /(nginx|httpd)/"#,
    r#"lines "/srv/app/config.ini" |> filter text ~ /^\s*debug\s*=/"#,
    r#"lines "/srv/a.log" |> filter text ~ /(ERROR|FATAL) \d+/ |> remove"#,
    r#"lines "/srv/a.log" |> filter text !~ /^\s*(#|$)/"#,
    r#"run ["make"] cwd: "/srv/app" filter: /error|warning/"#,
    r#"run ["make", "test"] cwd: "/srv/app" filter: /^(ERROR|WARN)\b.*\d+$/"#,
    r#"run ["make"] cwd: "/srv/app" filter: /[a-z]+\.rs:\d+/ tail: 20"#,
    r#"run ["make"] cwd: "/srv/app" filter: /a|b/i"#,
    r#"jobs "j7" view: output filter: /error|fatal/"#,
];

fn bound_clean(text: &str, variant: SyntaxVariant) -> Result<(), String> {
    let tables = load_embedded().unwrap();
    match bind_with_correction(
        text,
        variant,
        catalog(),
        &tables,
        &Config::default(),
        &linux(),
    ) {
        Err(error) => Err(format!("{text}: {error}")),
        Ok(outcome) if !outcome.corrections.is_empty() => {
            Err(format!("{text}: corrected {:?}", outcome.corrections))
        }
        Ok(_) => Ok(()),
    }
}

#[test]
fn a_valid_regular_expression_literal_binds_as_written() {
    let failures: Vec<String> = PROGRAMS
        .iter()
        .filter_map(|program| bound_clean(program, SyntaxVariant::A).err())
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn the_other_variants_bind_as_written() {
    let mut failures = Vec::new();
    for program in PROGRAMS {
        let document = parse(program, SyntaxVariant::A, &ParseOptions::default()).unwrap();
        for variant in [SyntaxVariant::B, SyntaxVariant::C] {
            let Ok(text) = try_print(&document, variant) else {
                continue;
            };
            if let Err(failure) = bound_clean(&text, variant) {
                failures.push(format!("{variant:?} {failure}"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
