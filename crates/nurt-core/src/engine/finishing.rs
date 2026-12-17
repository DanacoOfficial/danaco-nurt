// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-core::engine::finishing
// Responsibility:   Finishing of the response of a request: the fit of the text, the cut of long lines and the pages of the result
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;
use crate::natural_language::Understood;

impl Engine {
    /// Completes a report: durations, result file, the first page and the
    /// rendered result.
    pub(super) fn finish(
        &self,
        report: Report,
        prepared: &Prepared,
        program: Option<&ProgramRef>,
        started: Duration,
    ) -> Response {
        self.finish_with(report, prepared, program, started, None, &[])
    }

    /// [`Engine::finish`] that also keeps what the stages of the execution
    /// left out, as a continuation of the response, and attaches the reports
    /// of the `pipelines` of a script before the text is given in parts.
    pub(super) fn finish_with(
        &self,
        mut report: Report,
        prepared: &Prepared,
        program: Option<&ProgramRef>,
        started: Duration,
        sink: Option<&ContinuationSink>,
        pipelines: &[Report],
    ) -> Response {
        self.guide_errors(&mut report, prepared, program);
        if !prepared.options.preview() {
            self.keep_inverse(&mut report);
            self.keep_facts(&mut report, prepared, program);
        }
        if prepared.options.verbosity == Some(Verbosity::Detailed) {
            let elapsed = self.inner.clock.monotonic().saturating_sub(started);
            report.timing.get_or_insert_with(|| Timing {
                parse_ms: Some(millis(elapsed)),
                ..Timing::default()
            });
        }
        self.save_report_file(&mut report, prepared);
        let read = sink.and_then(ContinuationSink::take_read);
        let limit = first_page_limit(&report, prepared);
        let advanced = self.advance_continuation(&mut report, prepared, program, sink, limit);
        if let (Some(program), false) = (program, advanced) {
            report = self
                .inner
                .cursors
                .first_page(report, limit, program, self.now());
        }
        let mut response = respond_first(&report, prepared, limit, advanced);
        let mut pipelines = pipelines.to_vec();
        if !prepared.options.preview() {
            for pipeline in &mut pipelines {
                self.keep_inverse(pipeline);
            }
        }
        attach_pipelines(&mut response, &pipelines, &prepared.options);
        let mut response = self.fit_text(response, read, prepared, program);
        self.add_answer(&mut response, prepared);
        crate::recipe::expand::tag_response(&mut response, &prepared.recipes);
        response
    }

    /// Guides the error of a report: the mark of an elevation, the backends that refused a privilege and the fix of an approval that the program text gives.
    fn guide_errors(&self, report: &mut Report, prepared: &Prepared, program: Option<&ProgramRef>) {
        if let Some(mark) = &prepared.elevation {
            mark.apply(report);
        } else if report
            .error
            .as_ref()
            .is_some_and(|error| error.code() == ErrorCode::Privilege)
            && let Some(error) = report.error.take()
        {
            let config = prepared.config.config();
            let system = crate::elevation::system_of(self.inner.host.info().os);
            let backends =
                crate::elevation::backends_of(&config.privilege, system).unwrap_or_default();
            report.error = Some(crate::elevation::guide_privilege_error(
                error,
                &backends,
                &self.inner.elevation,
                config.privilege.allowed,
            ));
        }
        if report.error.as_ref().is_some_and(|error| {
            error.code() == ErrorCode::ApprovalRequired && error.fix.is_empty()
        }) && let Some(text) = program.and_then(|program| program.text.as_deref())
            && let Some(error) = report.error.take()
        {
            // The program is the same; the approval is the call option
            // `approve: true`, named in `details.approve`.
            let program = self.on_one_line(text.to_owned(), None, prepared.config.config());
            report.error = Some(error.with_fix(program));
        }
    }

