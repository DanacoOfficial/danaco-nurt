// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-net::serve::mapping
// Responsibility:   Mapping between the requests, messages and responses of the server and the records of the language.
// Dependencies:     base64, nurt_contracts, serde_json
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Mapping between the requests, messages and responses of the server and the
//! records of the language.
//!
//! A request is a record of the kind `map` with the fields `method`, `path`,
//! `target`, `query`, `headers`, `body`, `json`, `remote`, `version` and
//! `secure`. The records that a handler returns become the response: the
//! first record that has one of the fields of [`RESPONSE_FIELDS`] describes
//! the response, and records without such a field are the JSON array of the
//! body.

use std::fs::File;
use std::net::SocketAddr;
use std::path::Path;

use base64::Engine as _;
use nurt_contracts::value::{Fields, Record, RecordKind, Value};
use serde_json::Value as Json;

use super::http_wire::{Body, Request, Response, content_type};

/// Fields of a record that describe a response.
pub(super) const RESPONSE_FIELDS: [&str; 7] = [
    "status",
    "body",
    "json",
    "file",
    "headers",
    "content_type",
    "location",
];

/// A message that the server sends over a WebSocket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum WsOut {
    /// A text message.
    Text(String),
    /// A binary message.
    Binary(Vec<u8>),
    /// A close with its code and reason; nothing is sent after it.
    Close(u16, String),
}

/// Builds the integer value.
fn int(number: u64) -> Value {
    Value::Int(i64::try_from(number).unwrap_or(i64::MAX))
}

/// The record of a request.
pub(super) fn request_record(request: &Request, peer: SocketAddr, secure: bool) -> Record {
    let mut query = Fields::new();
    for (name, value) in &request.query {
        query.insert(name.clone(), Value::Text(value.clone()));
    }
    let mut headers = Fields::new();
    for (name, value) in &request.headers {
        let joined = match headers.get(name) {
            Some(Value::Text(known)) => format!("{known}, {value}"),
            _ => value.clone(),
        };
        headers.insert(name.clone(), Value::Text(joined));
    }
    let body =
        std::str::from_utf8(&request.body).map_or(Value::Null, |text| Value::Text(text.to_owned()));
    let json = if request
        .header("content-type")
        .is_some_and(|kind| kind.to_ascii_lowercase().contains("json"))
    {
        serde_json::from_slice::<Json>(&request.body).map_or(Value::Null, Value::from_plain_json)
    } else {
        Value::Null
    };
    Record::new(RecordKind::ServeRequest)
        .with("method", Value::Text(request.method.clone()))
        .with("path", Value::Text(request.path.clone()))
        .with("target", Value::Text(request.target.clone()))
        .with("query", Value::Map(query))
        .with("headers", Value::Map(headers))
        .with("body", body)
        .with(
            "size",
            int(u64::try_from(request.body.len()).unwrap_or(u64::MAX)),
        )
        .with("json", json)
        .with("remote", Value::Text(peer.ip().to_string()))
        .with("version", Value::Text(request.version.clone()))
        .with("secure", Value::Bool(secure))
}

/// The record of a message received over a WebSocket.
pub(super) fn message_record(
    data: &[u8],
    binary: bool,
    path: &str,
    peer: SocketAddr,
    connection: u64,
) -> Record {
    let (kind, text) = if binary {
        (
            "binary",
            base64::engine::general_purpose::STANDARD.encode(data),
        )
    } else {
        ("text", String::from_utf8_lossy(data).into_owned())
    };
    Record::new(RecordKind::ServeMessage)
        .with("type", Value::Text(kind.to_owned()))
        .with("data", Value::Text(text))
        .with("path", Value::Text(path.to_owned()))
        .with("remote", Value::Text(peer.ip().to_string()))
        .with("connection", int(connection))
}

