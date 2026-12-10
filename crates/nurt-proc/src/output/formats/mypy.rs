// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::output::formats::mypy
// Responsibility:   Output of `mypy`: the lines `file.py:12: error: message  [code]` and the closing lines `Found 2 errors in 1 file` and `Success: no issues found`.
// Dependencies:     nurt_contracts, regex
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Output of `mypy`.
//!
//! A finding is `file.py:12: error: message  [code]`, with the column
//! (`file.py:12:5: error: ...`) when `--show-column-numbers` is given. Lines
//! `note:` explain the finding above them and are not counted. The closing
//! lines are `Found 2 errors in 1 file (checked 3 source files)` and
//! `Success: no issues found in 3 source files`.

use std::sync::OnceLock;

use nurt_contracts::record::{DiagnosticSeverity, ExecDiagnostic};
use regex::Regex;

use super::Tally;

struct Patterns {
    finding: Regex,
    found: Regex,
    success: Regex,
}

/// The patterns; `None` when one does not compile, which the tests rule out.
fn patterns() -> Option<&'static Patterns> {
    static PATTERNS: OnceLock<Option<Patterns>> = OnceLock::new();
    PATTERNS
        .get_or_init(|| {
            Some(Patterns {
                finding: Regex::new(
                    r"^(.+?\.pyi?):(\d+)(?::(\d+))?: (error|warning|note): (.+?)(?:  \[([a-z0-9-]+)\])?$",
                )
                .ok()?,
                found: Regex::new(r"^Found (\d+) errors? in (\d+) files? \(checked \d+ source files?\)$")
                    .ok()?,
                success: Regex::new(r"^Success: no issues found in \d+ source files?$").ok()?,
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
        match &found[4] {
            "note" => tally.recognised(),
            "warning" => tally.warning(),
            _ => tally.error(ExecDiagnostic {
                file: Some(found[1].to_owned()),
                line: found[2].parse().ok(),
                col: found.get(3).and_then(|col| col.as_str().parse().ok()),
                code: found.get(6).map(|code| code.as_str().to_owned()),
                message: found[5].to_owned(),
                severity: DiagnosticSeverity::Error,
                count: None,
            }),
        }
        return true;
    }
    if let Some(found) = patterns.found.captures(line) {
        tally.recognised();
        tally.totals(found[1].parse().unwrap_or(0), 0, None);
        return true;
    }
    if patterns.success.is_match(line) {
        tally.recognised();
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::super::tests::collect;

    /// The errors of `mypy` have the file, line and code, a note is not an error, and the closing line gives the total.
    #[test]
    fn reads_the_findings_of_mypy() {
        let found = collect(
            "app/a.py:12: error: Argument 1 to \"f\" has incompatible type \"str\"; expected \"int\"  [arg-type]\napp/a.py:12: note: See the documentation\napp/b.py:3:5: error: Name \"x\" is not defined  [name-defined]\nFound 2 errors in 2 files (checked 4 source files)\n",
        );
        assert_eq!(
            (found.tool.as_str(), found.errors, found.warnings),
            ("mypy", 2, 0)
        );
        let first = &found.first[0];
        assert_eq!(first.file.as_deref(), Some("app/a.py"));
        assert_eq!((first.line, first.col), (Some(12), None));
        assert_eq!(first.code.as_deref(), Some("arg-type"));
        assert_eq!(found.first[1].col, Some(5));
        assert_eq!(
            collect("Success: no issues found in 3 source files\n").errors,
            0
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
