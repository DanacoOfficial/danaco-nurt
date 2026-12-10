// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-verify::project::diag
// Responsibility:   Diagnostics of the steps of a project check: parsing of build output, text and comparison keys.
// Dependencies:     regex, nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Diagnostics of the steps of a project check.
//!
//! A diagnostic is read from one line of the output of a build command by the
//! parser the rule table names for the command. The text of a diagnostic is
//! `file:line:column code message`; its key, used to compare two checks, is
//! the same without the line and the column, so that a diagnostic that only
//! moved down the file is not taken for a new one.

use std::collections::HashMap;
use std::sync::LazyLock;

use nurt_contracts::record::{Finding, FindingSeverity};
use regex::Regex;

/// Separator of the parts of a comparison key.
const KEY_SEPARATOR: char = '\u{1f}';

/// Severity of a diagnostic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Severity {
    /// The step fails.
    Error,
    /// The step does not fail.
    Warning,
}

/// One diagnostic of a step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Diagnostic {
    /// File as the tool wrote it, without a leading `./`.
    pub(crate) file: String,
    /// Line, from 1; 0 when the tool gave none.
    pub(crate) line: u64,
    /// Column, from 1; 0 when the tool gave none.
    pub(crate) column: u64,
    /// Code of the diagnostic, for example `E0308`.
    pub(crate) code: Option<String>,
    /// Message.
    pub(crate) message: String,
    /// Severity.
    pub(crate) severity: Severity,
}

impl Diagnostic {
    /// Text `file:line:column  code  message`; the code is left out when the
    /// tool gave none, the position when the diagnostic has no file, and the
    /// line and the column when the tool gave no line.
    pub(crate) fn text(&self) -> String {
        let position = if self.file.is_empty() {
            String::new()
        } else if self.line == 0 {
            self.file.clone()
        } else {
            format!("{}:{}:{}", self.file, self.line, self.column)
        };
        [
            position,
            self.code.clone().unwrap_or_default(),
            self.message.clone(),
        ]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("  ")
    }

    /// Key of the diagnostic: file, code and message, without the position.
    pub(crate) fn key(&self) -> String {
        format!(
            "{}{KEY_SEPARATOR}{}{KEY_SEPARATOR}{}",
            self.file,
            self.code.as_deref().unwrap_or_default(),
            self.message
        )
    }
}

/// Reader of the diagnostics in the output of a build command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Parser {
    /// `file:line:col: error[CODE]: message`, the short form of `rustc`.
    Rustc,
    /// `file.go:line:col: message`, the form of the Go compiler.
    Go,
    /// `file(line,col): error TSxxxx: message`, the form of `tsc`.
    Tsc,
    /// Any of the forms above, tried in that order on each line.
    Generic,
}

impl Parser {
    /// Parser of a name of the rule table; `None` for an unknown name.
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        match name {
            "rustc" => Some(Self::Rustc),
            "go" => Some(Self::Go),
            "tsc" => Some(Self::Tsc),
            "generic" => Some(Self::Generic),
            _ => None,
        }
    }

    /// Diagnostics of the output, in order of appearance, each reported once.
    pub(crate) fn parse(self, output: &str) -> Vec<Diagnostic> {
        let mut found: Vec<Diagnostic> = Vec::new();
        for line in output.lines() {
            let line = strip_colors(line);
            if let Some(diagnostic) = self.parse_line(&line)
                && !found.contains(&diagnostic)
            {
                found.push(diagnostic);
            }
        }
        found
    }

    fn parse_line(self, line: &str) -> Option<Diagnostic> {
        match self {
            Self::Rustc => rustc_line(line),
            Self::Go => go_line(line),
            Self::Tsc => tsc_line(line),
            Self::Generic => rustc_line(line)
                .or_else(|| tsc_line(line))
                .or_else(|| go_line(line)),
        }
    }
}

fn compile(pattern: &str) -> Regex {
    match Regex::new(pattern) {
        Ok(regex) => regex,
        Err(_) => unreachable!("diagnostic patterns are constant and valid"),
    }
}

static COLORS: LazyLock<Regex> = LazyLock::new(|| compile("\u{1b}\\[[0-9;]*m"));

