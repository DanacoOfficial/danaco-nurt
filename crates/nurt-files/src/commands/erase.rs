// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-files::commands::erase
// Responsibility:   `erase`: permanent removal of files and directory trees without the log, in one approved call with an optional confirmation token.
// Dependencies:     nurt_contracts, nurt_report, serde_json, sha2
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `erase`: permanent removal of files and directory trees without the
//! trash, in one call.
//!
//! `remove` keeps what it removes in the log, which is slow for large
//! sets and frees no disk space. `erase` keeps nothing: the log records
//! the operation (command, targets, counters, session) and marks it
//! irreversible, and `undo` of that entry refuses.
//!
//! `erase` is a critical command: a call without `preview` needs the approval
//! of the call (`approve: true`) and otherwise stops with `E_APPROVAL_REQUIRED`
//! and the plan of the removal, as a preview shows it. The targets are
//! scanned and checked, and an approved call removes them at once; the result
//! gives what was removed permanently (the numbers, the size and the absolute
//! paths) and that `undo` cannot bring it back. A preview (`preview: true`)
//! shows the same without removing anything and needs no approval. The
//! optional `confirm` token binds a call to a known set of targets: it is
//! computed from the canonical list of the targets, the numbers of files,
//! directories and links, the total size and the newest modification time. A
//! call with `confirm` removes the targets only while its token matches; any
//! other token refuses with `E_CONFIRM` and the current token. The scan is
//! repeated in the apply step, directly before the first removal, and a set
//! that changed since the plan refuses the same way.
//!
//! Targets that are refused outright, never skipped silently: the root of a
//! file system, a mount point, the home directory of the account (and its
//! parents), a system directory (and what lies in it), the state and the
//! log directories of the product and a relative path. Links are not
//! followed: a link is removed as a link. With `one_filesystem: true` an
//! entry on another file system below a target is not removed and counted;
//! the directories on the way to it stay.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;

use nurt_contracts::env::Os;
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::fs::{AbsPath, Etag, FileKind, FileMeta, Follow, Fs, FsErrorKind};
use nurt_contracts::log::{Expect, FileOp, MutationTx, TargetSpec};
use nurt_contracts::record::Change;
use nurt_contracts::report::{Irreversible, IrreversibleEntry, Notable, NotableEntry, tree_flags};
use nurt_contracts::stage::{
    BoundArgs, EffectOutcome, EffectPlan, EffectStage, ExecCtx, InputKinds, StageDescriptor,
    StageImpl, StageInput,
};
use nurt_contracts::value::{RecordKind, Size, Value};
use serde_json::{Value as Json, json};
use sha2::{Digest, Sha256};

use super::conflict::{
    CHECKPOINT_INTERVAL, Source, child, count, effect_output, flag, input_kind_error,
    missing_state, type_error,
};
use crate::common::mutation::{applied_change, planned_change};
use crate::common::params::{OnMissing, on_missing_param};
use crate::common::path::{PATH_FIELD, path_list_arg_for_change};
use crate::common::protect;

const COMMAND: &str = "erase";
const PATH: &str = "path";
const CONFIRM: &str = "confirm";
const ONE_FILESYSTEM: &str = "one_filesystem";

/// Largest number of targets that the `fix` of `E_CONFIRM` writes out; a
/// program with more targets gives the token only.
const FIX_MAX_PATHS: usize = 100;

/// Version of the canonical text the token is computed from.
const TOKEN_VERSION: &str = "nurt-erase/1";

/// Number of hexadecimal digits of the token.
const TOKEN_DIGITS: usize = 16;

/// Number of entries listed as largest or as a sample.
const SAMPLE: usize = 5;

/// Names of the directories of the log of the product; a tree that holds
/// one of them is never erased, because its removal would destroy the log
/// of the volume.
const TRASH_NAMES: [&str; 6] = [
    ".nurt",
    ".nurt.noindex",
    ".nurt.trash",
    "nurt.log",
    "nurt.trash",
    ".nurt-rescue",
];

/// Errors of the log that end the whole operation: the transaction cannot
/// be used after them.
const FATAL: [ErrorCode; 5] = [
    ErrorCode::RollbackFailed,
    ErrorCode::RolledBack,
    ErrorCode::StageFailed,
    ErrorCode::Cancelled,
    ErrorCode::TrashCorrupt,
];

/// Stage of `erase` for paths and entries.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Erase;

/// Stages of this module.
pub(crate) fn stages() -> Vec<Arc<dyn StageImpl>> {
    vec![Arc::new(Erase)]
}

impl StageImpl for Erase {
    /// Returns the descriptor of the stage.
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: COMMAND.to_owned(),
            source: true,
            input: InputKinds::Only(vec![RecordKind::Entry]),
        }
    }

    /// Returns the stage as an effect stage.
    fn as_effect(&self) -> Option<&dyn EffectStage> {
        Some(self)
    }
}

/// Counters of a set of entries.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Totals {
    files: u64,
    directories: u64,
    links: u64,
    bytes: u64,
}

impl Totals {
    /// Adds the other totals to these totals.
    fn add(&mut self, other: Totals) {
        self.files = self.files.saturating_add(other.files);
        self.directories = self.directories.saturating_add(other.directories);
        self.links = self.links.saturating_add(other.links);
        self.bytes = self.bytes.saturating_add(other.bytes);
    }

    /// Returns the totals as text.
    fn text(self) -> String {
        format!(
            "{} files, {} directories and {} links ({})",
            self.files,
            self.directories,
            self.links,
            human_size(self.bytes)
        )
    }
}

/// One target of the removal: an entry that is removed as one unit, with
/// everything below it.
#[derive(Debug, Clone)]
struct Item {
    path: AbsPath,
    kind: FileKind,
    etag: Etag,
    totals: Totals,
    files_inside: u64,
    directories_inside: u64,
}

/// Result of the scan of the targets.
#[derive(Debug, Clone, Default)]
struct Scan {
    /// Present targets in canonical order, without the ones inside another.
    roots: Vec<AbsPath>,
    /// Units that are removed, in canonical order.
    items: Vec<Item>,
    totals: Totals,
    newest_ns: i64,
    other_filesystem: u64,
    missing: u64,
    /// Entries that cannot be read for lack of permission: they and the
    /// directories that hold them stay.
    unreadable: u64,
    /// The first of them, as paths.
    unreadable_sample: Vec<String>,
}

impl Scan {
    /// Confirmation token of the scan: the first digits of the SHA-256 of the
    /// canonical list of the targets, the counters, the total size and the
    /// newest modification time.
    fn token(&self, one_filesystem: bool) -> String {
        let mut hasher = Sha256::new();
        hasher.update(TOKEN_VERSION.as_bytes());
        hasher.update(b"\n");
        for root in &self.roots {
            hasher.update(root.to_language_string().as_bytes());
            hasher.update(b"\n");
        }
        let numbers = [
            ("files", self.totals.files),
            ("directories", self.totals.directories),
            ("links", self.totals.links),
            ("bytes", self.totals.bytes),
            ("other_filesystem", self.other_filesystem),
            ("unreadable", self.unreadable),
        ];
        for (name, value) in numbers {
            hasher.update(format!("{name}={value}\n").as_bytes());
        }
        hasher.update(format!("newest={}\n", self.newest_ns).as_bytes());
        hasher.update(format!("one_filesystem={one_filesystem}\n").as_bytes());
        let digest = hasher.finalize();
        digest
            .iter()
            .take(TOKEN_DIGITS / 2)
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }

    /// The largest units by size, largest first.
    fn largest(&self) -> Vec<&Item> {
        let mut items: Vec<&Item> = self.items.iter().collect();
        items.sort_by(|left, right| {
            right
                .totals
                .bytes
                .cmp(&left.totals.bytes)
                .then_with(|| left.path.cmp(&right.path))
        });
        items.truncate(SAMPLE);
        items
    }
}

/// Private state of the plan.
#[derive(Debug)]
struct EraseState {
    scan: Scan,
    token: String,
    requested: Vec<AbsPath>,
    on_missing: OnMissing,
    one_filesystem: bool,
}

impl EffectStage for Erase {
    /// Plans the effect of the stage.
    fn plan<'a>(
        &'a self,
        args: &'a BoundArgs,
        input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<EffectPlan> {
        let fs = ctx.require_fs()?;
        let on_missing = on_missing_param(args)?;
        let one_filesystem = flag(args, ONE_FILESYSTEM, true)?;
        let confirm = confirm_arg(args)?;
        let requested = read_paths(args, input, ctx)?;
        let scan = Scanner::new(fs, ctx, one_filesystem).run(&requested, on_missing)?;
        let token = scan.token(one_filesystem);
        let state = EraseState {
            scan,
            token,
            requested,
            on_missing,
            one_filesystem,
        };
        if let Some(given) = confirm.as_deref()
            && !state.scan.items.is_empty()
            && given != state.token
        {
            return Err(confirm_error(&state, given));
        }
        Ok(state.into_plan())
    }

