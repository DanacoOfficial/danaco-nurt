// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/tests/fs_binding.rs
// Responsibility:   Tests of the operations of the fs binding on a temporary directory, with and without the journal.
// Dependencies:     nurt_node_bindings, nurt_fs, nurt_testkit, tempfile
// Author:           Danaco Official
// Version:          0.1.9, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of the operations behind `internalBinding('fs')`.
//!
//! The tests work on a directory under the temporary directory of the system.
//! The directory belongs to a [`Workspace`] that removes it when the test
//! ends, also when an assertion fails. The journal is a process wide setting,
//! so every test takes the same lock and starts with the journal off.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests report a failure by panicking"
)]

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use nurt_node_bindings::bindings::fs::codec::Encoding;
use nurt_node_bindings::bindings::fs::constants;
use nurt_node_bindings::bindings::fs::cp::{self, CopyOptions};
use nurt_node_bindings::bindings::fs::errmap::FsFailure;
use nurt_node_bindings::bindings::fs::ops::{self, Reply};
use nurt_node_bindings::bindings::fs::plan::{self, JournalState};
use nurt_node_bindings::bindings::fs::stat::{self, StatRecord};
use nurt_testkit::journal::{RecordingJournal, TxState};

fn serial() -> MutexGuard<'static, ()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

/// A directory for one test, removed when the value is dropped.
struct Workspace {
    directory: tempfile::TempDir,
    _lock: MutexGuard<'static, ()>,
}

impl Workspace {
    fn new() -> Workspace {
        let lock = serial();
        plan::override_journal_request(Some(false));
        let directory = tempfile::Builder::new()
            .prefix("nurt-fs-binding-")
            .tempdir()
            .expect("temporary directory");
        Workspace {
            directory,
            _lock: lock,
        }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.directory.path().join(name)
    }

    fn write(&self, name: &str, content: &[u8]) -> PathBuf {
        let path = self.path(name);
        std::fs::write(&path, content).expect("test file");
        path
    }
}

fn flag(name: &str) -> i32 {
    constants::entries()
        .into_iter()
        .find(|(entry, _)| *entry == name)
        .map(|(_, value)| num_traits::AsPrimitive::<i32>::as_(value))
        .unwrap_or_else(|| panic!("constant {name} is missing"))
}

fn write_flags() -> i32 {
    flag("O_WRONLY") | flag("O_CREAT") | flag("O_TRUNC")
}

fn code_of<T: std::fmt::Debug>(result: Result<T, FsFailure>) -> String {
    result.expect_err("the operation has to fail").code()
}

fn names_of(reply: Reply) -> Vec<String> {
    let Reply::Names { names, .. } = reply else {
        panic!("names expected");
    };
    names
        .into_iter()
        .map(|name| String::from_utf8(name).expect("utf-8 name"))
        .collect()
}

// ----- stat ------------------------------------------------------------------

#[test]
fn stat_fields_follow_the_order_of_node() {
    let space = Workspace::new();
    let file = space.write("a.txt", b"hello");
    let record: StatRecord = ops::stat_path(&file, true).expect("stat");
    assert_eq!(stat::STAT_FIELDS, 18);
    assert_eq!(stat::STATFS_FIELDS, 8);
    assert!(record.is_file());
    assert!(!record.is_dir());
    assert_eq!(record.fields[stat::SIZE], 5);
    assert_eq!(
        num_traits::AsPrimitive::<u32>::as_(record.get(stat::MODE)) & stat::S_IFMT,
        stat::S_IFREG
    );
    assert!(record.fields[stat::MTIME_SEC] > 1_000_000_000);
    assert!(record.fields[stat::MTIME_NSEC] >= 0);
    assert!(record.fields[stat::MTIME_NSEC] < 1_000_000_000);
    #[cfg(unix)]
    assert_eq!(record.fields[stat::NLINK], 1);
}

#[test]
fn stat_of_a_directory_has_the_directory_type() {
    let space = Workspace::new();
    let record = ops::stat_path(space.directory.path(), true).expect("stat");
    assert!(record.is_dir());
}

#[test]
fn a_missing_path_fails_with_the_error_text_of_node() {
    let space = Workspace::new();
    let missing = space.path("missing");
    let failure = ops::stat_path(&missing, true).expect_err("must fail");
    let FsFailure::Uv(exception) = failure else {
        panic!("a system call error is expected");
    };
    assert_eq!(exception.code(), "ENOENT");
    assert_eq!(exception.syscall, "stat");
    let expected = missing.to_string_lossy().into_owned();
    assert_eq!(exception.path.as_deref(), Some(expected.as_str()));
    let text = exception.text();
    assert!(
        text.starts_with("ENOENT: no such file or directory, stat '"),
        "{text}"
    );
}

