// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::output::formats::gcc
// Responsibility:   Output of `gcc` and `clang`: the lines `file:line:col: error: message` and the errors of the linker.
// Dependencies:     nurt_contracts, regex
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Output of `gcc` and `clang`.
//!
//! A finding is `file:line:col: error: message` (the column is optional) or
//! `file:line:col: warning: message [-Wunused-variable]`; the flag of the
//! warning is the code of the finding. A line `note:` explains the finding
//! above it and is not counted. The linker writes `ld: message` or
//! `/usr/bin/ld: message`, which is an error without a place.

use std::sync::OnceLock;

use nurt_contracts::record::{DiagnosticSeverity, ExecDiagnostic};
use regex::Regex;

use super::Tally;

struct Patterns {
    finding: Regex,
    linker: Regex,
    generated: Regex,
}

/// The patterns; `None` when one does not compile, which the tests rule out.
fn patterns() -> Option<&'static Patterns> {
    static PATTERNS: OnceLock<Option<Patterns>> = OnceLock::new();
    PATTERNS
        .get_or_init(|| {
            Some(Patterns {
                finding: Regex::new(
                    r"^(.+?):(\d+):(?:(\d+):)? (fatal error|error|warning|note): (.+?)(?: \[(-W[\w+=-]+)\])?$",
                )
                .ok()?,
                linker: Regex::new(r"^(?:\S*/)?ld(?:\.\w+)?: (.+)$").ok()?,
                generated: Regex::new(r"^\d+ (?:warnings?|errors?)(?: and \d+ (?:warnings?|errors?))? generated\.$")
                    .ok()?,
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
            "note" => {}
            "warning" => tally.warning(),
            _ => tally.error(ExecDiagnostic {
                file: Some(found[1].to_owned()),
                line: found[2].parse().ok(),
                col: found.get(3).and_then(|col| col.as_str().parse().ok()),
                code: found.get(6).map(|flag| flag.as_str().to_owned()),
                message: found[5].to_owned(),
                severity: DiagnosticSeverity::Error,
                count: None,
            }),
        }
        return true;
    }
    if let Some(found) = patterns.linker.captures(line) {
        tally.error(ExecDiagnostic {
            code: Some("ld".to_owned()),
            message: found[1].to_owned(),
            severity: DiagnosticSeverity::Error,
            ..ExecDiagnostic::default()
        });
        return true;
    }
    patterns.generated.is_match(line)
}

#[cfg(test)]
mod tests {
    use super::super::tests::collect;

    /// The errors and warnings of the compiler have their place, a note is not counted, and the error of the linker has no place.
    #[test]
    fn reads_the_findings_of_gcc_clang_and_the_linker() {
        let found = collect(
            "src/main.c: In function 'main':\nsrc/main.c:12:5: error: 'x' undeclared (first use in this function)\nsrc/main.c:12:5: note: each undeclared identifier is reported only once\nsrc/util.c:7: warning: unused variable 'y' [-Wunused-variable]\nsrc/util.c:9:1: fatal error: missing.h: No such file or directory\n/usr/bin/ld: main.o: in function `main': undefined reference to `helper'\n1 warning and 2 errors generated.\n",
        );
        assert_eq!(
            (found.tool.as_str(), found.errors, found.warnings),
            ("gcc", 3, 1)
        );
        let first = &found.first[0];
        assert_eq!(first.file.as_deref(), Some("src/main.c"));
        assert_eq!((first.line, first.col), (Some(12), Some(5)));
        assert_eq!(
            found.first[1].message,
            "missing.h: No such file or directory"
        );
        assert_eq!(found.first[2].code.as_deref(), Some("ld"));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
