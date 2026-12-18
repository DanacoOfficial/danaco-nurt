// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-files::commands::create
// Responsibility:   `create`: files, directories, links and junctions, and entries with a unique name in a temporary directory.
// Dependencies:     nurt_contracts, nurt_testkit
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `create`: files, directories, links and junctions, and entries with a
//! unique name in a temporary directory.
//!
//! The plan step observes every path and plans one target per new entry;
//! missing parent directories are targets of their own, created before the
//! entry. An existing entry of the requested kind is left as it is
//! (`on_exists: skip`), fails the command (`error`) or gets the current time
//! as its access and modification time (`touch`); an existing entry of
//! another kind always fails with `E_EXISTS`.
//!
//! A symbolic link stores its target as written; a relative target is
//! relative to the directory of the link. A hard link and a junction need an
//! existing target, a file and a directory respectively. Junctions exist only
//! on Windows.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use nurt_contracts::env::Os;
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::fs::{
    AbsPath, FileKind, FileMeta, Follow, Fs, FsErrorKind, LinkKind, MetaChange, SpecialKind,
    SpecialNode,
};
use nurt_contracts::log::{Expect, FileOp, MutationTx};
use nurt_contracts::report::{Notable, NotableEntry};
use nurt_contracts::stage::{
    BoundArgs, EffectOutcome, EffectPlan, EffectStage, ExecCtx, InputKinds, StageDescriptor,
    StageImpl, StageInput, StageOutput,
};
use nurt_contracts::value;

use super::write::{
    DIRECTORY_MODE, PlannedOp, apply_planned, choice, conflict, plan_parents, present, take_ops,
};
use crate::common::etag::{Observed, observe};
use crate::common::notable::at_path;
use crate::common::path::{path_field, path_list_arg_for_change};

const COMMAND: &str = "create";

const PATH: &str = "path";
const TYPE: &str = "type";
const TARGET: &str = "target";
const HARD: &str = "hard";
const TEMPORARY: &str = "temporary";
const PARENTS: &str = "parents";
const ON_EXISTS: &str = "on_exists";
const KIND: &str = "kind";
const MAJOR: &str = "major";
const MINOR: &str = "minor";
const MODE: &str = "mode";

const TYPE_VALUES: [&str; 6] = ["file", "directory", "link", "junction", "fifo", "device"];
const KIND_VALUES: [&str; 2] = ["char", "block"];

/// Limits of the device numbers, by system: the largest major and minor
/// numbers that the 32-bit device number of `mknod` keeps.
const LINUX_MAJOR_MAX: i64 = 4095;
const LINUX_MINOR_MAX: i64 = 1_048_575;
const MACOS_MAJOR_MAX: i64 = 255;
const MACOS_MINOR_MAX: i64 = 16_777_215;
/// Largest value of the permission bits.
const MODE_LIMIT: u32 = 0o7777;
const ON_EXISTS_VALUES: [&str; 3] = ["skip", "error", "touch"];

/// Start of the names of temporary entries.
const TEMPORARY_PREFIX: &str = "nurt-";
/// Names tried in one directory before `create` gives up.
const TEMPORARY_ATTEMPTS: u32 = 64;
/// Detail of the `unchanged` entry of an entry left as it is.
const EXISTS_DETAIL: &str = "exists";

/// Stage of `create`.
pub(crate) struct Create;

/// Stages of this module, for the registry of the engine.
pub(crate) fn stages() -> Vec<Arc<dyn StageImpl>> {
    vec![Arc::new(Create)]
}

impl StageImpl for Create {
    /// Returns the descriptor of the stage.
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: COMMAND.to_owned(),
            source: true,
            input: InputKinds::None,
        }
    }

    /// Returns the stage as an effect stage.
    fn as_effect(&self) -> Option<&dyn EffectStage> {
        Some(self)
    }
}

impl EffectStage for Create {
    /// Plans the effect of the stage.
    fn plan<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<EffectPlan> {
        let spec = Spec::read(args, ctx)?;
        let paths = path_list_arg_for_change(args, PATH, ctx)?;
        let mut planner = Planner::new(ctx, spec);
        if planner.spec.temporary {
            planner.temporaries(paths)?;
        } else if paths.is_empty() {
            return Err(Error::new(
                ErrorCode::MissingParam,
                "`create` needs a `path`, or `temporary: true` for a new entry in the temporary directory",
            ));
        } else {
            for path in paths {
                ctx.checkpoint()?;
                planner.entry(path)?;
            }
        }
        Ok(planner.finish())
    }

    /// Applies the planned effect of the stage.
    fn apply<'a>(
        &'a self,
        args: &'a BoundArgs,
        mut plan: EffectPlan,
        tx: &mut dyn MutationTx,
        ctx: &'a ExecCtx,
    ) -> Result<EffectOutcome<'a>> {
        let ops = take_ops(&mut plan, COMMAND)?;
        let changes = apply_planned(tx, ops, ctx).map_err(|error| elevation_hint(error, args))?;
        Ok(EffectOutcome {
            changes,
            ..EffectOutcome::new(StageOutput::none())
        })
    }
}

/// Adds the elevated form of the call to a privilege error of a device node,
/// which only an administrator can create; the routing of `privilege` is the
/// engine's.
fn elevation_hint(error: Error, args: &BoundArgs) -> Error {
    let device = matches!(choice(args, TYPE, &TYPE_VALUES), Ok(Some("device")));
    let elevated = args.text("privilege").ok().flatten() == Some("elevated");
    if error.code() != ErrorCode::Privilege || !device || elevated {
        return error;
    }
    error.with_next_step("repeat the call with `privilege: elevated`: a device node needs the rights of an administrator")
}

/// Kind of the new entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    File,
    Directory,
    Link,
    Junction,
    Fifo,
    Device,
}

impl Kind {
    /// Returns the name of the kind.
    fn as_str(self) -> &'static str {
        match self {
            Self::File => "file",
            Self::Directory => "directory",
            Self::Link => "link",
            Self::Junction => "junction",
            Self::Fifo => "fifo",
            Self::Device => "device",
        }
    }
}

/// Behaviour for an entry that exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OnExists {
    Skip,
    Error,
    Touch,
}

/// Parameters of one `create`.
#[derive(Debug)]
struct Spec {
    kind: Kind,
    target: Option<String>,
    hard: bool,
    temporary: bool,
    parents: bool,
    on_exists: OnExists,
    node: SpecialNode,
    mode: Option<u32>,
}

