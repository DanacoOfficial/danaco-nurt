// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-net::serve::spec
// Responsibility:   Parameters of one call of `http.serve`, read and validated from the bound arguments.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.6, 2026-12-03
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Parameters of one call of `http.serve`, read and validated from the bound
//! arguments.

use std::path::PathBuf;
use std::time::Duration;

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::report::{Irreversible, IrreversibleEntry};
use nurt_contracts::stage::{BoundArgs, NetworkTarget};
use nurt_contracts::value::Value;

use super::http_wire::{is_header_value, is_token};

/// Name of the command in the catalog.
pub(super) const COMMAND: &str = "http.serve";

pub(super) const PARAM_PORT: &str = "port";
pub(super) const PARAM_HOST: &str = "host";
pub(super) const PARAM_ROOT: &str = "root";
pub(super) const PARAM_INDEX: &str = "index";
pub(super) const PARAM_HANDLER: &str = "handler";
pub(super) const PARAM_WEBSOCKET: &str = "websocket";
pub(super) const PARAM_WS_PATH: &str = "ws_path";
pub(super) const PARAM_ON_LISTEN: &str = "on_listen";
pub(super) const PARAM_CERT: &str = "cert";
pub(super) const PARAM_KEY: &str = "key";
pub(super) const PARAM_MAX_BODY: &str = "max_body";
pub(super) const PARAM_MAX_RESPONSE: &str = "max_response";
pub(super) const PARAM_MAX_MESSAGE: &str = "max_message";
pub(super) const PARAM_MAX_CONNECTIONS: &str = "max_connections";
pub(super) const PARAM_RATE_LIMIT: &str = "rate_limit";
pub(super) const PARAM_REQUEST_TIMEOUT: &str = "request_timeout";
pub(super) const PARAM_HANDLER_TIMEOUT: &str = "handler_timeout";
pub(super) const PARAM_HEADERS: &str = "headers";
pub(super) const PARAM_MAX_REQUESTS: &str = "max_requests";
pub(super) const PARAM_DURATION: &str = "duration";

const DEFAULT_HOST: &str = "127.0.0.1";
const DEFAULT_INDEX: &str = "index.html";
const DEFAULT_WS_PATH: &str = "/ws";
const DEFAULT_MAX_BODY: u64 = 1 << 20;
const DEFAULT_MAX_RESPONSE: u64 = 16 << 20;
const DEFAULT_MAX_MESSAGE: u64 = 1 << 20;
const DEFAULT_MAX_CONNECTIONS: u64 = 256;
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);

/// The parameters of one call.
#[derive(Debug, Clone)]
pub(super) struct Spec {
    /// Address to bind: a host name or an IP address.
    pub(super) host: String,
    /// Port to bind; 0 lets the system pick one.
    pub(super) port: u16,
    /// Directory of static files.
    pub(super) root: Option<PathBuf>,
    /// File served for a request of a directory.
    pub(super) index: String,
    /// The call has a `handler` pipeline.
    pub(super) has_handler: bool,
    /// The call has a `websocket` pipeline.
    pub(super) has_websocket: bool,
    /// The call has an `on_listen` pipeline.
    pub(super) has_on_listen: bool,
    /// Path of the WebSocket endpoint.
    pub(super) ws_path: String,
    /// Certificate chain of the server, PEM.
    pub(super) cert: Option<PathBuf>,
    /// Private key of the server, PEM.
    pub(super) key: Option<PathBuf>,
    /// Largest request body, in bytes.
    pub(super) max_body: usize,
    /// Largest response body held in memory, in bytes.
    pub(super) max_response: usize,
    /// Largest WebSocket message, in bytes.
    pub(super) max_message: usize,
    /// Connections served at the same time.
    pub(super) max_connections: usize,
    /// Requests of one address per minute; 0 for no limit.
    pub(super) rate_limit: usize,
    /// Time in which a request must arrive and a response must be written.
    pub(super) request_timeout: Duration,
    /// Time a handler pipeline may run for one request or message.
    pub(super) handler_timeout: Duration,
    /// Headers added to every response that does not set them.
    pub(super) headers: Vec<(String, String)>,
    /// Number of responses after which the server stops; 0 for no limit.
    pub(super) max_requests: u64,
    /// Time after which the server stops.
    pub(super) lifetime: Option<Duration>,
}

fn invalid(name: &str, reason: impl std::fmt::Display) -> Error {
    Error::new(
        ErrorCode::InvalidValue,
        format!("`{COMMAND}` does not accept this `{name}`: {reason}"),
    )
}

fn wrong_type(name: &str, expected: &str, found: &Value) -> Error {
    Error::new(
        ErrorCode::Type,
        format!(
            "`{COMMAND}` takes {expected} for `{name}`, found {}",
            found.type_name()
        ),
    )
}

