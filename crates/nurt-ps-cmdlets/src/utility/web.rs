// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::utility::web
// Responsibility:   Invoke-WebRequest and Invoke-RestMethod through the http.request and http.download commands.
// Dependencies:     nurt_ps_runtime, serde_json
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `Invoke-WebRequest` and `Invoke-RestMethod`.
//!
//! A request runs as `http.request` of the engine; a download of a file with
//! the method `GET` and no body runs as `http.download`, so that it is
//! recorded and reverted by `nurt undo`. The response of `Invoke-WebRequest`
//! has `StatusCode`, `StatusDescription`, `Content`, `RawContent`, `Headers`
//! and `RawContentLength`; `Invoke-RestMethod` returns the parsed body
//! (JSON as objects, XML as an `XmlDocument` when the session has one, text
//! as a string).

use nurt_ps_runtime::cmdlet::ConfirmImpact;
use nurt_ps_runtime::{
    CmdletContext, CommandRegistry, ErrorCategory, Platform, PsHashtable, RuntimeError, Value,
};

use crate::clixml::base64_encode;
use crate::paths::expand_one;
use crate::program::{Prog, duration_text};
use crate::support::{
    Args, Flow, Run, Spec, ji64, jstr, nothing, p, plain_variable, run_change, run_nurt, sw,
    unsupported,
};
use crate::utility::content::read_text;
use crate::utility::json::{json_to_value, to_json_text};
use crate::utility::misc::resolve_type;
use crate::utility::secure::{credential_parts, secure_text};
use crate::values::custom_typed;

const MODULE: &str = "Microsoft.PowerShell.Utility";

/// Returns the parameters of the web cmdlets.
fn web_params() -> Vec<nurt_ps_runtime::ParameterSpec> {
    vec![
        p("Uri", "string").position(0).mandatory(),
        p("Method", "string").position(1).one_of(&[
            "Default", "Get", "Head", "Post", "Put", "Delete", "Options", "Patch", "Merge", "Trace",
        ]),
        p("Headers", "hashtable"),
        p("Body", "object"),
        p("ContentType", "string"),
        p("InFile", "string"),
        p("OutFile", "string"),
        sw("PassThru"),
        p("UserAgent", "string"),
        p("TimeoutSec", "int"),
        sw("SkipCertificateCheck"),
        sw("SkipHttpErrorCheck"),
        p("Credential", "object"),
        sw("UseDefaultCredentials"),
        p("Authentication", "string").one_of(&["None", "Basic", "Bearer", "OAuth"]),
        p("Token", "object"),
        p("Form", "hashtable"),
        p("MaximumRedirection", "int"),
        sw("AllowUnencryptedAuthentication"),
        p("Proxy", "string"),
        p("WebSession", "object"),
        p("SessionVariable", "string"),
        sw("Resume"),
    ]
}

/// Registers the cmdlets of the module.
pub(crate) fn register(registry: &mut CommandRegistry, platform: Platform) {
    Spec::new(
        "Invoke-WebRequest",
        MODULE,
        "Gets content from a web page on the Internet.",
    )
    .aliases(&["iwr"])
    .should_process(ConfirmImpact::Medium)
    .params(web_params())
    .add(registry, platform, || {
        Flow::boxed((), web_request_step, nothing)
    });

    let mut rest = web_params();
    rest.push(p("ResponseHeadersVariable", "string"));
    rest.push(p("StatusCodeVariable", "string"));
    Spec::new(
        "Invoke-RestMethod",
        MODULE,
        "Sends an HTTP or HTTPS request to a RESTful web service.",
    )
    .aliases(&["irm"])
    .should_process(ConfirmImpact::Medium)
    .params(rest)
    .add(registry, platform, || {
        Flow::boxed((), rest_method_step, nothing)
    });
}

/// Returns the reason phrase of the HTTP status.
fn reason_phrase(status: i64) -> &'static str {
    match status {
        200 => "OK",
        201 => "Created",
        202 => "Accepted",
        204 => "No Content",
        301 => "Moved Permanently",
        302 => "Found",
        304 => "Not Modified",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        408 => "Request Timeout",
        409 => "Conflict",
        410 => "Gone",
        429 => "Too Many Requests",
        500 => "Internal Server Error",
        501 => "Not Implemented",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        504 => "Gateway Timeout",
        _ => "",
    }
}