    /// Saves the whole report to the file of the result, before the first page is cut, and leaves the path in the report; a failed save becomes the error of a report that has none.
    fn save_report_file(&self, report: &mut Report, prepared: &Prepared) {
        // The file receives the report as it is here: whole, before the first
        // page is cut and before the text is given in parts. A `save_to` of
        // the call is written even when the report has no items.
        if (has_items(report) || prepared.asked_save_to)
            && let Some(path) = self.result_path(prepared)
        {
            match save_result(&path, report) {
                Ok(()) => {
                    strip_items(report);
                    report.result_file = Some(path);
                }
                Err(error) if report.error.is_none() => {
                    if matches!(
                        report.status,
                        ReportStatus::Ok | ReportStatus::Planned | ReportStatus::Running
                    ) {
                        report.status = ReportStatus::Failed;
                    }
                    report.error = Some(error.with_effect_applied(report.op.is_some()));
                }
                Err(_) => {}
            }
        }
    }

    /// Registers the continuation of the chosen request and notes it in the report: the notes of a cut text point to it, or a note says that no continuation is kept.
    fn register_continuation(
        &self,
        report: &mut Report,
        prepared: &Prepared,
        program: Option<&ProgramRef>,
        request: ContinuationRequest,
    ) {
        let registration = Registration {
            program: program.and_then(|program| program.text.clone()),
            session: self.continuation_session(prepared),
            part: default_part(&request, prepared),
            options: serde_json::to_value(&prepared.options).ok(),
        };
        match self.inner.continuations.register(
            request,
            &registration,
            &prepared.config.config().continuation,
            self.now(),
        ) {
            Ok(continuation) => {
                for entry in &mut report.notable {
                    if matches!(entry.code, Notable::TruncatedLines | Notable::LimitReached) {
                        entry.continuation = Some(continuation.id.clone());
                    }
                }
                report.continuation = Some(continuation);
            }
            Err(NotKept(reason)) => {
                let mut entry = NotableEntry::new(Notable::LimitReached);
                entry.detail = Some(format!(
                    "no continuation is kept: {reason}; the rest cannot be read with \
                     `next`; fix: narrow the query (a narrower `path` or `glob`, \
                     `filter`, `first N`, or fewer fields with `select`) or raise \
                     `continuation.max_size`"
                ));
                report.notable.push(entry);
            }
        }
    }

    /// Registers the continuation that the stages of the execution asked for, from the existing one, the records or the lines that were cut, and notes it in the report; returns whether the first page was advanced by a continuation that already existed.
    fn advance_continuation(
        &self,
        report: &mut Report,
        prepared: &Prepared,
        program: Option<&ProgramRef>,
        sink: Option<&ContinuationSink>,
        limit: u32,
    ) -> bool {
        sink.is_some_and(|sink| {
            let requests = sink.take();
            let existing = requests
                .iter()
                .any(|request| matches!(request.source, ContinuationSource::Existing));
            let read_only = report.op.is_none() && report.changes.is_empty();
            let resume = requests
                .iter()
                .rev()
                .find_map(|request| match &request.source {
                    ContinuationSource::Resume { cursor } if read_only => Some(cursor.clone()),
                    _ => None,
                });
            let cuts: Vec<CutLine> = requests
                .iter()
                .filter_map(|request| match &request.source {
                    ContinuationSource::Records { cut, .. } => Some(cut.clone()),
                    _ => None,
                })
                .flatten()
                .collect();
            let chosen = if existing {
                requests
                    .into_iter()
                    .rev()
                    .find(|request| matches!(request.source, ContinuationSource::Existing))
            } else {
                records_request(report, limit, resume, &cuts).or_else(|| {
                    // Several stages of one program (for example two `run`):
                    // the first whose output was cut, in program order.
                    requests.into_iter().find(|request| {
                        matches!(request.source, ContinuationSource::Lines { .. })
                            && (request.remaining != 0 || request.cut_lines > 0)
                    })
                })
            };
            if let Some(request) = chosen {
                self.register_continuation(report, prepared, program, request);
            }
            existing
        })
    }

