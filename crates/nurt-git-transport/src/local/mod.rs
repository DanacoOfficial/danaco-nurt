// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-git-transport::local
// Responsibility:   In-process transport for local repositories.
// Dependencies:     bstr, gix, gix_transport, gix_utils
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-27
// License:          see the LICENSE file or https://www.danaco-group.pl

//! In-process transport for local repositories.
//!
//! For `file://` addresses and local paths `git` runs `git-upload-pack` as a
//! program. [`LocalTransport`] runs the server side of the protocol in a
//! thread of the calling process instead and talks to it over in-memory
//! pipes, so fetch and clone from local repositories go through the same
//! negotiation, shallow handling and pack reception as remote transfers.

mod objects;
pub mod receive;
#[cfg(test)]
#[path = "repo_test.rs"]
mod testrepo;
mod upload_pack;

use std::borrow::Cow;
use std::fmt;
use std::path::{Path, PathBuf};
use std::thread::JoinHandle;

use bstr::{BStr, ByteSlice};
use gix_transport::client::blocking_io::{RequestWriter, SetServiceResponse};
use gix_transport::client::git::ConnectMode;
use gix_transport::client::git::blocking_io::Connection;
use gix_transport::client::{self, MessageKind, TransportWithoutIO, WriteMode};
use gix_transport::{Protocol, Service};
use gix_utils::io::pipe;

/// Writes buffered between the client and the server thread.
const PIPE_WRITES_IN_FLIGHT: usize = 64;

/// Failure to open a local repository as the source of a transfer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LocalError {
    /// The path is not a Git repository.
    NotRepository {
        /// Path of the address.
        path: PathBuf,
        /// Reason reported by the repository reader.
        reason: String,
    },
}

impl fmt::Display for LocalError {
    /// Writes the local error to the formatter.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotRepository { path, reason } => {
                write!(f, "'{}' is not a git repository: {reason}", path.display())
            }
        }
    }
}

impl std::error::Error for LocalError {}

/// Path of the repository addressed by a `file://` address or a local path.
#[must_use]
pub fn repository_path(url: &gix_url::Url) -> PathBuf {
    gix::path::from_bstring(url.path.clone())
        .unwrap_or_else(|_| PathBuf::from(url.path.to_str_lossy().into_owned()))
}

/// Opening options of the source repository: no environment variables, no
/// configuration outside the repository and no external programs.
fn open_options() -> gix::open::Options {
    gix::open::Options::isolated()
}

/// Transport to a local repository whose upload-pack service runs in a
/// thread of this process.
pub struct LocalTransport {
    url: gix_url::Url,
    path: PathBuf,
    repo: gix::ThreadSafeRepository,
    version: Protocol,
    connection: Option<Connection<pipe::Reader, pipe::Writer>>,
    server: Option<JoinHandle<()>>,
}

impl fmt::Debug for LocalTransport {
    /// Writes the debug form of the local transport to the formatter.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LocalTransport")
            .field("path", &self.path)
            .field("version", &self.version)
            .finish_non_exhaustive()
    }
}

/// Opens the repository at the path of `url` as the source of a fetch.
///
/// # Errors
///
/// Fails with [`LocalError::NotRepository`] when the path is not a readable
/// Git repository.
pub fn connect(url: gix_url::Url, version: Protocol) -> Result<LocalTransport, LocalError> {
    let path = repository_path(&url);
    let repo = gix::ThreadSafeRepository::open_opts(&path, open_options()).map_err(|e| {
        LocalError::NotRepository {
            path: path.clone(),
            reason: e.to_string(),
        }
    })?;
    Ok(LocalTransport {
        url,
        path,
        repo,
        version,
        connection: None,
        server: None,
    })
}

impl LocalTransport {
    /// Path of the source repository.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Stops the server and closes the connection.
    fn stop(&mut self) {
        self.connection = None;
        if let Some(server) = self.server.take() {
            server.join().ok();
        }
    }
}

impl Drop for LocalTransport {
    /// Stops the server when the transport is dropped.
    fn drop(&mut self) {
        self.stop();
    }
}

impl TransportWithoutIO for LocalTransport {
    /// Returns the URL of the transport.
    fn to_url(&self) -> Cow<'_, BStr> {
        Cow::Owned(self.url.to_bstring())
    }

    /// Returns true because the connection persists across requests.
    fn connection_persists_across_multiple_requests(&self) -> bool {
        true
    }

    /// Accepts the configuration, which has no effect on the local transport.
    fn configure(&mut self, _config: &dyn std::any::Any) -> gix::error::Result {
        Ok(())
    }
}

impl client::blocking_io::Transport for LocalTransport {
    /// Performs the handshake of the service.
    fn handshake<'a>(
        &mut self,
        service: Service,
        extra_parameters: &'a [(&'a str, Option<&'a str>)],
    ) -> Result<SetServiceResponse<'_>, client::Error> {
        if service != Service::UploadPack {
            return Err(client::Error::Io(std::io::Error::new(
                std::io::ErrorKind::Unsupported,
                "the in-process transport serves fetches only",
            )));
        }
        self.stop();
        let (client_writer, server_reader) = pipe::unidirectional(PIPE_WRITES_IN_FLIGHT);
        let (server_writer, client_reader) = pipe::unidirectional(PIPE_WRITES_IN_FLIGHT);
        let repo = self.repo.clone();
        let server = std::thread::Builder::new()
            .name("nurt-git-upload-pack".to_owned())
            .spawn(move || {
                let repo = repo.to_thread_local();
                upload_pack::serve(&repo, server_reader, server_writer).ok();
            })
            .map_err(client::Error::Io)?;
        self.server = Some(server);
        let path = gix::path::into_bstr(self.path.as_path())
            .map_err(|e| {
                client::Error::Io(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    e.to_string(),
                ))
            })?
            .into_owned();
        let connection = self.connection.insert(Connection::new(
            client_reader,
            client_writer,
            self.version,
            path,
            None::<(&str, Option<u16>)>,
            ConnectMode::Process,
            false,
        ));
        connection.handshake(service, extra_parameters)
    }

    /// Sends a request to the service and returns the reader of the response.
    fn request(
        &mut self,
        write_mode: WriteMode,
        on_into_read: MessageKind,
        trace: bool,
    ) -> Result<RequestWriter<'_>, client::Error> {
        self.connection
            .as_mut()
            .ok_or(client::Error::MissingHandshake)?
            .request(write_mode, on_into_read, trace)
    }
}

#[cfg(test)]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
