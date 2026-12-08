// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::os::linux
// Responsibility:   Process group measurement through `/proc` and memory limits through a delegated cgroup v2.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Process group measurement through `/proc` and memory limits through a
//! delegated cgroup v2.
//!
//! A cgroup is used only for a memory limit and only when the parent of the
//! cgroup of this process enables the memory controller for its children and
//! accepts processes from this process (`cgroup.subtree_control` lists
//! `memory`, `cgroup.procs` is writable). The child joins the new cgroup
//! before `exec`. Without delegation the memory of the group is measured and
//! the supervisor ends the group at the limit.

use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::os::fd::{AsRawFd, RawFd};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use nurt_contracts::error::Result;
use nurt_contracts::record::LimitHit;

use super::io_error;
use crate::iface::{ProcessLimits, ResourceUsage};

/// Mount point of the unified cgroup hierarchy.
const CGROUP_ROOT: &str = "/sys/fs/cgroup";
/// Controller required for the memory limit.
const MEMORY_CONTROLLER: &str = "memory";
/// Time to wait for a cgroup to become empty before it is removed.
const CGROUP_RELEASE_WAIT: Duration = Duration::from_secs(1);
/// Interval of the checks for an empty cgroup.
const CGROUP_RELEASE_POLL: Duration = Duration::from_millis(10);

/// Nanoseconds in one second.
const NANOS_PER_SECOND: u64 = 1_000_000_000;

/// File that lists the file locks of the system, with the processes that wait
/// for them.
const LOCKS_FILE: &str = "/proc/locks";

/// Position of the marker `->` of a waiting entry in a line of `/proc/locks`.
const LOCK_MARKER: usize = 1;

/// Position of the process identifier of a waiting entry in a line of
/// `/proc/locks`, after the marker, the class, the kind and the mode.
const LOCK_WAITER: usize = 5;

/// State of a process in uninterruptible sleep, which is where a process waits
/// for a disk or a network file system.
const STATE_DISK_WAIT: char = 'D';

/// Positions in `/proc/<pid>/stat`, counted from the field after the
/// command name.
const STAT_STATE: usize = 0;
const STAT_PGRP: usize = 2;
const STAT_UTIME: usize = 11;
const STAT_STIME: usize = 12;
const STAT_RSS: usize = 21;

/// Suffix of the cgroups created by this process.
static CGROUP_SEQUENCE: AtomicU64 = AtomicU64::new(0);

/// Group membership, measurement and kernel limits of one tree.
pub(super) struct Membership {
    cgroup: Option<Cgroup>,
    clock_ticks: u64,
    page_size: u64,
    seen_cpu: Mutex<HashMap<u32, Duration>>,
    /// A member of the group waited for a lock or for the disk at the last
    /// measurement.
    waiting: AtomicBool,
}

impl Membership {
    /// Prepares measurement and, when delegated, a cgroup with the memory
    /// limit. Falls back to measurement when the cgroup cannot be set up.
    pub(super) fn prepare(limits: &ProcessLimits) -> Self {
        let cgroup = limits.max_memory.and_then(Cgroup::create);
        // SAFETY: `sysconf` has no preconditions.
        let clock_ticks = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
        // SAFETY: as above.
        let page_size = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
        Self {
            cgroup,
            clock_ticks: u64::try_from(clock_ticks).unwrap_or(0),
            page_size: u64::try_from(page_size).unwrap_or(0),
            seen_cpu: Mutex::new(HashMap::new()),
            waiting: AtomicBool::new(false),
        }
    }

    /// A member of the group waited, at the last measurement, for a file lock
    /// that another process holds or for the disk. Such a program is not
    /// stalled: it waits for something outside the tree, and the time limit
    /// of the run still ends it.
    pub(super) fn waiting(&self) -> bool {
        self.waiting.load(Ordering::Relaxed)
    }

    /// The kernel enforces the memory limit.
    pub(super) fn enforces_memory(&self) -> bool {
        self.cgroup.is_some()
    }

    /// Descriptor the child writes `0` to in order to join the cgroup.
    pub(super) fn join_descriptor(&self) -> Option<RawFd> {
        self.cgroup.as_ref().map(|cgroup| cgroup.procs.as_raw_fd())
    }

    /// Ends every process of the cgroup, including processes that left the
    /// process group.
    pub(super) fn kill(&self, _root: Option<libc::pid_t>) {
        if let Some(cgroup) = &self.cgroup {
            cgroup.kill();
        }
    }

