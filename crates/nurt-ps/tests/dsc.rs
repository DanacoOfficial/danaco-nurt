// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps::tests::dsc
// Responsibility:   Runs a configuration: the document it writes and the resources it applies.
// Dependencies:     nurt_ps, nurt_ps_syntax, nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! A `configuration` is called like a function, writes a MOF document per
//! node, `Start-DscConfiguration` applies the resources in the order of
//! `DependsOn` and `Test-DscConfiguration` finds them in the desired state.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests report a failure by panicking"
)]

use nurt_ps_runtime::{BufferHost, Session};

/// Runs `source` in a fresh session and returns what it wrote to the host.
fn output_of(source: &str) -> String {
    let host = BufferHost::new();
    let options = nurt_ps::session_options(Box::new(host.clone()));
    let mut session = Session::new(options);
    let parsed = nurt_ps_syntax::parse_input(source);
    assert!(parsed.is_valid(), "syntax errors: {:?}", parsed.errors);
    session.execute(&parsed, Vec::new());
    host.output_text().replace("\r\n", "\n")
}

#[test]
fn a_configuration_writes_a_document_and_applies_its_resources() {
    let directory = std::env::temp_dir().join(format!("nurt-dsc-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let target = directory.to_string_lossy().replace('\\', "/");
    let source = format!(
        "configuration Demo {{\n\
         param([string]$Target)\n\
         Import-DscResource -ModuleName PSDesiredStateConfiguration\n\
         Node 'localhost' {{\n\
         File Second {{ DestinationPath = \"$Target/b.txt\"; Contents = 'world'; DependsOn = '[File]First' }}\n\
         File First {{\n\
         DestinationPath = \"$Target/a.txt\"\n\
         Contents = 'hello'\n\
         Ensure = 'Present'\n\
         }}\n\
         }}\n\
         }}\n\
         $documents = Demo -Target '{target}' -OutputPath '{target}/mof'\n\
         Start-DscConfiguration -Path '{target}/mof' -Wait -Force\n\
         \"{{0}},{{1}},{{2}},{{3}}\" -f $documents.Name, (Get-Content '{target}/a.txt'), (Get-Content '{target}/b.txt'), (Test-DscConfiguration)\n"
    );
    let text = output_of(&source);
    std::fs::remove_dir_all(&directory).ok();
    assert_eq!(text, "localhost.mof,hello,world,True\n");
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
