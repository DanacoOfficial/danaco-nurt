// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sys::watch
// Responsibility:   The command watch: events of the file system as records.
// Dependencies:     nurt_contracts, notify, globset
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The command `watch`: events of the file system as records.
//!
//! `watch` observes files and directories through the facility of the system
//! (inotify, FSEvents, `ReadDirectoryChangesW`) and returns one `map` record
//! for each change: `event` (`create`, `modify`, `remove` or `rename`),
//! `path`, `type` (`file`, `directory` or `unknown`), `at` and, for a rename,
//! `from`. It is the counterpart of `fs.watch`, `inotifywait`, `fswatch` and
//! `System.IO.FileSystemWatcher`.
//!
//! The stream of records is lazy: the command ends after `count` records,
//! after `duration`, or when the execution is cancelled, and a stage after it
//! sees each record as soon as it arrives. Several events of one path in a
//! short time are reported once (`debounce`). The command only reads: it opens
//! no log operation.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant, SystemTime};

use globset::{Glob, GlobMatcher};
use notify::event::{CreateKind, ModifyKind, RemoveKind, RenameMode};
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::stage::{
    BoundArgs, CheckCtx, ExecCtx, InputKinds, ReadStage, RecordStream, StageDescriptor, StageImpl,
    StageInput, StageOutput, StaticInfo,
};
use nurt_contracts::value::{Instant as ValueInstant, Record, RecordKind, Value};

use crate::sleep::DETAIL_WAIT;

/// Name of the command in the catalog.
pub const COMMAND: &str = "watch";

const PARAM_PATH: &str = "path";
const PARAM_EVENTS: &str = "events";
const PARAM_RECURSIVE: &str = "recursive";
const PARAM_GLOB: &str = "glob";
const PARAM_COUNT: &str = "count";
const PARAM_DURATION: &str = "duration";
const PARAM_DEBOUNCE: &str = "debounce";

/// Time a wait for the next event lasts before cancellation and the time limit
/// are looked at.
const POLL: Duration = Duration::from_millis(25);
/// Debounce time when the call gives none.
const DEFAULT_DEBOUNCE: Duration = Duration::from_millis(100);
/// Time a half of a rename that the system marks with a tracker is held
/// back. The system reports the source and the destination of a rename
/// before the pair, so the halves of a pair give no records of their own; a
/// half that no pair follows within this time is a move out of the watched
/// directories, or into them, and is reported as `remove` or `create`.
const RENAME_HOLD: Duration = Duration::from_millis(100);

/// What happened to a path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Change {
    Create,
    Modify,
    Remove,
    Rename,
}

impl Change {
    const ALL: [Self; 4] = [Self::Create, Self::Modify, Self::Remove, Self::Rename];

    /// Returns the name of the change.
    fn name(self) -> &'static str {
        match self {
            Self::Create => "create",
            Self::Modify => "modify",
            Self::Remove => "remove",
            Self::Rename => "rename",
        }
    }

    /// Parses the text as a kind of change.
    fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|change| change.name() == text)
    }
}

/// The parameters of one call.
#[derive(Debug, Clone)]
struct Spec {
    paths: Vec<PathBuf>,
    events: Vec<Change>,
    mode: RecursiveMode,
    matcher: Option<GlobMatcher>,
    count: u64,
    duration: Option<Duration>,
    debounce: Duration,
}

/// Builds the error of an invalid argument.
fn invalid(name: &str, reason: impl std::fmt::Display) -> Error {
    Error::new(
        ErrorCode::InvalidValue,
        format!("`{COMMAND}` does not accept this `{name}`: {reason}"),
    )
}

/// Builds the error of an argument of a wrong type.
fn wrong_type(name: &str, expected: &str, found: &Value) -> Error {
    Error::new(
        ErrorCode::Type,
        format!(
            "`{COMMAND}` takes {expected} for `{name}`, found {}",
            found.type_name()
        ),
    )
}

/// Returns the paths of the arguments.
fn paths_param(args: &BoundArgs) -> Result<Vec<PathBuf>> {
    let item = |value: &Value| match value {
        Value::Path(path) | Value::Text(path) => Ok(PathBuf::from(path)),
        other => Err(wrong_type(PARAM_PATH, "paths", other)),
    };
    let paths: Vec<PathBuf> = match args.value(PARAM_PATH) {
        Some(Value::List(items)) => items.iter().map(item).collect::<Result<_>>()?,
        Some(single) => vec![item(single)?],
        None => {
            return Err(Error::new(
                ErrorCode::MissingParam,
                format!("`{COMMAND}` needs the path of a file or directory to watch"),
            )
            .with_fix(format!("{COMMAND} \"/home/user/app\" duration: 1m")));
        }
    };
    if paths.is_empty() {
        return Err(invalid(PARAM_PATH, "give at least one path"));
    }
    Ok(paths)
}

