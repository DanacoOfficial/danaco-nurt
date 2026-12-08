// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-bench/src/replacement/classify_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (classify_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;
use serde_json::json;

fn classifier() -> Result<Classifier> {
    Classifier::new()
}

#[test]
fn native_statement_has_no_gap() -> Result<()> {
    let verdict = classifier()?.classify_item(&json!({
        "status": "translated", "output": "list \"/srv\"", "source": "ls /srv"
    }));
    assert_eq!(verdict.class, Class::Native);
    assert_eq!(verdict.gap, None);
    assert!(verdict.translated);
    Ok(())
}

#[test]
fn run_without_shell_is_run() -> Result<()> {
    let verdict = classifier()?.classify_item(&json!({
        "status": "assumption",
        "output": "run [\"cargo\", \"test\"] cwd: \"/home/user/work\""
    }));
    assert_eq!(verdict.class, Class::Run);
    assert_eq!(verdict.interpreter, None);
    Ok(())
}

#[test]
fn explicit_shell_invocations_require_a_shell() -> Result<()> {
    let classifier = classifier()?;
    for (output, name) in [
        ("run [\"bash\", \"-c\", \"echo hi\"] cwd: \"/a\"", "bash"),
        ("run [\"/bin/sh\", \"-c\", \"echo hi\"] cwd: \"/a\"", "sh"),
        ("run [\"bash\", \"-lc\", \"echo hi\"] cwd: \"/a\"", "bash"),
        (
            "run [\"pwsh\", \"-Command\", \"Get-Date\"] cwd: \"/a\"",
            "pwsh",
        ),
        ("run [\"cmd\", \"/C\", \"dir\"] cwd: \"/a\"", "cmd"),
    ] {
        let verdict = classifier.classify_item(&json!({"status": "translated", "output": output}));
        assert_eq!(verdict.class, Class::RequiresShell, "{output}");
        assert_eq!(
            verdict.gap,
            Some(format!("shell-invocation: {name}")),
            "{output}"
        );
    }
    let parameter = classifier.classify_item(&json!({
        "status": "translated", "output": "run [\"make\"] cwd: \"/a\" shell: true"
    }));
    assert_eq!(parameter.class, Class::RequiresShell);
    Ok(())
}

#[test]
fn running_a_script_file_is_a_run_with_an_interpreter() -> Result<()> {
    let verdict = classifier()?.classify_item(&json!({
        "status": "translated", "output": "run [\"bash\", \"/srv/x.sh\"] cwd: \"/srv\""
    }));
    assert_eq!(verdict.class, Class::Run);
    assert_eq!(verdict.interpreter.as_deref(), Some("bash"));
    Ok(())
}

#[test]
fn untranslated_statements_are_classified_by_reason_and_tag() -> Result<()> {
    let classifier = classifier()?;
    let base = classifier.classify_item(&json!({
        "status": "impossible", "code": "E_PATH_RELATIVE", "reason": "current_directory",
        "problem": "relative path `a.txt` without the call parameter `base` (relative_path)"
    }));
    assert_eq!(base.class, Class::NeedsBase);
    assert_eq!(base.gap.as_deref(), Some("base: relative_path"));
    let construct = classifier.classify_item(&json!({
        "status": "impossible", "code": "E_UNCORRECTABLE", "reason": "loop",
        "problem": "loops have no equivalent"
    }));
    assert_eq!(construct.class, Class::RequiresShell);
    assert_eq!(construct.gap.as_deref(), Some("loop"));
    let stage = classifier.classify_item(&json!({
        "status": "impossible", "code": "E_UNCORRECTABLE", "reason": "rule",
        "problem": "`tail` after `|` has no translation (unsupported_stage)",
        "source": "FOO=1 /usr/bin/tail -n 3"
    }));
    assert_eq!(stage.class, Class::Rejected);
    assert_eq!(stage.gap.as_deref(), Some("unsupported_stage: tail"));
    Ok(())
}

#[test]
fn command_takes_the_worst_class_and_collects_gaps() -> Result<()> {
    let classifier = classifier()?;
    let report = json!({"items": [
        {"status": "translated", "output": "list \"/srv\""},
        {"status": "impossible", "reason": "loop", "problem": "x"},
        {"status": "impossible", "code": "E_UNCORRECTABLE", "reason": "rule",
         "problem": "p (unknown_command)", "source": "frob"}
    ]});
    let (class, gaps) = classifier.classify_command(Some(&report));
    assert_eq!(class, Class::Rejected);
    assert_eq!(
        gaps.into_iter().collect::<Vec<_>>(),
        vec!["loop".to_owned(), "unknown_command: frob".to_owned()]
    );
    let (missing, keys) = classifier.classify_command(None);
    assert_eq!(missing, Class::Rejected);
    assert!(keys.contains("migrate-failure"));
    let (empty, none) = classifier.classify_command(Some(&json!({"items": []})));
    assert_eq!(empty, Class::Native);
    assert!(none.is_empty());
    Ok(())
}

#[test]
fn first_word_skips_assignments_prefixes_and_directories() -> Result<()> {
    let classifier = classifier()?;
    assert_eq!(classifier.first_word("CI=1 sudo /usr/bin/npm test"), "npm");
    assert_eq!(classifier.first_word("(cd x"), "cd");
    assert_eq!(classifier.first_word(""), "?");
    Ok(())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
