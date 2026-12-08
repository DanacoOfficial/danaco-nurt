// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sys::admin::native::hints
// Responsibility:   The error of a system program that is not installed, with the correction that installs it.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The error of a system program that is not installed, with the correction
//! that installs it.
//!
//! The administration commands keep system programs for accounts, groups,
//! partitions, file systems, firewalls and package managers, and for every
//! operation whose native interface is not available. A program that is
//! missing ends the command with `E_EXTERNAL_MISSING`; the `fix` of the error
//! names the package that holds the program. When `/etc/os-release` names the
//! family of the distribution the fix is the program `package.install` for
//! that family, otherwise it lists the packages of every family.

use nurt_contracts::error::{Error, ErrorCode};

/// Package managers that have packages for the programs of the table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Family {
    /// Debian, Ubuntu and derivatives.
    Apt,
    /// Fedora, Red Hat Enterprise Linux and derivatives.
    Dnf,
    /// Arch Linux and derivatives.
    Pacman,
    /// openSUSE and SUSE Linux Enterprise.
    Zypper,
    /// Alpine Linux.
    Apk,
}

impl Family {
    /// Position in the rows of [`TABLE`].
    const fn column(self) -> usize {
        match self {
            Self::Apt => 0,
            Self::Dnf => 1,
            Self::Pacman => 2,
            Self::Zypper => 3,
            Self::Apk => 4,
        }
    }

    /// Value of the parameter `manager` of `package.install`; `None` for a
    /// manager that the command does not drive.
    const fn manager(self) -> Option<&'static str> {
        match self {
            Self::Apt => Some("apt"),
            Self::Dnf => Some("dnf"),
            Self::Pacman => Some("pacman"),
            Self::Zypper => Some("zypper"),
            Self::Apk => None,
        }
    }

    /// Command line of the manager that installs `package`.
    fn command_line(self, package: &str) -> String {
        match self {
            Self::Apt => format!("apt-get install {package}"),
            Self::Dnf => format!("dnf install {package}"),
            Self::Pacman => format!("pacman -S {package}"),
            Self::Zypper => format!("zypper install {package}"),
            Self::Apk => format!("apk add {package}"),
        }
    }
}