/// Converts the header name to title case.
fn title_case(name: &str) -> String {
    name.split('-')
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => format!("{}{}", first.to_ascii_uppercase(), chars.as_str()),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join("-")
}

/// Encodes the text with percent encoding.
fn percent_encode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            b' ' => out.push('+'),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

/// The request prepared from the parameters of a web cmdlet.
struct Prepared {
    url: String,
    method: String,
    headers: Vec<(String, String)>,
    body: Option<String>,
    timeout: Option<i64>,
    verify_tls: bool,
    redirects: Option<i64>,
    out_file: Option<String>,
}

/// Returns the HTTP method of the request.
fn method_of(cx: &mut dyn CmdletContext, args: &Args) -> Result<String, RuntimeError> {
    let text = args
        .text(cx, "Method")
        .unwrap_or_else(|| "Get".to_owned())
        .to_ascii_lowercase();
    match text.as_str() {
        "default" => Ok("get".to_owned()),
        "get" | "head" | "post" | "put" | "patch" | "delete" | "options" => Ok(text),
        other => Err(unsupported(&format!("The HTTP method {other}"))),
    }
}

/// Sets the header and replaces an existing one.
fn set_header(headers: &mut Vec<(String, String)>, name: &str, value: String) {
    if let Some(slot) = headers
        .iter_mut()
        .find(|(existing, _)| existing.eq_ignore_ascii_case(name))
    {
        slot.1 = value;
    } else {
        headers.push((name.to_owned(), value));
    }
}

/// Returns the body of the request and updates the headers.
fn body_of(
    cx: &mut dyn CmdletContext,
    args: &Args,
    headers: &mut Vec<(String, String)>,
) -> Result<Option<String>, RuntimeError> {
    if args.has("Form") {
        return Err(unsupported("Multipart form data (-Form)"));
    }
    if let Some(file) = args.text(cx, "InFile") {
        let expanded = expand_one(cx, &file, false)?;
        let Some(path) = expanded.paths.first().cloned() else {
            return Err(crate::support::not_found(&expanded.pattern));
        };
        return Ok(Some(read_text(cx, &path, None)?));
    }
    let Some(body) = args.value("Body") else {
        return Ok(None);
    };
    match &body {
        Value::Hashtable(table) => {
            let mut pairs: Vec<String> = Vec::new();
            for (key, stored) in table.entries() {
                let name = cx.to_text(&key);
                let text = cx.to_text(&stored);
                pairs.push(format!(
                    "{}={}",
                    percent_encode(&name),
                    percent_encode(&text)
                ));
            }
            if !headers
                .iter()
                .any(|(name, _)| name.eq_ignore_ascii_case("Content-Type"))
            {
                set_header(
                    headers,
                    "Content-Type",
                    "application/x-www-form-urlencoded".to_owned(),
                );
            }
            Ok(Some(pairs.join("&")))
        }
        Value::String(text) => Ok(Some(text.to_string())),
        Value::Object(_) | Value::Array(_) => {
            let json = to_json_text(cx, std::slice::from_ref(&body), 2, true, false)?;
            Ok(Some(json))
        }
        other => Ok(Some(cx.to_text(other))),
    }
}