    /// Processor time and resident memory of the processes in group `pgid`.
    ///
    /// The processor time of a member that ended is kept at its last value,
    /// so the total does not decrease.
    pub(super) fn sample(&self, pgid: libc::pid_t) -> Result<ResourceUsage> {
        let entries = fs::read_dir("/proc").map_err(|error| io_error("read /proc", &error))?;
        let mut rss_pages: u64 = 0;
        let mut members: Vec<u32> = Vec::new();
        let mut disk_wait = false;
        let mut seen = self
            .seen_cpu
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        for entry in entries.flatten() {
            let Some(pid) = entry
                .file_name()
                .to_str()
                .and_then(|name| name.parse().ok())
            else {
                continue;
            };
            let Ok(stat) = fs::read_to_string(entry.path().join("stat")) else {
                continue;
            };
            let Some(member) = parse_stat(&stat) else {
                continue;
            };
            if member.pgrp != pgid {
                continue;
            }
            rss_pages = rss_pages.saturating_add(member.rss_pages);
            members.push(pid);
            disk_wait |= member.state == STATE_DISK_WAIT;
            let cpu = self.ticks(member.cpu_ticks);
            let entry = seen.entry(pid).or_insert(cpu);
            *entry = (*entry).max(cpu);
        }
        let mut cpu_time = seen
            .values()
            .fold(Duration::ZERO, |sum, cpu| sum.saturating_add(*cpu));
        if let Some(cgroup_cpu) = self.cpu_time() {
            cpu_time = cpu_time.max(cgroup_cpu);
        }
        let lock_wait = !disk_wait
            && fs::read_to_string(LOCKS_FILE)
                .is_ok_and(|locks| members.iter().any(|pid| waits_for_lock(&locks, *pid)));
        self.waiting
            .store(disk_wait || lock_wait, Ordering::Relaxed);
        Ok(ResourceUsage {
            cpu_time,
            max_rss: rss_pages.saturating_mul(self.page_size),
        })
    }

    /// The kernel ended a process of the cgroup at the memory limit.
    pub(super) fn limit_hit(&self) -> Option<LimitHit> {
        self.cgroup
            .as_ref()
            .filter(|cgroup| cgroup.out_of_memory())
            .map(|_| LimitHit::Memory)
    }

    /// Processor time of every process that ran in the cgroup.
    pub(super) fn cpu_time(&self) -> Option<Duration> {
        self.cgroup.as_ref().and_then(Cgroup::cpu_time)
    }

    /// Removes the cgroup once its processes ended.
    pub(super) fn release(&self) {
        if let Some(cgroup) = &self.cgroup {
            cgroup.remove();
        }
    }

    fn ticks(&self, ticks: u64) -> Duration {
        if self.clock_ticks == 0 {
            return Duration::ZERO;
        }
        let seconds = ticks / self.clock_ticks;
        let rest = ticks % self.clock_ticks;
        Duration::from_secs(seconds).saturating_add(Duration::from_nanos(
            rest * NANOS_PER_SECOND / self.clock_ticks,
        ))
    }
}

/// Fields of `/proc/<pid>/stat` used for measurement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct StatFields {
    state: char,
    pgrp: libc::pid_t,
    cpu_ticks: u64,
    rss_pages: u64,
}

/// Parses `/proc/<pid>/stat`. The command name is in parentheses and may
/// contain spaces and parentheses, so fields are counted after the last
/// closing parenthesis.
fn parse_stat(stat: &str) -> Option<StatFields> {
    let (_, rest) = stat.rsplit_once(')')?;
    let fields: Vec<&str> = rest.split_whitespace().collect();
    let number = |index: usize| {
        fields
            .get(index)
            .and_then(|field| field.parse::<u64>().ok())
    };
    Some(StatFields {
        state: fields.get(STAT_STATE)?.chars().next()?,
        pgrp: fields.get(STAT_PGRP)?.parse().ok()?,
        cpu_ticks: number(STAT_UTIME)?.saturating_add(number(STAT_STIME)?),
        rss_pages: number(STAT_RSS)?,
    })
}

/// Whether `locks`, the text of `/proc/locks`, lists the process `pid` as
/// one that waits for a lock. A waiting entry has `->` after its number:
/// `3: -> FLOCK  ADVISORY  WRITE 4242 08:01:131 0 EOF`.
fn waits_for_lock(locks: &str, pid: u32) -> bool {
    locks.lines().any(|line| {
        let fields: Vec<&str> = line.split_whitespace().collect();
        fields.get(LOCK_MARKER) == Some(&"->")
            && fields
                .get(LOCK_WAITER)
                .and_then(|field| field.parse::<u32>().ok())
                == Some(pid)
    })
}

/// Cgroup created for one tree.
struct Cgroup {
    dir: PathBuf,
    procs: File,
}

impl Cgroup {
    fn create(max_memory: u64) -> Option<Self> {
        let parent = delegated_parent()?;
        let name = format!(
            "nurt-run-{}-{}",
            std::process::id(),
            CGROUP_SEQUENCE.fetch_add(1, Ordering::Relaxed)
        );
        let dir = parent.join(name);
        fs::create_dir(&dir).ok()?;
        let cgroup = Self::configure(&dir, max_memory);
        if cgroup.is_none() {
            fs::remove_dir(&dir).ok();
        }
        cgroup
    }

