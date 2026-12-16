// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-lspclient::provider
// Responsibility:   Semantic analysis of the code group backed by the server pool.
// Dependencies:     lsp_types, nurt_code, nurt_contracts, serde_json
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-03
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Semantic analysis of the code group backed by the server pool.
//!
//! [`LspProvider`] implements [`SemanticProvider`]. Each request acquires the
//! server of the language and project root from the pool, brings the
//! documents opened earlier up to date with the disk, opens the requested
//! file and converts positions between the one-based character columns of
//! the code group and the position encoding of the server.
//!
//! A server that is loading the project often answers with an empty or
//! partial result. A request answered while the server reported work in
//! progress is therefore repeated once the work ends: an empty or failed
//! answer within the whole time limit, a non-empty answer once and only when
//! the work ends within [`WARM_WAIT`].

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use lsp_types::{
    Diagnostic, DiagnosticSeverity as LspSeverity, NumberOrString, PositionEncodingKind,
};
use nurt_code::semantic::{
    CallDirection, CallEdge, CodeActionInfo, DocumentPosition, HoverInfo, Location, RelatedInfo,
    SemanticDiagnostic, SemanticError, SemanticErrorKind, SemanticProvider, SemanticResult,
    SemanticScope, SemanticSymbol, ServerStatus, WorkspaceChange,
};
use nurt_contracts::config::CodeConfig;
use nurt_contracts::env::Clock;
use nurt_contracts::record::{DiagnosticSeverity, SymbolKind};
use nurt_contracts::services::{LanguageId, ProcessHost, TextPosition};
use nurt_contracts::stage::{CancelToken, Event, ExecCtx, LogEvent, LogLevel};
use serde_json::{Value, json};

use crate::config::{self, ClientSettings};
use crate::diagnostics::QuietWait;
use crate::pool::{AcquireRequest, ServerPool};
use crate::rename::{PositionUnit, workspace_change};
use crate::server::{LanguageServer, LspError};
use crate::sync::{self, CandidateLimits, path_to_uri, uri_to_path};

/// Longest wait for the end of project loading after a non-empty answer.
pub const WARM_WAIT: Duration = Duration::from_secs(5);

/// Largest number of repetitions of a request answered during loading.
const WARM_ROUNDS: usize = 5;

/// Largest number of project files opened before `references` and
/// `rename`, so that files the server has not loaded yet are included.
pub const PREOPEN_MAX: usize = 60;

/// Longest wait for published diagnostics used as the context of code
/// actions.
const ACTION_DIAGNOSTICS_WAIT: Duration = Duration::from_secs(2);

/// Shortest time limit given to a single request.
const REQUEST_MIN: Duration = Duration::from_millis(1);

/// Language server pool behind the [`SemanticProvider`] of the code group.
///
/// The provider stops its servers when it is dropped or with
/// [`LspProvider::shutdown`].
#[derive(Debug)]
pub struct LspProvider {
    pool: ServerPool,
}

impl LspProvider {
    /// Provider with the settings of the `[code]` configuration; servers are
    /// started through `host`, idle and retry periods measured on `clock`.
    #[must_use]
    pub fn new(host: Arc<dyn ProcessHost>, clock: Arc<dyn Clock>, config: &CodeConfig) -> Self {
        Self::with_settings(host, clock, ClientSettings::from_config(config))
    }

    /// Provider with explicit settings.
    #[must_use]
    pub fn with_settings(
        host: Arc<dyn ProcessHost>,
        clock: Arc<dyn Clock>,
        settings: ClientSettings,
    ) -> Self {
        Self {
            pool: ServerPool::new(host, clock, settings),
        }
    }

    /// Server pool of the provider.
    #[must_use]
    pub fn pool(&self) -> &ServerPool {
        &self.pool
    }

    /// Stops every server; returns how many stopped.
    pub fn shutdown(&self) -> usize {
        self.pool.stop(None)
    }

    /// Returns the session of the server for the scope.
    fn session<'a>(
        &'a self,
        ctx: &'a ExecCtx,
        scope: &SemanticScope,
        path: &Path,
    ) -> SemanticResult<Session<'a>> {
        let language = match &scope.language {
            Some(language) => config::normalize_language(language.as_str()),
            None => (if path.is_dir() {
                config::language_for_root(path)
            } else {
                config::language_for_path(path)
            })
            .map(str::to_owned)
            .ok_or_else(|| {
                SemanticError::new(
                    SemanticErrorKind::Unavailable,
                    format!(
                        "no language server is known for {}; set language",
                        path.display()
                    ),
                )
            })?,
        };
        let settings = self.pool.settings();
        let mut timeout = settings.request_timeout(scope.timeout);
        if let Some(remaining) = ctx.remaining() {
            timeout = timeout.min(remaining);
        }
        let started = Instant::now();
        let request = AcquireRequest {
            language: &language,
            root: &scope.root,
            timeout,
            cancel: ctx.cancel(),
        };
        let server = self.pool.acquire(&request).map_err(semantic_error)?;
        server.refresh_documents(settings.file_bytes_max);
        let unit = server
            .capabilities()
            .get("positionEncoding")
            .and_then(Value::as_str)
            .map_or(PositionUnit::Utf16, |kind| {
                PositionUnit::from_kind(&PositionEncodingKind::from(kind.to_owned()))
            });
        Ok(Session {
            provider: self,
            ctx,
            server,
            unit,
            language,
            root: scope.root.clone(),
            deadline: started + timeout,
            texts: RefCell::new(HashMap::new()),
        })
    }

    /// Runs the request that needs a position in a document.
    fn positional(
        &self,
        ctx: &ExecCtx,
        scope: &SemanticScope,
        at: &DocumentPosition,
        capability: (&str, &str),
        extra: Option<(&str, Value)>,
    ) -> SemanticResult<Vec<Location>> {
        let session = self.session(ctx, scope, &at.path)?;
        session.require(capability.0, capability.1)?;
        session.open(&at.path, None)?;
        let mut params = session.position_params(at)?;
        if let (Some((key, value)), Some(object)) = (extra, params.as_object_mut()) {
            object.insert(key.to_owned(), value);
        }
        let answer = session.ask(capability.1, &params)?;
        Ok(session.locations(&answer))
    }
}

