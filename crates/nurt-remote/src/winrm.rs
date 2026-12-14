// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-remote::winrm
// Responsibility:   A program run on a Windows host through WinRM (WS-Management over HTTPS).
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! A program run on a Windows host through WinRM (WS-Management over HTTPS).
//!
//! A run is a shell with one command: `Create` opens the shell, `Command`
//! starts the program, `Send` writes its standard input, `Receive` is called
//! until the command is done, and `Delete` closes the shell. Every step is a
//! SOAP message posted to `https://host:5986/wsman`. The messages travel over
//! TLS, so the server needs no message encryption; the authentication is the
//! header `Authorization`: `Basic`, or `Negotiate` with an NTLM token that the
//! client builds with [`crate::ntlm`].

use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use nurt_contracts::error::{Error, ErrorCode, Result};

use crate::ntlm::{self, Identity};

/// The namespace URI of the shell resource.
const SHELL_URI: &str = "http://schemas.microsoft.com/wbem/wsman/1/windows/shell/cmd";
/// The resource of a PowerShell runspace pool, for the remoting protocol.
pub(crate) const POWERSHELL_URI: &str = "http://schemas.microsoft.com/powershell/Microsoft.PowerShell";
/// The prefix of the actions of the shell.
const SHELL_ACTION: &str = "http://schemas.microsoft.com/wbem/wsman/1/windows/shell";
/// The code of the fault that a `Receive` answers when nothing arrived in time.
const FAULT_TIMEOUT: &str = "2150858793";

/// An answer of the server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    /// Status code of the answer.
    pub status: u16,
    /// Headers with names in lower case.
    pub headers: Vec<(String, String)>,
    /// The body.
    pub body: String,
}

impl Reply {
    /// Returns the values of the headers with the name.
    fn headers_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a str> {
        self.headers
            .iter()
            .filter(move |(held, _)| held == name)
            .map(|(_, value)| value.as_str())
    }
}

/// The HTTP connection of a run.
pub trait Http {
    /// Posts `body` to `url` with the headers and returns the answer whatever
    /// its status.
    ///
    /// # Errors
    ///
    /// `E_NETWORK` or `E_TIMEOUT` when no answer arrives.
    fn post(&self, url: &str, headers: &[(String, String)], body: &str) -> Result<Reply>;
}

/// How the client proves who it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Auth {
    /// The user and the password in the header `Authorization: Basic`.
    Basic {
        /// Account name, with the domain as `domain\user` or `user@domain` when it has one.
        user: String,
        /// Password.
        password: String,
    },
    /// The Kerberos ticket of the user, which the HTTP connection itself
    /// negotiates ([`crate::curl::CurlHttp`]); the message has no header
    /// `Authorization` of its own.
    Kerberos,
    /// NTLM version 2 in the header `Authorization: Negotiate`.
    Ntlm {
        /// Account name.
        user: String,
        /// Domain; empty for a local account.
        domain: String,
        /// Password.
        password: String,
    },
}

/// What a run needs from the world besides the connection.
pub struct Environment<'a> {
    /// Nanoseconds since the Unix epoch.
    pub now_nanos: &'a dyn Fn() -> i128,
    /// Eight random bytes as a number.
    pub random: &'a dyn Fn() -> u64,
    /// Fails when the operation was cancelled or its time passed.
    pub tick: &'a dyn Fn() -> Result<()>,
    /// Name of this computer.
    pub workstation: &'a str,
}

/// The result of a program.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Outcome {
    /// Exit code; `None` when the host did not report one.
    pub code: Option<i32>,
    /// Standard output.
    pub stdout: Vec<u8>,
    /// Standard error.
    pub stderr: Vec<u8>,
}

/// A connection to the WinRM service of one host.
pub struct Winrm<'a> {
    http: &'a dyn Http,
    url: String,
    auth: Auth,
    env: Environment<'a>,
    resource: &'static str,
}

/// The decoded text of an element with the attributes of its start tag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Found {
    pub(crate) attrs: String,
    pub(crate) text: String,
}

