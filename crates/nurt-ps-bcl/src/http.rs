// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-bcl::http
// Responsibility:   System.Net.WebClient and System.Net.Http: HttpClient, messages, content and headers.
// Dependencies:     nurt-ps-runtime, serde_json, ureq
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! HTTP clients.
//!
//! Every request is the Nurt command `http.request` (or `http.download` for a
//! file) run through the system gateway, so zones, consent, the effect report
//! and the response cache of the engine apply exactly as for
//! `Invoke-WebRequest`. Without a gateway (a host that embeds the interpreter
//! without the engine) the request goes through `ureq` directly.
//!
//! Limits of the gateway path: the body of a request must be text (the
//! command takes text or a file), a response body is the text the command
//! decoded, so binary payloads are exact only through `DownloadFile`, and
//! the final URL after redirects is the one the command reports.
//!
//! Asynchronous members run the request at once and return a completed task;
//! a failure is raised by the call, not by the task.

use std::io::Read;
use std::time::Duration;

use nurt_ps_runtime::context::CallContext;
use nurt_ps_runtime::error::RuntimeError;
use nurt_ps_runtime::gateway::nurt_string;
use nurt_ps_runtime::types::MemberInfo;
use nurt_ps_runtime::value::{PsTimeSpan, Value, arg};
use parking_lot::Mutex;

use crate::base::{BclObject, BclType, MemberResult, Module, ValueResult, defs, make, state_of};
use crate::diag::completed_task;
use crate::enums::HTTP_STATUS;
use crate::files::write_file;
use crate::io::memory_stream;
use crate::net::{accept_any_certificate, run_gateway};
use crate::text::{EncData, encoding_arg};
use crate::util::{
    arg_null, byte_array, enum_value, fs_path, no_ctor, not_supported, string_array, text_arg,
    to_bool, to_bytes, to_i32,
};

const HTTP: &str = "System.Net.Http";
const DEFAULT_TIMEOUT_SECONDS: f64 = 100.0;

/// Builds the error of the HTTP request.
fn http_error(message: &str) -> RuntimeError {
    RuntimeError::new(format!("{HTTP}.HttpRequestException"), message)
}

/// Returns the reason phrase of the status code.
fn reason_phrase(status: u16) -> String {
    let number = i128::from(status);
    let Some((name, _)) = HTTP_STATUS.iter().find(|(_, value)| *value == number) else {
        return String::new();
    };
    if *name == "OK" {
        return "OK".to_owned();
    }
    let mut phrase = String::new();
    for (index, c) in name.chars().enumerate() {
        if index > 0 && c.is_uppercase() {
            phrase.push(' ');
        }
        phrase.push(c);
    }
    phrase
}

// ---------------------------------------------------------------------------
// Headers
// ---------------------------------------------------------------------------

/// State of a header collection.
pub(crate) struct HeaderData(Mutex<Vec<(String, String)>>);

/// Builds the headers value of the type from the items.
fn new_headers(type_name: &str, items: Vec<(String, String)>) -> ValueResult {
    make(type_name, HeaderData(Mutex::new(items)))
}

/// Builds the request headers value from the items.
fn request_headers(items: Vec<(String, String)>) -> ValueResult {
    new_headers(&format!("{HTTP}.Headers.HttpHeaders"), items)
}

/// Returns the header items held by the value.
fn headers_of(value: &Value) -> Vec<(String, String)> {
    state_of::<HeaderData>(value)
        .map(|data| data.0.lock().clone())
        .unwrap_or_default()
}

/// Returns the values of the header with the name.
fn header_values(items: &[(String, String)], name: &str) -> Vec<String> {
    items
        .iter()
        .filter(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.clone())
        .collect()
}

/// Returns the distinct names of the headers.
fn distinct_keys(items: &[(String, String)]) -> Vec<String> {
    let mut keys: Vec<String> = Vec::new();
    for (key, _) in items {
        if !keys.iter().any(|seen| seen.eq_ignore_ascii_case(key)) {
            keys.push(key.clone());
        }
    }
    keys
}

/// Adds the header with the name and the value.
fn add_header(items: &mut Vec<(String, String)>, name: &str, value: &str) {
    items.push((name.to_owned(), value.to_owned()));
}

/// Replaces the header with the name by the value.
fn set_header(items: &mut Vec<(String, String)>, name: &str, value: &str) {
    items.retain(|(key, _)| !key.eq_ignore_ascii_case(name));
    add_header(items, name, value);
}

/// Returns the texts of the header values.
fn header_texts(cx: &mut dyn CallContext, value: &Value) -> Vec<String> {
    match value {
        Value::Array(array) => array
            .to_vec()
            .iter()
            .map(|item| text_arg(cx, item))
            .collect(),
        other => vec![text_arg(cx, other)],
    }
}

/// `HttpHeaders` and `WebHeaderCollection`.
pub(crate) struct HeadersModule;

impl Module for HeadersModule {
    /// Constructs the headers object.
    fn construct(&self, ty: &BclType, args: &[Value], _cx: &mut dyn CallContext) -> ValueResult {
        if args.is_empty() {
            new_headers(&ty.name, Vec::new())
        } else {
            Err(no_ctor(&ty.name))
        }
    }

    /// Calls the method with the name on the object.
    fn obj_call(
        &self,
        obj: &BclObject,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Some(data) = obj.data::<HeaderData>() else {
            return Ok(None);
        };
        match (name, args.len()) {
            ("add" | "tryaddwithoutvalidation", 2) => {
                let key = text_arg(cx, &arg(args, 0));
                let texts = header_texts(cx, &arg(args, 1));
                let mut items = data.0.lock();
                for text in texts {
                    add_header(&mut items, &key, &text);
                }
                Ok(Some(if name == "add" {
                    Value::AutomationNull
                } else {
                    Value::Bool(true)
                }))
            }
            ("set", 2) => {
                let key = text_arg(cx, &arg(args, 0));
                let text = text_arg(cx, &arg(args, 1));
                set_header(&mut data.0.lock(), &key, &text);
                Ok(Some(Value::AutomationNull))
            }
            ("remove", 1) => {
                let key = text_arg(cx, &arg(args, 0));
                let mut items = data.0.lock();
                let before = items.len();
                items.retain(|(existing, _)| !existing.eq_ignore_ascii_case(&key));
                let removed = items.len() != before;
                Ok(Some(Value::Bool(removed)))
            }
            ("contains", 1) => {
                let key = text_arg(cx, &arg(args, 0));
                let found = !header_values(&data.0.lock(), &key).is_empty();
                Ok(Some(Value::Bool(found)))
            }
            ("getvalues" | "getvalue", 1) => {
                let key = text_arg(cx, &arg(args, 0));
                let values = header_values(&data.0.lock(), &key);
                if values.is_empty() && name == "getvalues" {
                    return Err(RuntimeError::invalid_operation(
                        "The given header was not found.",
                    ));
                }
                if name == "getvalue" {
                    return Ok(Some(Value::string(values.join(", "))));
                }
                Ok(Some(string_array(cx, &values)))
            }
            ("clear", 0) => {
                data.0.lock().clear();
                Ok(Some(Value::AutomationNull))
            }
            _ => Ok(None),
        }
    }

