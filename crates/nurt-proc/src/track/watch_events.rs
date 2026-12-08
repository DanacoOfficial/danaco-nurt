// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::track::watch_events
// Responsibility:   File system events (inotify, FSEvents, `ReadDirectoryChangesW`) that narrow the scan after a run to the touched paths.
// Dependencies:     notify, nurt_contracts
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! File system events (inotify, FSEvents, `ReadDirectoryChangesW`) that
//! narrow the scan after a run to the touched paths.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use nurt_contracts::fs::AbsPath;

/// Time without new events after which delivery is considered complete.
const SETTLE_QUIET: Duration = Duration::from_millis(50);

/// Longest wait for event delivery to settle.
const SETTLE_MAX: Duration = Duration::from_millis(500);

/// Longest wait for the barrier file to be reported. FSEvents hands events
/// over after a delay that grows on a loaded machine; when the barrier does
/// not arrive in this time the events are treated as lost and the run is
/// scanned, so a slow delivery costs time and never a change.
const BARRIER_MAX: Duration = Duration::from_secs(3);

/// Interval at which the log is checked for the barrier file.
const BARRIER_POLL: Duration = Duration::from_millis(2);

/// Prefix of the name of the barrier directory.
const BARRIER_PREFIX: &str = "nurt-track-barrier";

/// Name of the private directory of the account, below the temporary
/// directory of the system, that holds the barrier directories.
const BARRIER_PARENT: &str = "nurt-track-barriers";

/// Age after which a barrier directory is the remainder of a process that
/// ended without removing it, for example one stopped by a signal.
const BARRIER_STALE: Duration = Duration::from_secs(24 * 60 * 60);

/// Most remainders that one watch removes when it starts, so that the start
/// of a run does not grow with their number.
const BARRIER_SWEEP_MAX: usize = 64;

/// How many times the creation of a barrier directory is tried when another
/// watch removes the private directory in the meantime.
const BARRIER_CREATE_TRIES: usize = 8;

/// Distinguishes the barrier directories of one process.
static BARRIER_SEQUENCE: AtomicU64 = AtomicU64::new(0);

/// Events received so far.
#[derive(Debug, Default)]
struct EventLog {
    touched: BTreeSet<PathBuf>,
    received: u64,
    lost: bool,
    /// Name of the barrier file; events of this path are not changes.
    barrier: OsString,
    /// Barrier directory, as created and as resolved by the system: events
    /// below it are not changes. FSEvents of macOS reports the creation of
    /// the directory itself, under its resolved path (`/private/var/...` for
    /// `/var/...`).
    barrier_dirs: Vec<PathBuf>,
    /// Whether an event of the barrier file arrived.
    barrier_seen: bool,
}

impl EventLog {
    fn record(&mut self, event: notify::Result<notify::Event>) {
        self.received += 1;
        match event {
            Ok(event) if event.need_rescan() => self.lost = true,
            Ok(event) if matches!(event.kind, EventKind::Access(_)) => {}
            Ok(event) => {
                for path in event.paths {
                    if path.file_name() == Some(self.barrier.as_os_str()) {
                        self.barrier_seen = true;
                    } else if !self.barrier_dirs.iter().any(|dir| path.starts_with(dir)) {
                        self.touched.insert(path);
                    }
                }
            }
            Err(_) => self.lost = true,
        }
    }
}

/// Creates `path`, readable by the owner only where the system has modes.
#[cfg(unix)]
fn create_private_dir(path: &std::path::Path) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    fs::DirBuilder::new().mode(0o700).create(path)
}

/// Creates `path`; the temporary directory of an account is private.
#[cfg(not(unix))]
fn create_private_dir(path: &std::path::Path) -> std::io::Result<()> {
    fs::create_dir(path)
}

