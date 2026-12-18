// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-lspclient/tests/client.rs
// Responsibility:   Tests of the language server client against an in-memory server.
// Dependencies:     nurt_code, nurt_contracts, serde_json
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-03
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of the language server client against an in-memory server.
//!
//! The mock server runs on a thread and talks to the client through
//! operating system pipes handed out by a mock process host, so the client
//! code under test is the same as with a real server process. Its answers,
//! delays, project loading, published diagnostics and crashes are scripted
//! per test. No network and no external program is used.

// The mock server and the fixtures fail the test on a setup error by
// unwrapping or panicking; clippy exempts only `#[test]` functions.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::HashMap;
use std::ffi::OsString;
use std::io::{PipeReader, PipeWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use nurt_code::semantic::{
    CallDirection, DocumentChange, DocumentPosition, Location, SemanticErrorKind, SemanticProvider,
    SemanticScope,
};
use nurt_contracts::config::{CodeConfig, DurationSetting, LanguageServerConfig, ServerAllow};
use nurt_contracts::env::{BootId, Clock, ClockStamp, Host, HostInfo, Os, PathStyle, WallTime};
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::record::{DiagnosticSeverity, SymbolKind};
use nurt_contracts::services::{
    ChildExit, ProcessHost, ProgramOutcome, ProgramSpec, ServiceChild, ServiceSpawnSpec,
    TextPosition,
};
use nurt_contracts::stage::{CancelReason, CancelToken, ExecCtx};
use nurt_lspclient::config::{
    self, ClientSettings, host_tsserver_library, init_options, is_batch_file, npm_shim,
    resolve_command,
};
use nurt_lspclient::diagnostics::{DiagnosticStore, QuietWait};
use nurt_lspclient::jsonrpc::{Message, RequestId};
use nurt_lspclient::pool::{AcquireRequest, ServerPool};
use nurt_lspclient::progress::ProgressTracker;
use nurt_lspclient::provider::{
    LspProvider, from_lsp, hover_text, semantic_error, symbol_kind, to_lsp, word_at,
};
use nurt_lspclient::rename::PositionUnit;
use nurt_lspclient::server::LspError;
use nurt_lspclient::sync::{
    CandidateLimits, DocumentSet, candidate_files, contains_word, path_to_uri,
};
use nurt_lspclient::transport::{
    Frame, FrameError, FrameReader, FrameWriter, MESSAGE_BYTES_MAX, encode,
};
use serde_json::{Value, json};

// Mock language server that answers from a script.

type Handler = Arc<dyn Fn(&Value) -> std::result::Result<Value, String> + Send + Sync>;

/// Behaviour of the mock server.
#[derive(Default)]
struct Script {
    capabilities: Value,
    handlers: HashMap<String, Handler>,
    /// Diagnostics published after `didOpen` and `didChange`.
    publish: Option<Vec<Value>>,
    /// Publish only for the first version of a document.
    publish_once: bool,
    /// Register `textDocument/diagnostic` this long after `didOpen`, as
    /// pyright does, instead of announcing it in the capabilities.
    register_pull_after_open: Option<Duration>,
    /// Answer nothing but `initialize`.
    mute: bool,
    /// Delay of every answer.
    delay: Duration,
    /// Project loading reported after `initialized`. It lasts at least this
    /// long and until a request was answered during it, so that a slow start
    /// of the client cannot let the loading end before the client asks.
    loading: Option<Duration>,
    /// Answer requests from the handlers during project loading as well.
    answer_while_loading: bool,
    /// Write an error line and end when this method is requested.
    crash_on: Option<String>,
    fail_initialize: bool,
}

struct Mock {
    script: Mutex<Script>,
    received: Mutex<Vec<Value>>,
    loading: AtomicBool,
    /// A request was answered while the project was loading.
    asked_while_loading: AtomicBool,
}

impl Mock {
    fn new(capabilities: Value) -> Arc<Self> {
        Arc::new(Self {
            script: Mutex::new(Script {
                capabilities,
                ..Script::default()
            }),
            received: Mutex::new(Vec::new()),
            loading: AtomicBool::new(false),
            asked_while_loading: AtomicBool::new(false),
        })
    }

    fn handle(
        &self,
        method: &str,
        handler: impl Fn(&Value) -> std::result::Result<Value, String> + Send + Sync + 'static,
    ) {
        self.script
            .lock()
            .unwrap()
            .handlers
            .insert(method.to_owned(), Arc::new(handler));
    }

    fn methods(&self) -> Vec<String> {
        self.received
            .lock()
            .unwrap()
            .iter()
            .map(|message| {
                message
                    .get("method")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned()
            })
            .collect()
    }

    fn messages(&self, method: &str) -> Vec<Value> {
        self.received
            .lock()
            .unwrap()
            .iter()
            .filter(|message| message.get("method").and_then(Value::as_str) == Some(method))
            .cloned()
            .collect()
    }

    fn responses(&self) -> Vec<Value> {
        self.received
            .lock()
            .unwrap()
            .iter()
            .filter(|message| message.get("method").is_none())
            .cloned()
            .collect()
    }

    fn wait_for(&self, method: &str) -> bool {
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if self.methods().iter().any(|known| known == method) {
                return true;
            }
            thread::sleep(Duration::from_millis(10));
        }
        false
    }
}