/// Returns the kinds of change of the arguments.
fn events_param(args: &BoundArgs) -> Result<Vec<Change>> {
    let items = match args.value(PARAM_EVENTS) {
        None | Some(Value::Null) => return Ok(Change::ALL.to_vec()),
        Some(Value::List(items)) => items.as_slice(),
        Some(other) => return Err(wrong_type(PARAM_EVENTS, "a list of events", other)),
    };
    let mut events = Vec::new();
    for item in items {
        let name = item
            .as_str()
            .ok_or_else(|| wrong_type(PARAM_EVENTS, "event names", item))?;
        let change = Change::parse(name).ok_or_else(|| {
            invalid(
                PARAM_EVENTS,
                format!("`{name}` is not an event; use create, modify, remove or rename"),
            )
        })?;
        if !events.contains(&change) {
            events.push(change);
        }
    }
    if events.is_empty() {
        return Err(invalid(PARAM_EVENTS, "give at least one event"));
    }
    Ok(events)
}

/// Returns the positive duration of the argument, if it is given.
fn positive_duration(args: &BoundArgs, name: &str) -> Result<Option<Duration>> {
    match args.value(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Duration(duration)) => duration
            .to_std()
            .map(Some)
            .ok_or_else(|| invalid(name, "it must not be negative")),
        Some(other) => Err(wrong_type(name, "a duration", other)),
    }
}

impl Spec {
    /// Builds the request from the arguments.
    fn from_args(args: &BoundArgs) -> Result<Self> {
        let matcher = match args.value(PARAM_GLOB) {
            None | Some(Value::Null) => None,
            Some(Value::Glob(pattern) | Value::Text(pattern)) => Some(
                Glob::new(pattern)
                    .map_err(|error| invalid(PARAM_GLOB, error))?
                    .compile_matcher(),
            ),
            Some(other) => return Err(wrong_type(PARAM_GLOB, "a glob", other)),
        };
        let recursive = match args.value(PARAM_RECURSIVE) {
            None | Some(Value::Null) => true,
            Some(Value::Bool(flag)) => *flag,
            Some(other) => return Err(wrong_type(PARAM_RECURSIVE, "a bool", other)),
        };
        let count = match args.value(PARAM_COUNT) {
            None | Some(Value::Null) => 0,
            Some(Value::Int(number)) => u64::try_from(*number)
                .map_err(|_| invalid(PARAM_COUNT, "it must not be negative"))?,
            Some(other) => return Err(wrong_type(PARAM_COUNT, "an integer", other)),
        };
        Ok(Self {
            paths: paths_param(args)?,
            events: events_param(args)?,
            mode: if recursive {
                RecursiveMode::Recursive
            } else {
                RecursiveMode::NonRecursive
            },
            matcher,
            count,
            duration: positive_duration(args, PARAM_DURATION)?,
            debounce: positive_duration(args, PARAM_DEBOUNCE)?.unwrap_or(DEFAULT_DEBOUNCE),
        })
    }
}

/// One change of a path as the stream reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Observed {
    change: Change,
    path: PathBuf,
    from: Option<PathBuf>,
    at: SystemTime,
    /// The directory flag that the event of the change states, if any.
    hint: Option<bool>,
}

/// One half of a rename, the source or the destination, held back until the
/// system reports the pair or [`RENAME_HOLD`] passes.
#[derive(Debug, Clone)]
struct Half {
    /// The tracker that the system gives both halves and the pair.
    tracker: usize,
    /// `remove` for the source, `create` for the destination.
    change: Change,
    path: PathBuf,
    arrived: Instant,
    at: SystemTime,
}

/// The changes that an event of the watcher stands for.
fn changes_of(event: &notify::Event) -> Vec<(Change, PathBuf, Option<PathBuf>)> {
    let path_at = |index: usize| event.paths.get(index).cloned();
    match &event.kind {
        EventKind::Create(_) => event
            .paths
            .iter()
            .map(|path| (Change::Create, path.clone(), None))
            .collect(),
        EventKind::Remove(_) => event
            .paths
            .iter()
            .map(|path| (Change::Remove, path.clone(), None))
            .collect(),
        EventKind::Modify(ModifyKind::Name(RenameMode::Both)) => match (path_at(0), path_at(1)) {
            (Some(from), Some(to)) => vec![(Change::Rename, to, Some(from))],
            _ => Vec::new(),
        },
        EventKind::Modify(ModifyKind::Name(RenameMode::From)) => path_at(0)
            .map(|path| vec![(Change::Remove, path, None)])
            .unwrap_or_default(),
        EventKind::Modify(ModifyKind::Name(RenameMode::To)) => path_at(0)
            .map(|path| vec![(Change::Create, path, None)])
            .unwrap_or_default(),
        EventKind::Modify(ModifyKind::Name(_)) => event
            .paths
            .iter()
            .map(|path| (Change::Rename, path.clone(), None))
            .collect(),
        EventKind::Modify(_) | EventKind::Any => event
            .paths
            .iter()
            .map(|path| (Change::Modify, path.clone(), None))
            .collect(),
        EventKind::Access(_) | EventKind::Other => Vec::new(),
    }
}

