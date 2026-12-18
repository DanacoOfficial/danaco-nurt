// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-core::inverse
// Responsibility:   Inverse operations of changes outside the file system.
// Dependencies:     nurt_contracts, nurt_directory, nurt_sys, serde
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Inverse operations of changes outside the file system.
//!
//! Packages and services are not files, so the log keeps no content to
//! restore. The report of such a change records the state before and after
//! (`before` and `after` of every change); from it the engine derives the
//! programs that restore the state and keeps them, with the number of the
//! log entry, in the file `inverse-operations.jsonl` of its state
//! directory. `undo` of the entry runs the programs through the same engine,
//! so an elevated entry is undone by the elevated process that wrote it.
//! A change that also edited or removed files (`sysctl.set` with `persistent`,
//! `mount` with `persistent`, `accounts.remove` with its home directory) has
//! its files kept by the log: after the programs, `undo` of the entry
//! gives the files back, and the entries the programs wrote carry the entry of
//! that `undo` as their companion, so that `redo` restores states and files.
//! `undo` without a number runs them for the entry that the log chooses.
//! An entry that the programs wrote is itself an undo: it is undone only by
//! its number.
//!
//! | Operation | Recorded state | Undo |
//! |---|---|---|
//! | `package.install` | version before, absent when not installed | `package.remove`; reinstall of the recorded version when the version changed |
//! | `package.remove` | installed version | `package.install` of that version |
//! | `package.upgrade` | versions before | `package.install` of the recorded versions |
//! | `start`, `stop` | state before | the opposite command |
//! | `enable`, `disable` | start type before | the opposite command |
//! | `restart` | none | irreversible |
//! | `accounts.*`, `groups.*`, `mount`, `unmount`, `sysctl.set`, `modules.*`, `power.*`, `disks.*` | states before and after of the account, group, mount point, parameter or module | the inverse of `nurt_sys::admin::inverse` |
//! | `defender.exclusion` | the state of the exclusion before and after | the program of `nurt_sys::defender::undo::derive`; `defender.scan` and `defender.update` are irreversible |
//! | `vm.power`, `vm.checkpoint`, `vm.create`, `vm.modify` | states before and after of the machine, the checkpoint or the disk | the program of `nurt_sys::hyperv::undo::derive`; `vm.remove`, a reset, the application and the removal of a checkpoint are irreversible |
//! | `iis.site`, `iis.pool`, `iis.binding`, `iis.app`, `iis.state` | states before and after of the site, the pool, the binding or the application | the program of `nurt_sys::iis::undo::derive` for `start` and `stop`; a change of `applicationHost.config` is undone by the log, which restores the file; a recycle is irreversible |
//! | `directory.create`, `directory.modify`, `directory.member`, `directory.account` | states before and after of the object, the membership or the account, and the connection in the marker | the program of `nurt_directory::undo::derive`; `directory.remove`, `directory.password` and an unlock are irreversible |

use std::collections::{HashMap, HashSet};
use std::fs::OpenOptions;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use nurt_contracts::bound::BoundDocument;
use nurt_contracts::envelope::{Request, Response};
use nurt_contracts::log::{EntryStanding, ExpiryReason, OpId, OpState};
use nurt_contracts::record::ChangeAction;
use nurt_contracts::report::{
    Irreversible, IrreversibleEntry, Notable, NotableEntry, Report, ReportStatus,
};
use nurt_contracts::stage::{CancelToken, EventSink};
#[cfg(feature = "directory")]
use nurt_directory::undo as directory;
use nurt_sys::admin::undo as admin;
use nurt_sys::defender::undo as defender;
use nurt_sys::hyperv::undo as hyperv;
use nurt_sys::iis::undo as iis;
use serde::{Deserialize, Serialize};

use nurt_contracts::error::{Error, ErrorCode};

use crate::elevated::entry_id;
use crate::engine::{Engine, Prepared, failed_report, input_kind, respond_with};

/// Options with which `winget show --id <package>` lists the versions of the
/// package without a question to the user.
const WINGET_VERSIONS: [&str; 4] = [
    "--exact",
    "--versions",
    "--disable-interactivity",
    "--accept-source-agreements",
];
/// Options with which `choco search <package>` lists the versions of the
/// package, one line `name|version` each.
const CHOCO_VERSIONS: [&str; 3] = ["--exact", "--all-versions", "--limit-output"];

/// Whether a listing of the versions of a package, as a package manager
/// prints it, names `version`.
///
/// A version stands in the listing as a word of its own: between spaces
/// (`apt-cache madison`, `dnf list`, `winget show --versions`) or after the
/// bar that follows the name (`choco search --limit-output`).
fn lists_version(listing: &str, version: &str) -> bool {
    listing.lines().any(|line| {
        line.split(|c: char| c.is_whitespace() || c == '|')
            .any(|word| word == version)
    })
}

/// Whether the package manager `manager` still offers `version` of
/// `package`; true only when the manager was asked and said so.
fn repository_offers(manager: &str, package: &str, version: &str) -> bool {
    let (program, args): (&str, Vec<&str>) = match manager {
        "apt" => ("apt-cache", vec!["madison", package]),
        "dnf" => ("dnf", vec!["-q", "list", "--showduplicates", package]),
        "winget" => {
            let mut args = vec!["show", "--id", package];
            args.extend(WINGET_VERSIONS);
            ("winget", args)
        }
        "choco" => {
            let mut args = vec!["search", package];
            args.extend(CHOCO_VERSIONS);
            ("choco", args)
        }
        _ => return false,
    };
    listing_of(program, &args).is_some_and(|listing| lists_version(&listing, version))
}

/// Time that a package manager has to list the versions of a package.
const LISTING_WAIT: std::time::Duration = std::time::Duration::from_secs(10);

