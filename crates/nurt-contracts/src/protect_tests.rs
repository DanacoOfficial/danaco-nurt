// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-contracts/src/protect_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (protect_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

fn problem(os: Option<Os>, home: Option<&str>, path: &str) -> Option<&'static str> {
    let facts = Facts {
        os,
        home,
        state_dir: Some("/data/state/nurt"),
    };
    protection(&facts, path).map(|found| found.problem)
}

#[test]
fn trash_names_are_recognised_regardless_of_case() {
    for name in [
        ".nurt",
        ".nurt.trash",
        "nurt.trash",
        "NURT.TRASH",
        ".nurt-rescue",
    ] {
        assert!(is_trash_name(name), "{name}");
    }
    for name in ["", "nurt", "trash", ".nurt.trashed", "src"] {
        assert!(!is_trash_name(name), "{name}");
    }
}

#[test]
fn roots_of_every_system_are_protected() {
    for path in ["/", "//", "/.", "/etc/..", "C:/", "C:\\", "d:", "D:\\."] {
        assert_eq!(problem(None, None, path), Some("root"), "{path}");
    }
}

#[test]
fn unix_system_directories_and_their_container_children() {
    for path in [
        "/bin",
        "/boot",
        "/dev",
        "/etc",
        "/lib",
        "/lib32",
        "/lib64",
        "/libx32",
        "/opt",
        "/proc",
        "/run",
        "/sbin",
        "/srv",
        "/sys",
        "/usr",
        "/var",
        "/mnt",
        "/media",
        "/snap",
        "/home",
        "/etc/",
        "/etc/.",
        "/usr/../etc",
        "/usr/lib",
        "/var/lib",
        "/mnt/disk",
        "/snap/core",
    ] {
        assert_eq!(
            problem(Some(Os::Linux), None, path),
            Some("system_path"),
            "{path}"
        );
    }
    for path in ["/root", "/root/", "/home/alice"] {
        assert_eq!(problem(Some(Os::Linux), None, path), Some("home"), "{path}");
    }
    for path in [
        "/etc/hosts",
        "/etc/ssh/sshd_config",
        "/opt/app",
        "/srv/site",
        "/usr/lib/x/y",
        "/home/alice/notes.txt",
        "/data/etc",
        "/ETC",
        "/root/notes.txt",
    ] {
        assert_eq!(problem(Some(Os::Linux), None, path), None, "{path}");
    }
}

#[test]
fn macos_lists() {
    for path in [
        "/System",
        "/Library",
        "/Applications",
        "/private",
        "/Volumes",
        "/library/caches",
        "/Volumes/Disk",
        "/Users",
    ] {
        assert_eq!(
            problem(Some(Os::Macos), None, path),
            Some("system_path"),
            "{path}"
        );
    }
    assert_eq!(problem(Some(Os::Macos), None, "/Users/alice"), Some("home"));
    assert_eq!(
        problem(Some(Os::Macos), None, "/Applications/App.app"),
        None
    );
}

#[test]
fn windows_lists() {
    for path in [
        "C:/Windows",
        "c:\\windows\\System32",
        "C:/Program Files",
        "C:/Program Files (x86)",
        "C:/ProgramData",
        "C:/Users",
    ] {
        assert_eq!(
            problem(Some(Os::Windows), None, path),
            Some("system_path"),
            "{path}"
        );
    }
    assert_eq!(
        problem(Some(Os::Windows), None, "C:/Users/alice"),
        Some("home")
    );
    assert_eq!(
        problem(Some(Os::Windows), None, "C:/Windows/notepad.exe/x"),
        None
    );
    assert_eq!(
        problem(Some(Os::Windows), None, "C:/Program Files/App"),
        None
    );
    assert_eq!(problem(Some(Os::Windows), None, "D:/Windows"), None);
    assert_eq!(problem(Some(Os::Windows), None, "/etc"), None);
}

#[test]
fn the_home_directory_and_its_parents_are_protected_but_not_what_is_in_it() {
    let home = Some("/data/accounts/alice");
    for path in [
        "/data/accounts/alice",
        "/data/accounts",
        "/data",
        "/data/accounts/alice/",
    ] {
        assert_eq!(problem(Some(Os::Linux), home, path), Some("home"), "{path}");
    }
    for path in [
        "/data/accounts/alice/notes.txt",
        "/data/accounts/bob",
        "/data/other",
    ] {
        assert_eq!(problem(Some(Os::Linux), home, path), None, "{path}");
    }
}

#[test]
fn the_journal_is_protected_wherever_it_lies() {
    for path in [
        "/data/state/nurt",
        "/data/state",
        "/data/state/nurt/x",
        "/work/project/nurt.log",
        "/work/project/.nurt-rescue/x",
    ] {
        assert_eq!(
            problem(Some(Os::Linux), None, path),
            Some("journal"),
            "{path}"
        );
    }
}

#[test]
fn the_error_names_the_path_and_the_check_and_offers_no_fix() {
    let error = protection(&Facts::default(), "/etc").unwrap().error("/etc");
    assert_eq!(error.code(), ErrorCode::InvalidValue);
    assert_eq!(error.problem.as_deref(), Some("system_path"));
    assert_eq!(error.found.as_deref(), Some("/etc"));
    assert!(error.fix.is_empty());
    assert!(error.next_steps.is_empty());
    assert!(error.message.contains("`/etc`"));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
