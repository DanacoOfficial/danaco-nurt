// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-npm::tests::offline_install
// Responsibility:   Installation, ci, run, pack and uninstall of a local tarball without a network.
// Dependencies:     nurt-npm, tempfile
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Installation from a local tarball: the package lands in `node_modules`,
//! its executable in `node_modules/.bin`, its `postinstall` script runs, the
//! lockfile records it, `ci` reproduces it and `uninstall` removes it.

#![cfg(unix)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests report a failure by panicking"
)]

use std::path::Path;

use nurt_npm::cli::Line;
use nurt_npm::commands::{Run, build_tarball};

fn run(project: &Path, cache: &Path, command: &str, args: &[&str]) -> Run {
    Run::new(Line {
        command: command.to_owned(),
        args: args.iter().map(|arg| (*arg).to_owned()).collect(),
        options: vec![
            ("prefix".to_owned(), project.display().to_string()),
            ("cache".to_owned(), cache.display().to_string()),
            (
                "userconfig".to_owned(),
                cache.join("npmrc").display().to_string(),
            ),
            ("loglevel".to_owned(), "silent".to_owned()),
            ("offline".to_owned(), "true".to_owned()),
        ],
        rest: Vec::new(),
    })
}

fn make_package(folder: &Path) -> std::path::PathBuf {
    let source = folder.join("source");
    std::fs::create_dir_all(source.join("bin")).unwrap();
    std::fs::write(
        source.join("package.json"),
        r#"{"name":"hello-tool","version":"1.4.0","bin":{"hello":"bin/hello.sh"},"scripts":{"postinstall":"echo installed > marker.txt"}}"#,
    )
    .unwrap();
    std::fs::write(source.join("bin/hello.sh"), "#!/bin/sh\necho hello\n").unwrap();
    let files = vec!["bin/hello.sh".to_owned(), "package.json".to_owned()];
    let data = build_tarball(&source, &files).unwrap();
    let tarball = folder.join("hello-tool-1.4.0.tgz");
    std::fs::write(&tarball, data).unwrap();
    tarball
}

#[test]
fn a_local_tarball_is_installed_reproduced_and_removed() {
    let folder = tempfile::tempdir().unwrap();
    let project = folder.path().join("app");
    let cache = folder.path().join("cache");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(
        project.join("package.json"),
        r#"{"name":"app","version":"1.0.0","scripts":{"greet":"hello > greeting.txt"}}"#,
    )
    .unwrap();
    let tarball = make_package(folder.path());
    let tarball = tarball.display().to_string();

    assert_eq!(run(&project, &cache, "install", &[&tarball]).install(), 0);
    let installed = project.join("node_modules/hello-tool");
    assert!(installed.join("package.json").is_file());
    assert!(installed.join("marker.txt").is_file());
    assert!(std::fs::symlink_metadata(project.join("node_modules/.bin/hello")).is_ok());
    let manifest = std::fs::read_to_string(project.join("package.json")).unwrap();
    assert!(manifest.contains("\"hello-tool\": \"file:"));
    let lock = std::fs::read_to_string(project.join("package-lock.json")).unwrap();
    assert!(lock.contains("\"lockfileVersion\": 3"));
    assert!(lock.contains("\"node_modules/hello-tool\""));

    assert_eq!(
        run(&project, &cache, "run-script", &[]).run_script(Some("greet"), &[]),
        0
    );
    let greeting = std::fs::read_to_string(project.join("greeting.txt")).unwrap();
    assert_eq!(greeting.trim(), "hello");

    std::fs::remove_dir_all(project.join("node_modules")).unwrap();
    assert_eq!(run(&project, &cache, "ci", &[]).ci(), 0);
    assert!(installed.join("package.json").is_file());

    assert_eq!(
        run(&project, &cache, "uninstall", &["hello-tool"]).uninstall(),
        0
    );
    assert!(!installed.exists());
    assert!(std::fs::symlink_metadata(project.join("node_modules/.bin/hello")).is_err());
}

#[test]
fn ci_refuses_a_lockfile_out_of_sync() {
    let folder = tempfile::tempdir().unwrap();
    let project = folder.path().join("app");
    let cache = folder.path().join("cache");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(
        project.join("package.json"),
        r#"{"name":"app","version":"1.0.0","dependencies":{"left-pad":"^1.3.0"}}"#,
    )
    .unwrap();
    std::fs::write(
        project.join("package-lock.json"),
        r#"{"name":"app","version":"1.0.0","lockfileVersion":3,"packages":{"":{"name":"app","version":"1.0.0"}}}"#,
    )
    .unwrap();
    assert_eq!(run(&project, &cache, "ci", &[]).ci(), 1);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
