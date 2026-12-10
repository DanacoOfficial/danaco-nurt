// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-git-difftest::server
// Responsibility:   Test server of the smart HTTP transport.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Test server of the smart HTTP transport.
//!
//! The server listens on the loopback interface and answers every request
//! with the `git http-backend` program run as a CGI script, with the
//! repositories below one directory. Each connection carries one request and
//! is closed after the response; request bodies may be chunked or compressed
//! (`Content-Encoding: gzip` is passed to the backend). Pushes are accepted,
//! because the backend sees an authenticated user.

use std::collections::BTreeMap;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use crate::error::{Result, io_error};
use crate::git::{GitEnv, GitProgram};

/// Address the server listens on; the port is chosen by the system.
const LOOPBACK: &str = "127.0.0.1:0";

/// Longest accepted request line or header line.
const MAX_LINE_BYTES: usize = 16 * 1024;

/// Largest number of header lines accepted in one request.
const MAX_HEADERS: usize = 100;

/// Largest request body accepted, in bytes.
const MAX_BODY: usize = 256 << 20;

/// Time after which a silent client is disconnected.
const READ_TIMEOUT: Duration = Duration::from_secs(60);

/// User name seen by the backend; with it the backend accepts pushes.
const REMOTE_USER: &str = "nurt";

/// Smart HTTP server for the repositories below a directory.
///
/// The server stops when the value is dropped.
#[derive(Debug)]
pub struct HttpServer {
    address: SocketAddr,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl HttpServer {
    /// Starts a server for the repositories below `root`.
    ///
    /// The repository `<root>/<path>` has the address
    /// `<base_url>/<path>`; `env` is the environment of the backend, so its
    /// identity and dates apply to reflog entries written by pushes.
    ///
    /// # Errors
    ///
    /// Fails with [`crate::error::DifftestError::Io`] when the listening socket cannot be
    /// opened.
    pub fn start(git: &GitProgram, env: &GitEnv, root: &Path) -> Result<Self> {
        let listen = Path::new(LOOPBACK);
        let listener = TcpListener::bind(LOOPBACK).map_err(io_error("listen on", listen))?;
        let address = listener
            .local_addr()
            .map_err(io_error("listen on", listen))?;
        let backend = Backend {
            git: git.clone(),
            env: env
                .with_var("GIT_PROJECT_ROOT", root)
                .with_var("GIT_HTTP_EXPORT_ALL", "1")
                .with_var("REMOTE_USER", REMOTE_USER)
                .with_var("REMOTE_ADDR", address.ip().to_string())
                .with_var("GATEWAY_INTERFACE", "CGI/1.1")
                .with_var("SERVER_PROTOCOL", "HTTP/1.1"),
            root: root.to_path_buf(),
        };
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let thread = std::thread::spawn(move || serve(&listener, &backend, &flag));
        Ok(Self {
            address,
            stop,
            thread: Some(thread),
        })
    }

    /// Address of the root directory, `http://127.0.0.1:<port>`, without a
    /// trailing slash.
    #[must_use]
    pub fn base_url(&self) -> String {
        format!("http://{}", self.address)
    }
}

impl Drop for HttpServer {
    /// Stops the server thread.
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // The accept loop wakes up only for a connection.
        TcpStream::connect(self.address).ok();
        if let Some(thread) = self.thread.take() {
            thread.join().ok();
        }
    }
}

/// The CGI program and its fixed environment.
#[derive(Debug)]
struct Backend {
    git: GitProgram,
    env: GitEnv,
    root: PathBuf,
}

/// Serves the requests until stopped.
fn serve(listener: &TcpListener, backend: &Backend, stop: &AtomicBool) {
    std::thread::scope(|scope| {
        for stream in listener.incoming() {
            if stop.load(Ordering::SeqCst) {
                break;
            }
            if let Ok(stream) = stream {
                scope.spawn(move || {
                    backend.handle(&stream).ok();
                });
            }
        }
    });
}

/// One parsed HTTP request.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Request {
    method: String,
    path: String,
    query: String,
    headers: BTreeMap<String, String>,
    body: Vec<u8>,
}

/// One response before it is written.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Response {
    status: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Response {
    /// Creates a plain text response with the status.
    fn plain(status: &str, message: &str) -> Self {
        Self {
            status: status.to_owned(),
            headers: vec![("Content-Type".to_owned(), "text/plain".to_owned())],
            body: message.as_bytes().to_vec(),
        }
    }

    /// Writes the response.
    fn write_to(&self, mut out: impl Write) -> io::Result<()> {
        let mut head = format!("HTTP/1.1 {}\r\n", self.status);
        for (name, value) in &self.headers {
            head.push_str(&format!("{name}: {value}\r\n"));
        }
        head.push_str(&format!(
            "Content-Length: {}\r\nConnection: close\r\n\r\n",
            self.body.len()
        ));
        out.write_all(head.as_bytes())?;
        out.write_all(&self.body)?;
        out.flush()
    }
}

impl Backend {
    /// Handles one connection.
    fn handle(&self, stream: &TcpStream) -> io::Result<()> {
        stream.set_read_timeout(Some(READ_TIMEOUT))?;
        let mut reader = BufReader::new(stream);
        let response = match read_request(&mut reader) {
            Ok(request) => self.answer(&request),
            Err(error) => Response::plain("400 Bad Request", &error.to_string()),
        };
        response.write_to(stream)
    }

