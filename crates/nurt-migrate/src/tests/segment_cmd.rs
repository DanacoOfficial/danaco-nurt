// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-migrate/src/tests/segment_cmd.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (segment::cmd).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.9, 2026-12-10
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