    /// Gives the text of a response in parts. A part of an earlier text that
    /// `next` read is written as it is, with the summary line while more is
    /// left; the response of `next all` is not shortened; a response that
    /// [`gives_whole_text`] is not shortened either; the text of every other
    /// response is shortened to `output.first_chars`.
    pub(super) fn fit_text(
        &self,
        mut response: Response,
        read: Option<MoreRead>,
        prepared: &Prepared,
        program: Option<&ProgramRef>,
    ) -> Response {
        match read {
            Some(MoreRead {
                text: Some(part), ..
            }) => {
                if let Some(rendered) = response.rendered.as_mut() {
                    let left = response
                        .report
                        .continuation
                        .as_ref()
                        .filter(|continuation| continuation.has_more());
                    rendered.text = match left {
                        Some(continuation) => {
                            format!(
                                "{part}\n{}",
                                part_summary(continuation, None, polish(prepared))
                            )
                        }
                        None => part,
                    };
                }
                response
            }
            Some(MoreRead { all: true, .. }) => response,
            _ if self.cuts_lines(&response, prepared) => {
                self.shorten_lines(response, prepared, program)
            }
            _ if gives_whole_text(prepared.asked_max_chars || prepared.asked_save_to) => response,
            _ => self.shorten(response, prepared, program),
        }
    }

    /// Whether the text of a `read` is longer than the `limit` that the call
    /// gave: the header line and at most `limit` lines below it.
    pub(super) fn cuts_lines(&self, response: &Response, prepared: &Prepared) -> bool {
        if !prepared.asked_limit
            || response.report.kind != "read"
            || response.report.error.is_some()
        {
            return false;
        }
        let limit = usize::try_from(prepared.options.limit()).unwrap_or(usize::MAX);
        response
            .rendered
            .as_ref()
            .is_some_and(|rendered| rendered.text.lines().count() > limit.saturating_add(1))
    }

    /// Cuts the text of a `read` after the header line and `limit` lines, and
    /// keeps the rest for `next`; the text of the parts that follow is cut by
    /// `output.first_chars`, or not at all when that key is `0`.
    pub(super) fn shorten_lines(
        &self,
        response: Response,
        prepared: &Prepared,
        program: Option<&ProgramRef>,
    ) -> Response {
        let keep = usize::try_from(prepared.options.limit())
            .unwrap_or(usize::MAX)
            .saturating_add(1);
        let part = match text_budget(prepared) {
            0 => u64::MAX,
            chars => chars,
        };
        self.cut_text(response, prepared, program, part, |text| {
            let end = text
                .match_indices('\n')
                .map(|(index, _)| index)
                .nth(keep.saturating_sub(1))?;
            Some((text[..end].to_owned(), text[end + 1..].to_owned()))
        })
    }

    /// Cuts the text of a response that is longer than `output.first_chars`
    /// and half of it at the end of the last line that fits in
    /// `output.first_chars`, keeps the rest for `next` and ends the text with
    /// the summary line. A text up to that length is given whole. The format
    /// `json` has no text and stays whole, and so does a text whose rest
    /// cannot be kept.
    pub(super) fn shorten(
        &self,
        response: Response,
        prepared: &Prepared,
        program: Option<&ProgramRef>,
    ) -> Response {
        let first = text_budget(prepared);
        let Some(rendered) = response.rendered.as_ref() else {
            return response;
        };
        let total = u64::try_from(rendered.text.chars().count()).unwrap_or(u64::MAX);
        if first == 0 || total <= first {
            return response;
        }
        self.cut_text(response, prepared, program, first, |text| {
            let mut rest = text.to_owned();
            let (head, _) = split_text(&mut rest, first);
            Some((head, rest))
        })
    }