/// Converts a pool or server failure to the error of the code group.
#[must_use]
pub fn semantic_error(error: LspError) -> SemanticError {
    let message = error.to_string();
    match error {
        LspError::Missing { server, .. } => {
            let hint = if server.is_empty() {
                "set code.servers.<language>.command to a language server".to_owned()
            } else {
                config::install_hint(&server).map_or_else(
                    || format!("install {server} or set code.servers.<language>.command"),
                    str::to_owned,
                )
            };
            let error = SemanticError::new(SemanticErrorKind::Unavailable, message).with_fix(hint);
            if server.is_empty() {
                error
            } else {
                error.with_server(server)
            }
        }
        LspError::Unavailable { server, .. }
        | LspError::Closed { server, .. }
        | LspError::Rpc { server, .. } => {
            SemanticError::new(SemanticErrorKind::Failed, message).with_server(server)
        }
        LspError::Timeout { server } => {
            SemanticError::new(SemanticErrorKind::TimedOut, message).with_server(server)
        }
        LspError::Cancelled(_) => SemanticError::new(SemanticErrorKind::Cancelled, message),
    }
}

struct Answer {
    value: Value,
    empty: bool,
    error: Option<SemanticError>,
    loading: bool,
}

/// One request of a command to one server.
struct Session<'a> {
    provider: &'a LspProvider,
    ctx: &'a ExecCtx,
    server: LanguageServer,
    unit: PositionUnit,
    language: String,
    root: PathBuf,
    deadline: Instant,
    texts: RefCell<HashMap<PathBuf, Option<String>>>,
}