    /// Returns the value of the property with the name.
    fn obj_get(&self, obj: &BclObject, name: &str, cx: &mut dyn CallContext) -> MemberResult {
        let Some(data) = obj.data::<HeaderData>() else {
            return Ok(None);
        };
        let items = data.0.lock().clone();
        Ok(match name {
            "count" => Some(Value::Int32(
                i32::try_from(distinct_keys(&items).len()).unwrap_or(i32::MAX),
            )),
            "allkeys" | "keys" => Some(string_array(cx, &distinct_keys(&items))),
            "authorization" => {
                let found = header_values(&items, "Authorization");
                Some(match found.first() {
                    Some(text) => Value::string(text.as_str()),
                    None => Value::Null,
                })
            }
            "contenttype" => {
                let found = header_values(&items, "Content-Type");
                Some(match found.first() {
                    Some(text) => Value::string(text.as_str()),
                    None => Value::Null,
                })
            }
            "contentlength" => {
                let found = header_values(&items, "Content-Length");
                Some(
                    match found.first().and_then(|text| text.parse::<i64>().ok()) {
                        Some(length) => Value::Int64(length),
                        None => Value::Null,
                    },
                )
            }
            _ => None,
        })
    }

    /// Sets the property with the name to the value.
    fn obj_set(
        &self,
        obj: &BclObject,
        name: &str,
        value: Value,
        cx: &mut dyn CallContext,
    ) -> Result<bool, RuntimeError> {
        let Some(data) = obj.data::<HeaderData>() else {
            return Ok(false);
        };
        let header = match name {
            "authorization" => "Authorization",
            "contenttype" => "Content-Type",
            _ => return Ok(false),
        };
        let text = text_arg(cx, &value);
        set_header(&mut data.0.lock(), header, &text);
        Ok(true)
    }

    /// Returns the header at the index.
    fn obj_index_get(
        &self,
        obj: &BclObject,
        index: &Value,
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Some(data) = obj.data::<HeaderData>() else {
            return Ok(None);
        };
        let key = text_arg(cx, index);
        let values = header_values(&data.0.lock(), &key);
        Ok(Some(if values.is_empty() {
            Value::Null
        } else {
            Value::string(values.join(", "))
        }))
    }

    /// Sets the header at the index to the value.
    fn obj_index_set(
        &self,
        obj: &BclObject,
        index: &Value,
        value: Value,
        cx: &mut dyn CallContext,
    ) -> Result<bool, RuntimeError> {
        let Some(data) = obj.data::<HeaderData>() else {
            return Ok(false);
        };
        let key = text_arg(cx, index);
        let text = text_arg(cx, &value);
        set_header(&mut data.0.lock(), &key, &text);
        Ok(true)
    }

    /// Returns the headers as dictionary entries.
    fn obj_entries(&self, obj: &BclObject) -> Option<Vec<(Value, Value)>> {
        let data = obj.data::<HeaderData>()?;
        let items = data.0.lock().clone();
        Some(
            distinct_keys(&items)
                .into_iter()
                .map(|key| {
                    let joined = header_values(&items, &key).join(", ");
                    (Value::string(key), Value::string(joined))
                })
                .collect(),
        )
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("Add", "void Add(string name, string value)"),
                ("Set", "void Set(string name, string value)"),
                (
                    "TryAddWithoutValidation",
                    "bool TryAddWithoutValidation(string name, string value)",
                ),
                ("Remove", "bool Remove(string name)"),
                ("Contains", "bool Contains(string name)"),
                ("GetValues", "string[] GetValues(string name)"),
                ("Clear", "void Clear()"),
                ("Count", "int Count {get;}"),
                ("AllKeys", "string[] AllKeys {get;}"),
                ("Authorization", "string Authorization {get;set;}"),
                ("ContentType", "string ContentType {get;set;}"),
                ("ContentLength", "long ContentLength {get;}"),
            ],
            false,
        )
    }
}

struct AuthData(String);

/// `System.Net.Http.Headers.AuthenticationHeaderValue`.
pub(crate) struct AuthenticationModule;

impl Module for AuthenticationModule {
    /// Constructs the authentication header value from the arguments.
    fn construct(&self, ty: &BclType, args: &[Value], cx: &mut dyn CallContext) -> ValueResult {
        match args {
            [scheme] => make(&ty.name, AuthData(text_arg(cx, scheme))),
            [scheme, parameter] => make(
                &ty.name,
                AuthData(format!(
                    "{} {}",
                    text_arg(cx, scheme),
                    text_arg(cx, parameter)
                )),
            ),
            _ => Err(no_ctor(&ty.name)),
        }
    }

    /// Returns the value of the property with the name.
    fn obj_get(&self, obj: &BclObject, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        let Some(data) = obj.data::<AuthData>() else {
            return Ok(None);
        };
        let (scheme, parameter) = data.0.split_once(' ').unwrap_or((data.0.as_str(), ""));
        Ok(match name {
            "scheme" => Some(Value::string(scheme)),
            "parameter" => Some(Value::string(parameter)),
            _ => None,
        })
    }

    /// Returns the text of the object.
    fn obj_text(&self, obj: &BclObject, _cx: &mut dyn CallContext) -> String {
        obj.data::<AuthData>()
            .map(|data| data.0.clone())
            .unwrap_or_default()
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("Scheme", "string Scheme {get;}"),
                ("Parameter", "string Parameter {get;}"),
            ],
            false,
        )
    }
}

// ---------------------------------------------------------------------------
// Request and reply
// ---------------------------------------------------------------------------

struct Request {
    method: String,
    url: String,
    headers: Vec<(String, String)>,
    body: Option<Vec<u8>>,
    timeout_seconds: f64,
    follow_redirects: bool,
    max_redirects: u32,
    verify_tls: bool,
}

struct Reply {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
    final_url: String,
}