    /// Cuts the text of a response in two with `split`, which returns the
    /// part to give and the rest, and keeps the rest for `next` in parts of
    /// `part` characters. The text is given whole when `split` finds nothing
    /// to cut or the rest cannot be kept.
    pub(super) fn cut_text(
        &self,
        mut response: Response,
        prepared: &Prepared,
        program: Option<&ProgramRef>,
        part: u64,
        split: impl FnOnce(&str) -> Option<(String, String)>,
    ) -> Response {
        let config = prepared.config.config();
        let Some(rendered) = response.rendered.as_mut() else {
            return response;
        };
        let total = u64::try_from(rendered.text.chars().count()).unwrap_or(u64::MAX);
        let lines = rendered.text.lines().count();
        let Some((head, rest)) = split(&rendered.text) else {
            return response;
        };
        let consumed = total.saturating_sub(u64::try_from(rest.chars().count()).unwrap_or(0));
        let after = response
            .report
            .continuation
            .as_ref()
            .filter(|continuation| continuation.has_more())
            .map(|continuation| continuation.id.clone());
        let request = ContinuationRequest {
            id: None,
            source: ContinuationSource::Text { rest, after },
            unit: ContinuationUnit::Chars,
            shown: consumed,
            remaining: i64::try_from(total.saturating_sub(consumed)).unwrap_or(i64::MAX),
            cut_lines: 0,
        };
        let registration = Registration {
            program: program.and_then(|program| program.text.clone()),
            session: self.continuation_session(prepared),
            part,
            options: serde_json::to_value(&prepared.options).ok(),
        };
        if let Ok(continuation) = self.inner.continuations.register(
            request,
            &registration,
            &config.continuation,
            self.now(),
        ) {
            let header = usize::from(response.report.kind == "read");
            let summary = part_summary(
                &continuation,
                Some((
                    head.lines().count().saturating_sub(header),
                    lines.saturating_sub(header),
                )),
                polish(prepared),
            );
            rendered.text = format!("{head}\n{summary}");
            response.report.continuation = Some(continuation);
        }
        response
    }

    /// File that receives the full, unshortened result: `save_to`, else a new
    /// file in `output.results_dir` when that key is set.
    pub(super) fn result_path(&self, prepared: &Prepared) -> Option<String> {
        if let Some(path) = &prepared.options.save_to {
            return Some(path.clone());
        }
        let dir = prepared.config.config().output.results_dir.as_deref()?;
        let millis = self.now().unix_nanos() / 1_000_000;
        let serial = self.inner.results.fetch_add(1, Ordering::Relaxed) + 1;
        Some(format!(
            "{}/result-{millis}-{serial}.json",
            dir.trim_end_matches(['/', '\\'])
        ))
    }

    /// Reads a page of the stored result.
    pub(super) fn read_page(&self, cursor: &str, prepared: &Prepared) -> Response {
        let report = self
            .inner
            .cursors
            .page(cursor, prepared.options.limit(), self.now())
            .unwrap_or_else(|error| failed_report(PAGE_KIND, error));
        respond_with(&report, &prepared.options)
    }

    /// Records the call in the facts of its session, so that `@last`,
    /// `@changed` and `@failed` of the later calls can name what it produced.
    /// A call without a session or without a state directory records nothing.
    /// With the verbosity `detailed`, the error of a failed call first gets the
    /// conclusions that join it with the facts the session kept before the
    /// call, and a run that took much longer than the earlier one gets the
    /// entry `session_conclusion`; the other verbosities leave them out, so
    /// that an error is not followed by sentences and programs that repeat
    /// what the session already shows.
    fn keep_facts(&self, report: &mut Report, prepared: &Prepared, program: Option<&ProgramRef>) {
        if let (Some(state), Some(session)) = (self.inner.state.as_ref(), prepared.session.as_ref())
        {
            let text = program
                .and_then(|program| program.text.as_deref())
                .or(prepared.asked_program.as_deref());
            let timed = crate::timing::TIMED_KINDS.contains(&report.kind.as_str());
            let detailed = prepared.options.verbosity == Some(Verbosity::Detailed);
            if detailed
                && (report.error.is_some() || timed)
                && report.kind != crate::context::CONTEXT_COMMAND
            {
                let before = crate::context::load(state, session.as_str());
                crate::insight::attach(report, crate::insight::of_failure(&before, report));
                crate::insight::attach_notable(report, crate::insight::of_timing(&before, report));
            }
            crate::context::keep(state, session.as_str(), text, report);
        }
    }