/// Kind of the entry a change names, read when the change is reported.
fn entry_type(change: Change, path: &Path, hint: Option<bool>) -> &'static str {
    if change == Change::Remove {
        return match hint {
            Some(true) => "directory",
            Some(false) => "file",
            None => "unknown",
        };
    }
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => "directory",
        Ok(meta) if meta.is_file() => "file",
        Ok(_) => "unknown",
        Err(_) => "unknown",
    }
}

/// The directory flag that a kind of event states, when it states one.
fn directory_hint(kind: &EventKind) -> Option<bool> {
    match kind {
        EventKind::Create(CreateKind::Folder) | EventKind::Remove(RemoveKind::Folder) => Some(true),
        EventKind::Create(CreateKind::File) | EventKind::Remove(RemoveKind::File) => Some(false),
        _ => None,
    }
}

/// Whether the path names the temporary file of an atomic write of Nurt
/// (`.nurt-tmp-<operation>-<index>`), which the write renames onto its target.
fn is_write_temporary(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.starts_with(".nurt-tmp-"))
}

/// The events that arrived, filtered and merged, in order.
struct Collector {
    spec: Spec,
    /// The watched paths as given and in canonical form; FSEvents reports
    /// canonical paths, such as `/private/var` for `/var` on macOS.
    roots: Vec<PathBuf>,
    pending: HashMap<PathBuf, Instant>,
    /// Halves of renames held back until their pair, in order of arrival.
    halves: Vec<Half>,
}

impl Collector {
    /// Creates the collector of the events for the request.
    fn new(spec: Spec) -> Self {
        let roots = spec
            .paths
            .iter()
            .flat_map(|path| std::iter::once(path.clone()).chain(std::fs::canonicalize(path).ok()))
            .collect();
        Self {
            spec,
            roots,
            pending: HashMap::new(),
            halves: Vec::new(),
        }
    }

    /// The observations that an event adds, after the filters of the call,
    /// preceded by the halves of renames whose time to wait for a pair passed.
    ///
    /// inotify reports a rename within the watched directories as its source,
    /// its destination and then the pair, all with the tracker of the rename.
    /// The source is held back, and so is a destination whose source is held;
    /// the pair discards both, so the rename gives one `rename` record.
    fn accept(&mut self, event: &notify::Event, now: Instant) -> Vec<Observed> {
        let mut accepted = self.release(now, false);
        if let (EventKind::Modify(ModifyKind::Name(mode)), Some(tracker)) =
            (&event.kind, event.tracker())
        {
            let held = self.halves.iter().any(|half| half.tracker == tracker);
            let change = match mode {
                RenameMode::Both => {
                    self.halves.retain(|half| half.tracker != tracker);
                    None
                }
                RenameMode::From => Some(Change::Remove),
                RenameMode::To if held => Some(Change::Create),
                _ => None,
            };
            if let Some(change) = change {
                let at = SystemTime::now();
                self.halves.extend(event.paths.iter().map(|path| Half {
                    tracker,
                    change,
                    path: path.clone(),
                    arrived: now,
                    at,
                }));
                return accepted;
            }
        }
        let hint = directory_hint(&event.kind);
        let at = SystemTime::now();
        for (change, path, from) in changes_of(event) {
            if let Some(observed) = self.admit(change, path, from, hint, at, now) {
                accepted.push(observed);
            }
        }
        if self.pending.len() > 4096 {
            let debounce = self.spec.debounce;
            self.pending
                .retain(|_, last| now.duration_since(*last) < debounce);
        }
        accepted
    }

    /// The held halves of renames that waited [`RENAME_HOLD`] for their pair,
    /// or all of them when `all` is set, as moves out of the watched
    /// directories (`remove`) or into them (`create`).
    fn release(&mut self, now: Instant, all: bool) -> Vec<Observed> {
        let (due, kept): (Vec<Half>, Vec<Half>) = std::mem::take(&mut self.halves)
            .into_iter()
            .partition(|half| all || now.saturating_duration_since(half.arrived) >= RENAME_HOLD);
        self.halves = kept;
        due.into_iter()
            .filter_map(|half| self.admit(half.change, half.path, None, None, half.at, now))
            .collect()
    }

