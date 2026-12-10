// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-net::serve::http_wire
// Responsibility:   Reading of HTTP/1.1 requests and writing of responses, with limits.
// Dependencies:     percent_encoding
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Reading of HTTP/1.1 requests and writing of responses, with limits.
//!
//! A connection carries one request: every response states
//! `Connection: close`. The head of a request is limited to
//! [`MAX_HEAD_BYTES`] and [`MAX_HEADERS`] lines and the body to the limit of
//! the caller, whether it is announced by `Content-Length` or sent in chunks.
//! A request that has both `Content-Length` and `Transfer-Encoding` is
//! refused, as a guard against smuggled requests.

use std::collections::HashMap;
use std::fs::File;
use std::io::{ErrorKind, Read, Write};
use std::net::IpAddr;
use std::time::{Duration, Instant};

use percent_encoding::percent_decode_str;

/// Largest head of a request (request line and headers), in bytes.
pub(crate) const MAX_HEAD_BYTES: usize = 32 * 1024;
/// Largest number of header lines of a request.
pub(crate) const MAX_HEADERS: usize = 100;
/// Largest line of the chunked encoding (size and extensions), in bytes.
const MAX_CHUNK_LINE: usize = 1024;
/// Most remote addresses that the rate limiter remembers.
const MAX_TRACKED_ADDRESSES: usize = 10_000;

/// A request that was read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Request {
    /// Method in upper case.
    pub(crate) method: String,
    /// Request target as sent: path and query.
    pub(crate) target: String,
    /// Path of the target, percent-decoded.
    pub(crate) path: String,
    /// Pairs of the query, percent-decoded.
    pub(crate) query: Vec<(String, String)>,
    /// Version, `HTTP/1.0` or `HTTP/1.1`.
    pub(crate) version: String,
    /// Headers with lower-case names, in the order they were sent.
    pub(crate) headers: Vec<(String, String)>,
    /// Body.
    pub(crate) body: Vec<u8>,
}

impl Request {
    /// Value of the first header `name` (lower case).
    pub(crate) fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(known, _)| known == name)
            .map(|(_, value)| value.as_str())
    }

    /// Whether the header `name` (lower case) lists `token`, as `Connection:
    /// keep-alive, Upgrade` lists `upgrade`.
    pub(crate) fn header_has_token(&self, name: &str, token: &str) -> bool {
        self.headers
            .iter()
            .filter(|(known, _)| known == name)
            .flat_map(|(_, value)| value.split(','))
            .any(|part| part.trim().eq_ignore_ascii_case(token))
    }
}

/// Why a request could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ReadFailure {
    /// The peer closed the connection before it sent a request.
    Closed,
    /// The peer was too slow.
    Timeout,
    /// The head is larger than the limit.
    HeadTooLarge,
    /// The body is larger than the limit.
    BodyTooLarge,
    /// The request is not valid HTTP.
    Malformed(String),
    /// The connection failed.
    Io(String),
}

impl ReadFailure {
    /// Status of the answer to the failure; `None` when nothing is answered.
    pub(crate) fn status(&self) -> Option<u16> {
        match self {
            Self::Closed | Self::Io(_) => None,
            Self::Timeout => Some(408),
            Self::HeadTooLarge => Some(431),
            Self::BodyTooLarge => Some(413),
            Self::Malformed(_) => Some(400),
        }
    }
}

/// Converts the input and output error to a read failure.
fn io_failure(error: &std::io::Error) -> ReadFailure {
    match error.kind() {
        ErrorKind::WouldBlock | ErrorKind::TimedOut => ReadFailure::Timeout,
        ErrorKind::UnexpectedEof
        | ErrorKind::ConnectionReset
        | ErrorKind::ConnectionAborted
        | ErrorKind::BrokenPipe => ReadFailure::Closed,
        _ => ReadFailure::Io(error.to_string()),
    }
}