/// What `program` writes to its standard output. A program that does not
/// finish within [`LISTING_WAIT`] is killed and reaped, so that a hung package
/// manager does not outlive the call; `None` for a program that cannot start
/// or does not answer in time.
fn listing_of(program: &str, args: &[&str]) -> Option<String> {
    let mut child = std::process::Command::new(program)
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;
    let Some(mut stdout) = child.stdout.take() else {
        child.kill().ok();
        child.wait().ok();
        return None;
    };
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut stdout, &mut bytes).ok();
        sender.send(bytes).ok();
    });
    let listing = receiver.recv_timeout(LISTING_WAIT).ok();
    child.kill().ok();
    child.wait().ok();
    listing.map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

/// File of the inverse operations in the state directory.
pub const INVERSE_FILE: &str = "inverse-operations.jsonl";

const PACKAGE_PREFIX: &str = "package:";
const SERVICE_PREFIX: &str = "service:";

/// The programs that undo one log entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InverseOperation {
    /// Number of the log entry.
    pub op: u64,
    /// Kind of the operation that is undone.
    pub kind: String,
    /// Programs that restore the state, run one after another.
    pub programs: Vec<String>,
    /// The entry was undone; set by the last line of an entry.
    #[serde(default)]
    pub undone: bool,
    /// The change ran with the rights of the administrator, so its inverse
    /// programs do too.
    #[serde(default)]
    pub elevated: bool,
    /// Number of the entry whose inverse programs wrote this entry, which
    /// makes this entry an undo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restores: Option<u64>,
    /// Number of the log entry that holds the files which the change
    /// edited or removed (`/etc/fstab`, the home directory of an account).
    /// The programs restore the states; `undo` of this entry gives the files
    /// back, and the entries that the programs write take the entry that this
    /// `undo` writes as their own companion, so that `redo` restores both.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub companion: Option<u64>,
}

/// What the report of a change leaves to undo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Derived {
    /// Nothing was changed or the kind has no inverse.
    None,
    /// Programs that restore the state.
    Programs(Vec<String>),
    /// The change cannot be undone, with the reason.
    Irreversible(String),
    /// Part of the change is undone by `programs`; `irreversible` names the
    /// packages that no program restores, each with its reason.
    Partial {
        /// Programs that restore part of the state.
        programs: Vec<String>,
        /// Reasons, one per package that stays irreversible.
        irreversible: Vec<String>,
    },
}

/// Whether `text` can be written as a quoted text of the language without
/// escapes: names of packages and services, versions.
fn plain(text: &str) -> bool {
    !text.is_empty()
        && text.chars().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '+' | ':' | '@' | '-' | '~' | '=')
        })
}

/// Returns the text in double quotes when it is a plain word.
fn quoted(text: &str) -> Option<String> {
    plain(text).then(|| format!("\"{text}\""))
}

/// Returns the package manager named in the report.
fn manager_of(report: &Report) -> Option<String> {
    report
        .irreversible
        .iter()
        .find(|entry| entry.reason == Irreversible::PackageChanged)
        .and_then(|entry| entry.detail.clone())
        .filter(|name| plain(name))
}

/// Builds the program that reverses a package change.
fn package_program(
    command: &str,
    name: &str,
    version: Option<&str>,
    manager: Option<&str>,
) -> Option<String> {
    let mut program = format!("{command} [{}]", quoted(name)?);
    if let Some(version) = version {
        program.push_str(&format!(" version: {}", quoted(version)?));
    }
    if let Some(manager) = manager {
        program.push_str(&format!(" manager: {manager}"));
    }
    Some(program)
}

/// Builds the program that reverses a service change.
fn service_program(name: &str, command: &str) -> Option<String> {
    Some(format!("services name: {} |> {command}", quoted(name)?))
}

/// Derives the inverse of a change from its report.
///
/// The report must be the complete report of a committed change with an
/// entry number; a page of a longer result, a preview, a failed change and a
/// change without entry give [`Derived::None`].
#[must_use]
pub fn derive(report: &Report) -> Derived {
    derive_with(report, &|_, _, _| true)
}

/// Like [`derive()`], asking `offers(manager, package, version)` whether the
/// repository still offers a version that an inverse program must install;
/// a version that it does not offer makes the entry irreversible.
#[must_use]
pub fn derive_with(report: &Report, offers: &dyn Fn(&str, &str, &str) -> bool) -> Derived {
    if report.op.is_none()
        || report.status != ReportStatus::Ok
        || report.next_cursor.is_some()
        || report.changes.is_empty()
    {
        return Derived::None;
    }
    match report.kind.as_str() {
        "package.install" | "package.remove" | "package.upgrade" => derive_packages(report, offers),
        "start" | "stop" | "enable" | "disable" => derive_services(report),
        "restart" => Derived::Irreversible("a restart has no inverse".to_owned()),
        _ => derive_system_group(report),
    }
}

/// Inverse of a command of the system groups (administration, directory,
/// Defender, Hyper-V, IIS), chosen by the kind of the report.
fn derive_system_group(report: &Report) -> Derived {
    match report.kind.as_str() {
        kind if admin::handles(kind) => derive_admin(report),
        #[cfg(feature = "directory")]
        kind if directory::handles(kind) => derive_directory(report),
        kind if defender::handles(kind) => derive_defender(report),
        kind if hyperv::handles(kind) => derive_hyperv(report),
        kind if iis::handles(kind) => derive_iis(report),
        _ => derive_administration(report),
    }
}

/// Inverse of an administration command (accounts, groups, mounts, kernel,
/// power, disks); the states that the report recorded decide the programs.
fn derive_administration(report: &Report) -> Derived {
    let changes: Vec<(&str, Option<&str>, Option<&str>)> = report
        .changes
        .iter()
        .map(|change| {
            (
                change.path.as_str(),
                change.before.as_deref(),
                change.after.as_deref(),
            )
        })
        .collect();
    match nurt_sys::admin::inverse(&report.kind, &changes) {
        None | Some(nurt_sys::admin::Inverse::None) => Derived::None,
        Some(nurt_sys::admin::Inverse::Programs(programs)) => Derived::Programs(programs),
        Some(nurt_sys::admin::Inverse::Irreversible(reason)) => Derived::Irreversible(reason),
    }
}