type Shared<T> = Arc<Mutex<Option<T>>>;

fn send(out: &Shared<FrameWriter<PipeWriter>>, message: &Value) {
    if let Some(writer) = out.lock().unwrap().as_mut() {
        writer.send(message).ok();
    }
}

fn close(out: &Shared<FrameWriter<PipeWriter>>, err: &Shared<PipeWriter>) {
    out.lock().unwrap().take();
    err.lock().unwrap().take();
}

fn serve(
    mock: &Arc<Mock>,
    input: PipeReader,
    out: &Shared<FrameWriter<PipeWriter>>,
    err: &Shared<PipeWriter>,
) {
    let mut reader = FrameReader::new(input);
    while let Ok(Some(frame)) = reader.next_frame() {
        let Frame::Message(message) = frame else {
            continue;
        };
        mock.received.lock().unwrap().push(message.clone());
        if !on_message(mock, &message, out, err) {
            break;
        }
    }
    close(out, err);
}

fn on_message(
    mock: &Arc<Mock>,
    message: &Value,
    out: &Shared<FrameWriter<PipeWriter>>,
    err: &Shared<PipeWriter>,
) -> bool {
    let method = message.get("method").and_then(Value::as_str).unwrap_or("");
    let params = message.get("params").cloned().unwrap_or(Value::Null);
    match message.get("id").filter(|id| !id.is_null()).cloned() {
        Some(id) if !method.is_empty() => on_request(mock, id, method, &params, out, err),
        Some(_) => true,
        None => on_notification(mock, method, &params, out),
    }
}

fn on_request(
    mock: &Arc<Mock>,
    id: Value,
    method: &str,
    params: &Value,
    out: &Shared<FrameWriter<PipeWriter>>,
    err: &Shared<PipeWriter>,
) -> bool {
    let script = mock.script.lock().unwrap();
    if method == "initialize" {
        let answer = if script.fail_initialize {
            json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32603, "message": "cannot load the workspace"}})
        } else {
            json!({"jsonrpc": "2.0", "id": id, "result": {"capabilities": script.capabilities, "serverInfo": {"name": "mock language server", "version": "1.0"}}})
        };
        drop(script);
        send(out, &answer);
        return true;
    }
    if method == "shutdown" {
        drop(script);
        send(out, &json!({"jsonrpc": "2.0", "id": id, "result": null}));
        return true;
    }
    if script.crash_on.as_deref() == Some(method) {
        drop(script);
        if let Some(writer) = err.lock().unwrap().as_mut() {
            writeln!(writer, "starting analysis").ok();
            writeln!(writer, "fatal: index corrupted").ok();
        }
        close(out, err);
        return false;
    }
    if script.mute {
        return true;
    }
    let loading = mock.loading.load(Ordering::SeqCst);
    if loading {
        mock.asked_while_loading.store(true, Ordering::SeqCst);
    }
    let answer = if loading && !script.answer_while_loading {
        json!({"jsonrpc": "2.0", "id": id, "result": null})
    } else {
        match script.handlers.get(method).map(|handler| handler(params)) {
            Some(Ok(result)) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
            Some(Err(message)) => {
                json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32603, "message": message}})
            }
            None => {
                json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": format!("unsupported method {method}")}})
            }
        }
    };
    let delay = script.delay;
    drop(script);
    if delay.is_zero() {
        send(out, &answer);
    } else {
        let out = Arc::clone(out);
        thread::spawn(move || {
            thread::sleep(delay);
            send(&out, &answer);
        });
    }
    true
}