    /// Applies the planned effect of the stage.
    fn apply<'a>(
        &'a self,
        _args: &'a BoundArgs,
        mut plan: EffectPlan,
        tx: &mut dyn MutationTx,
        ctx: &'a ExecCtx,
    ) -> Result<EffectOutcome<'a>> {
        let fs = ctx.require_fs()?;
        let state = plan
            .take_state::<EraseState>()
            .ok_or_else(|| missing_state(COMMAND))?;
        let again =
            Scanner::new(fs, ctx, state.one_filesystem).run(&state.requested, state.on_missing)?;
        let token = again.token(state.one_filesystem);
        if token != state.token {
            let state_token = state.token.clone();
            let current = EraseState {
                scan: again,
                token,
                ..state
            };
            return Err(confirm_error(&current, &state_token));
        }
        let mut notable = plan.notable;
        let result = remove_items(&state.scan, tx, ctx)?;
        let not_erased = count(result.failed.len()).saturating_add(state.scan.unreadable);
        if not_erased > 0 {
            notable.push(NotableEntry {
                count: Some(not_erased),
                detail: Some(failure_detail(
                    &result.failed,
                    &state.scan.unreadable_sample,
                    not_erased,
                )),
                ..NotableEntry::new(Notable::PermissionDeniedSkipped)
            });
        }
        let summary = [
            ("erased", count(result.changes.len())),
            ("files", result.totals.files),
            ("directories", result.totals.directories),
            ("links", result.totals.links),
            ("bytes", result.totals.bytes),
            ("missing", state.scan.missing),
            ("not_erased", not_erased),
            ("other_filesystem", state.scan.other_filesystem),
        ];
        let output = effect_output(COMMAND, tx, &result.changes, &notable, &summary);
        let mut outcome = EffectOutcome::new(output);
        outcome.changes = result.changes;
        outcome.notable = notable;
        Ok(outcome)
    }
}

impl EraseState {
    /// The plan of a confirmed call: one planned change per unit.
    fn into_plan(self) -> EffectPlan {
        let mut notable = Vec::new();
        if self.scan.items.is_empty() {
            notable.push(NotableEntry::new(Notable::NothingMatched));
        }
        if self.scan.other_filesystem > 0 {
            notable.push(NotableEntry {
                count: Some(self.scan.other_filesystem),
                detail: Some(
                    "entries on another file system below a target were not erased: `one_filesystem` is true"
                        .to_owned(),
                ),
                ..NotableEntry::new(Notable::Ignored)
            });
        }
        let changes: Vec<Change> = self.scan.items.iter().map(planned).collect();
        let bulk = self.scan.items.len() > 1;
        let irreversible = (!self.scan.items.is_empty()).then(|| IrreversibleEntry {
            count: Some(count(self.scan.items.len())),
            detail: Some(format!(
                "`erase` removes {} permanently at {}: their content is deliberately not kept in the trash or anywhere else, so `undo` cannot bring it back.",
                self.scan.totals.text(),
                roots_text(&self.scan.roots),
            )),
            ..IrreversibleEntry::new(Irreversible::PreviousContentNotKept)
        });
        let mut plan = EffectPlan::new().with_state(self);
        plan.changes = changes;
        plan.notable = notable;
        plan.irreversible = irreversible.into_iter().collect();
        plan.bulk = bulk;
        plan
    }
}

/// Number of target paths that the description of the irreversible removal
/// names; the rest is counted.
const NAMED_ROOTS: usize = 3;

/// The absolute paths of the targets as text, so that the result of a
/// permanent removal names what it removed even when the text of the report
/// writes the paths under the base directory relative to it.
fn roots_text(roots: &[AbsPath]) -> String {
    let named: Vec<String> = roots
        .iter()
        .take(NAMED_ROOTS)
        .map(|root| format!("`{}`", root.to_language_string()))
        .collect();
    let more = roots.len().saturating_sub(NAMED_ROOTS);
    if more == 0 {
        named.join(", ")
    } else {
        format!("{} and {more} more", named.join(", "))
    }
}

/// Planned `change` record of a unit.
fn planned(item: &Item) -> Change {
    let mut change = planned_change(&target_of(item));
    change.size_before = Some(Size::from_bytes(item.totals.bytes));
    change.flags = tree_change_flags(item);
    change
}

/// Flags of the change of a directory removed with its content.
fn tree_change_flags(item: &Item) -> Option<Vec<String>> {
    if item.kind != FileKind::Directory {
        return None;
    }
    let mut flags = Vec::new();
    if item.files_inside + item.directories_inside > 0 {
        flags.push("recursive".to_owned());
    }
    flags.extend(tree_flags(item.files_inside, item.directories_inside));
    Some(flags)
}

/// Declaration of the removal of a unit: the entity tag seen by the scan must
/// still hold at the removal.
fn target_of(item: &Item) -> TargetSpec {
    FileOp::remove(item.path.clone())
        .expecting(Expect::Etag(item.etag.clone()))
        .size_hint(item.totals.bytes)
        .target
}

/// What the removal did.
#[derive(Debug, Default)]
struct Removal {
    changes: Vec<Change>,
    totals: Totals,
    failed: Vec<(String, String)>,
}

/// Removes the units one by one, each in its own savepoint, so that a unit
/// that cannot be removed does not stop the others.
fn remove_items(scan: &Scan, tx: &mut dyn MutationTx, ctx: &ExecCtx) -> Result<Removal> {
    let mut removal = Removal::default();
    tx.allow_incremental();
    for (index, item) in scan.items.iter().enumerate() {
        if index.is_multiple_of(CHECKPOINT_INTERVAL)
            && let Err(error) = ctx.checkpoint()
        {
            if removal.changes.is_empty() {
                return Err(error);
            }
            for rest in scan.items.iter().skip(index) {
                removal
                    .failed
                    .push((rest.path.to_language_string(), "cancelled".to_owned()));
            }
            break;
        }
        match remove_one(item, tx) {
            Ok(change) => {
                removal.totals.add(item.totals);
                removal.changes.push(change);
            }
            Err(error) if FATAL.contains(&error.code()) => return Err(error),
            Err(error) => removal.failed.push((
                item.path.to_language_string(),
                format!("{}: {}", error.code().as_str(), error.message),
            )),
        }
    }
    Ok(removal)
}

/// Removes one unit inside a savepoint. After a failure the savepoint is
/// rolled back, which leaves the transaction usable for the next unit.
fn remove_one(item: &Item, tx: &mut dyn MutationTx) -> Result<Change> {
    let operation = FileOp::remove(item.path.clone())
        .expecting(Expect::Etag(item.etag.clone()))
        .size_hint(item.totals.bytes);
    tx.savepoint();
    let attempt = (|| {
        let kept = tx
            .preserve(std::slice::from_ref(&operation.target))?
            .into_iter()
            .next()
            .ok_or_else(|| {
                Error::new(
                    ErrorCode::StageFailed,
                    "the trash declared no target for the removal",
                )
            })?;
        let applied = tx.apply(kept.index, operation.mutation.clone())?;
        Ok((kept, applied))
    })();
    match attempt {
        Ok((kept, applied)) => {
            tx.release_savepoint();
            let log = applied_change(&operation.target, &kept, &applied);
            Ok(Change {
                size_before: Some(Size::from_bytes(item.totals.bytes)),
                flags: tree_change_flags(item),
                ..log
            })
        }
        Err(error) => {
            tx.rollback_to_savepoint()?;
            Err(error)
        }
    }
}

/// Entries that were not erased, as text for the notable entry: the ones
/// that failed to be removed, then the ones that could not be read, up to
/// [`SAMPLE`] in all, and the number of the rest.
fn failure_detail(failed: &[(String, String)], unreadable: &[String], total: u64) -> String {
    let mut parts: Vec<String> = failed
        .iter()
        .map(|(path, reason)| format!("{path} ({reason})"))
        .chain(
            unreadable
                .iter()
                .map(|path| format!("{path} (cannot be read: permission denied)")),
        )
        .take(SAMPLE)
        .collect();
    let listed = u64::try_from(parts.len()).unwrap_or(u64::MAX);
    if total > listed {
        parts.push(format!("and {} more", total - listed));
    }
    format!("not erased: {}", parts.join(", "))
}

/// Value of `confirm` without the surrounding white space; `None` without a
/// value, so that an empty value matches no token.
fn confirm_arg(args: &BoundArgs) -> Result<Option<String>> {
    match args.value(CONFIRM) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Text(text)) => Ok(Some(text.trim().to_owned())),
        Some(_) => Err(type_error(COMMAND, CONFIRM, "a text")),
    }
}

