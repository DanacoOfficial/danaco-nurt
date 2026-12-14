// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::output::formats::git
// Responsibility:   Failures in the output of `git`: the lines `fatal: message`, `error: failed to push some refs`, `CONFLICT (content): Merge conflict in file` and `! [rejected] main -> main`.
// Dependencies:     nurt_contracts, regex
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Failures in the output of `git`.
//!
//! The lines are `fatal: message`, the lines `error: message` that only
//! `git` writes (`failed to push some refs`, `pathspec 'x' did not match`,
//! `Your local changes would be overwritten`, ...), a conflict of a merge,
//! a rebase or a pull (`CONFLICT (content): Merge conflict in src/a.rs`) and
//! a push that the remote rejected (`! [rejected] main -> main
//! (non-fast-forward)`). The recogniser runs before that of `cargo`, which
//! also reads a line `error: message`.

use std::sync::OnceLock;

use nurt_contracts::record::{DiagnosticSeverity, ExecDiagnostic};
use regex::Regex;

use super::Tally;

struct Patterns {
    fatal: Regex,
    error: Regex,
    conflict: Regex,
    rejected: Regex,
    merge_file: Regex,
}

/// The patterns; `None` when one does not compile, which the tests rule out.
fn patterns() -> Option<&'static Patterns> {
    static PATTERNS: OnceLock<Option<Patterns>> = OnceLock::new();
    PATTERNS
        .get_or_init(|| {
            Some(Patterns {
                fatal: Regex::new(r"^fatal: (.+)$").ok()?,
                error: Regex::new(
                    r"^error: ((?:failed to push some refs|Your local changes|pathspec |Pulling is not possible|Committing is not possible|could not apply|cannot lock ref|src refspec|The following untracked working tree files|you need to resolve your current index|Cannot (?:rebase|merge|pull)|Could not (?:read|write|stat)|unable to (?:create|unlink)|Merging is not possible|cannot (?:checkout|switch)|invalid (?:ref|object)).*)$",
                )
                .ok()?,
                conflict: Regex::new(r"^CONFLICT \(([^)]+)\): (.+)$").ok()?,
                rejected: Regex::new(r"^ ! \[(?:remote )?rejected\]\s+(\S+) -> (\S+)\s+\((.+)\)$").ok()?,
                merge_file: Regex::new(r"^Merge conflict in (\S+)$").ok()?,
            })
        })
        .as_ref()
}

/// Takes one line; returns whether it belongs to the format.
pub(super) fn observe(tally: &mut Tally, line: &str) -> bool {
    let Some(patterns) = patterns() else {
        return false;
    };
    if let Some(found) = patterns.fatal.captures(line) {
        tally.error(plain("fatal", &found[1]));
        return true;
    }
    if let Some(found) = patterns.error.captures(line) {
        tally.error(plain("error", &found[1]));
        return true;
    }
    if let Some(found) = patterns.conflict.captures(line) {
        tally.error(conflict(
            patterns,
            &found[1],
            found[2].trim_end_matches('.'),
        ));
        return true;
    }
    if let Some(found) = patterns.rejected.captures(line) {
        tally.error(ExecDiagnostic {
            file: Some(found[2].to_owned()),
            code: Some("rejected".to_owned()),
            message: format!("{} -> {} rejected: {}", &found[1], &found[2], &found[3]),
            severity: DiagnosticSeverity::Error,
            ..ExecDiagnostic::default()
        });
        return true;
    }
    false
}

/// A failure without a place: the line `fatal: message` or `error: message`.
fn plain(code: &str, message: &str) -> ExecDiagnostic {
    ExecDiagnostic {
        code: Some(code.to_owned()),
        message: message.to_owned(),
        severity: DiagnosticSeverity::Error,
        ..ExecDiagnostic::default()
    }
}

/// A conflict: the file is the one that the message names after `Merge
/// conflict in`, or else the first word of the message. The file is also
/// written between backticks in the message, so that the conflicts of two
/// files are two causes.
fn conflict(patterns: &Patterns, kind: &str, text: &str) -> ExecDiagnostic {
    let (file, message) = match patterns.merge_file.captures(text) {
        Some(found) => (found[1].to_owned(), "merge conflict".to_owned()),
        None => {
            let (first, rest) = text.split_once(' ').unwrap_or((text, ""));
            (first.to_owned(), rest.trim().to_owned())
        }
    };
    let message = if message.is_empty() {
        "conflict"
    } else {
        &message
    };
    ExecDiagnostic {
        message: format!("`{file}`: {message}"),
        file: Some(file),
        code: Some(kind.to_owned()),
        severity: DiagnosticSeverity::Error,
        ..ExecDiagnostic::default()
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::collect;

    /// The conflicts, the fatal lines, the errors of git and the rejected push are errors with the file or the message of each.
    #[test]
    fn reads_the_failures_of_merge_pull_and_push() {
        let found = collect(
            "Auto-merging src/a.rs\nCONFLICT (content): Merge conflict in src/a.rs\nCONFLICT (modify/delete): b.rs deleted in HEAD and modified in topic.\nAutomatic merge failed; fix conflicts and then commit the result.\n ! [rejected]        main -> main (non-fast-forward)\nerror: failed to push some refs to 'origin'\nfatal: not a git repository (or any of the parent directories): .git\n",
        );
        assert_eq!((found.tool.as_str(), found.errors), ("git", 5));
        let first = &found.first[0];
        assert_eq!(first.file.as_deref(), Some("src/a.rs"));
        assert_eq!(first.code.as_deref(), Some("content"));
        assert_eq!(first.message, "`src/a.rs`: merge conflict");
        assert_eq!(found.first[1].file.as_deref(), Some("b.rs"));
        assert_eq!(
            found.first[1].message,
            "`b.rs`: deleted in HEAD and modified in topic"
        );
        assert_eq!(
            found.first[2].message,
            "main -> main rejected: non-fast-forward"
        );
        assert_eq!(found.first[4].code.as_deref(), Some("fatal"));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