/// Returns the normalized word of the HTTP method.
fn method_word(method: &str) -> Result<String, RuntimeError> {
    let lowered = method.to_ascii_lowercase();
    if matches!(
        lowered.as_str(),
        "get" | "head" | "post" | "put" | "patch" | "delete" | "options"
    ) {
        Ok(lowered)
    } else {
        Err(not_supported(&format!(
            "The HTTP method '{method}' is not supported."
        )))
    }
}

/// Builds the gateway program text that performs the request.
fn gateway_program(request: &Request) -> Result<String, RuntimeError> {
    let mut program = format!(
        "http.request {} method: {}",
        nurt_string(&request.url),
        method_word(&request.method)?
    );
    if !request.headers.is_empty() {
        let pairs: Vec<String> = request
            .headers
            .iter()
            .map(|(key, value)| format!("{}: {}", nurt_string(key), nurt_string(value)))
            .collect();
        program.push_str(&format!(" headers: {{{}}}", pairs.join(", ")));
    }
    if let Some(body) = &request.body {
        match std::str::from_utf8(body) {
            Ok(text) => program.push_str(&format!(" body: {}", nurt_string(text))),
            Err(_) => {
                return Err(not_supported(
                    "A request body that is not text cannot be sent through the Nurt engine.",
                ));
            }
        }
    }
    program.push_str(&format!(
        " timeout: {}s",
        request.timeout_seconds.ceil().max(1.0)
    ));
    program.push_str(&format!(" follow_redirects: {}", request.follow_redirects));
    program.push_str(&format!(" max_redirects: {}", request.max_redirects));
    program.push_str(&format!(" verify_tls: {}", request.verify_tls));
    program.push_str(" charset: \"utf-8\"");
    Ok(program)
}

/// Builds the reply from the record of the gateway.
fn reply_from_record(record: &serde_json::Value, fallback_url: &str) -> Reply {
    let status = record
        .get("status")
        .and_then(serde_json::Value::as_u64)
        .and_then(|number| u16::try_from(number).ok())
        .unwrap_or(0);
    let mut headers: Vec<(String, String)> = Vec::new();
    if let Some(map) = record.get("headers").and_then(serde_json::Value::as_object) {
        for (key, value) in map {
            match value {
                serde_json::Value::Array(list) => {
                    for item in list {
                        if let Some(text) = item.as_str() {
                            headers.push((key.clone(), text.to_owned()));
                        }
                    }
                }
                serde_json::Value::String(text) => headers.push((key.clone(), text.clone())),
                _ => {}
            }
        }
    }
    if let Some(kind) = record
        .get("content_type")
        .and_then(serde_json::Value::as_str)
        && header_values(&headers, "content-type").is_empty()
    {
        headers.push(("content-type".to_owned(), kind.to_owned()));
    }
    let body = record
        .get("body")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .as_bytes()
        .to_vec();
    let final_url = record
        .get("final_url")
        .and_then(serde_json::Value::as_str)
        .unwrap_or(fallback_url)
        .to_owned();
    Reply {
        status,
        headers,
        body,
        final_url,
    }
}

/// Performs the request directly and returns the reply.
fn direct_request(request: &Request) -> Result<Reply, RuntimeError> {
    let tls = ureq::tls::TlsConfig::builder()
        .disable_verification(!request.verify_tls)
        .build();
    let config = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs_f64(
            request.timeout_seconds.max(1.0),
        )))
        .max_redirects(if request.follow_redirects {
            request.max_redirects
        } else {
            0
        })
        .max_redirects_will_error(false)
        .tls_config(tls)
        .build();
    let agent = ureq::Agent::new_with_config(config);
    let mut builder = ureq::http::Request::builder()
        .method(request.method.as_str())
        .uri(request.url.as_str());
    for (key, value) in &request.headers {
        builder = builder.header(key.as_str(), value.as_str());
    }
    let prepared = builder
        .body(request.body.clone().unwrap_or_default())
        .map_err(|error| http_error(&error.to_string()))?;
    let mut response = agent.run(prepared).map_err(|error| {
        http_error(&format!(
            "An error occurred while sending the request. {error}"
        ))
    })?;
    let status = response.status().as_u16();
    let headers: Vec<(String, String)> = response
        .headers()
        .iter()
        .filter_map(|(key, value)| {
            value
                .to_str()
                .ok()
                .map(|text| (key.as_str().to_owned(), text.to_owned()))
        })
        .collect();
    let mut body: Vec<u8> = Vec::new();
    response
        .body_mut()
        .as_reader()
        .read_to_end(&mut body)
        .map_err(|error| http_error(&error.to_string()))?;
    Ok(Reply {
        status,
        headers,
        body,
        final_url: request.url.clone(),
    })
}

/// Performs the request through the gateway or directly and returns the reply.
fn perform(cx: &mut dyn CallContext, request: &Request) -> Result<Reply, RuntimeError> {
    let program = gateway_program(request);
    match program {
        Ok(text) => match run_gateway(cx, &text)? {
            Some(result) => match result.records.first() {
                Some(record) => Ok(reply_from_record(record, &request.url)),
                None => Err(http_error("The request produced no response.")),
            },
            None => direct_request(request),
        },
        Err(error) => {
            if cx.system().is_some() {
                Err(error)
            } else {
                direct_request(request)
            }
        }
    }
}

/// Returns the absolute URL of the URL relative to the optional base.
fn absolute_url(base: Option<&str>, url: &str) -> Result<String, RuntimeError> {
    if url.contains("://") {
        return Ok(url.to_owned());
    }
    match base {
        Some(prefix) if !url.is_empty() => Ok(format!(
            "{}/{}",
            prefix.trim_end_matches('/'),
            url.trim_start_matches('/')
        )),
        Some(prefix) => Ok(prefix.to_owned()),
        None => Err(RuntimeError::invalid_operation(
            "An invalid request URI was provided. Either the request URI must be an absolute URI or BaseAddress must be set.",
        )),
    }
}

// ---------------------------------------------------------------------------
// Content
// ---------------------------------------------------------------------------

struct ContentData {
    bytes: Vec<u8>,
    headers: Value,
}

/// Builds the content value of the type from the bytes and the media type.
fn content_value(type_name: &str, bytes: Vec<u8>, media: Option<&str>) -> ValueResult {
    let mut items: Vec<(String, String)> = Vec::new();
    if let Some(kind) = media {
        add_header(&mut items, "Content-Type", kind);
    }
    add_header(&mut items, "Content-Length", &bytes.len().to_string());
    let headers = request_headers(items)?;
    make(type_name, ContentData { bytes, headers })
}