/// Inverse of a firewall, network, clock or CIM command, derived by
/// `nurt-sys` from the recorded states.
fn derive_admin(report: &Report) -> Derived {
    match admin::derive(&report.kind, &report.changes, &report.irreversible) {
        Some(admin::Undo::Programs(programs)) if !programs.is_empty() => {
            Derived::Programs(programs)
        }
        Some(admin::Undo::Irreversible(reason)) => Derived::Irreversible(reason),
        _ => Derived::None,
    }
}

/// Inverse of a directory command, derived by `nurt-directory` from the
/// recorded states and the connection of the marker.
#[cfg(feature = "directory")]
fn derive_directory(report: &Report) -> Derived {
    match directory::derive(&report.kind, &report.changes, &report.irreversible) {
        Some(directory::Undo::Programs(programs)) if !programs.is_empty() => {
            Derived::Programs(programs)
        }
        Some(directory::Undo::Irreversible(reason)) => Derived::Irreversible(reason),
        _ => Derived::None,
    }
}

/// Inverse of a Defender command: the opposite change of an exclusion; a
/// scan and an update of the signatures are irreversible.
fn derive_defender(report: &Report) -> Derived {
    match defender::derive(&report.kind, &report.changes) {
        Some(admin::Undo::Programs(programs)) if !programs.is_empty() => {
            Derived::Programs(programs)
        }
        Some(admin::Undo::Irreversible(reason)) => Derived::Irreversible(reason),
        _ => Derived::None,
    }
}

/// Inverse of a Hyper-V command, derived by `nurt-sys` from the recorded
/// states of the machine, the checkpoint or the disk.
fn derive_hyperv(report: &Report) -> Derived {
    match hyperv::derive(&report.kind, &report.changes) {
        Some(admin::Undo::Programs(programs)) if !programs.is_empty() => {
            Derived::Programs(programs)
        }
        Some(admin::Undo::Irreversible(reason)) => Derived::Irreversible(reason),
        _ => Derived::None,
    }
}

/// Inverse of an IIS command: the program of `iis.state`; a change of the
/// configuration is undone by the log, which restores the file.
fn derive_iis(report: &Report) -> Derived {
    match iis::derive(&report.kind, &report.changes) {
        Some(admin::Undo::Programs(programs)) if !programs.is_empty() => {
            Derived::Programs(programs)
        }
        Some(admin::Undo::Irreversible(reason)) => Derived::Irreversible(reason),
        _ => Derived::None,
    }
}

/// Whether the change edited, created or removed a file, which the log
/// keeps and the programs of the inverse do not restore.
fn edited_files(report: &Report) -> bool {
    report
        .changes
        .iter()
        .any(|change| change.action != ChangeAction::State)
}

/// Whether `marker` is dropped from the report when the inverse is kept.
fn is_inverse_marker(marker: &IrreversibleEntry) -> bool {
    matches!(
        marker.reason,
        Irreversible::PackageChanged | Irreversible::ServiceChanged
    ) || admin::is_marker(marker)
        || is_directory_marker(marker)
}

/// Whether `marker` records the connection of a directory command; false when
/// the build leaves the group `directory` out.
fn is_directory_marker(marker: &IrreversibleEntry) -> bool {
    #[cfg(feature = "directory")]
    {
        nurt_directory::link::is_marker(marker)
    }
    #[cfg(not(feature = "directory"))]
    {
        let _ = marker;
        false
    }
}

/// Derives the programs that reverse the package changes.
fn derive_packages(report: &Report, offers: &dyn Fn(&str, &str, &str) -> bool) -> Derived {
    let manager = manager_of(report);
    let mut programs = Vec::new();
    let mut lost: Vec<String> = Vec::new();
    for change in &report.changes {
        let Some(name) = change.path.as_str().strip_prefix(PACKAGE_PREFIX) else {
            continue;
        };
        let before = change.before.as_deref();
        let after = change.after.as_deref();
        let reinstalled = match (report.kind.as_str(), before, after) {
            ("package.install" | "package.upgrade", Some(was), Some(now)) if was != now => {
                Some(was)
            }
            ("package.remove", Some(was), None) => Some(was),
            _ => None,
        };
        if let Some(version) = reinstalled
            && !offers(manager.as_deref().unwrap_or(""), name, version)
        {
            lost.push(format!(
                "the repository no longer offers version {version} of `{name}`"
            ));
            continue;
        }
        let program = match (report.kind.as_str(), before, after) {
            ("package.install", None, Some(_)) => {
                package_program("package.remove", name, None, manager.as_deref())
            }
            ("package.install" | "package.upgrade", Some(was), Some(now)) if was != now => {
                package_program("package.install", name, Some(was), manager.as_deref())
            }
            ("package.remove", Some(was), None) => {
                package_program("package.install", name, Some(was), manager.as_deref())
            }
            _ => continue,
        };
        match program {
            Some(program) => programs.push(program),
            None => {
                return Derived::Irreversible(format!(
                    "the name or the version of `{name}` cannot be written in a program"
                ));
            }
        }
    }
    match (programs.is_empty(), lost.is_empty()) {
        (true, true) => Derived::None,
        (true, false) => Derived::Irreversible(lost.join("; ")),
        (false, true) => Derived::Programs(programs),
        (false, false) => Derived::Partial {
            programs,
            irreversible: lost,
        },
    }
}

/// Derives the programs that reverse the service changes.
fn derive_services(report: &Report) -> Derived {
    let mut programs = Vec::new();
    for change in &report.changes {
        let Some(name) = change.path.as_str().strip_prefix(SERVICE_PREFIX) else {
            continue;
        };
        let (Some(before), Some(after)) = (change.before.as_deref(), change.after.as_deref())
        else {
            continue;
        };
        if before == after {
            continue;
        }
        let command = match (report.kind.as_str(), before) {
            ("start", "stopped") => "stop",
            ("stop", "running") => "start",
            ("enable", "disabled") => "disable",
            ("disable", "automatic") => "enable",
            (kind, state) => {
                return Derived::Irreversible(format!(
                    "`{kind}` of `{name}` changed `{state}`, which no command restores"
                ));
            }
        };
        match service_program(name, command) {
            Some(program) => programs.push(program),
            None => {
                return Derived::Irreversible(format!(
                    "the name `{name}` cannot be written in a program"
                ));
            }
        }
    }
    if programs.is_empty() {
        Derived::None
    } else {
        Derived::Programs(programs)
    }
}