#[test]
#[cfg(unix)]
fn lstat_reports_the_link_and_stat_its_target() {
    let space = Workspace::new();
    let file = space.write("target.txt", b"abc");
    let link = space.path("link.txt");
    ops::symlink_path(&file, &link, 0).expect("symlink");
    let through = ops::stat_path(&link, true).expect("stat");
    let itself = ops::stat_path(&link, false).expect("lstat");
    assert!(through.is_file());
    assert_eq!(itself.mode() & stat::S_IFMT, stat::S_IFLNK);
}

#[test]
fn access_and_exists_agree() {
    let space = Workspace::new();
    let file = space.write("a", b"x");
    assert!(ops::exists_path(&file));
    assert!(ops::access_path(&file, flag("F_OK")).is_ok());
    let missing = space.path("none");
    assert!(!ops::exists_path(&missing));
    assert_eq!(code_of(ops::access_path(&missing, flag("F_OK"))), "ENOENT");
}

// ----- error codes -----------------------------------------------------------

#[test]
fn creating_a_directory_twice_reports_eexist() {
    let space = Workspace::new();
    let directory = space.path("d");
    ops::mkdir_one(&directory, 0o777).expect("first");
    assert_eq!(code_of(ops::mkdir_one(&directory, 0o777)), "EEXIST");
}

#[test]
fn writing_to_a_directory_reports_eisdir() {
    let space = Workspace::new();
    let directory = space.path("d");
    ops::mkdir_one(&directory, 0o777).expect("directory");
    let outcome = ops::write_path(&directory, b"x".to_vec(), write_flags(), 0o666);
    assert_eq!(code_of(outcome), "EISDIR");
}

#[test]
fn removing_a_directory_with_unlink_reports_eisdir() {
    let space = Workspace::new();
    let directory = space.path("d");
    ops::mkdir_one(&directory, 0o777).expect("directory");
    assert_eq!(code_of(ops::remove_file(&directory)), "EISDIR");
}

#[test]
#[cfg(unix)]
fn a_file_used_as_a_directory_reports_enotdir() {
    let space = Workspace::new();
    let file = space.write("f", b"x");
    let below = file.join("child");
    assert_eq!(code_of(ops::stat_path(&below, true)), "ENOTDIR");
}

#[test]
fn removing_a_directory_that_is_not_empty_reports_enotempty() {
    let space = Workspace::new();
    let directory = space.path("d");
    ops::mkdir_one(&directory, 0o777).expect("directory");
    std::fs::write(directory.join("inner"), b"x").expect("file");
    assert_eq!(code_of(ops::remove_dir(&directory)), "ENOTEMPTY");
}

#[test]
#[cfg(unix)]
fn an_unreadable_file_reports_eacces() {
    use std::os::unix::fs::PermissionsExt;
    let space = Workspace::new();
    let file = space.write("secret", b"x");
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o000)).expect("chmod");
    if std::fs::File::open(&file).is_ok() {
        // The account may read everything (root): there is nothing to check.
        return;
    }
    let outcome = ops::open_file(&file, flag("O_RDONLY"), 0);
    assert_eq!(code_of(outcome), "EACCES");
}

#[test]
fn an_error_of_rename_carries_both_paths() {
    let space = Workspace::new();
    let from = space.path("absent");
    let to = space.path("target");
    let failure = ops::rename_path(&from, &to).expect_err("must fail");
    let FsFailure::Uv(exception) = failure else {
        panic!("a system call error is expected");
    };
    assert_eq!(exception.syscall, "rename");
    assert!(exception.path.is_some());
    assert!(exception.dest.is_some());
}

// ----- directories -----------------------------------------------------------

#[test]
fn recursive_mkdir_returns_the_first_directory_it_created() {
    let space = Workspace::new();
    let deep = space.path("a").join("b").join("c");
    let first = ops::mkdir_all(&deep, 0o777).expect("mkdir -p");
    assert_eq!(first, Some(space.path("a")));
    assert!(deep.is_dir());
    assert_eq!(ops::mkdir_all(&deep, 0o777).expect("again"), None);
}

#[test]
fn recursive_mkdir_over_a_file_reports_eexist() {
    let space = Workspace::new();
    let file = space.write("f", b"x");
    assert_eq!(code_of(ops::mkdir_all(&file, 0o777)), "EEXIST");
}