/// Returns the text of the value.
fn text_of<'a>(name: &str, value: &'a Value) -> Result<&'a str, String> {
    match value {
        Value::Text(text) | Value::Enum(text) | Value::Path(text) => Ok(text),
        other => Err(format!(
            "`{name}` must be text, found {}",
            other.type_name()
        )),
    }
}

/// Returns the text of the header value when it is text.
fn header_text(value: &Value) -> Option<String> {
    match value {
        Value::Text(text) | Value::Enum(text) => Some(text.clone()),
        Value::Int(number) => Some(number.to_string()),
        Value::Bool(flag) => Some(flag.to_string()),
        _ => None,
    }
}

/// Opens the file at the absolute path and returns it with its size.
fn open_file(path: &str) -> Result<(File, u64), String> {
    if !Path::new(path).is_absolute() {
        return Err(format!("`file` must be an absolute path, found `{path}`"));
    }
    let file = File::open(path).map_err(|error| format!("cannot open `{path}`: {error}"))?;
    let metadata = file
        .metadata()
        .map_err(|error| format!("cannot read `{path}`: {error}"))?;
    if !metadata.is_file() {
        return Err(format!("`{path}` is not a file"));
    }
    Ok((file, metadata.len()))
}

/// The response that a record of fields describes.
///
/// # Errors
///
/// Returns the text of the reason when a field has the wrong type, when more
/// than one of `body`, `json` and `file` is given, or when the body is larger
/// than `max_body`.
pub(super) fn response_from_fields(fields: &Fields, max_body: usize) -> Result<Response, String> {
    let present = |name: &str| fields.get(name).is_some_and(|value| *value != Value::Null);
    let location = match fields.get("location") {
        Some(Value::Null) | None => None,
        Some(value) => Some(text_of("location", value)?),
    };
    let status = match fields.get("status") {
        None | Some(Value::Null) => {
            if location.is_some() {
                302
            } else {
                200
            }
        }
        Some(Value::Int(number)) => u16::try_from(*number)
            .ok()
            .filter(|status| (200..=599).contains(status))
            .ok_or_else(|| format!("`status` must be from 200 to 599, found {number}"))?,
        Some(other) => {
            return Err(format!(
                "`status` must be an integer, found {}",
                other.type_name()
            ));
        }
    };
    let given = [
        present("body"),
        present("file"),
        fields.contains_key("json"),
    ];
    if given.iter().filter(|flag| **flag).count() > 1 {
        return Err("give one of `body`, `json` and `file`".to_owned());
    }
    let mut response = Response::empty(status);
    match (fields.get("body"), fields.get("json"), fields.get("file")) {
        (Some(value), _, _) if *value != Value::Null => match value {
            Value::Text(text) => response.body = Body::Bytes(text.clone().into_bytes()),
            Value::Bytes(bytes) => response.body = Body::Bytes(bytes.clone().into_vec()),
            other => {
                return Err(format!(
                    "`body` must be text or bytes, found {}; use `json` for other values",
                    other.type_name()
                ));
            }
        },
        (_, Some(value), _) => {
            let text = serde_json::to_vec(&value.to_plain_json())
                .map_err(|error| format!("cannot write `json`: {error}"))?;
            response.body = Body::Bytes(text);
            response.set_header("Content-Type", "application/json");
        }
        (_, _, Some(value)) if *value != Value::Null => {
            let path = text_of("file", value)?;
            let (file, length) = open_file(path)?;
            response.body = Body::File { file, length };
            response.set_header("Content-Type", content_type(Path::new(path)));
        }
        _ => {}
    }
    if matches!(response.body, Body::Bytes(_))
        && response.body.len() > u64::try_from(max_body).unwrap_or(u64::MAX)
    {
        return Err(format!("the response body is larger than {max_body} bytes"));
    }
    if let Some(value) = fields
        .get("content_type")
        .filter(|value| **value != Value::Null)
    {
        let kind = text_of("content_type", value)?;
        if !response.set_header("Content-Type", kind) {
            return Err("`content_type` is not a valid header value".to_owned());
        }
    }
    if let Some(Value::Map(headers)) = fields.get("headers") {
        for (name, value) in headers {
            let text = header_text(value)
                .ok_or_else(|| format!("the header `{name}` must be text, a number or a bool"))?;
            if !response.set_header(name, &text) {
                return Err(format!("`{name}: {text}` is not a valid header"));
            }
        }
    } else if let Some(other) = fields.get("headers").filter(|value| **value != Value::Null) {
        return Err(format!(
            "`headers` must be a map, found {}",
            other.type_name()
        ));
    }
    if let Some(location) = location
        && !response.set_header("Location", location)
    {
        return Err("`location` is not a valid header value".to_owned());
    }
    Ok(response)
}