/// A reader with the bytes that were read ahead.
struct Buffered<'a, R> {
    pending: Vec<u8>,
    position: usize,
    reader: &'a mut R,
}

impl<R: Read> Buffered<'_, R> {
    /// Reads the next chunk into the buffer.
    fn fill(&mut self) -> Result<bool, ReadFailure> {
        let mut chunk = [0_u8; 4096];
        loop {
            match self.reader.read(&mut chunk) {
                Ok(0) => return Ok(false),
                Ok(count) => {
                    self.pending.drain(..self.position);
                    self.position = 0;
                    self.pending
                        .extend_from_slice(chunk.get(..count).unwrap_or_default());
                    return Ok(true);
                }
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(error) => return Err(io_failure(&error)),
            }
        }
    }

    /// A line without its line break; `limit` bounds its length.
    fn line(&mut self, limit: usize) -> Result<Vec<u8>, ReadFailure> {
        loop {
            let unread = self.pending.get(self.position..).unwrap_or_default();
            if let Some(end) = unread.iter().position(|byte| *byte == b'\n') {
                let mut line = unread.get(..end).unwrap_or_default().to_vec();
                self.position += end + 1;
                if line.last() == Some(&b'\r') {
                    line.pop();
                }
                return Ok(line);
            }
            if unread.len() > limit {
                return Err(ReadFailure::Malformed("a line is too long".to_owned()));
            }
            if !self.fill()? {
                return Err(ReadFailure::Malformed(
                    "the connection closed inside the body".to_owned(),
                ));
            }
        }
    }

    /// Appends exactly `count` bytes to `out`.
    fn take(&mut self, mut count: usize, out: &mut Vec<u8>) -> Result<(), ReadFailure> {
        while count > 0 {
            if self.position == self.pending.len() && !self.fill()? {
                return Err(ReadFailure::Malformed(
                    "the connection closed inside the body".to_owned(),
                ));
            }
            let available = self.pending.get(self.position..).unwrap_or_default();
            let step = available.len().min(count);
            out.extend_from_slice(available.get(..step).unwrap_or_default());
            self.position += step;
            count -= step;
        }
        Ok(())
    }
}

/// Finds the needle in the haystack.
fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

/// Whether `text` is a token of RFC 9110: a method or the name of a header.
pub(crate) fn is_token(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&byte))
}

/// Whether `value` may stand in a header: no NUL and no control character
/// other than the tab, so that it cannot end the line and start another.
pub(crate) fn is_header_value(value: &str) -> bool {
    !value
        .bytes()
        .any(|byte| byte == 0 || (byte < 0x20 && byte != b'\t') || byte == 0x7f)
}

/// Decodes the percent encoded text.
fn decode(text: &str) -> Result<String, ReadFailure> {
    percent_decode_str(text)
        .decode_utf8()
        .map(std::borrow::Cow::into_owned)
        .map_err(|_| ReadFailure::Malformed("a percent-encoded text is not UTF-8".to_owned()))
}

/// Splits a request target into the decoded path and the decoded query.
pub(crate) fn split_target(target: &str) -> Result<(String, Vec<(String, String)>), ReadFailure> {
    if !target.starts_with('/') {
        return Err(ReadFailure::Malformed(
            "the request target must be a path".to_owned(),
        ));
    }
    let (raw_path, raw_query) = match target.split_once('?') {
        Some((path, query)) => (path, query),
        None => (target, ""),
    };
    let path = decode(raw_path)?;
    if path.contains('\0') {
        return Err(ReadFailure::Malformed("the path holds a NUL".to_owned()));
    }
    let mut query = Vec::new();
    for pair in raw_query.split('&').filter(|pair| !pair.is_empty()) {
        let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
        query.push((
            decode(&name.replace('+', " "))?,
            decode(&value.replace('+', " "))?,
        ));
    }
    Ok((path, query))
}