#[test]
fn readdir_lists_the_names_in_order_with_their_types() {
    let space = Workspace::new();
    space.write("b.txt", b"b");
    space.write("a.txt", b"a");
    std::fs::create_dir(space.path("sub")).expect("directory");
    let reply = ops::read_dir(space.directory.path(), Encoding::Utf8, true).expect("readdir");
    let Reply::Names { names, types, .. } = reply else {
        panic!("names expected");
    };
    let names: Vec<String> = names
        .into_iter()
        .map(|name| String::from_utf8(name).expect("utf-8 name"))
        .collect();
    assert_eq!(names, ["a.txt", "b.txt", "sub"]);
    assert_eq!(types, Some(vec![1, 1, 2]));
}

#[test]
fn recursive_readdir_returns_paths_relative_to_the_root() {
    let space = Workspace::new();
    std::fs::create_dir_all(space.path("d").join("e")).expect("tree");
    std::fs::write(space.path("d").join("e").join("f.txt"), b"x").expect("file");
    let reply =
        ops::read_dir_recursive(space.directory.path(), Encoding::Utf8, false).expect("readdir -r");
    let names = names_of(reply);
    let separator = std::path::MAIN_SEPARATOR;
    assert!(names.contains(&"d".to_owned()));
    assert!(names.contains(&format!("d{separator}e")));
    assert!(names.contains(&format!("d{separator}e{separator}f.txt")));
}

#[test]
fn mkdtemp_creates_a_new_directory_with_the_prefix() {
    let space = Workspace::new();
    let prefix = space.path("tmp-");
    let reply = ops::make_temp_dir(&prefix, Encoding::Utf8).expect("mkdtemp");
    let Reply::Named(bytes, _) = reply else {
        panic!("a name is expected");
    };
    let created = PathBuf::from(String::from_utf8(bytes).expect("utf-8 path"));
    assert!(created.is_dir());
    let name = created
        .file_name()
        .expect("name")
        .to_string_lossy()
        .into_owned();
    assert!(name.starts_with("tmp-"));
    assert_eq!(name.len(), "tmp-".len() + 6);
}

// ----- descriptors -----------------------------------------------------------

#[test]
fn a_file_is_written_and_read_through_descriptors() {
    let space = Workspace::new();
    let path = space.path("data.bin");
    let fd = ops::open_file(&path, flag("O_CREAT") | flag("O_RDWR"), 0o644).expect("open");
    assert_eq!(ops::write_fd(fd, b"abcdef", None).expect("write"), 6);
    let middle = ops::read_fd(fd, 3, Some(2)).expect("pread");
    assert_eq!(middle, b"cde");
    ops::truncate_fd(fd, 4).expect("ftruncate");
    ops::sync_fd(fd).expect("fsync");
    let record = ops::stat_fd(fd).expect("fstat");
    assert_eq!(record.size(), 4);
    ops::close_fd(fd).expect("close");
    let content = ops::read_path_to_end(&path, flag("O_RDONLY")).expect("read");
    assert_eq!(content, b"abcd");
}

#[test]
#[cfg(unix)]
fn closing_a_descriptor_twice_fails() {
    let space = Workspace::new();
    let path = space.write("x", b"x");
    let fd = ops::open_file(&path, flag("O_RDONLY"), 0).expect("open");
    ops::close_fd(fd).expect("first close");
    assert_eq!(code_of(ops::close_fd(fd)), "EBADF");
}

#[test]
fn a_vectored_write_and_read_keep_the_order_of_the_chunks() {
    let space = Workspace::new();
    let path = space.path("v");
    let fd = ops::open_file(&path, flag("O_CREAT") | flag("O_RDWR"), 0o644).expect("open");
    let chunks = vec![b"one".to_vec(), b"two".to_vec()];
    assert_eq!(ops::write_fd_many(fd, &chunks, None).expect("writev"), 6);
    let read = ops::read_fd_many(fd, &[2, 4], Some(0)).expect("readv");
    assert_eq!(read, vec![b"on".to_vec(), b"etwo".to_vec()]);
    ops::close_fd(fd).expect("close");
}

#[test]
fn read_file_job_returns_a_small_file_whole_and_hands_back_a_large_one() {
    let space = Workspace::new();
    let path = space.write("small", b"0123456789");
    let whole = ops::read_file_job(&path, flag("O_RDONLY"), 1024).expect("job");
    let Reply::ReadFile { buffer, fd, .. } = whole else {
        panic!("a read file reply is expected");
    };
    assert_eq!(buffer.as_deref(), Some(&b"0123456789"[..]));
    assert_eq!(fd, -1);
    let handed = ops::read_file_job(&path, flag("O_RDONLY"), 4).expect("job");
    let Reply::ReadFile {
        buffer, fd, size, ..
    } = handed
    else {
        panic!("a read file reply is expected");
    };
    assert!(buffer.is_none());
    assert_eq!(size, 10);
    assert!(fd >= 0);
    ops::close_fd(fd).expect("close");
}