/// The response for the records that a handler returned: none is a 404, the
/// first record that describes a response is that response, and other records
/// are a JSON array.
///
/// # Errors
///
/// Returns the text of the reason when the records describe a response that
/// cannot be formed. The reason may name a local path, so it is for the log
/// and the report of the command, not for the client.
pub(super) fn response_from_records(
    records: &[Record],
    max_body: usize,
) -> Result<Response, String> {
    let Some(first) = records.first() else {
        return Ok(Response::text(404, "not found"));
    };
    if RESPONSE_FIELDS.iter().any(|name| first.get(name).is_some()) {
        return response_from_fields(&first.fields, max_body);
    }
    let array = Json::Array(records.iter().map(Record::to_plain_json).collect());
    let bytes = serde_json::to_vec(&array).unwrap_or_else(|_| b"[]".to_vec());
    if bytes.len() > max_body {
        return Err(format!("the response body is larger than {max_body} bytes"));
    }
    let mut response = Response::empty(200);
    response.body = Body::Bytes(bytes);
    response.set_header("Content-Type", "application/json");
    Ok(response)
}

/// Code of a close frame that a record asks for; 1000 when it is not one that
/// an application may send.
fn close_code(record: &Record) -> u16 {
    record
        .get("code")
        .and_then(Value::as_int)
        .and_then(|code| u16::try_from(code).ok())
        .filter(|code| matches!(code, 1000..=1003 | 1007..=1011 | 3000..=4999))
        .unwrap_or(1000)
}

/// The messages that the records returned for a WebSocket message ask to
/// send: `text`, `json`, `binary` (base64) or `close`; a record without one
/// of them is sent as JSON text.
pub(super) fn ws_outputs(records: &[Record], max_message: usize) -> Vec<WsOut> {
    let mut outputs = Vec::new();
    for record in records {
        if record.get("close") == Some(&Value::Bool(true)) {
            let reason = record
                .get("reason")
                .and_then(Value::as_str)
                .unwrap_or_default();
            outputs.push(WsOut::Close(close_code(record), reason.to_owned()));
            break;
        }
        let output = if let Some(text) = record.get("text").and_then(Value::as_str) {
            WsOut::Text(text.to_owned())
        } else if let Some(value) = record.get("json") {
            WsOut::Text(value.to_plain_json().to_string())
        } else if let Some(data) = record.get("binary").and_then(Value::as_str) {
            match base64::engine::general_purpose::STANDARD.decode(data) {
                Ok(bytes) => WsOut::Binary(bytes),
                Err(_) => WsOut::Close(1011, "the field `binary` is not base64".to_owned()),
            }
        } else {
            WsOut::Text(record.to_plain_json().to_string())
        };
        let size = match &output {
            WsOut::Text(text) => text.len(),
            WsOut::Binary(bytes) => bytes.len(),
            WsOut::Close(..) => 0,
        };
        if size > max_message {
            outputs.push(WsOut::Close(
                1009,
                "the reply is larger than the limit".to_owned(),
            ));
            break;
        }
        let ends = matches!(output, WsOut::Close(..));
        outputs.push(output);
        if ends {
            break;
        }
    }
    outputs
}

#[cfg(test)]
#[path = "tests/mapping.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