/// Parses the head of the request.
fn parse_head(head: &str) -> Result<Request, ReadFailure> {
    let malformed = |text: &str| ReadFailure::Malformed(text.to_owned());
    let mut lines = head.split("\r\n");
    let first = lines
        .next()
        .ok_or_else(|| malformed("the request is empty"))?;
    let mut parts = first.split(' ');
    let (Some(method), Some(target), Some(version), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(malformed("the request line is not `METHOD TARGET VERSION`"));
    };
    if !is_token(method) || !method.bytes().all(|byte| byte.is_ascii_uppercase()) {
        return Err(malformed("the method is not a token of capital letters"));
    }
    if version != "HTTP/1.1" && version != "HTTP/1.0" {
        return Err(malformed("only HTTP/1.0 and HTTP/1.1 are served"));
    }
    let (path, query) = split_target(target)?;
    let mut headers = Vec::new();
    for line in lines {
        if headers.len() >= MAX_HEADERS {
            return Err(ReadFailure::HeadTooLarge);
        }
        let Some((name, value)) = line.split_once(':') else {
            return Err(malformed("a header line has no colon"));
        };
        if !is_token(name) {
            return Err(malformed("a header name is not a token"));
        }
        if !is_header_value(value) {
            return Err(malformed("a header value holds a control character"));
        }
        headers.push((name.to_ascii_lowercase(), value.trim().to_owned()));
    }
    Ok(Request {
        method: method.to_owned(),
        target: target.to_owned(),
        path,
        query,
        version: version.to_owned(),
        headers,
        body: Vec::new(),
    })
}

/// Returns the content length of the request.
fn content_length(request: &Request) -> Result<Option<usize>, ReadFailure> {
    let mut found: Option<usize> = None;
    for (_, value) in request
        .headers
        .iter()
        .filter(|(name, _)| name == "content-length")
    {
        if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(ReadFailure::Malformed(
                "Content-Length is not a number".to_owned(),
            ));
        }
        let number: usize = value.parse().map_err(|_| ReadFailure::BodyTooLarge)?;
        if found.is_some_and(|known| known != number) {
            return Err(ReadFailure::Malformed(
                "Content-Length is given twice with different values".to_owned(),
            ));
        }
        found = Some(number);
    }
    Ok(found)
}

/// Reads the chunked body within the size limit.
fn read_chunked<R: Read>(
    reader: &mut Buffered<'_, R>,
    max_body: usize,
) -> Result<Vec<u8>, ReadFailure> {
    let mut body = Vec::new();
    loop {
        let line = reader.line(MAX_CHUNK_LINE)?;
        let text = String::from_utf8_lossy(&line);
        let size_text = text.split(';').next().unwrap_or_default().trim();
        if size_text.is_empty() || !size_text.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(ReadFailure::Malformed(
                "a chunk size is not hexadecimal".to_owned(),
            ));
        }
        let size = usize::from_str_radix(size_text, 16).map_err(|_| ReadFailure::BodyTooLarge)?;
        if size == 0 {
            loop {
                if reader.line(MAX_HEAD_BYTES)?.is_empty() {
                    return Ok(body);
                }
            }
        }
        if body.len().saturating_add(size) > max_body {
            return Err(ReadFailure::BodyTooLarge);
        }
        reader.take(size, &mut body)?;
        if !reader.line(2)?.is_empty() {
            return Err(ReadFailure::Malformed(
                "a chunk is not followed by a line break".to_owned(),
            ));
        }
    }
}