    /// Corrects and binds the program `text` after its imports are expanded.
    /// A failed compilation keeps the candidates of its error for `accept`
    /// and returns the error, with the programs of a form error attached.
    pub(crate) fn compile(
        &self,
        text: &str,
        variant: Option<SyntaxVariant>,
        prepared: &Prepared,
    ) -> Result<Compiled, Error> {
        let source = self.resolve_imports(text, variant, prepared)?;
        match self
            .inner
            .frontend
            .compile(&source, variant, &request_config(prepared))
        {
            Ok(compiled) => Ok(compiled),
            Err(mut error) => {
                if let Some(compiled) = self.auto_accept_case(&error, text, variant, prepared) {
                    return Ok(compiled);
                }
                match self.fill_from_context(&error, text, variant, prepared) {
                    Some(crate::context_fill::Filled::Ready(compiled)) => return Ok(*compiled),
                    Some(crate::context_fill::Filled::Offered(program)) => {
                        error.next_steps.push(program);
                    }
                    None => {}
                }
                match self.natural_language(&error, text, variant, prepared) {
                    Understood::Program(compiled) => return Ok(*compiled),
                    Understood::Choices(candidates) => error.candidates = candidates,
                    Understood::Nothing => {}
                }
                self.add_form_candidates(&mut error, &source, variant, prepared);
                self.offer(&mut error, prepared);
                Err(error)
            }
        }
    }