/// Paths to erase: the paths of the source form, which must be absolute, or
/// the paths of the input entries.
fn read_paths(args: &BoundArgs, input: StageInput<'_>, ctx: &ExecCtx) -> Result<Vec<AbsPath>> {
    if input.is_none() {
        args.require(PATH)?;
        require_absolute(args)?;
        return path_list_arg_for_change(args, PATH, ctx);
    }
    let mut paths = Vec::new();
    for (index, item) in input.into_records()?.enumerate() {
        if index.is_multiple_of(CHECKPOINT_INTERVAL) {
            ctx.checkpoint()?;
        }
        let record = item?;
        if record.kind != RecordKind::Entry {
            return Err(input_kind_error(COMMAND, &record));
        }
        paths.push(Source::from_record(record, ctx)?.path);
    }
    Ok(paths)
}

/// Fails for a path written without a root: the target of a permanent
/// removal is never decided by a base directory.
fn require_absolute(args: &BoundArgs) -> Result<()> {
    let written: Vec<&Value> = match args.value(PATH) {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::List(items)) => items.iter().collect(),
        Some(other) => vec![other],
    };
    for value in written {
        if let Value::Path(text) | Value::Text(text) = value
            && !Path::new(text).is_absolute()
        {
            return Err(Error::new(
                ErrorCode::PathRelative,
                format!(
                    "`erase` takes absolute paths only: `{text}` is relative; write the full path"
                ),
            )
            .with_found(text.as_str())
            .with_problem("relative_path"));
        }
    }
    Ok(())
}

/// `E_CONFIRM`: the confirmation `given` does not match the targets as they
/// are now.
fn confirm_error(state: &EraseState, given: &str) -> Error {
    let scan = &state.scan;
    let summary = scan.totals.text();
    let message = format!(
        "the confirmation does not match the targets as they are now ({summary}): the set of entries changed or the token belongs to other targets; `erase` removes them permanently without keeping them in the trash, so `undo` cannot bring them back; nothing was removed; repeat the call with `confirm: \"{}\"` to remove them",
        state.token
    );
    let largest: Vec<Json> = scan
        .largest()
        .into_iter()
        .map(|item| json!({ "path": item.path.to_language_string(), "bytes": item.totals.bytes }))
        .collect();
    let mut error = Error::new(ErrorCode::Confirm, message)
        .with_problem("confirmation_stale")
        .with_detail("token", Json::from(state.token.clone()))
        .with_detail("irreversible", Json::from(true))
        .with_detail("files", Json::from(scan.totals.files))
        .with_detail("directories", Json::from(scan.totals.directories))
        .with_detail("links", Json::from(scan.totals.links))
        .with_detail("bytes", Json::from(scan.totals.bytes))
        .with_detail("targets", Json::from(count(scan.items.len())))
        .with_detail("largest", Json::Array(largest));
    if scan.other_filesystem > 0 {
        error = error.with_detail("other_filesystem", Json::from(scan.other_filesystem));
    }
    if scan.unreadable > 0 {
        error = error.with_detail("unreadable", Json::from(scan.unreadable));
    }
    error = error.with_found(given);
    for item in scan.items.iter().take(SAMPLE) {
        error = error.with_sample(item.path.to_language_string());
    }
    if state.scan.roots.len() <= FIX_MAX_PATHS {
        error = error.with_fix(fix_program(state));
    }
    error
}

/// The program that repeats the call with the current token.
fn fix_program(state: &EraseState) -> String {
    let mut program = String::from(COMMAND);
    for root in &state.scan.roots {
        program.push(' ');
        program.push_str(&quote(&root.to_language_string()));
    }
    if !state.one_filesystem {
        program.push_str(" one_filesystem: false");
    }
    if state.on_missing == OnMissing::Error {
        program.push_str(" on_missing: error");
    }
    program.push_str(" confirm: ");
    program.push_str(&quote(&state.token));
    program
}

/// Text in double quotes with `\` and `"` escaped.
fn quote(text: &str) -> String {
    let mut quoted = String::with_capacity(text.len() + 2);
    quoted.push('"');
    for character in text.chars() {
        if matches!(character, '\\' | '"') {
            quoted.push('\\');
        }
        quoted.push(character);
    }
    quoted.push('"');
    quoted
}

/// Size in the largest binary unit that keeps one digit before the point.
fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    match UNITS.get(unit) {
        Some(name) if unit > 0 => format!("{value:.1} {name}"),
        _ => format!("{bytes} B"),
    }
}

/// `E_INVALID_VALUE` for a target that `erase` refuses.
fn protected(path: &AbsPath, problem: &str, why: &str) -> Error {
    let text = path.to_language_string();
    Error::new(
        ErrorCode::InvalidValue,
        format!("`{text}` {why}: `erase` refuses it; nothing was removed"),
    )
    .with_problem(problem)
    .with_found(text.as_str())
    .with_detail(PATH_FIELD, Json::from(text))
}

/// Refuses the targets that must never be erased: the protected paths shared
/// by every command that removes, and, because `erase` cannot be undone, also
/// everything that lies in a system directory.
fn check_protected(ctx: &ExecCtx, path: &AbsPath) -> Result<()> {
    protect::lexical(ctx, path)?;
    if is_system_path(ctx.host().info().os, &path.to_language_string()) {
        return Err(protected(
            path,
            "system_path",
            "is a system path or lies in one",
        ));
    }
    Ok(())
}

/// System directories of Linux, as the rule `system_path` of the report
/// defines them. `erase` repeats the list because the crate of the report
/// belongs to another area of the crate graph; the two lists change together.
const LINUX_SYSTEM: &[&str] = &[
    "/etc", "/usr", "/bin", "/sbin", "/lib", "/lib32", "/lib64", "/boot", "/sys", "/proc",
];

/// System directories of macOS.
const MACOS_SYSTEM: &[&str] = &[
    "/etc",
    "/usr",
    "/bin",
    "/sbin",
    "/System",
    "/Library",
    "/private/etc",
];

/// System directories of Windows; a trailing `*` matches any suffix of the
/// last component.
const WINDOWS_SYSTEM: &[&str] = &["C:/Windows", "C:/Program Files*", "C:/ProgramData"];

/// Whether the canonical path (`/` as separator, absolute, upper-case drive
/// letter on Windows) is a system directory of the host or lies in one. Names
/// are compared without regard to letter case on Windows and macOS.
fn is_system_path(os: Os, path: &str) -> bool {
    let (list, fold) = match os {
        Os::Windows => (WINDOWS_SYSTEM, true),
        Os::Macos => (MACOS_SYSTEM, true),
        _ => (LINUX_SYSTEM, false),
    };
    let same = |left: &str, right: &str| {
        if fold {
            left.to_lowercase() == right.to_lowercase()
        } else {
            left == right
        }
    };
    let components: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
    let leading = path.starts_with('/');
    list.iter().any(|pattern| {
        let wanted: Vec<&str> = pattern.split('/').filter(|part| !part.is_empty()).collect();
        if pattern.starts_with('/') != leading || components.len() < wanted.len() {
            return false;
        }
        wanted
            .iter()
            .zip(&components)
            .enumerate()
            .all(|(index, (want, have))| {
                match want.strip_suffix('*').filter(|_| index + 1 == wanted.len()) {
                    Some(stem) => have.to_lowercase().starts_with(&stem.to_lowercase()),
                    None => same(want, have),
                }
            })
    })
}

/// Tells whether `name` is the name of a trash directory.
fn is_trash_name(name: &std::ffi::OsStr) -> bool {
    name.to_str()
        .is_some_and(|text| TRASH_NAMES.contains(&text))
}

/// Whether the entry is the root of a mount: it lies on another device than
/// its parent, or the volume reports it as its mount point.
fn is_mount_point(
    meta: &FileMeta,
    parent: &FileMeta,
    mount: Option<&AbsPath>,
    path: &AbsPath,
) -> bool {
    meta.kind == FileKind::Directory
        && (meta.file_id.volume != parent.file_id.volume || mount == Some(path))
}

/// Scan of the targets: counts the entries, checks the targets and splits the
/// trees at the entries of other file systems.
struct Scanner<'a> {
    fs: &'a dyn Fs,
    ctx: &'a ExecCtx,
    one_filesystem: bool,
    seen: usize,
    scan: Scan,
}

/// Result of the visit of one entry.
#[derive(Debug, Clone, Copy, Default)]
struct Node {
    /// The entry and everything below it is removed as one unit.
    clean: bool,
    /// What is removed of the entry; the entry itself counts when it is clean.
    totals: Totals,
    files_inside: u64,
    directories_inside: u64,
}

impl<'a> Scanner<'a> {
    /// Creates the scanner of the tree.
    fn new(fs: &'a dyn Fs, ctx: &'a ExecCtx, one_filesystem: bool) -> Self {
        Self {
            fs,
            ctx,
            one_filesystem,
            seen: 0,
            scan: Scan::default(),
        }
    }

