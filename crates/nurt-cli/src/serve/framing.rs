// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cli::serve::framing
// Responsibility:   Delimiting of messages on the byte streams of the server.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-27
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Delimiting of messages on the byte streams of the server.

use std::io::{self, BufRead, Read, Write};

/// Longest header line of the `Content-Length` framing, in bytes.
const MAX_HEADER_LINE: usize = 1024;
/// Header carrying the length of the body, compared without regard to case.
const CONTENT_LENGTH: &str = "Content-Length";

/// How messages are delimited on the input and output streams.
///
/// # Examples
///
/// ```
/// use nurt_cli::serve::Framing;
///
/// assert_eq!(Framing::default(), Framing::Ndjson);
/// assert_eq!(Framing::from_name("content-length"), Some(Framing::ContentLength));
/// assert_eq!(Framing::ContentLength.name(), "content-length");
/// assert_eq!(Framing::from_name("xml"), None);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum Framing {
    /// One message per line, terminated by a line feed (newline-delimited
    /// JSON). A carriage return before the line feed and empty lines are
    /// ignored.
    #[default]
    Ndjson,
    /// Header lines terminated by an empty line, then a body of exactly
    /// `Content-Length` bytes. Lines end with a carriage return and a line
    /// feed.
    ContentLength,
}

impl Framing {
    /// Every framing.
    pub const ALL: &'static [Self] = &[Self::Ndjson, Self::ContentLength];

    /// Name of the framing as given to `nurt serve --framing`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Ndjson => "ndjson",
            Self::ContentLength => "content-length",
        }
    }

    /// Framing with the name `name`.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|framing| framing.name() == name)
    }
}

/// One unit read from the input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Frame {
    /// The bytes of one message.
    Message(Vec<u8>),
    /// A message longer than the limit; its bytes were skipped.
    TooLarge,
    /// Framing that cannot be read, with the reason.
    Malformed(String),
    /// The end of the input.
    End,
}

/// Reads the next frame; messages longer than `max_bytes` are skipped and
/// reported as [`Frame::TooLarge`].
pub(crate) fn read_frame(
    input: &mut impl BufRead,
    framing: Framing,
    max_bytes: usize,
) -> io::Result<Frame> {
    match framing {
        Framing::Ndjson => read_line_frame(input, max_bytes),
        Framing::ContentLength => read_content_frame(input, max_bytes),
    }
}

/// Writes one message and flushes the output.
pub(crate) fn write_frame(
    output: &mut impl Write,
    framing: Framing,
    body: &[u8],
) -> io::Result<()> {
    match framing {
        Framing::Ndjson => {
            output.write_all(body)?;
            output.write_all(b"\n")?;
        }
        Framing::ContentLength => {
            write!(output, "{CONTENT_LENGTH}: {}\r\n\r\n", body.len())?;
            output.write_all(body)?;
        }
    }
    output.flush()
}

/// Reads a frame that ends with a line end.
fn read_line_frame(input: &mut impl BufRead, max_bytes: usize) -> io::Result<Frame> {
    // The line may carry a carriage return and a line feed after the message.
    let limit = u64::try_from(max_bytes)
        .unwrap_or(u64::MAX)
        .saturating_add(2);
    loop {
        let mut line = Vec::new();
        let read = input.by_ref().take(limit).read_until(b'\n', &mut line)?;
        if read == 0 {
            return Ok(Frame::End);
        }
        if line.last() != Some(&b'\n') && u64::try_from(line.len()).unwrap_or(u64::MAX) == limit {
            input.skip_until(b'\n')?;
            return Ok(Frame::TooLarge);
        }
        trim_line_end(&mut line);
        if line.len() > max_bytes {
            return Ok(Frame::TooLarge);
        }
        if !line.iter().all(u8::is_ascii_whitespace) {
            return Ok(Frame::Message(line));
        }
    }
}

/// Header block of one message.
enum Headers {
    /// The input ended before the block was complete.
    End,
    /// The block with the declared length or the reason it is unusable.
    Read(Result<usize, String>),
}

/// Reads a frame with the content length header.
fn read_content_frame(input: &mut impl BufRead, max_bytes: usize) -> io::Result<Frame> {
    let length = match read_headers(input)? {
        Headers::End => return Ok(Frame::End),
        Headers::Read(Err(problem)) => return Ok(Frame::Malformed(problem)),
        Headers::Read(Ok(length)) => length,
    };
    if length > max_bytes {
        let skipped = io::copy(
            &mut input
                .by_ref()
                .take(u64::try_from(length).unwrap_or(u64::MAX)),
            &mut io::sink(),
        )?;
        return Ok(
            if usize::try_from(skipped).is_ok_and(|skipped| skipped == length) {
                Frame::TooLarge
            } else {
                Frame::End
            },
        );
    }
    let mut body = vec![0; length];
    match input.read_exact(&mut body) {
        Ok(()) => Ok(Frame::Message(body)),
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => Ok(Frame::End),
        Err(error) => Err(error),
    }
}

/// Reads the headers of the frame.
fn read_headers(input: &mut impl BufRead) -> io::Result<Headers> {
    let mut length = None;
    let mut problem = None;
    let mut started = false;
    loop {
        let mut line = Vec::new();
        let read = input
            .by_ref()
            .take(MAX_HEADER_LINE as u64)
            .read_until(b'\n', &mut line)?;
        if read == 0 {
            return Ok(Headers::End);
        }
        if line.last() != Some(&b'\n') {
            if read < MAX_HEADER_LINE {
                return Ok(Headers::End);
            }
            input.skip_until(b'\n')?;
            problem = Some(format!(
                "a header line is longer than {MAX_HEADER_LINE} bytes"
            ));
            started = true;
            continue;
        }
        trim_line_end(&mut line);
        if line.is_empty() {
            if started {
                break;
            }
            continue;
        }
        started = true;
        match header_length(&line) {
            Ok(Some(value)) => length = Some(value),
            Ok(None) => {}
            Err(reason) => problem = Some(reason),
        }
    }
    let result = match (problem, length) {
        (Some(problem), _) => Err(problem),
        (None, Some(length)) => Ok(length),
        (None, None) => Err(format!("the header `{CONTENT_LENGTH}` is missing")),
    };
    Ok(Headers::Read(result))
}

/// Value of a `Content-Length` header line; `None` for other headers.
fn header_length(line: &[u8]) -> Result<Option<usize>, String> {
    let text = std::str::from_utf8(line).map_err(|_| "a header line is not UTF-8".to_owned())?;
    let (name, value) = text
        .split_once(':')
        .ok_or_else(|| format!("the header line `{text}` has no `:`"))?;
    if !name.trim().eq_ignore_ascii_case(CONTENT_LENGTH) {
        return Ok(None);
    }
    value.trim().parse().map(Some).map_err(|_| {
        format!(
            "`{CONTENT_LENGTH}` must be a number of bytes; given `{}`",
            value.trim()
        )
    })
}

/// Removes the line end from the line.
fn trim_line_end(line: &mut Vec<u8>) {
    if line.last() == Some(&b'\n') {
        line.pop();
    }
    if line.last() == Some(&b'\r') {
        line.pop();
    }
}

#[cfg(test)]
#[path = "tests/framing.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
