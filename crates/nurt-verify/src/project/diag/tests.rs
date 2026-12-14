// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-verify::project::diag::tests
// Responsibility:   Tests of the module diag.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

/// Builds the diagnostic for the tests.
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

/// Covers the case: rustc short lines give position code and message.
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

/// Covers the case: go lines lose the leading dot and may lack a column.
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

/// Covers the case: tsc lines give the code.
#[test]
fn tsc_lines_give_the_code() {
    let output = "src/a.ts(12,5): error TS2322: Type 'string' is not assignable.\n";
    let found = Parser::Tsc.parse(output);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].code.as_deref(), Some("TS2322"));
    assert_eq!(found[0].line, 12);
}

/// Covers the case: generic reads every form and colors are ignored.
#[test]
fn generic_reads_every_form_and_colors_are_ignored() {
    let output = "\u{1b}[31msrc/a.rs:1:1: error: boom\u{1b}[0m\nmain.go:2:3: bad\n";
    assert_eq!(Parser::Generic.parse(output).len(), 2);
    assert_eq!(Parser::from_name("generic"), Some(Parser::Generic));
    assert_eq!(Parser::from_name("unknown"), None);
}

/// Covers the case: a repeated diagnostic is reported once.
#[test]
fn a_repeated_diagnostic_is_reported_once() {
    let output = "src/a.rs:1:1: error: boom\nsrc/a.rs:1:1: error: boom\n";
    assert_eq!(Parser::Rustc.parse(output).len(), 1);
}

/// Covers the case: the key ignores the position.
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

/// Covers the case: comparison counts new and fixed diagnostics.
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

/// Covers the case: a key reported twice counts twice.
#[test]
fn a_key_reported_twice_counts_twice() {
    let one = diagnostic("src/a.rs", 1, None, "same");
    let earlier = vec![one.key(), one.key()];
    let difference = compare(&earlier, &[one.key()]);
    assert_eq!(difference, Difference { new: 0, fixed: 1 });
}

/// Covers the case: information findings are not diagnostics.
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

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