    /// Scans the targets given, in canonical order.
    fn run(mut self, requested: &[AbsPath], on_missing: OnMissing) -> Result<Scan> {
        let mut present: Vec<(AbsPath, FileMeta)> = Vec::new();
        for path in requested {
            check_protected(self.ctx, path)?;
        }
        for root in canonical(requested) {
            match self.fs.metadata(&root, Follow::NoFollow) {
                Ok(meta) => present.push((root, meta)),
                Err(error) if error.kind == FsErrorKind::NotFound => match on_missing {
                    OnMissing::Skip => self.scan.missing += 1,
                    OnMissing::Error => return Err(missing_error(&root)),
                },
                Err(error) => return Err(error.into()),
            }
        }
        for (root, meta) in &present {
            self.check_mount_point(root, meta)?;
        }
        for (root, meta) in present {
            let node = self.visit(&root, &meta, meta.file_id.volume)?;
            if node.clean {
                self.push(root.clone(), &meta, node);
            }
            self.scan.roots.push(root);
        }
        Ok(self.scan)
    }

    /// Checks that the root is not a mount point when one file system is required.
    fn check_mount_point(&self, root: &AbsPath, meta: &FileMeta) -> Result<()> {
        let Some(parent) = root.parent() else {
            return Ok(());
        };
        let parent_meta = self.fs.metadata(&parent, Follow::NoFollow)?;
        let mount = self.fs.volume(root).ok().map(|volume| volume.mount);
        if is_mount_point(meta, &parent_meta, mount.as_ref(), root) {
            return Err(protected(root, "mount_point", "is a mount point"));
        }
        Ok(())
    }

    /// Counts the visited entries and checks for cancellation at intervals.
    fn tick(&mut self) -> Result<()> {
        if self.seen.is_multiple_of(CHECKPOINT_INTERVAL) {
            self.ctx.checkpoint()?;
        }
        self.seen += 1;
        Ok(())
    }

    /// Visits the entry and returns its node.
    fn visit(&mut self, path: &AbsPath, meta: &FileMeta, volume: u64) -> Result<Node> {
        self.tick()?;
        self.scan.newest_ns = self.scan.newest_ns.max(meta.modified_ns);
        match meta.kind {
            FileKind::Directory => self.visit_directory(path, volume),
            FileKind::Symlink | FileKind::Junction => Ok(Node {
                clean: true,
                totals: Totals {
                    links: 1,
                    ..Totals::default()
                },
                ..Node::default()
            }),
            _ => Ok(Node {
                clean: true,
                totals: Totals {
                    files: 1,
                    bytes: meta.size,
                    ..Totals::default()
                },
                ..Node::default()
            }),
        }
    }

    /// Counts an entry that cannot be read.
    fn unreadable(&mut self, path: &AbsPath) {
        self.scan.unreadable = self.scan.unreadable.saturating_add(1);
        if self.scan.unreadable_sample.len() < SAMPLE {
            self.scan.unreadable_sample.push(path.to_language_string());
        }
    }

    /// Scans the directory `path` on `volume` and returns its node; the directory is queued as a whole only when everything inside it is clean, otherwise its clean children are queued one by one.
    ///
    /// Unreadable entries and entries on another file system, when the scan is limited to one file system, are counted and keep the directory.
    ///
    /// # Errors
    ///
    /// Returns an error when the directory or one of its entries cannot be read for a reason other than a missing permission, or when a trash directory lies inside the target.
    fn visit_directory(&mut self, path: &AbsPath, volume: u64) -> Result<Node> {
        let mut children: Vec<(AbsPath, FileMeta, Node)> = Vec::new();
        let mut kept = false;
        let listing = match self.fs.read_dir(path) {
            Ok(listing) => listing,
            Err(error) if error.kind == FsErrorKind::PermissionDenied => {
                self.unreadable(path);
                return Ok(Node::default());
            }
            Err(error) => return Err(error.into()),
        };
        for entry in listing {
            let entry = match entry {
                Ok(entry) => entry,
                Err(error) if error.kind == FsErrorKind::PermissionDenied => {
                    self.unreadable(path);
                    kept = true;
                    continue;
                }
                Err(error) => return Err(error.into()),
            };
            match self.visit_entry(path, &entry.name, volume)? {
                Visited::Gone => {}
                Visited::Kept => kept = true,
                Visited::Child(child) => children.push(*child),
            }
        }
        if !kept && children.iter().all(|(_, _, node)| node.clean) {
            return Ok(clean_directory(&children));
        }
        Ok(self.queue_clean_children(children))
    }

    /// Scans the entry `name` of the directory `path` on `volume`: a trash directory inside the
    /// target is refused; an entry that vanished is `Gone`; an entry that cannot be read or lies
    /// on another file system, when the scan is limited to one file system, keeps its directory;
    /// any other entry is visited and returned with its node.
    ///
    /// # Errors
    ///
    /// Returns an error when the entry cannot be read for a reason other than a missing permission,
    /// or when it is a trash directory.
    fn visit_entry(
        &mut self,
        path: &AbsPath,
        name: &std::ffi::OsStr,
        volume: u64,
    ) -> Result<Visited> {
        let found = child(path, name)?;
        if is_trash_name(name) && !protect::is_empty_rescue_dir(self.fs, &found) {
            return Err(protected(
                &found,
                "trash",
                "is a trash directory inside a target",
            ));
        }
        let meta = match self.probe(&found)? {
            Probe::Gone => return Ok(Visited::Gone),
            Probe::Unreadable => return Ok(Visited::Kept),
            Probe::Meta(meta) => meta,
        };
        if self.one_filesystem && meta.file_id.volume != volume {
            self.scan.other_filesystem += 1;
            return Ok(Visited::Kept);
        }
        let node = self.visit(&found, &meta, volume)?;
        Ok(Visited::Child(Box::new((found, meta, node))))
    }

    /// Reads the metadata of an entry of a directory: an entry that vanished or
    /// cannot be read is reported as such, the other failures are errors.
    fn probe(&mut self, found: &AbsPath) -> Result<Probe> {
        match self.fs.metadata(found, Follow::NoFollow) {
            Ok(meta) => Ok(Probe::Meta(meta)),
            Err(error) if error.kind == FsErrorKind::NotFound => Ok(Probe::Gone),
            Err(error) if error.kind == FsErrorKind::PermissionDenied => {
                self.unreadable(found);
                Ok(Probe::Unreadable)
            }
            Err(error) => Err(error.into()),
        }
    }

    /// The node of a directory that is not clean as a whole: its totals are the
    /// sum of its children, and the clean children are queued one by one.
    fn queue_clean_children(&mut self, children: Vec<(AbsPath, FileMeta, Node)>) -> Node {
        let mut node = Node::default();
        for (found, meta, inner) in children {
            node.totals.add(inner.totals);
            if inner.clean {
                self.push(found, &meta, inner);
            }
        }
        node
    }

    /// Adds the entry to the scan.
    fn push(&mut self, path: AbsPath, meta: &FileMeta, node: Node) {
        self.scan.totals.add(node.totals);
        self.scan.items.push(Item {
            path,
            kind: meta.kind,
            etag: meta.etag(),
            totals: node.totals,
            files_inside: node.files_inside,
            directories_inside: node.directories_inside,
        });
    }
}

/// What the scan of an entry of a directory found.
enum Visited {
    /// The entry vanished after the listing.
    Gone,
    /// The entry keeps its directory: it cannot be read or lies on another file system.
    Kept,
    /// The path, the metadata and the node of an entry that was visited.
    Child(Box<(AbsPath, FileMeta, Node)>),
}

/// What the metadata of an entry of a directory turned out to be.
enum Probe {
    /// The entry vanished after the listing.
    Gone,
    /// The entry cannot be read; it is counted and keeps its directory.
    Unreadable,
    /// The metadata of the entry.
    Meta(FileMeta),
}

/// The node of a directory in which everything is clean: it is queued as a
/// whole, with the totals and the counts of what lies inside it.
fn clean_directory(children: &[(AbsPath, FileMeta, Node)]) -> Node {
    let mut node = Node {
        clean: true,
        totals: Totals {
            directories: 1,
            ..Totals::default()
        },
        ..Node::default()
    };
    for (_, meta, inner) in children {
        node.totals.add(inner.totals);
        if meta.kind == FileKind::Directory {
            node.directories_inside += inner.directories_inside + 1;
            node.files_inside += inner.files_inside;
        } else {
            node.files_inside += 1;
        }
    }
    node
}

/// Targets in canonical order, without duplicates and without the ones that
/// lie inside another target.
fn canonical(requested: &[AbsPath]) -> Vec<AbsPath> {
    let sorted: BTreeSet<&AbsPath> = requested.iter().collect();
    let mut roots: Vec<AbsPath> = Vec::new();
    for path in sorted {
        if roots.last().is_some_and(|outer| path.starts_with(outer)) {
            continue;
        }
        roots.push(path.clone());
    }
    roots
}