/// Reads one request from `reader`; the body is limited to `max_body` bytes.
pub(crate) fn read_request<R: Read>(
    reader: &mut R,
    max_body: usize,
) -> Result<Request, ReadFailure> {
    let mut buffer: Vec<u8> = Vec::with_capacity(2048);
    let mut chunk = [0_u8; 4096];
    let head_end = loop {
        if let Some(position) = find(&buffer, b"\r\n\r\n") {
            break position;
        }
        if buffer.len() > MAX_HEAD_BYTES {
            return Err(ReadFailure::HeadTooLarge);
        }
        match reader.read(&mut chunk) {
            Ok(0) => {
                return Err(if buffer.is_empty() {
                    ReadFailure::Closed
                } else {
                    ReadFailure::Malformed("the connection closed inside the head".to_owned())
                });
            }
            Ok(count) => buffer.extend_from_slice(chunk.get(..count).unwrap_or_default()),
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) => return Err(io_failure(&error)),
        }
    };
    if head_end > MAX_HEAD_BYTES {
        return Err(ReadFailure::HeadTooLarge);
    }
    let head = std::str::from_utf8(buffer.get(..head_end).unwrap_or_default())
        .map_err(|_| ReadFailure::Malformed("the head is not UTF-8".to_owned()))?;
    let mut request = parse_head(head)?;
    let rest = buffer.get(head_end + 4..).unwrap_or_default().to_vec();
    let chunked = request
        .headers
        .iter()
        .any(|(name, value)| name == "transfer-encoding" && value.eq_ignore_ascii_case("chunked"));
    let has_transfer_encoding = request
        .headers
        .iter()
        .any(|(name, _)| name == "transfer-encoding");
    let length = content_length(&request)?;
    if has_transfer_encoding && (!chunked || length.is_some()) {
        return Err(ReadFailure::Malformed(
            "Transfer-Encoding is not `chunked` alone".to_owned(),
        ));
    }
    let mut buffered = Buffered {
        pending: rest,
        position: 0,
        reader,
    };
    if chunked {
        request.body = read_chunked(&mut buffered, max_body)?;
    } else if let Some(length) = length {
        if length > max_body {
            return Err(ReadFailure::BodyTooLarge);
        }
        let mut body = Vec::with_capacity(length);
        buffered.take(length, &mut body)?;
        request.body = body;
    }
    Ok(request)
}

/// Body of a response.
#[derive(Debug)]
pub(crate) enum Body {
    /// Bytes in memory.
    Bytes(Vec<u8>),
    /// A file that is copied to the connection.
    File {
        /// The open file.
        file: File,
        /// Its length in bytes, as read when it was opened.
        length: u64,
    },
}

impl Body {
    /// Length in bytes.
    pub(crate) fn len(&self) -> u64 {
        match self {
            Self::Bytes(bytes) => u64::try_from(bytes.len()).unwrap_or(u64::MAX),
            Self::File { length, .. } => *length,
        }
    }
}

/// A response to write.
#[derive(Debug)]
pub(crate) struct Response {
    /// Status code.
    pub(crate) status: u16,
    /// Headers other than the framing headers.
    pub(crate) headers: Vec<(String, String)>,
    /// Body.
    pub(crate) body: Body,
}

impl Response {
    /// A response without a body.
    pub(crate) fn empty(status: u16) -> Self {
        Self {
            status,
            headers: Vec::new(),
            body: Body::Bytes(Vec::new()),
        }
    }

    /// A response with a plain text body.
    pub(crate) fn text(status: u16, text: impl Into<String>) -> Self {
        let mut response = Self::empty(status);
        response.body = Body::Bytes(text.into().into_bytes());
        response.set_header("Content-Type", "text/plain; charset=utf-8");
        response
    }

