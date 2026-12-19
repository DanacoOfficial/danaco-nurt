// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sandbox::linux
// Responsibility:   Readings of a Linux host for the probe: switches of the kernel, file systems and programs.
// Dependencies:     rustix
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-19
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Readings of a Linux host for the probe.
//!
//! Every reading comes from a file of `/proc` or from the search path; a
//! file that cannot be read gives `None` or `false`, and the probe names the
//! feature as missing rather than failing.

use std::path::Path;

use crate::probe::{Facts, NESTED_VARIABLE};

/// Directory of the switches of the kernel.
const SYSCTL: &str = "/proc/sys";

/// List of the file systems of the kernel.
const FILESYSTEMS: &str = "/proc/filesystems";

/// Reads a number from a file of `/proc/sys`.
fn number(relative: &str) -> Option<u64> {
    std::fs::read_to_string(Path::new(SYSCTL).join(relative))
        .ok()?
        .trim()
        .parse()
        .ok()
}

/// Whether `/proc/filesystems` lists the file system `name`.
fn has_filesystem(name: &str) -> bool {
    std::fs::read_to_string(FILESYSTEMS).is_ok_and(|text| {
        text.lines()
            .any(|line| line.split_whitespace().last() == Some(name))
    })
}

/// Whether the kernel offers notifications of system calls to a supervisor.
fn has_seccomp_notify() -> bool {
    std::fs::read_to_string(Path::new(SYSCTL).join("kernel/seccomp/actions_avail"))
        .is_ok_and(|text| text.split_whitespace().any(|action| action == "user_notif"))
}

/// Path of the first program of `names` in the directories of `path`.
fn find_program(path: Option<&str>, names: &[&str]) -> Option<String> {
    let path = path?;
    names.iter().find_map(|name| {
        std::env::split_paths(path)
            .map(|dir| dir.join(name))
            .find(|candidate| candidate.is_file())
            .map(|found| found.to_string_lossy().into_owned())
    })
}

/// Reads the facts of the host; `env` reads the variables of the call.
pub(crate) fn gather(env: &dyn Fn(&str) -> Option<String>) -> Facts {
    let path = env("PATH");
    Facts {
        os: "linux".to_owned(),
        kernel: rustix::system::uname()
            .release()
            .to_string_lossy()
            .into_owned(),
        administrator: rustix::process::geteuid().is_root(),
        userns_clone: number("kernel/unprivileged_userns_clone"),
        max_user_namespaces: number("user/max_user_namespaces"),
        apparmor_restrict: number("kernel/apparmor_restrict_unprivileged_userns"),
        overlay: has_filesystem("overlay"),
        seccomp_notify: has_seccomp_notify(),
        fuse_overlayfs: find_program(path.as_deref(), &["fuse-overlayfs"]),
        fusermount: find_program(path.as_deref(), &["fusermount3", "fusermount"]),
        nested: env(NESTED_VARIABLE).is_some(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: the readings of this host are consistent.
    #[test]
    fn the_readings_of_the_host_are_consistent() {
        let facts = gather(&|name| std::env::var(name).ok());
        assert_eq!(facts.os, "linux");
        assert!(
            crate::probe::kernel_version(&facts.kernel).is_some(),
            "{}",
            facts.kernel
        );
    }

    /// Covers the case: programs are found in the search path in the order of the names.
    #[test]
    fn programs_are_found_in_the_order_of_the_names() {
        let dir = std::env::temp_dir().join(format!("nurt-sandbox-path-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("fusermount"), b"").unwrap();
        let path = dir.to_string_lossy().into_owned();
        let found = find_program(Some(&path), &["fusermount3", "fusermount"]);
        assert_eq!(
            found.as_deref(),
            Some(dir.join("fusermount").to_string_lossy().as_ref())
        );
        assert_eq!(find_program(Some(&path), &["fuse-overlayfs"]), None);
        assert_eq!(find_program(None, &["fusermount"]), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Covers the case: a call inside a layer is recognised by its variable.
    #[test]
    fn a_call_inside_a_layer_is_recognised() {
        let facts = gather(&|name| (name == NESTED_VARIABLE).then(|| "sb1".to_owned()));
        assert!(facts.nested);
        assert_eq!(facts.fuse_overlayfs, None, "no search path, no program");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
