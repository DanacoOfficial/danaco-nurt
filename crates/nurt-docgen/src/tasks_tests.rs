// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-docgen/src/tasks_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (tasks_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;
use std::fs;

const INDEX: &str = "format = \"nurt-catalog-index/1\"\ntotal = 1\n\n[[file]]\nname = \"core\"\nfile = \"core.toml\"\nsummary = \"Core commands.\"\ncommands = 1\n";
const CORE: &str = "format = \"nurt-catalog/1\"\ngroup = \"core\"\nsummary = \"Core commands.\"\n\n[[command]]\nname = \"count\"\ncategory = \"transform\"\nreversibility = \"read\"\neffect = \"read\"\nimplementation = \"builtin\"\ninput = [\"any\"]\noutput = [\"int\"]\nsummary = \"Count the input records.\"\n";
const TABLE: &str = "format = \"nurt-correction-table/1\"\nshell = \"bash\"\ntitle = \"Nurt for bash users\"\n\n[[entry]]\nid = \"B1\"\ntopic = \"Files\"\nhabit = \"wc -l\"\ncanonical = \"find \\\"/home/user\\\" |> count\"\noutcome = \"corrected\"\n";

fn repository() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("temporary directory");
    let root = dir.path();
    fs::create_dir_all(root.join("catalog")).expect("create");
    fs::create_dir_all(root.join("docs").join("cheatsheets")).expect("create");
    fs::write(root.join("catalog").join("_index.toml"), INDEX).expect("write");
    fs::write(root.join("catalog").join("core.toml"), CORE).expect("write");
    dir
}

#[test]
fn check_reports_stage_command_in_cheatsheet_and_stale_sheet() {
    let dir = repository();
    fs::write(
        dir.path()
            .join("docs")
            .join("cheatsheets")
            .join("bash.toml"),
        TABLE,
    )
    .expect("write");
    let layout = Layout::new(dir.path());
    let problems = check_repository(&layout, &CheckOptions::default()).expect("check runs");
    assert!(
        problems
            .iter()
            .any(|p| p.contains("not generated from the table"))
    );
    assert!(problems.iter().any(|p| p.contains("E_UNKNOWN_COMMAND")));
}

#[test]
fn written_cheatsheets_agree_with_the_check() {
    let dir = repository();
    let table = TABLE.replace("find \\\"/home/user\\\" |> count", "count");
    fs::write(
        dir.path()
            .join("docs")
            .join("cheatsheets")
            .join("bash.toml"),
        table,
    )
    .expect("write");
    let layout = Layout::new(dir.path());
    let written = write_cheatsheets(&layout).expect("sheets written");
    assert_eq!(written.len(), 1);
    let problems = check_repository(&layout, &CheckOptions::default()).expect("check runs");
    assert!(!problems.iter().any(|p| p.contains("not generated")));
}

#[test]
fn regenerating_a_sheet_keeps_its_producer_header() {
    let dir = repository();
    let table = TABLE.replace("find \\\"/home/user\\\" |> count", "count");
    fs::write(
        dir.path()
            .join("docs")
            .join("cheatsheets")
            .join("bash.toml"),
        table,
    )
    .expect("write");
    let layout = Layout::new(dir.path());
    let sheet = write_cheatsheets(&layout)
        .expect("sheets written")
        .remove(0);
    let generated = fs::read_to_string(&sheet).expect("sheet");
    assert!(generated.contains(PRODUCER_HEADER));
    let header = "<!-- Copyright (c) 2026 Example -->\n<!-- https://example.org -->\n";
    let custom = generated.replace(PRODUCER_HEADER, header);
    let footer = "<!-- footer of the producer -->\n";
    fs::write(&sheet, format!("{custom}{footer}")).expect("write");
    write_cheatsheets(&layout).expect("sheets written again");
    let again = fs::read_to_string(&sheet).expect("sheet");
    assert_eq!(again, format!("{custom}{footer}"));
    let before = format!("<!-- first -->\n{generated}");
    fs::write(&sheet, &before).expect("write");
    write_cheatsheets(&layout).expect("sheets written");
    assert!(
        fs::read_to_string(&sheet)
            .expect("sheet")
            .starts_with("<!-- first -->\n---\n")
    );
    assert_eq!(SheetComments::of("text\n<!-- late -->\n").before, "");
    assert_eq!(SheetComments::of(""), SheetComments::default());
}

#[test]
fn check_reports_a_sheet_without_a_producer_header() {
    let dir = repository();
    let table = TABLE.replace("find \\\"/home/user\\\" |> count", "count");
    fs::write(
        dir.path()
            .join("docs")
            .join("cheatsheets")
            .join("bash.toml"),
        table,
    )
    .expect("write");
    let layout = Layout::new(dir.path());
    let sheet = write_cheatsheets(&layout)
        .expect("sheets written")
        .remove(0);
    let generated = fs::read_to_string(&sheet).expect("sheet");
    let ok = check_repository(&layout, &CheckOptions::default()).expect("check runs");
    assert!(!ok.iter().any(|p| p.contains("producer header")));
    fs::write(&sheet, generated.replace(PRODUCER_HEADER, "")).expect("write");
    let problems = check_repository(&layout, &CheckOptions::default()).expect("check runs");
    assert!(problems.iter().any(|p| p.contains("no producer header")));
}

#[test]
fn check_reports_pages_of_unknown_commands() {
    let dir = repository();
    fs::create_dir_all(dir.path().join("docs").join("commands")).expect("create");
    fs::write(
        dir.path().join("docs").join("commands").join("ghost.md"),
        "---\ncommand: ghost\n---\n# ghost\n",
    )
    .expect("write");
    let layout = Layout::new(dir.path());
    let problems = check_repository(
        &layout,
        &CheckOptions {
            allow_missing_pages: true,
            ..CheckOptions::default()
        },
    )
    .expect("check runs");
    assert!(problems.iter().any(|p| p.contains("belongs to no command")));
}

#[test]
fn missing_pages_are_reported_unless_allowed() {
    let dir = repository();
    fs::create_dir_all(dir.path().join("docs").join("commands")).expect("create");
    let layout = Layout::new(dir.path());
    let strict = check_repository(&layout, &CheckOptions::default()).expect("check runs");
    assert!(strict.iter().any(|p| p.contains("has no page")));
    let relaxed = check_repository(
        &layout,
        &CheckOptions {
            allow_missing_pages: true,
            ..CheckOptions::default()
        },
    )
    .expect("check runs");
    assert!(!relaxed.iter().any(|p| p.contains("has no page")));
}

#[test]
fn a_missing_directory_of_pages_is_reported_unless_missing_pages_are_allowed() {
    let dir = repository();
    let layout = Layout::new(dir.path());
    let strict = check_repository(&layout, &CheckOptions::default()).expect("check runs");
    assert!(
        strict
            .iter()
            .any(|p| p.contains("directory of the command pages"))
    );
    let relaxed = check_repository(
        &layout,
        &CheckOptions {
            allow_missing_pages: true,
            ..CheckOptions::default()
        },
    )
    .expect("check runs");
    assert!(
        !relaxed
            .iter()
            .any(|p| p.contains("directory of the command pages"))
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
