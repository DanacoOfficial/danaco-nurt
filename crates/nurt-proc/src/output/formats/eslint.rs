// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::output::formats::eslint
// Responsibility:   Output of `eslint` in the default format `stylish`: the line with the file, the lines `line:col  error  message  rule` and the closing line with the problems.
// Dependencies:     nurt_contracts, regex
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Output of `eslint` in the default format `stylish`.
//!
//! A line with a path and no indent names the file; the indented lines below
//! it are `12:5  error  message  rule` or `20:1  warning  message  rule`; the
//! closing line is `✖ 3 problems (2 errors, 1 warning)`.

use std::sync::OnceLock;

use nurt_contracts::record::{DiagnosticSeverity, ExecDiagnostic};
use regex::Regex;

use super::Tally;

struct Patterns {
    file: Regex,
    problem: Regex,
    summary: Regex,
}

/// The patterns; `None` when one does not compile, which the tests rule out.
fn patterns() -> Option<&'static Patterns> {
    static PATTERNS: OnceLock<Option<Patterns>> = OnceLock::new();
    PATTERNS
        .get_or_init(|| {
            Some(Patterns {
                file: Regex::new(r"^(\S.*\.(?:js|jsx|mjs|cjs|ts|tsx|mts|cts|vue|svelte))$").ok()?,
                problem: Regex::new(
                    r"^\s+(\d+):(\d+)\s+(error|warning)\s+(.+?)(?:\s{2,}([@\w/.-]+))?$",
                )
                .ok()?,
                summary: Regex::new(
                    "^\u{2716} (\\d+) problems? \\((\\d+) errors?, (\\d+) warnings?\\)$",
                )
                .ok()?,
            })
        })
        .as_ref()
}

/// What the recogniser remembers between lines: the file the next problems
/// belong to.
#[derive(Debug, Default)]
pub(super) struct State {
    file: Option<String>,
}

/// Takes one line; returns whether it belongs to the format.
pub(super) fn observe(state: &mut State, tally: &mut Tally, line: &str) -> bool {
    let Some(patterns) = patterns() else {
        return false;
    };
    if let Some(found) = patterns.problem.captures(line) {
        if state.file.is_none() {
            return false;
        }
        if &found[3] == "warning" {
            tally.warning();
        } else {
            tally.error(ExecDiagnostic {
                file: state.file.clone(),
                line: found[1].parse().ok(),
                col: found[2].parse().ok(),
                code: found.get(5).map(|rule| rule.as_str().to_owned()),
                message: found[4].to_owned(),
                severity: DiagnosticSeverity::Error,
                count: None,
            });
        }
        return true;
    }
    if let Some(found) = patterns.summary.captures(line) {
        tally.recognised();
        let number = |at: usize| found[at].parse::<u64>().unwrap_or(0);
        tally.totals(number(2), 0, Some(number(3)));
        return true;
    }
    if let Some(found) = patterns.file.captures(line) {
        state.file = Some(found[1].to_owned());
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::super::tests::collect;

    /// The problems of two files are counted with the file, line, column and rule of each error.
    #[test]
    fn reads_the_stylish_output_of_eslint() {
        let found = collect(
            "/app/src/a.js\n  12:5  error  'x' is not defined  no-undef\n  20:1  warning  Unexpected console statement  no-console\n\n/app/src/b.ts\n  3:10  error  Parsing error: Unexpected token\n\n\u{2716} 3 problems (2 errors, 1 warning)\n",
        );
        assert_eq!(
            (found.tool.as_str(), found.errors, found.warnings),
            ("eslint", 2, 1)
        );
        let first = &found.first[0];
        assert_eq!(first.file.as_deref(), Some("/app/src/a.js"));
        assert_eq!((first.line, first.col), (Some(12), Some(5)));
        assert_eq!(first.code.as_deref(), Some("no-undef"));
        assert_eq!(first.message, "'x' is not defined");
        assert_eq!(found.first[1].file.as_deref(), Some("/app/src/b.ts"));
        assert_eq!(found.first[1].code, None);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