    /// The text of a program with every `import` statement replaced by the
    /// functions of its file; the text itself when it imports nothing or does
    /// not parse, so that the syntax error is reported by the compilation.
    pub(super) fn resolve_imports<'t>(
        &self,
        text: &'t str,
        variant: Option<SyntaxVariant>,
        prepared: &Prepared,
    ) -> Result<Cow<'t, str>, Error> {
        if !text.contains("import") {
            return Ok(Cow::Borrowed(text));
        }
        let config = request_config(prepared);
        let Ok(document) = self.inner.frontend.parse(text, variant, &config) else {
            return Ok(Cow::Borrowed(text));
        };
        let imports = document
            .program
            .statements
            .iter()
            .any(|statement| matches!(statement, nurt_contracts::ast::Statement::Import(_)));
        if !imports {
            return Ok(Cow::Borrowed(text));
        }
        let fs = self
            .inner
            .fs
            .as_deref()
            .ok_or_else(|| unavailable("file system"))?;
        let importer = crate::imports::Importer {
            frontend: self.inner.frontend.as_ref(),
            fs,
            home: &self.inner.host.info().home,
            config: &config,
            variant,
        };
        let expanded = importer.expand(
            document,
            config.scope.base.as_deref(),
            &mut crate::imports::Loading::default(),
        )?;
        let printed = self
            .inner
            .frontend
            .print(&expanded, variant.unwrap_or(config.syntax.variant))?;
        Ok(Cow::Owned(printed))
    }

    /// Binds the document of the request.
    pub(crate) fn bind(
        &self,
        document: &AstDocument,
        prepared: &Prepared,
    ) -> Result<Compiled, Error> {
        self.inner
            .frontend
            .bind(document, &request_config(prepared))
            .map(|bound| Compiled {
                ast_hash: crate::frontend::bound_hash(&bound),
                bound,
                corrections: Vec::new(),
                ran: None,
            })
    }

    /// Accepts the candidate reference for the prepared request.
    pub(crate) fn accept(&self, reference: &str, prepared: &Prepared) -> Result<Compiled, Error> {
        let candidate =
            self.inner
                .candidates
                .accept(prepared.session.as_ref(), reference, self.now())?;
        let mut compiled = self.compile(&candidate.program, None, prepared)?;
        compiled.ran.get_or_insert(candidate.program);
        Ok(compiled)
    }

    /// Keeps the candidates of an ambiguous program for `accept`.
    pub(super) fn offer(&self, error: &mut Error, prepared: &Prepared) {
        if let Err(failure) =
            self.inner
                .candidates
                .register(prepared.session.as_ref(), error, self.now())
        {
            error
                .details
                .insert("candidates_kept".to_owned(), json!(failure.message));
        }
    }

    /// Validates a request and resolves what its execution needs: the
    /// configuration of its project, its session, its options and its time
    /// limit; returns the error of the envelope or of the configuration.
    pub(crate) fn prepare(&self, request: &Request) -> Result<Prepared, Error> {
        request
            .validate()
            .map_err(|error| envelope_error(&error, request, &self.inner.host.info().temp))?;
        let mut config = self.config_for(request.options.base.as_deref())?;
        let session = self.session_for(&request.options, config.config())?;
        // A call without `base` takes the base directory of the state of its
        // session, kept by the command `session`; a call without `verbosity`,
        // `diff` or `format` takes the form of the results kept there.
        let mut asked = request.options.clone();
        if let (Some(id), Some(state)) = (session.as_ref(), self.inner.state.as_ref()) {
            let kept = nurt_proc::session_state::load(state.root(), id.as_str());
            if asked.base.is_none()
                && let Some(base) = kept.base
            {
                config = self.config_for(Some(&base))?;
                asked.base = Some(base);
            }
            session_output(&mut asked, &kept.output);
        }
        let options = effective_options(&asked, config.config(), session.as_ref());
        let given = options.timeout.as_deref().unwrap_or(DEFAULT_TIMEOUT);
        let timeout = given
            .parse::<DurationSetting>()
            .map_err(|error| Error::new(ErrorCode::Arg, error.message))?
            .as_std();
        // A limit of zero would end the call before its first stage, and no
        // limit at all would let a stuck call hold the engine: every call
        // has a limit longer than zero.
        if timeout.is_zero() {
            return Err(Error::new(
                ErrorCode::Arg,
                format!(
                    "the option `timeout` is \"{given}\": the time limit of a call must be longer than 0, such as \"120s\" or \"1h\"; a call has no unlimited time"
                ),
            )
            .with_problem("zero_timeout")
            .with_found(given.to_owned()));
        }
        if let Some(id) = &session {
            self.inner.sessions.touch(id, self.now());
        }
        Ok(Prepared {
            config,
            options,
            asked_max_chars: request.options.max_chars.is_some(),
            asked_limit: request.options.limit.is_some(),
            asked_save_to: request.options.save_to.is_some(),
            session,
            asked_program: request.program.clone(),
            shown_program: None,
            timeout,
            elevation: None,
            params: request.params.clone(),
            recipes: Vec::new(),
        })
    }

    /// Returns the configuration for the base directory.
    pub(super) fn config_for(&self, base: Option<&str>) -> Result<Arc<LoadedConfig>, Error> {
        let project = self.inner.loader.project_for(base);
        let stamp = FileStamp::of(project.as_deref());
        if let Some(found) = self.projects().get(&project)
            && found.stamp == stamp
        {
            return Ok(Arc::clone(&found.loaded));
        }
        let loaded = Arc::new(
            self.inner
                .loader
                .load(project.as_deref())
                .map_err(|error| error.to_error())?,
        );
        self.projects().insert(
            project,
            CachedConfig {
                stamp,
                loaded: Arc::clone(&loaded),
            },
        );
        Ok(loaded)
    }

    /// Returns the session for the options of the request.
    pub(super) fn session_for(
        &self,
        options: &RequestOptions,
        config: &Config,
    ) -> Result<Option<SessionId>, Error> {
        if let Some(id) = &options.session {
            return SessionId::new(id.clone()).map(Some);
        }
        if let Some(id) = &self.inner.default_session {
            return Ok(Some(id.clone()));
        }
        config.session.id.clone().map(SessionId::new).transpose()
    }

    /// Builds the execution context of a prepared request from its configuration, options, timeout and limits, adding the services and the optional facilities of the engine.
    pub(super) fn build_context(&self, prepared: &Prepared, cancel: CancelToken) -> ExecCtx {
        self.context_builder(prepared, cancel).build()
    }

    /// The builder of [`Engine::build_context`], to which a caller can add the
    /// evaluator and the pipeline runner of a run.
    pub(super) fn context_builder(
        &self,
        prepared: &Prepared,
        cancel: CancelToken,
    ) -> nurt_contracts::stage::ExecCtxBuilder {
        self.untimed_context_builder(prepared, cancel)
            .timeout(prepared.timeout)
    }

    /// The builder of [`Engine::context_builder`] without the time limit of
    /// the call, for a context that outlives the calls it serves.
    pub(super) fn untimed_context_builder(
        &self,
        prepared: &Prepared,
        cancel: CancelToken,
    ) -> nurt_contracts::stage::ExecCtxBuilder {
        let config = prepared.config.config();
        let mut limits = Limits::default();
        limits.max_records = config.limits.max_records;
        limits.max_file_bytes_text = config.limits.max_file_bytes_text.bytes();
        limits.threads = config.limits.threads.unwrap_or(self.inner.host.info().cpus);
        let mut extensions = Extensions::new();
        extensions.insert::<ReadCache>(Arc::clone(&self.inner.read_cache));
        extensions.insert(Arc::new(self.recipe_locations(prepared)));
        insert_job_finishers(&mut extensions);
        extensions.insert::<dyn Frontend>(Arc::clone(&self.inner.frontend));
        if let Some(registry) = &self.inner.registry_access {
            extensions.insert::<dyn RegistryAccess>(Arc::clone(registry));
        }
        #[cfg(feature = "schedule")]
        if let Some(state) = &self.inner.state
            && let Some(link) = crate::service_link::link_for(
                state.root(),
                Duration::from_millis(u64::from(config.space.heartbeat_max_age_ms)),
            )
        {
            extensions.insert::<dyn nurt_sched::module::ServiceLink>(link);
        }
        if let Some(mark) = &prepared.elevation {
            extensions.insert::<nurt_contracts::stage::ElevatedRun>(Arc::new(
                nurt_contracts::stage::ElevatedRun {
                    backend: mark.backend.as_str().to_owned(),
                },
            ));
        }
        let mut builder =
            ExecCtx::builder(Arc::clone(&self.inner.clock), Arc::clone(&self.inner.host))
                .config(Arc::new(config.clone()))
                .options(Arc::new(prepared.options.clone()))
                .cancel(cancel)
                .limits(limits)
                .services(Arc::clone(&self.inner.services))
                .extensions(extensions);
        if let Some(fs) = &self.inner.fs {
            builder = builder.fs(Arc::clone(fs));
        }
        if let Some(log) = &self.inner.log {
            builder = builder.log(Arc::clone(log));
        }
        if let Some(state) = &self.inner.state {
            builder = builder.state_dir(state.root().to_path_buf());
        }
        builder
    }
}