/// Whether `meta` describes a directory that belongs to the account of the
/// process and that no other user may enter.
#[cfg(unix)]
fn private_to_process(meta: &fs::Metadata) -> bool {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    meta.is_dir()
        && meta.uid() == rustix::process::geteuid().as_raw()
        && meta.permissions().mode() & 0o077 == 0
}

/// Whether `meta` describes a directory; the temporary directory of an
/// account is private.
#[cfg(not(unix))]
fn private_to_process(meta: &fs::Metadata) -> bool {
    meta.is_dir()
}

/// Private directory below `base` that holds the barrier directories,
/// created when it is missing; `None` when it cannot be created or when the
/// name is taken by a link, a file or a directory of another account.
fn barrier_parent(base: &std::path::Path) -> Option<PathBuf> {
    let parent = base.join(BARRIER_PARENT);
    match create_private_dir(&parent) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(_) => return None,
    }
    let meta = fs::symlink_metadata(&parent).ok()?;
    private_to_process(&meta).then_some(parent)
}

/// Removes from `parent` at most [`BARRIER_SWEEP_MAX`] barrier directories
/// older than [`BARRIER_STALE`]. A process stopped by a signal does not remove
/// its barrier directory; a watch that loses its directory to the sweep
/// treats its events as lost and the run is scanned, so the sweep never costs
/// a change.
fn sweep_stale(parent: &std::path::Path, now: SystemTime) {
    let Ok(entries) = fs::read_dir(parent) else {
        return;
    };
    let mut removed = 0;
    for entry in entries.flatten() {
        if removed == BARRIER_SWEEP_MAX {
            break;
        }
        if !entry
            .file_name()
            .to_string_lossy()
            .starts_with(BARRIER_PREFIX)
        {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let stale = meta
            .modified()
            .ok()
            .and_then(|modified| now.duration_since(modified).ok())
            .is_some_and(|age| age >= BARRIER_STALE);
        if meta.is_dir() && stale && fs::remove_dir_all(entry.path()).is_ok() {
            removed += 1;
        }
    }
}

/// Private directory in which the barrier file is written; removed with the
/// value.
#[derive(Debug)]
struct BarrierDir {
    path: PathBuf,
    file: OsString,
}

impl BarrierDir {
    /// Creates a new directory in the private directory of the account below
    /// the temporary directory of the system, after removing the remainders
    /// of processes that ended without removing theirs.
    fn create() -> Option<Self> {
        Self::create_in(&std::env::temp_dir())
    }

    /// Creates a new directory in the private directory below `base`. The last
    /// barrier directory that ends takes the private directory with it, so it
    /// can be created again while another watch removes it; the creation is
    /// tried again then.
    fn create_in(base: &std::path::Path) -> Option<Self> {
        for _ in 0..BARRIER_CREATE_TRIES {
            let parent = barrier_parent(base)?;
            let now = SystemTime::now();
            sweep_stale(&parent, now);
            let nanos = now
                .duration_since(UNIX_EPOCH)
                .map_or(0, |after| after.as_nanos());
            let unique = format!(
                "{BARRIER_PREFIX}-{}-{}-{nanos}",
                std::process::id(),
                BARRIER_SEQUENCE.fetch_add(1, Ordering::Relaxed),
            );
            let path = parent.join(&unique);
            match create_private_dir(&path) {
                Ok(()) => {
                    return Some(Self {
                        path,
                        file: OsString::from(format!("{unique}.mark")),
                    });
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(_) => return None,
            }
        }
        None
    }

    /// Writes the barrier file, which the watcher reports after every event
    /// that preceded the write.
    fn mark(&self) -> bool {
        fs::write(self.path.join(&self.file), b"barrier").is_ok()
    }
}

impl Drop for BarrierDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
        // The private directory goes with the last barrier directory: a run
        // leaves nothing in the temporary directory. `remove_dir` fails while
        // another watch still has a directory in it, and that is intended.
        if let Some(parent) = self.path.parent() {
            let _ = fs::remove_dir(parent);
        }
    }
}