fn on_notification(
    mock: &Arc<Mock>,
    method: &str,
    params: &Value,
    out: &Shared<FrameWriter<PipeWriter>>,
) -> bool {
    match method {
        "initialized" => {
            send(
                out,
                &json!({"jsonrpc": "2.0", "id": "cfg-1", "method": "workspace/configuration", "params": {"items": [{}, {}]}}),
            );
            send(
                out,
                &json!({"jsonrpc": "2.0", "id": "reg-1", "method": "client/registerCapability", "params": {"registrations": [{"id": "1", "method": "workspace/didChangeWatchedFiles"}]}}),
            );
            send(
                out,
                &json!({"jsonrpc": "2.0", "id": "wdp-1", "method": "window/workDoneProgress/create", "params": {"token": "load"}}),
            );
            let loading = mock.script.lock().unwrap().loading;
            if let Some(duration) = loading {
                mock.loading.store(true, Ordering::SeqCst);
                send(
                    out,
                    &json!({"jsonrpc": "2.0", "method": "$/progress", "params": {"token": "load", "value": {"kind": "begin", "title": "indexing"}}}),
                );
                let out = Arc::clone(out);
                let mock = Arc::clone(mock);
                thread::spawn(move || {
                    thread::sleep(duration);
                    while !mock.asked_while_loading.load(Ordering::SeqCst) {
                        thread::sleep(Duration::from_millis(10));
                    }
                    mock.loading.store(false, Ordering::SeqCst);
                    send(
                        &out,
                        &json!({"jsonrpc": "2.0", "method": "$/progress", "params": {"token": "load", "value": {"kind": "end"}}}),
                    );
                });
            }
            true
        }
        "textDocument/didOpen" | "textDocument/didChange" => {
            let script = mock.script.lock().unwrap();
            let uri = params
                .pointer("/textDocument/uri")
                .cloned()
                .unwrap_or(Value::Null);
            let version = params
                .pointer("/textDocument/version")
                .and_then(Value::as_i64)
                .unwrap_or(1);
            if let Some(delay) = script.register_pull_after_open {
                let out = Arc::clone(out);
                thread::spawn(move || {
                    thread::sleep(delay);
                    send(
                        &out,
                        &json!({"jsonrpc": "2.0", "id": "reg-pull", "method": "client/registerCapability", "params": {"registrations": [{"id": "pull", "method": "textDocument/diagnostic"}]}}),
                    );
                });
            }
            if let Some(items) = &script.publish
                && (!script.publish_once || version == 1)
            {
                let note = json!({"jsonrpc": "2.0", "method": "textDocument/publishDiagnostics", "params": {"uri": uri, "version": version, "diagnostics": items}});
                drop(script);
                send(out, &note);
            }
            true
        }
        "exit" => false,
        _ => true,
    }
}

// Process host double that runs the mock server on in-process pipes.

struct MockChild {
    pid: u32,
    stdin: Option<PipeWriter>,
    stdout: Option<PipeReader>,
    stderr: Option<PipeReader>,
    out: Shared<FrameWriter<PipeWriter>>,
    err: Shared<PipeWriter>,
    done: Arc<AtomicBool>,
    kills: Arc<AtomicUsize>,
}

impl ServiceChild for MockChild {
    fn pid(&self) -> u32 {
        self.pid
    }

    fn started(&self) -> WallTime {
        WallTime::UNIX_EPOCH
    }

    fn take_stdin(&mut self) -> Option<Box<dyn Write + Send>> {
        self.stdin
            .take()
            .map(|stream| Box::new(stream) as Box<dyn Write + Send>)
    }

    fn take_stdout(&mut self) -> Option<Box<dyn std::io::Read + Send>> {
        self.stdout
            .take()
            .map(|stream| Box::new(stream) as Box<dyn std::io::Read + Send>)
    }

    fn take_stderr(&mut self) -> Option<Box<dyn std::io::Read + Send>> {
        self.stderr
            .take()
            .map(|stream| Box::new(stream) as Box<dyn std::io::Read + Send>)
    }

