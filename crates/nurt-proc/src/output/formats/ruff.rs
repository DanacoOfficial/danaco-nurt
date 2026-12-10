// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::output::formats::ruff
// Responsibility:   Output of `ruff check`: the lines `file:line:col: F401 message` and the closing lines `Found 3 errors.` and `All checks passed!`.
// Dependencies:     nurt_contracts, regex
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Output of `ruff check`.
//!
//! The first line of a finding is `file:line:col: F401 [*] message` in the
//! formats `concise` and `full` (the code frame of `full` is not read). The
//! closing lines are `Found 3 errors.` and `All checks passed!`. The line
//! `Found N errors.` is also written by `tsc`, so it counts as the line of
//! `ruff` only after a finding of `ruff`.

use std::sync::OnceLock;

use nurt_contracts::record::{DiagnosticSeverity, ExecDiagnostic};
use regex::Regex;

use super::Tally;

struct Patterns {
    finding: Regex,
    found: Regex,
    passed: Regex,
}

/// The patterns; `None` when one does not compile, which the tests rule out.
fn patterns() -> Option<&'static Patterns> {
    static PATTERNS: OnceLock<Option<Patterns>> = OnceLock::new();
    PATTERNS
        .get_or_init(|| {
            Some(Patterns {
                finding: Regex::new(
                    r"^(.+?\.pyi?):(\d+):(\d+): ([A-Z]{1,5}\d{1,4}) (?:\[\*\] )?(.+)$",
                )
                .ok()?,
                found: Regex::new(r"^Found (\d+) errors?\.?$").ok()?,
                passed: Regex::new(r"^All checks passed!$").ok()?,
            })
        })
        .as_ref()
}

/// Takes one line; returns whether it belongs to the format.
pub(super) fn observe(tally: &mut Tally, line: &str) -> bool {
    let Some(patterns) = patterns() else {
        return false;
    };
    if let Some(found) = patterns.finding.captures(line) {
        tally.error(ExecDiagnostic {
            file: Some(found[1].to_owned()),
            line: found[2].parse().ok(),
            col: found[3].parse().ok(),
            code: Some(found[4].to_owned()),
            message: found[5].to_owned(),
            severity: DiagnosticSeverity::Error,
            count: None,
        });
        return true;
    }
    if tally.errors > 0
        && let Some(found) = patterns.found.captures(line)
    {
        tally.totals(found[1].parse().unwrap_or(0), 0, None);
        return true;
    }
    if patterns.passed.is_match(line) {
        tally.recognised();
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::super::tests::collect;

    /// The findings of the concise and of the full format are errors with the code of the rule, and the closing line gives the total.
    #[test]
    fn reads_the_findings_of_ruff_check() {
        let found = collect(
            "src/a.py:1:8: F401 [*] `os` imported but unused\n  |\n1 | import os\n  |        ^^ F401\n  |\nsrc/b.py:10:80: E501 Line too long (92 > 88)\nFound 2 errors.\n[*] 1 fixable with the `--fix` option.\n",
        );
        assert_eq!(
            (found.tool.as_str(), found.errors, found.warnings),
            ("ruff", 2, 0)
        );
        let first = &found.first[0];
        assert_eq!(first.file.as_deref(), Some("src/a.py"));
        assert_eq!((first.line, first.col), (Some(1), Some(8)));
        assert_eq!(first.code.as_deref(), Some("F401"));
        assert_eq!(first.message, "`os` imported but unused");
        assert_eq!(collect("All checks passed!\n").errors, 0);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