fn text_param<'a>(args: &'a BoundArgs, name: &str) -> Result<Option<&'a str>> {
    match args.value(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Text(text) | Value::Path(text)) => Ok(Some(text)),
        Some(other) => Err(wrong_type(name, "text", other)),
    }
}

fn count_param(args: &BoundArgs, name: &str, default: u64) -> Result<u64> {
    match args.value(name) {
        None | Some(Value::Null) => Ok(default),
        Some(Value::Int(number)) => {
            u64::try_from(*number).map_err(|_| invalid(name, "it must not be negative"))
        }
        Some(other) => Err(wrong_type(name, "an integer", other)),
    }
}

fn size_param(args: &BoundArgs, name: &str, default: u64) -> Result<usize> {
    let bytes = match args.value(name) {
        None | Some(Value::Null) => default,
        Some(Value::Size(size)) => size.bytes(),
        Some(Value::Int(number)) => {
            u64::try_from(*number).map_err(|_| invalid(name, "it must not be negative"))?
        }
        Some(other) => return Err(wrong_type(name, "a size", other)),
    };
    if bytes == 0 {
        return Err(invalid(name, "it must be larger than zero"));
    }
    Ok(usize::try_from(bytes).unwrap_or(usize::MAX))
}

fn duration_param(args: &BoundArgs, name: &str) -> Result<Option<Duration>> {
    match args.value(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Duration(duration)) => duration
            .to_std()
            .filter(|duration| !duration.is_zero())
            .map(Some)
            .ok_or_else(|| invalid(name, "it must be longer than zero")),
        Some(other) => Err(wrong_type(name, "a duration", other)),
    }
}

fn port_param(args: &BoundArgs) -> Result<u16> {
    match args.value(PARAM_PORT) {
        Some(Value::Int(number)) => u16::try_from(*number).map_err(|_| {
            invalid(
                PARAM_PORT,
                format!("{number} is not a port from 0 to 65535"),
            )
        }),
        Some(other) => Err(wrong_type(PARAM_PORT, "an integer", other)),
        None => Err(Error::new(
            ErrorCode::MissingParam,
            format!("`{COMMAND}` needs a `port`; 0 lets the system pick one"),
        )
        .with_fix(format!("{COMMAND} 8080 root: \"/srv/www\""))),
    }
}

fn headers_param(args: &BoundArgs) -> Result<Vec<(String, String)>> {
    let fields = match args.value(PARAM_HEADERS) {
        None | Some(Value::Null) => return Ok(Vec::new()),
        Some(Value::Map(fields)) => fields,
        Some(other) => return Err(wrong_type(PARAM_HEADERS, "a map of text", other)),
    };
    let mut headers = Vec::with_capacity(fields.len());
    for (name, value) in fields {
        let Value::Text(text) = value else {
            return Err(wrong_type(PARAM_HEADERS, "text for every header", value));
        };
        if !is_token(name) || !is_header_value(text) {
            return Err(invalid(
                PARAM_HEADERS,
                format!("`{name}` is not a valid header"),
            ));
        }
        headers.push((name.clone(), text.clone()));
    }
    Ok(headers)
}