    /// The observation of one change, unless a filter of the call drops it or
    /// it repeats a modification within the debounce time.
    fn admit(
        &mut self,
        change: Change,
        path: PathBuf,
        from: Option<PathBuf>,
        hint: Option<bool>,
        at: SystemTime,
        now: Instant,
    ) -> Option<Observed> {
        // The temporary file of an atomic write of Nurt is no change of its
        // own; its rename onto the target is the change of the target.
        if is_write_temporary(&path) {
            return None;
        }
        let (change, from) = match from {
            Some(source) if is_write_temporary(&source) => (Change::Modify, None),
            other => (change, other),
        };
        if !self.spec.events.contains(&change) {
            return None;
        }
        // A watched path exists when the watch starts; FSEvents may still
        // report its creation shortly before the start, which is no change.
        if change == Change::Create && self.roots.contains(&path) {
            return None;
        }
        if let Some(matcher) = &self.spec.matcher {
            let name = path.file_name().map(Path::new).unwrap_or(path.as_path());
            if !matcher.is_match(&path) && !matcher.is_match(name) {
                return None;
            }
        }
        let repeated = self
            .pending
            .get(&path)
            .is_some_and(|last| now.duration_since(*last) < self.spec.debounce);
        self.pending.insert(path.clone(), now);
        if repeated && change == Change::Modify {
            return None;
        }
        Some(Observed {
            change,
            path,
            from,
            at,
            hint,
        })
    }
}

/// Builds the record of the observed event.
fn record(observed: &Observed) -> Record {
    let mut record = Record::new(RecordKind::Map)
        .with("event", Value::Text(observed.change.name().to_owned()))
        .with(
            "path",
            Value::Path(observed.path.to_string_lossy().replace('\\', "/")),
        )
        .with(
            "type",
            Value::Text(entry_type(observed.change, &observed.path, observed.hint).to_owned()),
        );
    if let Some(from) = &observed.from {
        record.set(
            "from",
            Value::Path(from.to_string_lossy().replace('\\', "/")),
        );
    }
    record.set(
        "at",
        ValueInstant::from_system_time(observed.at).map_or(Value::Null, Value::Instant),
    );
    record
}

/// The stream of the records of a call.
struct Events<'a> {
    ctx: &'a ExecCtx,
    receiver: Receiver<notify::Result<notify::Event>>,
    collector: Collector,
    queue: std::collections::VecDeque<Record>,
    produced: u64,
    deadline: Option<Instant>,
    failed: bool,
    _watcher: RecommendedWatcher,
}

impl Events<'_> {
    /// Reports whether the requested number of events was produced.
    fn finished(&self) -> bool {
        self.collector.spec.count > 0 && self.produced >= self.collector.spec.count
    }

    /// Takes the event and adds its records.
    fn take(&mut self, event: notify::Result<notify::Event>) -> Result<()> {
        let event = event.map_err(|error| {
            Error::new(
                ErrorCode::Io,
                format!("the file system watch failed: {error}"),
            )
        })?;
        for observed in self.collector.accept(&event, Instant::now()) {
            self.queue.push_back(record(&observed));
        }
        Ok(())
    }

    /// Adds the records of the halves of renames that waited for their pair
    /// long enough, or of all of them when `all` is set; returns whether it
    /// added any.
    fn release(&mut self, all: bool) -> bool {
        let released = self.collector.release(Instant::now(), all);
        let added = !released.is_empty();
        self.queue.extend(released.iter().map(record));
        added
    }
}

impl Iterator for Events<'_> {
    type Item = Result<Record>;

    /// Returns the next item.
    fn next(&mut self) -> Option<Self::Item> {
        if self.failed {
            return None;
        }
        loop {
            if self.finished() {
                return None;
            }
            if let Some(record) = self.queue.pop_front() {
                self.produced += 1;
                return Some(Ok(record));
            }
            if let Err(error) = self.ctx.checkpoint() {
                self.failed = true;
                return Some(Err(error));
            }
            if self.deadline.is_some_and(|end| Instant::now() >= end) {
                if self.release(true) {
                    continue;
                }
                return None;
            }
            let wait = self.deadline.map_or(POLL, |end| {
                end.saturating_duration_since(Instant::now()).min(POLL)
            });
            match self.receiver.recv_timeout(wait) {
                Ok(event) => {
                    if let Err(error) = self.take(event) {
                        self.failed = true;
                        return Some(Err(error));
                    }
                }
                Err(RecvTimeoutError::Timeout) => {
                    self.release(false);
                }
                Err(RecvTimeoutError::Disconnected) => {
                    if !self.release(true) {
                        return None;
                    }
                }
            }
        }
    }
}

