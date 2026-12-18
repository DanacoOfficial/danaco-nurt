// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-remote::tests::curl
// Responsibility:   Test of the arguments of curl and of the reading of its output with a negotiation.
// Dependencies:     crate::curl
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

/// The arguments take the ticket and no password, and the output of a
/// negotiation (a refusal, then the answer) is read as its last answer.
#[test]
fn the_arguments_use_the_ticket_and_the_last_answer_is_read() {
    let headers = [("Content-Type".to_owned(), "application/soap+xml".to_owned())];
    let args = arguments(
        "https://h:5986/wsman",
        &headers,
        Duration::from_secs(60),
        true,
    );
    assert!(args.windows(2).any(|pair| pair == ["--user", ":"]));
    assert!(args.contains(&"--negotiate".to_owned()));
    assert!(args.contains(&"Content-Type: application/soap+xml".to_owned()));
    assert!(!args.contains(&"--insecure".to_owned()));
    assert_eq!(
        args.last().map(String::as_str),
        Some("https://h:5986/wsman")
    );
    let output = b"HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Negotiate\r\n\r\n\
                   HTTP/1.1 200 OK\r\nWWW-Authenticate: Negotiate abc\r\n\r\n<s:Envelope/>";
    let reply = last_reply(output).unwrap();
    assert_eq!(reply.status, 200);
    assert_eq!(reply.body, "<s:Envelope/>");
    assert_eq!(
        reply.headers,
        vec![("www-authenticate".to_owned(), "Negotiate abc".to_owned())]
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