    /// A response with a JSON body.
    #[allow(
        dead_code,
        reason = "kept for the platform backends and the next stages of this module"
    )]
    /// Builds the JSON response with the status.
    pub(crate) fn json(status: u16, value: &serde_json::Value) -> Self {
        let mut response = Self::empty(status);
        response.body = Body::Bytes(serde_json::to_vec(value).unwrap_or_else(|_| b"null".to_vec()));
        response.set_header("Content-Type", "application/json");
        response
    }

    /// Sets a header, replacing one of the same name; a name or a value that
    /// is not valid in a header is dropped. Returns whether it was kept.
    pub(crate) fn set_header(&mut self, name: &str, value: &str) -> bool {
        if !is_token(name) || !is_header_value(value) {
            return false;
        }
        self.headers
            .retain(|(known, _)| !known.eq_ignore_ascii_case(name));
        self.headers
            .push((name.to_owned(), value.trim().to_owned()));
        true
    }

    /// Adds a header that the response does not have yet.
    pub(crate) fn default_header(&mut self, name: &str, value: &str) {
        if !self
            .headers
            .iter()
            .any(|(known, _)| known.eq_ignore_ascii_case(name))
        {
            self.set_header(name, value);
        }
    }

    /// The bytes of the body, when it is in memory.
    #[cfg(test)]
    pub(crate) fn bytes(&self) -> &[u8] {
        match &self.body {
            Body::Bytes(bytes) => bytes,
            Body::File { .. } => &[],
        }
    }
}

/// Reason phrase of a status code.
pub(crate) fn reason(status: u16) -> &'static str {
    match status {
        101 => "Switching Protocols",
        200 => "OK",
        201 => "Created",
        202 => "Accepted",
        204 => "No Content",
        301 => "Moved Permanently",
        302 => "Found",
        303 => "See Other",
        304 => "Not Modified",
        307 => "Temporary Redirect",
        308 => "Permanent Redirect",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        408 => "Request Timeout",
        409 => "Conflict",
        410 => "Gone",
        413 => "Content Too Large",
        415 => "Unsupported Media Type",
        422 => "Unprocessable Content",
        426 => "Upgrade Required",
        429 => "Too Many Requests",
        431 => "Request Header Fields Too Large",
        500 => "Internal Server Error",
        501 => "Not Implemented",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        504 => "Gateway Timeout",
        _ => "Status",
    }
}

/// Whether a response of `status` has a body.
fn has_body(status: u16) -> bool {
    status >= 200 && status != 204 && status != 304
}

/// Writes a response and returns the number of bytes written. `head_only`
/// leaves the body out and keeps its length, as the answer to `HEAD` does.
pub(crate) fn write_response<W: Write>(
    writer: &mut W,
    response: &mut Response,
    head_only: bool,
) -> std::io::Result<u64> {
    let mut head = format!(
        "HTTP/1.1 {} {}\r\n",
        response.status,
        reason(response.status)
    );
    for (name, value) in &response.headers {
        let lower = name.to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "content-length" | "transfer-encoding" | "connection"
        ) {
            continue;
        }
        head.push_str(name);
        head.push_str(": ");
        head.push_str(value);
        head.push_str("\r\n");
    }
    if has_body(response.status) {
        head.push_str(&format!("Content-Length: {}\r\n", response.body.len()));
    }
    head.push_str("Connection: close\r\n\r\n");
    writer.write_all(head.as_bytes())?;
    let mut written = u64::try_from(head.len()).unwrap_or(u64::MAX);
    if !head_only && has_body(response.status) {
        match &mut response.body {
            Body::Bytes(bytes) => {
                writer.write_all(bytes)?;
                written += u64::try_from(bytes.len()).unwrap_or(u64::MAX);
            }
            Body::File { file, length } => {
                let copied = std::io::copy(&mut file.take(*length), writer)?;
                if copied != *length {
                    return Err(std::io::Error::new(
                        ErrorKind::UnexpectedEof,
                        "the file is shorter than it was when it was opened",
                    ));
                }
                written += copied;
            }
        }
    }
    writer.flush()?;
    Ok(written)
}

/// Content type of a file by its extension.
pub(crate) fn content_type(path: &std::path::Path) -> &'static str {
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    match extension.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" | "map" => "application/json",
        "txt" | "log" | "md" => "text/plain; charset=utf-8",
        "csv" => "text/csv; charset=utf-8",
        "xml" => "application/xml",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "wasm" => "application/wasm",
        "pdf" => "application/pdf",
        "zip" => "application/zip",
        "gz" => "application/gzip",
        _ => "application/octet-stream",
    }
}