/// Prepares the request from the arguments.
fn prepare(cx: &mut dyn CmdletContext, args: &Args) -> Result<Prepared, RuntimeError> {
    let url = args.text(cx, "Uri").unwrap_or_default();
    let method = method_of(cx, args)?;
    let mut headers: Vec<(String, String)> = Vec::new();
    if let Some(Value::Hashtable(table)) = args.value("Headers") {
        for (key, stored) in table.entries() {
            let name = cx.to_text(&key);
            let text = cx.to_text(&stored);
            headers.push((name, text));
        }
    }
    if let Some(agent) = args.text(cx, "UserAgent") {
        set_header(&mut headers, "User-Agent", agent);
    }
    if let Some(content_type) = args.text(cx, "ContentType") {
        set_header(&mut headers, "Content-Type", content_type);
    }
    let authentication = args
        .text(cx, "Authentication")
        .unwrap_or_else(|| "None".to_owned())
        .to_ascii_lowercase();
    match authentication.as_str() {
        "bearer" | "oauth" => {
            let token = match args.value("Token") {
                Some(value) => secure_text(&value).unwrap_or_else(|| cx.to_text(&value)),
                None => {
                    return Err(RuntimeError::argument(
                        "The cmdlet cannot run because the following parameter is missing: Token.",
                    )
                    .with_id("MissingToken"));
                }
            };
            set_header(&mut headers, "Authorization", format!("Bearer {token}"));
        }
        "basic" => {
            let credential = args.value("Credential").ok_or_else(|| {
                RuntimeError::argument(
                    "The cmdlet cannot run because the following parameter is missing: Credential.",
                )
                .with_id("MissingCredential")
            })?;
            if let Some((user, password)) = credential_parts(cx, &credential)? {
                let encoded = base64_encode(format!("{user}:{password}").as_bytes());
                set_header(&mut headers, "Authorization", format!("Basic {encoded}"));
            }
        }
        _ => {
            if let Some(credential) = args.value("Credential")
                && let Some((user, password)) = credential_parts(cx, &credential)?
            {
                let encoded = base64_encode(format!("{user}:{password}").as_bytes());
                set_header(&mut headers, "Authorization", format!("Basic {encoded}"));
            }
        }
    }
    let body = body_of(cx, args, &mut headers)?;
    Ok(Prepared {
        url,
        method,
        headers,
        body,
        timeout: args.int("TimeoutSec").filter(|seconds| *seconds > 0),
        verify_tls: !args.flag("SkipCertificateCheck"),
        redirects: args.int("MaximumRedirection"),
        out_file: args.text(cx, "OutFile"),
    })
}

/// Builds the program that sends the request.
fn request_program(prepared: &Prepared, save: Option<&str>) -> Prog {
    let mut program = Prog::new("http.request")
        .arg(&prepared.url)
        .opt_raw("method", &prepared.method);
    if !prepared.headers.is_empty() {
        program = program.opt_map("headers", &prepared.headers);
    }
    if let Some(body) = &prepared.body {
        program = program.opt("body", body);
    }
    if let Some(path) = save {
        program = program.opt("save", path);
    }
    if let Some(seconds) = prepared.timeout {
        program = program.opt_raw("timeout", &duration_text(seconds * 1000));
    }
    if !prepared.verify_tls {
        program = program.opt_bool("verify_tls", false);
    }
    if let Some(limit) = prepared.redirects {
        if limit == 0 {
            program = program.opt_bool("follow_redirects", false);
        } else {
            program = program.opt_int("max_redirects", limit);
        }
    }
    program
}

/// Builds the program that downloads the response to the path.
fn download_program(prepared: &Prepared, path: &str) -> Prog {
    let mut program = Prog::new("http.download").arg(&prepared.url).arg(path);
    if !prepared.headers.is_empty() {
        program = program.opt_map("headers", &prepared.headers);
    }
    if let Some(seconds) = prepared.timeout {
        program = program.opt_raw("timeout", &duration_text(seconds * 1000));
    }
    program
}

/// Builds the error for the HTTP status.
fn http_error(status: i64, url: &str) -> RuntimeError {
    let phrase = reason_phrase(status);
    let shown = if phrase.is_empty() {
        format!("Response status code does not indicate success: {status}.")
    } else {
        format!("Response status code does not indicate success: {status} ({phrase}).")
    };
    RuntimeError::new("Microsoft.PowerShell.Commands.HttpResponseException", shown)
        .with_id("WebCmdletWebResponseException")
        .with_category(ErrorCategory::InvalidOperation)
        .with_target(Value::from(url))
}

/// What the engine answered.
struct Answer {
    status: i64,
    headers: Vec<(String, String)>,
    body: String,
    url: String,
    bytes: i64,
    saved: bool,
}