/// Watcher of the watched directories during a run.
pub(super) struct EventWatch {
    watcher: RecommendedWatcher,
    log: Arc<Mutex<EventLog>>,
    barrier: BarrierDir,
}

impl std::fmt::Debug for EventWatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EventWatch").finish_non_exhaustive()
    }
}

impl EventWatch {
    /// Starts watching every root recursively; `None` when the system
    /// refuses a watch (for example the inotify watch limit), in which case
    /// the run is scanned.
    ///
    /// A private directory is watched as well: the file written to it when
    /// the run ends is reported after the events that came earlier, which
    /// tells [`EventWatch::finish`] that delivery is complete.
    pub(super) fn start(roots: &[AbsPath]) -> Option<Self> {
        let barrier = BarrierDir::create()?;
        let mut barrier_dirs = vec![barrier.path.clone()];
        barrier_dirs.extend(
            fs::canonicalize(&barrier.path)
                .ok()
                .filter(|resolved| *resolved != barrier.path),
        );
        let log = Arc::new(Mutex::new(EventLog {
            barrier: barrier.file.clone(),
            barrier_dirs,
            ..EventLog::default()
        }));
        let sink = Arc::clone(&log);
        let mut watcher = notify::recommended_watcher(move |event| {
            sink.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .record(event);
        })
        .ok()?;
        for root in roots {
            watcher
                .watch(root.as_path(), RecursiveMode::Recursive)
                .ok()?;
        }
        if !roots.iter().any(|root| barrier.path.starts_with(root)) {
            watcher
                .watch(&barrier.path, RecursiveMode::NonRecursive)
                .ok()?;
        }
        Some(Self {
            watcher,
            log,
            barrier,
        })
    }

