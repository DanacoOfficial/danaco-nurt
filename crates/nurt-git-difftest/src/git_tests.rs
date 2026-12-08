// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-git-difftest/src/git_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (git_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

#[test]
fn parses_release_and_vendor_versions() {
    let plain = GitVersion::parse("git version 2.53.0\n").unwrap();
    assert_eq!(plain.to_string(), "2.53.0");
    let windows = GitVersion::parse("git version 2.45.1.windows.1").unwrap();
    assert_eq!((windows.major, windows.minor, windows.patch), (2, 45, 1));
    let apple = GitVersion::parse("git version 2.39.3 (Apple Git-146)").unwrap();
    assert!(apple < MINIMUM_VERSION);
    let short = GitVersion::parse("git version 3.0").unwrap();
    assert_eq!(short.patch, 0);
    assert!(GitVersion::parse("hub version 2.14").is_none());
}

#[test]
fn environment_fixes_identity_dates_and_configuration() {
    let home = Path::new("/h");
    let env = GitEnv::new(home, ScenarioClock::default());
    assert_eq!(
        env.get("GIT_AUTHOR_DATE"),
        Some(OsStr::new("@1767268800 +0000"))
    );
    assert_eq!(env.get("GIT_CONFIG_NOSYSTEM"), Some(OsStr::new("1")));
    assert_eq!(env.get("HOME"), Some(home.as_os_str()));
    let later = env.with_clock(ScenarioClock::default().advanced(60));
    assert_eq!(
        later.get("GIT_COMMITTER_DATE"),
        Some(OsStr::new("@1767268860 +0000"))
    );
    assert_eq!(later.vars().len(), env.vars().len());
    let extended = env.with_var("GIT_OPTIONAL_LOCKS", "0");
    assert_eq!(extended.vars().len(), env.vars().len() + 1);
}

#[test]
fn environment_pins_locale_zone_home_and_configuration_files() {
    let home = Path::new("/case/home");
    let env = GitEnv::new(home, ScenarioClock::default());
    for (name, value) in [
        ("LC_ALL", "C"),
        ("LANG", "C"),
        ("TZ", "UTC"),
        ("GIT_CONFIG_NOSYSTEM", "1"),
        ("GIT_ATTR_NOSYSTEM", "1"),
        ("GIT_TERMINAL_PROMPT", "0"),
    ] {
        assert_eq!(env.get(name), Some(OsStr::new(value)), "{name}");
    }
    assert_eq!(
        env.get("GIT_CONFIG_GLOBAL"),
        Some(home.join(".gitconfig").as_os_str())
    );
    assert_eq!(
        env.get("XDG_CONFIG_HOME"),
        Some(home.join(".config").as_os_str())
    );
    let names: Vec<&str> = env.vars().iter().map(|(name, _)| name.as_str()).collect();
    let unique: std::collections::BTreeSet<&str> = names.iter().copied().collect();
    assert_eq!(names.len(), unique.len());
    for name in names {
        assert!(
            name == "PATH" || !name.starts_with("GIT_CONFIG_KEY"),
            "{name}"
        );
    }
}

#[cfg(unix)]
#[test]
fn environment_stops_the_repository_search_at_the_case_directory() {
    let env = GitEnv::new(Path::new("/case/home"), ScenarioClock::default());
    assert_eq!(
        env.get("GIT_CEILING_DIRECTORIES"),
        Some(OsStr::new("/case"))
    );
}

#[test]
fn a_variable_set_twice_keeps_one_entry() {
    let env = GitEnv::new(Path::new("/h"), ScenarioClock::default());
    let again = env.with_var("TZ", "Europe/Warsaw").with_var("TZ", "UTC");
    assert_eq!(again.get("TZ"), Some(OsStr::new("UTC")));
    assert_eq!(again.vars().len(), env.vars().len());
}

#[test]
fn joins_arguments_for_messages() {
    assert_eq!(join_args(&["commit", "-m", "x"]), "commit -m x");
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
