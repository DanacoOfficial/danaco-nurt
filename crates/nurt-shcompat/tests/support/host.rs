// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::tests::support::host
// Responsibility:   What the conformance corpus needs of the host that runs it, and what it must not compare.
// Dependencies:     libc, tempfile
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-15
// License:          see the LICENSE file or https://www.danaco-group.pl

//! What the conformance corpus needs of the host that runs it.
//!
//! The corpus holds the result of the reference shell on one host. A case
//! whose result depends on the host is run only where the host meets its
//! requirement, the text of the errors of the programs of the host is left
//! out of the comparison, and a case starts with the default action of the
//! signals that the process that started the test may have ignored.

use std::collections::BTreeSet;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::Command;
use std::sync::OnceLock;

/// Programs of the host whose error text differs between implementations
/// (GNU, uutils, BSD).
const PROGRAMS: [&str; 3] = ["mkdir", "touch", "ln"];

/// The standard error with the text of each error of a program of
/// [`PROGRAMS`] replaced by a fixed text, so that only the fact that the
/// program wrote an error is compared.
pub(crate) fn without_program_messages(stderr: &str) -> String {
    let mut text = String::with_capacity(stderr.len());
    for line in stderr.split_inclusive('\n') {
        let program = PROGRAMS
            .into_iter()
            .find(|program| line.starts_with(&format!("{program}: ")));
        match program {
            Some(program) => {
                text.push_str(program);
                text.push_str(": <error of the program of the host>");
                if line.ends_with('\n') {
                    text.push('\n');
                }
            }
            None => text.push_str(line),
        }
    }
    text
}

/// Whether a file written after a directory was made gets a later
/// modification time here, as a case with `touch f; mkdir d; echo x > f;
/// [ f -nt d ]` expects. A file system in memory and a kernel that stamps
/// files with a coarse clock give both the same time. Checked once, in the
/// directory in which the cases run.
fn distinct_timestamps() -> bool {
    static DISTINCT: OnceLock<bool> = OnceLock::new();
    *DISTINCT.get_or_init(|| {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("f");
        let made = directory.path().join("d");
        let modified = |path: &Path| std::fs::metadata(path).unwrap().modified().unwrap();
        (0..8).all(|_| {
            std::fs::write(&file, b"").unwrap();
            std::fs::remove_dir(&made).ok();
            std::fs::create_dir(&made).unwrap();
            std::fs::write(&file, b"x\n").unwrap();
            modified(&file) > modified(&made)
        })
    })
}

/// Whether the host meets `requirement`: `program <name>` needs the program
/// in a directory of `search_path`, `distinct-timestamps` is
/// [`distinct_timestamps`].
fn meets(requirement: &str, search_path: &str) -> bool {
    match requirement.split_once(' ') {
        Some(("program", name)) => search_path
            .split(':')
            .any(|directory| Path::new(directory).join(name.trim()).is_file()),
        None if requirement == "distinct-timestamps" => distinct_timestamps(),
        _ => panic!("unknown requirement of the host `{requirement}`"),
    }
}

/// Names of the cases, as `module/name`, whose requirement in the file
/// `list` (`module/name: requirement` per line, `#` starts a comment) this
/// host does not meet.
pub(crate) fn unmet_requirements(list: &Path, search_path: &str) -> BTreeSet<String> {
    let text = std::fs::read_to_string(list).unwrap_or_default();
    text.lines()
        .filter(|line| !line.trim().is_empty() && !line.starts_with('#'))
        .filter_map(|line| line.split_once(':'))
        .filter(|(_, requirement)| !meets(requirement.trim(), search_path))
        .map(|(name, _)| name.trim().to_owned())
        .collect()
}

/// Gives the case the default action of the signals that the process that
/// started the test may have ignored: a case that sends itself `INT` or `HUP`
/// would otherwise survive under `nohup` or in a background job.
#[allow(
    unsafe_code,
    reason = "the action of a signal is set between fork and exec"
)]
pub(crate) fn with_default_signals(command: &mut Command) {
    // SAFETY: the closure runs in the child between fork and exec and calls
    // only `signal`, which is allowed there (async-signal-safe).
    unsafe {
        command.pre_exec(|| {
            for signal in [libc::SIGINT, libc::SIGHUP, libc::SIGQUIT] {
                libc::signal(signal, libc::SIG_DFL);
            }
            Ok(())
        });
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
