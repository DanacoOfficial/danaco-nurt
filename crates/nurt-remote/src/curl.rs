// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-remote::curl
// Responsibility:   The HTTP connection of Kerberos authentication: the program curl negotiates with the ticket of the user.
// Dependencies:     crate::winrm
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The HTTP connection of Kerberos authentication.
//!
//! Kerberos needs the ticket of the user and the library of the system that
//! reads it (GSSAPI on Linux and macOS, SSPI on Windows). The program `curl`
//! of the system is built with that library and speaks `Negotiate` to the
//! server, so this connection posts a message through it: `--negotiate -u :`
//! takes the ticket of the user (`kinit` on Linux and macOS, the logon on
//! Windows). The password never reaches the command line.

use std::io::Write as _;
use std::process::{Command, Stdio};
use std::time::Duration;

use nurt_contracts::error::{Error, ErrorCode, Result};

use crate::winrm::{Http, Reply};

/// The program that posts the messages.
const CURL: &str = "curl";

/// A connection that posts through `curl` with the ticket of the user.
#[derive(Debug, Clone)]
pub struct CurlHttp {
    timeout: Duration,
    verify: bool,
}

impl CurlHttp {
    /// A connection whose requests wait at most `timeout`; `verify` checks
    /// the certificate of the server.
    #[must_use]
    pub fn new(timeout: Duration, verify: bool) -> Self {
        Self { timeout, verify }
    }
}

/// The arguments of `curl` that post a body from the standard input to `url`
/// with the headers and the ticket of the user.
#[must_use]
pub fn arguments(
    url: &str,
    headers: &[(String, String)],
    timeout: Duration,
    verify: bool,
) -> Vec<String> {
    let mut args: Vec<String> = [
        "--silent",
        "--show-error",
        "--include",
        "--negotiate",
        "--user",
        ":",
        "--request",
        "POST",
        "--data-binary",
        "@-",
    ]
    .iter()
    .map(|part| (*part).to_owned())
    .collect();
    args.push("--max-time".to_owned());
    args.push(timeout.as_secs().max(1).to_string());
    if !verify {
        args.push("--insecure".to_owned());
    }
    for (name, value) in headers {
        args.push("--header".to_owned());
        args.push(format!("{name}: {value}"));
    }
    args.push(url.to_owned());
    args
}

/// The last answer in the output of `curl --include`: negotiation prints one
/// block of headers for each answer, and the body follows the last one.
#[must_use]
pub fn last_reply(output: &[u8]) -> Option<Reply> {
    let text = String::from_utf8_lossy(output);
    let mut rest: &str = &text;
    let mut found = None;
    while rest.starts_with("HTTP/") {
        let (head, tail) = rest.split_once("\r\n\r\n")?;
        let mut lines = head.lines();
        let status = lines.next()?.split_whitespace().nth(1)?.parse().ok()?;
        let headers = lines
            .filter_map(|line| line.split_once(':'))
            .map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim().to_owned()))
            .collect();
        found = Some((status, headers));
        rest = tail;
    }
    let (status, headers) = found?;
    Some(Reply {
        status,
        headers,
        body: rest.to_owned(),
    })
}

impl Http for CurlHttp {
    /// Posts the body to the URL with the headers through `curl` and returns the reply.
    fn post(&self, url: &str, headers: &[(String, String)], body: &str) -> Result<Reply> {
        let mut child = Command::new(CURL)
            .args(arguments(url, headers, self.timeout, self.verify))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| {
                Error::new(
                    ErrorCode::Network,
                    format!("Kerberos authentication needs the program curl: {error}"),
                )
            })?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(body.as_bytes())
                .map_err(|error| Error::new(ErrorCode::Network, error.to_string()))?;
        }
        let output = child
            .wait_with_output()
            .map_err(|error| Error::new(ErrorCode::Network, error.to_string()))?;
        last_reply(&output.stdout).ok_or_else(|| {
            Error::new(
                ErrorCode::Network,
                format!(
                    "no answer through curl: {}",
                    String::from_utf8_lossy(&output.stderr).trim()
                ),
            )
        })
    }
}

#[cfg(test)]
#[path = "tests/curl.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