static RUSTC: LazyLock<Regex> = LazyLock::new(|| {
    compile(
        r"^(?P<file>(?:[A-Za-z]:)?[^:\s][^:]*?):(?P<line>\d+):(?P<col>\d+): (?P<sev>error|warning)(?:\[(?P<code>[^\]]+)\])?: (?P<msg>.+)$",
    )
});

static GO: LazyLock<Regex> = LazyLock::new(|| {
    compile(
        r"^(?P<file>(?:[A-Za-z]:)?[^:\s][^:]*\.go):(?P<line>\d+):(?:(?P<col>\d+):)? (?P<msg>.+)$",
    )
});

static TSC: LazyLock<Regex> = LazyLock::new(|| {
    compile(
        r"^(?P<file>.+?)\((?P<line>\d+),(?P<col>\d+)\): (?P<sev>error|warning) (?P<code>TS\d+): (?P<msg>.+)$",
    )
});

fn strip_colors(line: &str) -> String {
    COLORS.replace_all(line, "").trim_end().to_owned()
}

fn number(captures: &regex::Captures<'_>, name: &str) -> u64 {
    captures
        .name(name)
        .and_then(|found| found.as_str().parse().ok())
        .unwrap_or(0)
}

fn severity(word: &str) -> Severity {
    if word == "warning" {
        Severity::Warning
    } else {
        Severity::Error
    }
}

fn file_of(text: &str) -> String {
    text.strip_prefix("./").unwrap_or(text).to_owned()
}

fn rustc_line(line: &str) -> Option<Diagnostic> {
    let captures = RUSTC.captures(line)?;
    Some(Diagnostic {
        file: file_of(captures.name("file")?.as_str()),
        line: number(&captures, "line"),
        column: number(&captures, "col"),
        code: captures.name("code").map(|code| code.as_str().to_owned()),
        message: captures.name("msg")?.as_str().to_owned(),
        severity: severity(captures.name("sev")?.as_str()),
    })
}

fn go_line(line: &str) -> Option<Diagnostic> {
    let captures = GO.captures(line)?;
    Some(Diagnostic {
        file: file_of(captures.name("file")?.as_str()),
        line: number(&captures, "line"),
        column: number(&captures, "col"),
        code: None,
        message: captures.name("msg")?.as_str().to_owned(),
        severity: Severity::Error,
    })
}

fn tsc_line(line: &str) -> Option<Diagnostic> {
    let captures = TSC.captures(line)?;
    Some(Diagnostic {
        file: file_of(captures.name("file")?.as_str()),
        line: number(&captures, "line"),
        column: number(&captures, "col"),
        code: captures.name("code").map(|code| code.as_str().to_owned()),
        message: captures.name("msg")?.as_str().to_owned(),
        severity: severity(captures.name("sev")?.as_str()),
    })
}

/// Diagnostic of a finding of `analyze.check`; information is not a
/// diagnostic of a check and gives `None`.
pub(crate) fn from_finding(finding: &Finding) -> Option<Diagnostic> {
    let severity = match finding.severity {
        FindingSeverity::Error => Severity::Error,
        FindingSeverity::Warning => Severity::Warning,
        _ => return None,
    };
    Some(Diagnostic {
        file: finding.path.as_str().to_owned(),
        line: finding.line.unwrap_or(0),
        column: finding.column.unwrap_or(0),
        code: finding.rule.clone(),
        message: finding.message.clone(),
        severity,
    })
}

/// Numbers of errors and of warnings among the diagnostics.
pub(crate) fn counts(diagnostics: &[Diagnostic]) -> (u64, u64) {
    let errors = diagnostics
        .iter()
        .filter(|found| found.severity == Severity::Error)
        .count();
    (errors as u64, (diagnostics.len() - errors) as u64)
}

/// Difference between the diagnostics of two checks of the same step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Difference {
    /// Diagnostics now that the earlier check did not report.
    pub(crate) new: u64,
    /// Diagnostics of the earlier check that are gone.
    pub(crate) fixed: u64,
}