impl Session<'_> {
    /// Returns the token of cancellation of the request.
    fn cancel(&self) -> &CancelToken {
        self.ctx.cancel()
    }

    /// Returns the time left until the deadline.
    fn remaining(&self) -> Duration {
        self.deadline
            .saturating_duration_since(Instant::now())
            .max(REQUEST_MIN)
    }

    /// Checks that the server supports the capability, otherwise reports the unsupported method.
    fn require(&self, capability: &str, method: &str) -> SemanticResult<()> {
        if self.server.supports(capability, method) {
            return Ok(());
        }
        Err(SemanticError::new(
            SemanticErrorKind::Unsupported,
            format!(
                "language server {} does not support {method}",
                self.server.name()
            ),
        )
        .with_server(self.server.name()))
    }

    /// Returns the text of the file, or `None` when it is too large or unreadable.
    fn text(&self, path: &Path) -> Option<String> {
        let max = self.provider.pool.settings().file_bytes_max;
        self.texts
            .borrow_mut()
            .entry(path.to_path_buf())
            .or_insert_with(|| sync::read_text(path, max))
            .clone()
    }

    /// Opens `path` in the server with `text`, or with the content on disk.
    fn open(&self, path: &Path, text: Option<&str>) -> SemanticResult<()> {
        let language_id = config::language_id(path, &self.language);
        if let Some(text) = text {
            self.texts
                .borrow_mut()
                .insert(path.to_path_buf(), Some(text.to_owned()));
            self.server.sync_document(path, &language_id, text, None);
            return Ok(());
        }
        let stamp = sync::file_stamp(path);
        let content = self.text(path).ok_or_else(|| {
            SemanticError::new(
                SemanticErrorKind::Failed,
                format!(
                    "cannot read {}: the file is missing, binary, not UTF-8 or larger than code.file_bytes_max",
                    path.display()
                ),
            )
        })?;
        self.server
            .sync_document(path, &language_id, &content, stamp);
        Ok(())
    }

    /// Converts the path to a URI.
    fn uri(&self, path: &Path) -> SemanticResult<String> {
        path_to_uri(path).ok_or_else(|| {
            SemanticError::new(
                SemanticErrorKind::Failed,
                format!("{} is not an absolute path", path.display()),
            )
        })
    }

    /// Builds the position parameters of the request.
    fn position_params(&self, at: &DocumentPosition) -> SemanticResult<Value> {
        let text = self.text(&at.path);
        Ok(json!({
            "textDocument": {"uri": self.uri(&at.path)?},
            "position": to_lsp(text.as_deref(), at.position, self.unit),
        }))
    }

    /// Converts the location to the range of the protocol.
    fn range_value(&self, location: &Location) -> Value {
        let text = self.text(&location.path);
        json!({
            "start": to_lsp(text.as_deref(), location.start, self.unit),
            "end": to_lsp(text.as_deref(), location.end, self.unit),
        })
    }

    /// Converts the range of the protocol to a location in the file.
    fn location(&self, path: PathBuf, range: &Value) -> Option<Location> {
        let text = self.text(&path);
        let start = from_lsp(text.as_deref(), range.get("start")?, self.unit)?;
        let end = range
            .get("end")
            .and_then(|end| from_lsp(text.as_deref(), end, self.unit))
            .unwrap_or(start);
        Some(Location { path, start, end })
    }

    /// Reads the location from the item of a response.
    fn location_of(&self, item: &Value) -> Option<Location> {
        let uri = item
            .get("uri")
            .or_else(|| item.get("targetUri"))?
            .as_str()?;
        let path = uri_to_path(uri)?;
        let range = item
            .get("range")
            .or_else(|| item.get("targetSelectionRange"))
            .or_else(|| item.get("targetRange"));
        match range {
            Some(range) => self.location(path, range),
            None => Some(Location {
                path,
                start: TextPosition { line: 1, column: 1 },
                end: TextPosition { line: 1, column: 1 },
            }),
        }
    }

    /// Locations of a `Location`, `Location[]` or `LocationLink[]` answer,
    /// without repetitions.
    fn locations(&self, answer: &Value) -> Vec<Location> {
        let items: Vec<&Value> = match answer {
            Value::Array(items) => items.iter().collect(),
            Value::Null => Vec::new(),
            other => vec![other],
        };
        let mut found: Vec<Location> = Vec::new();
        for item in items {
            if let Some(location) = self.location_of(item)
                && !found.contains(&location)
            {
                found.push(location);
            }
        }
        found
    }

    /// Sends the request and waits for the answer until the deadline, retrying while the server loads.
    fn ask(&self, method: &str, params: &Value) -> SemanticResult<Value> {
        let patience = Instant::now() + WARM_WAIT;
        let mut answer = self.attempt(method, params)?;
        let mut round = 0;
        while round < WARM_ROUNDS && answer.loading && (answer.empty || round == 0) {
            self.note_loading();
            let wait = if answer.empty {
                self.remaining()
            } else {
                self.remaining()
                    .min(patience.saturating_duration_since(Instant::now()))
            };
            let ready = !wait.is_zero() && self.server.progress().wait_settled(wait, self.cancel());
            if !ready && answer.empty {
                return Err(self.loading_error());
            }
            if !ready {
                break;
            }
            let retried = self.attempt(method, params)?;
            round += 1;
            // A failed repetition does not take back an answer that was
            // already given: the server only had not finished loading.
            if retried.error.is_some() && answer.error.is_none() && !answer.empty {
                break;
            }
            answer = retried;
        }
        match answer.error {
            Some(error) => Err(error),
            None => Ok(answer.value),
        }
    }

    /// Builds the error for a server that is still loading.
    fn loading_error(&self) -> SemanticError {
        if self.cancel().is_cancelled() {
            return SemanticError::new(SemanticErrorKind::Cancelled, "the request was cancelled");
        }
        SemanticError::new(
            SemanticErrorKind::TimedOut,
            format!(
                "language server {} did not finish loading the project within the time limit",
                self.server.name()
            ),
        )
        .with_server(self.server.name())
    }

    /// Makes one attempt of the request.
    fn attempt(&self, method: &str, params: &Value) -> SemanticResult<Answer> {
        let progress = self.server.progress();
        let loads = progress.loads();
        let busy_before = progress.busy();
        let result = self
            .server
            .request(method, params.clone(), self.remaining(), self.cancel());
        let loading = busy_before || progress.busy() || progress.loads() != loads;
        match result {
            Ok(value) => Ok(Answer {
                empty: is_empty(&value),
                value,
                error: None,
                loading,
            }),
            Err(error @ LspError::Rpc { .. }) => Ok(Answer {
                value: Value::Null,
                empty: true,
                error: Some(semantic_error(error)),
                loading,
            }),
            Err(error) => Err(semantic_error(error)),
        }
    }

    /// Reports the progress of the loading of the server.
    fn note_loading(&self) {
        let note = self.server.progress().last_note().unwrap_or_default();
        let message = format!("{} is loading the project {note}", self.server.name());
        self.ctx.emit(Event::Log(LogEvent {
            level: LogLevel::Info,
            message: message.trim_end().to_owned(),
            source: Some(self.server.name().to_owned()),
        }));
    }

    /// Opens project files that contain the identifier at `at` and are
    /// handled by the same server.
    fn open_candidates(&self, at: &DocumentPosition) {
        let Some(word) = self
            .text(&at.path)
            .and_then(|text| word_at(&text, at.position))
        else {
            return;
        };
        let program = self.server.name().to_owned();
        let same_server = RefCell::new(HashMap::<&'static str, bool>::new());
        let accept = |path: &Path| {
            path != at.path
                && config::language_for_path(path).is_some_and(|language| {
                    *same_server.borrow_mut().entry(language).or_insert_with(|| {
                        self.provider
                            .pool
                            .command_for(language, &self.root)
                            .is_ok_and(|command| command.name == program)
                    })
                })
        };
        let settings = self.provider.pool.settings();
        let limits = CandidateLimits {
            max_files: PREOPEN_MAX,
            max_scanned: settings.index_max_files,
            max_bytes: settings.file_bytes_max,
        };
        for path in sync::candidate_files(&self.root, &word, accept, limits) {
            self.open(&path, None).ok();
        }
    }

    /// Converts the symbol of the response to a semantic symbol.
    fn symbol(
        &self,
        item: &Value,
        path: Option<&Path>,
        container: Option<&str>,
        depth: u32,
    ) -> Option<SemanticSymbol> {
        let name = item.get("name")?.as_str()?.to_owned();
        let (path, whole, selection) = match item.get("location") {
            Some(location) => {
                let path = uri_to_path(location.get("uri")?.as_str()?)?;
                let range = location.get("range");
                (path, range, range)
            }
            None => {
                let path = match item.get("uri").and_then(Value::as_str) {
                    Some(uri) => uri_to_path(uri)?,
                    None => path?.to_path_buf(),
                };
                (
                    path,
                    item.get("range"),
                    item.get("selectionRange").or_else(|| item.get("range")),
                )
            }
        };
        let fallback = Location {
            path: path.clone(),
            start: TextPosition { line: 1, column: 1 },
            end: TextPosition { line: 1, column: 1 },
        };
        let location = whole
            .and_then(|range| self.location(path.clone(), range))
            .unwrap_or(fallback);
        let name_position = selection
            .and_then(|range| self.location(path, range))
            .map_or(location.start, |selection| selection.start);
        let container = item
            .get("containerName")
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty())
            .or(container)
            .map(str::to_owned);
        Some(SemanticSymbol {
            name,
            kind: symbol_kind(item.get("kind").and_then(Value::as_u64).unwrap_or(0)),
            container,
            depth,
            location,
            name_position,
            detail: item
                .get("detail")
                .and_then(Value::as_str)
                .filter(|text| !text.is_empty())
                .map(str::to_owned),
        })
    }

    /// Flattens the symbols with their children.
    fn flatten(
        &self,
        items: &[Value],
        path: &Path,
        container: Option<&str>,
        depth: u32,
        into: &mut Vec<SemanticSymbol>,
    ) {
        for item in items {
            let Some(symbol) = self.symbol(item, Some(path), container, depth) else {
                continue;
            };
            let qualified = match &symbol.container {
                Some(outer) => format!("{outer}.{}", symbol.name),
                None => symbol.name.clone(),
            };
            into.push(symbol);
            if let Some(children) = item.get("children").and_then(Value::as_array) {
                self.flatten(children, path, Some(&qualified), depth + 1, into);
            }
        }
    }

    /// Converts the diagnostic to a semantic diagnostic.
    fn diagnostic(&self, path: &Path, item: &Diagnostic) -> SemanticDiagnostic {
        let range = serde_json::to_value(item.range).unwrap_or(Value::Null);
        let fallback = Location {
            path: path.to_path_buf(),
            start: TextPosition { line: 1, column: 1 },
            end: TextPosition { line: 1, column: 1 },
        };
        let related = item
            .related_information
            .iter()
            .flatten()
            .filter_map(|info| {
                let value = serde_json::to_value(&info.location).ok()?;
                Some(RelatedInfo {
                    location: self.location_of(&value)?,
                    message: info.message.clone(),
                })
            })
            .collect();
        SemanticDiagnostic {
            range: self
                .location(path.to_path_buf(), &range)
                .unwrap_or(fallback),
            severity: severity(item.severity),
            message: collapse_whitespace(&item.message),
            code: item.code.as_ref().map(|code| match code {
                NumberOrString::Number(number) => number.to_string(),
                NumberOrString::String(text) => text.clone(),
            }),
            source: item.source.clone(),
            related,
        }
    }

    /// Diagnostics of the file. A server that offers pull diagnostics, in its
    /// capabilities or by a registration, is asked with
    /// `textDocument/diagnostic`; otherwise the publication of the file is
    /// waited for up to `timeout`. A registration that arrives during that
    /// wait ends it and the server is asked at once: pyright registers pull
    /// diagnostics only after the document is opened and then publishes
    /// nothing. `None` when the server published nothing in time.
    fn file_diagnostics(
        &self,
        path: &Path,
        timeout: Duration,
    ) -> SemanticResult<Option<Vec<Diagnostic>>> {
        let pulls = || {
            self.server
                .supports("diagnosticProvider", "textDocument/diagnostic")
        };
        if !pulls() {
            if let Some(items) = self.published(path, timeout, &pulls)? {
                return Ok(Some(items));
            }
            if !pulls() {
                return Ok(None);
            }
        }
        let params = json!({"textDocument": {"uri": self.uri(path)?}});
        let report = self.ask("textDocument/diagnostic", &params)?;
        Ok(Some(
            report
                .get("items")
                .and_then(Value::as_array)
                .map(|items| crate::diagnostics::parse_items(items))
                .unwrap_or_default(),
        ))
    }

    /// Waits for the diagnostics published for the file; `give_up` ends the
    /// wait early with `None`.
    fn published(
        &self,
        path: &Path,
        timeout: Duration,
        give_up: &dyn Fn() -> bool,
    ) -> SemanticResult<Option<Vec<Diagnostic>>> {
        let uri = self.uri(path)?;
        let version = self.server.document_version(path).unwrap_or(0);
        let wait = QuietWait {
            timeout,
            quiet: self.provider.pool.settings().diagnostics_quiet,
            cancel: self.cancel(),
        };
        let progress = self.server.progress();
        Ok(self.server.published_diagnostics().wait_unless(
            &uri,
            version,
            &wait,
            || progress.busy(),
            give_up,
        ))
    }

    /// Converts the item of the call hierarchy to an edge.
    fn call_edge(
        &self,
        call: &Value,
        direction: CallDirection,
        origin: Option<&Path>,
    ) -> Option<CallEdge> {
        let key = if direction == CallDirection::Incoming {
            "from"
        } else {
            "to"
        };
        let item = call.get(key)?;
        let symbol = self.symbol(item, None, None, 0)?;
        let sites_path = match direction {
            CallDirection::Incoming => symbol.location.path.clone(),
            CallDirection::Outgoing | CallDirection::Both => origin?.to_path_buf(),
        };
        let calls = call
            .get("fromRanges")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|range| self.location(sites_path.clone(), range))
            .collect();
        Some(CallEdge {
            direction,
            symbol,
            calls,
        })
    }
}