/// Returns the bytes and the media type of the content value.
fn content_of(value: &Value) -> Option<(Vec<u8>, Option<String>)> {
    let data = state_of::<ContentData>(value)?;
    let kind = header_values(&headers_of(&data.headers), "Content-Type")
        .into_iter()
        .next();
    Some((data.bytes.clone(), kind))
}

/// Encodes the pairs as form text.
fn form_text(pairs: &[(Value, Value)], cx: &mut dyn CallContext) -> String {
    pairs
        .iter()
        .map(|(key, value)| {
            format!(
                "{}={}",
                crate::net::url_encode(&text_arg(cx, key), true),
                crate::net::url_encode(&text_arg(cx, value), true)
            )
        })
        .collect::<Vec<_>>()
        .join("&")
}

/// Returns the key and value pairs of the dictionary value.
fn dictionary_pairs(value: &Value) -> Vec<(Value, Value)> {
    match value {
        Value::Hashtable(table) => table.entries(),
        Value::Instance(instance) => instance.dictionary_entries().unwrap_or_default(),
        _ => Vec::new(),
    }
}

/// `StringContent`, `ByteArrayContent` and `FormUrlEncodedContent`.
pub(crate) struct ContentModule;

impl Module for ContentModule {
    /// Constructs the content object of the type from the arguments.
    fn construct(&self, ty: &BclType, args: &[Value], cx: &mut dyn CallContext) -> ValueResult {
        match ty.entry.name {
            "System.Net.Http.StringContent" => {
                let Some(first) = args.first() else {
                    return Err(no_ctor(&ty.name));
                };
                if first.is_null() {
                    return Err(arg_null("content"));
                }
                let text = text_arg(cx, first);
                let encoding = match args.get(1) {
                    Some(value) if !value.is_null() => encoding_arg(cx, value)?,
                    _ => EncData::UTF8,
                };
                let media = match args.get(2) {
                    Some(value) => text_arg(cx, value),
                    None => "text/plain".to_owned(),
                };
                let charset = if matches!(encoding.kind, crate::text::EncKind::Utf8) {
                    "utf-8"
                } else {
                    "utf-16"
                };
                content_value(
                    &ty.name,
                    encoding.encode(&text),
                    Some(&format!("{media}; charset={charset}")),
                )
            }
            "System.Net.Http.ByteArrayContent" => match args.first() {
                Some(value) => content_value(&ty.name, to_bytes(cx, value)?, None),
                None => Err(no_ctor(&ty.name)),
            },
            "System.Net.Http.FormUrlEncodedContent" => match args.first() {
                Some(value) => {
                    let pairs = dictionary_pairs(value);
                    let text = form_text(&pairs, cx);
                    content_value(
                        &ty.name,
                        text.into_bytes(),
                        Some("application/x-www-form-urlencoded"),
                    )
                }
                None => Err(no_ctor(&ty.name)),
            },
            _ => Err(no_ctor(&ty.name)),
        }
    }

    /// Calls the method with the name on the object.
    fn obj_call(
        &self,
        obj: &BclObject,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Some(data) = obj.data::<ContentData>() else {
            return Ok(None);
        };
        match (name, args.len()) {
            ("readasstringasync" | "readasstring", 0 | 1) => {
                let text = String::from_utf8_lossy(&data.bytes).into_owned();
                finish(name, "readasstring", Value::string(text))
            }
            ("readasbytearrayasync", 0 | 1) => {
                finish(name, "readasbytearray", byte_array(cx, &data.bytes))
            }
            ("readasstreamasync", 0 | 1) => {
                let stream = memory_stream(data.bytes.clone(), false, true)?;
                finish(name, "readasstream", stream)
            }
            _ => Ok(None),
        }
    }

    /// Returns the value of the property with the name.
    fn obj_get(&self, obj: &BclObject, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        let Some(data) = obj.data::<ContentData>() else {
            return Ok(None);
        };
        match name {
            "headers" => Ok(Some(data.headers.clone())),
            _ => Ok(None),
        }
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                (
                    "ReadAsStringAsync",
                    "System.Threading.Tasks.Task ReadAsStringAsync()",
                ),
                (
                    "ReadAsByteArrayAsync",
                    "System.Threading.Tasks.Task ReadAsByteArrayAsync()",
                ),
                (
                    "ReadAsStreamAsync",
                    "System.Threading.Tasks.Task ReadAsStreamAsync()",
                ),
                ("Dispose", "void Dispose()"),
                (
                    "Headers",
                    "System.Net.Http.Headers.HttpHeaders Headers {get;}",
                ),
            ],
            false,
        )
    }
}

/// A task for an `...Async` member, the value itself for the synchronous
/// spelling.
fn finish(called: &str, base: &str, value: Value) -> MemberResult {
    if called == base {
        Ok(Some(value))
    } else {
        Ok(Some(completed_task(value)?))
    }
}

// ---------------------------------------------------------------------------
// HttpMethod, messages and the client
// ---------------------------------------------------------------------------

struct MethodData(String);

/// Builds the HTTP method value with the name.
fn method_value(name: &str) -> ValueResult {
    make(&format!("{HTTP}.HttpMethod"), MethodData(name.to_owned()))
}

/// Returns the name of the HTTP method value.
fn method_text(value: &Value, cx: &mut dyn CallContext) -> String {
    match state_of::<MethodData>(value) {
        Some(data) => data.0.clone(),
        None => text_arg(cx, value),
    }
}

/// `System.Net.Http.HttpMethod`.
pub(crate) struct MethodModule;

impl Module for MethodModule {
    /// Constructs the HTTP method from the arguments.
    fn construct(&self, ty: &BclType, args: &[Value], cx: &mut dyn CallContext) -> ValueResult {
        match args {
            [name] => method_value(&text_arg(cx, name).to_ascii_uppercase()),
            _ => Err(no_ctor(&ty.name)),
        }
    }

    /// Returns the value of the static member with the name.
    fn static_get(&self, _ty: &BclType, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        match name {
            "get" | "post" | "put" | "delete" | "head" | "options" | "patch" | "trace" => {
                Ok(Some(method_value(&name.to_ascii_uppercase())?))
            }
            _ => Ok(None),
        }
    }

    /// Returns the value of the property with the name.
    fn obj_get(&self, obj: &BclObject, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        match (name, obj.data::<MethodData>()) {
            ("method", Some(data)) => Ok(Some(Value::string(data.0.as_str()))),
            _ => Ok(None),
        }
    }

    /// Returns the text of the object.
    fn obj_text(&self, obj: &BclObject, _cx: &mut dyn CallContext) -> String {
        obj.data::<MethodData>()
            .map(|data| data.0.clone())
            .unwrap_or_default()
    }

