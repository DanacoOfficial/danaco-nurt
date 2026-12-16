// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-verify::stage::test::causes
// Responsibility:   Causes of the failed tests of a run, with their counts.
// Dependencies:     nurt_contracts, nurt_proc
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Causes of the failed tests of a run.
//!
//! A run that failed many tests shows the detail of the first of them only;
//! the header would not tell what the other tests failed with. The causes
//! group the failed tests and the tests with an error by the first line of
//! their message, with numbers, paths and addresses ignored, and give each
//! cause with its count and the first test that has it.

use std::collections::HashMap;

use nurt_contracts::record::{TestCause, TestResult, TestStatus};
use nurt_proc::cause_key;

/// Most causes listed in the header of a run.
pub(super) const MAX_CAUSES: usize = 20;

/// Most characters of the text of a cause.
const MAX_CAUSE_CHARS: usize = 200;

/// Text of the cause of a test without a message.
const NO_MESSAGE: &str = "(no message)";

/// Causes listed in the header and the number of causes left out.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Causes {
    pub(super) listed: Vec<TestCause>,
    pub(super) more: u64,
}

/// Groups the failed tests and the tests with an error by cause, the most
/// frequent cause first and equal counts in the order of appearance; at most
/// [`MAX_CAUSES`] are listed. Returns nothing when the tests that did not
/// pass are no more than `detailed`, the number whose detail the run shows.
pub(super) fn causes(results: &[TestResult], detailed: usize) -> Causes {
    let not_passed =
        |result: &&TestResult| matches!(result.status, TestStatus::Failed | TestStatus::Error);
    if results.iter().filter(not_passed).count() <= detailed {
        return Causes::default();
    }
    let mut index: HashMap<String, usize> = HashMap::new();
    let mut found: Vec<TestCause> = Vec::new();
    for result in results.iter().filter(not_passed) {
        let line = cause_line(result.message.as_deref());
        let key = cause_key(None, &line);
        match index.get(&key) {
            Some(&at) => {
                if let Some(cause) = found.get_mut(at) {
                    cause.count += 1;
                }
            }
            None => {
                index.insert(key, found.len());
                found.push(TestCause {
                    cause: line,
                    count: 1,
                    example: result.id.clone(),
                });
            }
        }
    }
    found.sort_by_key(|cause| std::cmp::Reverse(cause.count));
    let more = u64::try_from(found.len().saturating_sub(MAX_CAUSES)).unwrap_or(u64::MAX);
    found.truncate(MAX_CAUSES);
    Causes {
        listed: found,
        more,
    }
}

/// First non-empty line of a message, cut to [`MAX_CAUSE_CHARS`] characters.
fn cause_line(message: Option<&str>) -> String {
    let line = message
        .and_then(|text| text.lines().map(str::trim).find(|line| !line.is_empty()))
        .unwrap_or(NO_MESSAGE);
    line.chars().take(MAX_CAUSE_CHARS).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Failed result with the given identifier and message.
    fn failed(id: &str, message: Option<&str>) -> TestResult {
        TestResult {
            id: id.to_owned(),
            name: id.to_owned(),
            status: TestStatus::Failed,
            message: message.map(str::to_owned),
            ..TestResult::default()
        }
    }

    /// Tests that fail alike are one cause, the first of them is the example.
    #[test]
    fn tests_that_fail_alike_are_one_cause_with_the_first_as_the_example() {
        let mut results = Vec::new();
        for number in 0..25 {
            let message = match number % 5 {
                0 | 1 => format!("expected {number}, found 7\nstack"),
                2 | 3 => format!("timeout after {number} s in src/t{number}.rs:3:1"),
                _ => "panicked: boom".to_owned(),
            };
            results.push(failed(&format!("t{number}"), Some(&message)));
        }
        let found = causes(&results, 10);
        assert_eq!(found.more, 0);
        let counts: Vec<u64> = found.listed.iter().map(|cause| cause.count).collect();
        assert_eq!(counts, [10, 10, 5]);
        assert_eq!(found.listed[0].example, "t0");
        assert_eq!(found.listed[0].cause, "expected 0, found 7");
        assert_eq!(found.listed[2].cause, "panicked: boom");
    }

    /// No cause is listed when the detail of every failure is shown.
    #[test]
    fn nothing_is_listed_when_the_detail_of_every_failure_is_shown() {
        let results: Vec<TestResult> = (0..3)
            .map(|n| failed(&format!("t{n}"), Some("x")))
            .collect();
        assert_eq!(causes(&results, 3), Causes::default());
        assert_eq!(causes(&results, 2).listed.len(), 1);
    }

    /// At most twenty causes are listed and the rest is counted.
    #[test]
    fn at_most_twenty_causes_are_listed_and_the_rest_is_counted() {
        let results: Vec<TestResult> = (0..30_u8)
            .map(|n| {
                let message = format!("problem {}", char::from(b'a' + n % 26));
                failed(&format!("t{n}"), Some(&message))
            })
            .collect();
        let found = causes(&results, 0);
        assert_eq!(found.listed.len(), MAX_CAUSES);
        assert_eq!(found.more, 6);
        assert_eq!(found.listed[0].count, 2);
    }

    /// A test without a message has a cause of its own.
    #[test]
    fn a_test_without_a_message_has_its_own_cause() {
        let found = causes(&[failed("t", None)], 0);
        assert_eq!(found.listed[0].cause, NO_MESSAGE);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