    fn configure(dir: &Path, max_memory: u64) -> Option<Self> {
        fs::write(dir.join("memory.max"), max_memory.to_string()).ok()?;
        // The whole tree ends at the limit, as with the measured limit.
        fs::write(dir.join("memory.oom.group"), "1").ok()?;
        // Without swap accounting the file is absent and the limit still
        // applies to resident memory.
        fs::write(dir.join("memory.swap.max"), "0").ok();
        let procs = OpenOptions::new()
            .write(true)
            .open(dir.join("cgroup.procs"))
            .ok()?;
        Some(Self {
            dir: dir.to_path_buf(),
            procs,
        })
    }

    fn kill(&self) {
        if let Ok(mut file) = OpenOptions::new()
            .write(true)
            .open(self.dir.join("cgroup.kill"))
        {
            file.write_all(b"1").ok();
        }
    }

    fn out_of_memory(&self) -> bool {
        let Ok(events) = fs::read_to_string(self.dir.join("memory.events")) else {
            return false;
        };
        ["oom_kill", "oom_group_kill"]
            .iter()
            .any(|key| keyed_value(&events, key).is_some_and(|count| count > 0))
    }

    fn cpu_time(&self) -> Option<Duration> {
        let stat = fs::read_to_string(self.dir.join("cpu.stat")).ok()?;
        keyed_value(&stat, "usage_usec").map(Duration::from_micros)
    }

    fn remove(&self) {
        let deadline = Instant::now() + CGROUP_RELEASE_WAIT;
        loop {
            let populated = fs::read_to_string(self.dir.join("cgroup.events"))
                .ok()
                .and_then(|events| keyed_value(&events, "populated"))
                .unwrap_or(0);
            if populated == 0 || Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(CGROUP_RELEASE_POLL);
        }
        fs::remove_dir(&self.dir).ok();
    }
}

impl Drop for Cgroup {
    /// Removes a cgroup left by a start that failed.
    fn drop(&mut self) {
        fs::remove_dir(&self.dir).ok();
    }
}

/// Parent directory where this process may create cgroups with the memory
/// controller.
fn delegated_parent() -> Option<PathBuf> {
    let membership = fs::read_to_string("/proc/self/cgroup").ok()?;
    let relative = membership
        .lines()
        .find_map(|line| line.strip_prefix("0::"))?;
    let own = Path::new(CGROUP_ROOT).join(relative.trim_start_matches('/'));
    let parent = own.parent()?;
    if !parent.starts_with(CGROUP_ROOT) {
        return None;
    }
    let controllers = fs::read_to_string(parent.join("cgroup.subtree_control")).ok()?;
    if !controllers
        .split_whitespace()
        .any(|controller| controller == MEMORY_CONTROLLER)
    {
        return None;
    }
    rustix::fs::access(parent.join("cgroup.procs"), rustix::fs::Access::WRITE_OK).ok()?;
    rustix::fs::access(parent, rustix::fs::Access::WRITE_OK).ok()?;
    Some(parent.to_path_buf())
}