/// Limit of the requests of one remote address in a window of time.
#[derive(Debug)]
pub(crate) struct RateLimiter {
    limit: usize,
    window: Duration,
    hits: HashMap<IpAddr, Vec<Instant>>,
}

impl RateLimiter {
    /// A limiter that lets `limit` requests of an address through in `window`;
    /// a limit of 0 lets everything through.
    pub(crate) fn new(limit: usize, window: Duration) -> Self {
        Self {
            limit,
            window,
            hits: HashMap::new(),
        }
    }

    /// Counts a request of `address` at `now`; `Err` holds the time after
    /// which the request would be let through.
    pub(crate) fn allow(&mut self, address: IpAddr, now: Instant) -> Result<(), Duration> {
        if self.limit == 0 {
            return Ok(());
        }
        let window = self.window;
        if self.hits.len() >= MAX_TRACKED_ADDRESSES {
            self.hits.retain(|_, times| {
                times.retain(|time| now.saturating_duration_since(*time) < window);
                !times.is_empty()
            });
        }
        let times = self.hits.entry(address).or_default();
        times.retain(|time| now.saturating_duration_since(*time) < window);
        if times.len() >= self.limit {
            let oldest = times.first().copied().unwrap_or(now);
            return Err(window.saturating_sub(now.saturating_duration_since(oldest)));
        }
        times.push(now);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads the request from the bytes for the tests.
    fn read(text: &[u8], max_body: usize) -> Result<Request, ReadFailure> {
        let mut input = text;
        read_request(&mut input, max_body)
    }

    /// Writes the response and returns the text and the body length.
    fn written(mut response: Response, head_only: bool) -> (String, u64) {
        let mut out = Vec::new();
        let count = write_response(&mut out, &mut response, head_only).unwrap();
        (String::from_utf8(out).unwrap(), count)
    }

    /// Covers the case: a request is read with its query and headers.
    #[test]
    fn a_request_is_read_with_its_query_and_headers() {
        let request = read(
            b"GET /a%20b/c?x=1&y=two+words&z HTTP/1.1\r\nHost: example\r\nX-Token: abc\r\n\r\n",
            100,
        )
        .unwrap();
        assert_eq!(request.method, "GET");
        assert_eq!(request.path, "/a b/c");
        assert_eq!(
            request.query,
            [
                ("x".to_owned(), "1".to_owned()),
                ("y".to_owned(), "two words".to_owned()),
                ("z".to_owned(), String::new())
            ]
        );
        assert_eq!(request.header("x-token"), Some("abc"));
        assert!(request.body.is_empty());
    }

    /// Covers the case: a body is read by length and limited.
    #[test]
    fn a_body_is_read_by_length_and_limited() {
        let request = read(b"POST /p HTTP/1.1\r\nContent-Length: 5\r\n\r\nhello", 10).unwrap();
        assert_eq!(request.body, b"hello");
        assert_eq!(
            read(b"POST /p HTTP/1.1\r\nContent-Length: 50\r\n\r\nx", 10),
            Err(ReadFailure::BodyTooLarge)
        );
        assert!(matches!(
            read(b"POST /p HTTP/1.1\r\nContent-Length: 5\r\n\r\nhi", 10),
            Err(ReadFailure::Malformed(_))
        ));
    }

    /// Covers the case: a chunked body is decoded and limited.
    #[test]
    fn a_chunked_body_is_decoded_and_limited() {
        let text = b"POST /p HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n6;ext=1\r\n world\r\n0\r\nTrailer: x\r\n\r\n";
        assert_eq!(read(text, 100).unwrap().body, b"hello world");
        assert_eq!(read(text, 8), Err(ReadFailure::BodyTooLarge));
        assert!(matches!(
            read(
                b"POST /p HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\nzz\r\n",
                8
            ),
            Err(ReadFailure::Malformed(_))
        ));
    }

    /// Covers the case: requests that could be smuggled are refused.
    #[test]
    fn requests_that_could_be_smuggled_are_refused() {
        for text in [
            &b"POST /p HTTP/1.1\r\nContent-Length: 1\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n"[..],
            b"POST /p HTTP/1.1\r\nTransfer-Encoding: gzip\r\n\r\n",
            b"POST /p HTTP/1.1\r\nContent-Length: 1\r\nContent-Length: 2\r\n\r\nab",
            b"POST /p HTTP/1.1\r\nContent-Length: +1\r\n\r\na",
        ] {
            assert!(
                matches!(read(text, 100), Err(ReadFailure::Malformed(_))),
                "{}",
                String::from_utf8_lossy(text)
            );
        }
    }

    /// Covers the case: a bad head is refused.
    #[test]
    fn a_bad_head_is_refused() {
        for text in [
            &b"get / HTTP/1.1\r\n\r\n"[..],
            b"GET / HTTP/2\r\n\r\n",
            b"GET http://x/ HTTP/1.1\r\n\r\n",
            b"GET /\x00 HTTP/1.1\r\n\r\n",
            b"GET / HTTP/1.1\r\nNoColon\r\n\r\n",
            b"GET / HTTP/1.1\r\nBad Name: x\r\n\r\n",
            b"GET /%ff HTTP/1.1\r\n\r\n",
        ] {
            assert!(
                matches!(read(text, 100), Err(ReadFailure::Malformed(_))),
                "{}",
                String::from_utf8_lossy(text)
            );
        }
        assert_eq!(read(b"", 10), Err(ReadFailure::Closed));
    }

    /// Covers the case: a head that is too large is refused.
    #[test]
    fn a_head_that_is_too_large_is_refused() {
        let mut text = b"GET / HTTP/1.1\r\n".to_vec();
        text.extend(std::iter::repeat_n(b'a', MAX_HEAD_BYTES + 10));
        assert_eq!(read(&text, 10), Err(ReadFailure::HeadTooLarge));
        let mut many = b"GET / HTTP/1.1\r\n".to_vec();
        for index in 0..=MAX_HEADERS {
            many.extend_from_slice(format!("X-{index}: v\r\n").as_bytes());
        }
        many.extend_from_slice(b"\r\n");
        assert_eq!(read(&many, 10), Err(ReadFailure::HeadTooLarge));
    }

    /// Covers the case: failures have the status that answers them.
    #[test]
    fn failures_have_the_status_that_answers_them() {
        assert_eq!(ReadFailure::Closed.status(), None);
        assert_eq!(ReadFailure::Timeout.status(), Some(408));
        assert_eq!(ReadFailure::HeadTooLarge.status(), Some(431));
        assert_eq!(ReadFailure::BodyTooLarge.status(), Some(413));
        assert_eq!(ReadFailure::Malformed(String::new()).status(), Some(400));
    }

    /// Covers the case: a response is written with the framing headers of the writer.
    #[test]
    fn a_response_is_written_with_the_framing_headers_of_the_writer() {
        let mut response = Response::text(200, "hi");
        assert!(response.set_header("X-One", "1"));
        assert!(response.set_header("Content-Length", "99"));
        assert!(!response.set_header("Bad\r\nName", "x"));
        assert!(!response.set_header("X-Two", "a\r\nInjected: b"));
        let (text, count) = written(response, false);
        assert_eq!(count, u64::try_from(text.len()).unwrap());
        assert!(text.starts_with("HTTP/1.1 200 OK\r\n"));
        assert!(text.contains("X-One: 1\r\n"));
        assert!(text.contains("Content-Length: 2\r\n"));
        assert!(!text.contains("99"));
        assert!(!text.contains("Injected"));
        assert!(text.ends_with("Connection: close\r\n\r\nhi"));
    }

    /// Covers the case: a head response keeps the length and leaves the body out.
    #[test]
    fn a_head_response_keeps_the_length_and_leaves_the_body_out() {
        let (text, _) = written(Response::text(200, "hello"), true);
        assert!(text.contains("Content-Length: 5\r\n"));
        assert!(text.ends_with("\r\n\r\n"));
        let (empty, _) = written(Response::empty(204), false);
        assert!(!empty.contains("Content-Length"));
        let (not_modified, _) = written(Response::empty(304), false);
        assert!(!not_modified.contains("Content-Length"));
    }

    /// Covers the case: a file body is copied with its length.
    #[test]
    fn a_file_body_is_copied_with_its_length() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        std::fs::write(&path, b"file content").unwrap();
        let mut response = Response::empty(200);
        response.body = Body::File {
            file: File::open(&path).unwrap(),
            length: 12,
        };
        let (text, _) = written(response, false);
        assert!(text.contains("Content-Length: 12\r\n"));
        assert!(text.ends_with("\r\n\r\nfile content"));
        let mut longer = Response::empty(200);
        longer.body = Body::File {
            file: File::open(&path).unwrap(),
            length: 50,
        };
        let mut out = Vec::new();
        assert!(write_response(&mut out, &mut longer, false).is_err());
    }