/// Compares the keys of the diagnostics of a step with the keys the earlier
/// check reported for it. A key reported twice counts twice.
pub(crate) fn compare(earlier: &[String], now: &[String]) -> Difference {
    let mut remaining: HashMap<&str, u64> = HashMap::new();
    for key in earlier {
        *remaining.entry(key.as_str()).or_insert(0) += 1;
    }
    let mut new = 0;
    for key in now {
        match remaining.get_mut(key.as_str()) {
            Some(left) if *left > 0 => *left -= 1,
            _ => new += 1,
        }
    }
    Difference {
        new,
        fixed: remaining.values().sum(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn diagnostic(file: &str, line: u64, code: Option<&str>, message: &str) -> Diagnostic {
        Diagnostic {
            file: file.to_owned(),
            line,
            column: 5,
            code: code.map(str::to_owned),
            message: message.to_owned(),
            severity: Severity::Error,
        }
    }

    #[test]
    fn rustc_short_lines_give_position_code_and_message() {
        let output = "src/a.rs:12:5: error[E0308]: mismatched types\n\
                      src/b.rs:40:9: warning: unused variable: `x`\n\
                      error: could not compile `p` (lib) due to 1 previous error\n";
        let found = Parser::Rustc.parse(output);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].text(), "src/a.rs:12:5  E0308  mismatched types");
        assert_eq!(found[1].severity, Severity::Warning);
        assert_eq!(found[1].code, None);
        assert_eq!(counts(&found), (1, 1));
    }

    #[test]
    fn go_lines_lose_the_leading_dot_and_may_lack_a_column() {
        let output = "# example.com/p\n./main.go:7:2: undefined: x\nutil.go:3: missing return\n";
        let found = Parser::Go.parse(output);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].file, "main.go");
        assert_eq!(found[0].column, 2);
        assert_eq!(found[1].line, 3);
        assert_eq!(found[1].column, 0);
    }

    #[test]
    fn tsc_lines_give_the_code() {
        let output = "src/a.ts(12,5): error TS2322: Type 'string' is not assignable.\n";
        let found = Parser::Tsc.parse(output);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].code.as_deref(), Some("TS2322"));
        assert_eq!(found[0].line, 12);
    }

    #[test]
    fn generic_reads_every_form_and_colors_are_ignored() {
        let output = "\u{1b}[31msrc/a.rs:1:1: error: boom\u{1b}[0m\nmain.go:2:3: bad\n";
        assert_eq!(Parser::Generic.parse(output).len(), 2);
        assert_eq!(Parser::from_name("generic"), Some(Parser::Generic));
        assert_eq!(Parser::from_name("unknown"), None);
    }

    #[test]
    fn a_repeated_diagnostic_is_reported_once() {
        let output = "src/a.rs:1:1: error: boom\nsrc/a.rs:1:1: error: boom\n";
        assert_eq!(Parser::Rustc.parse(output).len(), 1);
    }

    #[test]
    fn the_key_ignores_the_position() {
        let before = diagnostic("src/a.rs", 12, Some("E0308"), "mismatched types");
        let moved = diagnostic("src/a.rs", 30, Some("E0308"), "mismatched types");
        assert_eq!(before.key(), moved.key());
        assert_ne!(
            before.key(),
            diagnostic("src/b.rs", 12, Some("E0308"), "mismatched types").key()
        );
    }

    #[test]
    fn comparison_counts_new_and_fixed_diagnostics() {
        let kept = diagnostic("src/a.rs", 12, Some("E0308"), "mismatched types");
        let added = diagnostic("src/b.rs", 40, Some("E0425"), "cannot find value");
        let gone = diagnostic("src/c.rs", 1, None, "old");
        let earlier = vec![kept.key(), gone.key()];
        let moved = Diagnostic {
            line: 99,
            ..kept.clone()
        };
        let difference = compare(&earlier, &[moved.key(), added.key()]);
        assert_eq!(difference, Difference { new: 1, fixed: 1 });
        assert_eq!(compare(&[], &[kept.key()]), Difference { new: 1, fixed: 0 });
    }

    #[test]
    fn a_key_reported_twice_counts_twice() {
        let one = diagnostic("src/a.rs", 1, None, "same");
        let earlier = vec![one.key(), one.key()];
        let difference = compare(&earlier, &[one.key()]);
        assert_eq!(difference, Difference { new: 0, fixed: 1 });
    }

    #[test]
    fn information_findings_are_not_diagnostics() {
        let info = Finding {
            severity: FindingSeverity::Info,
            ..Finding::default()
        };
        assert!(from_finding(&info).is_none());
        let warning = Finding {
            severity: FindingSeverity::Warning,
            message: "w".to_owned(),
            ..Finding::default()
        };
        assert_eq!(
            from_finding(&warning).map(|found| found.severity),
            Some(Severity::Warning)
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
