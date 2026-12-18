// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-remote::psrp_run
// Responsibility:   The run of a script in a PowerShell runspace of a host through WS-Management.
// Dependencies:     crate::psrp, crate::winrm
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The run of a script in a PowerShell runspace of a host.
//!
//! The shell of the resource `Microsoft.PowerShell` holds a runspace pool.
//! `Create` carries the first two messages of the protocol, the capabilities
//! of the client and the opening of the pool; `Receive` is called until the
//! host reports that the pool is open; `Command` carries the message that
//! creates the pipeline (the script); `Receive` is called with the identifier
//! of the pipeline until its state says that it ended; `Delete` closes the
//! shell. The messages are the fragments of [`crate::psrp`], base64-encoded.

use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use nurt_contracts::error::{Error, ErrorCode, Result};

use crate::psrp::{
    self, ERROR_RECORD, INIT_RUNSPACEPOOL, Message, PIPELINE_COMPLETED, PIPELINE_OUTPUT,
    PIPELINE_STATE, RUNSPACE_OPENED, RUNSPACEPOOL_STATE, Reassembler, SESSION_CAPABILITY,
    WARNING_RECORD,
};
use crate::winrm::{Winrm, attribute, element_text, elements};

/// The prefix of the actions of the shell.
const SHELL_ACTION: &str = "http://schemas.microsoft.com/wbem/wsman/1/windows/shell";
/// The prefix of the actions of WS-Transfer.
const TRANSFER_ACTION: &str = "http://schemas.xmlsoap.org/ws/2004/09/transfer";
/// The most bytes of a message in one fragment.
const FRAGMENT_LIMIT: usize = 32_000;
/// The code of the fault that a `Receive` answers when nothing arrived in time.
const FAULT_TIMEOUT: &str = "2150858793";

/// What a script wrote.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ScriptOutcome {
    /// The objects of the output, each as its text.
    pub output: Vec<String>,
    /// The error records, each as its text.
    pub errors: Vec<String>,
    /// The warnings.
    pub warnings: Vec<String>,
    /// The pipeline ended in the state `Failed` or `Stopped`.
    pub failed: bool,
}

/// Builds the network error with the message.
fn network(message: impl Into<String>) -> Error {
    Error::new(ErrorCode::Network, message)
}

/// The fragments of `messages` as the text of the base64 that the host reads.
fn encoded(messages: &[Message], first_object: u64) -> String {
    let mut bytes = Vec::new();
    for (object, message) in (first_object..).zip(messages) {
        for fragment in psrp::fragments(object, &message.encode(), FRAGMENT_LIMIT) {
            bytes.extend(fragment);
        }
    }
    STANDARD.encode(bytes)
}