    /// Covers the case: a default header does not replace a header of the response.
    #[test]
    fn a_default_header_does_not_replace_a_header_of_the_response() {
        let mut response = Response::empty(200);
        response.set_header("X-Frame-Options", "SAMEORIGIN");
        response.default_header("x-frame-options", "DENY");
        response.default_header("X-Other", "1");
        assert_eq!(
            response.headers,
            [
                ("X-Frame-Options".to_owned(), "SAMEORIGIN".to_owned()),
                ("X-Other".to_owned(), "1".to_owned())
            ]
        );
        assert_eq!(
            Response::json(200, &serde_json::json!({"a": 1})).bytes(),
            b"{\"a\":1}"
        );
    }

    /// Covers the case: the connection header is matched by token.
    #[test]
    fn the_connection_header_is_matched_by_token() {
        let request = read(
            b"GET / HTTP/1.1\r\nConnection: keep-alive, Upgrade\r\nUpgrade: websocket\r\n\r\n",
            0,
        )
        .unwrap();
        assert!(request.header_has_token("connection", "upgrade"));
        assert!(!request.header_has_token("connection", "close"));
    }

    /// Covers the case: content types follow the extension.
    #[test]
    fn content_types_follow_the_extension() {
        let kind = |name: &str| content_type(std::path::Path::new(name));
        assert_eq!(kind("a.HTML"), "text/html; charset=utf-8");
        assert_eq!(kind("a.json"), "application/json");
        assert_eq!(kind("a.unknown"), "application/octet-stream");
        assert_eq!(kind("noextension"), "application/octet-stream");
    }

    /// Covers the case: the rate limiter counts per address and per window.
    #[test]
    fn the_rate_limiter_counts_per_address_and_per_window() {
        let mut limiter = RateLimiter::new(2, Duration::from_secs(10));
        let first: IpAddr = "203.0.113.1".parse().unwrap();
        let second: IpAddr = "203.0.113.2".parse().unwrap();
        let start = Instant::now();
        assert!(limiter.allow(first, start).is_ok());
        assert!(limiter.allow(first, start + Duration::from_secs(1)).is_ok());
        let wait = limiter
            .allow(first, start + Duration::from_secs(2))
            .unwrap_err();
        assert_eq!(wait, Duration::from_secs(8));
        assert!(
            limiter
                .allow(second, start + Duration::from_secs(2))
                .is_ok()
        );
        assert!(
            limiter
                .allow(first, start + Duration::from_secs(11))
                .is_ok()
        );
        let mut unlimited = RateLimiter::new(0, Duration::from_secs(1));
        for _ in 0..100 {
            assert!(unlimited.allow(first, start).is_ok());
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