impl SemanticProvider for LspProvider {
    /// Searches the symbols of the workspace.
    fn workspace_symbols(
        &self,
        ctx: &ExecCtx,
        scope: &SemanticScope,
        query: &str,
    ) -> SemanticResult<Vec<SemanticSymbol>> {
        let session = self.session(ctx, scope, &scope.root)?;
        session.require("workspaceSymbolProvider", "workspace/symbol")?;
        let answer = session.ask("workspace/symbol", &json!({"query": query}))?;
        Ok(answer
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|item| session.symbol(item, None, None, 0))
            .collect())
    }

    /// Lists the symbols of the document.
    fn document_symbols(
        &self,
        ctx: &ExecCtx,
        scope: &SemanticScope,
        path: &Path,
    ) -> SemanticResult<Vec<SemanticSymbol>> {
        let session = self.session(ctx, scope, path)?;
        session.require("documentSymbolProvider", "textDocument/documentSymbol")?;
        session.open(path, None)?;
        let params = json!({"textDocument": {"uri": session.uri(path)?}});
        let answer = session.ask("textDocument/documentSymbol", &params)?;
        let mut symbols = Vec::new();
        if let Some(items) = answer.as_array() {
            session.flatten(items, path, None, 0, &mut symbols);
        }
        Ok(symbols)
    }

    /// Finds the definition of the symbol at the position.
    fn definition(
        &self,
        ctx: &ExecCtx,
        scope: &SemanticScope,
        at: &DocumentPosition,
    ) -> SemanticResult<Vec<Location>> {
        self.positional(
            ctx,
            scope,
            at,
            ("definitionProvider", "textDocument/definition"),
            None,
        )
    }

    /// Finds the references of the symbol at the position.
    fn references(
        &self,
        ctx: &ExecCtx,
        scope: &SemanticScope,
        at: &DocumentPosition,
        include_declaration: bool,
    ) -> SemanticResult<Vec<Location>> {
        let session = self.session(ctx, scope, &at.path)?;
        session.require("referencesProvider", "textDocument/references")?;
        session.open(&at.path, None)?;
        session.open_candidates(at);
        let mut params = session.position_params(at)?;
        if let Some(object) = params.as_object_mut() {
            object.insert(
                "context".to_owned(),
                json!({"includeDeclaration": include_declaration}),
            );
        }
        let answer = session.ask("textDocument/references", &params)?;
        Ok(session.locations(&answer))
    }

    /// Returns the hover information at the position.
    fn hover(
        &self,
        ctx: &ExecCtx,
        scope: &SemanticScope,
        at: &DocumentPosition,
    ) -> SemanticResult<Option<HoverInfo>> {
        let session = self.session(ctx, scope, &at.path)?;
        session.require("hoverProvider", "textDocument/hover")?;
        session.open(&at.path, None)?;
        let answer = session.ask("textDocument/hover", &session.position_params(at)?)?;
        let contents = answer.get("contents").map(hover_text).unwrap_or_default();
        let contents = contents.trim();
        if contents.is_empty() {
            return Ok(None);
        }
        let range = answer
            .get("range")
            .and_then(|range| session.location(at.path.clone(), range));
        Ok(Some(HoverInfo {
            contents: contents.to_owned(),
            range,
        }))
    }

    /// Finds the implementations of the symbol at the position.
    fn implementations(
        &self,
        ctx: &ExecCtx,
        scope: &SemanticScope,
        at: &DocumentPosition,
    ) -> SemanticResult<Vec<Location>> {
        self.positional(
            ctx,
            scope,
            at,
            ("implementationProvider", "textDocument/implementation"),
            None,
        )
    }

    /// Finds the definition of the type of the symbol at the position.
    fn type_definition(
        &self,
        ctx: &ExecCtx,
        scope: &SemanticScope,
        at: &DocumentPosition,
    ) -> SemanticResult<Vec<Location>> {
        self.positional(
            ctx,
            scope,
            at,
            ("typeDefinitionProvider", "textDocument/typeDefinition"),
            None,
        )
    }

    /// Returns the calls to or from the symbol at the position.
    fn call_hierarchy(
        &self,
        ctx: &ExecCtx,
        scope: &SemanticScope,
        at: &DocumentPosition,
        direction: CallDirection,
    ) -> SemanticResult<Vec<CallEdge>> {
        let session = self.session(ctx, scope, &at.path)?;
        session.require("callHierarchyProvider", "textDocument/prepareCallHierarchy")?;
        session.open(&at.path, None)?;
        let prepared = session.ask(
            "textDocument/prepareCallHierarchy",
            &session.position_params(at)?,
        )?;
        let Some(item) = prepared.as_array().and_then(|items| items.first()).cloned() else {
            return Ok(Vec::new());
        };
        let origin = item
            .get("uri")
            .and_then(Value::as_str)
            .and_then(uri_to_path);
        let mut edges = Vec::new();
        for side in [CallDirection::Incoming, CallDirection::Outgoing] {
            if direction != CallDirection::Both && direction != side {
                continue;
            }
            let method = if side == CallDirection::Incoming {
                "callHierarchy/incomingCalls"
            } else {
                "callHierarchy/outgoingCalls"
            };
            let answer = session.ask(method, &json!({"item": item}))?;
            edges.extend(
                answer
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|call| session.call_edge(call, side, origin.as_deref())),
            );
        }
        Ok(edges)
    }

    /// Lists the code actions for the position or the range.
    fn code_actions(
        &self,
        ctx: &ExecCtx,
        scope: &SemanticScope,
        range: &Location,
    ) -> SemanticResult<Vec<CodeActionInfo>> {
        let session = self.session(ctx, scope, &range.path)?;
        session.require("codeActionProvider", "textDocument/codeAction")?;
        session.open(&range.path, None)?;
        let wait = session.remaining().min(ACTION_DIAGNOSTICS_WAIT);
        let first = range.start.line.saturating_sub(1);
        let last = range.end.line.saturating_sub(1).max(first);
        let known: Vec<Value> = session
            .file_diagnostics(&range.path, wait)?
            .unwrap_or_default()
            .iter()
            .filter(|item| item.range.start.line <= last && item.range.end.line >= first)
            .filter_map(|item| serde_json::to_value(item).ok())
            .collect();
        let params = json!({
            "textDocument": {"uri": session.uri(&range.path)?},
            "range": session.range_value(range),
            "context": {"diagnostics": known},
        });
        let answer = session.ask("textDocument/codeAction", &params)?;
        let text_of = |path: &Path| session.text(path);
        Ok(answer
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|item| code_action(item, session.unit, &text_of))
            .collect())
    }

    /// Returns the diagnostics of the file.
    fn diagnostics(
        &self,
        ctx: &ExecCtx,
        scope: &SemanticScope,
        path: &Path,
        text: Option<&str>,
    ) -> SemanticResult<Vec<SemanticDiagnostic>> {
        let session = self.session(ctx, scope, path)?;
        session.open(path, text)?;
        let items = session
            .file_diagnostics(path, session.remaining())?
            .ok_or_else(|| session.loading_error_for_diagnostics())?;
        Ok(items
            .iter()
            .map(|item| session.diagnostic(path, item))
            .collect())
    }

    /// Computes the changes that rename the symbol at the position.
    fn rename(
        &self,
        ctx: &ExecCtx,
        scope: &SemanticScope,
        at: &DocumentPosition,
        new_name: &str,
    ) -> SemanticResult<WorkspaceChange> {
        let session = self.session(ctx, scope, &at.path)?;
        session.require("renameProvider", "textDocument/rename")?;
        session.open(&at.path, None)?;
        session.open_candidates(at);
        let mut params = session.position_params(at)?;
        if let Some(object) = params.as_object_mut() {
            object.insert("newName".to_owned(), Value::String(new_name.to_owned()));
        }
        let answer = session.ask("textDocument/rename", &params)?;
        let text_of = |path: &Path| session.text(path);
        workspace_change(&answer, session.unit, &text_of)
    }

    /// Returns the status of the servers, optionally for one language.
    fn server_status(&self, ctx: &ExecCtx, language: Option<&LanguageId>) -> Vec<ServerStatus> {
        let settings = self.pool.settings();
        let languages: Vec<String> = match language {
            Some(language) => vec![config::normalize_language(language.as_str())],
            None => settings
                .languages()
                .into_iter()
                .map(str::to_owned)
                .collect(),
        };
        let cwd = PathBuf::from(ctx.options().base.clone().unwrap_or_else(|| ".".to_owned()));
        let running = self.pool.status();
        languages
            .iter()
            .filter_map(|name| {
                let id = LanguageId::new(name.clone()).ok()?;
                let program = settings
                    .command(name)
                    .and_then(|command| command.first())
                    .cloned();
                let server = program.as_deref().map(config::program_name);
                let allowed = program
                    .as_deref()
                    .is_some_and(|program| settings.allows(name, program));
                let found = self.pool.command_for(name, &cwd).is_ok();
                let active = running.iter().find(|status| {
                    Some(&status.server) == server.as_ref()
                        && (status.languages.is_empty()
                            || status.languages.contains(name)
                            || shares_server(settings, name, &status.languages))
                });
                Some(ServerStatus {
                    language: id,
                    server,
                    found,
                    allowed,
                    running: active.is_some(),
                    pid: active.and_then(|status| status.pid),
                    server_name: active.and_then(|status| status.server_name.clone()),
                    root: active.map(|status| status.root.clone()),
                    loading: active.is_some_and(|status| status.loading),
                })
            })
            .collect()
    }
}