    /// Returns whether the object equals the other value.
    fn obj_equals(&self, obj: &BclObject, other: &Value, _cx: &mut dyn CallContext) -> bool {
        match (obj.data::<MethodData>(), state_of::<MethodData>(other)) {
            (Some(left), Some(right)) => left.0 == right.0,
            _ => false,
        }
    }

    /// Returns the descriptions of the static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("Get", "System.Net.Http.HttpMethod Get {get;}"),
                ("Post", "System.Net.Http.HttpMethod Post {get;}"),
                ("Put", "System.Net.Http.HttpMethod Put {get;}"),
                ("Delete", "System.Net.Http.HttpMethod Delete {get;}"),
                ("Head", "System.Net.Http.HttpMethod Head {get;}"),
                ("Options", "System.Net.Http.HttpMethod Options {get;}"),
                ("Patch", "System.Net.Http.HttpMethod Patch {get;}"),
            ],
            true,
        )
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(&[("Method", "string Method {get;}")], false)
    }
}

struct MessageState {
    method: String,
    uri: String,
    headers: Value,
    content: Option<Value>,
}

struct MessageData(Mutex<MessageState>);

/// `System.Net.Http.HttpRequestMessage`.
pub(crate) struct RequestMessageModule;

impl Module for RequestMessageModule {
    /// Constructs the request message from the arguments.
    fn construct(&self, ty: &BclType, args: &[Value], cx: &mut dyn CallContext) -> ValueResult {
        let (method, uri) = match args {
            [] => ("GET".to_owned(), String::new()),
            [method, uri] => (method_text(method, cx), text_arg(cx, uri)),
            [uri] => ("GET".to_owned(), text_arg(cx, uri)),
            _ => return Err(no_ctor(&ty.name)),
        };
        let headers = request_headers(Vec::new())?;
        make(
            &ty.name,
            MessageData(Mutex::new(MessageState {
                method,
                uri,
                headers,
                content: None,
            })),
        )
    }

    /// Returns the value of the property with the name.
    fn obj_get(&self, obj: &BclObject, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        let Some(data) = obj.data::<MessageData>() else {
            return Ok(None);
        };
        let state = data.0.lock();
        match name {
            "method" => Ok(Some(method_value(&state.method)?)),
            "requesturi" => Ok(Some(Value::string(state.uri.as_str()))),
            "headers" => Ok(Some(state.headers.clone())),
            "content" => Ok(Some(state.content.clone().unwrap_or(Value::Null))),
            _ => Ok(None),
        }
    }

    /// Sets the property with the name to the value.
    fn obj_set(
        &self,
        obj: &BclObject,
        name: &str,
        value: Value,
        cx: &mut dyn CallContext,
    ) -> Result<bool, RuntimeError> {
        let Some(data) = obj.data::<MessageData>() else {
            return Ok(false);
        };
        let mut state = data.0.lock();
        match name {
            "method" => state.method = method_text(&value, cx),
            "requesturi" => state.uri = text_arg(cx, &value),
            "content" => state.content = if value.is_null() { None } else { Some(value) },
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("Method", "System.Net.Http.HttpMethod Method {get;set;}"),
                ("RequestUri", "System.Uri RequestUri {get;set;}"),
                (
                    "Headers",
                    "System.Net.Http.Headers.HttpHeaders Headers {get;}",
                ),
                ("Content", "System.Net.Http.HttpContent Content {get;set;}"),
                ("Dispose", "void Dispose()"),
            ],
            false,
        )
    }
}

struct ResponseData {
    status: u16,
    headers: Value,
    content: Value,
}

/// Builds the response value from the reply.
fn response_value(reply: Reply) -> ValueResult {
    let kind = header_values(&reply.headers, "content-type")
        .into_iter()
        .next();
    let content = content_value(&format!("{HTTP}.HttpContent"), reply.body, kind.as_deref())?;
    let headers = request_headers(reply.headers)?;
    make(
        &format!("{HTTP}.HttpResponseMessage"),
        ResponseData {
            status: reply.status,
            headers,
            content,
        },
    )
}

/// `System.Net.Http.HttpResponseMessage`.
pub(crate) struct ResponseMessageModule;

impl Module for ResponseMessageModule {
    /// Returns the value of the property with the name.
    fn obj_get(&self, obj: &BclObject, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        let Some(data) = obj.data::<ResponseData>() else {
            return Ok(None);
        };
        Ok(match name {
            "statuscode" => Some(enum_value(
                "System.Net.HttpStatusCode",
                i128::from(data.status),
            )),
            "issuccessstatuscode" => Some(Value::Bool((200..300).contains(&data.status))),
            "reasonphrase" => Some(Value::string(reason_phrase(data.status))),
            "headers" => Some(data.headers.clone()),
            "content" => Some(data.content.clone()),
            _ => None,
        })
    }

    /// Calls the method with the name on the object.
    fn obj_call(
        &self,
        obj: &BclObject,
        name: &str,
        args: &[Value],
        _cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Some(data) = obj.data::<ResponseData>() else {
            return Ok(None);
        };
        if name == "ensuresuccessstatuscode" && args.is_empty() {
            if (200..300).contains(&data.status) {
                return Ok(Some(obj.this()));
            }
            return Err(http_error(&format!(
                "Response status code does not indicate success: {} ({}).",
                data.status,
                reason_phrase(data.status)
            )));
        }
        Ok(None)
    }

    /// Returns the text of the object.
    fn obj_text(&self, obj: &BclObject, _cx: &mut dyn CallContext) -> String {
        match obj.data::<ResponseData>() {
            Some(data) => format!(
                "StatusCode: {}, ReasonPhrase: '{}'",
                data.status,
                reason_phrase(data.status)
            ),
            None => String::new(),
        }
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                (
                    "EnsureSuccessStatusCode",
                    "System.Net.Http.HttpResponseMessage EnsureSuccessStatusCode()",
                ),
                ("Dispose", "void Dispose()"),
                ("StatusCode", "System.Net.HttpStatusCode StatusCode {get;}"),
                ("IsSuccessStatusCode", "bool IsSuccessStatusCode {get;}"),
                ("ReasonPhrase", "string ReasonPhrase {get;}"),
                (
                    "Headers",
                    "System.Net.Http.Headers.HttpHeaders Headers {get;}",
                ),
                ("Content", "System.Net.Http.HttpContent Content {get;}"),
            ],
            false,
        )
    }
}

struct HandlerState {
    insecure: bool,
    follow_redirects: bool,
}

struct HandlerData(Mutex<HandlerState>);