    fn try_wait(&mut self) -> Result<Option<ChildExit>> {
        Ok(self.done.load(Ordering::SeqCst).then_some(ChildExit {
            exit_code: Some(0),
            signal: None,
        }))
    }

    fn wait_timeout(&mut self, timeout: Duration) -> Result<Option<ChildExit>> {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(exit) = self.try_wait()? {
                return Ok(Some(exit));
            }
            if Instant::now() >= deadline {
                return Ok(None);
            }
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn kill_tree(&mut self) -> Result<()> {
        self.kills.fetch_add(1, Ordering::SeqCst);
        close(&self.out, &self.err);
        self.done.store(true, Ordering::SeqCst);
        Ok(())
    }
}

struct MockHost {
    mock: Arc<Mock>,
    programs: Mutex<HashMap<String, PathBuf>>,
    refuse: AtomicBool,
    spawns: AtomicUsize,
    kills: Arc<AtomicUsize>,
    next_pid: AtomicU32,
    specs: Mutex<Vec<ServiceSpawnSpec>>,
}

impl MockHost {
    fn new(mock: &Arc<Mock>, programs: &[&str]) -> Arc<Self> {
        Arc::new(Self {
            mock: Arc::clone(mock),
            programs: Mutex::new(
                programs
                    .iter()
                    .map(|program| {
                        (
                            (*program).to_owned(),
                            PathBuf::from(format!("/opt/bin/{program}")),
                        )
                    })
                    .collect(),
            ),
            refuse: AtomicBool::new(false),
            spawns: AtomicUsize::new(0),
            kills: Arc::new(AtomicUsize::new(0)),
            next_pid: AtomicU32::new(4000),
            specs: Mutex::new(Vec::new()),
        })
    }

    fn spawns(&self) -> usize {
        self.spawns.load(Ordering::SeqCst)
    }

    fn temp_dirs(&self) -> Vec<PathBuf> {
        self.specs
            .lock()
            .unwrap()
            .iter()
            .filter_map(|spec| spec.temp_dir.clone())
            .collect()
    }
}

impl ProcessHost for MockHost {
    fn resolve_program(&self, program: &str, _cwd: &Path) -> Result<PathBuf> {
        self.programs
            .lock()
            .unwrap()
            .get(program)
            .cloned()
            .ok_or_else(|| {
                Error::new(
                    ErrorCode::ExternalMissing,
                    format!("program {program} is not found in PATH"),
                )
            })
    }

    fn run_program(&self, _spec: &ProgramSpec, _cancel: &CancelToken) -> Result<ProgramOutcome> {
        Err(Error::new(
            ErrorCode::Unsupported,
            "the mock host does not run programs",
        ))
    }

    fn spawn_service(&self, spec: &ServiceSpawnSpec) -> Result<Box<dyn ServiceChild>> {
        self.spawns.fetch_add(1, Ordering::SeqCst);
        self.specs.lock().unwrap().push(spec.clone());
        if self.refuse.load(Ordering::SeqCst) {
            return Err(Error::new(
                ErrorCode::ExternalFailed,
                "the service limit is reached",
            ));
        }
        let (server_in, client_in) = std::io::pipe().unwrap();
        let (client_out, server_out) = std::io::pipe().unwrap();
        let (client_err, server_err) = std::io::pipe().unwrap();
        let out: Shared<FrameWriter<PipeWriter>> =
            Arc::new(Mutex::new(Some(FrameWriter::new(server_out))));
        let err: Shared<PipeWriter> = Arc::new(Mutex::new(Some(server_err)));
        let done = Arc::new(AtomicBool::new(false));
        {
            let (mock, out, err, done) = (
                Arc::clone(&self.mock),
                Arc::clone(&out),
                Arc::clone(&err),
                Arc::clone(&done),
            );
            thread::spawn(move || {
                serve(&mock, server_in, &out, &err);
                done.store(true, Ordering::SeqCst);
            });
        }
        Ok(Box::new(MockChild {
            pid: self.next_pid.fetch_add(1, Ordering::SeqCst),
            stdin: Some(client_in),
            stdout: Some(client_out),
            stderr: Some(client_err),
            out,
            err,
            done,
            kills: Arc::clone(&self.kills),
        }))
    }
}

// Clock, host and execution context of the tests.

struct VirtualClock(AtomicU64);

impl VirtualClock {
    fn new() -> Arc<Self> {
        Arc::new(Self(AtomicU64::new(0)))
    }