impl Session<'_> {
    /// Builds the error for diagnostics requested while the server is loading.
    fn loading_error_for_diagnostics(&self) -> SemanticError {
        if self.cancel().is_cancelled() {
            return SemanticError::new(SemanticErrorKind::Cancelled, "the request was cancelled");
        }
        SemanticError::new(
            SemanticErrorKind::TimedOut,
            format!(
                "language server {} published no diagnostics within the time limit",
                self.server.name()
            ),
        )
        .with_server(self.server.name())
    }
}

/// Returns `true` when `language` uses the same server command as one of
/// `served`.
fn shares_server(settings: &ClientSettings, language: &str, served: &[String]) -> bool {
    let command = settings.command(language);
    served
        .iter()
        .any(|other| settings.command(other) == command)
}

/// Converts the code action of the response to a semantic code action.
fn code_action(
    item: &Value,
    unit: PositionUnit,
    text_of: &dyn Fn(&Path) -> Option<String>,
) -> Option<CodeActionInfo> {
    let title = item.get("title")?.as_str()?.to_owned();
    if let Some(command) = item.get("command").and_then(Value::as_str) {
        return Some(CodeActionInfo {
            title,
            kind: None,
            preferred: false,
            edit: None,
            command: Some(command.to_owned()),
        });
    }
    // An action whose edit cannot be converted is left out: listed without
    // its edit it would claim a fix that changes nothing.
    let edit = match item.get("edit") {
        Some(edit) => Some(workspace_change(edit, unit, text_of).ok()?),
        None => None,
    };
    Some(CodeActionInfo {
        title,
        kind: item.get("kind").and_then(Value::as_str).map(str::to_owned),
        preferred: item.get("isPreferred").and_then(Value::as_bool) == Some(true),
        edit,
        command: item
            .pointer("/command/command")
            .and_then(Value::as_str)
            .map(str::to_owned),
    })
}