/// The states that the log does not know, from the file of the inverse
/// operations: an available entry whose inverse programs ran is `undone`, and
/// an available entry that left nothing to restore and carries reasons of
/// irreversibility, as an immediate `restart` or `disks.format`, is `expired`
/// with `expired_by` [`ExpiryReason::Irreversible`]. The engine records both
/// states in the log when they arise (`LogStore::mark_undone`,
/// `LogStore::mark_expired`); this source answers for the entries written
/// before those records and for an entry whose record the log could not write.
/// The log applies them in `history` before the filter of the state and the
/// later stages, and asks for the entries of one listing at once: the file is
/// read once per listing.
#[derive(Debug, Clone)]
pub(crate) struct InverseStanding {
    log: InverseLog,
}

impl InverseStanding {
    /// The states of the file of the inverse operations `log`.
    pub(crate) const fn new(log: InverseLog) -> Self {
        Self { log }
    }
}

impl EntryStanding for InverseStanding {
    /// The states of the available `entries` from their newest inverse lines.
    fn states_of(
        &self,
        entries: &[(OpId, u64, bool)],
    ) -> Vec<Option<(OpState, Option<ExpiryReason>)>> {
        let newest = self.log.newest_of(entries.iter().map(|(op, _, _)| op.0));
        entries
            .iter()
            .map(
                |(op, items, irreversible)| match Standing::of(*items, newest.get(&op.0)) {
                    Standing::Undone => Some((OpState::Undone, None)),
                    Standing::Nothing if *irreversible => {
                        Some((OpState::Expired, Some(ExpiryReason::Irreversible)))
                    }
                    Standing::Restorable | Standing::Nothing => None,
                },
            )
            .collect()
    }
}

/// File of the inverse operations of one state directory.
#[derive(Debug, Clone)]
pub(crate) struct InverseLog {
    path: PathBuf,
}

impl InverseLog {
    /// The log in the state directory `root`.
    pub(crate) fn in_state(root: &Path) -> Self {
        Self {
            path: root.join(INVERSE_FILE),
        }
    }

    /// Appends a line.
    pub(crate) fn append(&self, operation: &InverseOperation) -> std::io::Result<()> {
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?;
        let mut line = serde_json::to_string(operation)?;
        line.push('\n');
        file.write_all(line.as_bytes())
    }

    /// The newest line of entry `op`, when the entry was not undone.
    pub(crate) fn find(&self, op: u64) -> Option<InverseOperation> {
        self.newest(op).filter(|operation| !operation.undone)
    }

    /// The newest line of entry `op`, whether or not the entry was undone.
    pub(crate) fn newest(&self, op: u64) -> Option<InverseOperation> {
        let file = std::fs::File::open(&self.path).ok()?;
        BufReader::new(file)
            .lines()
            .map_while(Result::ok)
            .filter_map(|line| serde_json::from_str::<InverseOperation>(&line).ok())
            .filter(|operation| operation.op == op)
            .last()
    }

    /// The newest line of each of the entries `ops`, read in one pass over
    /// the file; an entry without a line is absent from the map.
    pub(crate) fn newest_of(
        &self,
        ops: impl IntoIterator<Item = u64>,
    ) -> HashMap<u64, InverseOperation> {
        let wanted: HashSet<u64> = ops.into_iter().collect();
        let mut newest = HashMap::new();
        if wanted.is_empty() {
            return newest;
        }
        let Ok(file) = std::fs::File::open(&self.path) else {
            return newest;
        };
        for operation in BufReader::new(file)
            .lines()
            .map_while(Result::ok)
            .filter_map(|line| serde_json::from_str::<InverseOperation>(&line).ok())
            .filter(|operation| wanted.contains(&operation.op))
        {
            newest.insert(operation.op, operation);
        }
        newest
    }
}

/// What `undo` can do with an entry that the log lists as available, by the
/// inverse programs of the entry and the number of items that the log
/// restores. The log restores files only: it does not know that inverse
/// programs undid an entry, and it lists as available an entry that has
/// nothing to restore.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Standing {
    /// The log restores items, or inverse programs wait to run.
    Restorable,
    /// The inverse programs of the entry ran: the entry is undone.
    Undone,
    /// The entry left nothing to restore, as an irreversible `restart`.
    Nothing,
}

impl Standing {
    /// The standing of an entry with `items` items in the log and the
    /// newest line `inverse` in the file of the inverse operations.
    pub(crate) fn of(items: u64, inverse: Option<&InverseOperation>) -> Self {
        match inverse {
            Some(kept) if kept.undone => Self::Undone,
            Some(_) => Self::Restorable,
            None if items > 0 => Self::Restorable,
            None => Self::Nothing,
        }
    }
}

impl Engine {
    /// Keeps the programs that undo a committed change outside the file
    /// system, and removes from the report the reasons that the log gave
    /// for the entry being irreversible.
    pub(crate) fn keep_inverse(&self, report: &mut Report) {
        let (Some(log), Some(op)) = (&self.inner.inverses, report.op) else {
            return;
        };
        let (programs, lost) = match derive_with(report, &repository_offers) {
            Derived::Programs(programs) => (programs, Vec::new()),
            Derived::Partial {
                programs,
                irreversible,
            } => (programs, irreversible),
            Derived::Irreversible(reason) => {
                for marker in &mut report.irreversible {
                    if is_inverse_marker(marker) {
                        marker.detail = Some(reason.clone());
                    }
                }
                self.expire_when_nothing_kept(op, report);
                return;
            }
            Derived::None => {
                // Most entries carry no reason of irreversibility; they are
                // not read again.
                if !report.irreversible.is_empty() {
                    self.expire_when_nothing_kept(op, report);
                }
                return;
            }
        };
        let entry = InverseOperation {
            op,
            kind: report.kind.clone(),
            programs,
            undone: false,
            elevated: report.elevated,
            restores: None,
            companion: edited_files(report).then_some(op),
        };
        if log.append(&entry).is_ok() {
            report
                .irreversible
                .retain(|entry| !is_inverse_marker(entry));
            for reason in lost {
                let mut marker = IrreversibleEntry::new(Irreversible::PackageChanged);
                marker.detail = Some(reason);
                report.irreversible.push(marker);
            }
        }
    }