/// Builds the error of a failed watch of the path.
fn watch_error(path: &Path, error: &notify::Error) -> Error {
    let code = match &error.kind {
        notify::ErrorKind::PathNotFound => ErrorCode::NotFound,
        notify::ErrorKind::MaxFilesWatch => ErrorCode::Limit,
        notify::ErrorKind::Io(io) if io.kind() == std::io::ErrorKind::PermissionDenied => {
            ErrorCode::Permission
        }
        _ => ErrorCode::Io,
    };
    Error::new(code, format!("cannot watch `{}`: {error}", path.display()))
        .with_found(path.to_string_lossy().into_owned())
}

/// Starts the watch of a call and returns the stream of its records.
fn start<'a>(spec: Spec, ctx: &'a ExecCtx) -> Result<Events<'a>> {
    ctx.checkpoint()?;
    let (sender, receiver) = mpsc::channel();
    let mut watcher = notify::recommended_watcher(move |event| {
        sender.send(event).ok();
    })
    .map_err(|error| Error::new(ErrorCode::Io, format!("cannot start the watch: {error}")))?;
    for path in &spec.paths {
        watcher
            .watch(path, spec.mode)
            .map_err(|error| watch_error(path, &error))?;
    }
    let deadline = spec.duration.map(|duration| Instant::now() + duration);
    Ok(Events {
        ctx,
        receiver,
        collector: Collector::new(spec),
        queue: std::collections::VecDeque::new(),
        produced: 0,
        deadline,
        failed: false,
        _watcher: watcher,
    })
}

/// Implementation of the `watch` command.
///
/// ```
/// use nurt_contracts::stage::StageImpl;
/// use nurt_sys::watch::Watch;
///
/// assert_eq!(Watch::new().descriptor().command, "watch");
/// ```
#[derive(Debug, Clone, Copy, Default)]
pub struct Watch;

impl Watch {
    /// Creates the command implementation.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

impl StageImpl for Watch {
    /// Returns the descriptor of the stage.
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: COMMAND.to_owned(),
            source: true,
            input: InputKinds::None,
        }
    }

    /// Checks the arguments of the command and returns its static information.
    fn check(&self, args: &BoundArgs, _ctx: &CheckCtx<'_>) -> Result<StaticInfo> {
        let spec = Spec::from_args(args)?;
        let mut info = StaticInfo {
            waits: true,
            paths: spec
                .paths
                .iter()
                .map(|path| path.to_string_lossy().into_owned())
                .collect(),
            ..StaticInfo::default()
        };
        if let Some(duration) = spec
            .duration
            .and_then(nurt_contracts::value::Duration::from_std)
        {
            info.details
                .insert(DETAIL_WAIT.to_owned(), Value::Duration(duration));
        }
        Ok(info)
    }

    /// Returns the stage as a read stage.
    fn as_read(&self) -> Option<&dyn ReadStage> {
        Some(self)
    }
}

impl ReadStage for Watch {
    /// Runs the command and returns the records of the events.
    fn execute<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<StageOutput<'a>> {
        let events = start(Spec::from_args(args)?, ctx)?;
        Ok(StageOutput::records(RecordStream::new(events)))
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::thread;

    use nurt_contracts::stage::ArgValue;
    use nurt_testkit::ctx::TestContext;

    use super::*;

    /// Builds the arguments of the command for the tests.
    fn args(pairs: &[(&str, Value)]) -> BoundArgs {
        let mut bound = BoundArgs::new(COMMAND);
        for (name, value) in pairs {
            bound.insert(*name, ArgValue::Value(value.clone()), false);
        }
        bound
    }

    /// Builds a path value for the tests.
    fn path_value(path: &Path) -> Value {
        Value::Path(path.to_string_lossy().replace('\\', "/"))
    }

    /// Builds a duration value of the milliseconds for the tests.
    fn duration(millis: i64) -> Value {
        Value::Duration(nurt_contracts::value::Duration::from_millis(millis))
    }

    /// Builds a text value for the tests.
    fn text(value: &str) -> Value {
        Value::Text(value.to_owned())
    }

