// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-bench::tests::shell_replacement
// Responsibility:   Tests of the measures M1 to M3 with a stand-in for the nurt executable.
// Dependencies:     nurt_bench
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of the measures M1 to M3 with a stand-in for the `nurt` executable.
//!
//! The stand-in is a shell script that answers `nurt -V`, `nurt check -e` and
//! `nurt migrate` with fixed reports chosen by the text of the script, so the
//! tests need no built `nurt`.

#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::{Mutex, PoisonError};

use nurt_bench::replacement::{Options, Report, render_json, render_text, run};

type TestResult = std::result::Result<(), Box<dyn std::error::Error>>;

/// Serializes the tests: a file that one test has written must not be
/// executed while another test forks a process (`ETXTBSY`).
static SERIAL: Mutex<()> = Mutex::new(());

const STAND_IN: &str = r#"#!/bin/sh
case "$1" in
  -V) echo "nurt 0.0.0-test" ;;
  check)
    case "$3" in
      *bogus*) echo "E_UNKNOWN_PARAM: bogus" >&2; exit 1 ;;
    esac
    exit 0 ;;
  migrate)
    if grep -q 'for ' "$2"; then
      echo '{"items":[{"status":"impossible","code":"E_UNCORRECTABLE","reason":"loop","problem":"loops have no equivalent","source":"for x in a; do b; done"}]}'
      exit 1
    fi
    if grep -q 'bash -c' "$2"; then
      echo '{"items":[{"status":"translated","output":"run [\"bash\", \"-c\", \"x\"] cwd: \"/a\"","source":"x"}]}'
      exit 0
    fi
    if grep -q 'cargo' "$2"; then
      echo '{"items":[{"status":"translated","output":"run [\"cargo\", \"test\"] cwd: \"/home/user/work\"","source":"cargo test"}]}'
      exit 0
    fi
    echo '{"items":[{"status":"translated","output":"list \"/srv\"","source":"ls"}]}'
    ;;
esac
"#;

const COMMANDS: &str = concat!(
    r#"{"command":"ls /srv","shell":"bash","os":"linux","source":"test","count":3}"#,
    "\n",
    r#"{"command":"cargo test","shell":"bash","os":"linux","source":"test","count":2}"#,
    "\n",
    r#"{"command":"for i in 1 2; do echo $i; done","shell":"bash","os":"linux","source":"test","count":1}"#,
    "\n",
    r#"{"command":"bash -c 'echo x'","shell":"bash","os":"linux","source":"other","count":4}"#,
    "\n",
    r#"{"command":"dir","shell":"cmd","os":"windows","source":"other","count":1}"#,
    "\n",
);

fn write(path: &Path, text: &str) -> TestResult {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, text)?;
    Ok(())
}

fn build_corpus(root: &Path) -> TestResult {
    write(&root.join("agent-commands/test.jsonl"), COMMANDS)?;
    write(&root.join("scripts/repository/tools/a.sh"), "ls /srv\n")?;
    write(
        &root.join("scripts/repository/tools/b.sh"),
        "for i in 1; do :; done\n",
    )?;
    write(&root.join("scripts/external/x/c.ps1"), "Get-ChildItem\n")?;
    write(&root.join("scripts/external/x/LICENSE"), "text\n")?;
    write(
        &root.join("reference-tasks/t1.json"),
        r#"{"id":"t1","category":"files","bash":["ls"],"nurt":["list \".\""]}"#,
    )?;
    write(
        &root.join("reference-tasks/t2.json"),
        r#"{"id":"t2","category":"git","bash":["git status"],"nurt":["x","bogus"]}"#,
    )?;
    Ok(())
}

fn install_stand_in(path: &Path) -> TestResult {
    fs::write(path, STAND_IN)?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755))?;
    Ok(())
}

fn options(root: &Path, jobs: usize) -> Options {
    Options {
        corpus: root.join("corpus"),
        extra_commands: Vec::new(),
        nurt: root.join("nurt"),
        jobs,
        check_tasks: true,
        limit: 0,
    }
}

