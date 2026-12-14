// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-remote::tests::psrp
// Responsibility:   Tests of the messages of the PowerShell remoting protocol.
// Dependencies:     crate::psrp
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

/// A message to the server is cut into fragments that the other side joins
/// again, and the objects of a server answer are read as text and state.
#[test]
fn a_message_goes_through_its_fragments_and_an_answer_is_read() {
    let pool = guid_bytes("0b5f6c2e-3d1a-4f7b-9c08-2a41e5d7b9f3").unwrap();
    assert_eq!(guid_text(&pool), "0B5F6C2E-3D1A-4F7B-9C08-2A41E5D7B9F3");
    assert_eq!(pool.first(), Some(&0x2e));
    let sent = Message::to_server(CREATE_PIPELINE, pool, [7; 16], create_pipeline("1 -lt 2"));
    let blob = sent.encode();
    let parts = fragments(9, &blob, 100);
    assert!(parts.len() > 2);
    let mut joined = Reassembler::default();
    let mut found = Vec::new();
    for part in &parts {
        found.extend(joined.push(part));
    }
    assert_eq!(found, vec![sent.clone()]);
    assert!(sent.data.contains("<S N=\"Cmd\">1 -lt 2</S>"));
    let answer = Message::decode(
        &Message {
            destination: TO_CLIENT,
            kind: PIPELINE_OUTPUT,
            pool,
            pipeline: [7; 16],
            data: "<S>line_x000D__x000A_</S>".to_owned(),
        }
        .encode(),
    )
    .unwrap();
    assert_eq!(display(&answer.data), "line\r\n");
    let state = "<Obj RefId=\"0\"><MS><I32 N=\"PipelineState\">4</I32></MS></Obj>";
    assert_eq!(state_of(state, "PipelineState"), Some(PIPELINE_COMPLETED));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