/// The response for the first page of a report, with the limit of the page kept or raised to the rows that a continuation already shows.
fn respond_first(report: &Report, prepared: &Prepared, limit: u32, advanced: bool) -> Response {
    if advanced {
        let rows = report.records.as_ref().map_or(0, |page| page.rows.len());
        let mut options = prepared.options.clone();
        options.limit = Some(limit.max(u32::try_from(rows).unwrap_or(u32::MAX)));
        options.budget_chars = None;
        respond_with(report, &options)
    } else {
        let mut options = prepared.options.clone();
        options.limit = Some(limit);
        options.budget_chars = None;
        respond_with(report, &options)
    }
}

/// Whether the request asks for the messages in Polish.
fn polish(prepared: &Prepared) -> bool {
    prepared.options.language == Some(nurt_contracts::envelope::Language::Pl)
}

/// Gives the call the form of the results that its session keeps
/// (`session verbosity: quiet diff: stat format: compact`) where the call
/// gives none; a word that is no longer a value of the call parameter is
/// ignored.
fn session_output(
    asked: &mut nurt_contracts::envelope::RequestOptions,
    kept: &nurt_proc::session_state::SessionOutput,
) {
    fn word<T: serde::de::DeserializeOwned>(word: Option<&String>) -> Option<T> {
        serde_json::from_value(serde_json::Value::String(word?.clone())).ok()
    }
    if asked.verbosity.is_none() {
        asked.verbosity = word(kept.verbosity.as_ref());
    }
    if asked.diff.is_none() {
        asked.diff = word(kept.diff.as_ref());
    }
    if asked.format.is_none() {
        asked.format = word(kept.format.as_ref());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