impl Spec {
    /// Reads and validates the parameters.
    ///
    /// # Errors
    ///
    /// Fails with `E_MISSING_PARAM` when the port or every way to answer a
    /// request is missing or `cert` and `key` are not given together, with
    /// `E_INVALID_VALUE` for a value that is out of range or malformed and
    /// with `E_TYPE` for a value of another type.
    pub(super) fn from_args(args: &BoundArgs) -> Result<Self> {
        let port = port_param(args)?;
        let host = text_param(args, PARAM_HOST)?
            .unwrap_or(DEFAULT_HOST)
            .to_owned();
        if host.is_empty() || host.contains(char::is_whitespace) {
            return Err(invalid(PARAM_HOST, "it must be a host name or an address"));
        }
        let index = text_param(args, PARAM_INDEX)?
            .unwrap_or(DEFAULT_INDEX)
            .to_owned();
        if index.is_empty() || index.contains(['/', '\\']) {
            return Err(invalid(PARAM_INDEX, "it must be the name of a file"));
        }
        let ws_path = text_param(args, PARAM_WS_PATH)?
            .unwrap_or(DEFAULT_WS_PATH)
            .to_owned();
        if !ws_path.starts_with('/') {
            return Err(invalid(PARAM_WS_PATH, "it must start with `/`"));
        }
        let root = text_param(args, PARAM_ROOT)?.map(PathBuf::from);
        let has_handler = args.pipeline(PARAM_HANDLER).is_some();
        let has_websocket = args.pipeline(PARAM_WEBSOCKET).is_some();
        if root.is_none() && !has_handler && !has_websocket {
            return Err(Error::new(
                ErrorCode::MissingParam,
                format!("`{COMMAND}` needs `root`, `handler` or `websocket` to answer requests"),
            )
            .with_fix(format!("{COMMAND} 8080 root: \"/srv/www\"")));
        }
        let cert = text_param(args, PARAM_CERT)?.map(PathBuf::from);
        let key = text_param(args, PARAM_KEY)?.map(PathBuf::from);
        if cert.is_some() != key.is_some() {
            return Err(Error::new(
                ErrorCode::MissingParam,
                format!("`{COMMAND}` needs both `cert` and `key` for TLS"),
            ));
        }
        let max_connections = count_param(args, PARAM_MAX_CONNECTIONS, DEFAULT_MAX_CONNECTIONS)?;
        if max_connections == 0 {
            return Err(invalid(PARAM_MAX_CONNECTIONS, "it must be at least 1"));
        }
        Ok(Self {
            host,
            port,
            root,
            index,
            has_handler,
            has_websocket,
            has_on_listen: args.pipeline(PARAM_ON_LISTEN).is_some(),
            ws_path,
            cert,
            key,
            max_body: size_param(args, PARAM_MAX_BODY, DEFAULT_MAX_BODY)?,
            max_response: size_param(args, PARAM_MAX_RESPONSE, DEFAULT_MAX_RESPONSE)?,
            max_message: size_param(args, PARAM_MAX_MESSAGE, DEFAULT_MAX_MESSAGE)?,
            max_connections: usize::try_from(max_connections).unwrap_or(usize::MAX),
            rate_limit: usize::try_from(count_param(args, PARAM_RATE_LIMIT, 0)?)
                .unwrap_or(usize::MAX),
            request_timeout: duration_param(args, PARAM_REQUEST_TIMEOUT)?
                .unwrap_or(DEFAULT_TIMEOUT),
            handler_timeout: duration_param(args, PARAM_HANDLER_TIMEOUT)?
                .unwrap_or(DEFAULT_TIMEOUT),
            headers: headers_param(args)?,
            max_requests: count_param(args, PARAM_MAX_REQUESTS, 0)?,
            lifetime: duration_param(args, PARAM_DURATION)?,
        })
    }

    /// Whether the server speaks TLS.
    pub(super) fn secure(&self) -> bool {
        self.cert.is_some()
    }

    /// The endpoint that the call binds, as the static check reports it.
    pub(super) fn target(&self) -> NetworkTarget {
        NetworkTarget {
            scheme: if self.secure() { "https" } else { "http" }.to_owned(),
            host: self.host.clone(),
            port: Some(self.port),
            url: None,
        }
    }

    /// The effect that cannot be taken back: the server answers the network.
    pub(super) fn irreversible(&self) -> IrreversibleEntry {
        let mut entry = IrreversibleEntry::new(Irreversible::Network);
        entry.detail = Some(format!(
            "{} listen {}:{}",
            if self.secure() { "https" } else { "http" },
            self.host,
            self.port
        ));
        entry
    }