/// `System.Net.Http.HttpClientHandler`.
pub(crate) struct HandlerModule;

impl Module for HandlerModule {
    /// Constructs the client object from the arguments.
    fn construct(&self, ty: &BclType, args: &[Value], _cx: &mut dyn CallContext) -> ValueResult {
        if !args.is_empty() {
            return Err(no_ctor(&ty.name));
        }
        make(
            &ty.name,
            HandlerData(Mutex::new(HandlerState {
                insecure: false,
                follow_redirects: true,
            })),
        )
    }

    /// Returns the value of the static member with the name.
    fn static_get(&self, _ty: &BclType, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        if name == "dangerousacceptanyservercertificatevalidator" {
            return Ok(Some(Value::string(
                "DangerousAcceptAnyServerCertificateValidator",
            )));
        }
        Ok(None)
    }

    /// Returns the value of the property with the name.
    fn obj_get(&self, obj: &BclObject, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        let Some(data) = obj.data::<HandlerData>() else {
            return Ok(None);
        };
        let state = data.0.lock();
        Ok(match name {
            "allowautoredirect" => Some(Value::Bool(state.follow_redirects)),
            "usecookies" | "usedefaultcredentials" | "useproxy" => Some(Value::Bool(false)),
            _ => None,
        })
    }

    /// Sets the property with the name to the value.
    fn obj_set(
        &self,
        obj: &BclObject,
        name: &str,
        value: Value,
        cx: &mut dyn CallContext,
    ) -> Result<bool, RuntimeError> {
        let Some(data) = obj.data::<HandlerData>() else {
            return Ok(false);
        };
        let mut state = data.0.lock();
        match name {
            "allowautoredirect" => state.follow_redirects = to_bool(cx, &value),
            "servercertificatecustomvalidationcallback" => {
                state.insecure = match &value {
                    Value::String(text) => {
                        &**text == "DangerousAcceptAnyServerCertificateValidator"
                    }
                    Value::ScriptBlock(_) => true,
                    _ => false,
                };
            }
            "usecookies"
            | "usedefaultcredentials"
            | "useproxy"
            | "credentials"
            | "proxy"
            | "automaticdecompression"
            | "maxautomaticredirections"
            | "cookiecontainer" => {}
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("AllowAutoRedirect", "bool AllowAutoRedirect {get;set;}"),
                (
                    "ServerCertificateCustomValidationCallback",
                    "object ServerCertificateCustomValidationCallback {get;set;}",
                ),
                ("Dispose", "void Dispose()"),
            ],
            false,
        )
    }
}

struct ClientState {
    default_headers: Value,
    timeout_seconds: f64,
    base_address: Option<String>,
    insecure: bool,
    follow_redirects: bool,
}

struct ClientData(Mutex<ClientState>);

/// Performs the request of the client with the method and returns the response.
fn client_request(
    cx: &mut dyn CallContext,
    state: &ClientData,
    method: &str,
    url: &str,
    extra_headers: Vec<(String, String)>,
    content: Option<(Vec<u8>, Option<String>)>,
) -> ValueResult {
    let (defaults, base, timeout, insecure, follow) = {
        let guard = state.0.lock();
        (
            headers_of(&guard.default_headers),
            guard.base_address.clone(),
            guard.timeout_seconds,
            guard.insecure,
            guard.follow_redirects,
        )
    };
    let mut headers = defaults;
    for (key, value) in extra_headers {
        set_header(&mut headers, &key, &value);
    }
    let mut body = None;
    if let Some((bytes, kind)) = content {
        if let Some(kind) = kind {
            set_header(&mut headers, "Content-Type", &kind);
        }
        body = Some(bytes);
    }
    let request = Request {
        method: method.to_owned(),
        url: absolute_url(base.as_deref(), url)?,
        headers,
        body,
        timeout_seconds: timeout,
        follow_redirects: follow,
        max_redirects: 10,
        verify_tls: !(insecure || accept_any_certificate()),
    };
    response_value(perform(cx, &request)?)
}

/// `System.Net.Http.HttpClient`.
pub(crate) struct ClientModule;

impl Module for ClientModule {
    /// Constructs the web client handler from the arguments.
    fn construct(&self, ty: &BclType, args: &[Value], _cx: &mut dyn CallContext) -> ValueResult {
        let (insecure, follow) = match args.first() {
            Some(handler) => match state_of::<HandlerData>(handler) {
                Some(data) => {
                    let state = data.0.lock();
                    (state.insecure, state.follow_redirects)
                }
                None => return Err(no_ctor(&ty.name)),
            },
            None => (false, true),
        };
        make(
            &ty.name,
            ClientData(Mutex::new(ClientState {
                default_headers: request_headers(Vec::new())?,
                timeout_seconds: DEFAULT_TIMEOUT_SECONDS,
                base_address: None,
                insecure,
                follow_redirects: follow,
            })),
        )
    }

    /// Returns the value of the property with the name.
    fn obj_get(&self, obj: &BclObject, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        let Some(data) = obj.data::<ClientData>() else {
            return Ok(None);
        };
        let state = data.0.lock();
        Ok(match name {
            "defaultrequestheaders" => Some(state.default_headers.clone()),
            "timeout" => Some(Value::TimeSpan(PsTimeSpan::from_ticks(
                num_traits::AsPrimitive::<i64>::as_(state.timeout_seconds * 10_000_000.0),
            ))),
            "baseaddress" => Some(match &state.base_address {
                Some(text) => Value::string(text.as_str()),
                None => Value::Null,
            }),
            _ => None,
        })
    }

