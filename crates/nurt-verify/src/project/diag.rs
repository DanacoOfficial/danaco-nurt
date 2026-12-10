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

    /// Parses the line of the output with the parser of the tool.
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

/// Compiles the pattern and fails the program when it is invalid.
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

/// Removes the colour codes and the trailing blanks of the line.
fn strip_colors(line: &str) -> String {
    COLORS.replace_all(line, "").trim_end().to_owned()
}

/// Returns the number captured under the name or zero.
fn number(captures: &regex::Captures<'_>, name: &str) -> u64 {
    captures
        .name(name)
        .and_then(|found| found.as_str().parse().ok())
        .unwrap_or(0)
}

/// Returns the severity of the word.
fn severity(word: &str) -> Severity {
    if word == "warning" {
        Severity::Warning
    } else {
        Severity::Error
    }
}

/// Returns the file name without the leading current directory.
fn file_of(text: &str) -> String {
    text.strip_prefix("./").unwrap_or(text).to_owned()
}

/// Parses the line of the output of the Rust compiler.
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

/// Parses the line of the output of the Go compiler.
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

/// Parses the line of the output of the TypeScript compiler.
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
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