/// Builds the answer from the record of the response.
fn answer_of(record: &serde_json::Value, prepared: &Prepared) -> Answer {
    let mut headers = Vec::new();
    if let Some(map) = record.get("headers").and_then(|v| v.as_object()) {
        for (name, value) in map {
            let text = match value {
                serde_json::Value::String(text) => text.clone(),
                serde_json::Value::Array(items) => items
                    .iter()
                    .filter_map(|item| item.as_str())
                    .collect::<Vec<_>>()
                    .join(", "),
                other => other.to_string(),
            };
            headers.push((title_case(name), text));
        }
    }
    Answer {
        status: ji64(record, "status").unwrap_or(0),
        headers,
        body: jstr(record, "body").unwrap_or_default(),
        url: jstr(record, "final_url")
            .or_else(|| jstr(record, "url"))
            .unwrap_or_else(|| prepared.url.clone()),
        bytes: ji64(record, "bytes").unwrap_or(0),
        saved: record.get("saved").is_some_and(|v| !v.is_null()),
    }
}

/// Performs the request and returns the answer.
fn perform(
    cx: &mut dyn CmdletContext,
    args: &Args,
) -> Result<Option<(Answer, Prepared)>, RuntimeError> {
    let prepared = prepare(cx, args)?;
    let target = prepared.url.clone();
    let action = format!("{} {}", prepared.method.to_uppercase(), prepared.url);
    if let Some(out) = &prepared.out_file {
        let expanded = expand_one(cx, out, false)?;
        let path = expanded
            .paths
            .first()
            .cloned()
            .unwrap_or_else(|| cx.resolve_path(out).to_string_lossy().into_owned());
        let simple = prepared.method == "get" && prepared.body.is_none() && !args.flag("PassThru");
        let program = if simple {
            download_program(&prepared, &path)
        } else {
            request_program(&prepared, Some(&path))
        };
        let result = run_change(cx, &target, &action, &program.text())?;
        let Some(result) = result else {
            return Ok(None);
        };
        if simple {
            let answer = Answer {
                status: 200,
                headers: Vec::new(),
                body: String::new(),
                url: prepared.url.clone(),
                bytes: 0,
                saved: true,
            };
            return Ok(Some((answer, prepared)));
        }
        let record = result
            .records
            .first()
            .cloned()
            .unwrap_or(serde_json::Value::Null);
        let answer = answer_of(&record, &prepared);
        return Ok(Some((answer, prepared)));
    }
    let program = request_program(&prepared, None);
    if !cx.should_process(&target, &action)? {
        return Ok(None);
    }
    let result = run_nurt(cx, &program.text(), false)?;
    let record = result
        .records
        .first()
        .cloned()
        .unwrap_or(serde_json::Value::Null);
    let answer = answer_of(&record, &prepared);
    Ok(Some((answer, prepared)))
}

/// Builds the hashtable of the headers of the answer.
fn headers_table(answer: &Answer) -> Value {
    let table = PsHashtable::new(false);
    for (name, value) in &answer.headers {
        table.insert(
            Value::from(name.as_str()),
            Value::array(vec![Value::from(value.as_str())]),
        );
    }
    Value::Hashtable(table)
}

/// Returns the raw text of the answer.
fn raw_content(answer: &Answer) -> String {
    let mut text = format!(
        "HTTP/1.1 {} {}\n",
        answer.status,
        reason_phrase(answer.status)
    );
    for (name, value) in &answer.headers {
        text.push_str(&format!("{name}: {value}\n"));
    }
    text.push('\n');
    text.push_str(&answer.body);
    text
}