/// `E_NOT_FOUND` for a target that does not exist.
fn missing_error(path: &AbsPath) -> Error {
    Error::new(
        ErrorCode::NotFound,
        format!("`{path}` does not exist: pass `on_missing: skip` to ignore missing paths"),
    )
    .with_detail(PATH_FIELD, Json::from(path.to_language_string()))
}

#[cfg(test)]
mod tests {

    use nurt_contracts::config::Config;
    use nurt_contracts::envelope::RequestOptions;
    use nurt_contracts::fs::FileId;
    use nurt_contracts::log::{LogStore, PreserveMode};
    use nurt_contracts::report::Irreversible;
    use nurt_contracts::stage::{StageData, StageImpl};
    use nurt_testkit::ctx::TestContext;
    use nurt_testkit::fixtures::begin_request;
    use nurt_testkit::vfs::{Fault, VolumeConfig};

    use super::super::conflict::testing::{
        abs, assert_untouched, choice_arg, dir, entry, file, paths_arg, run, text_arg,
    };
    use super::*;

    /// Builds the arguments of the erase command for the tests.
    fn args(paths: &[&AbsPath]) -> BoundArgs {
        BoundArgs::new(COMMAND).with(PATH, paths_arg(paths), false)
    }

    /// Builds the arguments with the confirmation token for the tests.
    fn confirmed(paths: &[&AbsPath], token: &str) -> BoundArgs {
        args(paths).with(CONFIRM, text_arg(token), false)
    }

    /// Returns the token of the confirmation error for the tests.
    fn token_of(error: &Error) -> String {
        error
            .details
            .get("token")
            .and_then(Json::as_str)
            .expect("the error carries the token")
            .to_owned()
    }

    /// The refusal of `paths` with a token that matches no targets; it carries
    /// the numbers and the current token.
    fn preview(test: &TestContext, paths: &[&AbsPath]) -> Error {
        let error = run(&Erase, test, &confirmed(paths, "0"), None).unwrap_err();
        assert_eq!(error.code(), ErrorCode::Confirm);
        error
    }

    /// Returns the confirmation token of the paths for the tests.
    fn token(test: &TestContext, paths: &[&AbsPath]) -> String {
        token_of(&preview(test, paths))
    }

    /// Three files, three directories and seven bytes.
    fn tree(test: &TestContext) -> AbsPath {
        file(test, "/data/cache/a.bin", b"aaaa");
        file(test, "/data/cache/sub/b.bin", b"bb");
        file(test, "/data/cache/sub/deep/c.bin", b"c");
        abs("/data/cache")
    }

    /// Returns the number in the details of the error for the tests.
    fn number(error: &Error, name: &str) -> u64 {
        error
            .details
            .get(name)
            .and_then(Json::as_u64)
            .expect("the error carries the number")
    }

    /// Returns the number in the summary record for the tests.
    fn summary(records: &[nurt_contracts::value::Record], name: &str) -> Option<i64> {
        let Some(Value::Map(summary)) = records.first()?.get("summary") else {
            return None;
        };
        match summary.get(name) {
            Some(Value::Int(value)) => Some(*value),
            _ => None,
        }
    }

    /// Plans and applies on `ctx`, commits and returns the handle and the
    /// records of the effect.
    fn erase_in(
        test: &TestContext,
        ctx: &ExecCtx,
        call: &BoundArgs,
        input: Option<Vec<nurt_contracts::value::Record>>,
    ) -> Result<(
        nurt_contracts::log::OpHandle,
        Vec<nurt_contracts::value::Record>,
        Vec<NotableEntry>,
    )> {
        let input = match input {
            Some(records) => {
                StageInput::records(nurt_contracts::stage::RecordStream::from_records(records))
            }
            None => StageInput::none(),
        };
        let plan = Erase.plan(call, input, ctx)?;
        let mut tx = test.log().begin(begin_request(COMMAND));
        let outcome = Erase.apply(call, plan, tx.as_mut(), ctx)?;
        let notable = outcome.notable;
        let StageData::Records(stream) = outcome.output.data else {
            panic!("an effect stage returns records");
        };
        let records = stream.collect::<Result<Vec<_>>>()?;
        let handle = tx.commit()?;
        Ok((handle, records, notable))
    }

    /// Covers the case: the descriptor takes paths and entries only.
    #[test]
    fn the_descriptor_takes_paths_and_entries_only() {
        let descriptor = Erase.descriptor();
        assert_eq!(descriptor.command, "erase");
        assert!(descriptor.source);
        assert!(descriptor.input.accepts(RecordKind::Entry));
        assert!(!descriptor.input.accepts(RecordKind::Line));
    }

    /// A call without `confirm` removes the targets at once.
    #[test]
    fn a_call_without_confirm_erases_at_once() {
        let test = TestContext::new();
        let cache = tree(&test);
        run(&Erase, &test, &args(&[&cache]), None).unwrap();
        assert!(!test.fs().exists(&cache));
    }

    /// The description of the irreversible removal names the absolute path of
    /// the target, also when the call has a base directory.
    #[test]
    fn the_plan_names_the_absolute_path_of_the_target() {
        let test = TestContext::new();
        let cache = tree(&test);
        let options = RequestOptions {
            base: Some(abs("/data").to_language_string()),
            ..RequestOptions::default()
        };
        let ctx = test
            .builder()
            .options(Arc::new(options))
            .config(Arc::new(Config::default()))
            .build();
        let plan = Erase
            .plan(&args(&[&cache]), StageInput::none(), &ctx)
            .unwrap();
        let detail = plan.irreversible[0].detail.as_deref().unwrap();
        assert!(
            detail.contains(&format!("`{}`", cache.to_language_string())),
            "{detail}"
        );
    }

    /// The paths of the targets are named up to a limit and the rest is counted.
    #[test]
    fn the_paths_of_many_targets_are_named_up_to_a_limit() {
        let roots: Vec<AbsPath> = ["/data/a", "/data/b", "/data/c", "/data/d", "/data/e"]
            .into_iter()
            .map(abs)
            .collect();
        let text = roots_text(&roots);
        assert!(text.contains(&roots[0].to_language_string()), "{text}");
        assert!(text.contains(&roots[2].to_language_string()), "{text}");
        assert!(!text.contains(&roots[3].to_language_string()), "{text}");
        assert!(text.ends_with("and 2 more"), "{text}");
        assert_eq!(roots_text(&roots[..1]).matches('`').count(), 2);
    }

    /// A token that matches no targets removes nothing and gives the numbers,
    /// the current token and the program to repeat.
    #[test]
    fn a_wrong_token_removes_nothing_and_gives_the_numbers_the_token_and_the_fix() {
        let test = TestContext::new();
        let cache = tree(&test);
        let error = preview(&test, &[&cache]);
        let token = token_of(&error);
        assert_eq!(token.len(), TOKEN_DIGITS);
        assert!(token.chars().all(|digit| digit.is_ascii_hexdigit()));
        assert_eq!(number(&error, "files"), 3);
        assert_eq!(number(&error, "directories"), 3);
        assert_eq!(number(&error, "links"), 0);
        assert_eq!(number(&error, "bytes"), 7);
        assert_eq!(number(&error, "targets"), 1);
        assert_eq!(error.problem.as_deref(), Some("confirmation_stale"));
        assert_eq!(error.sample, vec![cache.to_language_string()]);
        assert_eq!(
            error.fix,
            vec![format!(
                "erase \"{}\" confirm: \"{token}\"",
                cache.to_language_string()
            )]
        );
        let largest = error.details.get("largest").and_then(Json::as_array);
        assert_eq!(largest.map(Vec::len), Some(1));
        assert!(test.fs().exists(&cache));
        assert!(test.fs().exists(&abs("/data/cache/sub/deep/c.bin")));
        assert_untouched(&test);
    }

    /// Covers the case: the token is deterministic and depends on the targets.
    #[test]
    fn the_token_is_deterministic_and_depends_on_the_targets() {
        let test = TestContext::new();
        let cache = tree(&test);
        let other = file(&test, "/data/other/x.bin", b"x");
        let first = token(&test, &[&cache]);
        assert_eq!(first, token(&test, &[&cache]));
        assert_eq!(first, token(&test, &[&cache, &cache]));
        assert_ne!(first, token(&test, &[&other]));
        assert_ne!(first, token(&test, &[&cache, &other]));
        let nested = abs("/data/cache/sub/b.bin");
        assert_eq!(first, token(&test, &[&nested, &cache]));
    }