    /// The answer of a bare `undo` that finds no entry to undo while the log,
    /// in its own states, would still choose one: an entry that inverse
    /// programs wrote, which is undone only by its number. The log would fail
    /// on it with a message about that entry; the answer says that the
    /// session has nothing left to undo. `None` for every other program.
    fn nothing_to_undo(
        &self,
        request: &Request,
        prepared: &Prepared,
        bound: &BoundDocument,
    ) -> Option<Response> {
        if crate::elevated::bare_stage(bound) != Some("undo") {
            return None;
        }
        let left = self.bare_log_target(prepared.session.as_ref())?;
        let written = self
            .inner
            .inverses
            .as_ref()
            .and_then(|log| log.newest(left))
            .is_some_and(|kept| kept.restores.is_some());
        let error = if written {
            Error::new(
                ErrorCode::LogNoop,
                format!(
                    "nothing left to undo in the session; operation {left} is an undo made by inverse programs and is undone only by its number"
                ),
            )
            .with_next_step(format!("undo {left}"))
        } else {
            Error::new(
                ErrorCode::LogNoop,
                format!(
                    "nothing left to undo in the session; operation {left} was undone by inverse programs or left nothing to restore"
                ),
            )
            .with_fix("history limit: 5")
        }
        .with_problem("nothing_restorable");
        Some(respond_with(
            &failed_report(input_kind(request), error),
            &prepared.options,
        ))
    }

    /// Expires at once the entry `op` when it holds no item and carries
    /// reasons of irreversibility (an immediate `restart`, `disks.format`):
    /// no program and no item of the log restore it. The log records the
    /// state with `expired_by: irreversible`; a log that cannot write it
    /// leaves the state to [`InverseStanding`]. A failure of the write is
    /// the note `log_state_not_recorded` of `report`.
    fn expire_when_nothing_kept(&self, op: u64, report: &mut Report) {
        let Ok(store) = self.log() else {
            return;
        };
        let query = nurt_contracts::log::HistoryQuery {
            id: Some(OpId(op)),
            ..nurt_contracts::log::HistoryQuery::default()
        };
        let nothing_kept = store.history(&query).ok().is_some_and(|found| {
            found.first().is_some_and(|record| {
                record.state == OpState::Available
                    && record.files == 0
                    && !record.irreversible.is_empty()
            })
        });
        if nothing_kept && let Err(error) = store.mark_expired(OpId(op), ExpiryReason::Irreversible)
        {
            report
                .notable
                .push(state_not_recorded(op, "expired", &error));
        }
    }

    /// Runs the programs that undo the entry named by an `undo` of the
    /// program, when the engine kept them; the response is that of the last
    /// program, or of the first that failed.
    ///
    /// An `undo` without a number names the entry that the log chooses.
    /// It leaves to the log an entry that inverse programs wrote, as the
    /// log skips its own undo entries, and an elevated entry, which is
    /// undone by its number.
    pub(crate) fn undo_by_inverse(
        &self,
        request: &Request,
        prepared: &Prepared,
        bound: &BoundDocument,
        cancel: &CancelToken,
        events: Option<Arc<dyn EventSink>>,
    ) -> Option<Response> {
        let log = self.inner.inverses.as_ref()?;
        let named = entry_id(bound);
        let Some(op) = named.or_else(|| self.bare_undo_target(bound, prepared.session.as_ref()))
        else {
            return self.nothing_to_undo(request, prepared, bound);
        };
        let kept = log.find(op).filter(|entry| {
            named.is_some()
                || (entry.restores.is_none() && !(entry.elevated && prepared.elevation.is_none()))
        });
        let Some(entry) = kept else {
            // The log alone would choose for a bare `undo` an entry that
            // inverse programs undid or that left nothing to restore, and
            // fail on it: the entry that can be undone is named instead.
            if named.is_none() && self.bare_log_target(prepared.session.as_ref()) != Some(op) {
                let inner =
                    Request::program(format!("undo {op}")).with_options(request.options.clone());
                return Some(self.execute_local(
                    &inner,
                    cancel,
                    events,
                    prepared.elevation.clone(),
                    None,
                ));
            }
            return None;
        };
        let preview = prepared.options.preview();
        let run = |program: String| {
            let mut inner = Request::program(program).with_options(request.options.clone());
            if entry.elevated && prepared.elevation.is_none() {
                inner.options.privilege = Some(nurt_contracts::envelope::Privilege::Elevated);
                self.route(&inner, cancel, events.clone())
            } else {
                self.execute_local(
                    &inner,
                    cancel,
                    events.clone(),
                    prepared.elevation.clone(),
                    None,
                )
            }
        };
        let mut responses = Vec::new();
        for program in &entry.programs {
            let response = run(program.clone());
            if !succeeded(&response) {
                return Some(response);
            }
            if !preview {
                mark_restoring(log, &response, op);
            }
            responses.push(response);
        }
        // A program that found nothing to change writes no entry; the answer
        // is that of the last program that did, so that `redo` has a number.
        let last = answer_of(responses, |found| found.report.op.is_some());
        if preview {
            return last;
        }
        let companion = entry.companion;
        log.append(&InverseOperation {
            undone: true,
            ..entry.clone()
        })
        .ok();
        let Some(companion) = companion else {
            // The entry holds nothing that the log restores: the log records
            // the state itself, so its filters and the choice of a bare `undo`
            // read it. A log that cannot write it (an entry of an elevated
            // process) leaves the state to the file of the inverse operations.
            let mut last = last;
            if let Ok(store) = self.log()
                && let Err(error) = store.mark_undone(OpId(op))
                && let Some(response) = last.as_mut()
            {
                response
                    .report
                    .notable
                    .push(state_not_recorded(op, "undone", &error));
            }
            return last;
        };
        // The files that the change edited or removed are kept by the log,
        // not by the programs: the same undo gives them back.
        let response = run(format!("undo {companion}"));
        if !succeeded(&response) {
            return Some(response);
        }
        carry_companion(log, last.as_ref(), &response);
        last.or(Some(response))
    }
}

