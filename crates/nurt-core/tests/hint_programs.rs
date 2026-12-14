// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-core/tests/hint_programs.rs
// Responsibility:   The ready programs of refusals (fix, candidates) run in preview without an error and name no placeholder.
// Dependencies:     nurt_contracts, nurt_core, nurt_fs, tempfile
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

// Tests stop at the first unexpected value by unwrapping or panicking.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! The ready programs that refusals offer (`fix` and `candidates`) are sent
//! back in preview: none of them may fail, whether with an error of syntax or
//! of the form of a call or with an error of a value that does not exist, and
//! none of them names a placeholder such as `"<name>"`, which would make the
//! hint useless. The refusals of `git.merge` and `git.rebase` are asked in a
//! repository with two branches, so that their programs name a real branch.
//! The version of 0.1.9 stopped at the errors of form, so a placeholder passed.

use std::path::Path;
use std::process::Command;
use std::sync::Arc;

use nurt_contracts::envelope::Request;
use nurt_contracts::error::ErrorCode;
use nurt_core::config::{ConfigSources, toml_table};
use nurt_core::system::{SystemClock, SystemHost};
use nurt_core::{Engine, EngineConfig, LanguageFrontend};

/// Errors of the program text or of the form of a call.
const FORM_ERRORS: [ErrorCode; 8] = [
    ErrorCode::Syntax,
    ErrorCode::UnknownParam,
    ErrorCode::UnknownValue,
    ErrorCode::UnknownField,
    ErrorCode::InvalidValue,
    ErrorCode::MissingParam,
    ErrorCode::Type,
    ErrorCode::Ambiguous,
];

/// The engine over `dir`, which is declared as the project.
fn engine(dir: &Path) -> Engine {
    let overrides = format!(
        "[scope]\nproject_roots = [{:?}]\n",
        dir.to_string_lossy().replace('\\', "/")
    );
    let config = EngineConfig::new(Arc::new(SystemClock::new()), Arc::new(SystemHost::detect()))
        .with_fs(nurt_fs::system_fs())
        .with_sources(
            ConfigSources::isolated().with_overrides(toml_table(&overrides, "test").unwrap()),
        )
        .with_state_dir(dir.join("state"))
        .with_system_log()
        .with_frontend(Arc::new(LanguageFrontend::new().unwrap()));
    Engine::open(config).unwrap()
}

/// Runs `git` in `repo` with a fixed identity; false when `git` is not available.
fn git(repo: &Path, arguments: &[&str]) -> bool {
    Command::new("git")
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
        .args(arguments)
        .current_dir(repo)
        .output()
        .is_ok_and(|done| done.status.success())
}

/// A repository `repo` with the branches `main` and `topic`, `topic` being
/// the current one; false when `git` is not available.
fn repository(repo: &Path) -> bool {
    std::fs::create_dir_all(repo).unwrap();
    std::fs::write(repo.join("a.txt"), "a\n").unwrap();
    git(repo, &["init", "-q", "-b", "main"])
        && git(repo, &["add", "a.txt"])
        && git(repo, &["commit", "-q", "-m", "first"])
        && git(repo, &["switch", "-q", "-c", "topic"])
}

#[test]
fn every_offered_program_runs_in_preview_without_an_error() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().to_string_lossy().replace('\\', "/");
    std::fs::write(temp.path().join("notes.txt"), "old\n").unwrap();
    let engine = engine(temp.path());
    let repo = temp.path().join("repo");
    let with_repository = repository(&repo);
    let mut refused = vec![
        format!("write \"{dir}/notes.txt\" \"new\" mode: create"),
        format!("read \"{dir}/notse.txt\""),
        format!("list \"{dir}\" |> sort name order: sideways"),
        format!("list \"{dir}\" |> sort nosuchfield"),
        format!("search /old/ \"{dir}\" |> filter (no > 1 |> count"),
        format!("each (find \"{dir}\" glob: \"*.txt\" as f {{ info f.path }}"),
    ];
    if with_repository {
        refused.extend([
            format!("git.merge \"{dir}/repo\""),
            format!("git.merge \"{dir}/repo\" action: abort"),
            format!("git.rebase \"{dir}/repo\""),
            format!("git.rebase \"{dir}/repo\" action: continue"),
        ]);
    }
    let mut checked = 0;
    for program in &refused {
        let report = engine.run(&Request::program(program)).report;
        let error = report
            .error
            .unwrap_or_else(|| panic!("{program} was not refused"));
        let offered: Vec<String> = error
            .fix
            .iter()
            .cloned()
            .chain(error.candidates.iter().map(|c| c.program.clone()))
            .collect();
        assert!(!offered.is_empty(), "{program}: {error:?}");
        for hint in offered {
            let mut request = Request::program(&hint);
            request.options.preview = Some(true);
            assert!(
                !hint.contains("\"<"),
                "{program} offered {hint}, which names a placeholder"
            );
            let answer = engine.run(&request).report;
            if let Some(failure) = answer.error {
                assert!(
                    !FORM_ERRORS.contains(&failure.code()),
                    "{program} offered {hint}, which is refused for its form: {failure:?}"
                );
                panic!("{program} offered {hint}, which does not run: {failure:?}");
            }
            checked += 1;
        }
    }
    assert!(checked >= refused.len());
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