    /// Collects the records produced while the action runs for the tests.
    fn collect(pairs: &[(&str, Value)], action: impl FnOnce() + Send) -> Vec<Record> {
        let context = TestContext::new();
        let ctx = context.ctx();
        let bound = args(pairs);
        thread::scope(|scope| {
            let stream = Watch.execute(&bound, StageInput::none(), &ctx).unwrap();
            scope.spawn(|| {
                thread::sleep(Duration::from_millis(300));
                action();
            });
            match stream.data {
                nurt_contracts::stage::StageData::Records(records) => {
                    records.collect::<Result<Vec<_>>>().unwrap()
                }
                other => panic!("unexpected output {other:?}"),
            }
        })
    }

    /// Returns the text of the field of the record for the tests.
    fn field<'a>(record: &'a Record, name: &str) -> &'a str {
        record.get(name).and_then(Value::as_str).unwrap_or_default()
    }

    /// Covers the case: a created file is reported with its path and type.
    #[test]
    fn a_created_file_is_reported_with_its_path_and_type() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("new.txt");
        let created = target.clone();
        let records = collect(
            &[
                ("path", path_value(dir.path())),
                ("count", Value::Int(1)),
                ("events", Value::List(vec![text("create")])),
                ("duration", duration(10_000)),
            ],
            move || fs::write(created, "x").unwrap(),
        );
        assert_eq!(records.len(), 1, "{records:?}");
        assert_eq!(field(&records[0], "event"), "create");
        assert!(
            field(&records[0], "path").ends_with("/new.txt"),
            "{records:?}"
        );
        assert_eq!(field(&records[0], "type"), "file");
        assert!(matches!(records[0].get("at"), Some(Value::Instant(_))));
    }

    /// Covers the case: a change of a file and its removal are reported in order.
    #[test]
    fn a_change_of_a_file_and_its_removal_are_reported_in_order() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("a.log");
        fs::write(&target, "one").unwrap();
        let worked = target.clone();
        let records = collect(
            &[
                ("path", path_value(dir.path())),
                ("duration", duration(1500)),
                ("debounce", duration(1)),
                ("events", Value::List(vec![text("modify"), text("remove")])),
            ],
            move || {
                fs::write(&worked, "two").unwrap();
                thread::sleep(Duration::from_millis(300));
                fs::remove_file(&worked).unwrap();
            },
        );
        let names: Vec<&str> = records
            .iter()
            .map(|record| field(record, "event"))
            .collect();
        assert!(names.contains(&"modify"), "{names:?}");
        assert_eq!(names.last(), Some(&"remove"), "{names:?}");
    }

    /// Covers the case: a glob keeps only the matching names.
    #[test]
    fn a_glob_keeps_only_the_matching_names() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().to_path_buf();
        let records = collect(
            &[
                ("path", path_value(dir.path())),
                ("glob", text("*.rs")),
                ("events", Value::List(vec![text("create")])),
                ("duration", duration(1200)),
            ],
            move || {
                fs::write(base.join("skip.txt"), "x").unwrap();
                fs::write(base.join("keep.rs"), "x").unwrap();
            },
        );
        assert_eq!(records.len(), 1);
        assert!(field(&records[0], "path").ends_with("/keep.rs"));
    }

    /// Covers the case: without changes the stream ends after its duration.
    #[test]
    fn without_changes_the_stream_ends_after_its_duration() {
        let dir = tempfile::tempdir().unwrap();
        let started = Instant::now();
        let records = collect(
            &[
                ("path", path_value(dir.path())),
                ("duration", duration(400)),
            ],
            || {},
        );
        assert!(records.is_empty(), "{records:?}");
        assert!(started.elapsed() >= Duration::from_millis(300));
    }

    /// Covers the case: a cancelled execution ends the stream with its error.
    #[test]
    fn a_cancelled_execution_ends_the_stream_with_its_error() {
        let dir = tempfile::tempdir().unwrap();
        let context = TestContext::new();
        let ctx = context.ctx();
        let bound = args(&[("path", path_value(dir.path()))]);
        let output = Watch.execute(&bound, StageInput::none(), &ctx).unwrap();
        ctx.cancel()
            .cancel(nurt_contracts::stage::CancelReason::Requested);
        let nurt_contracts::stage::StageData::Records(mut records) = output.data else {
            panic!("expected records");
        };
        let error = records.next().unwrap().unwrap_err();
        assert_eq!(error.code(), ErrorCode::Cancelled);
        assert!(records.next().is_none());
    }

    /// Covers the case: a missing path is reported before any wait.
    #[test]
    fn a_missing_path_is_reported_before_any_wait() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("missing");
        let context = TestContext::new();
        let ctx = context.ctx();
        let bound = args(&[("path", path_value(&missing))]);
        let error = Watch
            .execute(&bound, StageInput::none(), &ctx)
            .map(|_| ())
            .unwrap_err();
        assert_eq!(error.code(), ErrorCode::NotFound);
    }

    /// Covers the case: the parameters are validated.
    #[test]
    fn the_parameters_are_validated() {
        let cases: Vec<(Vec<(&str, Value)>, ErrorCode)> = vec![
            (vec![], ErrorCode::MissingParam),
            (
                vec![("path", Value::List(Vec::new()))],
                ErrorCode::InvalidValue,
            ),
            (
                vec![
                    ("path", Value::Path("/tmp".to_owned())),
                    ("events", Value::List(vec![text("open")])),
                ],
                ErrorCode::InvalidValue,
            ),
            (
                vec![
                    ("path", Value::Path("/tmp".to_owned())),
                    ("events", Value::List(Vec::new())),
                ],
                ErrorCode::InvalidValue,
            ),
            (
                vec![
                    ("path", Value::Path("/tmp".to_owned())),
                    ("count", Value::Int(-1)),
                ],
                ErrorCode::InvalidValue,
            ),
            (
                vec![
                    ("path", Value::Path("/tmp".to_owned())),
                    ("glob", text("[")),
                ],
                ErrorCode::InvalidValue,
            ),
            (
                vec![
                    ("path", Value::Path("/tmp".to_owned())),
                    ("recursive", Value::Int(1)),
                ],
                ErrorCode::Type,
            ),
        ];
        for (pairs, code) in cases {
            let error = Spec::from_args(&args(&pairs)).unwrap_err();
            assert_eq!(error.code(), code, "{pairs:?}");
        }
        let spec = Spec::from_args(&args(&[("path", Value::Path("/tmp".to_owned()))])).unwrap();
        assert_eq!(spec.events.len(), 4);
        assert_eq!(spec.debounce, DEFAULT_DEBOUNCE);
        assert!(matches!(spec.mode, RecursiveMode::Recursive));
    }

    /// Builds an event of the kind for the paths for the tests.
    fn event(kind: EventKind, paths: &[&str]) -> notify::Event {
        let mut event = notify::Event::new(kind);
        for path in paths {
            event = event.add_path(PathBuf::from(path));
        }
        event
    }

    /// Covers the case: events of the watcher become changes.
    #[test]
    fn events_of_the_watcher_become_changes() {
        let rename = event(
            EventKind::Modify(ModifyKind::Name(RenameMode::Both)),
            &["/a/old", "/a/new"],
        );
        assert_eq!(
            changes_of(&rename),
            [(
                Change::Rename,
                PathBuf::from("/a/new"),
                Some(PathBuf::from("/a/old"))
            )]
        );
        let moved_out = event(
            EventKind::Modify(ModifyKind::Name(RenameMode::From)),
            &["/a/x"],
        );
        assert_eq!(changes_of(&moved_out)[0].0, Change::Remove);
        let moved_in = event(
            EventKind::Modify(ModifyKind::Name(RenameMode::To)),
            &["/a/x"],
        );
        assert_eq!(changes_of(&moved_in)[0].0, Change::Create);
        let access = event(
            EventKind::Access(notify::event::AccessKind::Read),
            &["/a/x"],
        );
        assert!(changes_of(&access).is_empty());
        assert_eq!(
            changes_of(&event(EventKind::Remove(RemoveKind::File), &["/a/x"]))[0].0,
            Change::Remove
        );
    }

    /// Covers the case: a burst of modifications of one path is reported once.
    #[test]
    fn a_burst_of_modifications_of_one_path_is_reported_once() {
        let spec = Spec::from_args(&args(&[
            ("path", Value::Path("/tmp".to_owned())),
            ("debounce", duration(500)),
        ]))
        .unwrap();
        let mut collector = Collector::new(spec);
        let modify = event(EventKind::Modify(ModifyKind::Any), &["/tmp/a"]);
        let now = Instant::now();
        assert_eq!(collector.accept(&modify, now).len(), 1);
        assert!(
            collector
                .accept(&modify, now + Duration::from_millis(10))
                .is_empty()
        );
        assert_eq!(
            collector
                .accept(&modify, now + Duration::from_millis(900))
                .len(),
            1
        );
        let created = event(EventKind::Create(CreateKind::File), &["/tmp/a"]);
        assert_eq!(
            collector
                .accept(&created, now + Duration::from_millis(910))
                .len(),
            1
        );
    }

    /// Covers the case: the source and the destination of a rename that the
    /// system reports before the pair give no records of their own.
    #[test]
    fn the_halves_of_a_paired_rename_give_no_records_of_their_own() {
        let spec = Spec::from_args(&args(&[("path", Value::Path("/tmp".to_owned()))])).unwrap();
        let mut collector = Collector::new(spec);
        let half = |mode: RenameMode, path: &str| {
            event(EventKind::Modify(ModifyKind::Name(mode)), &[path]).set_tracker(7)
        };
        let now = Instant::now();
        assert!(
            collector
                .accept(&half(RenameMode::From, "/tmp/old"), now)
                .is_empty()
        );
        assert!(
            collector
                .accept(&half(RenameMode::To, "/tmp/new"), now)
                .is_empty()
        );
        let pair = event(
            EventKind::Modify(ModifyKind::Name(RenameMode::Both)),
            &["/tmp/old", "/tmp/new"],
        )
        .set_tracker(7);
        let accepted = collector.accept(&pair, now);
        assert_eq!(accepted.len(), 1, "{accepted:?}");
        assert_eq!(accepted[0].change, Change::Rename);
        assert_eq!(accepted[0].path, PathBuf::from("/tmp/new"));
        assert_eq!(accepted[0].from, Some(PathBuf::from("/tmp/old")));
        assert!(collector.release(now + RENAME_HOLD, true).is_empty());
    }

    /// Covers the case: a move out of the watched directories is a removal
    /// once no pair followed within the hold time, and a move into them is a
    /// creation at once.
    #[test]
    fn a_move_out_without_a_pair_is_a_removal_and_a_move_in_a_creation() {
        let spec = Spec::from_args(&args(&[("path", Value::Path("/tmp".to_owned()))])).unwrap();
        let mut collector = Collector::new(spec);
        let now = Instant::now();
        let moved_out = event(
            EventKind::Modify(ModifyKind::Name(RenameMode::From)),
            &["/tmp/gone"],
        )
        .set_tracker(8);
        assert!(collector.accept(&moved_out, now).is_empty());
        assert!(
            collector
                .release(now + Duration::from_millis(10), false)
                .is_empty()
        );
        let released = collector.release(now + RENAME_HOLD, false);
        assert_eq!(released.len(), 1, "{released:?}");
        assert_eq!(released[0].change, Change::Remove);
        assert_eq!(released[0].path, PathBuf::from("/tmp/gone"));
        let moved_in = event(
            EventKind::Modify(ModifyKind::Name(RenameMode::To)),
            &["/tmp/came"],
        )
        .set_tracker(9);
        let accepted = collector.accept(&moved_in, now + RENAME_HOLD);
        assert_eq!(accepted.len(), 1, "{accepted:?}");
        assert_eq!(accepted[0].change, Change::Create);
    }

    /// Covers the case: a rename within the watched directory is one record
    /// with the old path, not a removal and a creation as well. inotify
    /// reports the pair; other systems report renames differently.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_rename_within_the_watched_directory_is_one_record() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("old.txt");
        fs::write(&old, "x").unwrap();
        let new = dir.path().join("new.txt");
        let records = collect(
            &[
                ("path", path_value(dir.path())),
                ("duration", duration(1200)),
            ],
            move || fs::rename(&old, &new).unwrap(),
        );
        let events: Vec<&str> = records
            .iter()
            .map(|record| field(record, "event"))
            .collect();
        assert_eq!(events, ["rename"], "{records:?}");
        assert!(field(&records[0], "path").ends_with("/new.txt"));
        assert!(field(&records[0], "from").ends_with("/old.txt"));
    }

    /// Covers the case: the static check names the paths and the wait.
    #[test]
    fn the_static_check_names_the_paths_and_the_wait() {
        use nurt_contracts::config::Config;
        use nurt_contracts::spec::StageSpec;
        use nurt_testkit::host::TestHost;

        let bound = args(&[
            ("path", Value::Path("/home/user/app".to_owned())),
            ("duration", duration(5000)),
        ]);
        let entry: toml::Value = {
            let path = format!(
                "{}/../../catalog/system.toml",
                std::env::var("CARGO_MANIFEST_DIR")
                    .as_deref()
                    .unwrap_or(env!("CARGO_MANIFEST_DIR"))
            );
            let table: toml::Table = std::fs::read_to_string(path).unwrap().parse().unwrap();
            table["command"]
                .as_array()
                .unwrap()
                .iter()
                .find(|item| item["name"].as_str() == Some(COMMAND))
                .unwrap()
                .clone()
        };
        let spec: StageSpec = entry.try_into().unwrap();
        let host = TestHost::native();
        let config = Config::default();
        let info = Watch
            .check(&bound, &CheckCtx::new(&spec, &host, &config))
            .unwrap();
        assert!(info.waits);
        assert_eq!(info.paths, ["/home/user/app"]);
        assert!(info.details.contains_key(DETAIL_WAIT));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
