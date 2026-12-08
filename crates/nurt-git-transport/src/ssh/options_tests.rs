// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-git-transport/src/ssh/options_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (options_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

fn env_of(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<OsString> + use<> {
    let pairs: Vec<(String, String)> = pairs
        .iter()
        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
        .collect();
    move |name| {
        pairs
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| OsString::from(value))
    }
}

#[test]
fn linux_defaults_follow_xdg_and_etc() {
    let sock = nurt_testkit::paths::abs("/run/user/1000/agent.sock");
    let config_home = nurt_testkit::paths::abs("/home/user/.cfg");
    let env = env_of(&[
        ("SSH_AUTH_SOCK", sock.as_str()),
        ("XDG_CONFIG_HOME", config_home.as_str()),
        ("GIT_SSH_COMMAND", "ssh -i key"),
        ("GIT_SSH", ""),
    ]);
    let options = SshOptions::for_host(
        nurt_testkit::paths::abs("/home/user").as_str().into(),
        "user".into(),
        "box".into(),
        Os::Linux,
        &env,
    );
    assert_eq!(
        options.auth_sock,
        Some(nurt_testkit::paths::abs_path("/run/user/1000/agent.sock"))
    );
    assert_eq!(
        options.nurt_known_hosts,
        Some(nurt_testkit::paths::abs_path(
            "/home/user/.cfg/nurt/known_hosts"
        ))
    );
    assert_eq!(options.system_dir, Some(PathBuf::from("/etc/ssh")));
    assert_eq!(
        options.user_config,
        Some(nurt_testkit::paths::abs_path("/home/user/.ssh/config"))
    );
    assert_eq!(options.ignored_ssh_command, ["GIT_SSH_COMMAND"]);
    assert_eq!(options.connect_timeout, DEFAULT_CONNECT_TIMEOUT);
}

#[test]
fn macos_and_windows_use_their_directories() {
    let options = SshOptions::for_host(
        "/Users/user".into(),
        "user".into(),
        String::new(),
        Os::Macos,
        &|_| None,
    );
    assert_eq!(
        options.nurt_known_hosts,
        Some(PathBuf::from(
            "/Users/user/Library/Application Support/Nurt/known_hosts"
        ))
    );
    let env = env_of(&[
        ("APPDATA", "C:/Users/user/AppData/Roaming"),
        ("PROGRAMDATA", "D:/Data"),
    ]);
    let options = SshOptions::for_host(
        "C:/Users/user".into(),
        "user".into(),
        String::new(),
        Os::Windows,
        &env,
    );
    assert_eq!(
        options.nurt_known_hosts,
        Some(PathBuf::from(
            "C:/Users/user/AppData/Roaming/Nurt/known_hosts"
        ))
    );
    assert_eq!(options.system_dir, Some(PathBuf::from("D:/Data/ssh")));
}

#[test]
fn relative_xdg_directory_is_ignored() {
    let env = env_of(&[("XDG_CONFIG_HOME", "relative")]);
    let options = SshOptions::for_host(
        "/home/user".into(),
        "user".into(),
        String::new(),
        Os::Linux,
        &env,
    );
    assert_eq!(
        options.nurt_known_hosts,
        Some(PathBuf::from("/home/user/.config/nurt/known_hosts"))
    );
}

#[test]
fn git_config_sets_policy_keys_and_timeout() {
    let mut options = SshOptions::new("/home/user", "user");
    let mut git = GitConfig::default();
    git.ssh.known_hosts = KnownHosts::AcceptNew;
    git.ssh.identity_files = vec!["~/.ssh/deploy".into(), "/keys/ci".into()];
    options.apply_git_config(&git);
    assert_eq!(options.known_hosts, KnownHosts::AcceptNew);
    assert_eq!(
        options.identity_files,
        [
            PathBuf::from("/home/user/.ssh/deploy"),
            PathBuf::from("/keys/ci")
        ]
    );
    assert_eq!(options.timeout, Some(git.network.timeout.as_std()));
}

#[test]
fn every_notice_has_its_report_code() {
    let entry = SshNotice::SshCommandIgnored {
        source: "GIT_SSH".into(),
    }
    .notable();
    assert_eq!(entry.code, Notable::SshCommandIgnored);
    assert!(entry.detail.unwrap().contains("GIT_SSH"));

    let entry = SshNotice::MatchExecIgnored {
        file: PathBuf::from("/home/user/.ssh/config"),
        line: 4,
    }
    .notable();
    assert_eq!(entry.code, Notable::MatchExecIgnored);
    assert_eq!(entry.path.as_deref(), Some("/home/user/.ssh/config"));
    assert!(entry.detail.unwrap().starts_with("line 4:"));

    let entry = SshNotice::HostKeyUnverified {
        host: "git.example.com".into(),
        fingerprint: "SHA256:x".into(),
    }
    .notable();
    assert_eq!(entry.code, Notable::HostKeyUnverified);
    assert_eq!(
        entry.severity,
        Notable::HostKeyUnverified.default_severity()
    );
    assert!(entry.detail.unwrap().contains("SHA256:x"));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