    /// Covers the case: a changed set invalidates the token and nothing is removed.
    #[test]
    fn a_changed_set_invalidates_the_token_and_nothing_is_removed() {
        let test = TestContext::new();
        let cache = tree(&test);
        let old = token(&test, &[&cache]);
        file(&test, "/data/cache/new.bin", b"new");
        let error = run(&Erase, &test, &confirmed(&[&cache], &old), None).unwrap_err();
        assert_eq!(error.code(), ErrorCode::Confirm);
        assert_eq!(error.problem.as_deref(), Some("confirmation_stale"));
        assert_eq!(error.found.as_deref(), Some(old.as_str()));
        let current = token_of(&error);
        assert_ne!(current, old);
        assert_eq!(number(&error, "files"), 4);
        assert!(test.fs().exists(&abs("/data/cache/new.bin")));
        assert!(test.fs().exists(&abs("/data/cache/a.bin")));
        assert_untouched(&test);
        let ctx = test.ctx();
        let (handle, _, _) = erase_in(&test, &ctx, &confirmed(&[&cache], &current), None).unwrap();
        assert!(!test.fs().exists(&cache));
        assert_eq!(handle.targets.len(), 1);
    }

    /// Covers the case: a changed size or time invalidates the token.
    #[test]
    fn a_changed_size_or_time_invalidates_the_token() {
        let test = TestContext::new();
        let cache = tree(&test);
        let old = token(&test, &[&cache]);
        test.fs()
            .write_file(&abs("/data/cache/a.bin"), b"longer content")
            .unwrap();
        assert_ne!(old, token(&test, &[&cache]));
        let after = token(&test, &[&cache]);
        test.clock().advance(std::time::Duration::from_secs(60));
        test.fs()
            .write_file(&abs("/data/cache/a.bin"), b"longer content")
            .unwrap();
        assert_ne!(after, token(&test, &[&cache]));
    }

    /// Covers the case: a token of other targets is refused.
    #[test]
    fn a_token_of_other_targets_is_refused() {
        let test = TestContext::new();
        let cache = tree(&test);
        let other = file(&test, "/data/other/x.bin", b"x");
        let token = token(&test, &[&other]);
        let error = run(&Erase, &test, &confirmed(&[&cache], &token), None).unwrap_err();
        assert_eq!(error.code(), ErrorCode::Confirm);
        assert!(test.fs().exists(&cache));
        assert!(test.fs().exists(&other));
    }

    /// Covers the case: a wrong or empty confirm is refused.
    #[test]
    fn a_wrong_or_empty_confirm_is_refused() {
        let test = TestContext::new();
        let cache = tree(&test);
        for given in ["0000000000000000", "  "] {
            let error = run(&Erase, &test, &confirmed(&[&cache], given), None).unwrap_err();
            assert_eq!(error.code(), ErrorCode::Confirm);
        }
        let call = args(&[&cache]).with(CONFIRM, choice_arg("yes"), false);
        let error = run(&Erase, &test, &call, None).unwrap_err();
        assert_eq!(error.code(), ErrorCode::Type);
        assert!(test.fs().exists(&cache));
        assert_untouched(&test);
    }

    /// Covers the case: planning with a valid token removes nothing.
    #[test]
    fn planning_with_a_valid_token_removes_nothing() {
        let test = TestContext::new();
        let cache = tree(&test);
        let token = token(&test, &[&cache]);
        let plan = Erase
            .plan(
                &confirmed(&[&cache], &token),
                StageInput::none(),
                &test.ctx(),
            )
            .unwrap();
        assert_eq!(plan.changes.len(), 1);
        assert_eq!(plan.changes[0].size_before, Some(Size::from_bytes(7)));
        assert_eq!(plan.irreversible.len(), 1);
        assert_eq!(
            plan.irreversible[0].reason,
            Irreversible::PreviousContentNotKept
        );
        let detail = plan.irreversible[0].detail.as_deref().unwrap();
        assert!(detail.contains("cannot bring it back"), "{detail}");
        assert!(test.fs().exists(&cache));
        assert_untouched(&test);
    }

    /// Checks that a matching token erases and keeps nothing in the log.
    #[allow(clippy::cognitive_complexity)] // one assertion per property of the entry, kept in one table
    #[test]
    fn a_matching_token_erases_and_keeps_nothing_in_the_log() {
        let test = TestContext::new();
        let cache = tree(&test);
        let single = file(&test, "/data/one.bin", b"12345");
        let token = token(&test, &[&cache, &single]);
        let ctx = test.ctx();
        let (handle, records, _) =
            erase_in(&test, &ctx, &confirmed(&[&cache, &single], &token), None).unwrap();
        assert!(!test.fs().exists(&cache));
        assert!(!test.fs().exists(&single));
        assert!(handle.kind.is_erase());
        assert_eq!(handle.targets.len(), 2);
        for target in &handle.targets {
            assert_eq!(target.mode, PreserveMode::None);
            assert_eq!(target.bytes_held, 0);
            assert_eq!(
                target.irreversible,
                Some(Irreversible::PreviousContentNotKept)
            );
        }
        assert!(handle.irreversible.len() >= 2);
        assert!(
            handle
                .irreversible
                .iter()
                .all(|entry| entry.reason == Irreversible::PreviousContentNotKept)
        );
        assert_eq!(summary(&records, "erased"), Some(2));
        assert_eq!(summary(&records, "files"), Some(4));
        assert_eq!(summary(&records, "directories"), Some(3));
        assert_eq!(summary(&records, "bytes"), Some(12));
        assert_eq!(summary(&records, "not_erased"), Some(0));
    }

    /// Covers the case: nothing to erase needs no confirmation.
    #[test]
    fn nothing_to_erase_needs_no_confirmation() {
        let test = TestContext::new();
        let missing = abs("/data/none");
        let ctx = test.ctx();
        let plan = Erase
            .plan(&args(&[&missing]), StageInput::none(), &ctx)
            .unwrap();
        assert!(plan.changes.is_empty());
        assert!(
            plan.notable
                .iter()
                .any(|entry| entry.code == Notable::NothingMatched)
        );
        let call = args(&[&missing]).with("on_missing", choice_arg("error"), false);
        let error = Erase.plan(&call, StageInput::none(), &ctx).unwrap_err();
        assert_eq!(error.code(), ErrorCode::NotFound);
    }

    /// Covers the case: links are erased as links and not followed.
    #[test]
    fn links_are_erased_as_links_and_not_followed() {
        let test = TestContext::new();
        let target = tree(&test);
        test.fs()
            .symlink("/data/cache", &abs("/data/link"))
            .unwrap();
        let link = abs("/data/link");
        let token = token(&test, &[&link]);
        let error = run(&Erase, &test, &confirmed(&[&link], "0"), None).unwrap_err();
        assert_eq!(number(&error, "links"), 1);
        assert_eq!(number(&error, "files"), 0);
        let ctx = test.ctx();
        erase_in(&test, &ctx, &confirmed(&[&link], &token), None).unwrap();
        assert!(!test.fs().exists(&link));
        assert!(test.fs().exists(&target));
        assert!(test.fs().exists(&abs("/data/cache/sub/deep/c.bin")));
    }

    /// Covers the case: entries of the input are erased.
    #[test]
    fn entries_of_the_input_are_erased() {
        let test = TestContext::new();
        let first = file(&test, "/data/tmp/a.tmp", b"a");
        let second = file(&test, "/data/tmp/b.tmp", b"bb");
        let keep = file(&test, "/data/tmp/keep.txt", b"k");
        let records = || vec![entry(&first), entry(&second)];
        let wrong = BoundArgs::new(COMMAND).with(CONFIRM, text_arg("0"), false);
        let error = run(&Erase, &test, &wrong, Some(records())).unwrap_err();
        assert_eq!(error.code(), ErrorCode::Confirm);
        assert_eq!(
            error.fix,
            vec![format!(
                "erase \"{}\" \"{}\" confirm: \"{}\"",
                first.to_language_string(),
                second.to_language_string(),
                token_of(&error)
            )]
        );
        let token = token_of(&error);
        let ctx = test.ctx();
        let call = BoundArgs::new(COMMAND).with(CONFIRM, text_arg(&token), false);
        let (_, records, _) = erase_in(&test, &ctx, &call, Some(records())).unwrap();
        assert!(!test.fs().exists(&first));
        assert!(!test.fs().exists(&second));
        assert!(test.fs().exists(&keep));
        assert_eq!(summary(&records, "files"), Some(2));
    }

    /// Covers the case: a record that is not an entry is refused.
    #[test]
    fn a_record_that_is_not_an_entry_is_refused() {
        let test = TestContext::new();
        let record = nurt_contracts::value::Record::new(RecordKind::Line)
            .with("path", Value::Path("/data/a".to_owned()));
        let error = run(&Erase, &test, &BoundArgs::new(COMMAND), Some(vec![record])).unwrap_err();
        assert_eq!(error.code(), ErrorCode::Type);
    }

