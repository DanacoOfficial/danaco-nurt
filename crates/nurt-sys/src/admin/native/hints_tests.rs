// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-sys/src/admin/native/hints_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (hints_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

const DEBIAN: &str = "PRETTY_NAME=\"Debian GNU/Linux 13 (trixie)\"\nID=debian\nVERSION_ID=\"13\"\n";
const MINT: &str = "ID=linuxmint\nID_LIKE=\"ubuntu debian\"\n";
const ROCKY: &str = "ID=\"rocky\"\nID_LIKE=\"rhel centos fedora\"\n";
const ALPINE: &str = "ID=alpine\n";
const UNKNOWN: &str = "ID=plan9\n";

#[test]
fn the_family_follows_id_then_id_like() {
    assert_eq!(family_of(DEBIAN), Some(Family::Apt));
    assert_eq!(family_of(MINT), Some(Family::Apt));
    assert_eq!(family_of(ROCKY), Some(Family::Dnf));
    assert_eq!(family_of(ALPINE), Some(Family::Apk));
    assert_eq!(
        family_of("ID=archarm\nID_LIKE=arch\n"),
        Some(Family::Pacman)
    );
    assert_eq!(family_of(UNKNOWN), None);
    assert_eq!(family_of(""), None);
}

#[test]
fn a_known_family_gets_the_program_that_installs_the_package() {
    assert_eq!(
        install_fix("useradd", Some(DEBIAN)).as_deref(),
        Some("package.install \"passwd\" manager: apt")
    );
    assert_eq!(
        install_fix("useradd", Some(ROCKY)).as_deref(),
        Some("package.install \"shadow-utils\" manager: dnf")
    );
    assert_eq!(
        install_fix("ip", Some(DEBIAN)).as_deref(),
        Some("package.install \"iproute2\" manager: apt")
    );
}

#[test]
fn alpine_gets_the_command_line_of_apk() {
    let fix = install_fix("parted", Some(ALPINE)).expect("a fix");
    assert_eq!(fix, "install the package `parted`: apk add parted");
}

#[test]
fn an_unknown_family_lists_every_manager() {
    let fix = install_fix("mkfs.xfs", Some(UNKNOWN)).expect("a fix");
    assert!(fix.contains("apt-get install xfsprogs"), "{fix}");
    assert!(fix.contains("dnf install xfsprogs"), "{fix}");
    assert!(fix.contains("apk add xfsprogs"), "{fix}");
    let without = install_fix("mkfs.xfs", None).expect("a fix");
    assert_eq!(fix, without);
}

#[test]
fn a_program_outside_the_table_has_no_fix() {
    assert_eq!(install_fix("launchctl", Some(DEBIAN)), None);
    assert_eq!(packages("tzutil"), None);
}

#[test]
fn every_program_has_a_package_in_every_column() {
    for (programs, packages) in TABLE {
        assert!(!programs.is_empty());
        assert!(packages.iter().all(|package| !package.is_empty()));
    }
}

#[test]
fn the_error_names_the_program_and_carries_the_fix() {
    let error = missing_program("groupadd", Some(DEBIAN));
    assert_eq!(error.code(), ErrorCode::ExternalMissing);
    assert!(error.data().message.contains("`groupadd` is not installed"));
    assert_eq!(
        error.data().fix,
        vec!["package.install \"passwd\" manager: apt".to_owned()]
    );
    assert!(is_missing(&error));
    assert!(is_missing(&Error::new(ErrorCode::ProgramNotFound, "x")));
    assert!(!is_missing(&Error::new(ErrorCode::StageFailed, "x")));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
