// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-archive/src/safety_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (safety_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use std::borrow::Cow;

use super::*;

fn member(path: &str, kind: MemberKind, target: Option<&str>) -> Member {
    let mut member = Member::new(Cow::Borrowed(path.as_bytes()), kind);
    if let Some(target) = target {
        member.set_link_target(Cow::Borrowed(target.as_bytes()));
    }
    member
}

fn file(path: &str) -> Member {
    member(path, MemberKind::File, None)
}

fn extracted(dest: &str) -> Verdict {
    Verdict::Extract {
        dest: dest.to_owned(),
        hard_link_to: None,
        waived: None,
    }
}

#[test]
fn rejects_escaping_member_paths() {
    let cases = [
        ("../evil", Violation::ParentComponent),
        ("a/../../evil", Violation::ParentComponent),
        ("a/.. /evil", Violation::ParentComponent),
        ("a/.../evil", Violation::ParentComponent),
        ("/etc/passwd", Violation::Absolute),
        ("C:/Windows/evil", Violation::DriveLetter),
        ("c:evil", Violation::DriveLetter),
        ("..\\evil", Violation::Backslash),
        ("a\\b", Violation::Backslash),
        ("a\0b", Violation::InvalidName),
    ];
    let mut guard = Guard::new(Rules::default());
    for (path, violation) in cases {
        assert_eq!(
            guard.check(&file(path)),
            Verdict::Reject(violation),
            "{path}"
        );
    }
}

#[test]
fn accepts_dot_components_and_normalises_them() {
    let mut guard = Guard::new(Rules::default());
    assert_eq!(guard.check(&file("./a//b/./c.txt")), extracted("a/b/c.txt"));
    assert_eq!(guard.check(&file("a/..b/c")), extracted("a/..b/c"));
    assert_eq!(
        guard.check(&member("./", MemberKind::Directory, None)),
        Verdict::Skip(SkipReason::Root)
    );
}

#[test]
fn strips_leading_components() {
    let rules = Rules {
        strip_components: 1,
        ..Rules::default()
    };
    let mut guard = Guard::new(rules);
    assert_eq!(
        guard.check(&file("pkg-1.0/src/lib.rs")),
        extracted("src/lib.rs")
    );
    assert_eq!(
        guard.check(&member("pkg-1.0", MemberKind::Directory, None)),
        Verdict::Skip(SkipReason::Stripped)
    );
}

#[test]
fn selects_members_with_only() {
    let only = |path: &str| path.ends_with(".rs");
    let rules = Rules {
        only: Some(&only),
        ..Rules::default()
    };
    let mut guard = Guard::new(rules);
    assert_eq!(guard.check(&file("src/lib.rs")), extracted("src/lib.rs"));
    assert_eq!(
        guard.check(&file("README.md")),
        Verdict::Skip(SkipReason::NotSelected)
    );
    assert_eq!(
        guard.check(&file("../x.rs")),
        Verdict::Reject(Violation::ParentComponent)
    );
}

#[test]
fn checks_symbolic_link_targets() {
    let cases = [
        ("lib/current", "v2/lib.so", None),
        ("lib/current", "../share/x", None),
        ("a/b/c", "../../d", None),
        ("link", "..", Some(Violation::LinkOutside)),
        ("a/b", "../../etc", Some(Violation::LinkOutside)),
        ("link", "/etc/passwd", Some(Violation::LinkOutside)),
        ("link", "C:/Windows", Some(Violation::LinkOutside)),
        ("link", "..\\..\\x", Some(Violation::LinkOutside)),
        ("a/link", "b/../../x", Some(Violation::LinkOutside)),
        ("link", "", Some(Violation::InvalidName)),
    ];
    for (path, target, violation) in cases {
        let mut guard = Guard::new(Rules::default());
        let verdict = guard.check(&member(path, MemberKind::Symlink, Some(target)));
        match violation {
            None => assert_eq!(verdict, extracted(path), "{path} -> {target}"),
            Some(violation) => {
                assert_eq!(verdict, Verdict::Reject(violation), "{path} -> {target}");
            }
        }
    }
}

#[test]
fn rejects_paths_through_archive_links() {
    let mut guard = Guard::new(Rules::default());
    assert_eq!(
        guard.check(&member("dir", MemberKind::Symlink, Some("."))),
        extracted("dir")
    );
    assert_eq!(
        guard.check(&member("dir/up", MemberKind::Symlink, Some("../x"))),
        Verdict::Reject(Violation::ThroughLink)
    );
    assert_eq!(
        guard.check(&file("DIR./file")),
        Verdict::Reject(Violation::ThroughLink)
    );
    assert_eq!(guard.check(&file("other/file")), extracted("other/file"));
}

#[test]
fn hard_links_must_refer_to_earlier_files() {
    let mut guard = Guard::new(Rules::default());
    assert_eq!(guard.check(&file("data/a")), extracted("data/a"));
    assert_eq!(
        guard.check(&member("data/b", MemberKind::HardLink, Some("data/a"))),
        Verdict::Extract {
            dest: "data/b".to_owned(),
            hard_link_to: Some("data/a".to_owned()),
            waived: None,
        }
    );
    for target in ["/etc/shadow", "../outside", "data/missing", "data"] {
        assert_eq!(
            guard.check(&member("data/c", MemberKind::HardLink, Some(target))),
            Verdict::Reject(Violation::HardLinkOutside),
            "{target}"
        );
    }
    assert!(guard.is_file("data/b"));
}

#[test]
fn hard_link_targets_are_stripped_like_paths() {
    let rules = Rules {
        strip_components: 1,
        ..Rules::default()
    };
    let mut guard = Guard::new(rules);
    guard.check(&file("top/a"));
    assert_eq!(
        guard.check(&member("top/b", MemberKind::HardLink, Some("top/a"))),
        Verdict::Extract {
            dest: "b".to_owned(),
            hard_link_to: Some("a".to_owned()),
            waived: None,
        }
    );
    assert_eq!(
        guard.check(&member("top/c", MemberKind::HardLink, Some("top"))),
        Verdict::Reject(Violation::HardLinkOutside)
    );
}

#[test]
fn allow_outside_waives_violations_except_invalid_names() {
    let rules = Rules {
        allow_outside: true,
        ..Rules::default()
    };
    let mut guard = Guard::new(rules);
    assert_eq!(
        guard.check(&file("../up/x")),
        Verdict::Extract {
            dest: "../up/x".to_owned(),
            hard_link_to: None,
            waived: Some(Violation::ParentComponent),
        }
    );
    assert_eq!(
        guard.check(&file("/abs/./x")),
        Verdict::Extract {
            dest: "/abs/x".to_owned(),
            hard_link_to: None,
            waived: Some(Violation::Absolute),
        }
    );
    assert_eq!(
        guard.check(&file("a\0b")),
        Verdict::Reject(Violation::InvalidName)
    );
}

#[test]
fn skips_special_files() {
    let mut guard = Guard::new(Rules::default());
    assert_eq!(
        guard.check(&member("dev/null", MemberKind::Other, None)),
        Verdict::Skip(SkipReason::Special)
    );
}

#[test]
fn violation_names_are_distinct() {
    let all = [
        Violation::ParentComponent,
        Violation::Absolute,
        Violation::DriveLetter,
        Violation::Backslash,
        Violation::InvalidName,
        Violation::LinkOutside,
        Violation::ThroughLink,
        Violation::HardLinkOutside,
    ];
    let names: HashSet<&str> = all.iter().map(|violation| violation.name()).collect();
    assert_eq!(names.len(), all.len());
    assert!(all.iter().all(|violation| !violation.describe().is_empty()));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