    // The protected directories of the test are those of Unix; the Windows
    // ones are checked by `system_directories_follow_the_rule_of_the_report`
    // and by the tests of `nurt_contracts::protect`.
    #[cfg(unix)]
    #[test]
    fn protected_targets_are_refused_with_the_name_of_the_check() {
        let test = TestContext::new();
        // The home directory is the one of the host of the tests: it differs per system.
        let host_home = test
            .ctx()
            .host()
            .info()
            .home
            .to_string_lossy()
            .replace('\\', "/");
        let home = host_home
            .strip_prefix(nurt_testkit::paths::ROOT)
            .unwrap_or(&host_home)
            .to_owned();
        let home_parent = home
            .rsplit_once('/')
            .map_or("/", |(parent, _)| parent)
            .to_owned();
        let notes = format!("{home}/notes.txt");
        file(&test, &notes, b"n");
        file(&test, "/etc/hosts", b"h");
        for (path, problem) in [
            ("/", "root"),
            (home.as_str(), "home"),
            (home_parent.as_str(), "home"),
            ("/etc", "system_path"),
            ("/etc/hosts", "system_path"),
            ("/usr/local/share/x", "system_path"),
            ("/data/.nurt.trash", "trash"),
            ("/data/vol/.nurt-rescue/x", "trash"),
        ] {
            let target = abs(path);
            let error = run(&Erase, &test, &args(&[&target]), None).unwrap_err();
            assert_eq!(error.code(), ErrorCode::InvalidValue, "{path}");
            assert_eq!(error.problem.as_deref(), Some(problem), "{path}");
            assert_eq!(error.found.as_deref(), Some(path), "{path}");
        }
        assert!(test.fs().exists(&abs("/etc/hosts")));
        assert!(test.fs().exists(&abs(&notes)));
        assert_untouched(&test);
    }