    /// Sets the property with the name to the value.
    fn obj_set(
        &self,
        obj: &BclObject,
        name: &str,
        value: Value,
        cx: &mut dyn CallContext,
    ) -> Result<bool, RuntimeError> {
        let Some(data) = obj.data::<ClientData>() else {
            return Ok(false);
        };
        match name {
            "timeout" => {
                let seconds = match &value {
                    Value::TimeSpan(span) => span.ticks as f64 / 10_000_000.0,
                    other => f64::from(to_i32(cx, other)?),
                };
                data.0.lock().timeout_seconds = seconds;
                Ok(true)
            }
            "baseaddress" => {
                data.0.lock().base_address = if value.is_null() {
                    None
                } else {
                    Some(text_arg(cx, &value))
                };
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    /// Calls the method with the name on the object.
    fn obj_call(
        &self,
        obj: &BclObject,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Some(data) = obj.data::<ClientData>() else {
            return Ok(None);
        };
        match (name, args.len()) {
            ("getasync" | "deleteasync", 1 | 2) => {
                let url = text_arg(cx, &arg(args, 0));
                let method = if name == "getasync" { "GET" } else { "DELETE" };
                let reply = client_request(cx, data, method, &url, Vec::new(), None)?;
                Ok(Some(completed_task(reply)?))
            }
            ("postasync" | "putasync" | "patchasync", 2 | 3) => {
                let url = text_arg(cx, &arg(args, 0));
                let content = content_of(&arg(args, 1));
                let method = match name {
                    "postasync" => "POST",
                    "putasync" => "PUT",
                    _ => "PATCH",
                };
                let reply = client_request(cx, data, method, &url, Vec::new(), content)?;
                Ok(Some(completed_task(reply)?))
            }
            ("getstringasync", 1 | 2) => {
                let url = text_arg(cx, &arg(args, 0));
                let reply = client_request(cx, data, "GET", &url, Vec::new(), None)?;
                let text = body_text(&reply)?;
                Ok(Some(completed_task(Value::string(text))?))
            }
            ("getbytearrayasync", 1 | 2) => {
                let url = text_arg(cx, &arg(args, 0));
                let reply = client_request(cx, data, "GET", &url, Vec::new(), None)?;
                let bytes = body_bytes(&reply);
                Ok(Some(completed_task(byte_array(cx, &bytes))?))
            }
            ("sendasync" | "send", 1 | 2) => {
                let request = arg(args, 0);
                let Some(message) = state_of::<MessageData>(&request) else {
                    return Err(arg_null("request"));
                };
                let (method, uri, headers, content) = {
                    let state = message.0.lock();
                    (
                        state.method.clone(),
                        state.uri.clone(),
                        headers_of(&state.headers),
                        state.content.as_ref().and_then(content_of),
                    )
                };
                let reply = client_request(cx, data, &method, &uri, headers, content)?;
                if name == "send" {
                    Ok(Some(reply))
                } else {
                    Ok(Some(completed_task(reply)?))
                }
            }
            ("cancelpendingrequests", 0) => Ok(Some(Value::AutomationNull)),
            _ => Ok(None),
        }
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                (
                    "GetAsync",
                    "System.Threading.Tasks.Task GetAsync(string requestUri)",
                ),
                (
                    "PostAsync",
                    "System.Threading.Tasks.Task PostAsync(string requestUri, System.Net.Http.HttpContent content)",
                ),
                (
                    "PutAsync",
                    "System.Threading.Tasks.Task PutAsync(string requestUri, System.Net.Http.HttpContent content)",
                ),
                (
                    "PatchAsync",
                    "System.Threading.Tasks.Task PatchAsync(string requestUri, System.Net.Http.HttpContent content)",
                ),
                (
                    "DeleteAsync",
                    "System.Threading.Tasks.Task DeleteAsync(string requestUri)",
                ),
                (
                    "SendAsync",
                    "System.Threading.Tasks.Task SendAsync(System.Net.Http.HttpRequestMessage request)",
                ),
                (
                    "Send",
                    "System.Net.Http.HttpResponseMessage Send(System.Net.Http.HttpRequestMessage request)",
                ),
                (
                    "GetStringAsync",
                    "System.Threading.Tasks.Task GetStringAsync(string requestUri)",
                ),
                (
                    "GetByteArrayAsync",
                    "System.Threading.Tasks.Task GetByteArrayAsync(string requestUri)",
                ),
                ("CancelPendingRequests", "void CancelPendingRequests()"),
                ("Dispose", "void Dispose()"),
                (
                    "DefaultRequestHeaders",
                    "System.Net.Http.Headers.HttpHeaders DefaultRequestHeaders {get;}",
                ),
                ("Timeout", "timespan Timeout {get;set;}"),
                ("BaseAddress", "System.Uri BaseAddress {get;set;}"),
            ],
            false,
        )
    }
}

/// Returns the body of the response as text.
fn body_text(response: &Value) -> Result<String, RuntimeError> {
    let Some(data) = state_of::<ResponseData>(response) else {
        return Err(http_error("The request produced no response."));
    };
    if !(200..300).contains(&data.status) {
        return Err(http_error(&format!(
            "Response status code does not indicate success: {} ({}).",
            data.status,
            reason_phrase(data.status)
        )));
    }
    Ok(content_of(&data.content)
        .map(|(bytes, _)| String::from_utf8_lossy(&bytes).into_owned())
        .unwrap_or_default())
}

/// Returns the body of the response as bytes.
fn body_bytes(response: &Value) -> Vec<u8> {
    state_of::<ResponseData>(response)
        .and_then(|data| content_of(&data.content))
        .map(|(bytes, _)| bytes)
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------
// WebClient
// ---------------------------------------------------------------------------

struct WebClientState {
    headers: Value,
    base_address: String,
    encoding: EncData,
    response_headers: Value,
}

struct WebClientData(Mutex<WebClientState>);

/// Builds the web error for the status code.
fn web_error(status: u16) -> RuntimeError {
    RuntimeError::new(
        "System.Net.WebException",
        format!(
            "The remote server returned an error: ({status}) {}.",
            reason_phrase(status)
        ),
    )
}

/// Performs the request of the web client and returns the reply.
fn web_request(
    cx: &mut dyn CallContext,
    state: &WebClientData,
    method: &str,
    url: &str,
    body: Option<Vec<u8>>,
) -> Result<Reply, RuntimeError> {
    let (headers, base) = {
        let guard = state.0.lock();
        (headers_of(&guard.headers), guard.base_address.clone())
    };
    let base_option = if base.is_empty() {
        None
    } else {
        Some(base.as_str())
    };
    let request = Request {
        method: method.to_owned(),
        url: absolute_url(base_option, url)?,
        headers,
        body,
        timeout_seconds: 100.0,
        follow_redirects: true,
        max_redirects: 10,
        verify_tls: !accept_any_certificate(),
    };
    let reply = perform(cx, &request)?;
    let response_headers = request_headers(reply.headers.clone())?;
    state.0.lock().response_headers = response_headers;
    if reply.status >= 400 {
        return Err(web_error(reply.status));
    }
    Ok(reply)
}

/// Downloads the URL into the file.
fn download_file(
    cx: &mut dyn CallContext,
    state: &WebClientData,
    url: &str,
    path: &str,
) -> Result<(), RuntimeError> {
    let (headers, base) = {
        let guard = state.0.lock();
        (headers_of(&guard.headers), guard.base_address.clone())
    };
    let base_option = if base.is_empty() {
        None
    } else {
        Some(base.as_str())
    };
    let address = absolute_url(base_option, url)?;
    let target = fs_path(cx, path);
    let shown = target.to_string_lossy().into_owned();
    let mut program = format!(
        "http.download {} {} resume: false",
        nurt_string(&address),
        nurt_string(&shown)
    );
    if !headers.is_empty() {
        let pairs: Vec<String> = headers
            .iter()
            .map(|(key, value)| format!("{}: {}", nurt_string(key), nurt_string(value)))
            .collect();
        program.push_str(&format!(" headers: {{{}}}", pairs.join(", ")));
    }
    if run_gateway(cx, &program)?.is_some() {
        return Ok(());
    }
    let request = Request {
        method: "GET".to_owned(),
        url: address,
        headers,
        body: None,
        timeout_seconds: 300.0,
        follow_redirects: true,
        max_redirects: 10,
        verify_tls: !accept_any_certificate(),
    };
    let reply = direct_request(&request)?;
    if reply.status >= 400 {
        return Err(web_error(reply.status));
    }
    write_file(cx, &target, &reply.body, false)
}

/// Returns the body to upload from the arguments.
fn upload_body(
    cx: &mut dyn CallContext,
    state: &WebClientData,
    args: &[Value],
) -> Result<(String, String, Vec<u8>), RuntimeError> {
    let (method_arg, rest) = match args {
        [url, method, data] => (Some(method), (url, data)),
        [url, data] => (None, (url, data)),
        _ => return Err(crate::util::no_overload("Upload", args.len())),
    };
    let url = text_arg(cx, rest.0);
    let method = method_arg.map_or_else(|| "POST".to_owned(), |m| text_arg(cx, m));
    let encoding = state.0.lock().encoding;
    let body = match rest.1 {
        Value::Array(_) => to_bytes(cx, rest.1)?,
        other => encoding.encode(&text_arg(cx, other)),
    };
    Ok((method, url, body))
}

/// `System.Net.WebClient`.
pub(crate) struct WebClientModule;

impl Module for WebClientModule {
    /// Constructs the web client from the arguments.
    fn construct(&self, ty: &BclType, args: &[Value], _cx: &mut dyn CallContext) -> ValueResult {
        if !args.is_empty() {
            return Err(no_ctor(&ty.name));
        }
        make(
            &ty.name,
            WebClientData(Mutex::new(WebClientState {
                headers: new_headers("System.Net.WebHeaderCollection", Vec::new())?,
                base_address: String::new(),
                encoding: EncData::UTF8,
                response_headers: Value::Null,
            })),
        )
    }

    /// Returns the value of the property with the name.
    fn obj_get(&self, obj: &BclObject, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        let Some(data) = obj.data::<WebClientData>() else {
            return Ok(None);
        };
        let state = data.0.lock();
        Ok(match name {
            "headers" => Some(state.headers.clone()),
            "responseheaders" => Some(state.response_headers.clone()),
            "baseaddress" => Some(Value::string(state.base_address.as_str())),
            "usedefaultcredentials" => Some(Value::Bool(false)),
            _ => None,
        })
    }

    /// Sets the property with the name to the value.
    fn obj_set(
        &self,
        obj: &BclObject,
        name: &str,
        value: Value,
        cx: &mut dyn CallContext,
    ) -> Result<bool, RuntimeError> {
        let Some(data) = obj.data::<WebClientData>() else {
            return Ok(false);
        };
        match name {
            "baseaddress" => {
                data.0.lock().base_address = text_arg(cx, &value);
                Ok(true)
            }
            "encoding" => {
                let encoding = encoding_arg(cx, &value)?;
                data.0.lock().encoding = encoding;
                Ok(true)
            }
            "credentials" | "proxy" | "usedefaultcredentials" | "cachepolicy" => Ok(true),
            _ => Ok(false),
        }
    }

    /// Calls the method with the name on the object.
    fn obj_call(
        &self,
        obj: &BclObject,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Some(data) = obj.data::<WebClientData>() else {
            return Ok(None);
        };
        match (name, args.len()) {
            ("downloadstring" | "downloadstringtaskasync", 1) => {
                let url = text_arg(cx, &arg(args, 0));
                let reply = web_request(cx, data, "GET", &url, None)?;
                let encoding = data.0.lock().encoding;
                let text = encoding.decode(&reply.body);
                finish(name, "downloadstring", Value::string(text))
            }
            ("downloaddata" | "downloaddatataskasync", 1) => {
                let url = text_arg(cx, &arg(args, 0));
                let reply = web_request(cx, data, "GET", &url, None)?;
                finish(name, "downloaddata", byte_array(cx, &reply.body))
            }
            ("downloadfile" | "downloadfiletaskasync", 2) => {
                let url = text_arg(cx, &arg(args, 0));
                let path = text_arg(cx, &arg(args, 1));
                download_file(cx, data, &url, &path)?;
                finish(name, "downloadfile", Value::AutomationNull)
            }
            (
                "uploadstring" | "uploaddata" | "uploadstringtaskasync" | "uploaddatataskasync",
                2 | 3,
            ) => {
                let (method, url, body) = upload_body(cx, data, args)?;
                let reply = web_request(cx, data, &method, &url, Some(body))?;
                if name.starts_with("uploadstring") {
                    let encoding = data.0.lock().encoding;
                    let text = encoding.decode(&reply.body);
                    finish(name, "uploadstring", Value::string(text))
                } else {
                    finish(name, "uploaddata", byte_array(cx, &reply.body))
                }
            }
            _ => Ok(None),
        }
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("DownloadString", "string DownloadString(string address)"),
                ("DownloadData", "byte[] DownloadData(string address)"),
                (
                    "DownloadFile",
                    "void DownloadFile(string address, string fileName)",
                ),
                (
                    "UploadString",
                    "string UploadString(string address, string data)",
                ),
                (
                    "UploadData",
                    "byte[] UploadData(string address, byte[] data)",
                ),
                (
                    "DownloadStringTaskAsync",
                    "System.Threading.Tasks.Task DownloadStringTaskAsync(string address)",
                ),
                (
                    "DownloadFileTaskAsync",
                    "System.Threading.Tasks.Task DownloadFileTaskAsync(string address, string fileName)",
                ),
                ("Dispose", "void Dispose()"),
                (
                    "Headers",
                    "System.Net.WebHeaderCollection Headers {get;set;}",
                ),
                (
                    "ResponseHeaders",
                    "System.Net.WebHeaderCollection ResponseHeaders {get;}",
                ),
                ("BaseAddress", "string BaseAddress {get;set;}"),
                ("Encoding", "System.Text.Encoding Encoding {get;set;}"),
            ],
            false,
        )
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
