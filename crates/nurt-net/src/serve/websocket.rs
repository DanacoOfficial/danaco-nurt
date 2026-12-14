// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-net::serve::websocket
// Responsibility:   WebSocket (RFC 6455): handshake keys, frames, fragmentation, ping and close, for the server and the client.
// Dependencies:     base64, getrandom, sha1
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! WebSocket (RFC 6455): handshake keys, frames, fragmentation, ping and
//! close, for the server and the client.
//!
//! [`WsConnection`] owns a stream whose read timeout is a short slice: a
//! receive that finds no byte within a slice returns [`Incoming::Idle`], so
//! that the caller can look at its deadline and at cancellation. Once the
//! first byte of a frame has arrived the rest of the frame must follow within
//! [`FRAME_TIMEOUT`].

use std::io::{ErrorKind, Read, Write};
use std::time::{Duration, Instant};

use base64::Engine as _;
use sha1::{Digest, Sha1};

use super::http_wire::Request;

/// Constant that the accept key of the handshake is built with.
const HANDSHAKE_GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";

/// Time in which the rest of a frame must arrive once its first byte has.
pub(crate) const FRAME_TIMEOUT: Duration = Duration::from_secs(30);

/// Longest reason in a close frame, in bytes (the payload is 125 at most).
const MAX_CLOSE_REASON: usize = 123;

const OP_CONTINUATION: u8 = 0x0;
const OP_TEXT: u8 = 0x1;
const OP_BINARY: u8 = 0x2;
const OP_CLOSE: u8 = 0x8;
const OP_PING: u8 = 0x9;
const OP_PONG: u8 = 0xA;

/// Value of `Sec-WebSocket-Accept` for the key of the client.
pub(crate) fn accept_key(client_key: &str) -> String {
    let mut hasher = Sha1::new();
    hasher.update(client_key.as_bytes());
    hasher.update(HANDSHAKE_GUID.as_bytes());
    base64::engine::general_purpose::STANDARD.encode(hasher.finalize().as_slice())
}

/// A new key for the handshake of a client: 16 random bytes in base64.
pub(crate) fn new_client_key() -> Result<String, WsError> {
    let mut bytes = [0_u8; 16];
    getrandom::fill(&mut bytes).map_err(|error| WsError::Io(error.to_string()))?;
    Ok(base64::engine::general_purpose::STANDARD.encode(bytes))
}

/// Whether the request asks to be upgraded to a WebSocket.
pub(crate) fn is_upgrade(request: &Request) -> bool {
    request.header_has_token("connection", "upgrade")
        && request.header_has_token("upgrade", "websocket")
}

/// Checks the handshake of a request and returns the value of
/// `Sec-WebSocket-Accept`, or the status and the reason of the refusal.
pub(crate) fn validate_upgrade(request: &Request) -> Result<String, (u16, &'static str)> {
    if request.method != "GET" || request.version != "HTTP/1.1" {
        return Err((400, "a WebSocket handshake is a GET request of HTTP/1.1"));
    }
    if request.header("sec-websocket-version") != Some("13") {
        return Err((426, "only WebSocket version 13 is served"));
    }
    let Some(key) = request.header("sec-websocket-key") else {
        return Err((400, "the handshake has no Sec-WebSocket-Key"));
    };
    let decoded = base64::engine::general_purpose::STANDARD.decode(key.trim());
    if decoded.map(|bytes| bytes.len()).ok() != Some(16) {
        return Err((400, "Sec-WebSocket-Key is not 16 bytes in base64"));
    }
    Ok(accept_key(key.trim()))
}

/// Writes the answer that accepts the handshake.
pub(crate) fn write_upgrade_response<W: Write>(
    writer: &mut W,
    accept: &str,
) -> std::io::Result<()> {
    let text = format!(
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n"
    );
    writer.write_all(text.as_bytes())?;
    writer.flush()
}

