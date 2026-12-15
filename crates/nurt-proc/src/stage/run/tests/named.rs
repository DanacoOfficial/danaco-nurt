// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-proc/src/stage/run/tests/named.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (named).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

fn command(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| (*word).to_owned()).collect()
}

struct Tree {
    root: PathBuf,
}

impl Tree {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("nurt-named-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&root).ok();
        std::fs::create_dir_all(root.join("work")).unwrap();
        std::fs::create_dir_all(root.join("other")).unwrap();
        Self { root }
    }

    fn work(&self) -> PathBuf {
        self.root.join("work")
    }

    fn other(&self, name: &str) -> PathBuf {
        self.root.join("other").join(name)
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.root).ok();
    }
}

#[test]
fn a_pattern_that_names_nothing_is_not_a_path() {
    let tree = Tree::new("pattern");
    let pattern = format!("{}/tests?", tree.root.join("other").to_string_lossy());
    let named = outside(
        &command(&["grep", "-rn", "/^#\\[cfg", &pattern, "src"]),
        &tree.work(),
        &[tree.work()],
    );
    assert!(named.tracked.is_empty(), "{:?}", named.tracked);
    assert!(named.skipped.is_empty(), "{:?}", named.skipped);
    let odd = tree.other("a(1).txt");
    std::fs::write(&odd, b"x").unwrap();
    let named = outside(
        &command(&["rm", &odd.to_string_lossy()]),
        &tree.work(),
        &[tree.work()],
    );
    assert_eq!(named.tracked, vec![odd], "an existing file keeps its name");
}

#[test]
fn a_file_outside_the_watch_is_tracked_and_one_inside_is_not() {
    let tree = Tree::new("outside");
    let old = tree.other("old.log");
    std::fs::write(&old, b"old").unwrap();
    std::fs::write(tree.work().join("in.txt"), b"in").unwrap();
    let named = outside(
        &command(&["rm", &old.to_string_lossy(), "in.txt"]),
        &tree.work(),
        &[tree.work()],
    );
    assert_eq!(named.tracked, vec![old]);
    assert!(named.skipped.is_empty());
}

/// Covers the case: a device and a path of the kernel named by the command
/// line are neither tracked nor reported as left out.
#[cfg(unix)]
#[test]
fn a_device_and_a_kernel_path_are_not_part_of_the_scope() {
    let tree = Tree::new("special");
    let named = outside(
        &command(&["curl", "-o", "/dev/null", "--trace", "/proc/self/fd/2"]),
        &tree.work(),
        &[tree.work()],
    );
    assert!(named.tracked.is_empty(), "{:?}", named.tracked);
    assert!(named.skipped.is_empty(), "{:?}", named.skipped);
}

#[test]
fn a_path_given_with_dots_is_resolved_against_the_working_directory() {
    let tree = Tree::new("dots");
    let old = tree.other("old.log");
    std::fs::write(&old, b"old").unwrap();
    let named = outside(
        &command(&["rm", "../other/./old.log"]),
        &tree.work(),
        &[tree.work()],
    );
    assert_eq!(named.tracked, vec![old]);
}

#[test]
fn a_file_that_the_program_will_create_is_tracked_when_its_directory_exists() {
    let tree = Tree::new("create");
    let new = tree.other("out.txt");
    let named = outside(
        &command(&["touch", &new.to_string_lossy()]),
        &tree.work(),
        &[tree.work()],
    );
    assert_eq!(named.tracked, vec![new]);
    let missing = tree.root.join("none/out.txt");
    let named = outside(
        &command(&["touch", &missing.to_string_lossy()]),
        &tree.work(),
        &[tree.work()],
    );
    assert!(named.tracked.is_empty() && named.skipped.is_empty());
}

#[test]
fn the_value_of_an_option_and_the_words_of_a_shell_script_name_paths() {
    let tree = Tree::new("words");
    let target = tree.other("t.bin");
    let script = tree.other("s.txt");
    std::fs::write(&target, b"t").unwrap();
    let named = outside(
        &command(&["dd", &format!("of={}", target.display())]),
        &tree.work(),
        &[tree.work()],
    );
    assert_eq!(named.tracked, vec![target.clone()]);
    let named = outside(
        &command(&[
            "sh",
            "-c",
            &format!("echo x > '{}'; rm {}", script.display(), target.display()),
        ]),
        &tree.work(),
        &[tree.work()],
    );
    let mut expected = vec![script, target];
    expected.sort();
    assert_eq!(named.tracked, expected);
}

#[test]
fn options_urls_and_plain_words_are_not_paths() {
    let tree = Tree::new("plain");
    let named = outside(
        &command(&[
            "curl",
            "-X",
            "POST",
            "https://example.com/a/b",
            "--silent",
            "word",
        ]),
        &tree.work(),
        &[tree.work()],
    );
    assert_eq!(named, Named::default());
}

#[test]
fn a_system_directory_and_a_large_tree_are_skipped_not_tracked() {
    let tree = Tree::new("large");
    let big = tree.other("big");
    std::fs::create_dir_all(&big).unwrap();
    for index in 0..=TREE_ENTRIES_MAX {
        std::fs::write(big.join(format!("{index}")), b"").unwrap();
    }
    let named = outside(
        &command(&["rm", "-rf", &big.to_string_lossy(), "/etc"]),
        &tree.work(),
        &[tree.work()],
    );
    assert!(named.tracked.is_empty());
    let mut skipped = named.skipped.clone();
    skipped.sort();
    let mut expected = vec![big, PathBuf::from("/etc")];
    expected.sort();
    assert_eq!(skipped, expected);
    assert!(named.unrecorded_destruction(&command(&["rm", "-rf", "x"])));
    assert!(!named.unrecorded_destruction(&command(&["ls", "x"])));
    let root = outside(&command(&["rm", "-rf", "/"]), &tree.work(), &[tree.work()]);
    assert_eq!(root.skipped, vec![PathBuf::from("/")]);
}

#[test]
fn a_path_inside_another_named_path_is_not_listed_twice() {
    let tree = Tree::new("nested");
    let dir = tree.other("dir");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a"), b"a").unwrap();
    let named = outside(
        &command(&[
            "rm",
            &dir.join("a").to_string_lossy(),
            &dir.to_string_lossy(),
        ]),
        &tree.work(),
        &[tree.work()],
    );
    assert_eq!(named.tracked, vec![dir]);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