    /// Answers the request.
    fn answer(&self, request: &Request) -> Response {
        let mut env = self
            .env
            .with_var("REQUEST_METHOD", &request.method)
            .with_var("PATH_INFO", percent_decode(&request.path))
            .with_var("QUERY_STRING", &request.query)
            .with_var("CONTENT_LENGTH", request.body.len().to_string());
        let forwarded = [
            ("content-type", "CONTENT_TYPE"),
            ("git-protocol", "GIT_PROTOCOL"),
            ("content-encoding", "HTTP_CONTENT_ENCODING"),
        ];
        for (header, variable) in forwarded {
            if let Some(value) = request.headers.get(header) {
                env = env.with_var(variable, value);
            }
        }
        match self
            .git
            .run_with_input(&env, &self.root, &["http-backend"], Some(&request.body))
        {
            Ok(output) => cgi_response(&output.stdout),
            Err(error) => Response::plain("500 Internal Server Error", &error.to_string()),
        }
    }
}

/// Creates the error of invalid data.
fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.to_owned())
}

/// Reads one line ending with LF, without the line end.
fn read_line(reader: &mut impl BufRead) -> io::Result<String> {
    let mut line = Vec::new();
    let read = reader
        .by_ref()
        .take(MAX_LINE_BYTES as u64)
        .read_until(b'\n', &mut line)?;
    if read == 0 {
        return Err(invalid("the connection closed before the request ended"));
    }
    if line.last() != Some(&b'\n') {
        return Err(invalid("a request line is too long"));
    }
    let text = String::from_utf8(line).map_err(|_| invalid("a request line is not valid UTF-8"))?;
    Ok(text.trim_end_matches(['\r', '\n']).to_owned())
}

/// Reads the request.
fn read_request(reader: &mut impl BufRead) -> io::Result<Request> {
    let request_line = read_line(reader)?;
    let mut parts = request_line.split(' ');
    let (Some(method), Some(target)) = (parts.next(), parts.next()) else {
        return Err(invalid("the request line has no method and target"));
    };
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let mut headers = BTreeMap::new();
    loop {
        let line = read_line(reader)?;
        if line.is_empty() {
            break;
        }
        if headers.len() == MAX_HEADERS {
            return Err(invalid("the request has too many headers"));
        }
        let (name, value) = line
            .split_once(':')
            .ok_or_else(|| invalid("a header line has no colon"))?;
        headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_owned());
    }
    let chunked = headers
        .get("transfer-encoding")
        .is_some_and(|value| value.eq_ignore_ascii_case("chunked"));
    let body = if chunked {
        read_chunked(reader)?
    } else {
        let length = match headers.get("content-length") {
            Some(text) => text
                .parse()
                .map_err(|_| invalid("Content-Length is not a number"))?,
            None => 0,
        };
        if length > MAX_BODY {
            return Err(invalid("the request body is too large"));
        }
        let mut body = vec![0; length];
        reader.read_exact(&mut body)?;
        body
    };
    Ok(Request {
        method: method.to_owned(),
        path: path.to_owned(),
        query: query.to_owned(),
        headers,
        body,
    })
}

/// Reads a body in chunked transfer coding (RFC 9112, section 7.1).
fn read_chunked(reader: &mut impl BufRead) -> io::Result<Vec<u8>> {
    let mut body = Vec::new();
    loop {
        let line = read_line(reader)?;
        let size_text = line.split(';').next().unwrap_or_default().trim();
        let size =
            usize::from_str_radix(size_text, 16).map_err(|_| invalid("invalid chunk size"))?;
        if size == 0 {
            while !read_line(reader)?.is_empty() {}
            return Ok(body);
        }
        let start = body.len();
        if size > MAX_BODY - start {
            return Err(invalid("the request body is too large"));
        }
        body.resize(start + size, 0);
        let Some(window) = body.get_mut(start..) else {
            return Err(invalid("the request body is too large"));
        };
        reader.read_exact(window)?;
        if !read_line(reader)?.is_empty() {
            return Err(invalid("a chunk is longer than its size"));
        }
    }
}

/// Splits the output of a CGI script into a response (RFC 3875, section 6).
fn cgi_response(output: &[u8]) -> Response {
    let (head, body) = split_head(output);
    let mut status = "200 OK".to_owned();
    let mut headers = Vec::new();
    for line in String::from_utf8_lossy(head).lines() {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        if name.trim().eq_ignore_ascii_case("status") {
            value.trim().clone_into(&mut status);
        } else {
            headers.push((name.trim().to_owned(), value.trim().to_owned()));
        }
    }
    Response {
        status,
        headers,
        body: body.to_vec(),
    }
}

/// Splits the output into its head and body.
fn split_head(output: &[u8]) -> (&[u8], &[u8]) {
    let find = |separator: &[u8]| {
        output
            .windows(separator.len())
            .position(|window| window == separator)
            .map(|position| (position, separator.len()))
    };
    let crlf = find(b"\r\n\r\n");
    let lf = find(b"\n\n");
    let first = match (crlf, lf) {
        (Some(a), Some(b)) => Some(if a.0 <= b.0 { a } else { b }),
        (found, None) | (None, found) => found,
    };
    match first {
        Some((position, length)) => (
            output.get(..position).unwrap_or_default(),
            output.get(position + length..).unwrap_or_default(),
        ),
        None => (&[], output),
    }
}

/// Decodes `%XX` escapes of a request path; invalid escapes stay as written.
fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while let Some(&byte) = bytes.get(index) {
        if byte == b'%' {
            let value = text
                .get(index + 1..index + 3)
                .and_then(|digits| u8::from_str_radix(digits, 16).ok());
            if let Some(value) = value {
                decoded.push(value);
                index += 3;
                continue;
            }
        }
        decoded.push(byte);
        index += 1;
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

#[cfg(test)]
#[path = "tests/server.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