    /// The paths the call names.
    pub(super) fn paths(&self) -> Vec<String> {
        [&self.root, &self.cert, &self.key]
            .into_iter()
            .flatten()
            .map(|path| path.to_string_lossy().into_owned())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use nurt_contracts::stage::ArgValue;
    use nurt_contracts::value::{Fields, Size};

    use super::*;

    fn args(pairs: &[(&str, Value)]) -> BoundArgs {
        let mut bound = BoundArgs::new(COMMAND);
        for (name, value) in pairs {
            bound.insert(*name, ArgValue::Value(value.clone()), false);
        }
        bound
    }

    fn text(value: &str) -> Value {
        Value::Text(value.to_owned())
    }

    fn files(port: i64) -> Vec<(&'static str, Value)> {
        vec![
            ("port", Value::Int(port)),
            ("root", Value::Path("/srv/www".to_owned())),
        ]
    }

    #[test]
    fn a_root_alone_is_a_complete_call_with_the_defaults() {
        let spec = Spec::from_args(&args(&files(8080))).unwrap();
        assert_eq!(spec.port, 8080);
        assert_eq!(spec.host, "127.0.0.1");
        assert_eq!(spec.index, "index.html");
        assert_eq!(spec.ws_path, "/ws");
        assert_eq!(spec.max_body, 1 << 20);
        assert_eq!(spec.max_response, 16 << 20);
        assert_eq!(spec.max_connections, 256);
        assert_eq!(spec.rate_limit, 0);
        assert_eq!(spec.request_timeout, Duration::from_secs(30));
        assert!(!spec.secure());
        assert!(spec.lifetime.is_none());
        assert_eq!(spec.target().scheme, "http");
        assert_eq!(spec.paths(), ["/srv/www"]);
    }

    #[test]
    fn the_port_is_required_and_must_fit() {
        let none = Spec::from_args(&args(&[("root", Value::Path("/srv".to_owned()))]));
        assert_eq!(none.unwrap_err().code(), ErrorCode::MissingParam);
        let large = Spec::from_args(&args(&files(70_000)));
        assert_eq!(large.unwrap_err().code(), ErrorCode::InvalidValue);
        let words = Spec::from_args(&args(&[("port", text("web"))]));
        assert_eq!(words.unwrap_err().code(), ErrorCode::Type);
        assert!(Spec::from_args(&args(&files(0))).is_ok());
    }

    #[test]
    fn a_call_that_answers_nothing_is_refused() {
        let error = Spec::from_args(&args(&[("port", Value::Int(80))])).unwrap_err();
        assert_eq!(error.code(), ErrorCode::MissingParam);
        assert!(error.message.contains("root"));
    }

    #[test]
    fn tls_needs_the_certificate_and_the_key_together() {
        let mut only_cert = files(443);
        only_cert.push(("cert", Value::Path("/etc/cert.pem".to_owned())));
        let error = Spec::from_args(&args(&only_cert)).unwrap_err();
        assert_eq!(error.code(), ErrorCode::MissingParam);
        only_cert.push(("key", Value::Path("/etc/key.pem".to_owned())));
        let spec = Spec::from_args(&args(&only_cert)).unwrap();
        assert!(spec.secure());
        assert_eq!(spec.target().scheme, "https");
        assert_eq!(spec.paths().len(), 3);
        assert!(
            spec.irreversible()
                .detail
                .unwrap()
                .starts_with("https listen 127.0.0.1:443")
        );
    }

    #[test]
    fn limits_take_sizes_durations_and_counts() {
        let mut pairs = files(8080);
        pairs.extend([
            ("max_body", Value::Size(Size::from_bytes(2048))),
            ("max_connections", Value::Int(4)),
            ("rate_limit", Value::Int(60)),
            ("max_requests", Value::Int(3)),
            (
                "request_timeout",
                Value::Duration(
                    nurt_contracts::value::Duration::from_std(Duration::from_secs(5)).unwrap(),
                ),
            ),
        ]);
        let spec = Spec::from_args(&args(&pairs)).unwrap();
        assert_eq!(spec.max_body, 2048);
        assert_eq!(spec.max_connections, 4);
        assert_eq!(spec.rate_limit, 60);
        assert_eq!(spec.max_requests, 3);
        assert_eq!(spec.request_timeout, Duration::from_secs(5));
    }

    #[test]
    fn values_out_of_range_are_refused_with_the_name_of_the_parameter() {
        let cases: Vec<(&str, Value, ErrorCode)> = vec![
            ("max_body", Value::Int(0), ErrorCode::InvalidValue),
            ("max_body", Value::Int(-1), ErrorCode::InvalidValue),
            ("max_body", text("big"), ErrorCode::Type),
            ("max_connections", Value::Int(0), ErrorCode::InvalidValue),
            ("rate_limit", Value::Int(-5), ErrorCode::InvalidValue),
            ("host", text("two words"), ErrorCode::InvalidValue),
            ("index", text("a/b.html"), ErrorCode::InvalidValue),
            ("ws_path", text("ws"), ErrorCode::InvalidValue),
            ("request_timeout", Value::Int(5), ErrorCode::Type),
        ];
        for (name, value, code) in cases {
            let mut pairs = files(8080);
            pairs.push((name, value));
            let error = Spec::from_args(&args(&pairs)).unwrap_err();
            assert_eq!(error.code(), code, "{name}");
        }
    }

    #[test]
    fn default_headers_are_checked() {
        let mut headers = Fields::new();
        headers.insert("X-Frame-Options".to_owned(), text("DENY"));
        let mut pairs = files(8080);
        pairs.push(("headers", Value::Map(headers)));
        let spec = Spec::from_args(&args(&pairs)).unwrap();
        assert_eq!(
            spec.headers,
            [("X-Frame-Options".to_owned(), "DENY".to_owned())]
        );
        let mut bad = Fields::new();
        bad.insert("X-A".to_owned(), text("a\r\nB: c"));
        let mut pairs = files(8080);
        pairs.push(("headers", Value::Map(bad)));
        assert_eq!(
            Spec::from_args(&args(&pairs)).unwrap_err().code(),
            ErrorCode::InvalidValue
        );
        let mut number = Fields::new();
        number.insert("X-A".to_owned(), Value::Int(1));
        let mut pairs = files(8080);
        pairs.push(("headers", Value::Map(number)));
        assert_eq!(
            Spec::from_args(&args(&pairs)).unwrap_err().code(),
            ErrorCode::Type
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