// ----- whole files and links ---------------------------------------------------

#[test]
fn write_path_creates_truncates_and_appends() {
    let space = Workspace::new();
    let path = space.path("w.txt");
    ops::write_path(&path, b"first".to_vec(), write_flags(), 0o644).expect("create");
    ops::write_path(&path, b"2nd".to_vec(), write_flags(), 0o644).expect("truncate");
    assert_eq!(std::fs::read(&path).expect("read"), b"2nd");
    let append = flag("O_WRONLY") | flag("O_APPEND");
    ops::write_path(&path, b"+more".to_vec(), append, 0o644).expect("append");
    assert_eq!(std::fs::read(&path).expect("read"), b"2nd+more");
    let exclusive = flag("O_WRONLY") | flag("O_CREAT") | flag("O_EXCL");
    assert_eq!(
        code_of(ops::write_path(&path, b"x".to_vec(), exclusive, 0o644)),
        "EEXIST"
    );
}

#[test]
fn rename_copy_and_unlink_change_the_files() {
    let space = Workspace::new();
    let original = space.write("one", b"payload");
    let moved = space.path("two");
    ops::rename_path(&original, &moved).expect("rename");
    assert!(!original.exists());
    let copied = space.path("three");
    ops::copy_file(&moved, &copied, 0).expect("copyfile");
    assert_eq!(std::fs::read(&copied).expect("read"), b"payload");
    assert_eq!(
        code_of(ops::copy_file(&moved, &copied, flag("COPYFILE_EXCL"))),
        "EEXIST"
    );
    ops::remove_file(&moved).expect("unlink");
    assert!(!moved.exists());
}

#[test]
#[cfg(unix)]
fn symlink_readlink_and_realpath_agree() {
    let space = Workspace::new();
    let file = space.write("real.txt", b"x");
    let link = space.path("alias");
    ops::symlink_path(&file, &link, 0).expect("symlink");
    let Reply::Named(stored, _) = ops::read_link_path(&link, Encoding::Utf8).expect("readlink")
    else {
        panic!("a name is expected");
    };
    assert_eq!(
        PathBuf::from(String::from_utf8(stored).expect("utf-8")),
        file
    );
    let Reply::Named(resolved, _) = ops::real_path(&link, Encoding::Utf8).expect("realpath") else {
        panic!("a name is expected");
    };
    let expected = std::fs::canonicalize(&file).expect("canonical path");
    assert_eq!(
        PathBuf::from(String::from_utf8(resolved).expect("utf-8")),
        expected
    );
}

#[test]
fn hard_link_shares_the_content() {
    let space = Workspace::new();
    let file = space.write("a", b"shared");
    let other = space.path("b");
    ops::hard_link_path(&file, &other).expect("link");
    assert_eq!(std::fs::read(&other).expect("read"), b"shared");
}

#[test]
fn remove_tree_removes_a_tree_and_forgives_a_missing_path() {
    let space = Workspace::new();
    let tree = space.path("tree");
    std::fs::create_dir_all(tree.join("a").join("b")).expect("tree");
    std::fs::write(tree.join("a").join("b").join("f"), b"x").expect("file");
    assert_eq!(
        code_of(ops::remove_tree(&tree, 0, false, 0)),
        "ERR_FS_EISDIR"
    );
    ops::remove_tree(&tree, 0, true, 0).expect("rm -r");
    assert!(!tree.exists());
    ops::remove_tree(&tree, 0, true, 0).expect("a missing path is not an error");
}

