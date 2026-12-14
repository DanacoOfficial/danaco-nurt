// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::output::formats::tsc
// Responsibility:   Output of `tsc`: the lines `file(line,col): error TS2322: message` and the line `Found N errors`.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Output of `tsc`: the lines `file(line,col): error TS2322: message` and the
//! closing line `Found N errors in M files.`

use std::sync::OnceLock;

use nurt_contracts::record::{DiagnosticSeverity, ExecDiagnostic};
use regex::Regex;

use super::Tally;

struct Patterns {
    finding: Regex,
    found: Regex,
}

/// The patterns; `None` when one does not compile, which the tests rule out.
fn patterns() -> Option<&'static Patterns> {
    static PATTERNS: OnceLock<Option<Patterns>> = OnceLock::new();
    PATTERNS
        .get_or_init(|| {
            Some(Patterns {
                finding: Regex::new(r"^(.+?)\((\d+),(\d+)\): (error|warning) (TS\d+): (.+)$")
                    .ok()?,
                found: Regex::new(r"^Found (\d+) errors?(?: in (\d+) files?)?\.?$").ok()?,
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
        if &found[4] == "warning" {
            tally.warning();
        } else {
            tally.error(ExecDiagnostic {
                file: Some(found[1].to_owned()),
                line: found[2].parse().ok(),
                col: found[3].parse().ok(),
                code: Some(found[5].to_owned()),
                message: found[6].to_owned(),
                severity: DiagnosticSeverity::Error,
                count: None,
            });
        }
        return true;
    }
    if let Some(found) = patterns.found.captures(line) {
        tally.recognised();
        tally.totals(found[1].parse().unwrap_or(0), 0, None);
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::super::tests::collect;

    /// Covers the case: reads errors with locations and the closing count.
    #[test]
    fn reads_errors_with_locations_and_the_closing_count() {
        let found = collect(
            "src/a.ts(12,5): error TS2322: Type 'string' is not assignable to type 'number'.\nsrc/b.ts(3,1): error TS2304: Cannot find name 'x'.\n\nFound 2 errors in 2 files.\n",
        );
        assert_eq!(
            (found.tool.as_str(), found.errors, found.warnings),
            ("tsc", 2, 0)
        );
        let first = &found.first[0];
        assert_eq!(first.file.as_deref(), Some("src/a.ts"));
        assert_eq!((first.line, first.col), (Some(12), Some(5)));
        assert_eq!(first.code.as_deref(), Some("TS2322"));
    }

    /// Covers the case: the closing count alone is a recognised result.
    #[test]
    fn the_closing_count_alone_is_a_recognised_result() {
        let found = collect("Found 1 error.\n");
        assert_eq!((found.tool.as_str(), found.errors), ("tsc", 1));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