/// Value of `key` in a cgroup file of `key value` lines.
fn keyed_value(content: &str, key: &str) -> Option<u64> {
    content.lines().find_map(|line| {
        let (name, value) = line.split_once(' ')?;
        (name == key).then(|| value.trim().parse().ok()).flatten()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stat_fields_are_counted_after_the_command_name() {
        let stat = "4242 (a) b (c)) S 1 4240 4240 0 -1 4194560 100 0 0 0 7 3 0 0 20 0 1 0 \
                    123 4096 25 18446744073709551615";
        assert_eq!(
            parse_stat(stat),
            Some(StatFields {
                state: 'S',
                pgrp: 4240,
                cpu_ticks: 10,
                rss_pages: 25,
            })
        );
    }

    #[test]
    fn the_state_of_a_process_is_read_after_the_command_name() {
        let stat = "4242 (flock) D 1 4240 4240 0 -1 4194560 100 0 0 0 0 0 0 0 20 0 1 0 5 4096 25";
        assert_eq!(parse_stat(stat).map(|fields| fields.state), Some('D'));
    }

    #[test]
    fn only_a_waiting_entry_of_the_lock_table_names_a_waiting_process() {
        let locks = "1: FLOCK  ADVISORY  WRITE 4242 08:01:131 0 EOF\n\
                     1: -> FLOCK  ADVISORY  WRITE 4243 08:01:131 0 EOF\n\
                     2: POSIX  ADVISORY  READ 4244 08:01:77 128 191\n\
                     2: -> POSIX  ADVISORY  WRITE 4245 08:01:77 0 EOF\n\
                     3: OFDLCK ADVISORY  WRITE -1 08:01:99 0 EOF\n";
        assert!(waits_for_lock(locks, 4243));
        assert!(waits_for_lock(locks, 4245));
        assert!(!waits_for_lock(locks, 4242), "the holder does not wait");
        assert!(!waits_for_lock(locks, 4244));
        assert!(!waits_for_lock(locks, 1));
        assert!(!waits_for_lock("", 4243));
        assert!(!waits_for_lock("garbage\n->\n1: ->", 4243));
    }

    #[test]
    fn truncated_stat_is_ignored() {
        assert_eq!(parse_stat("4242 (a) S 1 4240"), None);
    }

    #[test]
    fn keyed_values_are_read_by_name() {
        let events = "low 0\nhigh 0\nmax 4\noom 1\noom_kill 1\noom_group_kill 0\n";
        assert_eq!(keyed_value(events, "oom_kill"), Some(1));
        assert_eq!(keyed_value(events, "max"), Some(4));
        assert_eq!(keyed_value(events, "missing"), None);
    }

    #[test]
    fn clock_ticks_convert_to_durations() {
        let membership = Membership {
            cgroup: None,
            clock_ticks: 100,
            page_size: 4096,
            seen_cpu: Mutex::new(HashMap::new()),
            waiting: AtomicBool::new(false),
        };
        assert_eq!(membership.ticks(250), Duration::from_millis(2500));
    }

    #[test]
    fn clock_ticks_do_not_overflow_and_a_missing_rate_gives_no_time() {
        let membership = |clock_ticks| Membership {
            cgroup: None,
            clock_ticks,
            page_size: 4096,
            seen_cpu: Mutex::new(HashMap::new()),
            waiting: AtomicBool::new(false),
        };
        assert_eq!(membership(100).ticks(0), Duration::ZERO);
        assert_eq!(membership(100).ticks(99), Duration::from_millis(990));
        assert_eq!(
            membership(100).ticks(u64::MAX),
            Duration::new(u64::MAX / 100, 150_000_000)
        );
        assert_eq!(membership(0).ticks(1000), Duration::ZERO);
    }

    #[test]
    fn stat_with_fields_that_are_not_numbers_is_ignored() {
        let stat = "4242 (a) S 1 x 4240 0 -1 4194560 100 0 0 0 7 3 0 0 20 0 1 0 123 4096 25";
        assert_eq!(parse_stat(stat), None);
        let negative = "4242 (a) S 1 4240 4240 0 -1 4194560 100 0 0 0 7 3 0 0 20 0 1 0 123 4096 -1";
        assert_eq!(parse_stat(negative), None);
        assert_eq!(parse_stat(""), None);
        assert_eq!(parse_stat(")"), None);
    }

    #[test]
    fn keyed_values_ignore_lines_that_are_not_numbers() {
        assert_eq!(keyed_value("oom_kill abc\nother 2\n", "oom_kill"), None);
        assert_eq!(keyed_value("oom_kill\nother 2\n", "oom_kill"), None);
        assert_eq!(keyed_value("a 1\na 2\n", "a"), Some(1));
        assert_eq!(keyed_value("populated 0\r\n", "populated"), Some(0));
        assert_eq!(keyed_value("", "a"), None);
    }

    #[test]
    fn the_resident_memory_of_a_group_is_summed_from_proc() {
        let limits = ProcessLimits {
            timeout: None,
            idle_timeout: None,
            kill_grace: Duration::from_secs(1),
            max_cpu: None,
            max_memory: None,
            priority: crate::iface::Priority::Normal,
            rlimits: Default::default(),
        };
        let membership = Membership::prepare(&limits);
        // SAFETY: `getpgrp` has no preconditions.
        let group = unsafe { libc::getpgrp() };
        let first = membership.sample(group).unwrap();
        assert!(first.max_rss > 0);
        let second = membership.sample(group).unwrap();
        assert!(second.cpu_time >= first.cpu_time);
        assert_eq!(membership.sample(libc::pid_t::MAX).unwrap().max_rss, 0);
    }

    #[test]
    fn a_membership_without_a_cgroup_enforces_nothing() {
        let limits = ProcessLimits {
            timeout: None,
            idle_timeout: None,
            kill_grace: Duration::from_secs(1),
            max_cpu: None,
            max_memory: None,
            priority: crate::iface::Priority::Normal,
            rlimits: Default::default(),
        };
        let membership = Membership::prepare(&limits);
        assert!(!membership.enforces_memory());
        assert_eq!(membership.join_descriptor(), None);
        assert_eq!(membership.limit_hit(), None);
        assert_eq!(membership.cpu_time(), None);
        membership.kill(None);
        membership.release();
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
