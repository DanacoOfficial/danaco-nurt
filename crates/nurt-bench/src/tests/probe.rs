// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-bench/src/tests/probe.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (probe).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

fn probe(kind: &str) -> Probe {
    Probe {
        id: "p".into(),
        kind: kind.into(),
        argv: Vec::new(),
        pattern: None,
        key: None,
        value: None,
        path: None,
        name: None,
    }
}

#[test]
fn normalizes_output() {
    assert_eq!(normalize_stdout(b"a\r\nb  \n\n"), "a\nb");
    assert_eq!(quote_pwsh("it's"), "'it''s'");
}

#[cfg(unix)]
#[test]
fn runs_command_probes_in_the_task_root() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("f.txt"), "content\r\n").unwrap();
    let mut cat = probe("command");
    cat.argv = vec!["cat".into(), "f.txt".into()];
    let result = collect(&cat, root.path(), &[], HostOs::Linux).unwrap();
    assert_eq!(result, json!({"exit": 0, "stdout": "content"}));
    let empty = collect(&probe("command"), root.path(), &[], HostOs::Linux).unwrap();
    assert!(empty.get("error").is_some());
    let mut missing = probe("command");
    missing.argv = vec!["nurt-bench-no-such-program".into()];
    let result = collect(&missing, root.path(), &[], HostOs::Linux).unwrap();
    assert!(result.get("error").is_some());
}

#[cfg(target_os = "linux")]
#[test]
fn counts_processes_by_command_line() {
    let root = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let home_text = home.path().display().to_string();
    let sleep = |directory: &Path, home: Option<&str>| {
        let mut command = std::process::Command::new("sleep");
        command.arg("7.25").current_dir(directory);
        if let Some(home) = home {
            command.env("HOME", home);
        }
        command.spawn().unwrap()
    };
    let mut own = sleep(root.path(), None);
    let mut foreign = sleep(elsewhere.path(), None);
    let mut by_home = sleep(elsewhere.path(), Some(&home_text));
    let mut by_line = probe("process");
    by_line.pattern = Some("sleep 7.25".into());
    let env = [("HOME".to_owned(), home_text.clone())];
    // A process just spawned shows its command line only after its exec;
    // under load that takes a while, so the test waits until all three
    // processes show it or ten seconds pass.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let shown = || {
        std::fs::read_dir("/proc")
            .unwrap()
            .filter_map(Result::ok)
            .filter_map(|entry| std::fs::read(entry.path().join("cmdline")).ok())
            .filter(|line| line.as_slice() == b"sleep\x007.25\x00")
            .count()
    };
    while shown() < 3 && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let counted = collect(&by_line, root.path(), &env, HostOs::Linux).unwrap();
    let without_home = collect(&by_line, root.path(), &[], HostOs::Linux).unwrap();
    for child in [&mut own, &mut foreign, &mut by_home] {
        child.kill().unwrap();
        child.wait().unwrap();
    }
    // The process in the root and the one with the home of the run; the
    // process of another directory and another home is not counted.
    assert_eq!(counted["count"], 2);
    assert_eq!(without_home["count"], 1);
}

#[test]
fn rows_of_a_process_listing_are_parsed_and_filtered_to_the_run() {
    let listing = "  100 1 /sbin/launchd\n 200 100 bench --run\n 300 200 sleep 99\n\
                       400 300 sleep 98\n 500 1 sleep 97\n 600 1 sleep /tmp/run-1/x\n\
                       700 1 sleep /home/run-1/y\n 800 200 ps -A -o pid=,ppid=,command=\n\
                       not a row\n 900 1\n";
    let rows = parse_rows(listing);
    assert_eq!(rows.len(), 9);
    assert_eq!(rows[2].command, "sleep 99");
    let own = 200;
    let selected = select_run_rows(&rows, own, Path::new("/tmp/run-1"), Some("/home/run-1"));
    assert_eq!(
        selected,
        vec![
            "sleep 99",
            "sleep 98",
            "sleep /tmp/run-1/x",
            "sleep /home/run-1/y"
        ]
    );
    let without_home = select_run_rows(&rows, own, Path::new("/tmp/run-1"), None);
    assert_eq!(without_home.len(), 3);
}

#[test]
fn columns_padded_with_several_spaces_are_parsed() {
    let rows = parse_rows("  501     1 /usr/bin/foo --bar\n12345   501 sleep 99\n");
    assert_eq!(
        rows,
        vec![
            ProcessRow {
                pid: 501,
                ppid: 1,
                command: "/usr/bin/foo --bar".to_owned()
            },
            ProcessRow {
                pid: 12345,
                ppid: 501,
                command: "sleep 99".to_owned()
            },
        ]
    );
}

#[test]
fn a_cyclic_listing_does_not_hang_the_selection() {
    let rows = parse_rows("10 20 a\n20 10 b\n30 30 c\n");
    assert!(select_run_rows(&rows, 1, Path::new("/x"), None).is_empty());
}

#[test]
fn a_process_probe_without_a_pattern_is_an_error() {
    let root = tempfile::tempdir().unwrap();
    for pattern in [None, Some(String::new())] {
        let mut by_line = probe("process");
        by_line.pattern = pattern;
        let result = collect(&by_line, root.path(), &[], HostOs::Linux).unwrap();
        assert!(result.get("error").is_some());
    }
}

#[cfg(unix)]
#[test]
fn a_command_probe_that_times_out_is_an_error() {
    let result = command_result(process::ProcessOutput {
        code: None,
        stdout: b"partial".to_vec(),
        stderr: Vec::new(),
        timed_out: true,
        duration: Duration::from_secs(30),
    });
    assert!(result["error"].as_str().unwrap().contains("did not finish"));
    assert!(result.get("stdout").is_none());
}

#[test]
fn windows_probes_do_not_apply_elsewhere() {
    let root = tempfile::tempdir().unwrap();
    for kind in ["registry", "scheduled_task", "unknown"] {
        let result = collect(&probe(kind), root.path(), &[], HostOs::Linux).unwrap();
        assert!(result.get("error").is_some(), "{kind}");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
