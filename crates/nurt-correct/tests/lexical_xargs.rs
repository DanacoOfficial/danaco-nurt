// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-correct/tests/lexical_xargs.rs
// Responsibility:   The translation of xargs and the refusals that name the Nurt form.
// Dependencies:     lexical_support, nurt_contracts, nurt_syntax
// Author:           Danaco Official
// Version:          0.1.6, 2026-12-03
// License:          see the LICENSE file or https://www.danaco-group.pl

// A failed unwrap, expectation or panic is how a test reports a failure.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! `find … | xargs CMD` becomes a named result and a `run` that receives its
//! paths. The language has no `cd`, so a refusal never advises one; it names
//! `let` with `...@name.path` and the call parameter `base` or `cwd`.

mod lexical_support;

use lexical_support::{Catalog, correction, syntax};
use nurt_contracts::error::{Error, ErrorCode};
use nurt_contracts::kinds::SyntaxVariant;
use nurt_correct::lexical::front;
use nurt_correct::tables::load_embedded;
use nurt_syntax::print::print;

/// The canonical text of the corrected program, or the refusal.
fn corrected(text: &str) -> Result<String, Error> {
    let tables = load_embedded().expect("embedded tables");
    let catalog = Catalog::load();
    front(
        text,
        &syntax(SyntaxVariant::A),
        &correction(),
        &tables,
        &catalog,
    )
    .map(|result| {
        print(&result.document, SyntaxVariant::A)
            .trim_end()
            .to_owned()
    })
}

#[test]
fn xargs_with_every_path_in_one_run_needs_no_directory() {
    assert_eq!(
        corrected("find /srv -name '*.go' | xargs -0 gofmt -l").unwrap(),
        "let x = find \"/srv\" glob: \"**/*.go\" type: any\nrun [\"gofmt\", \"-l\", ...@x.path]"
    );
}

#[test]
fn xargs_form_without_translation_names_the_nurt_form() {
    let error = corrected("find /srv -name '*.go' | xargs -n 1 wc -l").unwrap_err();
    assert_eq!(error.code(), ErrorCode::Uncorrectable);
    assert!(
        error.message.contains("...@files.path"),
        "{}",
        error.message
    );
    assert!(!error.message.contains("cd "), "{}", error.message);
}

#[test]
fn missing_directory_names_cwd_and_not_cd() {
    let error = corrected("CI=1 npm test").unwrap_err();
    assert!(!error.message.contains("cd "), "{}", error.message);
    assert!(error.message.contains("cwd"), "{}", error.message);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