/// The note that the log did not record the state `state` of the entry `op`.
fn state_not_recorded(op: u64, state: &str, error: &Error) -> NotableEntry {
    NotableEntry {
        detail: Some(format!(
            "entry {op}: the log did not record the state {state}: {error}; history shows it as available"
        )),
        ..NotableEntry::new(Notable::LogStateNotRecorded)
    }
}

/// The last of `items` for which `has_entry` holds, otherwise the last item.
fn answer_of<T>(mut items: Vec<T>, has_entry: impl Fn(&T) -> bool) -> Option<T> {
    match items.iter().rposition(has_entry) {
        Some(index) => Some(items.swap_remove(index)),
        None => items.pop(),
    }
}

/// Whether the response of an inverse program means that it ran or, in a
/// preview, that it would.
fn succeeded(response: &Response) -> bool {
    response.report.status == ReportStatus::Ok || response.report.status == ReportStatus::Planned
}

/// Makes the entry that an inverse program wrote an undo of entry `op`.
fn mark_restoring(log: &InverseLog, response: &Response, op: u64) {
    if let Some(written) = response.report.op
        && let Some(kept) = log.find(written)
    {
        log.append(&InverseOperation {
            restores: Some(op),
            ..kept
        })
        .ok();
    }
}

/// Gives the last entry that the inverse programs wrote the log entry of
/// the undo of the files as its companion, so that undoing it brings them
/// back again.
fn carry_companion(log: &InverseLog, last: Option<&Response>, restored: &Response) {
    let carried = last
        .and_then(|previous| previous.report.op)
        .and_then(|written| log.find(written));
    if let (Some(kept), Some(companion)) = (carried, restored.report.op) {
        log.append(&InverseOperation {
            companion: Some(companion),
            ..kept
        })
        .ok();
    }
}

#[cfg(test)]
mod tests {
    use nurt_contracts::record::{Change, ChangeAction};
    use nurt_contracts::report::IrreversibleEntry;

    use super::*;

    /// Creates the report with the changes for the tests.
    fn report(kind: &str, changes: &[(&str, Option<&str>, Option<&str>)]) -> Report {
        let mut report = Report::new(ReportStatus::Ok, kind);
        report.op = Some(4);
        for (path, before, after) in changes {
            let mut change = Change::new(*path, ChangeAction::State);
            change.before = before.map(str::to_owned);
            change.after = after.map(str::to_owned);
            report.changes.push(change);
        }
        report
    }

    /// Covers the case: a state that the log did not record is a warning
    /// that names the entry.
    #[test]
    fn a_state_that_the_log_did_not_record_is_a_warning() {
        let error = Error::new(ErrorCode::InUse, "the entry is locked");
        let note = state_not_recorded(7, "undone", &error);
        assert_eq!(note.code, Notable::LogStateNotRecorded);
        assert_eq!(note.severity, nurt_contracts::report::Severity::Warning);
        let detail = note.detail.unwrap_or_default();
        assert!(detail.starts_with("entry 7: "), "{detail}");
        assert!(detail.contains("undone"), "{detail}");
    }

    /// Returns the programs of the derived result for the tests.
    fn programs(derived: Derived) -> Vec<String> {
        match derived {
            Derived::Programs(programs) => programs,
            other => panic!("{other:?}"),
        }
    }

    /// Covers the case: a firewall rule is undone by removing it.
    #[test]
    fn a_firewall_rule_is_undone_by_removing_it() {
        let mut report = report(
            "firewall.allow",
            &[(
                "firewall:allow tcp 22 in any -",
                Some("absent"),
                Some("present"),
            )],
        );
        let mut marker = IrreversibleEntry::new(Irreversible::ExternalEffect);
        marker.detail = Some("admin:firewall:nftables:nurt".to_owned());
        assert!(is_inverse_marker(&marker));
        report.irreversible.push(marker);
        assert_eq!(
            programs(derive(&report)),
            [
                "firewall.remove \"22\" protocol: tcp direction: inbound action: allow backend: nftables table: \"nurt\""
            ]
        );
    }

    /// Covers the case: setting the clock stays irreversible and other effects are left alone.
    #[test]
    fn setting_the_clock_stays_irreversible_and_other_effects_are_left_alone() {
        let report_of = |kind: &str, path: &str| report(kind, &[(path, None, Some("x"))]);
        assert!(matches!(
            derive(&report_of("clock.set", "clock:time")),
            Derived::Irreversible(_)
        ));
        let plain = IrreversibleEntry::new(Irreversible::ExternalEffect);
        assert!(!is_inverse_marker(&plain));
    }

    /// Covers the case: install of a new package is undone by remove.
    #[test]
    fn install_of_a_new_package_is_undone_by_remove() {
        let mut report = report("package.install", &[("package:jq", None, Some("1.7"))]);
        let mut marker = IrreversibleEntry::new(Irreversible::PackageChanged);
        marker.detail = Some("apt".to_owned());
        report.irreversible.push(marker);
        assert_eq!(
            programs(derive(&report)),
            ["package.remove [\"jq\"] manager: apt"]
        );
    }

    /// Covers the case: a version that the repository no longer offers is irreversible.
    #[test]
    fn a_version_that_the_repository_no_longer_offers_is_irreversible() {
        let mut report = report("package.remove", &[("package:jq", Some("1.7"), None)]);
        let mut marker = IrreversibleEntry::new(Irreversible::PackageChanged);
        marker.detail = Some("apt".to_owned());
        report.irreversible.push(marker);
        assert!(matches!(
            derive_with(&report, &|_, _, _| false),
            Derived::Irreversible(_)
        ));
        assert_eq!(
            programs(derive_with(&report, &|manager, name, version| {
                manager == "apt" && name == "jq" && version == "1.7"
            })),
            ["package.install [\"jq\"] version: \"1.7\" manager: apt"]
        );
    }