/// One row: the programs and the packages that hold them for apt, dnf,
/// pacman, zypper and apk, in this order.
type Row = (&'static [&'static str], [&'static str; 5]);

/// Programs of the administration commands and their packages.
const TABLE: &[Row] = &[
    (
        &[
            "useradd", "usermod", "userdel", "groupadd", "groupdel", "groupmod", "gpasswd",
            "chpasswd", "passwd",
        ],
        ["passwd", "shadow-utils", "shadow", "shadow", "shadow"],
    ),
    (
        &["parted"],
        ["parted", "parted", "parted", "parted", "parted"],
    ),
    (
        &["mkfs.ext2", "mkfs.ext3", "mkfs.ext4", "e2fsck", "resize2fs"],
        [
            "e2fsprogs",
            "e2fsprogs",
            "e2fsprogs",
            "e2fsprogs",
            "e2fsprogs",
        ],
    ),
    (
        &["mkfs.xfs"],
        ["xfsprogs", "xfsprogs", "xfsprogs", "xfsprogs", "xfsprogs"],
    ),
    (
        &["mkfs.btrfs"],
        [
            "btrfs-progs",
            "btrfs-progs",
            "btrfs-progs",
            "btrfs-progs",
            "btrfs-progs",
        ],
    ),
    (
        &["mkfs.vfat", "mkfs.fat", "mkfs.msdos"],
        [
            "dosfstools",
            "dosfstools",
            "dosfstools",
            "dosfstools",
            "dosfstools",
        ],
    ),
    (
        &["mkfs.exfat"],
        [
            "exfatprogs",
            "exfatprogs",
            "exfatprogs",
            "exfatprogs",
            "exfatprogs",
        ],
    ),
    (
        &["mkfs.ntfs", "mkntfs"],
        ["ntfs-3g", "ntfs-3g", "ntfs-3g", "ntfs-3g", "ntfs-3g"],
    ),
    (
        &[
            "mkswap", "mkfs", "mount", "umount", "findmnt", "lsblk", "blkid", "wipefs",
        ],
        [
            "util-linux",
            "util-linux",
            "util-linux",
            "util-linux",
            "util-linux",
        ],
    ),
    (
        &["sysctl"],
        ["procps", "procps-ng", "procps-ng", "procps", "procps"],
    ),
    (
        &["modprobe", "lsmod", "rmmod", "insmod", "depmod"],
        ["kmod", "kmod", "kmod", "kmod", "kmod"],
    ),
    (
        &["ip"],
        ["iproute2", "iproute", "iproute2", "iproute2", "iproute2"],
    ),
    (
        &["resolvectl"],
        [
            "systemd-resolved",
            "systemd-resolved",
            "systemd",
            "systemd",
            "systemd",
        ],
    ),
    (
        &["timedatectl"],
        ["systemd", "systemd", "systemd", "systemd", "systemd"],
    ),
    (
        &["shutdown"],
        ["systemd-sysv", "systemd", "systemd", "systemd", "openrc"],
    ),
    (
        &["nft"],
        ["nftables", "nftables", "nftables", "nftables", "nftables"],
    ),
    (&["ufw"], ["ufw", "ufw", "ufw", "ufw", "ufw"]),
    (
        &["firewall-cmd"],
        [
            "firewalld",
            "firewalld",
            "firewalld",
            "firewalld",
            "firewalld",
        ],
    ),
    (
        &["date", "id"],
        [
            "coreutils",
            "coreutils",
            "coreutils",
            "coreutils",
            "coreutils",
        ],
    ),
    (
        &["getent"],
        ["libc-bin", "glibc-common", "glibc", "glibc", "musl-utils"],
    ),
];

/// The packages of `program` for apt, dnf, pacman, zypper and apk.
pub(crate) fn packages(program: &str) -> Option<[&'static str; 5]> {
    TABLE
        .iter()
        .find(|(programs, _)| programs.contains(&program))
        .map(|(_, packages)| *packages)
}

/// Family of the distribution described by the text of `/etc/os-release`.
///
/// `ID` is checked first, then the words of `ID_LIKE` in their order.
pub(crate) fn family_of(os_release: &str) -> Option<Family> {
    let value = |key: &str| -> Vec<String> {
        os_release
            .lines()
            .find_map(|line| line.trim().strip_prefix(key))
            .map(|rest| {
                rest.trim()
                    .trim_matches(|c: char| c == '"' || c == '\'')
                    .split_whitespace()
                    .map(str::to_lowercase)
                    .collect()
            })
            .unwrap_or_default()
    };
    let mut names = value("ID=");
    names.extend(value("ID_LIKE="));
    names.iter().find_map(|name| match name.as_str() {
        "debian" | "ubuntu" | "raspbian" | "linuxmint" | "kali" | "pop" => Some(Family::Apt),
        "fedora" | "rhel" | "centos" | "rocky" | "almalinux" | "ol" | "amzn" => Some(Family::Dnf),
        "arch" | "manjaro" | "endeavouros" => Some(Family::Pacman),
        "opensuse" | "opensuse-leap" | "opensuse-tumbleweed" | "suse" | "sles" => {
            Some(Family::Zypper)
        }
        "alpine" => Some(Family::Apk),
        _ => None,
    })
}

/// The correction that installs `program`, `None` for a program that is part
/// of the operating system on every system that has it.
///
/// `os_release` is the text of `/etc/os-release`, when it could be read.
pub(crate) fn install_fix(program: &str, os_release: Option<&str>) -> Option<String> {
    let packages = packages(program)?;
    if let Some(family) = os_release.and_then(family_of) {
        let package = packages.get(family.column()).copied()?;
        return Some(match family.manager() {
            Some(manager) => format!("package.install \"{package}\" manager: {manager}"),
            None => format!(
                "install the package `{package}`: {}",
                family.command_line(package)
            ),
        });
    }
    let families = [
        Family::Apt,
        Family::Dnf,
        Family::Pacman,
        Family::Zypper,
        Family::Apk,
    ];
    let lines: Vec<String> = families
        .iter()
        .filter_map(|family| {
            packages
                .get(family.column())
                .map(|package| family.command_line(package))
        })
        .collect();
    Some(format!(
        "install the package that holds `{program}`: {}",
        lines.join("; ")
    ))
}

/// `E_EXTERNAL_MISSING` for `program`, with the correction that installs it.
///
/// `os_release` is the text of `/etc/os-release`, when it could be read.
pub(crate) fn missing_program(program: &str, os_release: Option<&str>) -> Error {
    let mut error = Error::new(
        ErrorCode::ExternalMissing,
        format!("`{program}` is not installed on this system"),
    )
    .with_detail("program", program.to_owned().into());
    if let Some(fix) = install_fix(program, os_release) {
        error = error.with_fix(fix);
    }
    error
}

/// The text of `/etc/os-release` of this host, `None` when it has none.
fn os_release_here() -> Option<String> {
    if cfg!(target_os = "linux") {
        std::fs::read_to_string("/etc/os-release").ok()
    } else {
        None
    }
}

/// The correction that installs `program` on this host, reading
/// `/etc/os-release` to choose the package manager.
pub(crate) fn install_fix_here(program: &str) -> Option<String> {
    install_fix(program, os_release_here().as_deref())
}

/// `E_EXTERNAL_MISSING` for `program`, reading `/etc/os-release` of the host
/// to choose the package manager.
pub(crate) fn missing_program_here(program: &str) -> Error {
    missing_program(program, os_release_here().as_deref())
}

/// Whether `error` reports a program that does not exist, by the code of the
/// process host (`E_PROGRAM_NOT_FOUND`) or of the commands (`E_EXTERNAL_MISSING`).
pub(crate) fn is_missing(error: &Error) -> bool {
    matches!(
        error.code(),
        ErrorCode::ProgramNotFound | ErrorCode::ExternalMissing
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEBIAN: &str =
        "PRETTY_NAME=\"Debian GNU/Linux 13 (trixie)\"\nID=debian\nVERSION_ID=\"13\"\n";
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
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
