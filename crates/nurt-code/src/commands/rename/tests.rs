// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-code::commands::rename::tests
// Responsibility:   Tests of rename.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use nurt_contracts::fs::FileId;

use super::*;

/// Builds the entity tag for the tests.
fn etag() -> Etag {
    Etag {
        size: 3,
        modified_ns: 7,
        file_id: FileId {
            volume: 1,
            low: 2,
            high: 0,
        },
        hash: None,
    }
}

/// Builds the absolute path for the tests.
fn abs(text: &str) -> PathBuf {
    AbsPath::for_test(text).as_path().to_path_buf()
}

/// Builds the target of the path for the tests.
fn target(path: &str, action: TargetKind, etag: Option<(&str, Etag)>) -> Target {
    Target {
        path: abs(path),
        action,
        etag: etag.map(|(path, etag)| (abs(path), etag)),
        base: Base::Empty,
        edits: Vec::new(),
        language: None,
    }
}

/// Covers the case: modified file is declared with its planned tag.
#[test]
fn modified_file_is_declared_with_its_planned_tag() {
    let spec = target("/w/a.rs", TargetKind::Modify, Some(("/w/a.rs", etag())))
        .spec()
        .unwrap();
    assert_eq!(spec.expect, Expect::Etag(etag()));
}

/// Covers the case: created file must not exist.
#[test]
fn created_file_must_not_exist() {
    let spec = target("/w/new.rs", TargetKind::Create, None)
        .spec()
        .unwrap();
    assert_eq!(spec.expect, Expect::Absent);
}

/// Covers the case: renamed file is declared with the tag of its source.
#[test]
fn renamed_file_is_declared_with_the_tag_of_its_source() {
    let kind = TargetKind::Rename {
        from: abs("/w/old.rs"),
        replace: false,
    };
    let spec = target("/w/new.rs", kind, Some(("/w/old.rs", etag())))
        .spec()
        .unwrap();
    assert_eq!(spec.expect, Expect::Etag(etag()));
}

/// Covers the case: target that was not read is refused and never unchecked.
#[test]
fn target_that_was_not_read_is_refused_and_never_unchecked() {
    let unread = [
        target("/w/a.rs", TargetKind::Modify, None),
        target("/w/a.rs", TargetKind::Delete, None),
        target("/w/a.rs", TargetKind::Modify, Some(("/w/other.rs", etag()))),
    ];
    for target in unread {
        let error = target.spec().unwrap_err();
        assert_eq!(error.code(), ErrorCode::Stale);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