/// Why a WebSocket operation failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum WsError {
    /// The peer closed the connection.
    Closed,
    /// The rest of a frame did not arrive in time.
    Timeout,
    /// A message is larger than the limit.
    TooLarge,
    /// The peer broke the protocol; the text names how.
    Protocol(String),
    /// A text message is not UTF-8.
    NotUtf8,
    /// The connection failed.
    Io(String),
}

impl WsError {
    /// Code of the close frame that answers the failure.
    pub(crate) fn close_code(&self) -> u16 {
        match self {
            Self::TooLarge => 1009,
            Self::NotUtf8 => 1007,
            Self::Protocol(_) => 1002,
            Self::Closed | Self::Timeout | Self::Io(_) => 1011,
        }
    }
}

impl std::fmt::Display for WsError {
    /// Formats the websocket error as text.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Closed => f.write_str("the peer closed the connection"),
            Self::Timeout => f.write_str("the rest of a frame did not arrive in time"),
            Self::TooLarge => f.write_str("a message is larger than the limit"),
            Self::Protocol(text) => write!(f, "protocol error: {text}"),
            Self::NotUtf8 => f.write_str("a text message is not UTF-8"),
            Self::Io(text) => f.write_str(text),
        }
    }
}

/// Classifies the input and output error as a websocket error.
fn classify(error: &std::io::Error) -> WsError {
    match error.kind() {
        ErrorKind::UnexpectedEof
        | ErrorKind::ConnectionReset
        | ErrorKind::ConnectionAborted
        | ErrorKind::BrokenPipe => WsError::Closed,
        _ => WsError::Io(error.to_string()),
    }
}

/// What a receive returned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Incoming {
    /// A complete text message.
    Text(String),
    /// A complete binary message.
    Binary(Vec<u8>),
    /// The peer closed the connection, with its code and reason.
    Close(Option<u16>, String),
    /// Nothing arrived within the read timeout of the stream.
    Idle,
}

/// A stream that returns `prefix` before it reads `inner`: the bytes that
/// were read together with the head of the handshake.
#[allow(
    dead_code,
    reason = "kept for the platform backends and the next stages of this module"
)]
pub(crate) struct Prefixed<S> {
    prefix: Vec<u8>,
    position: usize,
    inner: S,
}

impl<S> Prefixed<S> {
    /// Wraps `inner` with the bytes that were read ahead.
    #[allow(
        dead_code,
        reason = "kept for the platform backends and the next stages of this module"
    )]
    /// Creates the stream that replays the prefix before the inner stream.
    pub(crate) fn new(prefix: Vec<u8>, inner: S) -> Self {
        Self {
            prefix,
            position: 0,
            inner,
        }
    }
}

impl<S: Read> Read for Prefixed<S> {
    /// Reads the prefix first and then the inner stream.
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.position < self.prefix.len() {
            let available = self.prefix.get(self.position..).unwrap_or_default();
            let count = available.len().min(buf.len());
            if let (Some(target), Some(source)) = (buf.get_mut(..count), available.get(..count)) {
                target.copy_from_slice(source);
            }
            self.position += count;
            return Ok(count);
        }
        self.inner.read(buf)
    }
}

impl<S: Write> Write for Prefixed<S> {
    /// Writes to the inner stream.
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.inner.write(buf)
    }

    /// Flushes the inner stream.
    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

/// A WebSocket connection after the handshake.
pub(crate) struct WsConnection<S> {
    stream: S,
    client: bool,
    max_message: usize,
    assembly: Option<(bool, Vec<u8>)>,
}

/// Reads the exact number of bytes and retries until the deadline.
fn read_exact_retry<R: Read>(
    reader: &mut R,
    buf: &mut [u8],
    deadline: Instant,
) -> Result<(), WsError> {
    let mut done = 0;
    while done < buf.len() {
        let Some(window) = buf.get_mut(done..) else {
            return Err(WsError::Closed);
        };
        match reader.read(window) {
            Ok(0) => return Err(WsError::Closed),
            Ok(count) => done += count,
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                if Instant::now() >= deadline {
                    return Err(WsError::Timeout);
                }
            }
            Err(error) => return Err(classify(&error)),
        }
    }
    Ok(())
}