impl Spec {
    /// Reads the specification of the entries to create from the arguments.
    fn read(args: &BoundArgs, ctx: &ExecCtx) -> Result<Self> {
        let kind = match choice(args, TYPE, &TYPE_VALUES)? {
            Some("file") => Kind::File,
            Some("directory") => Kind::Directory,
            Some("link") => Kind::Link,
            Some("junction") => Kind::Junction,
            Some("fifo") => Kind::Fifo,
            Some("device") => Kind::Device,
            _ => return Err(missing_type(args, ctx)),
        };
        let on_exists = match choice(args, ON_EXISTS, &ON_EXISTS_VALUES)? {
            Some("error") => OnExists::Error,
            Some("touch") => OnExists::Touch,
            _ => OnExists::Skip,
        };
        let spec = Self {
            kind,
            target: args.text(TARGET)?.map(str::to_owned),
            hard: args.bool(HARD)?.unwrap_or(false),
            temporary: args.bool(TEMPORARY)?.unwrap_or(false),
            parents: args.bool(PARENTS)?.unwrap_or(true),
            on_exists,
            node: special_node(kind, args, ctx)?,
            mode: special_mode(kind, args)?,
        };
        spec.check(args, ctx)?;
        Ok(spec)
    }

    /// Checks the specification against the arguments and the context.
    fn check(&self, args: &BoundArgs, ctx: &ExecCtx) -> Result<()> {
        let links = matches!(self.kind, Kind::Link | Kind::Junction);
        if !links && present(args, TARGET) {
            return Err(type_conflict(TARGET, self.kind));
        }
        if links && self.target.is_none() {
            return Err(Error::new(
                ErrorCode::MissingParam,
                format!(
                    "`type: {}` needs `target`: give the entry the link points to",
                    self.kind.as_str()
                ),
            ));
        }
        if self.hard && self.kind != Kind::Link {
            return Err(type_conflict(HARD, self.kind));
        }
        if self.temporary && links {
            return Err(conflict(COMMAND, TEMPORARY, "type: link"));
        }
        let special = matches!(self.kind, Kind::Fifo | Kind::Device);
        if special && self.temporary {
            return Err(conflict(COMMAND, TEMPORARY, "type: fifo or type: device"));
        }
        if special && ctx.host().info().os == Os::Windows {
            return Err(Error::new(
                ErrorCode::OsOnly,
                if self.kind == Kind::Fifo {
                    "named pipes of Windows are objects of the `\\\\.\\pipe\\` namespace, not files: create the pipe in the program that serves it"
                } else {
                    "device nodes exist only on Linux and macOS"
                },
            ));
        }
        if self.kind == Kind::Junction && ctx.host().info().os != Os::Windows {
            return Err(Error::new(
                ErrorCode::OsOnly,
                "junctions exist only on Windows: create a link with `type: link`",
            ));
        }
        Ok(())
    }

    /// Whether an existing entry of `kind` is the entry requested.
    fn matches(&self, kind: FileKind, special: Option<SpecialNode>) -> bool {
        match self.kind {
            Kind::File => kind == FileKind::File,
            Kind::Directory => kind == FileKind::Directory,
            Kind::Link if self.hard => kind == FileKind::File,
            Kind::Link => kind == FileKind::Symlink,
            Kind::Junction => kind == FileKind::Junction,
            Kind::Fifo => special.is_some_and(|node| node.kind == SpecialKind::Fifo),
            Kind::Device => special == Some(self.node),
        }
    }

    /// Returns the target of the link as text.
    fn target_text(&self) -> &str {
        self.target.as_deref().unwrap_or_default()
    }
}

/// Builds the error of a missing type argument.
fn missing_type(args: &BoundArgs, ctx: &ExecCtx) -> Error {
    let error = Error::new(
        ErrorCode::MissingParam,
        "`create` needs `type`: file, directory, link, junction, fifo or device; there is no default",
    );
    let Ok(paths) = path_list_arg_for_change(args, PATH, ctx) else {
        return error;
    };
    let Some(path) = paths.first() else {
        return error;
    };
    let path = path.to_language_string();
    ["file", "directory"]
        .into_iter()
        .fold(error, |error, kind| {
            error.with_fix(format!("create \"{path}\" type: {kind}"))
        })
}

/// Node a `fifo` or `device` entry creates; the pipe for any other type.
///
/// A device needs `kind`, `major` and `minor`; the other types take none of
/// them.
fn special_node(kind: Kind, args: &BoundArgs, ctx: &ExecCtx) -> Result<SpecialNode> {
    let named = [KIND, MAJOR, MINOR];
    if kind != Kind::Device {
        if let Some(name) = named.into_iter().find(|name| present(args, name)) {
            return Err(type_conflict(name, kind));
        }
        return Ok(SpecialNode::fifo());
    }
    let device = match choice(args, KIND, &KIND_VALUES)? {
        Some("char") => SpecialKind::Char,
        Some("block") => SpecialKind::Block,
        _ => {
            return Err(Error::new(
                ErrorCode::MissingParam,
                "`type: device` needs `kind: char` or `kind: block`",
            ));
        }
    };
    let (major_max, minor_max) = if ctx.host().info().os == Os::Macos {
        (MACOS_MAJOR_MAX, MACOS_MINOR_MAX)
    } else {
        (LINUX_MAJOR_MAX, LINUX_MINOR_MAX)
    };
    Ok(SpecialNode::device(
        device,
        device_number(args, MAJOR, major_max)?,
        device_number(args, MINOR, minor_max)?,
    ))
}

/// Returns the device number given in the argument.
fn device_number(args: &BoundArgs, name: &str, largest: i64) -> Result<u32> {
    let Some(number) = args.int(name)? else {
        return Err(Error::new(
            ErrorCode::MissingParam,
            format!("`type: device` needs `{name}`: the device number as an integer"),
        ));
    };
    match u32::try_from(number) {
        Ok(value) if number <= largest => Ok(value),
        _ => Err(Error::new(
            ErrorCode::InvalidValue,
            format!("`{name}` must be between 0 and {largest} on this system, not {number}"),
        )),
    }
}

/// Permission bits of a named pipe or device node from `mode`, written in
/// octal such as `0660`; `mode` is not accepted for other types.
fn special_mode(kind: Kind, args: &BoundArgs) -> Result<Option<u32>> {
    if !matches!(kind, Kind::Fifo | Kind::Device) {
        if present(args, MODE) {
            return Err(type_conflict(MODE, kind));
        }
        return Ok(None);
    }
    let Some(text) = args.text(MODE)? else {
        return Ok(None);
    };
    u32::from_str_radix(text, 8)
        .ok()
        .filter(|bits| *bits <= MODE_LIMIT)
        .map(Some)
        .ok_or_else(|| {
            Error::new(
                ErrorCode::InvalidValue,
                format!("`mode` must be octal permission bits such as \"0660\", not \"{text}\""),
            )
        })
}