/// Builds the web response object of the answer.
fn web_response(answer: &Answer) -> Value {
    let base = custom_typed(
        &["System.Net.Http.HttpResponseMessage", "System.Object"],
        vec![
            (
                "StatusCode",
                Value::Int32(num_traits::AsPrimitive::<i32>::as_(answer.status)),
            ),
            ("ReasonPhrase", Value::from(reason_phrase(answer.status))),
            (
                "IsSuccessStatusCode",
                Value::Bool((200..300).contains(&answer.status)),
            ),
            ("ResponseUri", Value::from(answer.url.as_str())),
        ],
    );
    let content = if answer.saved && answer.body.is_empty() {
        Value::Null
    } else {
        Value::from(answer.body.as_str())
    };
    custom_typed(
        &[
            "Microsoft.PowerShell.Commands.BasicHtmlWebResponseObject",
            "Microsoft.PowerShell.Commands.WebResponseObject",
            "System.Object",
        ],
        vec![
            ("BaseResponse", base),
            ("Content", content),
            (
                "StatusCode",
                Value::Int32(num_traits::AsPrimitive::<i32>::as_(answer.status)),
            ),
            (
                "StatusDescription",
                Value::from(reason_phrase(answer.status)),
            ),
            ("RawContent", Value::from(raw_content(answer))),
            ("Headers", headers_table(answer)),
            (
                "RawContentLength",
                Value::Int64(
                    answer
                        .bytes
                        .max(num_traits::AsPrimitive::<i64>::as_(answer.body.len())),
                ),
            ),
            ("Images", Value::array(Vec::new())),
            ("InputFields", Value::array(Vec::new())),
            ("Links", Value::array(Vec::new())),
        ],
    )
}

/// Implements the Invoke-WebRequest cmdlet.
fn web_request_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let Some((answer, prepared)) = perform(cx, args)? else {
        return Ok(());
    };
    if answer.status >= 400 && !args.flag("SkipHttpErrorCheck") {
        return Err(http_error(answer.status, &prepared.url));
    }
    if prepared.out_file.is_some() && !args.flag("PassThru") {
        return Ok(());
    }
    cx.write_object(web_response(&answer))
}

/// Returns the content type of the answer.
fn content_type_of(answer: &Answer) -> String {
    answer
        .headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("Content-Type"))
        .map(|(_, value)| value.to_ascii_lowercase())
        .unwrap_or_default()
}

/// Parses the text as an XML value.
fn parse_xml_value(cx: &mut dyn CmdletContext, text: &str) -> Value {
    let Some(ty) = resolve_type(cx, "System.Xml.XmlDocument") else {
        return Value::from(text);
    };
    match ty.construct(&[], cx) {
        Ok(document) => {
            if let Value::Instance(instance) = &document
                && instance
                    .invoke_method("LoadXml", &[Value::from(text)], cx)
                    .is_ok()
            {
                return document;
            }
            Value::from(text)
        }
        Err(_) => Value::from(text),
    }
}

/// Implements the Invoke-RestMethod cmdlet.
fn rest_method_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let Some((answer, prepared)) = perform(cx, args)? else {
        return Ok(());
    };
    if let Some(name) = args.text(cx, "StatusCodeVariable") {
        cx.session().set_variable(
            &name,
            Value::Int32(num_traits::AsPrimitive::<i32>::as_(answer.status)),
            &plain_variable(),
        )?;
    }
    if let Some(name) = args.text(cx, "ResponseHeadersVariable") {
        let table = PsHashtable::new(false);
        for (header, value) in &answer.headers {
            table.insert(
                Value::from(header.as_str()),
                Value::array(vec![Value::from(value.as_str())]),
            );
        }
        cx.session()
            .set_variable(&name, Value::Hashtable(table), &plain_variable())?;
    }
    if answer.status >= 400 && !args.flag("SkipHttpErrorCheck") {
        return Err(http_error(answer.status, &prepared.url));
    }
    if prepared.out_file.is_some() {
        if args.flag("PassThru") {
            return cx.write_object(Value::from(answer.body.as_str()));
        }
        return Ok(());
    }
    let content_type = content_type_of(&answer);
    let body = answer.body.trim();
    if content_type.contains("json")
        || (content_type.is_empty() && (body.starts_with('{') || body.starts_with('[')))
    {
        if body.is_empty() {
            return Ok(());
        }
        return match serde_json::from_str::<serde_json::Value>(body) {
            Ok(json) => match json_to_value(&json, false) {
                Value::Array(array) => cx.write_enumerated(array.to_vec()),
                other => cx.write_object(other),
            },
            Err(_) => cx.write_object(Value::from(answer.body.as_str())),
        };
    }
    if content_type.contains("xml") {
        let document = parse_xml_value(cx, &answer.body);
        return cx.write_object(document);
    }
    if answer.body.is_empty() {
        return Ok(());
    }
    cx.write_object(Value::from(answer.body.as_str()))
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
