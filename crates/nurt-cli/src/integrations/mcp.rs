// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cli::integrations::mcp
// Responsibility:   The `mcp` subcommand: the tool interface of the Model Context Protocol.
// Dependencies:     nurt_core, nurt_mcp
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `mcp` subcommand: the tool interface of the Model Context Protocol.
//!
//! The command line takes `--stdio` (the default) or `--http <address>`.
//! The standard output carries nothing but protocol frames, so no banner is
//! written. The server crate is linked by the Cargo feature `mcp`; until the
//! subcommand is connected (see [`super::is_connected`]) it ends with the
//! error "not available in this build".

use std::process::ExitCode;
use std::sync::Arc;

use nurt_core::Engine;

use crate::app::{CliError, EngineSource};

/// How the server is attached to its client.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Transport {
    /// Frames on the standard input and output.
    Stdio,
    /// Streamable HTTP on the given listening address.
    Http(String),
}

impl Transport {
    /// The form of the subcommand with this transport, as written on the
    /// command line.
    #[must_use]
    pub fn form(&self) -> &'static str {
        match self {
            Self::Stdio => "mcp --stdio",
            Self::Http(_) => "mcp --http",
        }
    }
}

/// Arguments of `mcp`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arguments {
    /// How the server is attached to its client.
    pub transport: Transport,
}

/// Parses the arguments of `mcp`.
///
/// # Errors
///
/// Returns a usage error for an unknown argument, a second transport or a
/// missing address.
pub fn parse(args: &[String]) -> Result<Arguments, CliError> {
    let mut transport = None;
    let mut words = args.iter();
    while let Some(word) = words.next() {
        let chosen = match word.as_str() {
            "--stdio" => Transport::Stdio,
            "--http" => {
                let address = words
                    .next()
                    .filter(|address| !address.is_empty() && !address.starts_with("--"))
                    .ok_or_else(|| CliError::Usage("`--http` needs an address".to_owned()))?;
                Transport::Http(address.clone())
            }
            other => {
                return Err(CliError::Usage(format!(
                    "unknown argument `{other}` of `mcp`"
                )));
            }
        };
        if transport.replace(chosen).is_some() {
            return Err(CliError::Usage(
                "`mcp` takes one of `--stdio` and `--http <address>`".to_owned(),
            ));
        }
    }
    Ok(Arguments {
        transport: transport.unwrap_or(Transport::Stdio),
    })
}

/// Runs `nurt mcp` on the standard streams of the process.
///
/// # Errors
///
/// Returns a usage error for invalid arguments, the error "not available in
/// this build" while the subcommand is not connected, and the error of the
/// engine when it cannot be opened.
pub fn start(args: &[String], source: &dyn EngineSource) -> Result<ExitCode, CliError> {
    let arguments = parse(args)?;
    if !super::is_connected("mcp") {
        return Err(super::unavailable(arguments.transport.form()));
    }
    let engine = Arc::new(source.open_resident()?);
    connect(&engine, &arguments)
}

/// Serves the engine to one client; the only function that touches the
/// server crate.
#[cfg(feature = "mcp")]
fn connect(engine: &Arc<Engine>, arguments: &Arguments) -> Result<ExitCode, CliError> {
    match &arguments.transport {
        Transport::Stdio => {
            nurt_mcp::serve_stdio(Arc::clone(engine), nurt_mcp::McpOptions::new())
                .map_err(|error| CliError::Failure(format!("the mcp server stopped: {error}")))?;
            Ok(ExitCode::SUCCESS)
        }
        Transport::Http(address) => serve_http(engine, address, &arguments.transport),
    }
}

/// Serves the protocol over HTTP.
#[cfg(feature = "mcp-http")]
fn serve_http(
    engine: &Arc<Engine>,
    address: &str,
    _transport: &Transport,
) -> Result<ExitCode, CliError> {
    let address: std::net::SocketAddr = address.parse().map_err(|_| {
        CliError::Usage(format!(
            "`{address}` is not a socket address; use `<ip>:<port>`"
        ))
    })?;
    let options = nurt_mcp::McpHttpOptions::new(0).with_address(address);
    nurt_mcp::serve_http(Arc::clone(engine), options)
        .map_err(|error| CliError::Failure(format!("the mcp server stopped: {error}")))?;
    Ok(ExitCode::SUCCESS)
}

/// Reports that the HTTP transport is not available in this build.
#[cfg(all(feature = "mcp", not(feature = "mcp-http")))]
fn serve_http(
    _engine: &Arc<Engine>,
    _address: &str,
    transport: &Transport,
) -> Result<ExitCode, CliError> {
    Err(super::unavailable(transport.form()))
}

/// Connects to the server.
#[cfg(not(feature = "mcp"))]
fn connect(_engine: &Arc<Engine>, arguments: &Arguments) -> Result<ExitCode, CliError> {
    Err(super::unavailable(arguments.transport.form()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Splits the text into words.
    fn words(text: &str) -> Vec<String> {
        text.split_whitespace().map(str::to_owned).collect()
    }

    /// Covers the case: standard streams are the default transport.
    #[test]
    fn standard_streams_are_the_default_transport() {
        assert_eq!(parse(&[]).unwrap().transport, Transport::Stdio);
        assert_eq!(
            parse(&words("--stdio")).unwrap().transport,
            Transport::Stdio
        );
    }

    /// Covers the case: http takes an address.
    #[test]
    fn http_takes_an_address() {
        assert_eq!(
            parse(&words("--http 127.0.0.1:8080")).unwrap().transport,
            Transport::Http("127.0.0.1:8080".to_owned())
        );
        assert!(matches!(parse(&words("--http")), Err(CliError::Usage(_))));
        assert!(matches!(
            parse(&words("--http --stdio")),
            Err(CliError::Usage(_))
        ));
    }

    /// Covers the case: one transport and known arguments only.
    #[test]
    fn one_transport_and_known_arguments_only() {
        assert!(matches!(
            parse(&words("--stdio --http a:1")),
            Err(CliError::Usage(_))
        ));
        assert!(matches!(parse(&words("--tcp")), Err(CliError::Usage(_))));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