/// Builds the error of an argument that does not fit the kind.
fn type_conflict(name: &str, kind: Kind) -> Error {
    Error::new(
        ErrorCode::ParamConflict,
        format!(
            "`{name}` cannot be used with `type: {}`: remove `{name}`",
            kind.as_str()
        ),
    )
}

/// Describes the existing entry as text.
fn describe_existing(kind: FileKind, special: Option<SpecialNode>) -> String {
    match special {
        Some(node) if node.kind == SpecialKind::Fifo => "a fifo".to_owned(),
        Some(node) => format!(
            "a {} device {}:{}",
            node.kind.as_str(),
            node.major,
            node.minor
        ),
        None => format!("a {}", kind_name(kind)),
    }
}

/// Returns the name of the kind of the file.
fn kind_name(kind: FileKind) -> &'static str {
    match kind {
        FileKind::File => "file",
        FileKind::Directory => "directory",
        FileKind::Symlink => "symbolic link",
        FileKind::Junction => "junction",
        _ => "special file",
    }
}

/// Builds the error of a path that already exists.
fn exists_error(path: &AbsPath) -> Error {
    Error::new(
        ErrorCode::Exists,
        format!("`{path}` already exists: use `on_exists: skip` to keep it or `touch` to update its time"),
    )
    .with_detail("path", serde_json::Value::from(path.to_language_string()))
}

/// Path a link target names: an absolute target as it is, a relative one
/// from the directory of the link.
fn link_target_path(link: &AbsPath, target: &str) -> Result<AbsPath> {
    let written = Path::new(target);
    let joined = if written.is_absolute() {
        written.to_path_buf()
    } else {
        let parent = link.parent().ok_or_else(|| {
            Error::new(
                ErrorCode::InvalidValue,
                format!("`{link}` is a root directory and cannot be a link"),
            )
        })?;
        parent.as_path().join(written)
    };
    AbsPath::new(joined).map_err(|_| {
        Error::new(
            ErrorCode::InvalidValue,
            format!("link target `{target}` leads above the root directory"),
        )
        .with_found(target)
    })
}

/// Collects the planned operations of one `create`.
struct Planner<'c> {
    ctx: &'c ExecCtx,
    spec: Spec,
    ops: Vec<PlannedOp>,
    notable: Vec<NotableEntry>,
    dirs: BTreeSet<AbsPath>,
    seen: BTreeSet<AbsPath>,
}

impl<'c> Planner<'c> {
    /// Creates the planner of the specification.
    fn new(ctx: &'c ExecCtx, spec: Spec) -> Self {
        Self {
            ctx,
            spec,
            ops: Vec::new(),
            notable: Vec::new(),
            dirs: BTreeSet::new(),
            seen: BTreeSet::new(),
        }
    }

    /// Finishes the planning and returns the effect plan.
    fn finish(self) -> EffectPlan {
        let mut plan = EffectPlan::new();
        plan.changes = self.ops.iter().map(|op| op.change.clone()).collect();
        plan.notable = self.notable;
        plan.bulk = self.ops.len() > 1;
        plan.with_state(self.ops)
    }

    /// Plans the creation of the entry at the path.
    fn entry(&mut self, path: AbsPath) -> Result<()> {
        if !self.seen.insert(path.clone()) {
            return Err(Error::new(
                ErrorCode::ParamConflict,
                format!("`{path}` is given twice: give every path once"),
            ));
        }
        if self.spec.kind == Kind::Directory && self.dirs.contains(&path) {
            return Ok(());
        }
        let ctx = self.ctx;
        let fs = ctx.require_fs()?;
        match observe(fs, &path)? {
            Observed::Present(meta, _) => {
                let special = fs.special_node(&path).ok().flatten();
                self.existing(&path, &meta, special)
            }
            Observed::Absent => self.absent(fs, path),
        }
    }

    /// Plans the creation of an entry that does not exist yet.
    fn absent(&mut self, fs: &dyn Fs, path: AbsPath) -> Result<()> {
        let parents = plan_parents(fs, &path, self.spec.parents, &mut self.dirs)?;
        let op = self.new_entry(fs, &path)?;
        self.ops.extend(parents);
        self.ops.push(op);
        if self.spec.kind == Kind::Directory {
            self.dirs.insert(path);
        }
        Ok(())
    }

    /// Handles an entry that already exists.
    fn existing(
        &mut self,
        path: &AbsPath,
        meta: &FileMeta,
        special: Option<SpecialNode>,
    ) -> Result<()> {
        if !self.spec.matches(meta.kind, special) {
            return Err(Error::new(
                ErrorCode::Exists,
                format!(
                    "`{path}` exists and is {}, not a {}: choose another path",
                    describe_existing(meta.kind, special),
                    self.spec.kind.as_str()
                ),
            ));
        }
        match self.spec.on_exists {
            OnExists::Skip => {
                self.notable.push(NotableEntry {
                    detail: Some(EXISTS_DETAIL.to_owned()),
                    ..at_path(Notable::Unchanged, path)
                });
                Ok(())
            }
            OnExists::Error => Err(exists_error(path)),
            OnExists::Touch => {
                let now = now_ns(self.ctx)?;
                let change = MetaChange {
                    modified_ns: Some(now),
                    accessed_ns: Some(now),
                    ..MetaChange::default()
                };
                let op =
                    FileOp::set_meta(path.clone(), change).expecting(Expect::Etag(meta.etag()));
                self.ops.push(PlannedOp::from_op(op));
                Ok(())
            }
        }
    }

    /// Plans the creation of a new entry of the requested kind.
    fn new_entry(&self, fs: &dyn Fs, path: &AbsPath) -> Result<PlannedOp> {
        match self.spec.kind {
            Kind::File => Ok(PlannedOp::from_op(FileOp::create(path.clone(), Vec::new()))),
            Kind::Directory => Ok(PlannedOp::from_op(FileOp::create_dir(
                path.clone(),
                DIRECTORY_MODE,
            ))),
            Kind::Link if self.spec.hard => self.hard_link(fs, path),
            Kind::Link => Ok(self.symbolic_link(fs, path)),
            Kind::Junction => self.junction(fs, path),
            Kind::Fifo | Kind::Device => Ok(PlannedOp::from_op(FileOp::create_node(
                path.clone(),
                self.spec.node,
                self.spec.mode,
            ))),
        }
    }