    /// Covers the case: a version is found in the listing of each package manager.
    #[test]
    fn a_version_is_found_in_the_listing_of_each_package_manager() {
        let apt = " jq | 1.7.1-3 | http://archive.example/ubuntu noble/main amd64 Packages\n";
        assert!(lists_version(apt, "1.7.1-3"));
        assert!(!lists_version(apt, "1.7.1"));
        let dnf = "Available Packages\njq.x86_64    1.6-17.el9    appstream\n";
        assert!(lists_version(dnf, "1.6-17.el9"));
        let winget = "Found jq [jqlang.jq]\nVersion\n-------\n1.7.1\n1.7\n1.6\n";
        assert!(lists_version(winget, "1.7"));
        assert!(!lists_version(winget, "1.5"));
        let choco = "jq|1.7.1\njq|1.6\n";
        assert!(lists_version(choco, "1.6"));
        assert!(!lists_version(choco, "1.7"));
        assert!(!lists_version("", "1.7"));
    }

    /// Covers the case: a program that cannot start lists no version.
    #[test]
    fn a_program_that_cannot_start_lists_no_version() {
        assert_eq!(listing_of("nurt-no-such-package-manager", &["list"]), None);
        assert!(!repository_offers("zypper", "jq", "1.7"));
    }

    /// Covers the case: an upgrade loses only the packages that are no longer offered.
    #[test]
    fn an_upgrade_loses_only_the_packages_that_are_no_longer_offered() {
        let mut report = report(
            "package.upgrade",
            &[
                ("package:a", Some("1"), Some("2")),
                ("package:b", Some("5"), Some("6")),
            ],
        );
        let mut marker = IrreversibleEntry::new(Irreversible::PackageChanged);
        marker.detail = Some("apt".to_owned());
        report.irreversible.push(marker);
        match derive_with(&report, &|_, name, _| name == "a") {
            Derived::Partial {
                programs,
                irreversible,
            } => {
                assert_eq!(
                    programs,
                    ["package.install [\"a\"] version: \"1\" manager: apt"]
                );
                assert_eq!(irreversible.len(), 1);
                assert!(irreversible[0].contains("`b`"));
            }
            other => panic!("{other:?}"),
        }
    }

    /// Covers the case: install that changed the version reinstalls the recorded one.
    #[test]
    fn install_that_changed_the_version_reinstalls_the_recorded_one() {
        let report = report(
            "package.install",
            &[("package:jq", Some("1.6"), Some("1.7"))],
        );
        assert_eq!(
            programs(derive(&report)),
            ["package.install [\"jq\"] version: \"1.6\""]
        );
    }

    /// Covers the case: install that changed nothing leaves nothing to undo.
    #[test]
    fn install_that_changed_nothing_leaves_nothing_to_undo() {
        let report = report(
            "package.install",
            &[("package:jq", Some("1.7"), Some("1.7"))],
        );
        assert_eq!(derive(&report), Derived::None);
    }

    /// Covers the case: remove is undone by install of the recorded version.
    #[test]
    fn remove_is_undone_by_install_of_the_recorded_version() {
        let report = report("package.remove", &[("package:jq", Some("1.7"), None)]);
        assert_eq!(
            programs(derive(&report)),
            ["package.install [\"jq\"] version: \"1.7\""]
        );
    }

    /// Covers the case: upgrade restores the versions of every package.
    #[test]
    fn upgrade_restores_the_versions_of_every_package() {
        let report = report(
            "package.upgrade",
            &[
                ("package:a", Some("1"), Some("2")),
                ("package:b", Some("5"), Some("5")),
                ("package:c", Some("3.1"), Some("3.2")),
            ],
        );
        assert_eq!(
            programs(derive(&report)),
            [
                "package.install [\"a\"] version: \"1\"",
                "package.install [\"c\"] version: \"3.1\""
            ]
        );
    }

    /// Covers the case: a name that needs escapes is irreversible.
    #[test]
    fn a_name_that_needs_escapes_is_irreversible() {
        let report = report("package.remove", &[("package:we ird", Some("1"), None)]);
        assert!(matches!(derive(&report), Derived::Irreversible(_)));
    }

    /// Covers the case: services get the opposite command.
    #[test]
    fn services_get_the_opposite_command() {
        let started = report(
            "start",
            &[("service:nginx", Some("stopped"), Some("running"))],
        );
        assert_eq!(
            programs(derive(&started)),
            ["services name: \"nginx\" |> stop"]
        );
        let stopped = report(
            "stop",
            &[("service:nginx", Some("running"), Some("stopped"))],
        );
        assert_eq!(
            programs(derive(&stopped)),
            ["services name: \"nginx\" |> start"]
        );
        let enabled = report(
            "enable",
            &[("service:cron", Some("disabled"), Some("automatic"))],
        );
        assert_eq!(
            programs(derive(&enabled)),
            ["services name: \"cron\" |> disable"]
        );
        let disabled = report(
            "disable",
            &[("service:cron", Some("automatic"), Some("disabled"))],
        );
        assert_eq!(
            programs(derive(&disabled)),
            ["services name: \"cron\" |> enable"]
        );
    }

    /// Covers the case: a service that already held the state has nothing to undo.
    #[test]
    fn a_service_that_already_held_the_state_has_nothing_to_undo() {
        let report = report(
            "start",
            &[("service:nginx", Some("running"), Some("running"))],
        );
        assert_eq!(derive(&report), Derived::None);
    }

    /// Covers the case: a start type without a command is irreversible.
    #[test]
    fn a_start_type_without_a_command_is_irreversible() {
        let report = report(
            "enable",
            &[("service:cron", Some("manual"), Some("automatic"))],
        );
        assert!(matches!(derive(&report), Derived::Irreversible(_)));
    }