    /// Marks events as lost, as an overflow of the event queue does.
    #[cfg(test)]
    #[cfg(unix)]
    pub(super) fn lose_events(&self) {
        self.lock().lost = true;
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, EventLog> {
        self.log.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Writes the barrier file and waits until it is reported; `false` when
    /// it cannot be written or does not arrive in [`BARRIER_MAX`].
    fn wait_for_barrier(&self) -> bool {
        if !self.barrier.mark() {
            return false;
        }
        let started = Instant::now();
        while !self.lock().barrier_seen {
            if started.elapsed() >= BARRIER_MAX {
                return false;
            }
            thread::sleep(BARRIER_POLL);
        }
        true
    }

    /// Waits until event delivery is complete, stops watching and returns
    /// the touched paths; `None` when events were lost or their delivery
    /// could not be confirmed and a full scan is needed.
    pub(super) fn finish(self) -> Option<BTreeSet<PathBuf>> {
        let confirmed = self.wait_for_barrier();
        let started = Instant::now();
        let mut seen = self.lock().received;
        loop {
            thread::sleep(SETTLE_QUIET);
            let received = self.lock().received;
            if received == seen || started.elapsed() >= SETTLE_MAX {
                break;
            }
            seen = received;
        }
        drop(self.watcher);
        let log = std::mem::take(&mut *self.log.lock().unwrap_or_else(PoisonError::into_inner));
        (confirmed && !log.lost).then_some(log.touched)
    }

    /// Directory of the barrier file.
    #[cfg(test)]
    fn barrier_dir(&self) -> &std::path::Path {
        &self.barrier.path
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root(dir: &tempfile::TempDir) -> AbsPath {
        AbsPath::new(dir.path().to_owned()).expect("an absolute path")
    }

    #[test]
    fn an_event_of_the_barrier_directory_is_not_a_change() {
        let barrier = PathBuf::from("/tmp/nurt-track-barriers/nurt-track-barrier-1-0-0");
        let resolved = PathBuf::from("/private/tmp/nurt-track-barriers/nurt-track-barrier-1-0-0");
        let mut log = EventLog {
            barrier: OsString::from("nurt-track-barrier-1-0-0.mark"),
            barrier_dirs: vec![barrier.clone(), resolved.clone()],
            ..EventLog::default()
        };
        let created = |path: PathBuf| {
            Ok(
                notify::Event::new(EventKind::Create(notify::event::CreateKind::Any))
                    .add_path(path),
            )
        };
        log.record(created(resolved.clone()));
        log.record(created(barrier.join("other")));
        log.record(created(PathBuf::from("/data/changed.txt")));
        log.record(created(resolved.join("nurt-track-barrier-1-0-0.mark")));
        assert!(log.barrier_seen);
        assert_eq!(
            log.touched.into_iter().collect::<Vec<_>>(),
            vec![PathBuf::from("/data/changed.txt")]
        );
    }

    #[test]
    fn delivery_is_confirmed_and_the_barrier_is_not_a_change() {
        let dir = tempfile::tempdir().unwrap();
        let watch = EventWatch::start(&[root(&dir)]).expect("the watch starts");
        let barrier = watch.barrier_dir().to_owned();
        assert!(barrier.is_dir());
        fs::write(dir.path().join("changed.txt"), "x").unwrap();
        let touched = watch.finish().expect("events are delivered");
        assert!(touched.iter().any(|path| path.ends_with("changed.txt")));
        assert!(
            !touched
                .iter()
                .any(|path| path.to_string_lossy().contains(BARRIER_PREFIX))
        );
        assert!(!barrier.exists());
    }

    #[test]
    fn the_barrier_directory_is_removed_when_the_watch_is_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let watch = EventWatch::start(&[root(&dir)]).expect("the watch starts");
        let barrier = watch.barrier_dir().to_owned();
        drop(watch);
        assert!(!barrier.exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_stale_barrier_directory_is_removed_and_a_recent_one_is_kept() {
        let parent = tempfile::tempdir().unwrap();
        let stale = parent.path().join(format!("{BARRIER_PREFIX}-1-0-0"));
        let recent = parent.path().join(format!("{BARRIER_PREFIX}-2-0-0"));
        let other = parent.path().join("other");
        for dir in [&stale, &recent, &other] {
            fs::create_dir(dir).unwrap();
        }
        let later = SystemTime::now() + BARRIER_STALE + Duration::from_secs(60);
        fs::File::open(&recent)
            .unwrap()
            .set_modified(later)
            .unwrap();
        sweep_stale(parent.path(), later);
        assert!(!stale.exists());
        assert!(recent.exists());
        assert!(other.exists());
    }

    #[test]
    fn the_barrier_directories_lie_in_the_private_directory_of_the_account() {
        let dir = tempfile::tempdir().unwrap();
        let watch = EventWatch::start(&[root(&dir)]).expect("the watch starts");
        let parent = watch.barrier_dir().parent().unwrap().to_owned();
        assert_eq!(parent, std::env::temp_dir().join(BARRIER_PARENT));
        assert!(private_to_process(&fs::symlink_metadata(&parent).unwrap()));
    }

    #[test]
    fn the_private_directory_goes_with_the_last_barrier_directory() {
        let base = tempfile::tempdir().unwrap();
        let first = BarrierDir::create_in(base.path()).expect("the first directory");
        let second = BarrierDir::create_in(base.path()).expect("the second directory");
        let parent = base.path().join(BARRIER_PARENT);
        drop(first);
        assert!(parent.is_dir() && second.path.is_dir());
        drop(second);
        assert!(!parent.exists());
        assert!(BarrierDir::create_in(base.path()).is_some());
    }

    #[test]
    fn events_without_the_barrier_are_not_trusted() {
        let dir = tempfile::tempdir().unwrap();
        let watch = EventWatch::start(&[root(&dir)]).expect("the watch starts");
        fs::remove_dir_all(watch.barrier_dir()).unwrap();
        assert_eq!(watch.finish(), None);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
