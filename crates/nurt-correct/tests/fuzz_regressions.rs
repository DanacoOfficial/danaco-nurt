// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-correct/tests/fuzz_regressions.rs
// Responsibility:   Inputs that the fuzz target `correct` once saved as failing, read in every variant of the syntax.
// Dependencies:     lexical_support, nurt_contracts, nurt_correct, nurt_syntax
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-14
// License:          see the LICENSE file or https://www.danaco-group.pl

// A failed unwrap, expectation or panic is how a test reports a failure.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Inputs that the fuzz target `correct` once saved as failing.
//!
//! The target reads every input in the three variants of the syntax and
//! requires that the corrected tree, printed and read again, needs no further
//! correction. The artifacts are kept out of the repository (`fuzz/artifacts`
//! is ignored), so this file keeps the inputs and the checks of the target as
//! tests that run with the other tests of the crate. The same inputs are the
//! seeds of the corpus in `fuzz/seeds/correct`.

mod lexical_support;

use lexical_support::{Catalog, correction, syntax};
use nurt_contracts::error::ErrorCode;
use nurt_contracts::kinds::SyntaxVariant;
use nurt_correct::lexical::front;
use nurt_correct::lexical::front::MAX_ALTERNATIVES;
use nurt_correct::tables::load_embedded;
use nurt_syntax::print::try_print;

/// The variants of the syntax that the fuzz target reads.
const VARIANTS: [SyntaxVariant; 3] = [SyntaxVariant::A, SyntaxVariant::B, SyntaxVariant::C];

/// The saved input `if]` and inputs of the same kind: a stray bracket that
/// hides a keyword of a shell.
const SAVED: [&str; 7] = ["if]", "if ]", "if]]", "[if]", "fi]", "while]", "case]"];

/// For every saved input and variant, the reading is an error, or the printed
/// result is read again without an error and without a correction.
#[test]
fn a_saved_input_is_an_error_or_its_printed_correction_needs_none() {
    let tables = load_embedded().expect("embedded tables");
    let catalog = Catalog::load();
    for text in SAVED {
        for variant in VARIANTS {
            let Ok(result) = front(text, &syntax(variant), &correction(), &tables, &catalog) else {
                continue;
            };
            assert!(
                result.alternatives.len() <= MAX_ALTERNATIVES,
                "{text:?} in {variant:?}: {} alternatives",
                result.alternatives.len()
            );
            let Ok(printed) = try_print(&result.document, variant) else {
                continue;
            };
            let again = front(&printed, &syntax(variant), &correction(), &tables, &catalog)
                .unwrap_or_else(|error| {
                    panic!("{text:?} in {variant:?}: {printed:?} is not read again: {error:?}")
                });
            assert!(
                again.corrections.is_empty(),
                "{text:?} in {variant:?}: {printed:?} is corrected again: {:?}",
                again.corrections
            );
        }
    }
}

/// The input `if]` is refused in every variant, with the error of the variant:
/// `E_UNCORRECTABLE` in the variants A and C and `E_SYNTAX` in the variant B.
#[test]
fn the_input_if_bracket_is_refused_with_the_error_of_the_variant() {
    let tables = load_embedded().expect("embedded tables");
    let catalog = Catalog::load();
    for (variant, code) in [
        (SyntaxVariant::A, ErrorCode::Uncorrectable),
        (SyntaxVariant::B, ErrorCode::Syntax),
        (SyntaxVariant::C, ErrorCode::Uncorrectable),
    ] {
        let error = front("if]", &syntax(variant), &correction(), &tables, &catalog)
            .expect_err("`if]` has no reading");
        assert_eq!(error.code(), code, "{variant:?}: {error:?}");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
