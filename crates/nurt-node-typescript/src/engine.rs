// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-node-typescript/src/engine.rs
// Responsibility:   Runs the SWC strip-only transform and collects its diagnostics.
// Dependencies:     swc_common, swc_ts_fast_strip
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Glue between `swc_ts_fast_strip` and the error model of this crate.
//!
//! `swc_ts_fast_strip::operate` reports every problem as a diagnostic sent to
//! a [`Handler`]. The WebAssembly module of Node.js (`amaro`) installs a
//! handler that turns the diagnostics into JSON objects and throws the first
//! one. This module installs a handler with the same behavior and keeps the
//! same fields: the error code of the diagnostic, its message, the name of the
//! file and the start and end of the primary span.

use std::sync::{Arc, Mutex};

use swc_common::errors::{DiagnosticBuilder, DiagnosticId, Emitter, HANDLER, Handler};
use swc_common::sync::Lrc;
use swc_common::{GLOBALS, SourceMap};
use swc_ts_fast_strip::{Options, operate};

/// Position in the source: the line counts from one, the column from zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RawPosition {
    /// Line number, counted from one.
    pub(crate) line: usize,
    /// Display column, counted from zero.
    pub(crate) column: usize,
}

/// One diagnostic emitted by the transform.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RawDiagnostic {
    /// The code attached to the diagnostic (`InvalidSyntax`, `UnsupportedSyntax`).
    pub(crate) code: Option<String>,
    /// The first message of the diagnostic.
    pub(crate) message: String,
    /// The name of the source file as SWC reports it.
    pub(crate) filename: Option<String>,
    /// Start of the primary span.
    pub(crate) start: Option<RawPosition>,
    /// End of the primary span.
    pub(crate) end: Option<RawPosition>,
}

/// Why the transform did not produce code.
#[derive(Debug)]
pub(crate) enum Failure {
    /// The transform emitted at least one diagnostic, or the handler counted an error.
    Diagnostics(Vec<RawDiagnostic>),
    /// The transform failed without a diagnostic; the text is its message.
    Engine(String),
}

/// Handler sink that records the diagnostics in the order of emission.
struct Collector {
    diagnostics: Arc<Mutex<Vec<RawDiagnostic>>>,
    source_map: Lrc<SourceMap>,
}

impl Emitter for Collector {
    /// Records the diagnostic of the compiler in the shared list in order of emission.
    fn emit(&mut self, builder: &mut DiagnosticBuilder<'_>) {
        let diagnostic = &**builder;
        let code = match &diagnostic.code {
            Some(DiagnosticId::Error(text) | DiagnosticId::Lint(text)) => Some(text.clone()),
            None => None,
        };
        let message = diagnostic
            .message
            .first()
            .map(|part| part.0.clone())
            .unwrap_or_default();
        let span = diagnostic
            .span
            .primary_span()
            .filter(|span| !span.lo().is_dummy() && !span.hi().is_dummy());
        let start = span.and_then(|span| self.source_map.try_lookup_char_pos(span.lo()).ok());
        let end = span.and_then(|span| self.source_map.try_lookup_char_pos(span.hi()).ok());
        let raw = RawDiagnostic {
            code,
            message,
            filename: start.as_ref().map(|loc| loc.file.name.to_string()),
            start: start.as_ref().map(|loc| RawPosition {
                line: loc.line,
                column: loc.col_display,
            }),
            end: end.as_ref().map(|loc| RawPosition {
                line: loc.line,
                column: loc.col_display,
            }),
        };
        if let Ok(mut guard) = self.diagnostics.lock() {
            guard.push(raw);
        }
    }

    /// Returns no diagnostics, because the collected ones are read from the shared list.
    fn take_diagnostics(&mut self) -> Vec<String> {
        Vec::new()
    }
}

/// Strips the types of `source` with the options given and returns the code.
pub(crate) fn run(source: &str, options: Options) -> Result<String, Failure> {
    let source_map = Lrc::new(SourceMap::default());
    let diagnostics = Arc::new(Mutex::new(Vec::new()));
    let collector = Collector {
        diagnostics: Arc::clone(&diagnostics),
        source_map: Lrc::clone(&source_map),
    };
    let handler = Handler::with_emitter(true, false, Box::new(collector));
    let outcome = GLOBALS.set(&Default::default(), || {
        HANDLER.set(&handler, || {
            operate(&source_map, &handler, source.to_owned(), options)
        })
    });
    let collected = diagnostics
        .lock()
        .map(|mut guard| std::mem::take(&mut *guard))
        .unwrap_or_default();
    if !collected.is_empty() || handler.has_errors() {
        return Err(Failure::Diagnostics(collected));
    }
    match outcome {
        Ok(output) => Ok(output.code),
        Err(error) => Err(Failure::Engine(error.message)),
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
