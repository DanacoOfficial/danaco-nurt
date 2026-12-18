// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-remote::psrp
// Responsibility:   The messages of the PowerShell remoting protocol (PSRP): fragments, message headers and the objects of a script run.
// Dependencies:     crate::winrm
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The messages of the PowerShell remoting protocol (MS-PSRP).
//!
//! A message is a header (destination, type, the identifiers of the runspace
//! pool and of the pipeline) and a serialized object (CLIXML). A message is
//! cut into fragments, and the fragments travel base64-encoded in the streams
//! `stdin` and `stdout` of a WS-Management shell. This module builds and reads
//! the bytes; [`crate::psrp_run`] sends them.

use std::collections::HashMap;

use crate::winrm::elements;

/// Destination of a message that goes to the client.
pub const TO_CLIENT: u32 = 1;
/// Destination of a message that goes to the server.
pub const TO_SERVER: u32 = 2;

/// Type of the message with the capabilities of the session.
pub const SESSION_CAPABILITY: u32 = 0x0001_0002;
/// Type of the message that opens the runspace pool.
pub const INIT_RUNSPACEPOOL: u32 = 0x0001_0004;
/// Type of the message that carries the state of the runspace pool.
pub const RUNSPACEPOOL_STATE: u32 = 0x0002_1005;
/// Type of the message that creates a pipeline.
pub const CREATE_PIPELINE: u32 = 0x0002_1006;
/// Type of a message with an object of the output of a pipeline.
pub const PIPELINE_OUTPUT: u32 = 0x0004_1004;
/// Type of a message with an error record.
pub const ERROR_RECORD: u32 = 0x0004_1005;
/// Type of the message that carries the state of a pipeline.
pub const PIPELINE_STATE: u32 = 0x0004_1006;
/// Type of a message with a warning.
pub const WARNING_RECORD: u32 = 0x0004_1009;

/// The state `Completed` of a pipeline.
pub const PIPELINE_COMPLETED: i32 = 4;
/// The state `Failed` of a pipeline.
pub const PIPELINE_FAILED: i32 = 5;
/// The state `Opened` of a runspace pool.
pub const RUNSPACE_OPENED: i32 = 2;

/// Length of the header of a fragment: object, fragment, flags, length.
const FRAGMENT_HEADER: usize = 21;
/// Length of the header of a message: destination, type and two identifiers.
const MESSAGE_HEADER: usize = 40;
/// Flag of the first fragment of a message.
const START: u8 = 1;
/// Flag of the last fragment of a message.
const END: u8 = 2;
/// The byte order mark that precedes the object of a message.
const BOM: [u8; 3] = [0xEF, 0xBB, 0xBF];

/// A message of the protocol.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    /// [`TO_CLIENT`] or [`TO_SERVER`].
    pub destination: u32,
    /// The type of the message.
    pub kind: u32,
    /// Identifier of the runspace pool.
    pub pool: [u8; 16],
    /// Identifier of the pipeline; zeros for a message of the pool.
    pub pipeline: [u8; 16],
    /// The serialized object.
    pub data: String,
}

/// The bytes of the identifier `text` (`8-4-4-4-12` hexadecimal digits) in
/// the order of the protocol: the first three groups little-endian.
#[must_use]
pub fn guid_bytes(text: &str) -> Option<[u8; 16]> {
    let digits: String = text.chars().filter(|c| *c != '-').collect();
    if digits.len() != 32 {
        return None;
    }
    let mut plain = [0_u8; 16];
    for (index, slot) in plain.iter_mut().enumerate() {
        *slot = u8::from_str_radix(digits.get(index * 2..index * 2 + 2)?, 16).ok()?;
    }
    let mut bytes = plain;
    for (from, to) in [
        (0, 3),
        (1, 2),
        (2, 1),
        (3, 0),
        (4, 5),
        (5, 4),
        (6, 7),
        (7, 6),
    ] {
        *bytes.get_mut(to)? = *plain.get(from)?;
    }
    Some(bytes)
}

/// The text of the identifier `bytes`, in capitals.
#[must_use]
pub fn guid_text(bytes: &[u8; 16]) -> String {
    let at = |index: usize| bytes.get(index).copied().unwrap_or(0);
    let order = [3, 2, 1, 0, 5, 4, 7, 6, 8, 9, 10, 11, 12, 13, 14, 15];
    let hex: String = order
        .iter()
        .map(|index| format!("{:02X}", at(*index)))
        .collect();
    format!(
        "{}-{}-{}-{}-{}",
        hex.get(0..8).unwrap_or_default(),
        hex.get(8..12).unwrap_or_default(),
        hex.get(12..16).unwrap_or_default(),
        hex.get(16..20).unwrap_or_default(),
        hex.get(20..32).unwrap_or_default()
    )
}