/// Replaces the XML entities with the characters.
fn decode_text(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// The elements with the local name `local`, in the order of the text,
/// whatever their namespace prefix.
pub(crate) fn elements(xml: &str, local: &str) -> Vec<Found> {
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(start) = xml[at..].find('<').map(|offset| at + offset) {
        let rest = &xml[start + 1..];
        let Some(close) = rest.find('>') else {
            break;
        };
        let tag = &rest[..close];
        at = start + 1 + close + 1;
        if tag.starts_with(['/', '?', '!']) {
            continue;
        }
        let name_end = tag
            .find(|c: char| c.is_whitespace() || c == '/')
            .unwrap_or(tag.len());
        let name = &tag[..name_end];
        if name.rsplit(':').next() != Some(local) {
            continue;
        }
        let attrs = tag[name_end..]
            .trim()
            .trim_end_matches('/')
            .trim()
            .to_owned();
        if tag.ends_with('/') {
            found.push(Found {
                attrs,
                text: String::new(),
            });
            continue;
        }
        let end_tag = format!("</{name}>");
        if let Some(offset) = xml[at..].find(&end_tag) {
            found.push(Found {
                attrs,
                text: decode_text(&xml[at..at + offset]),
            });
            at += offset + end_tag.len();
        }
    }
    found
}

/// The text of the first element with the local name `local`.
pub(crate) fn element_text(xml: &str, local: &str) -> Option<String> {
    elements(xml, local)
        .into_iter()
        .next()
        .map(|found| found.text)
}

/// The value of the attribute `name` in the text of a start tag.
pub(crate) fn attribute(attrs: &str, name: &str) -> Option<String> {
    let pattern = format!("{name}=\"");
    let start = attrs.find(&pattern)? + pattern.len();
    let end = attrs[start..].find('"')?;
    Some(decode_text(&attrs[start..start + end]))
}

/// Escapes the characters that XML reserves.
fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The identifier of a message: a version 4 UUID built from random numbers.
pub(crate) fn uuid_of(first: u64, second: u64) -> String {
    format!(
        "{:08X}-{:04X}-4{:03X}-A{:03X}-{:012X}",
        first >> 32,
        (first >> 16) & 0xffff,
        first & 0xfff,
        (second >> 52) & 0xfff,
        second & 0xffff_ffff_ffff
    )
}

/// A SOAP envelope for one action.
pub(crate) fn envelope(
    url: &str,
    resource: &str,
    action: &str,
    shell: Option<&str>,
    options: &[(&str, &str)],
    message_id: &str,
    body: &str,
) -> String {
    let selector = shell.map_or_else(String::new, |id| {
        format!(
            "<w:SelectorSet><w:Selector Name=\"ShellId\">{}</w:Selector></w:SelectorSet>",
            escape(id)
        )
    });
    let option_set = if options.is_empty() {
        String::new()
    } else {
        let items: String = options
            .iter()
            .map(|(name, value)| format!("<w:Option Name=\"{name}\">{}</w:Option>", escape(value)))
            .collect();
        format!("<w:OptionSet>{items}</w:OptionSet>")
    };
    format!(
        "<s:Envelope xmlns:s=\"http://www.w3.org/2003/05/soap-envelope\" \
         xmlns:a=\"http://schemas.xmlsoap.org/ws/2004/08/addressing\" \
         xmlns:w=\"http://schemas.dmtf.org/wbem/wsman/1/wsman.xsd\" \
         xmlns:p=\"http://schemas.microsoft.com/wbem/wsman/1/wsman.xsd\" \
         xmlns:rsp=\"{SHELL_ACTION}\">\
         <s:Header>\
         <a:To>{}</a:To>\
         <w:ResourceURI s:mustUnderstand=\"true\">{resource}</w:ResourceURI>\
         <a:ReplyTo><a:Address s:mustUnderstand=\"true\">http://schemas.xmlsoap.org/ws/2004/08/addressing/role/anonymous</a:Address></a:ReplyTo>\
         <a:Action s:mustUnderstand=\"true\">{action}</a:Action>\
         <w:MaxEnvelopeSize s:mustUnderstand=\"true\">153600</w:MaxEnvelopeSize>\
         <a:MessageID>uuid:{message_id}</a:MessageID>\
         <w:Locale xml:lang=\"en-US\" s:mustUnderstand=\"false\"/>\
         <p:DataLocale xml:lang=\"en-US\" s:mustUnderstand=\"false\"/>\
         <w:OperationTimeout>PT20S</w:OperationTimeout>\
         {selector}{option_set}\
         </s:Header>\
         <s:Body>{body}</s:Body>\
         </s:Envelope>",
        escape(url)
    )
}

/// Builds the network error with the message.
fn network(message: impl Into<String>) -> Error {
    Error::new(ErrorCode::Network, message)
}

impl<'a> Winrm<'a> {
    /// A connection to `host` on `port`.
    pub fn new(
        http: &'a dyn Http,
        host: &str,
        port: u16,
        auth: Auth,
        env: Environment<'a>,
    ) -> Self {
        let host = if host.contains(':') && !host.starts_with('[') {
            format!("[{host}]")
        } else {
            host.to_owned()
        };
        Self {
            http,
            url: format!("https://{host}:{port}/wsman"),
            auth,
            env,
            resource: SHELL_URI,
        }
    }

    /// The same connection, for the runspace pools of PowerShell.
    #[must_use]
    pub fn powershell(mut self) -> Self {
        self.resource = POWERSHELL_URI;
        self
    }

    /// A new identifier, in the form of the protocol.
    pub(crate) fn new_guid(&self) -> String {
        self.message_id()
    }

    /// Nanoseconds since the Unix epoch.
    pub(crate) fn now(&self) -> i128 {
        (self.env.now_nanos)()
    }

    /// Returns a new message identifier from random numbers.
    fn message_id(&self) -> String {
        uuid_of((self.env.random)(), (self.env.random)())
    }

    /// Builds the HTTP headers of a SOAP request.
    fn headers(extra: Option<String>) -> Vec<(String, String)> {
        let mut headers = vec![
            (
                "Content-Type".to_owned(),
                "application/soap+xml;charset=UTF-8".to_owned(),
            ),
            ("Accept".to_owned(), "*/*".to_owned()),
        ];
        if let Some(value) = extra {
            headers.push(("Authorization".to_owned(), value));
        }
        headers
    }

    /// Posts one message, with the authentication of the connection.
    fn post(&self, body: &str) -> Result<Reply> {
        match &self.auth {
            Auth::Basic { user, password } => {
                let token = STANDARD.encode(format!("{user}:{password}"));
                self.http.post(
                    &self.url,
                    &Self::headers(Some(format!("Basic {token}"))),
                    body,
                )
            }
            Auth::Kerberos => self.http.post(&self.url, &Self::headers(None), body),
            Auth::Ntlm {
                user,
                domain,
                password,
            } => {
                let first = Self::headers(Some(format!(
                    "Negotiate {}",
                    STANDARD.encode(ntlm::negotiate_message())
                )));
                let answer = self.http.post(&self.url, &first, "")?;
                let token = answer
                    .headers_named("www-authenticate")
                    .flat_map(|value| value.split(','))
                    .map(str::trim)
                    .find_map(|part| {
                        part.strip_prefix("Negotiate ")
                            .or_else(|| part.strip_prefix("NTLM "))
                    })
                    .map(str::trim)
                    .filter(|token| !token.is_empty())
                    .ok_or_else(|| {
                        Error::new(
                            ErrorCode::Permission,
                            "the host does not offer NTLM authentication; try `auth: basic` or check the service WinRM",
                        )
                    })?;
                let bytes = STANDARD
                    .decode(token)
                    .map_err(|_| network("the NTLM challenge of the host is not base64"))?;
                let challenge = ntlm::parse_challenge(&bytes)?;
                let identity = Identity {
                    user,
                    domain,
                    workstation: self.env.workstation,
                };
                let client_challenge = (self.env.random)().to_le_bytes();
                let message = ntlm::authenticate_message(
                    &challenge,
                    &identity,
                    password,
                    client_challenge,
                    ntlm::filetime_of((self.env.now_nanos)()),
                );
                let second = Self::headers(Some(format!("Negotiate {}", STANDARD.encode(message))));
                self.http.post(&self.url, &second, body)
            }
        }
    }

    /// Posts a message and returns the body of a successful answer.
    pub(crate) fn call(
        &self,
        action: &str,
        shell: Option<&str>,
        options: &[(&str, &str)],
        body: &str,
    ) -> Result<Reply> {
        (self.env.tick)()?;
        let message = envelope(
                    &self.url,
                    self.resource,
                    action,
                    shell,
                    options,
                    &self.message_id(),
                    body,
                );
        let reply = self.post(&message)?;
        match reply.status {
            200 => Ok(reply),
            401 | 403 => Err(Error::new(
                ErrorCode::Permission,
                "the host refused the credentials; check `user`, `password` and `domain`",
            )),
            _ => Err(fault(&reply)),
        }
    }

    /// Runs `command` with `args` and `stdin` and waits at most `limit`.
    ///
    /// # Errors
    ///
    /// `E_NETWORK`, `E_TIMEOUT`, `E_PERMISSION` for the connection and the
    /// credentials, `E_EXTERNAL_FAILED` for a fault of the service.
    pub fn run(
        &self,
        command: &str,
        args: &[String],
        stdin: Option<&str>,
        limit: Duration,
    ) -> Result<Outcome> {
        let deadline =
            (self.env.now_nanos)() + i128::try_from(limit.as_nanos()).unwrap_or(i128::MAX);
        let created = self.call(
            &format!("{}/09/transfer/Create", "http://schemas.xmlsoap.org/ws/2004"),
            None,
            &[("WINRS_NOPROFILE", "FALSE"), ("WINRS_CODEPAGE", "65001")],
            "<rsp:Shell><rsp:InputStreams>stdin</rsp:InputStreams><rsp:OutputStreams>stdout stderr</rsp:OutputStreams></rsp:Shell>",
        )?;
        let shell = element_text(&created.body, "ShellId")
            .ok_or_else(|| network("the host did not name the shell that it opened"))?;
        let result = self.in_shell(&shell, command, args, stdin, deadline);
        let closed = self.call(
            &format!(
                "{}/09/transfer/Delete",
                "http://schemas.xmlsoap.org/ws/2004"
            ),
            Some(&shell),
            &[],
            "",
        );
        match (result, closed) {
            (Ok(outcome), _) => Ok(outcome),
            (Err(error), _) => Err(error),
        }
    }

    /// Runs the command with the arguments and the input in the shell.
    fn in_shell(
        &self,
        shell: &str,
        command: &str,
        args: &[String],
        stdin: Option<&str>,
        deadline: i128,
    ) -> Result<Outcome> {
        let arguments: String = args
            .iter()
            .map(|arg| format!("<rsp:Arguments>{}</rsp:Arguments>", escape(arg)))
            .collect();
        let started = self.call(
            &format!("{SHELL_ACTION}/Command"),
            Some(shell),
            &[
                ("WINRS_CONSOLEMODE_STDIN", "TRUE"),
                ("WINRS_SKIP_CMD_SHELL", "FALSE"),
            ],
            &format!(
                "<rsp:CommandLine><rsp:Command>{}</rsp:Command>{arguments}</rsp:CommandLine>",
                escape(command)
            ),
        )?;
        let id = element_text(&started.body, "CommandId")
            .ok_or_else(|| network("the host did not name the command that it started"))?;
        if let Some(text) = stdin {
            self.call(
                &format!("{SHELL_ACTION}/Send"),
                Some(shell),
                &[],
                &format!(
                    "<rsp:Send><rsp:Stream Name=\"stdin\" CommandId=\"{id}\" End=\"true\">{}</rsp:Stream></rsp:Send>",
                    STANDARD.encode(text)
                ),
            )?;
        }
        let mut outcome = Outcome::default();
        loop {
            if (self.env.now_nanos)() > deadline {
                self.terminate(shell, &id);
                return Err(Error::new(
                    ErrorCode::Timeout,
                    "the program did not end in time on the remote host",
                ));
            }
            let reply = match self.call(
                &format!("{SHELL_ACTION}/Receive"),
                Some(shell),
                &[],
                &format!(
                    "<rsp:Receive><rsp:DesiredStream CommandId=\"{id}\">stdout stderr</rsp:DesiredStream></rsp:Receive>"
                ),
            ) {
                Ok(reply) => reply,
                Err(error) if error.to_string().contains(FAULT_TIMEOUT) => continue,
                Err(error) => return Err(error),
            };
            for stream in elements(&reply.body, "Stream") {
                let Some(name) = attribute(&stream.attrs, "Name") else {
                    continue;
                };
                let bytes = STANDARD.decode(stream.text.trim()).unwrap_or_default();
                match name.as_str() {
                    "stdout" => outcome.stdout.extend(bytes),
                    "stderr" => outcome.stderr.extend(bytes),
                    _ => {}
                }
            }
            let done = elements(&reply.body, "CommandState")
                .into_iter()
                .find(|state| {
                    attribute(&state.attrs, "State").is_some_and(|value| value.ends_with("/Done"))
                });
            if let Some(state) = done {
                outcome.code =
                    element_text(&state.text, "ExitCode").and_then(|code| code.trim().parse().ok());
                return Ok(outcome);
            }
        }
    }

    /// Asks the host to end the command; a failure is not reported, because
    /// the run already ends with an error.
    fn terminate(&self, shell: &str, command: &str) {
        self.call(
            &format!("{SHELL_ACTION}/Signal"),
            Some(shell),
            &[],
            &format!(
                "<rsp:Signal CommandId=\"{command}\"><rsp:Code>{SHELL_ACTION}/signal/terminate</rsp:Code></rsp:Signal>"
            ),
        ).ok();
    }
}

/// The error of a fault that the service answered.
fn fault(reply: &Reply) -> Error {
    let reason = element_text(&reply.body, "Text")
        .or_else(|| element_text(&reply.body, "Message"))
        .unwrap_or_default();
    let reason = reason.trim();
    let code = elements(&reply.body, "WSManFault")
        .into_iter()
        .find_map(|fault| attribute(&fault.attrs, "Code"));
    let mut text = format!("the WinRM service answered with status {}", reply.status);
    if let Some(code) = &code {
        text.push_str(&format!(", fault {code}"));
    }
    if !reason.is_empty() {
        text.push_str(&format!(": {reason}"));
    }
    Error::new(ErrorCode::ExternalFailed, text)
}

#[cfg(test)]
#[allow(clippy::panic, reason = "a test fails by panicking")]
mod tests {
    use std::cell::RefCell;
    use std::collections::VecDeque;

    use super::*;

    /// The headers and the body of one recorded request.
    type Post = (Vec<(String, String)>, String);

    struct Scripted {
        replies: RefCell<VecDeque<Reply>>,
        posts: RefCell<Vec<Post>>,
    }

    impl Scripted {
        /// Creates the transport that answers with the replies in order.
        fn new(replies: Vec<Reply>) -> Self {
            Self {
                replies: RefCell::new(replies.into()),
                posts: RefCell::new(Vec::new()),
            }
        }
    }

    impl Http for Scripted {
        /// Records the post and returns the next reply.
        fn post(&self, _url: &str, headers: &[(String, String)], body: &str) -> Result<Reply> {
            self.posts
                .borrow_mut()
                .push((headers.to_vec(), body.to_owned()));
            self.replies
                .borrow_mut()
                .pop_front()
                .ok_or_else(|| network("no more replies"))
        }
    }

    /// Builds the reply with status 200 and the body.
    fn ok(body: &str) -> Reply {
        Reply {
            status: 200,
            headers: Vec::new(),
            body: body.to_owned(),
        }
    }

    /// Builds the environment from the clock, the random source and the tick.
    fn environment<'a>(
        clock: &'a dyn Fn() -> i128,
        random: &'a dyn Fn() -> u64,
        tick: &'a dyn Fn() -> Result<()>,
    ) -> Environment<'a> {
        Environment {
            now_nanos: clock,
            random,
            tick,
            workstation: "PC",
        }
    }

    /// Builds the XML of an output stream with the text in base64.
    fn stream(name: &str, text: &str) -> String {
        format!(
            "<rsp:Stream Name=\"{name}\" CommandId=\"C1\">{}</rsp:Stream>",
            STANDARD.encode(text)
        )
    }

    /// Builds the XML of the done state of the command with the exit code.
    fn done(code: i32) -> String {
        format!(
            "<rsp:CommandState CommandId=\"C1\" State=\"{SHELL_ACTION}/CommandState/Done\"><rsp:ExitCode>{code}</rsp:ExitCode></rsp:CommandState>"
        )
    }

    /// Returns the basic authentication of the tests.
    fn basic() -> Auth {
        Auth::Basic {
            user: "admin".to_owned(),
            password: "secret".to_owned(),
        }
    }

    /// Covers the case: finds elements whatever their prefix.
    #[test]
    fn finds_elements_whatever_their_prefix() {
        let xml = "<a:Env><rsp:ShellId>S&amp;1</rsp:ShellId><x:Stream Name=\"stdout\">AAA=</x:Stream><x:Stream Name=\"stderr\"/></a:Env>";
        assert_eq!(element_text(xml, "ShellId").as_deref(), Some("S&1"));
        let streams = elements(xml, "Stream");
        assert_eq!(streams.len(), 2);
        assert_eq!(
            attribute(&streams[0].attrs, "Name").as_deref(),
            Some("stdout")
        );
        assert_eq!(streams[1].text, "");
        assert!(element_text(xml, "Missing").is_none());
    }

    /// Covers the case: the message id is a version 4 uuid in shape.
    #[test]
    fn the_message_id_is_a_version_4_uuid_in_shape() {
        let id = uuid_of(0x0123_4567_89ab_cdef, 0xfedc_ba98_7654_3210);
        assert_eq!(id.len(), 36);
        assert_eq!(id.matches('-').count(), 4);
        assert_eq!(&id[14..15], "4");
    }

    /// Covers the case: the envelope names the action the shell and the options.
    #[test]
    fn the_envelope_names_the_action_the_shell_and_the_options() {
        let text = envelope(
            "https://h:5986/wsman",
            SHELL_URI,
            "ACTION",
            Some("S1"),
            &[("WINRS_CODEPAGE", "65001")],
            "ID",
            "<rsp:Body/>",
        );
        assert!(text.contains("<a:Action s:mustUnderstand=\"true\">ACTION</a:Action>"));
        assert!(text.contains("<w:Selector Name=\"ShellId\">S1</w:Selector>"));
        assert!(text.contains("<w:Option Name=\"WINRS_CODEPAGE\">65001</w:Option>"));
        assert!(text.contains("<s:Body><rsp:Body/></s:Body>"));
    }

    /// Covers the case: runs a command with basic authentication.
    #[test]
    fn runs_a_command_with_basic_authentication() {
        let http = Scripted::new(vec![
            ok("<r><rsp:ShellId>S1</rsp:ShellId></r>"),
            ok("<r><rsp:CommandId>C1</rsp:CommandId></r>"),
            ok(&format!(
                "<r>{}{}</r>",
                stream("stdout", "hello"),
                stream("stderr", "warn")
            )),
            ok(&format!("<r>{}{}</r>", stream("stdout", " world"), done(3))),
            ok("<r/>"),
        ]);
        let clock = || 0_i128;
        let random = || 7_u64;
        let tick = || Ok(());
        let winrm = Winrm::new(
            &http,
            "host",
            5986,
            basic(),
            environment(&clock, &random, &tick),
        );
        let outcome = winrm
            .run(
                "cmd.exe",
                &["/c".to_owned(), "dir".to_owned()],
                None,
                Duration::from_secs(5),
            )
            .unwrap();
        assert_eq!(outcome.code, Some(3));
        assert_eq!(outcome.stdout, b"hello world");
        assert_eq!(outcome.stderr, b"warn");
        let posts = http.posts.borrow();
        assert_eq!(posts.len(), 5);
        let authorization = posts[0]
            .0
            .iter()
            .find(|(name, _)| name == "Authorization")
            .map(|(_, value)| value.clone())
            .unwrap();
        assert_eq!(
            authorization,
            format!("Basic {}", STANDARD.encode("admin:secret"))
        );
        assert!(posts[1].1.contains("<rsp:Command>cmd.exe</rsp:Command><rsp:Arguments>/c</rsp:Arguments><rsp:Arguments>dir</rsp:Arguments>"));
        assert!(posts[4].1.contains("transfer/Delete") || posts[4].1.contains("Delete"));
    }

    /// Covers the case: sends the standard input after the command.
    #[test]
    fn sends_the_standard_input_after_the_command() {
        let http = Scripted::new(vec![
            ok("<r><rsp:ShellId>S1</rsp:ShellId></r>"),
            ok("<r><rsp:CommandId>C1</rsp:CommandId></r>"),
            ok("<r/>"),
            ok(&format!("<r>{}</r>", done(0))),
            ok("<r/>"),
        ]);
        let clock = || 0_i128;
        let random = || 1_u64;
        let tick = || Ok(());
        let winrm = Winrm::new(
            &http,
            "h",
            5986,
            basic(),
            environment(&clock, &random, &tick),
        );
        winrm
            .run(
                "nurt",
                &["serve".to_owned()],
                Some("input"),
                Duration::from_secs(5),
            )
            .unwrap();
        let posts = http.posts.borrow();
        assert!(posts[2].1.contains("End=\"true\""));
        assert!(posts[2].1.contains(&STANDARD.encode("input")));
    }

    /// Covers the case: ntlm authenticates in two posts before the message.
    #[test]
    fn ntlm_authenticates_in_two_posts_before_the_message() {
        let challenge = {
            let mut message = Vec::new();
            message.extend_from_slice(b"NTLMSSP\0");
            message.extend_from_slice(&2_u32.to_le_bytes());
            message.extend_from_slice(&[0; 8]);
            message.extend_from_slice(&0xa208_8205_u32.to_le_bytes());
            message.extend_from_slice(&[9; 8]);
            message.extend_from_slice(&[0; 8]);
            message.extend_from_slice(&0_u16.to_le_bytes());
            message.extend_from_slice(&0_u16.to_le_bytes());
            message.extend_from_slice(&48_u32.to_le_bytes());
            message
        };
        let challenged = Reply {
            status: 401,
            headers: vec![(
                "www-authenticate".to_owned(),
                format!("Negotiate {}", STANDARD.encode(&challenge)),
            )],
            body: String::new(),
        };
        let http = Scripted::new(vec![challenged, ok("<r><rsp:ShellId>S1</rsp:ShellId></r>")]);
        let clock = || 0_i128;
        let random = || 2_u64;
        let tick = || Ok(());
        let auth = Auth::Ntlm {
            user: "u".to_owned(),
            domain: "D".to_owned(),
            password: "p".to_owned(),
        };
        let winrm = Winrm::new(&http, "h", 5986, auth, environment(&clock, &random, &tick));
        let reply = winrm.post("<body/>").unwrap();
        assert_eq!(reply.status, 200);
        let posts = http.posts.borrow();
        assert_eq!(posts[0].1, "");
        assert_eq!(posts[1].1, "<body/>");
        let second = posts[1]
            .0
            .iter()
            .find(|(name, _)| name == "Authorization")
            .map(|(_, value)| value.clone())
            .unwrap();
        let token = second.strip_prefix("Negotiate ").unwrap();
        let message = STANDARD.decode(token).unwrap();
        assert_eq!(&message[..8], b"NTLMSSP\0");
        assert_eq!(
            u32::from_le_bytes([message[8], message[9], message[10], message[11]]),
            3
        );
    }

    /// Covers the case: ntlm without an offer is a permission error.
    #[test]
    fn ntlm_without_an_offer_is_a_permission_error() {
        let http = Scripted::new(vec![Reply {
            status: 401,
            headers: vec![(
                "www-authenticate".to_owned(),
                "Basic realm=\"WSMAN\"".to_owned(),
            )],
            body: String::new(),
        }]);
        let clock = || 0_i128;
        let random = || 2_u64;
        let tick = || Ok(());
        let auth = Auth::Ntlm {
            user: "u".to_owned(),
            domain: String::new(),
            password: "p".to_owned(),
        };
        let winrm = Winrm::new(&http, "h", 5986, auth, environment(&clock, &random, &tick));
        assert_eq!(winrm.post("x").unwrap_err().code(), ErrorCode::Permission);
    }

    /// Covers the case: a refused login and a fault are told apart.
    #[test]
    fn a_refused_login_and_a_fault_are_told_apart() {
        let refused = Scripted::new(vec![Reply {
            status: 401,
            headers: Vec::new(),
            body: String::new(),
        }]);
        let clock = || 0_i128;
        let random = || 1_u64;
        let tick = || Ok(());
        let winrm = Winrm::new(
            &refused,
            "h",
            5986,
            basic(),
            environment(&clock, &random, &tick),
        );
        let error = winrm
            .run("x", &[], None, Duration::from_secs(1))
            .unwrap_err();
        assert_eq!(error.code(), ErrorCode::Permission);
        let faulted = Scripted::new(vec![Reply {
            status: 500,
            headers: Vec::new(),
            body: "<s:Fault><s:Reason><s:Text xml:lang=\"en-US\">Access is denied.</s:Text></s:Reason><f:WSManFault Code=\"5\"/></s:Fault>".to_owned(),
        }]);
        let winrm = Winrm::new(
            &faulted,
            "h",
            5986,
            basic(),
            environment(&clock, &random, &tick),
        );
        let error = winrm
            .run("x", &[], None, Duration::from_secs(1))
            .unwrap_err();
        assert_eq!(error.code(), ErrorCode::ExternalFailed);
        assert!(error.to_string().contains("Access is denied"));
        assert!(error.to_string().contains("fault 5"));
    }

    /// Covers the case: a timeout fault of receive is repeated.
    #[test]
    fn a_timeout_fault_of_receive_is_repeated() {
        let timeout_fault = Reply {
            status: 500,
            headers: Vec::new(),
            body: format!("<s:Fault><f:WSManFault Code=\"{FAULT_TIMEOUT}\"/></s:Fault>"),
        };
        let http = Scripted::new(vec![
            ok("<r><rsp:ShellId>S1</rsp:ShellId></r>"),
            ok("<r><rsp:CommandId>C1</rsp:CommandId></r>"),
            timeout_fault,
            ok(&format!("<r>{}</r>", done(0))),
            ok("<r/>"),
        ]);
        let clock = || 0_i128;
        let random = || 1_u64;
        let tick = || Ok(());
        let winrm = Winrm::new(
            &http,
            "h",
            5986,
            basic(),
            environment(&clock, &random, &tick),
        );
        let outcome = winrm.run("x", &[], None, Duration::from_secs(5)).unwrap();
        assert_eq!(outcome.code, Some(0));
    }

    /// Covers the case: the address of version 6 is written in brackets.
    #[test]
    fn the_address_of_version_6_is_written_in_brackets() {
        let http = Scripted::new(Vec::new());
        let clock = || 0_i128;
        let random = || 1_u64;
        let tick = || Ok(());
        let winrm = Winrm::new(
            &http,
            "fe80::1",
            5986,
            basic(),
            environment(&clock, &random, &tick),
        );
        assert_eq!(winrm.url, "https://[fe80::1]:5986/wsman");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
