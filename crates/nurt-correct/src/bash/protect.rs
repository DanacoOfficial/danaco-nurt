// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-correct::bash::protect
// Responsibility:   Refusal of a shell command that removes or moves a protected path.
// Dependencies:     nurt-contracts, nurt-correct bash engine
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Refusal of a shell command that removes or moves a protected path.
//!
//! `rm -rf /`, `rm -rf /*`, `rm -rf ~`, `rm -rf $HOME`, `rm -rf /etc` and
//! `sudo rm -rf /` are not translated: the correction ends with
//! `E_INVALID_VALUE`, the same code and the same `problem` that the command
//! `remove` gives for the path, without a `fix` and without a next step. The
//! list of the protected paths is [`nurt_contracts::protect`].
//!
//! The operands are read as written: a word with another variable or a
//! substitution is not judged here, because its value is not known; the
//! command that runs the translated program refuses a protected path as well.

use nurt_contracts::error::{At, Error, Stage as ErrorStage};
use nurt_contracts::protect::{Facts, Protection, protection};

use super::engine::Parsed;
use super::lex::{Word, WordPart};
use super::table::CommandEntry;

/// Refuses the operands of `rm` and `mv` that are protected paths. For `mv`
/// only the sources are judged; the last operand is the destination.
pub(crate) fn refuse(entry: &CommandEntry, parsed: &Parsed) -> Result<(), Error> {
    let operands = match entry.help.as_str() {
        "remove" => parsed.operands.as_slice(),
        "move" => match parsed.operands.split_last() {
            Some((_, sources)) if !sources.is_empty() => sources,
            _ => return Ok(()),
        },
        _ => return Ok(()),
    };
    for operand in operands {
        if let Some(text) = written(&operand.value)
            && let Some((found, shown)) = judge(&text)
        {
            let span = operand.span;
            let length = if span.line == span.end_line {
                span.end_column.saturating_sub(span.column)
            } else {
                0
            };
            return Err(found
                .error(&shown)
                .with_stage(ErrorStage::Parse)
                .with_at(At::new(span.line, span.column, length)));
        }
    }
    Ok(())
}

/// The word as text, with `$HOME` written as `~`; `None` when it holds another
/// expansion.
fn written(word: &Word) -> Option<String> {
    let mut text = String::new();
    for part in &word.parts {
        match part {
            WordPart::Literal { text: piece, .. } => text.push_str(piece),
            WordPart::Variable { name, .. } if name == "HOME" => text.push('~'),
            _ => return None,
        }
    }
    Some(text)
}

/// The protection of an operand and the path to show.
///
/// A glob (`/*`, `~/*`) expands to the entries of the directory: it is judged
/// by the directory and refused when the directory is a root or a home
/// directory, whose entries are the whole system or the whole account.
fn judge(text: &str) -> Option<(Protection, String)> {
    let (base, glob) = match text.strip_suffix("/*") {
        Some(base) => (base, true),
        None => (text, false),
    };
    let base = base.trim_end_matches('/');
    let base = base.strip_suffix("/.").unwrap_or(base);
    if let Some(user) = base.strip_prefix('~') {
        return (!user.contains('/')).then(|| (Protection::HOME, text.to_owned()));
    }
    let path = if base.is_empty() && text.starts_with('/') {
        "/"
    } else if text.starts_with('/') || is_drive(text) {
        base
    } else {
        return None;
    };
    let found = protection(&Facts::default(), path)?;
    let broad = matches!(found.problem, "root" | "home");
    (!glob || broad).then(|| (found, text.to_owned()))
}

/// Whether the text starts with a drive letter and a separator.
fn is_drive(text: &str) -> bool {
    let bytes = text.as_bytes();
    matches!(bytes, [letter, b':', b'/' | b'\\', ..] if letter.is_ascii_alphabetic())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Returns the problem of the text, if it has one.
    fn problem(text: &str) -> Option<&'static str> {
        judge(text).map(|(found, _)| found.problem)
    }

    /// Covers the case: the dangerous operands are refused.
    #[test]
    fn the_dangerous_operands_are_refused() {
        assert_eq!(problem("/"), Some("root"));
        assert_eq!(problem("//"), Some("root"));
        assert_eq!(problem("/*"), Some("root"));
        assert_eq!(problem("/."), Some("root"));
        assert_eq!(problem("~"), Some("home"));
        assert_eq!(problem("~/"), Some("home"));
        assert_eq!(problem("~/*"), Some("home"));
        assert_eq!(problem("~alice"), Some("home"));
        assert_eq!(problem("/etc"), Some("system_path"));
        assert_eq!(problem("/etc/"), Some("system_path"));
        assert_eq!(problem("/usr/lib"), Some("system_path"));
        assert_eq!(problem("C:\\Windows"), Some("system_path"));
        assert_eq!(problem("C:\\"), Some("root"));
    }

    /// Covers the case: ordinary operands are left to the translation.
    #[test]
    fn ordinary_operands_are_left_to_the_translation() {
        for text in [
            "/etc/hosts",
            "/etc/*",
            "/tmp/x",
            "~/notes",
            "~/notes/*",
            "build",
            "./build",
            "/data/project",
        ] {
            assert_eq!(problem(text), None, "{text}");
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