impl Message {
    /// A message to the server.
    #[must_use]
    pub fn to_server(kind: u32, pool: [u8; 16], pipeline: [u8; 16], data: String) -> Self {
        Self {
            destination: TO_SERVER,
            kind,
            pool,
            pipeline,
            data,
        }
    }

    /// The bytes of the message: the header and the object after a byte order
    /// mark.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(MESSAGE_HEADER + BOM.len() + self.data.len());
        bytes.extend(self.destination.to_le_bytes());
        bytes.extend(self.kind.to_le_bytes());
        bytes.extend(self.pool);
        bytes.extend(self.pipeline);
        bytes.extend(BOM);
        bytes.extend(self.data.as_bytes());
        bytes
    }

    /// The message of `bytes`; `None` when they are shorter than a header.
    #[must_use]
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let word = |at: usize| -> Option<u32> {
            Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
        };
        let pool: [u8; 16] = bytes.get(8..24)?.try_into().ok()?;
        let pipeline: [u8; 16] = bytes.get(24..MESSAGE_HEADER)?.try_into().ok()?;
        let body = bytes.get(MESSAGE_HEADER..)?;
        let body = body.strip_prefix(&BOM).unwrap_or(body);
        Some(Self {
            destination: word(0)?,
            kind: word(4)?,
            pool,
            pipeline,
            data: String::from_utf8_lossy(body).into_owned(),
        })
    }
}

/// The fragments of the message `blob`, each with at most `limit` bytes of it.
#[must_use]
pub fn fragments(object: u64, blob: &[u8], limit: usize) -> Vec<Vec<u8>> {
    let chunks: Vec<&[u8]> = blob.chunks(limit.max(1)).collect();
    let last = chunks.len().saturating_sub(1);
    chunks
        .iter()
        .enumerate()
        .map(|(index, chunk)| {
            let mut flags = 0;
            if index == 0 {
                flags |= START;
            }
            if index == last {
                flags |= END;
            }
            let mut bytes = Vec::with_capacity(FRAGMENT_HEADER + chunk.len());
            bytes.extend(object.to_be_bytes());
            bytes.extend(u64::try_from(index).unwrap_or(0).to_be_bytes());
            bytes.push(flags);
            bytes.extend(u32::try_from(chunk.len()).unwrap_or(u32::MAX).to_be_bytes());
            bytes.extend(*chunk);
            bytes
        })
        .collect()
}

/// Joins the fragments that arrive in the streams of the shell into the
/// bytes of whole messages; a message may span several answers.
#[derive(Debug, Default)]
pub struct Reassembler {
    open: HashMap<u64, Vec<u8>>,
}

impl Reassembler {
    /// Takes the bytes of a stream (one or more fragments) and returns the
    /// messages that they complete.
    pub fn push(&mut self, mut bytes: &[u8]) -> Vec<Message> {
        let mut done = Vec::new();
        while bytes.len() >= FRAGMENT_HEADER {
            let object = bytes
                .get(0..8)
                .and_then(|part| part.try_into().ok())
                .map_or(0, u64::from_be_bytes);
            let flags = bytes.get(16).copied().unwrap_or(0);
            let length = bytes
                .get(17..FRAGMENT_HEADER)
                .and_then(|part| part.try_into().ok())
                .map_or(0, u32::from_be_bytes);
            let end = FRAGMENT_HEADER.saturating_add(usize::try_from(length).unwrap_or(0));
            let Some(blob) = bytes.get(FRAGMENT_HEADER..end) else {
                break;
            };
            self.open.entry(object).or_default().extend(blob);
            if flags & END != 0
                && let Some(whole) = self.open.remove(&object)
                && let Some(message) = Message::decode(&whole)
            {
                done.push(message);
            }
            bytes = bytes.get(end..).unwrap_or_default();
        }
        done
    }
}

/// The text of `text` for the content of an element of CLIXML: the markup
/// characters are escaped and a line break becomes the escape `_x000D_`.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\r' | '\n' => out.push_str(&format!("_x{:04X}_", u32::from(c))),
            _ => out.push(c),
        }
    }
    out
}

/// The object of the message with the capabilities of the client.
#[must_use]
pub fn session_capability() -> String {
    "<Obj RefId=\"0\"><MS><Version N=\"protocolversion\">2.3</Version>\
     <Version N=\"PSVersion\">2.0</Version>\
     <Version N=\"SerializationVersion\">1.1.0.1</Version></MS></Obj>"
        .to_owned()
}

