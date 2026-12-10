// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::output::formats::make
// Responsibility:   Output of `make`: the lines `make: *** [Makefile:12: target] Error 2` and the other lines `make: *** message`.
// Dependencies:     nurt_contracts, regex
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Output of `make`.
//!
//! A failed recipe is `make: *** [Makefile:12: target] Error 2`, with the
//! recursion level in `make[1]: ***` when `make` runs `make`. The failure
//! of the recipe of a sub-make is reported again by every level above it, so
//! only the line of the top level counts as an error; the line of a deeper
//! level counts when the output has no line of the top level. Other lines
//! are `make: *** No rule to make target 'x'.  Stop.`.

use std::sync::OnceLock;

use nurt_contracts::record::{DiagnosticSeverity, ExecDiagnostic};
use regex::Regex;

use super::Tally;

struct Patterns {
    failure: Regex,
    recipe: Regex,
    quiet: Regex,
}

/// The patterns; `None` when one does not compile, which the tests rule out.
fn patterns() -> Option<&'static Patterns> {
    static PATTERNS: OnceLock<Option<Patterns>> = OnceLock::new();
    PATTERNS
        .get_or_init(|| {
            Some(Patterns {
                failure: Regex::new(r"^(?:\S*/)?g?make(?:\[(\d+)\])?: \*\*\* (.+)$").ok()?,
                recipe: Regex::new(r"^\[(?:(.+?):(\d+): )?(.+?)\] (.+)$").ok()?,
                quiet: Regex::new(r"^(?:\S*/)?g?make(?:\[\d+\])?: (?:Entering|Leaving) directory|^(?:\S*/)?g?make(?:\[\d+\])?: Nothing to be done for").ok()?,
            })
        })
        .as_ref()
}

/// What the recogniser remembers between lines: the first error of a deeper
/// level, which counts only when no line of the top level follows.
#[derive(Debug, Default)]
pub(super) struct State {
    nested: Option<ExecDiagnostic>,
    top_level: bool,
}

/// Takes one line; returns whether it belongs to the format.
pub(super) fn observe(state: &mut State, tally: &mut Tally, line: &str) -> bool {
    let Some(patterns) = patterns() else {
        return false;
    };
    if patterns.quiet.is_match(line) {
        tally.recognised();
        return true;
    }
    let Some(found) = patterns.failure.captures(line) else {
        return false;
    };
    let entry = diagnostic(patterns, found[2].trim());
    if found.get(1).is_none() {
        state.top_level = true;
        tally.error(entry);
    } else if state.nested.is_none() {
        state.nested = Some(entry);
    }
    true
}

/// The error of a line `*** ...`: the file and the line of the Makefile when
/// the recipe has them, and the target with the way it failed.
fn diagnostic(patterns: &Patterns, text: &str) -> ExecDiagnostic {
    let message = |text: &str| text.trim_end_matches("  Stop.").trim().to_owned();
    match patterns.recipe.captures(text) {
        Some(found) => ExecDiagnostic {
            file: found.get(1).map(|file| file.as_str().to_owned()),
            line: found.get(2).and_then(|line| line.as_str().parse().ok()),
            col: None,
            code: None,
            message: format!("target `{}` failed: {}", &found[3], message(&found[4])),
            severity: DiagnosticSeverity::Error,
            count: None,
        },
        None => ExecDiagnostic {
            message: message(text),
            severity: DiagnosticSeverity::Error,
            ..ExecDiagnostic::default()
        },
    }
}

/// Counts the error of a deeper level when no line of the top level was
/// written.
pub(super) fn finish(state: &mut State, tally: &mut Tally) {
    if !state.top_level
        && let Some(entry) = state.nested.take()
    {
        tally.error(entry);
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::collect;

    /// The top level line counts once for a failure that every level of make reports, and the other lines of make are errors with their message.
    #[test]
    fn reads_the_failures_of_make_without_counting_every_level() {
        let found = collect(
            "make[2]: *** [Makefile:12: build] Error 1\nmake[1]: *** [Makefile:30: all] Error 2\nmake: *** [Makefile:5: all] Error 2\n",
        );
        assert_eq!((found.tool.as_str(), found.errors), ("make", 1));
        let first = &found.first[0];
        assert_eq!(first.file.as_deref(), Some("Makefile"));
        assert_eq!(first.line, Some(5));
        assert_eq!(first.message, "target `all` failed: Error 2");
        let nested = collect("make[1]: *** [app.o] Error 1\n");
        assert_eq!(
            (nested.errors, nested.first[0].message.as_str()),
            (1, "target `app.o` failed: Error 1")
        );
        let rule = collect("make: *** No rule to make target 'x'.  Stop.\n");
        assert_eq!(rule.first[0].message, "No rule to make target 'x'.");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