fn measured(jobs: usize) -> Result<Report, Box<dyn std::error::Error>> {
    let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
    let directory = tempfile::tempdir()?;
    build_corpus(&directory.path().join("corpus"))?;
    install_stand_in(&directory.path().join("nurt"))?;
    Ok(run(&options(directory.path(), jobs))?)
}

#[test]
fn m1_classifies_commands_and_ranks_gaps() -> TestResult {
    let report = measured(2)?;
    let total = &report.m1.total;
    assert_eq!(total.unique.native, 2);
    assert_eq!(total.unique.run, 1);
    assert_eq!(total.unique.requires_shell, 2);
    assert_eq!(total.unique.rejected, 0);
    assert_eq!(total.weighted.native, 4);
    assert_eq!(total.weighted.run, 2);
    assert_eq!(total.weighted.requires_shell, 5);
    assert_eq!(total.weighted.rejected, 0);
    let keys: Vec<&str> = report.m1.gaps.iter().map(|gap| gap.key.as_str()).collect();
    assert_eq!(keys, ["shell-invocation: bash", "loop"]);
    assert_eq!(report.m1.gaps[0].occurrences, 4);
    // The command of `cmd` is translated by `nurt migrate --language cmd`.
    assert_eq!(report.m1.by_source["other"].unique.native, 1);
    assert_eq!(report.m1.by_source["test"].weighted.native, 3);
    Ok(())
}

#[test]
fn m2_counts_calls_and_characters_and_checks_programs() -> TestResult {
    let report = measured(1)?;
    let total = &report.m2.total;
    assert_eq!((total.bash_calls, total.bash_chars), (2, 12));
    assert_eq!((total.nurt_calls, total.nurt_chars), (3, 14));
    assert!(!report.m2.calls_not_more_than_bash);
    assert_eq!(report.m2.tasks_with_more_calls, 1);
    assert_eq!(report.m2.chars_permille, 1166);
    let validation = report.m2.validation.as_ref().ok_or("validation missing")?;
    assert_eq!(validation.checked, 3);
    assert_eq!(validation.failed, ["t2#2: E_UNKNOWN_PARAM: bogus"]);
    Ok(())
}

#[test]
fn m3_counts_scripts_translated_in_whole() -> TestResult {
    let report = measured(3)?;
    assert_eq!(report.m3.scripts.len(), 3);
    assert_eq!(report.m3.groups["repository"].scripts, 2);
    assert_eq!(report.m3.groups["repository"].whole, 1);
    assert_eq!(report.m3.groups["external"].whole, 1);
    assert_eq!(report.m3.by_set["repository/tools"].scripts, 2);
    assert_eq!(report.m3.by_set["external/x"].scripts, 1);
    assert_eq!(report.m3.gaps.len(), 1);
    assert_eq!(report.m3.gaps[0].key, "loop");
    assert_eq!(report.m3.gaps[0].example, "repository/tools/b.sh");
    Ok(())
}

#[test]
fn two_measurements_give_the_same_report_for_any_number_of_threads() -> TestResult {
    let first = measured(1)?;
    let second = measured(8)?;
    assert_eq!(render_json(&first)?, render_json(&second)?);
    assert_eq!(render_text(&first), render_text(&second));
    assert!(render_text(&first).contains("M1 passing 45.45 % of occurrences"));
    Ok(())
}

#[test]
fn extra_command_directories_add_to_the_corpus() -> TestResult {
    let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
    let directory = tempfile::tempdir()?;
    build_corpus(&directory.path().join("corpus"))?;
    install_stand_in(&directory.path().join("nurt"))?;
    write(
        &directory.path().join("private/mine.jsonl"),
        concat!(
            r#"{"command":"ls /srv","shell":"bash","os":"linux","source":"private","count":7}"#,
            "\n"
        ),
    )?;
    let mut with_extra = options(directory.path(), 2);
    with_extra.extra_commands = vec![directory.path().join("private")];
    let report = run(&with_extra)?;
    assert_eq!(report.m1.by_source["private"].weighted.native, 7);
    assert_eq!(report.corpus.records, 6);
    assert_eq!(report.corpus.occurrences, 18);
    Ok(())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
