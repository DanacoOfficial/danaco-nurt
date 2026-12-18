// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-remote::tests::psrp_run
// Responsibility:   Test of the run of a script in a PowerShell runspace on recorded answers of a host.
// Dependencies:     crate::psrp_run, crate::winrm
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use std::cell::RefCell;
use std::collections::VecDeque;

use super::*;
use crate::psrp::{TO_CLIENT, fragments};
use crate::winrm::{Auth, Environment, Http, Reply};

struct Scripted {
    replies: RefCell<VecDeque<String>>,
    posts: RefCell<Vec<String>>,
}

impl Http for Scripted {
    fn post(&self, _url: &str, _headers: &[(String, String)], body: &str) -> Result<Reply> {
        self.posts.borrow_mut().push(body.to_owned());
        let body = self
            .replies
            .borrow_mut()
            .pop_front()
            .ok_or_else(|| network("no more replies"))?;
        Ok(Reply {
            status: 200,
            headers: Vec::new(),
            body,
        })
    }
}

/// The answer of a host with the messages `data`, as a stream of the shell.
fn stream(pool: [u8; 16], data: &[(u32, &str)]) -> String {
    let mut bytes = Vec::new();
    for (object, (kind, text)) in (1_u64..).zip(data) {
        let message = Message {
            destination: TO_CLIENT,
            kind: *kind,
            pool,
            pipeline: [0; 16],
            data: (*text).to_owned(),
        };
        for part in fragments(object, &message.encode(), 1000) {
            bytes.extend(part);
        }
    }
    format!(
        "<rsp:ReceiveResponse><rsp:Stream Name=\"stdout\">{}</rsp:Stream></rsp:ReceiveResponse>",
        STANDARD.encode(bytes)
    )
}

/// A script is sent in the creation of a pipeline after the pool opens, and
/// the output and the end state of the host are read from its answers.
#[test]
fn a_script_runs_in_a_pool_on_recorded_answers() {
    let pool = [3; 16];
    let opened = "<Obj RefId=\"0\"><MS><I32 N=\"RunspaceState\">2</I32></MS></Obj>";
    let ended = "<Obj RefId=\"0\"><MS><I32 N=\"PipelineState\">4</I32></MS></Obj>";
    let host = Scripted {
        replies: RefCell::new(
            vec![
                "<rsp:Shell><rsp:ShellId>SH</rsp:ShellId></rsp:Shell>".to_owned(),
                stream(pool, &[(RUNSPACEPOOL_STATE, opened)]),
                "<rsp:CommandResponse/>".to_owned(),
                stream(
                    pool,
                    &[(PIPELINE_OUTPUT, "<S>hello</S>"), (PIPELINE_STATE, ended)],
                ),
                String::new(),
            ]
            .into(),
        ),
        posts: RefCell::new(Vec::new()),
    };
    let clock = || 0_i128;
    let random = || 0x0123_4567_89ab_cdef_u64;
    let tick = || Ok(());
    let environment = Environment {
        now_nanos: &clock,
        random: &random,
        tick: &tick,
        workstation: "PC",
    };
    let auth = Auth::Basic {
        user: "u".to_owned(),
        password: "p".to_owned(),
    };
    let winrm = Winrm::new(&host, "h", 5986, auth, environment).powershell();
    let outcome = winrm
        .run_script("Get-Date", Duration::from_secs(5))
        .unwrap();
    assert_eq!(outcome.output, vec!["hello".to_owned()]);
    assert!(!outcome.failed);
    let posts = host.posts.borrow();
    assert!(posts[0].contains("Microsoft.PowerShell</w:ResourceURI>"));
    assert!(posts[0].contains("<creationXml"));
    assert!(posts[2].contains("<rsp:Command>Invoke-Expression</rsp:Command>"));
    assert!(posts[3].contains("<rsp:DesiredStream CommandId=\""));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