    /// Plans the creation of a hard link.
    fn hard_link(&self, fs: &dyn Fs, path: &AbsPath) -> Result<PlannedOp> {
        let existing = link_target_path(path, self.spec.target_text())?;
        let meta = target_meta(fs, &existing, Follow::NoFollow)?;
        if meta.kind != FileKind::File {
            return Err(Error::new(
                ErrorCode::InvalidValue,
                format!(
                    "`{existing}` is a {}: a hard link needs a file as its target",
                    kind_name(meta.kind)
                ),
            ));
        }
        let mut op = PlannedOp::from_op(
            FileOp::create_hard_link(path.clone(), existing.clone()).expecting(Expect::Absent),
        );
        op.change.link_target = Some(path_field(&existing));
        Ok(op)
    }

    /// Plans the creation of a symbolic link.
    fn symbolic_link(&self, fs: &dyn Fs, path: &AbsPath) -> PlannedOp {
        let target = self.spec.target_text();
        let directory = link_target_path(path, target).is_ok_and(|resolved| {
            fs.metadata(&resolved, Follow::Follow)
                .is_ok_and(|meta| meta.kind == FileKind::Directory)
        });
        let kind = if directory {
            LinkKind::SymlinkDirectory
        } else {
            LinkKind::SymlinkFile
        };
        let mut op = PlannedOp::from_op(
            FileOp::create_link(path.clone(), PathBuf::from(target), kind)
                .expecting(Expect::Absent),
        );
        op.change.link_target = Some(value::Path::new(target));
        op
    }

    /// Plans the creation of a junction.
    fn junction(&self, fs: &dyn Fs, path: &AbsPath) -> Result<PlannedOp> {
        let resolved = link_target_path(path, self.spec.target_text())?;
        let meta = target_meta(fs, &resolved, Follow::Follow)?;
        if meta.kind != FileKind::Directory {
            return Err(Error::new(
                ErrorCode::InvalidValue,
                format!(
                    "`{resolved}` is a {}: a junction needs a directory as its target",
                    kind_name(meta.kind)
                ),
            ));
        }
        let stored = resolved.as_path().to_path_buf();
        let mut op = PlannedOp::from_op(
            FileOp::create_link(path.clone(), stored, LinkKind::Junction).expecting(Expect::Absent),
        );
        op.change.link_target = Some(path_field(&resolved));
        Ok(op)
    }

    /// Plans one entry with a unique name in every directory; without
    /// directories, in the temporary directory of the host.
    fn temporaries(&mut self, dirs: Vec<AbsPath>) -> Result<()> {
        let dirs = if dirs.is_empty() {
            vec![temporary_dir(self.ctx)?]
        } else {
            dirs
        };
        let ctx = self.ctx;
        let fs = ctx.require_fs()?;
        for dir in dirs {
            ctx.checkpoint()?;
            let path = self.unique_name(fs, &dir)?;
            self.entry(path)?;
        }
        Ok(())
    }

    /// Returns a name that does not exist yet in the directory.
    fn unique_name(&self, fs: &dyn Fs, dir: &AbsPath) -> Result<AbsPath> {
        let stamp = self.ctx.clock().now().unix_nanos();
        for attempt in 0..TEMPORARY_ATTEMPTS {
            let path = dir.join_name(&format!("{TEMPORARY_PREFIX}{stamp:x}-{attempt}"))?;
            if !self.seen.contains(&path) && !observe(fs, &path)?.exists() {
                return Ok(path);
            }
        }
        Err(Error::new(
            ErrorCode::Exists,
            format!("no free temporary name is left in `{dir}`: remove old temporary entries"),
        ))
    }
}

/// Returns the metadata of the target.
fn target_meta(fs: &dyn Fs, path: &AbsPath, follow: Follow) -> Result<FileMeta> {
    fs.metadata(path, follow).map_err(|error| match error.kind {
        FsErrorKind::NotFound => Error::new(
            ErrorCode::NotFound,
            format!("link target `{path}` does not exist: create it first"),
        )
        .with_detail("path", serde_json::Value::from(path.to_language_string())),
        _ => error.into(),
    })
}

/// Returns the temporary directory of the host.
fn temporary_dir(ctx: &ExecCtx) -> Result<AbsPath> {
    AbsPath::new(ctx.host().info().temp.clone()).map_err(|_| {
        Error::new(
            ErrorCode::Config,
            "the temporary directory of the host is not an absolute path: give a directory in `path`",
        )
    })
}

