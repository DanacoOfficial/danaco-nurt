// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-verify::stage::test::details
// Responsibility:   Fields of the header of a test run that depend on the comparison with earlier runs and on the output limits.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.9, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Fields of the header of a test run that are set when they have a value:
//! the comparison with an earlier run and the slowest tests.

use nurt_contracts::record::TestResult;
use nurt_contracts::value::{Record, Value};

use super::launch::Shape;

/// Comparison of a run with an earlier run of the same project.
#[derive(Debug, Default)]
pub(super) struct Comparison {
    /// Earlier run that shared the largest number of tests.
    pub(super) baseline: Option<String>,
    /// Tests that passed in the baseline and fail now.
    pub(super) regressions: Vec<String>,
    /// Tests that failed in the baseline and pass now.
    pub(super) fixed: Vec<String>,
}

/// Sets `baseline`, `regressions`, `fixed` and `slowest` of the header of a
/// run; a field without a value is not set.
pub(super) fn add_details(
    record: &mut Record,
    comparison: &Comparison,
    results: &[TestResult],
    shape: Shape,
) {
    if let Some(baseline) = &comparison.baseline {
        record.set("baseline", Value::Text(baseline.clone()));
    }
    if !comparison.regressions.is_empty() {
        record.set("regressions", text_list(&comparison.regressions));
    }
    if !comparison.fixed.is_empty() {
        record.set("fixed", text_list(&comparison.fixed));
    }
    if shape.slowest > 0 {
        let slowest = super::output::slowest(results, shape.slowest);
        if !slowest.is_empty() {
            record.set("slowest", text_list(&slowest));
        }
    }
}

/// List of texts as a value.
fn text_list(items: &[String]) -> Value {
    Value::List(items.iter().cloned().map(Value::Text).collect())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