/// Whether a close code may be sent or received.
fn valid_close_code(code: u16) -> bool {
    matches!(code, 1000..=1003 | 1007..=1011 | 3000..=4999)
}

impl<S: Read + Write> WsConnection<S> {
    /// A connection of the server (`client` false) or of the client, whose
    /// messages are limited to `max_message` bytes.
    pub(crate) fn new(stream: S, client: bool, max_message: usize) -> Self {
        Self {
            stream,
            client,
            max_message,
            assembly: None,
        }
    }

    /// Ends the connection and returns its stream.
    #[allow(
        dead_code,
        reason = "kept for the platform backends and the next stages of this module"
    )]
    /// Returns the underlying stream.
    pub(crate) fn into_inner(self) -> S {
        self.stream
    }

    /// The stream of the connection.
    #[cfg(test)]
    pub(crate) fn stream_mut(&mut self) -> &mut S {
        &mut self.stream
    }

    /// Receives the next message or close. Pings are answered and pongs are
    /// skipped inside the call.
    pub(crate) fn receive(&mut self) -> Result<Incoming, WsError> {
        loop {
            let mut first = [0_u8; 1];
            match self.stream.read(&mut first) {
                Ok(0) => return Err(WsError::Closed),
                Ok(_) => {}
                Err(error) if error.kind() == ErrorKind::Interrupted => continue,
                Err(error)
                    if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
                {
                    return Ok(Incoming::Idle);
                }
                Err(error) => return Err(classify(&error)),
            }
            let deadline = Instant::now() + FRAME_TIMEOUT;
            let mut second = [0_u8; 1];
            read_exact_retry(&mut self.stream, &mut second, deadline)?;
            let (fin, opcode, payload) = self.read_frame(first[0], second[0], deadline)?;
            match opcode {
                OP_PING => self.send_frame(OP_PONG, &payload)?,
                OP_PONG => {}
                OP_CLOSE => return Self::parse_close(&payload),
                OP_CONTINUATION => {
                    let Some((text, mut data)) = self.assembly.take() else {
                        return Err(WsError::Protocol(
                            "a continuation frame without a message".to_owned(),
                        ));
                    };
                    if data.len().saturating_add(payload.len()) > self.max_message {
                        return Err(WsError::TooLarge);
                    }
                    data.extend_from_slice(&payload);
                    if fin {
                        return Self::complete(text, data);
                    }
                    self.assembly = Some((text, data));
                }
                OP_TEXT | OP_BINARY => {
                    if self.assembly.is_some() {
                        return Err(WsError::Protocol(
                            "a new message starts inside a fragmented message".to_owned(),
                        ));
                    }
                    if fin {
                        return Self::complete(opcode == OP_TEXT, payload);
                    }
                    self.assembly = Some((opcode == OP_TEXT, payload));
                }
                _ => return Err(WsError::Protocol(format!("unknown opcode {opcode}"))),
            }
        }
    }

    /// Reads the frame that starts with the two bytes.
    fn read_frame(
        &mut self,
        first: u8,
        second: u8,
        deadline: Instant,
    ) -> Result<(bool, u8, Vec<u8>), WsError> {
        let fin = first & 0x80 != 0;
        let opcode = first & 0x0f;
        if first & 0x70 != 0 {
            return Err(WsError::Protocol("a reserved bit is set".to_owned()));
        }
        let masked = second & 0x80 != 0;
        if self.client && masked {
            return Err(WsError::Protocol(
                "a frame of the server is masked".to_owned(),
            ));
        }
        if !self.client && !masked {
            return Err(WsError::Protocol(
                "a frame of the client is not masked".to_owned(),
            ));
        }
        let length = match second & 0x7f {
            126 => {
                let mut bytes = [0_u8; 2];
                read_exact_retry(&mut self.stream, &mut bytes, deadline)?;
                u64::from(u16::from_be_bytes(bytes))
            }
            127 => {
                let mut bytes = [0_u8; 8];
                read_exact_retry(&mut self.stream, &mut bytes, deadline)?;
                let value = u64::from_be_bytes(bytes);
                if value >> 63 != 0 {
                    return Err(WsError::Protocol(
                        "a frame length has the top bit".to_owned(),
                    ));
                }
                value
            }
            short => u64::from(short),
        };
        if opcode >= OP_CLOSE {
            if !fin || length > 125 {
                return Err(WsError::Protocol(
                    "a control frame is fragmented or longer than 125 bytes".to_owned(),
                ));
            }
        } else if length > u64::try_from(self.max_message).unwrap_or(u64::MAX) {
            return Err(WsError::TooLarge);
        }
        let mut mask = [0_u8; 4];
        if masked {
            read_exact_retry(&mut self.stream, &mut mask, deadline)?;
        }
        let length = usize::try_from(length).map_err(|_| WsError::TooLarge)?;
        let mut payload = vec![0_u8; length];
        read_exact_retry(&mut self.stream, &mut payload, deadline)?;
        if masked {
            for (byte, key) in payload.iter_mut().zip(mask.iter().cycle()) {
                *byte ^= *key;
            }
        }
        Ok((fin, opcode, payload))
    }

    /// Completes the message from the collected data.
    fn complete(text: bool, data: Vec<u8>) -> Result<Incoming, WsError> {
        if text {
            String::from_utf8(data)
                .map(Incoming::Text)
                .map_err(|_| WsError::NotUtf8)
        } else {
            Ok(Incoming::Binary(data))
        }
    }

    /// Parses the payload of the close frame.
    fn parse_close(payload: &[u8]) -> Result<Incoming, WsError> {
        match payload {
            [] => Ok(Incoming::Close(None, String::new())),
            [_] => Err(WsError::Protocol("a close frame of one byte".to_owned())),
            [high, low, reason @ ..] => {
                let code = u16::from_be_bytes([*high, *low]);
                if !valid_close_code(code) {
                    return Err(WsError::Protocol(format!("close code {code} is not valid")));
                }
                let reason = String::from_utf8(reason.to_vec()).map_err(|_| WsError::NotUtf8)?;
                Ok(Incoming::Close(Some(code), reason))
            }
        }
    }

    /// Sends the frame with the opcode and the payload.
    fn send_frame(&mut self, opcode: u8, payload: &[u8]) -> Result<(), WsError> {
        let mut frame = Vec::with_capacity(payload.len() + 14);
        frame.push(0x80 | opcode);
        let mask_bit = if self.client { 0x80 } else { 0 };
        match payload.len() {
            0..=125 => frame.push(mask_bit | u8::try_from(payload.len()).unwrap_or(125)),
            126..=65_535 => {
                frame.push(mask_bit | 126);
                frame.extend_from_slice(
                    &u16::try_from(payload.len())
                        .unwrap_or(u16::MAX)
                        .to_be_bytes(),
                );
            }
            _ => {
                frame.push(mask_bit | 127);
                frame.extend_from_slice(
                    &u64::try_from(payload.len())
                        .unwrap_or(u64::MAX)
                        .to_be_bytes(),
                );
            }
        }
        if self.client {
            let mut mask = [0_u8; 4];
            getrandom::fill(&mut mask).map_err(|error| WsError::Io(error.to_string()))?;
            frame.extend_from_slice(&mask);
            frame.extend(
                payload
                    .iter()
                    .zip(mask.iter().cycle())
                    .map(|(byte, key)| byte ^ key),
            );
        } else {
            frame.extend_from_slice(payload);
        }
        self.stream
            .write_all(&frame)
            .and_then(|()| self.stream.flush())
            .map_err(|error| classify(&error))
    }

    /// Sends a text message.
    pub(crate) fn send_text(&mut self, text: &str) -> Result<(), WsError> {
        self.send_frame(OP_TEXT, text.as_bytes())
    }

    /// Sends a binary message.
    pub(crate) fn send_binary(&mut self, data: &[u8]) -> Result<(), WsError> {
        self.send_frame(OP_BINARY, data)
    }

    /// Sends a close frame; a reason longer than the frame allows is cut at a
    /// character boundary.
    pub(crate) fn send_close(&mut self, code: u16, reason: &str) -> Result<(), WsError> {
        let mut end = reason.len().min(MAX_CLOSE_REASON);
        while !reason.is_char_boundary(end) {
            end -= 1;
        }
        let mut payload = code.to_be_bytes().to_vec();
        payload.extend_from_slice(reason.as_bytes().get(..end).unwrap_or_default());
        self.send_frame(OP_CLOSE, &payload)
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    /// A stream that reads from one buffer and writes to another.
    struct Pipe {
        input: Cursor<Vec<u8>>,
        output: Vec<u8>,
    }

    impl Pipe {
        /// Creates the pipe with the input for the tests.
        fn new(input: Vec<u8>) -> Self {
            Self {
                input: Cursor::new(input),
                output: Vec::new(),
            }
        }
    }

    impl Read for Pipe {
        /// Reads from the input of the pipe.
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            self.input.read(buf)
        }
    }

    impl Write for Pipe {
        /// Writes to the output of the pipe.
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.output.write(buf)
        }

        /// Flushes the pipe without any effect.
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// Builds the masked frame for the tests.
    fn masked(opcode: u8, fin: bool, payload: &[u8]) -> Vec<u8> {
        let mask = [0x12, 0x34, 0x56, 0x78];
        let mut frame = vec![if fin { 0x80 } else { 0 } | opcode];
        match payload.len() {
            0..=125 => frame.push(0x80 | u8::try_from(payload.len()).unwrap()),
            126..=65_535 => {
                frame.push(0x80 | 126);
                frame.extend_from_slice(&u16::try_from(payload.len()).unwrap().to_be_bytes());
            }
            _ => {
                frame.push(0x80 | 127);
                frame.extend_from_slice(&u64::try_from(payload.len()).unwrap().to_be_bytes());
            }
        }
        frame.extend_from_slice(&mask);
        frame.extend(payload.iter().enumerate().map(|(i, b)| b ^ mask[i % 4]));
        frame
    }

    /// Builds the unmasked frame for the tests.
    fn unmasked(opcode: u8, payload: &[u8]) -> Vec<u8> {
        let mut frame = vec![0x80 | opcode, u8::try_from(payload.len()).unwrap()];
        frame.extend_from_slice(payload);
        frame
    }

    /// Builds the server connection over the pipe for the tests.
    fn server(input: Vec<u8>) -> WsConnection<Pipe> {
        WsConnection::new(Pipe::new(input), false, 1024)
    }

    /// Covers the case: the accept key is that of the standard.
    #[test]
    fn the_accept_key_is_that_of_the_standard() {
        assert_eq!(
            accept_key("dGhlIHNhbXBsZSBub25jZQ=="),
            "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
        );
    }

    /// Covers the case: a text message of a client is unmasked.
    #[test]
    fn a_text_message_of_a_client_is_unmasked() {
        let mut connection = server(masked(OP_TEXT, true, b"hello"));
        assert_eq!(connection.receive(), Ok(Incoming::Text("hello".to_owned())));
        assert_eq!(connection.receive(), Err(WsError::Closed));
    }

    /// Covers the case: a fragmented message is assembled and a ping between fragments is answered.
    #[test]
    fn a_fragmented_message_is_assembled_and_a_ping_between_fragments_is_answered() {
        let mut input = masked(OP_TEXT, false, b"he");
        input.extend(masked(OP_PING, true, b"p"));
        input.extend(masked(OP_CONTINUATION, false, b"ll"));
        input.extend(masked(OP_CONTINUATION, true, b"o"));
        let mut connection = server(input);
        assert_eq!(connection.receive(), Ok(Incoming::Text("hello".to_owned())));
        assert_eq!(connection.stream_mut().output, [0x80 | OP_PONG, 1, b'p']);
    }

    /// Covers the case: long payloads use the extended lengths.
    #[test]
    fn long_payloads_use_the_extended_lengths() {
        let payload = vec![b'a'; 300];
        let mut connection =
            WsConnection::new(Pipe::new(masked(OP_BINARY, true, &payload)), false, 1024);
        assert_eq!(connection.receive(), Ok(Incoming::Binary(payload.clone())));
        connection.send_binary(&payload).unwrap();
        let output = &connection.stream_mut().output;
        assert_eq!(&output[..4], &[0x80 | OP_BINARY, 126, 0x01, 0x2c]);
        assert_eq!(output.len(), 4 + 300);
    }

    /// Covers the case: a message above the limit is refused.
    #[test]
    fn a_message_above_the_limit_is_refused() {
        let mut connection =
            WsConnection::new(Pipe::new(masked(OP_BINARY, true, &[0; 20])), false, 10);
        assert_eq!(connection.receive(), Err(WsError::TooLarge));
        let mut input = masked(OP_TEXT, false, &[b'a'; 8]);
        input.extend(masked(OP_CONTINUATION, true, &[b'b'; 8]));
        let mut fragmented = WsConnection::new(Pipe::new(input), false, 10);
        assert_eq!(fragmented.receive(), Err(WsError::TooLarge));
    }

    /// Covers the case: protocol violations are refused with their close codes.
    #[test]
    fn protocol_violations_are_refused_with_their_close_codes() {
        let cases: Vec<(Vec<u8>, u16)> = vec![
            (unmasked(OP_TEXT, b"x"), 1002),
            (masked(OP_CONTINUATION, true, b"x"), 1002),
            (masked(OP_PING, false, b"x"), 1002),
            (masked(OP_PING, true, &[0; 126]), 1002),
            (masked(3, true, b"x"), 1002),
            (masked(OP_TEXT, true, &[0xff, 0xfe]), 1007),
            (masked(OP_CLOSE, true, &[0x03]), 1002),
            (masked(OP_CLOSE, true, &[0x03, 0xed]), 1002),
        ];
        for (input, code) in cases {
            let mut connection = server(input.clone());
            let error = connection.receive().unwrap_err();
            assert_eq!(error.close_code(), code, "{input:?}: {error}");
        }
        let mut reserved = masked(OP_TEXT, true, b"x");
        reserved[0] |= 0x40;
        assert!(matches!(
            server(reserved).receive(),
            Err(WsError::Protocol(_))
        ));
        let mut inside = masked(OP_TEXT, false, b"a");
        inside.extend(masked(OP_TEXT, true, b"b"));
        assert!(matches!(
            server(inside).receive(),
            Err(WsError::Protocol(_))
        ));
    }

    /// Covers the case: a close frame carries its code and reason.
    #[test]
    fn a_close_frame_carries_its_code_and_reason() {
        let mut payload = 1001_u16.to_be_bytes().to_vec();
        payload.extend_from_slice(b"bye");
        let mut connection = server(masked(OP_CLOSE, true, &payload));
        assert_eq!(
            connection.receive(),
            Ok(Incoming::Close(Some(1001), "bye".to_owned()))
        );
        assert_eq!(
            server(masked(OP_CLOSE, true, &[])).receive(),
            Ok(Incoming::Close(None, String::new()))
        );
    }

    /// Covers the case: a client masks what it sends and refuses masked frames.
    #[test]
    fn a_client_masks_what_it_sends_and_refuses_masked_frames() {
        let mut client = WsConnection::new(Pipe::new(unmasked(OP_TEXT, b"hi")), true, 1024);
        assert_eq!(client.receive(), Ok(Incoming::Text("hi".to_owned())));
        client.send_text("abc").unwrap();
        let output = client.stream_mut().output.clone();
        assert_eq!(output[0], 0x80 | OP_TEXT);
        assert_eq!(output[1], 0x80 | 3);
        let mask = [output[2], output[3], output[4], output[5]];
        let text: Vec<u8> = output[6..]
            .iter()
            .enumerate()
            .map(|(i, b)| b ^ mask[i % 4])
            .collect();
        assert_eq!(text, b"abc");
        let mut refused = WsConnection::new(Pipe::new(masked(OP_TEXT, true, b"x")), true, 1024);
        assert!(matches!(refused.receive(), Err(WsError::Protocol(_))));
    }

    /// Covers the case: a server frame is not masked and a long reason is cut.
    #[test]
    fn a_server_frame_is_not_masked_and_a_long_reason_is_cut() {
        let mut connection = server(Vec::new());
        connection.send_text("ok").unwrap();
        assert_eq!(
            connection.stream_mut().output,
            [0x80 | OP_TEXT, 2, b'o', b'k']
        );
        let mut closing = server(Vec::new());
        closing.send_close(1000, &"\u{142}".repeat(100)).unwrap();
        let output = &closing.stream_mut().output;
        assert_eq!(output[0], 0x80 | OP_CLOSE);
        assert!(usize::from(output[1]) <= 125);
        assert!(std::str::from_utf8(&output[4..]).is_ok());
    }

    /// Covers the case: the handshake is checked.
    #[test]
    fn the_handshake_is_checked() {
        let request = |extra: &str| {
            let text = format!(
                "GET /ws HTTP/1.1\r\nHost: x\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\n{extra}\r\n"
            );
            let mut input = text.as_bytes();
            super::super::http_wire::read_request(&mut input, 0).unwrap()
        };
        let good = request("Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n");
        assert!(is_upgrade(&good));
        assert_eq!(
            validate_upgrade(&good).unwrap(),
            "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
        );
        assert_eq!(validate_upgrade(&request("")).unwrap_err().0, 400);
        assert_eq!(
            validate_upgrade(&request("Sec-WebSocket-Key: c2hvcnQ=\r\n"))
                .unwrap_err()
                .0,
            400
        );
        let old = "GET /ws HTTP/1.1\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 8\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n";
        let mut input = old.as_bytes();
        let old = super::super::http_wire::read_request(&mut input, 0).unwrap();
        assert_eq!(validate_upgrade(&old).unwrap_err().0, 426);
        let mut out = Vec::new();
        write_upgrade_response(&mut out, "abc=").unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(text.starts_with("HTTP/1.1 101 Switching Protocols\r\n"));
        assert!(text.contains("Sec-WebSocket-Accept: abc=\r\n"));
        assert!(text.ends_with("\r\n\r\n"));
    }

    /// Covers the case: a prefix is read before the stream.
    #[test]
    fn a_prefix_is_read_before_the_stream() {
        let mut stream = Prefixed::new(b"ab".to_vec(), Cursor::new(b"cd".to_vec()));
        let mut all = Vec::new();
        stream.read_to_end(&mut all).unwrap();
        assert_eq!(all, b"abcd");
    }

    /// Covers the case: client keys are 16 random bytes.
    #[test]
    fn client_keys_are_16_random_bytes() {
        let first = new_client_key().unwrap();
        let second = new_client_key().unwrap();
        assert_ne!(first, second);
        assert_eq!(
            base64::engine::general_purpose::STANDARD
                .decode(first)
                .unwrap()
                .len(),
            16
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
