// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-exec/src/env_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (env_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use nurt_testkit::clock::VirtualClock;
use nurt_testkit::host::TestHost;
use nurt_testkit::journal::NoopJournal;
use nurt_testkit::vfs::VirtualFs;

use super::*;

fn env() -> ExecEnv {
    let clock = Arc::new(VirtualClock::new());
    let fs = Arc::new(VirtualFs::new(clock.clone()));
    ExecEnv::new(
        Arc::new(Registry::load_embedded().unwrap()),
        fs.clone(),
        Arc::new(NoopJournal::new(fs)),
        clock,
        Arc::new(TestHost::linux()),
    )
}

#[test]
fn timeout_falls_back_to_the_request_option_and_the_default() {
    let default = env().resolved_timeout().unwrap();
    assert_eq!(default, Some(Duration::from_secs(120)));
    let options = RequestOptions {
        timeout: Some("2s".to_owned()),
        ..RequestOptions::default()
    };
    let env = env().with_options(Arc::new(options));
    assert_eq!(
        env.resolved_timeout().unwrap(),
        Some(Duration::from_secs(2))
    );
}

#[test]
fn malformed_timeout_is_an_invalid_value() {
    let options = RequestOptions {
        timeout: Some("soon".to_owned()),
        ..RequestOptions::default()
    };
    let error = env()
        .with_options(Arc::new(options))
        .resolved_timeout()
        .err()
        .unwrap();
    assert_eq!(error.code(), ErrorCode::InvalidValue);
    assert_eq!(error.stage(), Some(Stage::Bind));
}

#[test]
fn timeout_of_the_environment_wins_over_the_request_option() {
    let options = RequestOptions {
        timeout: Some("soon".to_owned()),
        ..RequestOptions::default()
    };
    let env = env()
        .with_options(Arc::new(options))
        .with_timeout(Duration::from_secs(5));
    assert_eq!(
        env.resolved_timeout().unwrap(),
        Some(Duration::from_secs(5))
    );
}

#[test]
fn zero_threads_are_raised_to_one() {
    let mut config = Config::default();
    config.limits.threads = Some(0);
    let env = env().with_config(Arc::new(config));
    assert_eq!(env.limits().threads, 1);
}

#[test]
fn open_threads_default_to_the_cores_of_the_host() {
    assert_eq!(env().limits().threads, 4);
}

#[test]
fn preview_follows_the_request_option() {
    assert!(!env().preview());
    let options = RequestOptions {
        preview: Some(true),
        ..RequestOptions::default()
    };
    assert!(env().with_options(Arc::new(options)).preview());
}

#[test]
fn limits_follow_the_configuration() {
    let mut config = Config::default();
    config.limits.max_records = 7;
    config.limits.threads = Some(4);
    let env = env()
        .with_config(Arc::new(config))
        .with_seed(3)
        .with_ast_hash("sha256:00")
        .with_state_dir(PathBuf::from("/state"));
    let limits = env.limits();
    assert_eq!(limits.max_records, 7);
    assert_eq!(limits.threads, 4);
    assert!(!env.preview());
    assert!(format!("{env:?}").contains("sha256:00"));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