impl Winrm<'_> {
    /// Runs `script` in a new runspace pool of the host and waits at most
    /// `limit` for its end.
    ///
    /// # Errors
    ///
    /// `E_NETWORK`, `E_TIMEOUT`, `E_PERMISSION` for the connection and the
    /// credentials, `E_EXTERNAL_FAILED` for a fault of the service. A script
    /// that fails is not an error of the call: see [`ScriptOutcome::failed`].
    pub fn run_script(&self, script: &str, limit: Duration) -> Result<ScriptOutcome> {
        let deadline = self.now() + i128::try_from(limit.as_nanos()).unwrap_or(i128::MAX);
        let pool_text = self.new_guid();
        let pool = psrp::guid_bytes(&pool_text)
            .ok_or_else(|| network("the identifier of the runspace pool is not valid"))?;
        let opening = [
            Message::to_server(
                SESSION_CAPABILITY,
                pool,
                [0; 16],
                psrp::session_capability(),
            ),
            Message::to_server(INIT_RUNSPACEPOOL, pool, [0; 16], psrp::init_runspace_pool()),
        ];
        let created = self.call(
            &format!("{TRANSFER_ACTION}/Create"),
            None,
            &[("protocolversion", "2.3")],
            &format!(
                "<rsp:Shell ShellId=\"{pool_text}\"><rsp:InputStreams>stdin pr</rsp:InputStreams>\
                 <rsp:OutputStreams>stdout</rsp:OutputStreams>\
                 <creationXml xmlns=\"http://schemas.microsoft.com/powershell\">{}</creationXml>\
                 </rsp:Shell>",
                encoded(&opening, 1)
            ),
        )?;
        let shell = element_text(&created.body, "ShellId").unwrap_or(pool_text);
        let result = self.in_pool(&shell, pool, script, deadline);
        self.call(&format!("{TRANSFER_ACTION}/Delete"), Some(&shell), &[], "")
            .ok();
        result
    }

    /// Runs the script in the shell and the pool until the deadline.
    fn in_pool(
        &self,
        shell: &str,
        pool: [u8; 16],
        script: &str,
        deadline: i128,
    ) -> Result<ScriptOutcome> {
        let mut joined = Reassembler::default();
        loop {
            let opened = self
                .receive(shell, None, &mut joined, deadline)?
                .iter()
                .any(|message| {
                    message.kind == RUNSPACEPOOL_STATE
                        && psrp::state_of(&message.data, "RunspaceState") == Some(RUNSPACE_OPENED)
                });
            if opened {
                break;
            }
        }
        let pipeline_text = self.new_guid();
        let pipeline = psrp::guid_bytes(&pipeline_text)
            .ok_or_else(|| network("the identifier of the pipeline is not valid"))?;
        let create = Message::to_server(
            psrp::CREATE_PIPELINE,
            pool,
            pipeline,
            psrp::create_pipeline(script),
        );
        self.call(
            &format!("{SHELL_ACTION}/Command"),
            Some(shell),
            &[],
            &format!(
                "<rsp:CommandLine CommandId=\"{pipeline_text}\"><rsp:Command>Invoke-Expression</rsp:Command>\
                 <rsp:Arguments>{}</rsp:Arguments></rsp:CommandLine>",
                encoded(&[create], 3)
            ),
        )?;
        let mut outcome = ScriptOutcome::default();
        loop {
            let messages = self.receive(shell, Some(&pipeline_text), &mut joined, deadline)?;
            if take(&mut outcome, &messages) {
                return Ok(outcome);
            }
        }
    }

    /// One `Receive`: the messages that the streams of the shell completed;
    /// empty when the host had nothing before its time ran out.
    fn receive(
        &self,
        shell: &str,
        command: Option<&str>,
        joined: &mut Reassembler,
        deadline: i128,
    ) -> Result<Vec<Message>> {
        if self.now() > deadline {
            return Err(Error::new(
                ErrorCode::Timeout,
                "the script did not end in time on the remote host",
            ));
        }
        let id = command.map_or_else(String::new, |id| format!(" CommandId=\"{id}\""));
        let reply = match self.call(
            &format!("{SHELL_ACTION}/Receive"),
            Some(shell),
            &[],
            &format!(
                "<rsp:Receive><rsp:DesiredStream{id}>stdout</rsp:DesiredStream></rsp:Receive>"
            ),
        ) {
            Ok(reply) => reply,
            Err(error) if error.to_string().contains(FAULT_TIMEOUT) => return Ok(Vec::new()),
            Err(error) => return Err(error),
        };
        let mut messages = Vec::new();
        for stream in elements(&reply.body, "Stream") {
            if attribute(&stream.attrs, "Name").as_deref() != Some("stdout") {
                continue;
            }
            let bytes = STANDARD.decode(stream.text.trim()).unwrap_or_default();
            messages.extend(joined.push(&bytes));
        }
        Ok(messages)
    }
}

/// Adds what `messages` carry to `outcome`; whether the pipeline ended.
fn take(outcome: &mut ScriptOutcome, messages: &[Message]) -> bool {
    let mut ended = false;
    for message in messages {
        match message.kind {
            PIPELINE_OUTPUT => outcome.output.push(psrp::display(&message.data)),
            ERROR_RECORD => outcome.errors.push(psrp::display(&message.data)),
            WARNING_RECORD => outcome.warnings.push(psrp::display(&message.data)),
            PIPELINE_STATE => {
                let state = psrp::state_of(&message.data, "PipelineState");
                if state.is_some_and(|state| state >= PIPELINE_COMPLETED) {
                    outcome.failed = state != Some(PIPELINE_COMPLETED);
                    ended = true;
                }
            }
            _ => {}
        }
    }
    ended
}

#[cfg(test)]
#[path = "tests/psrp_run.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