    /// Covers the case: administration commands derive their inverse from the recorded states.
    #[test]
    fn administration_commands_derive_their_inverse_from_the_recorded_states() {
        let created = report(
            "accounts.create",
            &[(
                "account:nurt-test-a",
                None,
                Some("{\"groups\":[],\"comment\":\"\",\"locked\":false}"),
            )],
        );
        assert_eq!(
            programs(derive(&created)),
            ["accounts.remove name: \"nurt-test-a\" keep_home: true"]
        );
        let mounted = report(
            "mount",
            &[("mount:/mnt/x", None, Some("{\"device\":\"/dev/loop1\"}"))],
        );
        assert_eq!(programs(derive(&mounted)), ["unmount target: \"/mnt/x\""]);
        let tuned = report(
            "sysctl.set",
            &[("sysctl:vm.swappiness", Some("60"), Some("10"))],
        );
        assert_eq!(
            programs(derive(&tuned)),
            ["sysctl.set key: \"vm.swappiness\" value: \"60\""]
        );
        let formatted = report(
            "disks.format",
            &[("disk:/dev/loop1", Some("[]"), Some("file system ext4"))],
        );
        assert!(matches!(derive(&formatted), Derived::Irreversible(_)));
        let unchanged = report("accounts.create", &[]);
        assert_eq!(derive(&unchanged), Derived::None);
    }

    /// Covers the case: restart is irreversible.
    #[test]
    fn restart_is_irreversible() {
        let report = report(
            "restart",
            &[("service:nginx", Some("running"), Some("running"))],
        );
        assert!(matches!(derive(&report), Derived::Irreversible(_)));
    }

    /// Covers the case: previews failures and other commands derive nothing.
    #[test]
    fn previews_failures_and_other_commands_derive_nothing() {
        let mut preview = report("start", &[("service:a", Some("stopped"), Some("running"))]);
        preview.op = None;
        assert_eq!(derive(&preview), Derived::None);
        let mut failed = report("start", &[("service:a", Some("stopped"), Some("running"))]);
        failed.status = ReportStatus::Failed;
        assert_eq!(derive(&failed), Derived::None);
        let other = report("write", &[("/etc/x", None, None)]);
        assert_eq!(derive(&other), Derived::None);
    }

    /// Covers the case: the standing of an entry follows its inverse programs and its items.
    #[test]
    fn the_standing_of_an_entry_follows_its_inverse_programs_and_its_items() {
        let kept = |undone| InverseOperation {
            op: 7,
            kind: "unmount".to_owned(),
            programs: vec!["mount \"/mnt/a\"".to_owned()],
            undone,
            elevated: false,
            restores: None,
            companion: None,
        };
        // Inverse programs that wait to run, and items of the log.
        assert_eq!(Standing::of(0, Some(&kept(false))), Standing::Restorable);
        assert_eq!(Standing::of(3, None), Standing::Restorable);
        // The programs ran: the log still lists the entry as available.
        assert_eq!(Standing::of(0, Some(&kept(true))), Standing::Undone);
        assert_eq!(Standing::of(3, Some(&kept(true))), Standing::Undone);
        // An irreversible `restart`: no items and no programs.
        assert_eq!(Standing::of(0, None), Standing::Nothing);
    }

    /// Covers the case: the log returns the newest line until the entry is undone.
    #[test]
    fn the_log_returns_the_newest_line_until_the_entry_is_undone() {
        let dir = tempfile::tempdir().unwrap();
        let log = InverseLog::in_state(dir.path());
        let entry = |programs: &[&str], undone| InverseOperation {
            op: 4,
            kind: "start".to_owned(),
            programs: programs.iter().map(|p| (*p).to_owned()).collect(),
            undone,
            elevated: false,
            restores: None,
            companion: None,
        };
        assert!(log.find(4).is_none());
        log.append(&entry(&["a"], false)).unwrap();
        assert_eq!(log.find(4).unwrap().programs, ["a"]);
        log.append(&entry(&["a"], true)).unwrap();
        assert!(log.find(4).is_none());
        // The undone line stays readable: `history` shows the entry as undone.
        assert!(log.newest(4).unwrap().undone);
        assert!(log.newest(5).is_none());
    }

    /// Covers the case: the answer of an undo is the last program that wrote an entry.
    #[test]
    fn the_answer_of_an_undo_is_the_last_program_that_wrote_an_entry() {
        let has_entry = |item: &(u8, bool)| item.1;
        assert_eq!(
            answer_of(vec![(1, true), (2, true), (3, false)], has_entry),
            Some((2, true))
        );
        assert_eq!(
            answer_of(vec![(1, false), (2, false)], has_entry),
            Some((2, false))
        );
        assert_eq!(answer_of(Vec::<(u8, bool)>::new(), has_entry), None);
    }

    /// Covers the case: a line of an older version has no companion.
    #[test]
    fn a_line_of_an_older_version_has_no_companion() {
        let line = r#"{"op":7,"kind":"start","programs":["stop"],"undone":false}"#;
        let entry: InverseOperation = serde_json::from_str(line).unwrap();
        assert_eq!(entry.companion, None);
        let kept = InverseOperation {
            companion: Some(9),
            ..entry
        };
        let text = serde_json::to_string(&kept).unwrap();
        assert!(text.contains(r#""companion":9"#), "{text}");
    }

    /// Covers the case: a change that edited a file has its entry as companion.
    #[test]
    fn a_change_that_edited_a_file_has_its_entry_as_companion() {
        let mut edited = report(
            "sysctl.set",
            &[("sysctl:vm.swappiness", Some("60"), Some("7"))],
        );
        edited.changes.push(Change::new(
            "/etc/sysctl.d/90-nurt.conf",
            ChangeAction::Modify,
        ));
        let states_only = report(
            "sysctl.set",
            &[("sysctl:vm.swappiness", Some("60"), Some("7"))],
        );
        assert!(edited_files(&edited));
        assert!(!edited_files(&states_only));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