/// The object of the message that opens a runspace pool of one runspace
/// without a host.
#[must_use]
pub fn init_runspace_pool() -> String {
    "<Obj RefId=\"0\"><MS><I32 N=\"MinRunspaces\">1</I32><I32 N=\"MaxRunspaces\">1</I32>\
     <Obj N=\"PSThreadOptions\" RefId=\"1\"><TN RefId=\"0\">\
     <T>System.Management.Automation.Runspaces.PSThreadOptions</T><T>System.Enum</T>\
     <T>System.ValueType</T><T>System.Object</T></TN><ToString>Default</ToString><I32>0</I32></Obj>\
     <Obj N=\"ApartmentState\" RefId=\"2\"><TN RefId=\"1\"><T>System.Threading.ApartmentState</T>\
     <T>System.Enum</T><T>System.ValueType</T><T>System.Object</T></TN>\
     <ToString>Unknown</ToString><I32>2</I32></Obj>\
     <Obj N=\"ApplicationArguments\" RefId=\"3\"><TN RefId=\"2\">\
     <T>System.Management.Automation.PSPrimitiveDictionary</T><T>System.Collections.Hashtable</T>\
     <T>System.Object</T></TN><DCT></DCT></Obj>\
     <Obj N=\"HostInfo\" RefId=\"4\"><MS><B N=\"_isHostNull\">true</B>\
     <B N=\"_isHostUINull\">true</B><B N=\"_isHostRawUINull\">true</B>\
     <B N=\"_useRunspaceHost\">true</B></MS></Obj></MS></Obj>"
        .to_owned()
}

/// The object of the message that creates a pipeline which runs `script`.
#[must_use]
pub fn create_pipeline(script: &str) -> String {
    let merge = |name: &str, id: u32| {
        format!(
            "<Obj N=\"{name}\" RefId=\"{id}\"><TN RefId=\"1\">\
             <T>System.Management.Automation.Runspaces.PipelineResultTypes</T>\
             <T>System.Enum</T><T>System.ValueType</T><T>System.Object</T></TN>\
             <ToString>None</ToString><I32>0</I32></Obj>"
        )
    };
    let merges: String = [
        "MergeMyResult",
        "MergeToResult",
        "MergePreviousResults",
        "MergeError",
        "MergeWarning",
        "MergeVerbose",
        "MergeDebug",
        "MergeInformation",
    ]
    .iter()
    .zip(4_u32..)
    .map(|(name, id)| merge(name, id))
    .collect();
    format!(
        "<Obj RefId=\"0\"><MS><Obj N=\"PowerShell\" RefId=\"1\"><MS>\
         <Obj N=\"Cmds\" RefId=\"2\"><TN RefId=\"0\"><T>System.Collections.Generic.List`1[[System.Management.Automation.PSObject]]</T>\
         <T>System.Object</T></TN><LST><Obj RefId=\"3\"><MS>\
         <S N=\"Cmd\">{}</S><B N=\"IsScript\">true</B><Nil N=\"UseLocalScope\"/>{merges}\
         <Obj N=\"Args\" RefId=\"14\"><TN RefId=\"2\"><T>System.Collections.Generic.List`1[[System.Management.Automation.PSObject]]</T>\
         <T>System.Object</T></TN><LST></LST></Obj></MS></Obj></LST></Obj>\
         <B N=\"IsNested\">false</B><Nil N=\"History\"/>\
         <B N=\"RedirectShellErrorOutputPipe\">true</B></MS></Obj>\
         <B N=\"NoInput\">true</B>\
         <B N=\"AddToHistory\">false</B><B N=\"IsNested\">false</B></MS></Obj>",
        escape(script)
    )
}

/// The text of the escapes `_xHHHH_` of CLIXML.
fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("_x") {
        out.push_str(rest.get(..at).unwrap_or_default());
        let tail = rest.get(at + 2..).unwrap_or_default();
        let decoded = tail
            .get(..5)
            .filter(|code| code.ends_with('_'))
            .and_then(|code| u32::from_str_radix(code.get(..4)?, 16).ok())
            .and_then(char::from_u32);
        if let Some(c) = decoded {
            out.push(c);
            rest = tail.get(5..).unwrap_or_default();
        } else {
            out.push_str("_x");
            rest = tail;
        }
    }
    out.push_str(rest);
    out
}

/// The text that an object of the output or of an error stands for: the
/// string, the `ToString` of an object, or the first primitive value.
#[must_use]
pub fn display(data: &str) -> String {
    for local in ["ToString", "S", "I32", "I64", "B", "Db"] {
        if let Some(found) = elements(data, local).into_iter().next() {
            return unescape(&found.text);
        }
    }
    String::new()
}

/// The number of the element `name` of a state object, such as
/// `PipelineState`.
#[must_use]
pub fn state_of(data: &str, name: &str) -> Option<i32> {
    elements(data, "I32")
        .into_iter()
        .find(|found| found.attrs.contains(&format!("N=\"{name}\"")))
        .and_then(|found| found.text.trim().parse().ok())
}

#[cfg(test)]
#[path = "tests/psrp.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
