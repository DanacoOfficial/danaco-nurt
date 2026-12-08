// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-bench/src/replacement/corpus_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (corpus_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

fn write(path: &Path, text: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|source| BenchError::io(parent, source))?;
    }
    fs::write(path, text).map_err(|source| BenchError::io(path, source))
}

fn directory() -> Result<tempfile::TempDir> {
    tempfile::tempdir().map_err(|source| BenchError::io(Path::new("."), source))
}

#[test]
fn commands_are_merged_and_sorted() -> Result<()> {
    let directory = directory()?;
    let line = |command: &str, shell: &str, count: u64| {
        format!(
            "{{\"command\":\"{command}\",\"shell\":\"{shell}\",\"os\":\"linux\",\"source\":\"s\",\"count\":{count}}}\n"
        )
    };
    let first = [line("b", "bash", 1), line("a", "pwsh", 2)].concat();
    let second = [line("b", "bash", 4), "\n".to_owned(), line("a", "bash", 1)].concat();
    write(&directory.path().join("agent-commands/1.jsonl"), &first)?;
    write(&directory.path().join("agent-commands/2.jsonl"), &second)?;
    write(
        &directory.path().join("agent-commands/skipped.txt"),
        "not json",
    )?;
    let records = load_commands(directory.path(), &[])?;
    let rows: Vec<(&str, Shell, u64)> = records
        .iter()
        .map(|record| (record.command.as_str(), record.shell, record.count))
        .collect();
    assert_eq!(
        rows,
        [
            ("a", Shell::Bash, 1),
            ("b", Shell::Bash, 5),
            ("a", Shell::Pwsh, 2)
        ]
    );
    Ok(())
}

#[test]
fn a_line_that_is_not_a_record_names_its_number() -> Result<()> {
    let directory = directory()?;
    write(
        &directory.path().join("agent-commands/bad.jsonl"),
        "{\"command\":1}\n",
    )?;
    let message = load_commands(directory.path(), &[])
        .err()
        .map(|error| error.to_string());
    assert!(message.is_some_and(|text| text.contains("line 1")));
    Ok(())
}

#[test]
fn scripts_are_found_by_extension_and_interpreter_line() -> Result<()> {
    let directory = directory()?;
    let scripts = directory.path().join("scripts");
    write(&scripts.join("repository/tools/a.sh"), "ls\n")?;
    write(&scripts.join("external/x/run"), "#!/usr/bin/env bash\nls\n")?;
    write(&scripts.join("external/x/setup.ps1"), "Get-Date\n")?;
    write(&scripts.join("external/x/LICENSE"), "text\n")?;
    write(&scripts.join("external/x/notes.md"), "text\n")?;
    let found = load_scripts(directory.path())?;
    let rows: Vec<(&str, &str, &str, Language)> = found
        .iter()
        .map(|script| {
            (
                script.name.as_str(),
                script.group.as_str(),
                script.set.as_str(),
                script.language,
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            ("external/x/run", "external", "external/x", Language::Bash),
            (
                "external/x/setup.ps1",
                "external",
                "external/x",
                Language::PowerShell
            ),
            (
                "repository/tools/a.sh",
                "repository",
                "repository/tools",
                Language::Bash
            ),
        ]
    );
    Ok(())
}

#[test]
fn a_corpus_without_scripts_and_tasks_has_none() -> Result<()> {
    let directory = directory()?;
    assert!(load_scripts(directory.path())?.is_empty());
    assert!(load_tasks(directory.path())?.is_empty());
    Ok(())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
