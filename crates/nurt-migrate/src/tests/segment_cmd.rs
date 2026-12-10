// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-migrate/src/tests/segment_cmd.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (segment::cmd).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

#[test]
fn divides_a_batch_file_into_comments_constructs_and_statements() {
    let source = "@echo off\nrem build\n:start\n  copy a.txt ^\n  b.txt\nif exist a.txt (\n  del a.txt\n)\ngoto start\n\necho a &&\n";
    let segments = segment(source);
    let kinds: Vec<&str> = segments
        .iter()
        .map(|segment| match &segment.kind {
            SegmentKind::Comment(_) => "comment",
            SegmentKind::Statement(_) => "statement",
            SegmentKind::Construct(Reason::Control) => "control",
            SegmentKind::Construct(Reason::Condition) => "condition",
            SegmentKind::Construct(_) => "construct",
            SegmentKind::Invalid(_) => "invalid",
        })
        .collect();
    assert_eq!(
        kinds,
        [
            "statement",
            "comment",
            "control",
            "statement",
            "condition",
            "control",
            "invalid"
        ]
    );
    // The continuation joins two physical lines into one statement whose
    // position is the first non-blank character of the first line.
    let joined = &segments[3];
    assert_eq!((joined.start.line, joined.start.column), (4, 3));
    assert_eq!(joined.end_line, 5);
    assert_eq!(joined.text(source), "copy a.txt ^\n  b.txt");
    assert_eq!(
        segments[1].kind,
        SegmentKind::Comment(vec!["# build".to_owned()])
    );
}

#[test]
fn records_the_directory_that_a_change_of_directory_names() {
    let source = "cd /d \"D:\\proj\\app\"\npushd D:\\x\ncd ..\ncd work\necho hi\n";
    let directories: Vec<Option<String>> = segment(source)
        .iter()
        .map(|segment| match &segment.kind {
            SegmentKind::Statement(statement) => statement.parts[0].directory.clone(),
            _ => Some("not a statement".to_owned()),
        })
        .collect();
    assert_eq!(
        directories,
        [
            Some("D:/proj/app".to_owned()),
            Some("D:/x".to_owned()),
            None,
            None,
            None
        ]
    );
    let error = crate::cmd::translate("cd /d D:\\x")
        .err()
        .map(|error| error.code());
    assert_eq!(error, Some(nurt_contracts::error::ErrorCode::Uncorrectable));
}