/// Reports whether the value is null, empty or an empty collection.
fn is_empty(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::Array(items) => items.is_empty(),
        Value::Object(members) => members.is_empty(),
        Value::Bool(_) | Value::Number(_) | Value::String(_) => false,
    }
}

/// Replaces runs of white space with a single space.
fn collapse_whitespace(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Text of the `contents` of a hover answer: Markdown or plain text, a
/// marked string, or a list of them separated by blank lines.
#[must_use]
pub fn hover_text(contents: &Value) -> String {
    match contents {
        Value::String(text) => text.clone(),
        Value::Array(items) => items
            .iter()
            .map(hover_text)
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n"),
        Value::Object(_) => {
            let value = contents
                .get("value")
                .and_then(Value::as_str)
                .unwrap_or_default();
            match contents.get("language").and_then(Value::as_str) {
                Some(language) => format!("```{language}\n{value}\n```"),
                None => value.to_owned(),
            }
        }
        Value::Null | Value::Bool(_) | Value::Number(_) => String::new(),
    }
}

/// Converts the severity of the protocol to the diagnostic severity.
fn severity(severity: Option<LspSeverity>) -> DiagnosticSeverity {
    match severity {
        Some(LspSeverity::WARNING) => DiagnosticSeverity::Warning,
        Some(LspSeverity::INFORMATION) => DiagnosticSeverity::Info,
        Some(LspSeverity::HINT) => DiagnosticSeverity::Hint,
        _ => DiagnosticSeverity::Error,
    }
}

/// Kind of the code group for a protocol `SymbolKind` number.
///
/// The numbers are the values of the `SymbolKind` enumeration of the
/// Language Server Protocol 3.17 specification.
#[must_use]
pub fn symbol_kind(kind: u64) -> SymbolKind {
    match kind {
        1..=4 => SymbolKind::Module,
        5 => SymbolKind::Class,
        6 | 9 => SymbolKind::Method,
        7 | 8 | 20 | 22 => SymbolKind::Field,
        10 => SymbolKind::Enum,
        11 => SymbolKind::Interface,
        12 | 24 | 25 => SymbolKind::Function,
        13 | 15..=19 | 21 => SymbolKind::Variable,
        14 => SymbolKind::Constant,
        23 => SymbolKind::Struct,
        26 => SymbolKind::Type,
        _ => SymbolKind::Other,
    }
}

/// Returns the text of the line, counted from one.
fn line_text(text: &str, line: u32) -> Option<&str> {
    let index = usize::try_from(line.checked_sub(1)?).ok()?;
    crate::rename::split_lines(text)
        .into_iter()
        .nth(index)
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
}

/// Returns the width of the character in the unit of positions.
fn width(character: char, unit: PositionUnit) -> u32 {
    let units = match unit {
        PositionUnit::Utf8 => character.len_utf8(),
        PositionUnit::Utf16 => character.len_utf16(),
        PositionUnit::Utf32 => 1,
    };
    u32::try_from(units).unwrap_or(u32::MAX)
}

/// Protocol position of a one-based line and character column.
#[must_use]
pub fn to_lsp(text: Option<&str>, position: TextPosition, unit: PositionUnit) -> Value {
    let line = position.line.saturating_sub(1);
    let columns = usize::try_from(position.column.saturating_sub(1)).unwrap_or(usize::MAX);
    let character = match text.and_then(|text| line_text(text, position.line)) {
        Some(line_text) => {
            let counted: u32 = line_text
                .chars()
                .take(columns)
                .map(|character| width(character, unit))
                .sum();
            let beyond = columns.saturating_sub(line_text.chars().count());
            counted.saturating_add(u32::try_from(beyond).unwrap_or(u32::MAX))
        }
        None => u32::try_from(columns).unwrap_or(u32::MAX),
    };
    json!({"line": line, "character": character})
}

/// One-based line and character column of a protocol position.
#[must_use]
pub fn from_lsp(text: Option<&str>, position: &Value, unit: PositionUnit) -> Option<TextPosition> {
    let line = u32::try_from(position.get("line")?.as_u64()?)
        .ok()?
        .saturating_add(1);
    let character = u32::try_from(position.get("character")?.as_u64()?).ok()?;
    let column = match text.and_then(|text| line_text(text, line)) {
        Some(line_text) => {
            let mut units = 0u32;
            let mut columns = 0u32;
            for current in line_text.chars() {
                if units >= character {
                    break;
                }
                units = units.saturating_add(width(current, unit));
                columns += 1;
            }
            // A character beyond the end of the line stands for the end of the
            // line (LSP 3.17, `Position`), not for a column past it.
            columns
        }
        None => character,
    };
    Some(TextPosition {
        line,
        column: column.saturating_add(1),
    })
}

/// Identifier that contains or starts at a position.
#[must_use]
pub fn word_at(text: &str, position: TextPosition) -> Option<String> {
    let line = line_text(text, position.line)?;
    let characters: Vec<char> = line.chars().collect();
    let is_ident =
        |character: &char| character.is_alphanumeric() || *character == '_' || *character == '$';
    let mut index = usize::try_from(position.column.checked_sub(1)?).ok()?;
    if !characters.get(index).is_some_and(is_ident) {
        index = index
            .checked_sub(1)
            .filter(|before| characters.get(*before).is_some_and(is_ident))?;
    }
    let start = characters
        .get(..index)
        .unwrap_or_default()
        .iter()
        .rposition(|character| !is_ident(character))
        .map_or(0, |found| found + 1);
    let end = characters
        .get(index..)
        .unwrap_or_default()
        .iter()
        .position(|character| !is_ident(character))
        .map_or(characters.len(), |found| index + found);
    let word: String = characters
        .get(start..end)
        .unwrap_or_default()
        .iter()
        .collect();
    (!word.is_empty()).then_some(word)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: emptiness covers every kind of json value.
    #[test]
    fn emptiness_covers_every_kind_of_json_value() {
        assert!(is_empty(&Value::Null));
        assert!(is_empty(&json!([])));
        assert!(is_empty(&json!({})));
        for value in [json!(0), json!(""), json!(false), json!([null])] {
            assert!(!is_empty(&value), "{value}");
        }
    }

    /// Covers the case: lines are split at line feeds or else at carriage returns.
    #[test]
    fn lines_are_split_at_line_feeds_or_else_at_carriage_returns() {
        assert_eq!(line_text("one\rtwo\rthree", 2), Some("two"));
        assert_eq!(line_text("one\r\ntwo\r\n", 2), Some("two"));
        assert_eq!(line_text("a\rb\nc", 1), Some("a\rb"));
        assert_eq!(line_text("one", 0), None);
        assert_eq!(line_text("one", 2), None);
    }

    /// Covers the case: runs of white space collapse to one space.
    #[test]
    fn runs_of_white_space_collapse_to_one_space() {
        assert_eq!(collapse_whitespace(" a \n b\t c "), "a b c");
        assert_eq!(collapse_whitespace(""), "");
    }

    /// Covers the case: severity defaults to error.
    #[test]
    fn severity_defaults_to_error() {
        assert_eq!(severity(None), DiagnosticSeverity::Error);
        assert_eq!(
            severity(Some(LspSeverity::WARNING)),
            DiagnosticSeverity::Warning
        );
        assert_eq!(
            severity(Some(LspSeverity::INFORMATION)),
            DiagnosticSeverity::Info
        );
        assert_eq!(severity(Some(LspSeverity::HINT)), DiagnosticSeverity::Hint);
    }

    /// Covers the case: code actions carry their command kind and preference.
    #[test]
    fn code_actions_carry_their_command_kind_and_preference() {
        let no_text = |_: &Path| None;
        let plain = json!({"title": "t", "command": "c"});
        let bare = code_action(&plain, PositionUnit::Utf16, &no_text).unwrap();
        assert_eq!(bare.command.as_deref(), Some("c"));
        assert!(bare.edit.is_none() && !bare.preferred && bare.kind.is_none());
        let full = code_action(
            &json!({"title": "t", "kind": "quickfix", "isPreferred": true,
                    "command": {"title": "x", "command": "cmd"}}),
            PositionUnit::Utf16,
            &no_text,
        )
        .unwrap();
        assert_eq!(full.kind.as_deref(), Some("quickfix"));
        assert!(full.preferred);
        assert_eq!(full.command.as_deref(), Some("cmd"));
        assert!(code_action(&json!({"command": "c"}), PositionUnit::Utf16, &no_text).is_none());
    }

    /// Covers the case: an action with an edit that cannot be converted is left out.
    #[test]
    fn an_action_with_an_edit_that_cannot_be_converted_is_left_out() {
        let no_text = |_: &Path| None;
        let action = json!({"title": "t", "edit": {"changes": {"untitled:1": [
            {"range": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 1}}, "newText": "x"}
        ]}}});
        assert!(code_action(&action, PositionUnit::Utf16, &no_text).is_none());
    }

    /// Covers the case: lines are found without their carriage returns.
    #[test]
    fn lines_are_found_without_their_carriage_returns() {
        assert_eq!(line_text("a\r\nb", 1), Some("a"));
        assert_eq!(line_text("a\r\nb", 2), Some("b"));
        assert_eq!(line_text("a\r\nb", 3), None);
        assert_eq!(line_text("a", 0), None);
    }

    /// Covers the case: character widths follow the position unit.
    #[test]
    fn character_widths_follow_the_position_unit() {
        assert_eq!(width('\u{e9}', PositionUnit::Utf8), 2);
        assert_eq!(width('\u{1f600}', PositionUnit::Utf8), 4);
        assert_eq!(width('\u{1f600}', PositionUnit::Utf16), 2);
        assert_eq!(width('\u{1f600}', PositionUnit::Utf32), 1);
    }

    /// Covers the case: positions after a surrogate pair convert in both directions.
    #[test]
    fn positions_after_a_surrogate_pair_convert_in_both_directions() {
        let text = "\u{1f600}x\r\ny\n";
        let position = TextPosition { line: 1, column: 2 };
        let protocol = to_lsp(Some(text), position, PositionUnit::Utf16);
        assert_eq!(protocol, json!({"line": 0, "character": 2}));
        assert_eq!(
            from_lsp(Some(text), &protocol, PositionUnit::Utf16),
            Some(position)
        );
        let second = TextPosition { line: 2, column: 1 };
        assert_eq!(
            to_lsp(Some(text), second, PositionUnit::Utf8),
            json!({"line": 1, "character": 0})
        );
        assert_eq!(
            from_lsp(
                Some(text),
                &json!({"line": 0, "character": 5}),
                PositionUnit::Utf8
            ),
            Some(TextPosition { line: 1, column: 3 })
        );
        let negative = json!({"line": -1, "character": 0});
        assert!(from_lsp(Some(text), &negative, PositionUnit::Utf16).is_none());
    }

    /// Covers the case: a character beyond the end of the line is the end of the line.
    #[test]
    fn a_character_beyond_the_end_of_the_line_is_the_end_of_the_line() {
        let end = TextPosition { line: 1, column: 3 };
        for character in [2, 40, 2_147_483_647] {
            assert_eq!(
                from_lsp(
                    Some("ab\n"),
                    &json!({"line": 0, "character": character}),
                    PositionUnit::Utf16
                ),
                Some(end),
                "{character}"
            );
        }
    }

    /// Covers the case: identifiers may contain dollar signs and non ascii letters.
    #[test]
    fn identifiers_may_contain_dollar_signs_and_non_ascii_letters() {
        assert_eq!(
            word_at("$x = 1", TextPosition { line: 1, column: 2 }).as_deref(),
            Some("$x")
        );
        assert_eq!(
            word_at(
                "\u{17c}\u{f3}\u{142}w = 1",
                TextPosition { line: 1, column: 3 }
            )
            .as_deref(),
            Some("\u{17c}\u{f3}\u{142}w")
        );
        assert_eq!(word_at("a", TextPosition { line: 1, column: 0 }), None);
    }

    /// Covers the case: nested hover contents are joined without empty parts.
    #[test]
    fn nested_hover_contents_are_joined_without_empty_parts() {
        assert_eq!(hover_text(&json!([["a"], "", "b"])), "a\n\nb");
        assert_eq!(
            hover_text(&json!({"language": "rust", "value": "fn f()"})),
            "```rust\nfn f()\n```"
        );
        assert_eq!(hover_text(&json!(3)), "");
    }

    /// Covers the case: a timeout is reported as timed out.
    #[test]
    fn a_timeout_is_reported_as_timed_out() {
        let error = semantic_error(LspError::Timeout {
            server: "mock".to_owned(),
        });
        assert_eq!(error.kind, SemanticErrorKind::TimedOut);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