/// Returns the current time in nanoseconds.
fn now_ns(ctx: &ExecCtx) -> Result<i64> {
    i64::try_from(ctx.clock().now().unix_nanos()).map_err(|_| {
        Error::new(
            ErrorCode::InvalidValue,
            "the current time is outside the range of file times",
        )
    })
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use nurt_contracts::env::Clock;
    use nurt_contracts::log::{LogStore, Mutation, TargetAction};
    use nurt_contracts::record::{Change, ChangeAction};
    use nurt_contracts::stage::ArgValue;
    use nurt_contracts::value::Value;
    use nurt_testkit::ctx::TestContext;
    use nurt_testkit::fixtures::begin_request;
    use nurt_testkit::host::TestHost;
    use nurt_testkit::log::LogCall;

    use super::*;
    use crate::commands::write::Work;

    /// Parses the absolute path for the tests.
    fn abs(text: &str) -> AbsPath {
        nurt_testkit::vfs::test_path(text).unwrap()
    }

    /// Creates the context with a file for the tests.
    fn with_file(path: &str, content: &[u8]) -> (TestContext, AbsPath) {
        let test = TestContext::new();
        let path = abs(path);
        test.fs().create_dir_all(&path.parent().unwrap()).unwrap();
        test.fs().write_file(&path, content).unwrap();
        (test, path)
    }

    #[derive(Debug)]
    struct Run {
        changes: Vec<Change>,
        notable: Vec<Notable>,
        bulk: bool,
    }

    /// Sets the argument for the tests.
    fn set(args: BoundArgs, name: &str, value: Value) -> BoundArgs {
        args.with(name, ArgValue::Value(value), false)
    }

    /// Builds the arguments of the create command for the tests.
    fn args(paths: &[&str], kind: &str) -> BoundArgs {
        let list = paths
            .iter()
            .map(|path| Value::Path(abs(path).to_language_string()))
            .collect();
        let given = set(BoundArgs::new(COMMAND), PATH, Value::List(list));
        set(given, TYPE, Value::Enum(kind.to_owned()))
    }

    /// Runs the create command for the tests.
    fn run(test: &TestContext, args: &BoundArgs) -> Result<Run> {
        run_in(test, &test.ctx(), args)
    }

    /// Plans and applies the command in the context `ctx` in a log transaction and returns the changes, the notable codes and the bulk flag.
    fn run_in(test: &TestContext, ctx: &ExecCtx, args: &BoundArgs) -> Result<Run> {
        let plan = Create.plan(args, StageInput::none(), ctx)?;
        let notable = plan.notable.iter().map(|entry| entry.code).collect();
        let bulk = plan.bulk;
        let mut tx = test.log().begin(begin_request(COMMAND));
        let changes = Create.apply(args, plan, tx.as_mut(), ctx)?.changes;
        tx.commit()?;
        Ok(Run {
            changes,
            notable,
            bulk,
        })
    }

    /// Returns the kind of the file at the path for the tests.
    fn kind_of(test: &TestContext, path: &str) -> FileKind {
        test.fs()
            .metadata(&abs(path), Follow::NoFollow)
            .unwrap()
            .kind
    }

    /// Checks that the transaction declared at least one target and that every declared target was applied successfully.
    fn assert_every_change_declared(test: &TestContext) {
        let calls = test.log().calls();
        let declared: usize = calls
            .iter()
            .map(|call| match call {
                LogCall::Preserve { targets, .. } => targets.len(),
                _ => 0,
            })
            .sum();
        let applied = calls
            .iter()
            .filter(|call| matches!(call, LogCall::Apply { ok: true, .. }))
            .count();
        assert!(declared > 0);
        assert_eq!(declared, applied);
    }

    /// Covers the case: directories are created with their parents.
    #[test]
    fn directories_are_created_with_their_parents() {
        let test = TestContext::new();
        let run = run(&test, &args(&["/data/a/b"], "directory")).unwrap();
        let actions: Vec<ChangeAction> = run.changes.iter().map(|change| change.action).collect();
        assert_eq!(actions, [ChangeAction::Create; 3]);
        assert!(run.bulk);
        assert_eq!(kind_of(&test, "/data/a/b"), FileKind::Directory);
        assert_every_change_declared(&test);
    }

    /// Covers the case: the plan states that a directory to create, and each
    /// parent it creates, is a directory, and says nothing of the kind of a file.
    #[test]
    fn the_plan_marks_the_directories_it_creates() {
        let test = TestContext::new();
        let directories = Create
            .plan(
                &args(&["/data/a/b"], "directory"),
                StageInput::none(),
                &test.ctx(),
            )
            .unwrap();
        assert_eq!(directories.changes.len(), 3);
        for change in &directories.changes {
            assert_eq!(
                change.flags.as_deref(),
                Some(&["directory".to_owned()][..]),
                "{:?}",
                change.path
            );
        }
        let file = Create
            .plan(
                &args(&["/data/a/f.txt"], "file"),
                StageInput::none(),
                &test.ctx(),
            )
            .unwrap();
        let last = file.changes.last().unwrap();
        assert_eq!(last.flags, None);
    }

    /// Covers the case: nested new directories are created once.
    #[test]
    fn nested_new_directories_are_created_once() {
        let test = TestContext::new();
        let run = run(&test, &args(&["/data/a/b", "/data/a"], "directory")).unwrap();
        assert_eq!(run.changes.len(), 3);
        assert_eq!(kind_of(&test, "/data/a"), FileKind::Directory);
        assert_every_change_declared(&test);
    }

    /// Checks that missing parents fail without parents.
    #[test]
    fn missing_parents_fail_without_parents() {
        let test = TestContext::new();
        let given = set(args(&["/data/a"], "directory"), PARENTS, Value::Bool(false));
        let error = run(&test, &given).unwrap_err();
        assert_eq!(error.code(), ErrorCode::NotFound);
        assert!(test.log().calls().is_empty());
    }

    /// Covers the case: files are created empty.
    #[test]
    fn files_are_created_empty() {
        let test = TestContext::new();
        test.fs().create_dir_all(&abs("/data")).unwrap();
        let run = run(&test, &args(&["/data/a.txt", "/data/b.txt"], "file")).unwrap();
        assert_eq!(run.changes.len(), 2);
        assert!(test.fs().read_file(&abs("/data/a.txt")).unwrap().is_empty());
        assert!(test.fs().exists(&abs("/data/b.txt")));
        assert_every_change_declared(&test);
    }

    /// Covers the case: existing entries are skipped by default.
    #[test]
    fn existing_entries_are_skipped_by_default() {
        let (test, _) = with_file("/data/a.txt", b"kept");
        let run = run(&test, &args(&["/data/a.txt"], "file")).unwrap();
        assert!(run.changes.is_empty());
        assert_eq!(run.notable, [Notable::Unchanged]);
        assert_eq!(test.fs().read_file(&abs("/data/a.txt")).unwrap(), b"kept");
    }

    /// Checks that existing entries fail with on exists error or another kind.
    #[test]
    fn existing_entries_fail_with_on_exists_error_or_another_kind() {
        let (test, _) = with_file("/data/a.txt", b"kept");
        let error_mode = set(
            args(&["/data/a.txt"], "file"),
            ON_EXISTS,
            Value::Enum("error".to_owned()),
        );
        assert_eq!(
            run(&test, &error_mode).unwrap_err().code(),
            ErrorCode::Exists
        );
        let other_kind = run(&test, &args(&["/data/a.txt"], "directory")).unwrap_err();
        assert_eq!(other_kind.code(), ErrorCode::Exists);
        assert!(other_kind.message.contains("is a file"));
        assert!(test.log().calls().is_empty());
    }

    /// Covers the case: touch sets the current time.
    #[test]
    fn touch_sets_the_current_time() {
        let (test, path) = with_file("/data/a.txt", b"kept");
        test.clock().advance(Duration::from_secs(60));
        let given = set(
            args(&["/data/a.txt"], "file"),
            ON_EXISTS,
            Value::Enum("touch".to_owned()),
        );
        let run = run(&test, &given).unwrap();
        assert_eq!(run.changes[0].action, ChangeAction::Attributes);
        let meta = test.fs().metadata(&path, Follow::NoFollow).unwrap();
        let now = i64::try_from(test.clock().now().unix_nanos()).unwrap();
        assert_eq!(meta.modified_ns, now);
        assert_eq!(test.fs().read_file(&path).unwrap(), b"kept");
        assert_every_change_declared(&test);
    }

    /// Covers the case: an existing link of the requested kind is left as it is.
    #[test]
    fn an_existing_link_of_the_requested_kind_is_left_as_it_is() {
        let (test, _) = with_file("/data/a.txt", b"a");
        test.fs().symlink("a.txt", &abs("/data/link")).unwrap();
        let given = set(
            args(&["/data/link"], "link"),
            TARGET,
            Value::Text("a.txt".to_owned()),
        );
        let kept = run(&test, &given).unwrap();
        assert!(kept.changes.is_empty());
        assert_eq!(kept.notable, [Notable::Unchanged]);
        let wrong = run(&test, &args(&["/data/link"], "file")).unwrap_err();
        assert_eq!(wrong.code(), ErrorCode::Exists);
        assert!(wrong.message.contains("symbolic link"));
        assert_eq!(kind_of(&test, "/data/link"), FileKind::Symlink);
    }

    /// Checks that a path given twice with a unicode name is rejected.
    #[test]
    fn a_path_given_twice_with_a_unicode_name_is_rejected() {
        let test = TestContext::new();
        let name = "/data/\u{142}\u{f3}d\u{17a}";
        let given = args(&[name, name], "directory");
        assert_eq!(
            run(&test, &given).unwrap_err().code(),
            ErrorCode::ParamConflict
        );
        assert!(test.log().calls().is_empty());
        let once = run(&test, &args(&[name], "directory")).unwrap();
        assert_eq!(once.changes.len(), 2);
    }

    /// Covers the case: symbolic links store the target as written.
    #[test]
    fn symbolic_links_store_the_target_as_written() {
        let (test, _) = with_file("/data/releases/v2/app", b"bin");
        let given = set(
            args(&["/data/current"], "link"),
            TARGET,
            Value::Text("releases/v2".to_owned()),
        );
        let run = run(&test, &given).unwrap();
        assert_eq!(run.changes[0].action, ChangeAction::Link);
        assert_eq!(
            run.changes[0].link_target.as_ref().map(value::Path::as_str),
            Some("releases/v2")
        );
        assert_eq!(kind_of(&test, "/data/current"), FileKind::Symlink);
        assert_eq!(
            test.fs().read_link(&abs("/data/current")).unwrap(),
            PathBuf::from("releases/v2")
        );
        assert_eq!(
            test.fs().read_file(&abs("/data/current/app")).unwrap(),
            b"bin"
        );
        assert_every_change_declared(&test);
    }

    /// Covers the case: hard links name the same file.
    #[test]
    fn hard_links_name_the_same_file() {
        let (test, real) = with_file("/data/real.txt", b"shared");
        let given = set(
            set(args(&["/data/alias.txt"], "link"), HARD, Value::Bool(true)),
            TARGET,
            Value::Text(real.to_language_string()),
        );
        run(&test, &given).unwrap();
        assert_eq!(
            test.fs().read_file(&abs("/data/alias.txt")).unwrap(),
            b"shared"
        );
        let meta = test.fs().metadata(&real, Follow::NoFollow).unwrap();
        assert_eq!(meta.links, 2);

        let missing = set(
            set(args(&["/data/other.txt"], "link"), HARD, Value::Bool(true)),
            TARGET,
            Value::Text("none.txt".to_owned()),
        );
        assert_eq!(
            run(&test, &missing).unwrap_err().code(),
            ErrorCode::NotFound
        );
        let directory = set(
            set(args(&["/data/dir-link"], "link"), HARD, Value::Bool(true)),
            TARGET,
            Value::Text("/".to_owned()),
        );
        assert_eq!(
            run(&test, &directory).unwrap_err().code(),
            ErrorCode::InvalidValue
        );
    }

    /// Covers the case: junctions exist only on windows.
    #[test]
    fn junctions_exist_only_on_windows() {
        let linux = TestContext::with_host(TestHost::linux());
        let given = set(
            args(&["/data/j"], "junction"),
            TARGET,
            Value::Text("target".to_owned()),
        );
        let error = Create
            .plan(&given, StageInput::none(), &linux.ctx())
            .unwrap_err();
        assert_eq!(error.code(), ErrorCode::OsOnly);

        let windows = TestContext::with_host(TestHost::windows());
        windows.fs().create_dir_all(&abs("/data/target")).unwrap();
        let mut plan = Create
            .plan(&given, StageInput::none(), &windows.ctx())
            .unwrap();
        let ops = take_ops(&mut plan, COMMAND).unwrap();
        assert_eq!(ops[0].target.action, TargetAction::Link);
        assert!(matches!(
            &ops[0].work,
            Work::Apply(Mutation::CreateLink {
                kind: LinkKind::Junction,
                ..
            })
        ));
        let file_target = set(
            args(&["/data/k"], "junction"),
            TARGET,
            Value::Text("missing".to_owned()),
        );
        let missing = Create
            .plan(&file_target, StageInput::none(), &windows.ctx())
            .unwrap_err();
        assert_eq!(missing.code(), ErrorCode::NotFound);
    }

    /// Covers the case: temporary entries get unique names.
    #[test]
    fn temporary_entries_get_unique_names() {
        let test = TestContext::new();
        let given = set(
            args(&["/data/tmp", "/data/tmp"], "file"),
            TEMPORARY,
            Value::Bool(true),
        );
        let run = run(&test, &given).unwrap();
        let created: Vec<&Change> = run
            .changes
            .iter()
            .filter(|change| change.path.as_str().contains(TEMPORARY_PREFIX))
            .collect();
        assert_eq!(created.len(), 2);
        assert_ne!(created[0].path, created[1].path);
        for change in created {
            let path = AbsPath::new(change.path.as_str()).unwrap();
            assert!(test.fs().exists(&path), "{}", change.path.as_str());
        }
        assert_every_change_declared(&test);
    }

    /// Covers the case: temporary entries default to the temporary directory of the host.
    #[test]
    fn temporary_entries_default_to_the_temporary_directory_of_the_host() {
        let test = TestContext::new();
        let ctx = test.ctx();
        let temp = AbsPath::new(ctx.host().info().temp.clone()).unwrap();
        let given = set(
            set(
                BoundArgs::new(COMMAND),
                TYPE,
                Value::Enum("directory".to_owned()),
            ),
            TEMPORARY,
            Value::Bool(true),
        );
        let run = run_in(&test, &ctx, &given).unwrap();
        let last = run.changes.last().unwrap();
        assert!(last.path.as_str().starts_with(&temp.to_language_string()));
        assert_eq!(last.action, ChangeAction::Create);
    }

    /// Checks that invalid combinations are rejected.
    #[test]
    fn invalid_combinations_are_rejected() {
        let test = TestContext::new();
        let ctx = test.ctx();
        let plan = |given: &BoundArgs| {
            Create
                .plan(given, StageInput::none(), &ctx)
                .unwrap_err()
                .code()
        };
        let target_with_file = set(
            args(&["/data/a"], "file"),
            TARGET,
            Value::Text("b".to_owned()),
        );
        assert_eq!(plan(&target_with_file), ErrorCode::ParamConflict);
        assert_eq!(plan(&args(&["/data/a"], "link")), ErrorCode::MissingParam);
        let hard_directory = set(args(&["/data/a"], "directory"), HARD, Value::Bool(true));
        assert_eq!(plan(&hard_directory), ErrorCode::ParamConflict);
        let temporary_link = set(
            set(
                args(&["/data"], "link"),
                TARGET,
                Value::Text("b".to_owned()),
            ),
            TEMPORARY,
            Value::Bool(true),
        );
        assert_eq!(plan(&temporary_link), ErrorCode::ParamConflict);
        let untyped = set(
            BoundArgs::new(COMMAND),
            PATH,
            Value::Path(abs("/data/a").to_language_string()),
        );
        let error = Create.plan(&untyped, StageInput::none(), &ctx).unwrap_err();
        assert_eq!(error.code(), ErrorCode::MissingParam);
        assert_eq!(error.fix.len(), 2);
        assert_eq!(plan(&args(&[], "file")), ErrorCode::MissingParam);
        assert_eq!(
            plan(&args(&["/data/a", "/data/a"], "file")),
            ErrorCode::ParamConflict
        );
        assert!(test.log().calls().is_empty());
    }

    /// Covers the case: stage is registered as an effect.
    #[test]
    fn stage_is_registered_as_an_effect() {
        let stages = stages();
        let descriptor = stages[0].descriptor();
        assert_eq!(descriptor.command, COMMAND);
        assert_eq!(descriptor.input, InputKinds::None);
        assert!(stages[0].as_effect().is_some());
    }

    /// Adds the mode to the arguments for the tests.
    fn with_mode(given: BoundArgs, mode: &str) -> BoundArgs {
        set(given, MODE, Value::Text(mode.to_owned()))
    }

    /// Builds the arguments that create a device for the tests.
    fn device(path: &str, kind: &str, major: i64, minor: i64) -> BoundArgs {
        let given = set(args(&[path], "device"), KIND, Value::Enum(kind.to_owned()));
        let given = set(given, MAJOR, Value::Int(major));
        set(given, MINOR, Value::Int(minor))
    }

    /// Creates the context of a Linux host for the tests.
    fn linux() -> TestContext {
        TestContext::with_host(TestHost::linux())
    }

    /// Covers the case: a fifo is created with its mode and declared.
    #[test]
    fn a_fifo_is_created_with_its_mode_and_declared() {
        let test = linux();
        let given = with_mode(args(&["/data/pipes/p"], "fifo"), "0660");
        let run = run(&test, &given).unwrap();
        assert_eq!(kind_of(&test, "/data/pipes/p"), FileKind::Special);
        let meta = test
            .fs()
            .metadata(&abs("/data/pipes/p"), Follow::NoFollow)
            .unwrap();
        assert_eq!(meta.mode & 0o7777, 0o660);
        assert_eq!(
            test.fs().special_node(&abs("/data/pipes/p")).unwrap(),
            Some(SpecialNode::fifo())
        );
        assert_eq!(run.changes.len(), 3);
        assert_every_change_declared(&test);
    }

    /// Covers the case: a fifo is planned as a created node.
    #[test]
    fn a_fifo_is_planned_as_a_created_node() {
        let test = linux();
        let mut plan = Create
            .plan(&args(&["/data/p"], "fifo"), StageInput::none(), &test.ctx())
            .unwrap();
        let ops = take_ops(&mut plan, COMMAND).unwrap();
        let op = ops.last().unwrap();
        assert_eq!(op.target.action, TargetAction::Create);
        assert!(matches!(
            &op.work,
            Work::Apply(Mutation::CreateNode { node, mode })
                if *node == SpecialNode::fifo() && mode.is_none()
        ));
    }

    /// Covers the case: a fifo is created on macos too.
    #[test]
    fn a_fifo_is_created_on_macos_too() {
        let test = TestContext::with_host(TestHost::macos());
        run(&test, &args(&["/data/p"], "fifo")).unwrap();
        assert_eq!(kind_of(&test, "/data/p"), FileKind::Special);
    }

    /// Covers the case: fifo and device are refused on windows.
    #[test]
    fn fifo_and_device_are_refused_on_windows() {
        let windows = TestContext::with_host(TestHost::windows());
        let fifo = Create
            .plan(
                &args(&["/data/p"], "fifo"),
                StageInput::none(),
                &windows.ctx(),
            )
            .unwrap_err();
        assert_eq!(fifo.code(), ErrorCode::OsOnly);
        assert!(fifo.message.contains("pipe"), "{}", fifo.message);
        let node = Create
            .plan(
                &device("/data/d", "char", 1, 3),
                StageInput::none(),
                &windows.ctx(),
            )
            .unwrap_err();
        assert_eq!(node.code(), ErrorCode::OsOnly);
        assert!(!windows.fs().exists(&abs("/data/p")));
    }

    /// Covers the case: a device node is planned with its numbers.
    #[test]
    fn a_device_node_is_planned_with_its_numbers() {
        let test = linux();
        let mut plan = Create
            .plan(
                &with_mode(device("/dev/null2", "char", 1, 3), "0666"),
                StageInput::none(),
                &test.ctx(),
            )
            .unwrap();
        let ops = take_ops(&mut plan, COMMAND).unwrap();
        let op = ops.last().unwrap();
        assert_eq!(op.target.action, TargetAction::Create);
        assert!(matches!(
            &op.work,
            Work::Apply(Mutation::CreateNode { node, mode })
                if *node == SpecialNode::device(SpecialKind::Char, 1, 3) && *mode == Some(0o666)
        ));
        let block = Create
            .plan(
                &device("/dev/b", "block", 7, 0),
                StageInput::none(),
                &test.ctx(),
            )
            .unwrap();
        assert_eq!(block.changes.len(), 2);
    }

    /// Covers the case: a device node is created and reports its numbers.
    #[test]
    fn a_device_node_is_created_and_reports_its_numbers() {
        let test = linux();
        let run = run(&test, &device("/data/d", "block", 8, 1)).unwrap();
        assert_eq!(run.changes.len(), 2);
        assert_eq!(
            test.fs().special_node(&abs("/data/d")).unwrap(),
            Some(SpecialNode::device(SpecialKind::Block, 8, 1))
        );
        assert_every_change_declared(&test);
    }

    /// Covers the case: a device needs kind major and minor.
    #[test]
    fn a_device_needs_kind_major_and_minor() {
        let test = linux();
        let missing_kind = Create
            .plan(
                &args(&["/data/d"], "device"),
                StageInput::none(),
                &test.ctx(),
            )
            .unwrap_err();
        assert_eq!(missing_kind.code(), ErrorCode::MissingParam);
        let without_numbers = set(
            args(&["/data/d"], "device"),
            KIND,
            Value::Enum("char".to_owned()),
        );
        let missing_major = Create
            .plan(&without_numbers, StageInput::none(), &test.ctx())
            .unwrap_err();
        assert_eq!(missing_major.code(), ErrorCode::MissingParam);
        assert!(missing_major.message.contains("major"));
        let negative = Create
            .plan(
                &device("/data/d", "char", -1, 0),
                StageInput::none(),
                &test.ctx(),
            )
            .unwrap_err();
        assert_eq!(negative.code(), ErrorCode::InvalidValue);
    }

    /// Covers the case: parameters of other types conflict with fifo and device ones.
    #[test]
    fn parameters_of_other_types_conflict_with_fifo_and_device_ones() {
        let test = linux();
        let kind_on_fifo = set(
            args(&["/data/p"], "fifo"),
            KIND,
            Value::Enum("char".to_owned()),
        );
        let error = Create
            .plan(&kind_on_fifo, StageInput::none(), &test.ctx())
            .unwrap_err();
        assert_eq!(error.code(), ErrorCode::ParamConflict);
        let mode_on_file = with_mode(args(&["/data/f"], "file"), "0600");
        let error = Create
            .plan(&mode_on_file, StageInput::none(), &test.ctx())
            .unwrap_err();
        assert_eq!(error.code(), ErrorCode::ParamConflict);
        let temporary = set(args(&[], "fifo"), TEMPORARY, Value::Bool(true));
        let error = Create
            .plan(&temporary, StageInput::none(), &test.ctx())
            .unwrap_err();
        assert_eq!(error.code(), ErrorCode::ParamConflict);
    }

    /// Covers the case: the mode of a fifo is octal.
    #[test]
    fn the_mode_of_a_fifo_is_octal() {
        let test = linux();
        for bad in ["rw", "0999", "17777", ""] {
            let error = Create
                .plan(
                    &with_mode(args(&["/data/p"], "fifo"), bad),
                    StageInput::none(),
                    &test.ctx(),
                )
                .unwrap_err();
            assert_eq!(error.code(), ErrorCode::InvalidValue, "{bad}");
        }
    }

    /// Covers the case: an existing fifo is kept and another entry is refused.
    #[test]
    fn an_existing_fifo_is_kept_and_another_entry_is_refused() {
        let test = linux();
        run(&test, &args(&["/data/p"], "fifo")).unwrap();
        let again = run(&test, &args(&["/data/p"], "fifo")).unwrap();
        assert!(again.changes.is_empty());
        assert_eq!(again.notable, [Notable::Unchanged]);
        let other = Create
            .plan(&args(&["/data/p"], "file"), StageInput::none(), &test.ctx())
            .unwrap_err();
        assert_eq!(other.code(), ErrorCode::Exists);
        let node = Create
            .plan(
                &device("/data/p", "char", 1, 3),
                StageInput::none(),
                &test.ctx(),
            )
            .unwrap_err();
        assert_eq!(node.code(), ErrorCode::Exists);
    }

    /// Covers the case: an existing device with other numbers is refused with its numbers.
    #[test]
    fn an_existing_device_with_other_numbers_is_refused_with_its_numbers() {
        let test = linux();
        run(&test, &device("/data/d", "char", 1, 3)).unwrap();
        let same = run(&test, &device("/data/d", "char", 1, 3)).unwrap();
        assert!(same.changes.is_empty());
        let other = Create
            .plan(
                &device("/data/d", "char", 1, 5),
                StageInput::none(),
                &test.ctx(),
            )
            .unwrap_err();
        assert_eq!(other.code(), ErrorCode::Exists);
        assert!(
            other.message.contains("char device 1:3"),
            "{}",
            other.message
        );
    }

    /// Covers the case: a preview of a node creates nothing.
    #[test]
    fn a_preview_of_a_node_creates_nothing() {
        let test = linux();
        let plan = Create
            .plan(&args(&["/data/p"], "fifo"), StageInput::none(), &test.ctx())
            .unwrap();
        assert_eq!(plan.changes.len(), 2);
        assert!(!test.fs().exists(&abs("/data/p")));
        let plan = Create
            .plan(
                &device("/data/d", "block", 8, 0),
                StageInput::none(),
                &test.ctx(),
            )
            .unwrap();
        assert_eq!(plan.changes.len(), 2);
        assert!(!test.fs().exists(&abs("/data/d")));
    }

    /// Covers the case: the device numbers of macos are narrower.
    #[test]
    fn the_device_numbers_of_macos_are_narrower() {
        let mac = TestContext::with_host(TestHost::macos());
        let error = Create
            .plan(
                &device("/data/d", "char", 256, 0),
                StageInput::none(),
                &mac.ctx(),
            )
            .unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidValue);
        Create
            .plan(
                &device("/data/d", "char", 255, 16_777_215),
                StageInput::none(),
                &mac.ctx(),
            )
            .unwrap();
    }

    /// Covers the case: a privilege error of a device names the elevated call.
    #[test]
    fn a_privilege_error_of_a_device_names_the_elevated_call() {
        let denied = || Error::new(ErrorCode::Privilege, "mknod needs root");
        let hinted = elevation_hint(denied(), &device("/dev/x", "char", 1, 3));
        assert_eq!(hinted.next_steps.len(), 1);
        assert!(hinted.next_steps[0].contains("privilege: elevated"));
        let pipe = elevation_hint(denied(), &args(&["/data/p"], "fifo"));
        assert!(pipe.next_steps.is_empty());
        let other = elevation_hint(
            Error::new(ErrorCode::Io, "x"),
            &device("/dev/x", "char", 1, 3),
        );
        assert!(other.next_steps.is_empty());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
