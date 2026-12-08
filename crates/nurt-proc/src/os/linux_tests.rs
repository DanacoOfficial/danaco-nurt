// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-proc/src/os/linux_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (linux_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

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

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
