// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-exec::facts
// Responsibility:   Facts about the running program that expressions read: process identifiers, host name, elapsed time and environment variables.
// Dependencies:     nurt_contracts, nurt_types
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Facts about the running program that expressions read: process
//! identifiers, host name, elapsed time and environment variables.
//!
//! The host name and the environment variables come from the
//! [`Host`] of the execution and the elapsed time from its [`Clock`], so a
//! test that substitutes them gets reproducible values. The identifier of
//! the parent process is read from `/proc` on Linux and is not known on other
//! hosts.

use std::sync::Arc;
use std::time::Duration;

use nurt_contracts::env::{Clock, Host};
use nurt_types::RunFacts;

/// Facts of one execution.
pub(crate) struct ExecFacts {
    host: Arc<dyn Host>,
    clock: Arc<dyn Clock>,
    started: Duration,
}

impl ExecFacts {
    /// Facts of an execution that starts now by `clock`.
    pub(crate) fn start(host: Arc<dyn Host>, clock: Arc<dyn Clock>) -> Self {
        let started = clock.monotonic();
        Self {
            host,
            clock,
            started,
        }
    }
}

impl RunFacts for ExecFacts {
    /// Returns the identifier of the process.
    fn process_id(&self) -> i64 {
        i64::from(std::process::id())
    }

    /// Returns the identifier of the parent process.
    fn parent_process_id(&self) -> Option<i64> {
        parent_of_this_process()
    }

    /// Returns the name of the host.
    fn hostname(&self) -> String {
        self.host.info().hostname.clone()
    }

    /// Returns the time that has passed since the start of the run.
    fn elapsed(&self) -> Duration {
        self.clock.monotonic().saturating_sub(self.started)
    }

    /// Returns the value of the environment variable, if it is set.
    fn variable(&self, name: &str) -> Option<String> {
        self.host
            .env_var(name)
            .and_then(|value| value.into_string().ok())
    }
}

/// Parent of this process from `/proc/self/stat`, whose fourth field after
/// the name in parentheses is the identifier of the parent.
#[cfg(target_os = "linux")]
fn parent_of_this_process() -> Option<i64> {
    let stat = std::fs::read_to_string("/proc/self/stat").ok()?;
    let after_name = stat.get(stat.rfind(')')? + 1..)?;
    after_name.split_whitespace().nth(1)?.parse().ok()
}

/// Returns no parent, because the platform does not report it.
#[cfg(not(target_os = "linux"))]
fn parent_of_this_process() -> Option<i64> {
    None
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::time::Duration;

    use nurt_contracts::env::{Host, HostInfo, Os, PathStyle};
    use nurt_testkit::clock::VirtualClock;
    use nurt_types::RunFacts;

    use super::ExecFacts;

    struct FakeHost(HostInfo);

    impl Host for FakeHost {
        /// Returns the description of the fake host.
        fn info(&self) -> &HostInfo {
            &self.0
        }

        /// Returns the value of the variable in the fake environment.
        fn env_var(&self, name: &str) -> Option<OsString> {
            (name == "CI").then(|| OsString::from("1"))
        }

        /// Returns the variables of the fake environment.
        fn env_vars(&self) -> Vec<(OsString, OsString)> {
            vec![(OsString::from("CI"), OsString::from("1"))]
        }
    }

    /// Creates the fake host for the tests.
    fn host() -> Arc<dyn Host> {
        Arc::new(FakeHost(HostInfo {
            os: Os::Linux,
            os_version: "6.8.0".to_owned(),
            architecture: "x86_64".to_owned(),
            hostname: "build-1".to_owned(),
            user: "ci".to_owned(),
            home: PathBuf::from("/srv/ci"),
            temp: PathBuf::from("/tmp"),
            path_style: PathStyle::Posix,
            timezone: "UTC".to_owned(),
            locale: None,
            cpus: 2,
        }))
    }

    /// Covers the case: the facts come from the host and the clock.
    #[test]
    fn the_facts_come_from_the_host_and_the_clock() {
        let clock = Arc::new(VirtualClock::new());
        let facts = ExecFacts::start(host(), clock.clone());
        assert_eq!(facts.hostname(), "build-1");
        assert_eq!(facts.variable("CI").as_deref(), Some("1"));
        assert_eq!(facts.variable("MISSING"), None);
        assert_eq!(facts.process_id(), i64::from(std::process::id()));
        assert_eq!(facts.elapsed(), Duration::ZERO);
        clock.advance(Duration::from_secs(3));
        assert_eq!(facts.elapsed(), Duration::from_secs(3));
    }

    /// Covers the case: the parent of this process is known on linux.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_parent_of_this_process_is_known_on_linux() {
        let facts = ExecFacts::start(host(), Arc::new(VirtualClock::new()));
        assert!(facts.parent_process_id().is_some_and(|parent| parent > 0));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