    fn advance(&self, by: Duration) {
        self.0
            .fetch_add(u64::try_from(by.as_millis()).unwrap(), Ordering::SeqCst);
    }
}

impl Clock for VirtualClock {
    fn now(&self) -> WallTime {
        WallTime::UNIX_EPOCH
    }

    fn monotonic(&self) -> Duration {
        Duration::from_millis(self.0.load(Ordering::SeqCst))
    }

    fn stamp(&self) -> ClockStamp {
        ClockStamp {
            wall: WallTime::UNIX_EPOCH,
            boot: BootId("test".to_owned()),
            since_boot_with_suspend: self.monotonic(),
            since_boot_active: self.monotonic(),
        }
    }

    fn sleep(
        &self,
        duration: Duration,
        _cancel: &CancelToken,
    ) -> std::result::Result<(), CancelReason> {
        self.advance(duration);
        Ok(())
    }
}

struct TestHost(HostInfo);

impl Host for TestHost {
    fn info(&self) -> &HostInfo {
        &self.0
    }

    fn env_var(&self, _name: &str) -> Option<OsString> {
        None
    }

    fn env_vars(&self) -> Vec<(OsString, OsString)> {
        Vec::new()
    }
}

fn context(cancel: CancelToken) -> ExecCtx {
    let host = TestHost(HostInfo {
        os: Os::Linux,
        os_version: "6".to_owned(),
        architecture: "x86_64".to_owned(),
        hostname: "test".to_owned(),
        user: "test".to_owned(),
        home: PathBuf::from("/home/test"),
        temp: std::env::temp_dir(),
        path_style: PathStyle::Posix,
        timezone: "UTC".to_owned(),
        locale: None,
        cpus: 1,
    });
    ExecCtx::builder(VirtualClock::new(), Arc::new(host))
        .cancel(cancel)
        .build()
}

/// Configuration with the mock servers: `mock-py` for Python, `mock-ts`
/// shared by TypeScript and JavaScript.
fn code_config() -> CodeConfig {
    let mut code = CodeConfig::default();
    code.servers.clear();
    code.servers
        .insert("python".to_owned(), LanguageServerConfig::new(&["mock-py"]));
    code.servers.insert(
        "typescript".to_owned(),
        LanguageServerConfig::new(&["mock-ts", "--stdio"]),
    );
    code.servers.insert(
        "javascript".to_owned(),
        LanguageServerConfig::new(&["mock-ts", "--stdio"]),
    );
    code.servers
        .insert("go".to_owned(), LanguageServerConfig::new(&["gopls"]));
    code.timeout = DurationSetting::from_secs(5);
    code.diagnostics_quiet = DurationSetting::from_millis(100);
    code
}

const CAPABILITIES: &str = r#"{
    "definitionProvider": true, "referencesProvider": true, "hoverProvider": true,
    "implementationProvider": true, "typeDefinitionProvider": true, "callHierarchyProvider": true,
    "codeActionProvider": true, "documentSymbolProvider": true, "workspaceSymbolProvider": true,
    "renameProvider": true
}"#;

const SHAPES: &str = "\"\"\"Shapes.\"\"\"\nLIMIT = 3\n\n\nclass Shape:\n    def describe(self):\n        return \"shape\"\n\n\ndef area(shape):\n    return LIMIT\n";

const USE: &str = "from shapes import area, Shape\n\n\ndef main():\n    return area(Shape())\n";

/// Sample Python project with two modules and a skipped dependency folder.
struct Project {
    _dir: tempfile::TempDir,
    root: PathBuf,
}