#[test]
#[cfg(unix)]
fn chmod_changes_the_permission_bits() {
    use std::os::unix::fs::PermissionsExt;
    let space = Workspace::new();
    let file = space.write("m", b"x");
    ops::chmod_path(&file, 0o600).expect("chmod");
    let mode = std::fs::metadata(&file)
        .expect("metadata")
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[test]
fn utimes_sets_the_modification_time() {
    let space = Workspace::new();
    let file = space.write("t", b"x");
    ops::utimes_path(&file, 1_000_000_000.0, 1_500_000_000.0, true).expect("utimes");
    let record = ops::stat_path(&file, true).expect("stat");
    assert_eq!(record.fields[stat::MTIME_SEC], 1_500_000_000);
}

#[test]
fn legacy_main_resolve_finds_the_candidate_by_index() {
    let space = Workspace::new();
    std::fs::create_dir(space.path("pkg")).expect("package");
    std::fs::write(space.path("pkg").join("main.js"), b"1").expect("main");
    let package = space.path("pkg");
    assert_eq!(ops::legacy_main_resolve(&package, Some("main")), Some(1));
    assert_eq!(ops::legacy_main_resolve(&package, Some("main.js")), Some(0));
    assert_eq!(ops::legacy_main_resolve(&package, Some("absent")), None);
}

// ----- the journal ---------------------------------------------------------------

fn recording() -> &'static Arc<RecordingJournal> {
    static JOURNAL: OnceLock<Arc<RecordingJournal>> = OnceLock::new();
    JOURNAL.get_or_init(|| {
        let journal = Arc::new(RecordingJournal::new(nurt_fs::system_fs()));
        let store: Arc<dyn nurt_contracts::journal::JournalStore> = journal.clone();
        plan::install_journal_store(store);
        journal
    })
}

/// Turns the journal on for the test and off again when the test ends.
struct JournalOn;

impl JournalOn {
    fn start() -> JournalOn {
        let journal = recording();
        journal.clear();
        plan::override_journal_request(Some(true));
        JournalOn
    }
}

impl Drop for JournalOn {
    fn drop(&mut self) {
        plan::override_journal_request(Some(false));
    }
}

#[test]
fn the_default_is_a_journal_that_is_off() {
    let _space = Workspace::new();
    assert_eq!(plan::log_state(), JournalState::Off);
    assert!(!plan::parse_journal_request("off"));
    assert!(plan::parse_journal_request("on"));
}

#[test]
fn with_the_journal_on_a_write_is_one_committed_entry() {
    let space = Workspace::new();
    let guard = JournalOn::start();
    assert_eq!(plan::log_state(), JournalState::Active);
    let path = space.path("journaled.txt");
    ops::write_path(&path, b"recorded".to_vec(), write_flags(), 0o644).expect("write");
    assert_eq!(std::fs::read(&path).expect("read"), b"recorded");
    let transactions = recording().transactions();
    assert_eq!(transactions.len(), 1, "{transactions:?}");
    assert_eq!(transactions[0].kind.command, plan::JOURNAL_COMMAND);
    assert!(matches!(transactions[0].state, TxState::Committed));
    drop(guard);
}

#[test]
fn with_the_journal_on_a_directory_tree_copy_is_one_entry() {
    let space = Workspace::new();
    let source = space.path("src");
    std::fs::create_dir_all(source.join("sub")).expect("tree");
    std::fs::write(source.join("a"), b"1").expect("file");
    std::fs::write(source.join("sub").join("b"), b"2").expect("file");
    let guard = JournalOn::start();
    let options = CopyOptions {
        force: true,
        dereference: false,
        error_on_exist: false,
        verbatim_symlinks: false,
        preserve_timestamps: false,
        fresh_destination: true,
        copyfile_flags: 0,
    };
    let destination = space.path("dst");
    cp::copy_tree(&source, &destination, &options).expect("copy");
    assert_eq!(
        std::fs::read(destination.join("sub").join("b")).expect("copy"),
        b"2"
    );
    let transactions = recording().transactions();
    assert_eq!(transactions.len(), 1, "{transactions:?}");
    drop(guard);
}

#[test]
fn with_the_journal_on_an_open_for_writing_is_recorded_at_close() {
    let space = Workspace::new();
    let guard = JournalOn::start();
    let path = space.path("streamed.txt");
    let fd = ops::open_file(&path, write_flags(), 0o644).expect("open");
    assert_eq!(plan::open_write_count(), 1);
    ops::write_fd(fd, b"streamed", None).expect("write");
    assert!(
        recording()
            .transactions()
            .iter()
            .all(|tx| !matches!(tx.state, TxState::Committed))
    );
    ops::close_fd(fd).expect("close");
    assert_eq!(plan::open_write_count(), 0);
    let transactions = recording().transactions();
    assert_eq!(transactions.len(), 1, "{transactions:?}");
    assert!(matches!(transactions[0].state, TxState::Committed));
    assert_eq!(std::fs::read(&path).expect("read"), b"streamed");
    drop(guard);
}

#[test]
fn with_the_journal_on_a_failing_operation_still_reports_the_error() {
    let space = Workspace::new();
    let guard = JournalOn::start();
    let missing = space.path("absent");
    let target = space.path("target");
    assert_eq!(code_of(ops::rename_path(&missing, &target)), "ENOENT");
    drop(guard);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