    /// Covers the case: a refused target stops the whole call.
    #[cfg(unix)]
    #[test]
    fn a_refused_target_stops_the_whole_call() {
        let test = TestContext::new();
        let cache = tree(&test);
        let error = run(&Erase, &test, &args(&[&cache, &abs("/etc/hosts")]), None).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidValue);
        assert!(test.fs().exists(&cache));
    }

    /// Covers the case: the state directory and what holds it are refused.
    #[test]
    fn the_state_directory_and_what_holds_it_are_refused() {
        let test = TestContext::new();
        dir(&test, "/data/state/nurt");
        let ctx = test
            .builder()
            .state_dir(nurt_testkit::paths::abs_path("/data/state/nurt"))
            .build();
        for path in [
            "/data/state/nurt",
            "/data/state/nurt/log",
            "/data/state",
            "/data",
        ] {
            let error = Erase
                .plan(&args(&[&abs(path)]), StageInput::none(), &ctx)
                .unwrap_err();
            assert_eq!(error.code(), ErrorCode::InvalidValue, "{path}");
            assert_eq!(error.problem.as_deref(), Some("trash"), "{path}");
        }
        assert!(test.fs().exists(&abs("/data/state/nurt")));
    }

    /// Checks that a tree that holds a trash directory is refused.
    #[test]
    fn a_tree_that_holds_a_trash_directory_is_refused() {
        let test = TestContext::new();
        file(&test, "/data/vol/a.bin", b"a");
        dir(&test, "/data/vol/sub/.nurt.trash");
        let error = run(&Erase, &test, &args(&[&abs("/data/vol")]), None).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidValue);
        assert_eq!(error.problem.as_deref(), Some("trash"));
        assert!(test.fs().exists(&abs("/data/vol/a.bin")));
    }

    /// Covers the case: the preview says that undo cannot bring the targets back.
    #[test]
    fn the_preview_says_that_undo_cannot_bring_the_targets_back() {
        let test = TestContext::new();
        let cache = tree(&test);
        let error = preview(&test, &[&cache]);
        assert!(
            error.message.contains("`undo` cannot bring them back"),
            "{}",
            error.message
        );
        assert_eq!(error.details.get("irreversible"), Some(&Json::from(true)));
    }

    /// Covers the case: an empty rescue directory left by an older version is erased with its tree.
    #[test]
    fn an_empty_rescue_directory_left_by_an_older_version_is_erased_with_its_tree() {
        let test = TestContext::new();
        file(&test, "/data/vol/a.bin", b"a");
        dir(&test, "/data/vol/sub/.nurt-rescue/tmp");
        let tree = abs("/data/vol");
        let token = token(&test, &[&tree]);
        let ctx = test.ctx();
        erase_in(&test, &ctx, &confirmed(&[&tree], &token), None).unwrap();
        assert!(!test.fs().exists(&tree));
    }

    /// Covers the case: an empty rescue directory is erased as a target.
    #[test]
    fn an_empty_rescue_directory_is_erased_as_a_target() {
        let test = TestContext::new();
        dir(&test, "/data/vol/sub/.nurt-rescue/tmp");
        let leftover = abs("/data/vol/sub/.nurt-rescue");
        let token = token(&test, &[&leftover]);
        let ctx = test.ctx();
        erase_in(&test, &ctx, &confirmed(&[&leftover], &token), None).unwrap();
        assert!(!test.fs().exists(&leftover));
        assert!(test.fs().exists(&abs("/data/vol/sub")));
    }

    /// Covers the case: a rescue directory that holds content is still refused.
    #[test]
    fn a_rescue_directory_that_holds_content_is_still_refused() {
        let test = TestContext::new();
        file(&test, "/data/vol/sub/.nurt-rescue/0001.blob", b"kept");
        for target in ["/data/vol", "/data/vol/sub/.nurt-rescue"] {
            let error = run(&Erase, &test, &args(&[&abs(target)]), None).unwrap_err();
            assert_eq!(error.code(), ErrorCode::InvalidValue, "{target}");
            assert_eq!(error.problem.as_deref(), Some("trash"), "{target}");
        }
        assert!(
            test.fs()
                .exists(&abs("/data/vol/sub/.nurt-rescue/0001.blob"))
        );
    }

    /// Covers the case: a relative path is refused also with a base directory.
    #[test]
    fn a_relative_path_is_refused_also_with_a_base_directory() {
        let test = TestContext::new();
        file(&test, "/data/cache/a.bin", b"a");
        let call = BoundArgs::new(COMMAND).with(
            PATH,
            nurt_contracts::stage::ArgValue::Value(Value::Path("cache".to_owned())),
            false,
        );
        let error = run(&Erase, &test, &call, None).unwrap_err();
        assert_eq!(error.code(), ErrorCode::PathRelative);
        let options = RequestOptions {
            base: Some(abs("/data").to_language_string()),
            ..RequestOptions::default()
        };
        let ctx = test
            .builder()
            .options(Arc::new(options))
            .config(Arc::new(Config::default()))
            .build();
        let error = Erase.plan(&call, StageInput::none(), &ctx).unwrap_err();
        assert_eq!(error.code(), ErrorCode::PathRelative);
        assert_eq!(error.problem.as_deref(), Some("relative_path"));
        assert!(test.fs().exists(&abs("/data/cache/a.bin")));
    }

    /// Covers the case: a mount point is refused.
    #[test]
    fn a_mount_point_is_refused() {
        let test = TestContext::new();
        test.fs()
            .add_volume(&abs("/vol/disk"), VolumeConfig::default())
            .unwrap();
        file(&test, "/vol/disk/a.bin", b"a");
        let error = run(&Erase, &test, &args(&[&abs("/vol/disk")]), None).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidValue);
        assert_eq!(error.problem.as_deref(), Some("mount_point"));
        assert!(test.fs().exists(&abs("/vol/disk/a.bin")));
    }

    /// Creates the metadata on the volume for the tests.
    fn meta_on(volume: u64, kind: FileKind) -> FileMeta {
        let mut meta = FileMeta {
            kind,
            size: 0,
            mode: 0o755,
            uid: None,
            gid: None,
            links: 1,
            modified_ns: 0,
            accessed_ns: None,
            created_ns: None,
            changed_ns: None,
            file_id: FileId {
                volume,
                low: 1,
                high: 0,
            },
            windows_attributes: 0,
        };
        meta.size = 0;
        meta
    }

    /// Covers the case: a directory on another device or at the mount of its volume is a mount point.
    #[test]
    fn a_directory_on_another_device_or_at_the_mount_of_its_volume_is_a_mount_point() {
        let path = abs("/data/x");
        let directory = meta_on(2, FileKind::Directory);
        assert!(is_mount_point(
            &directory,
            &meta_on(1, FileKind::Directory),
            None,
            &path
        ));
        assert!(is_mount_point(
            &meta_on(1, FileKind::Directory),
            &meta_on(1, FileKind::Directory),
            Some(&path),
            &path
        ));
        assert!(!is_mount_point(
            &meta_on(1, FileKind::Directory),
            &meta_on(1, FileKind::Directory),
            Some(&abs("/")),
            &path
        ));
        assert!(!is_mount_point(
            &meta_on(2, FileKind::File),
            &meta_on(1, FileKind::Directory),
            None,
            &path
        ));
    }

    /// Covers the case: entries on another file system are skipped and counted once.
    #[test]
    fn entries_on_another_file_system_are_skipped_and_counted_once() {
        let test = TestContext::new();
        file(&test, "/data/tree/a.bin", b"aa");
        file(&test, "/data/tree/sub/b.bin", b"b");
        test.fs()
            .add_volume(&abs("/data/tree/mnt"), VolumeConfig::default())
            .unwrap();
        file(&test, "/data/tree/mnt/x.bin", b"xxxx");
        let tree = abs("/data/tree");
        let error = preview(&test, &[&tree]);
        assert_eq!(number(&error, "other_filesystem"), 1);
        assert_eq!(number(&error, "files"), 2);
        assert_eq!(number(&error, "targets"), 2);
        let token = token_of(&error);
        let ctx = test.ctx();
        let (_, records, notable) =
            erase_in(&test, &ctx, &confirmed(&[&tree], &token), None).unwrap();
        assert!(!test.fs().exists(&abs("/data/tree/a.bin")));
        assert!(!test.fs().exists(&abs("/data/tree/sub")));
        assert!(test.fs().exists(&abs("/data/tree/mnt/x.bin")));
        assert!(test.fs().exists(&tree));
        assert_eq!(summary(&records, "other_filesystem"), Some(1));
        let ignored: Vec<_> = notable
            .iter()
            .filter(|entry| entry.code == Notable::Ignored)
            .collect();
        assert_eq!(ignored.len(), 1);
        assert_eq!(ignored[0].count, Some(1));
    }

    /// Covers the case: without one filesystem the trees are counted across file systems.
    #[test]
    fn without_one_filesystem_the_trees_are_counted_across_file_systems() {
        let test = TestContext::new();
        file(&test, "/data/tree/a.bin", b"aa");
        test.fs()
            .add_volume(&abs("/data/tree/mnt"), VolumeConfig::default())
            .unwrap();
        file(&test, "/data/tree/mnt/x.bin", b"xxxx");
        let tree = abs("/data/tree");
        let call = args(&[&tree]).with(
            ONE_FILESYSTEM,
            nurt_contracts::stage::ArgValue::Value(Value::Bool(false)),
            false,
        );
        let call = call.with(CONFIRM, text_arg("0"), false);
        let error = run(&Erase, &test, &call, None).unwrap_err();
        assert_eq!(number(&error, "files"), 2);
        assert_eq!(number(&error, "targets"), 1);
        assert!(error.details.get("other_filesystem").is_none());
        assert_eq!(
            error.fix,
            vec![format!(
                "erase \"{}\" one_filesystem: false confirm: \"{}\"",
                tree.to_language_string(),
                token_of(&error)
            )]
        );
    }

    /// Checks that an entry that cannot be removed does not stop the others.
    #[test]
    fn an_entry_that_cannot_be_removed_does_not_stop_the_others() {
        let test = TestContext::new();
        let first = file(&test, "/data/p/a.txt", b"a");
        let second = file(&test, "/data/p/b.txt", b"bb");
        let token = token(&test, &[&first, &second]);
        test.fs().inject(Fault::error(
            &first,
            "remove_file",
            FsErrorKind::PermissionDenied,
        ));
        let call = confirmed(&[&first, &second], &token);
        let ctx = test.ctx();
        let plan = Erase.plan(&call, StageInput::none(), &ctx).unwrap();
        let mut tx = test.log().begin(begin_request(COMMAND));
        let outcome = Erase.apply(&call, plan, tx.as_mut(), &ctx).unwrap();
        let StageData::Records(stream) = outcome.output.data else {
            panic!("an effect stage returns records");
        };
        let records = stream.collect::<Result<Vec<_>>>().unwrap();
        let handle = tx.commit().unwrap();
        assert!(test.fs().exists(&first));
        assert!(!test.fs().exists(&second));
        assert_eq!(outcome.changes.len(), 1);
        assert_eq!(handle.targets.len(), 1);
        assert_eq!(summary(&records, "erased"), Some(1));
        assert_eq!(summary(&records, "files"), Some(1));
        assert_eq!(summary(&records, "bytes"), Some(2));
        assert_eq!(summary(&records, "not_erased"), Some(1));
        let skipped = outcome
            .notable
            .iter()
            .find(|entry| entry.code == Notable::PermissionDeniedSkipped)
            .expect("the entries not erased are reported");
        assert_eq!(skipped.count, Some(1));
        let detail = skipped.detail.as_deref().unwrap_or_default();
        assert!(detail.contains(&first.to_language_string()), "{detail}");
    }

    /// Covers the case: a directory that cannot be read stays and the rest is erased.
    #[test]
    fn a_directory_that_cannot_be_read_stays_and_the_rest_is_erased() {
        let test = TestContext::new();
        file(&test, "/data/p/a.bin", b"aa");
        file(&test, "/data/p/sub/b.bin", b"b");
        file(&test, "/data/p/locked/c.bin", b"c");
        let locked = abs("/data/p/locked");
        test.fs().inject(Fault {
            persistent: true,
            ..Fault::error(&locked, "read_dir", FsErrorKind::PermissionDenied)
        });
        let tree = abs("/data/p");
        let error = preview(&test, &[&tree]);
        assert_eq!(number(&error, "unreadable"), 1);
        assert_eq!(number(&error, "files"), 2);
        assert_eq!(number(&error, "targets"), 2);
        let token = token_of(&error);
        let ctx = test.ctx();
        let (_, records, notable) =
            erase_in(&test, &ctx, &confirmed(&[&tree], &token), None).unwrap();
        assert!(!test.fs().exists(&abs("/data/p/a.bin")));
        assert!(!test.fs().exists(&abs("/data/p/sub")));
        assert!(test.fs().exists(&abs("/data/p/locked/c.bin")));
        assert!(test.fs().exists(&tree));
        assert_eq!(summary(&records, "erased"), Some(2));
        assert_eq!(summary(&records, "not_erased"), Some(1));
        let skipped = notable
            .iter()
            .find(|entry| entry.code == Notable::PermissionDeniedSkipped)
            .expect("the entries not erased are reported");
        assert_eq!(skipped.count, Some(1));
        let detail = skipped.detail.as_deref().unwrap_or_default();
        assert!(detail.contains(&locked.to_language_string()), "{detail}");
    }

    /// Covers the case: the largest entries come first and the sample is short.
    #[test]
    fn the_largest_entries_come_first_and_the_sample_is_short() {
        let test = TestContext::new();
        let small = file(&test, "/data/s/small.bin", b"1");
        let big = file(&test, "/data/s/big.bin", &[7_u8; 4096]);
        let mut paths = vec![small, big.clone()];
        for index in 0..8 {
            paths.push(file(&test, &format!("/data/s/f{index}.bin"), b"ff"));
        }
        let refs: Vec<&AbsPath> = paths.iter().collect();
        let error = preview(&test, &refs);
        let largest = error
            .details
            .get("largest")
            .and_then(Json::as_array)
            .expect("the largest entries are listed");
        assert_eq!(largest.len(), SAMPLE);
        assert_eq!(
            largest[0].get("path").and_then(Json::as_str),
            Some(big.to_language_string().as_str())
        );
        assert_eq!(error.sample.len(), SAMPLE);
    }

    /// Covers the case: system directories follow the rule of the report.
    #[test]
    fn system_directories_follow_the_rule_of_the_report() {
        for path in [
            "/etc",
            "/etc/hosts",
            "/usr/local/bin",
            "/lib64/x",
            "/proc/1",
            "/boot",
        ] {
            assert!(is_system_path(Os::Linux, path), "{path}");
        }
        for path in [
            "/",
            "/data",
            "/library/x",
            "/libexec",
            "/etcetera",
            "/home/user",
            "/Etc",
        ] {
            assert!(!is_system_path(Os::Linux, path), "{path}");
        }
        assert!(is_system_path(Os::Macos, "/system/Library"));
        assert!(is_system_path(Os::Macos, "/Library/Preferences"));
        assert!(!is_system_path(Os::Macos, "/Users/user"));
        assert!(is_system_path(Os::Windows, "C:/Windows/System32"));
        assert!(is_system_path(Os::Windows, "C:/windows"));
        assert!(is_system_path(Os::Windows, "C:/Program Files (x86)/App"));
        assert!(is_system_path(Os::Windows, "C:/ProgramData"));
        assert!(!is_system_path(Os::Windows, "C:/Users/user"));
        assert!(!is_system_path(Os::Windows, "D:/Windows"));
        assert!(!is_system_path(Os::Windows, "C:"));
    }

    /// Covers the case: human sizes use binary units.
    #[test]
    fn human_sizes_use_binary_units() {
        assert_eq!(human_size(0), "0 B");
        assert_eq!(human_size(1023), "1023 B");
        assert_eq!(human_size(1024), "1.0 KiB");
        assert_eq!(human_size(3 * 1024 * 1024 + 512 * 1024), "3.5 MiB");
    }

    /// Covers the case: quoting escapes backslashes and quotes.
    #[test]
    fn quoting_escapes_backslashes_and_quotes() {
        assert_eq!(quote(r#"a"b\c"#), r#""a\"b\\c""#);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