impl Project {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let canonical = dir.path().canonicalize().unwrap();
        // A canonical path on Windows carries the verbatim prefix `\\?\`,
        // which a file URI and the paths read from it do not keep.
        let plain = canonical
            .to_str()
            .and_then(|text| text.strip_prefix(r"\\?\"))
            .map_or_else(|| canonical.clone(), PathBuf::from);
        let root = plain.join("proj");
        for (name, text) in [
            ("pyproject.toml", "[project]\nname = \"sample\"\n"),
            ("pkg/shapes.py", SHAPES),
            ("pkg/use.py", USE),
            ("node_modules/dep/area.py", "def area():\n    pass\n"),
        ] {
            let path = root.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        Self { _dir: dir, root }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    fn uri(&self, name: &str) -> String {
        path_to_uri(&self.path(name)).unwrap()
    }

    fn scope(&self) -> SemanticScope {
        SemanticScope::new(self.root.clone())
    }

    fn at(&self, name: &str, line: u32, column: u32) -> DocumentPosition {
        DocumentPosition {
            path: self.path(name),
            position: TextPosition { line, column },
        }
    }
}

fn range(line: u64, start: u64, end: u64) -> Value {
    json!({"start": {"line": line, "character": start}, "end": {"line": line, "character": end}})
}

struct Setup {
    project: Project,
    mock: Arc<Mock>,
    host: Arc<MockHost>,
    clock: Arc<VirtualClock>,
    provider: LspProvider,
}

fn setup_with(code: &CodeConfig) -> Setup {
    let project = Project::new();
    let mock = Mock::new(serde_json::from_str(CAPABILITIES).unwrap());
    let host = MockHost::new(&mock, &["mock-py", "mock-ts"]);
    let clock = VirtualClock::new();
    let provider = LspProvider::new(host.clone(), clock.clone(), code);
    Setup {
        project,
        mock,
        host,
        clock,
        provider,
    }
}

fn setup() -> Setup {
    setup_with(&code_config())
}

// Transport and JSON-RPC tests.

#[test]
fn frame_reader_reassembles_messages_and_skips_malformed_frames() {
    let mut bytes = encode(&json!({"jsonrpc": "2.0", "id": 1, "result": null}));
    bytes.extend_from_slice(b"Content-Type: application/vscode-jsonrpc\r\n\r\n");
    bytes.extend_from_slice(b"Content-Length: 3\r\n\r\n[1]");
    bytes.extend_from_slice(b"Content-Length: 5\r\n\r\nnot j");
    bytes.extend_from_slice(&encode(&json!({"jsonrpc": "2.0", "method": "exit"})));
    bytes
        .extend_from_slice(format!("Content-Length: {}\r\n\r\n", MESSAGE_BYTES_MAX + 1).as_bytes());
    bytes.extend_from_slice(&[b'x'; 9000]);
    let mut reader = FrameReader::new(bytes.as_slice());
    let mut frames = Vec::new();
    while let Some(frame) = reader.next_frame().unwrap() {
        frames.push(frame);
    }
    assert_eq!(frames.len(), 6);
    assert!(matches!(frames[0], Frame::Message(_)));
    assert_eq!(frames[1], Frame::Rejected(FrameError::MissingLength));
    assert_eq!(frames[2], Frame::Rejected(FrameError::InvalidBody));
    assert_eq!(frames[3], Frame::Rejected(FrameError::InvalidBody));
    assert_eq!(
        frames[4],
        Frame::Message(json!({"jsonrpc": "2.0", "method": "exit"}))
    );
    assert_eq!(
        frames[5],
        Frame::Rejected(FrameError::TooLarge(MESSAGE_BYTES_MAX + 1))
    );
}

#[test]
fn frame_reader_reads_messages_written_in_small_pieces_through_a_pipe() {
    let (reader, mut writer) = std::io::pipe().unwrap();
    let message = json!({"jsonrpc": "2.0", "method": "note", "params": {"text": "café déjà ✓"}});
    let bytes = encode(&message);
    let feeder = thread::spawn(move || {
        for chunk in bytes.chunks(3) {
            writer.write_all(chunk).unwrap();
        }
    });
    let mut frames = FrameReader::new(reader);
    assert_eq!(frames.next_frame().unwrap(), Some(Frame::Message(message)));
    feeder.join().unwrap();
    assert_eq!(frames.next_frame().unwrap(), None);
}

#[test]
fn stream_ending_inside_a_frame_ends_the_reader() {
    let mut reader = FrameReader::new(&b"Content-Length: 40\r\n\r\n{\"jsonrpc\""[..]);
    assert_eq!(reader.next_frame().unwrap(), None);
}

#[test]
fn messages_are_classified_by_their_members() {
    let request = Message::from_value(
        json!({"jsonrpc": "2.0", "id": "cfg", "method": "workspace/configuration"}),
    )
    .unwrap();
    assert_eq!(
        request,
        Message::request(
            RequestId::Text("cfg".to_owned()),
            "workspace/configuration",
            Value::Null
        )
    );
    let note =
        Message::from_value(json!({"method": "$/progress", "params": {"token": 1}})).unwrap();
    assert!(matches!(note, Message::Notification { .. }));
    let failed =
        Message::from_value(json!({"id": 2, "error": {"code": -32601, "message": "unknown"}}))
            .unwrap();
    let Message::Response {
        result: Err(error), ..
    } = failed
    else {
        panic!("expected an error response");
    };
    assert_eq!(error.code, -32601);
    for invalid in [
        json!([1]),
        json!({"method": 3}),
        json!({"id": 1}),
        json!({"result": 1}),
        json!({"id": true, "result": 1}),
    ] {
        assert!(Message::from_value(invalid).is_err());
    }
    let round = Message::from_value(request.to_value()).unwrap();
    assert_eq!(round, request);
}

// Progress, diagnostics and document synchronization tests.

#[test]
fn progress_tracker_counts_work_and_server_status() {
    let tracker = ProgressTracker::new();
    tracker.on_progress(
        &json!({"token": 7, "value": {"kind": "begin", "title": "indexing", "percentage": 10}}),
    );
    assert!(tracker.busy());
    assert_eq!(tracker.last_note().as_deref(), Some("indexing 10%"));
    assert!(!tracker.wait_settled(Duration::from_millis(30), &CancelToken::new()));
    tracker.on_progress(&json!({"token": 7, "value": {"kind": "end"}}));
    tracker.on_server_status(&json!({"quiescent": false}));
    assert!(tracker.busy());
    assert_eq!(tracker.loads(), 2);
    let cancelled = CancelToken::new();
    cancelled.cancel(CancelReason::Requested);
    assert!(!tracker.wait_settled(Duration::from_secs(5), &cancelled));
    tracker.on_server_status(&json!({"quiescent": true}));
    assert!(tracker.wait_settled(Duration::from_millis(10), &CancelToken::new()));
    tracker.on_server_status(&json!({"quiescent": false}));
    tracker.close();
    assert!(!tracker.busy());
}

#[test]
fn diagnostic_wait_ends_after_quiet_period_with_last_publication() {
    let store = DiagnosticStore::new();
    let cancel = CancelToken::new();
    let wait = QuietWait {
        timeout: Duration::from_secs(5),
        quiet: Duration::from_millis(80),
        cancel: &cancel,
    };
    store.publish(&json!({"uri": "file:///a.py", "version": 1, "diagnostics": [{"range": range(0, 0, 1), "message": "old"}]}));
    let started = Instant::now();
    let items = store.wait("file:///a.py", 2, &wait, || false).unwrap();
    assert_eq!(items[0].message, "old");
    assert!(started.elapsed() < Duration::from_secs(2));
    let short = QuietWait {
        timeout: Duration::from_millis(60),
        ..wait
    };
    assert!(store.wait("file:///b.py", 1, &short, || false).is_none());
    assert!(store.wait("file:///a.py", 3, &short, || true).is_none());
    store.forget("file:///a.py");
    store.close();
    assert!(store.wait("file:///a.py", 1, &wait, || false).is_none());
}

#[test]
fn diagnostic_wait_returns_a_newer_publication() {
    let store = Arc::new(DiagnosticStore::new());
    store.publish(&json!({"uri": "file:///a.py", "version": 1, "diagnostics": []}));
    let publisher = Arc::clone(&store);
    let handle = thread::spawn(move || {
        thread::sleep(Duration::from_millis(30));
        publisher.publish(&json!({"uri": "file:///a.py", "diagnostics": [{"range": range(1, 0, 2), "message": "new", "severity": 2}]}));
    });
    let cancel = CancelToken::new();
    let wait = QuietWait {
        timeout: Duration::from_secs(5),
        quiet: Duration::from_secs(3),
        cancel: &cancel,
    };
    let items = store.wait("file:///a.py", 2, &wait, || false).unwrap();
    handle.join().unwrap();
    assert_eq!(items[0].message, "new");
}

#[test]
fn document_set_sends_changes_and_closes_removed_files() {
    let project = Project::new();
    let path = project.path("pkg/shapes.py");
    let mut documents = DocumentSet::new();
    let stamp = nurt_lspclient::sync::file_stamp(&path);
    assert!(
        matches!(documents.sync(&path, "python", SHAPES, stamp), Some(Message::Notification { ref method, .. }) if method == "textDocument/didOpen")
    );
    assert!(documents.refresh(1 << 20).is_empty());
    std::fs::write(&path, "LIMIT = 4\n").unwrap();
    let changes = documents.refresh(1 << 20);
    assert!(
        matches!(&changes[0], Message::Notification { method, params } if method == "textDocument/didChange" && params["contentChanges"][0]["text"] == "LIMIT = 4\n")
    );
    assert_eq!(documents.version(&path), Some(2));
    std::fs::remove_file(&path).unwrap();
    let closed = documents.refresh(1 << 20);
    assert!(
        matches!(&closed[0], Message::Notification { method, .. } if method == "textDocument/didClose")
    );
    assert!(!documents.is_open(&path));
    assert!(documents.forget(&path).is_none());
}

#[test]
fn candidate_files_contain_the_word_and_skip_dependency_folders() {
    let project = Project::new();
    let limits = CandidateLimits {
        max_files: 60,
        max_scanned: 100,
        max_bytes: 1 << 20,
    };
    let found = candidate_files(
        &project.root,
        "area",
        |path| path.extension().is_some_and(|ext| ext == "py"),
        limits,
    );
    assert_eq!(
        found,
        vec![project.path("pkg/shapes.py"), project.path("pkg/use.py")]
    );
    let one = candidate_files(
        &project.root,
        "area",
        |_| true,
        CandidateLimits {
            max_files: 1,
            ..limits
        },
    );
    assert_eq!(one.len(), 1);
    assert!(contains_word("x = area(1)", "area"));
    assert!(!contains_word("x = areas(1)", "area"));
    assert!(!contains_word("x", ""));
}

// Settings, server command and Windows wrapper tests.

#[test]
fn settings_follow_the_code_configuration() {
    let mut code = code_config();
    code.timeout_max = DurationSetting::from_secs(30);
    code.diagnostics_quiet = DurationSetting::from_millis(1);
    code.servers_allow = ServerAllow::Languages(vec!["Python".to_owned(), "mock-ts".to_owned()]);
    let settings = ClientSettings::from_config(&code);
    assert_eq!(settings.request_timeout(None), Duration::from_secs(5));
    assert_eq!(
        settings.request_timeout(Some(Duration::from_secs(600))),
        Duration::from_secs(30)
    );
    assert_eq!(settings.diagnostics_quiet, config::DIAGNOSTICS_QUIET_MIN);
    assert!(settings.allows("python", "mock-py"));
    assert!(settings.allows("javascript", "/opt/bin/mock-ts.cmd"));
    assert!(!settings.allows("go", "gopls"));
    assert_eq!(settings.command("py").map(<[String]>::len), Some(1));
    assert_eq!(
        settings.languages(),
        vec!["python", "typescript", "javascript", "go"]
    );
    let defaults = ClientSettings::default();
    assert_eq!(defaults.idle, Duration::from_secs(600));
    assert_eq!(defaults.retry, Duration::from_secs(300));
    assert_eq!(defaults.max_servers, 4);
    assert_eq!(
        defaults.command("cpp").map(|command| command[0].as_str()),
        Some("clangd")
    );
}

#[test]
fn languages_roots_and_program_names_are_detected() {
    let project = Project::new();
    assert_eq!(config::language_for_path(Path::new("a.PY")), Some("python"));
    assert_eq!(config::language_for_path(Path::new("Makefile")), None);
    assert_eq!(
        config::language_id(Path::new("a.jsx"), "javascript"),
        "javascriptreact"
    );
    assert_eq!(config::normalize_language("C++"), "cpp");
    assert_eq!(
        config::program_name("C:\\npm\\typescript-language-server.CMD"),
        "typescript-language-server"
    );
    assert_eq!(
        config::project_root(&project.path("pkg/shapes.py")),
        project.root
    );
    assert!(config::install_hint("gopls").is_some());
    assert!(config::install_hint("unknown-ls").is_none());
}

#[path = "client/server_lifecycle_and_requests.rs"]
mod server_lifecycle_and_requests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
