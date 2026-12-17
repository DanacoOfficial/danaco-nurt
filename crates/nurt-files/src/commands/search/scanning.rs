// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-files::commands::search::scanning
// Responsibility:   Scanning of files and streams for the pattern, collection of hits and emission of the result records.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use nurt_contracts::fs::{FileKind, Fs};

use super::*;

impl<'a> Run<'a> {
    /// Creates the run of the search.
    pub(super) fn new(params: Params, matcher: Matcher, ctx: &'a ExecCtx) -> Self {
        Self {
            params,
            matcher,
            ctx,
            totals: Totals::default(),
        }
    }

    /// Returns the number of patterns.
    pub(super) fn pattern_count(&self) -> usize {
        self.params.patterns.len()
    }

    /// Adds the count to the counter.
    pub(super) fn add(counter: &AtomicU64, count: u64) {
        counter.fetch_add(count, Ordering::Relaxed);
    }

    /// Files below the roots selected by the filters, in walk order.
    ///
    /// A root that is a link to a file is a file given to the search, as for
    /// `grep` and `rg`, and is searched; links below a directory are not
    /// followed.
    pub(super) fn collect_jobs(&self, roots: &[AbsPath]) -> Result<Vec<FileJob>> {
        let fs = self.ctx.require_fs()?;
        let mut options = WalkOptions {
            kind: KindFilter::File,
            globs: self.params.globs.clone(),
            metadata: self.params.sort == SortKey::Modified,
            ..WalkOptions::default()
        };
        self.params.filters.apply(&mut options);
        let through_link = Walker::new(WalkOptions {
            follow_links: true,
            ..options.clone()
        })?;
        let walker = Walker::new(options)?;
        let marked: Vec<(bool, AbsPath)> = roots
            .iter()
            .map(|root| (is_link_to_file(fs, root), root.clone()))
            .collect();
        let mut jobs = Vec::new();
        for group in marked.chunk_by(|left, right| left.0 == right.0) {
            let linked = group.first().is_some_and(|(linked, _)| *linked);
            let paths: Vec<AbsPath> = group.iter().map(|(_, path)| path.clone()).collect();
            let chosen = if linked { &through_link } else { &walker };
            let summary = chosen.run(fs, &paths, &|| self.ctx.checkpoint(), |item| {
                if let WalkItem::Entry(entry) = item
                    && (self.params.types.is_empty()
                        || self.params.types.accepts(&entry.name.to_string_lossy()))
                {
                    jobs.push(FileJob {
                        modified_ns: entry.meta.as_ref().map_or(0, |meta| meta.modified_ns),
                        path: entry.path,
                    });
                }
                ControlFlow::Continue(())
            })?;
            Self::add(&self.totals.denied, summary.permission_denied);
        }
        Ok(jobs)
    }

    /// Searches files, in parallel when the limits allow it; the outcomes
    /// are in the order of `jobs`.
    pub(super) fn scan_jobs(&self, jobs: &[FileJob]) -> Vec<Result<FileOutcome>> {
        let threads = usize::try_from(self.ctx.limits().threads)
            .unwrap_or(1)
            .clamp(1, jobs.len().max(1));
        if threads == 1 {
            return jobs.iter().map(|job| self.scan_file(job)).collect();
        }
        let next = AtomicUsize::new(0);
        let slots: Vec<Mutex<Option<Result<FileOutcome>>>> =
            jobs.iter().map(|_| Mutex::new(None)).collect();
        std::thread::scope(|scope| {
            for _ in 0..threads {
                scope.spawn(|| {
                    loop {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        let (Some(job), Some(slot)) = (jobs.get(index), slots.get(index)) else {
                            break;
                        };
                        let outcome = self.scan_file(job);
                        *slot.lock().unwrap_or_else(PoisonError::into_inner) = Some(outcome);
                    }
                });
            }
        });
        slots
            .into_iter()
            .map(|slot| {
                slot.into_inner()
                    .unwrap_or_else(PoisonError::into_inner)
                    .unwrap_or_else(|| {
                        Err(Error::new(
                            ErrorCode::StageFailed,
                            format!("a thread of `{COMMAND}` ended without a result"),
                        ))
                    })
            })
            .collect()
    }

    /// Scans the file of the job.
    pub(super) fn scan_file(&self, job: &FileJob) -> Result<FileOutcome> {
        self.ctx.checkpoint()?;
        let fs = self.ctx.require_fs()?;
        let meta = match fs.metadata(&job.path, Follow::NoFollow) {
            Ok(meta) => meta,
            Err(error) => return skipped(error),
        };
        let mut handle = match fs.open_read(&job.path) {
            Ok(handle) => handle,
            Err(error) => return skipped(error),
        };
        let mut owned = Vec::new();
        if handle.as_bytes().is_none() {
            // The size of the file opened, not of a link given as a root.
            let size = handle.meta().map_or(meta.size, |opened| opened.size);
            if size > self.ctx.limits().max_file_bytes_text {
                return self.scan_stream(job, meta.etag(), handle);
            }
            handle
                .read_to_end(&mut owned)
                .map_err(|error| read_error(&job.path, &error))?;
        }
        let bytes = handle.as_bytes().unwrap_or(&owned);
        let Some(scan) = self.scan_bytes(&job.path, bytes)? else {
            return Ok(FileOutcome::Binary);
        };
        let etag = self.result_etag(&job.path, meta.etag(), Some(bytes), &scan);
        Ok(FileOutcome::Searched(FileResult {
            path: job.path.clone(),
            etag,
            modified_ns: meta.modified_ns,
            scan,
        }))
    }

    /// Searches the content of a file; `None` for a binary file that is
    /// skipped.
    pub(super) fn scan_bytes(&self, path: &AbsPath, bytes: &[u8]) -> Result<Option<Scan>> {
        let detection = text_codec(self.ctx).detect(bytes);
        if detection.binary && !self.params.binary_text {
            return Ok(None);
        }
        let encoding = detection
            .encoding
            .filter(|encoding| encoding.label != "utf-8" || encoding.bom);
        let decoded = encoding.as_ref().and_then(|encoding| {
            Some((
                decode(bytes, encoding).ok()?,
                OffsetMapper::for_file(encoding)?,
            ))
        });
        let scan = match &decoded {
            Some((text, mapper)) => {
                let mut place = Placement::decoded(text, mapper.clone(), 0);
                self.scan(path, text.as_bytes(), &mut place)?
            }
            None => self.scan(path, bytes, &mut Placement::shifted(0, 0))?,
        };
        Ok(Some(scan))
    }

    /// Searches a large file that the file system does not map as a stream
    /// of UTF-8 bytes.
    pub(super) fn scan_stream(
        &self,
        job: &FileJob,
        etag: nurt_contracts::fs::Etag,
        mut handle: Box<dyn ReadHandle>,
    ) -> Result<FileOutcome> {
        let Matcher::Text { searcher, engines } = &self.matcher else {
            return Err(too_large(&job.path));
        };
        if self.params.scope != Scope::Any || self.params.enclosing {
            return Err(too_large(&job.path));
        }
        let mut prefix = Vec::new();
        handle
            .by_ref()
            .take(byte_count(STREAM_PREFIX))
            .read_to_end(&mut prefix)
            .map_err(|error| read_error(&job.path, &error))?;
        if text_codec(self.ctx)
            .detect(whole_characters(&prefix))
            .binary
            && !self.params.binary_text
        {
            return Ok(FileOutcome::Binary);
        }
        let mut scan = Scan::new(self.pattern_count());
        let mut place = Placement::shifted(0, 0);
        let mut view = None;
        let summary = searcher
            .search_reader(io::Cursor::new(prefix).chain(handle), |hit| {
                self.collect_hit(searcher, engines, hit, &mut view, &mut place, &mut scan)
            })
            .map_err(|error| {
                Error::new(
                    error.code(),
                    format!("searching `{}` failed: {error}", job.path),
                )
            })?;
        scan.finish(&summary);
        let etag = self.result_etag(&job.path, etag, None, &scan);
        Ok(FileOutcome::Searched(FileResult {
            path: job.path.clone(),
            etag,
            modified_ns: job.modified_ns,
            scan,
        }))
    }

    /// Entity tag of a searched file, computed only when records carry it.
    pub(super) fn result_etag(
        &self,
        path: &AbsPath,
        etag: nurt_contracts::fs::Etag,
        bytes: Option<&[u8]>,
        scan: &Scan,
    ) -> String {
        let carried =
            matches!(self.params.output, Output::Matches | Output::Counts) && !scan.hits.is_empty();
        if carried {
            record_etag(self.ctx, path, etag, bytes)
        } else {
            String::new()
        }
    }

    /// Scans the haystack of the path.
    pub(super) fn scan(
        &self,
        path: &AbsPath,
        haystack: &[u8],
        place: &mut Placement<'_>,
    ) -> Result<Scan> {
        match &self.matcher {
            Matcher::Text { searcher, engines } => {
                Ok(self.scan_text(searcher, engines, path, haystack, place))
            }
            Matcher::Syntax(syntax) => self.scan_syntax(syntax, path, haystack, place),
        }
    }

    /// Returns the code view of the bytes of the path.
    pub(super) fn code_view<'c>(&'c self, path: &AbsPath, bytes: &'c [u8]) -> Option<CodeView<'c>> {
        if self.params.scope == Scope::Any && !self.params.enclosing {
            return None;
        }
        let service = self.ctx.code()?;
        let language = self
            .params
            .language
            .clone()
            .or_else(|| service.language_of(Some(path.as_path()), bytes));
        let spans = match &language {
            Some(language) if self.params.scope != Scope::Any => {
                service.classify_spans(bytes, language).ok()
            }
            _ => None,
        };
        Some(CodeView {
            service,
            bytes,
            language,
            spans,
            scope: self.params.scope,
            enclosing: self.params.enclosing,
        })
    }

    /// Scans the text with the searcher and the engines.
    pub(super) fn scan_text(
        &self,
        searcher: &Searcher,
        engines: &[Option<RegexEngine>],
        path: &AbsPath,
        haystack: &[u8],
        place: &mut Placement<'_>,
    ) -> Scan {
        let mut view = self.code_view(path, haystack);
        let mut scan = Scan::new(self.pattern_count());
        let summary = searcher.search_slice(haystack, |hit| {
            self.collect_hit(searcher, engines, hit, &mut view, place, &mut scan)
        });
        scan.finish(&summary);
        scan
    }

    /// Collects the hit of the searcher.
    pub(super) fn collect_hit(
        &self,
        searcher: &Searcher,
        engines: &[Option<RegexEngine>],
        hit: &Hit<'_>,
        view: &mut Option<CodeView<'_>>,
        place: &mut Placement<'_>,
        scan: &mut Scan,
    ) -> ControlFlow<()> {
        let view = view.as_ref();
        let start = place.offset(hit.start());
        let mut matches = Vec::new();
        for found in hit.matches() {
            if view.is_none_or(|view| view.accepts(found.start)) {
                matches.push(self.found_match(searcher, engines, hit, found, view, place));
            }
        }
        if matches.is_empty() && !self.params.invert {
            return ControlFlow::Continue(());
        }
        let end = place.offset(hit.end());
        if hit.is_truncated() {
            scan.cut
                .push((hit.line() + place.line_base, hit.full_text()));
        }
        scan.push(Found {
            line: hit.line() + place.line_base,
            start,
            end,
            text: hit.text().into_owned(),
            before: hit
                .before()
                .iter()
                .map(|line| line.text().into_owned())
                .collect(),
            after: hit
                .after()
                .iter()
                .map(|line| line.text().into_owned())
                .collect(),
            matches,
        });
        self.limit_flow(scan)
    }

    /// Stops a search whose matches are filtered by scope once
    /// `max_per_file` is reached; the searcher applies the limit otherwise.
    pub(super) fn limit_flow(&self, scan: &Scan) -> ControlFlow<()> {
        match self.params.max_per_file {
            Some(limit)
                if self.params.filters_matches()
                    && scan.limited_units(self.params.only_matching) >= limit =>
            {
                ControlFlow::Break(())
            }
            _ => ControlFlow::Continue(()),
        }
    }

    /// Builds the match found by the searcher.
    pub(super) fn found_match(
        &self,
        searcher: &Searcher,
        engines: &[Option<RegexEngine>],
        hit: &Hit<'_>,
        found: &text_search::Match,
        view: Option<&CodeView<'_>>,
        place: &mut Placement<'_>,
    ) -> FoundMatch {
        let regex = engines.get(found.pattern).copied().flatten();
        let (groups, named) = if regex.is_some() && self.params.groups {
            captures(searcher, hit, found)
        } else {
            (None, None)
        };
        FoundMatch {
            pattern: found.pattern,
            start: place.offset(found.start),
            end: place.offset(found.end),
            line: found.line + place.line_base,
            column: found.column,
            end_line: found.end_line + place.line_base,
            end_column: found.end_column,
            text: hit
                .matched(found)
                .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
                .unwrap_or_default(),
            engine: regex,
            groups,
            named,
            container: view.and_then(|view| view.container(found.start, place.line_base)),
        }
    }

    /// Scans the file with the syntax search.
    pub(super) fn scan_syntax(
        &self,
        syntax: &SyntaxSearch,
        path: &AbsPath,
        haystack: &[u8],
        place: &mut Placement<'_>,
    ) -> Result<Scan> {
        let mut scan = Scan::new(self.pattern_count());
        let Some(service) = self.ctx.code() else {
            return Ok(scan);
        };
        let detected = service.language_of(Some(path.as_path()), haystack);
        let language = match (&self.params.language, detected) {
            (Some(given), Some(found)) if *given != found => return Ok(scan),
            (Some(given), _) => given.clone(),
            (None, Some(found)) => found,
            (None, None) => return Ok(scan),
        };
        let patterns =
            syntax.compiled(service, &language, self.params.language.is_some(), self.ctx)?;
        let mut found: Vec<(usize, SyntaxMatch)> = Vec::new();
        for (index, pattern) in patterns.iter().enumerate() {
            found.extend(
                service
                    .syntax_search(haystack, pattern.as_ref())?
                    .into_iter()
                    .map(|m| (index, m)),
            );
        }
        found.sort_by_key(|(index, m)| (m.span.bytes.start, *index));
        let table = LineTable::new(haystack);
        let view = self.code_view(path, haystack);
        for (index, syntax_match) in found {
            if self
                .params
                .max_per_file
                .is_some_and(|limit| byte_count(scan.hits.len()) >= limit)
            {
                break;
            }
            if view
                .as_ref()
                .is_none_or(|view| view.accepts(syntax_match.span.bytes.start))
            {
                let hit = self.syntax_hit(
                    index,
                    &syntax_match,
                    &table,
                    view.as_ref(),
                    place,
                    &mut scan.truncated,
                );
                scan.push(hit);
            }
        }
        Ok(scan)
    }

    /// Builds the hit of the syntax match.
    pub(super) fn syntax_hit(
        &self,
        pattern: usize,
        found: &SyntaxMatch,
        table: &LineTable<'_>,
        view: Option<&CodeView<'_>>,
        place: &mut Placement<'_>,
        truncated: &mut u64,
    ) -> Found {
        let line = u64::from(found.span.start.line);
        let end_line = u64::from(found.span.end.line);
        let mut render = |no: u64| {
            let (text, cut) = shorten(table.line(no), self.params.max_line);
            *truncated += u64::from(cut);
            text
        };
        let text = render(line);
        let first = line.saturating_sub(byte_count(self.params.before)).max(1);
        let before = (first..line).map(&mut render).collect();
        let last = end_line
            .saturating_add(byte_count(self.params.after))
            .min(table.count());
        let after = (end_line + 1..=last).map(&mut render).collect();
        let start = place.offset(found.span.bytes.start);
        let end = place.offset(found.span.bytes.end);
        let found_match = FoundMatch {
            pattern,
            start,
            end,
            line: line + place.line_base,
            column: u64::from(found.span.start.column),
            end_line: end_line + place.line_base,
            end_column: u64::from(found.span.end.column),
            text: found.text.clone(),
            named: Some(
                found
                    .captures
                    .iter()
                    .map(|capture| (capture.name.clone(), Some(capture.text.clone())))
                    .collect(),
            )
            .filter(|named: &Vec<_>| !named.is_empty()),
            container: view
                .and_then(|view| view.container(found.span.bytes.start, place.line_base)),
            ..FoundMatch::default()
        };
        Found {
            line: line + place.line_base,
            start,
            end,
            text,
            before,
            after,
            matches: vec![found_match],
        }
    }

    /// Searches the text of an input `content` record.
    pub(super) fn scan_content(&self, record: Record) -> Result<Option<FileResult>> {
        let content = Content::try_from(record).map_err(Error::from)?;
        if content.binary == Some(true) && !self.params.binary_text {
            Self::add(&self.totals.binary, 1);
            return Ok(None);
        }
        let path = resolve(self.ctx, content.path.as_str())?;
        let line_base = content
            .range
            .and_then(|range| range.start())
            .map_or(0, |start| {
                u64::try_from(start.saturating_sub(1)).unwrap_or(0)
            });
        let mapper = match content.range {
            None => OffsetMapper::for_file(&TextEncoding {
                label: content.encoding.clone(),
                bom: content.bom,
            }),
            Some(_) => None,
        }
        .unwrap_or_else(|| OffsetMapper::shifted(0));
        let mut place = Placement::decoded(&content.text, mapper, line_base);
        let scan = self.scan(&path, content.text.as_bytes(), &mut place)?;
        Ok(Some(FileResult {
            path,
            etag: content.etag,
            modified_ns: 0,
            scan,
        }))
    }

    /// Searches the text of an input `line` record.
    pub(super) fn scan_line(&self, record: Record) -> Result<FileResult> {
        let line = Line::try_from(record).map_err(Error::from)?;
        let path = resolve(self.ctx, line.path.as_str())?;
        // The text is UTF-8, but the file may store it in another encoding,
        // so offsets inside the line are converted to the stored bytes.
        let start = line.start.unwrap_or(0);
        let mapper = line.encoding.as_deref().map_or_else(
            || OffsetMapper::shifted(start),
            |label| OffsetMapper::from_start(label, start),
        );
        let mut place = Placement::decoded(&line.text, mapper, line.no.saturating_sub(1));
        let scan = self.scan(&path, line.text.as_bytes(), &mut place)?;
        Ok(FileResult {
            path,
            etag: line.etag,
            modified_ns: 0,
            scan,
        })
    }

    /// Records the totals of the scan of the path.
    pub(super) fn record_totals(&self, path: &AbsPath, scan: &Scan) {
        if !scan.cut.is_empty() {
            let name = path.to_language_string();
            self.totals
                .cut
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .extend(
                    scan.cut
                        .iter()
                        .map(|(no, text)| nurt_contracts::continuation::CutLine {
                            path: name.clone(),
                            no: *no,
                            text: text.clone(),
                        }),
                );
        }
        Self::add(&self.totals.truncated, scan.truncated);
        Self::add(&self.totals.backtracked, scan.backtracked);
    }

    /// Takes the outcome of one file into account; the result of a searched
    /// file.
    pub(super) fn settle(&self, outcome: FileOutcome) -> Option<FileResult> {
        match outcome {
            FileOutcome::Searched(result) => {
                self.record_totals(&result.path, &result.scan);
                Some(result)
            }
            FileOutcome::Binary => {
                Self::add(&self.totals.binary, 1);
                None
            }
            FileOutcome::Denied => {
                Self::add(&self.totals.denied, 1);
                None
            }
            FileOutcome::Vanished => None,
        }
    }

    /// Trims the text when the settings ask for it.
    pub(super) fn tidy(&self, text: &str) -> String {
        if self.params.trim {
            text.trim().to_owned()
        } else {
            text.to_owned()
        }
    }

    /// Trims the lines and returns the wanted number of them.
    pub(super) fn tidy_all(&self, lines: &[String], wanted: usize) -> Option<Vec<String>> {
        (wanted > 0).then(|| lines.iter().map(|line| self.tidy(line)).collect())
    }

    /// Records of one searched file.
    pub(super) fn records(&self, file: &FileResult, summarized: bool) -> Vec<Record> {
        let total = file.total(self.params.invert);
        match self.params.output {
            Output::Matches if !summarized => self.match_records(file),
            Output::Matches | Output::Counts => self.count_records(file, summarized),
            Output::Files if total > 0 => vec![self.entry(file, total)],
            Output::Unmatched if file.scan.hits.is_empty() => vec![self.entry(file, 0)],
            Output::Files | Output::Unmatched => Vec::new(),
        }
    }

    /// Builds the match records of the file.
    pub(super) fn match_records(&self, file: &FileResult) -> Vec<Record> {
        let limit = self.params.max_per_file.unwrap_or(u64::MAX);
        let mut seen = HashSet::new();
        let mut records = Vec::new();
        let mut units = 0_u64;
        for found in &file.scan.hits {
            let shown: Vec<Option<&FoundMatch>> =
                if self.params.only_matching && !found.matches.is_empty() {
                    found.matches.iter().map(Some).collect()
                } else {
                    vec![found.matches.first()]
                };
            for found_match in shown {
                if units >= limit {
                    return records;
                }
                let mut record = self.match_record(file, found, found_match);
                if !self.params.only_matching {
                    record.others = self.other_matches(found);
                }
                if !self.params.dedupe || seen.insert(record.line.clone()) {
                    units += 1;
                    records.push(Record::from(record));
                }
            }
        }
        records
    }

    /// Builds the match record of the found entry.
    pub(super) fn match_record(
        &self,
        file: &FileResult,
        found: &Found,
        found_match: Option<&FoundMatch>,
    ) -> Match {
        let line = match found_match {
            Some(found_match) if self.params.only_matching => self.tidy(&found_match.text),
            _ => self.tidy(&found.text),
        };
        let mut record = Match {
            path: path_field(&file.path),
            raw_path: file.path.raw_bytes(),
            no: found.line,
            column: 1,
            start: found.start,
            end: found.end,
            text: self.tidy(&found.text),
            line,
            etag: file.etag.clone(),
            before: self.tidy_all(&found.before, self.params.before),
            after: self.tidy_all(&found.after, self.params.after),
            ..Match::default()
        };
        if let Some(found_match) = found_match {
            self.fill_match(&mut record, found_match);
        }
        record
    }

    /// The matches of a line after its first one, which a record of the line
    /// carries so that `replace` replaces every match of the line; `None`
    /// for a line with one match and for matches of several lines.
    fn other_matches(&self, found: &Found) -> Option<Vec<MatchPart>> {
        let (first, rest) = found.matches.split_first()?;
        if self.params.multiline || rest.is_empty() {
            return None;
        }
        let others: Vec<MatchPart> = rest
            .iter()
            .filter(|other| other.line == first.line && other.end_line == other.line)
            .map(|other| MatchPart {
                column: other.column,
                text: other.text.clone(),
                groups: other.groups.clone(),
                named: other.named.clone().map(|named| named.into_iter().collect()),
            })
            .collect();
        (!others.is_empty()).then_some(others)
    }

    /// Fills the match record from the found match.
    pub(super) fn fill_match(&self, record: &mut Match, found_match: &FoundMatch) {
        let spans_lines = self.params.multiline || found_match.end_line != found_match.line;
        record.no = found_match.line;
        record.column = found_match.column;
        record.start = found_match.start;
        record.end = found_match.end;
        record.text.clone_from(&found_match.text);
        record.groups.clone_from(&found_match.groups);
        record.named = found_match
            .named
            .clone()
            .map(|named| named.into_iter().collect());
        record.pattern = self.params.listed.then(|| byte_count(found_match.pattern));
        record.container.clone_from(&found_match.container);
        record.regex_engine = found_match.engine;
        record.end_line = spans_lines.then_some(found_match.end_line);
        record.end_column = spans_lines.then_some(found_match.end_column);
    }

    /// Builds the count records of the file.
    pub(super) fn count_records(&self, file: &FileResult, summarized: bool) -> Vec<Record> {
        let counted: Vec<(Option<usize>, u64)> = if self.params.listed && !self.params.invert {
            file.scan
                .per_pattern
                .iter()
                .enumerate()
                .filter(|(_, count)| **count > 0)
                .map(|(index, count)| (Some(index), *count))
                .collect()
        } else {
            vec![(None, file.total(self.params.invert))]
        };
        counted
            .into_iter()
            .filter(|(_, count)| *count > 0)
            .filter_map(|(pattern, count)| {
                let (found, found_match) =
                    file.scan.hits.iter().find_map(|found| match pattern {
                        None => Some((found, found.matches.first())),
                        Some(index) => found
                            .matches
                            .iter()
                            .find(|found_match| found_match.pattern == index)
                            .map(|found_match| (found, Some(found_match))),
                    })?;
                let mut record = Match {
                    before: None,
                    after: None,
                    ..self.match_record(file, found, found_match)
                };
                record.count = Some(count);
                record.summarized = summarized.then_some(true);
                Some(Record::from(record))
            })
            .collect()
    }

    /// Builds the entry record of the file with the count.
    pub(super) fn entry(&self, file: &FileResult, count: u64) -> Record {
        let meta = self
            .ctx
            .fs()
            .and_then(|fs| fs.metadata(&file.path, Follow::NoFollow).ok());
        let mut entry = meta.map_or_else(
            || bare_entry(&file.path),
            |meta| entry_record(&file.path, &meta),
        );
        entry.match_count = Some(count);
        Record::from(entry)
    }

    /// Number of records a file gives in full, as counted by `adaptive`.
    pub(super) fn full_cost(&self, file: &FileResult) -> u64 {
        file.scan
            .limited_units(self.params.only_matching)
            .min(self.params.max_per_file.unwrap_or(u64::MAX))
    }

    /// Orders searched files by `sort`; the order of the input is kept for
    /// `path` and among equal keys.
    pub(super) fn sort(&self, files: &mut [FileResult]) {
        let invert = self.params.invert;
        match self.params.sort {
            SortKey::Path => {}
            SortKey::Modified => files.sort_by_key(|file| std::cmp::Reverse(file.modified_ns)),
            SortKey::Count => files.sort_by_key(|file| std::cmp::Reverse(file.total(invert))),
            SortKey::Rank => files.sort_by(|a, b| {
                b.patterns_matched()
                    .cmp(&a.patterns_matched())
                    .then_with(|| b.total(invert).cmp(&a.total(invert)))
                    .then_with(|| {
                        a.path
                            .as_path()
                            .components()
                            .count()
                            .cmp(&b.path.as_path().components().count())
                    })
            }),
        }
    }

    /// Files shown in full by `adaptive`: every file is first counted with
    /// one record; files with the most matches are then shown in full while
    /// the records fit in the limit.
    pub(super) fn adaptive_selection(&self, files: &[FileResult], limit: u64) -> Vec<bool> {
        let costs: Vec<u64> = files.iter().map(|file| self.full_cost(file)).collect();
        if costs.iter().sum::<u64>() <= limit {
            return vec![true; files.len()];
        }
        let mut full = vec![false; files.len()];
        let shown = byte_count(costs.iter().filter(|&&cost| cost > 0).count());
        let mut budget = limit.saturating_sub(shown);
        let mut order: Vec<usize> = (0..files.len())
            .filter(|&index| costs.get(index).is_some_and(|&cost| cost > 0))
            .collect();
        order.sort_by_key(|&index| {
            std::cmp::Reverse(
                files
                    .get(index)
                    .map_or(0, |file| file.total(self.params.invert)),
            )
        });
        for index in order {
            let extra = costs.get(index).map_or(0, |cost| cost.saturating_sub(1));
            if extra <= budget {
                budget -= extra;
                if let Some(flag) = full.get_mut(index) {
                    *flag = true;
                }
            }
        }
        full
    }
}

/// Creates the entry that holds only the path.
pub(super) fn bare_entry(path: &AbsPath) -> Entry {
    Entry {
        path: path_field(path),
        raw_path: path.raw_bytes(),
        name: path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
        kind: Some(EntryType::File),
        ..Entry::default()
    }
}

/// Capture groups by number, the whole match first.
pub(super) type Groups = Option<Vec<Option<String>>>;
/// Named capture groups in the order of the pattern.
pub(super) type Named = Option<Vec<(String, Option<String>)>>;

/// Returns the capture groups of the hit.
pub(super) fn captures(
    searcher: &Searcher,
    hit: &Hit<'_>,
    found: &text_search::Match,
) -> (Groups, Named) {
    let Some(captures) = searcher.captures(hit, found) else {
        return (None, None);
    };
    if captures.len() <= 1 {
        return (None, None);
    }
    let groups = (0..captures.len())
        .map(|index| captures.get(index).map(|group| group.text().into_owned()))
        .collect();
    let named: Vec<(String, Option<String>)> = captures
        .named()
        .map(|(name, group)| {
            (
                name.to_owned(),
                group.map(|group| group.text().into_owned()),
            )
        })
        .collect();
    (Some(groups), (!named.is_empty()).then_some(named))
}

/// Whether the path is a symbolic link or a junction that names a regular
/// file.
fn is_link_to_file(fs: &dyn Fs, path: &AbsPath) -> bool {
    fs.metadata(path, Follow::NoFollow)
        .is_ok_and(|meta| matches!(meta.kind, FileKind::Symlink | FileKind::Junction))
        && fs
            .metadata(path, Follow::Follow)
            .is_ok_and(|meta| meta.kind == FileKind::File)
}

/// Converts a file system error into a skipped file or an error.
pub(super) fn skipped(error: FsError) -> Result<FileOutcome> {
    match error.kind {
        FsErrorKind::NotFound => Ok(FileOutcome::Vanished),
        FsErrorKind::PermissionDenied => Ok(FileOutcome::Denied),
        _ => Err(Error::from(error)),
    }
}

/// Builds the error of a file that cannot be read.
pub(super) fn read_error(path: &AbsPath, error: &io::Error) -> Error {
    Error::new(ErrorCode::Io, format!("reading `{path}` failed: {error}"))
}

/// Builds the error of a file that is too large.
pub(super) fn too_large(path: &AbsPath) -> Error {
    Error::new(
        ErrorCode::Limit,
        format!(
            "`{path}` is larger than the text limit, so `{SCOPE}`, `{ENCLOSING}` and syntax patterns cannot be used: search it with a text pattern"
        ),
    )
}

pub(super) type ResultIter<'a> = Box<dyn Iterator<Item = Result<FileResult>> + Send + 'a>;

/// Results of the files of the source form, searched in batches.
pub(super) struct FileScanner<'a> {
    pub(super) run: Arc<Run<'a>>,
    pub(super) jobs: Vec<FileJob>,
    pub(super) next: usize,
    pub(super) ready: VecDeque<Result<FileResult>>,
}

impl<'a> FileScanner<'a> {
    /// Creates the iterator over the results of the jobs.
    pub(super) fn new(run: Arc<Run<'a>>, jobs: Vec<FileJob>) -> Self {
        Self {
            run,
            jobs,
            next: 0,
            ready: VecDeque::new(),
        }
    }
}

impl Iterator for FileScanner<'_> {
    type Item = Result<FileResult>;

    /// Returns the next result of the jobs.
    fn next(&mut self) -> Option<Self::Item> {
        while self.ready.is_empty() && self.next < self.jobs.len() {
            let threads = usize::try_from(self.run.ctx.limits().threads)
                .unwrap_or(1)
                .max(1);
            let end = (self.next + threads * BATCH_PER_THREAD).min(self.jobs.len());
            let batch = self.jobs.get(self.next..end).unwrap_or_default();
            self.next = end;
            for outcome in self.run.scan_jobs(batch) {
                match outcome {
                    Ok(outcome) => self.ready.extend(self.run.settle(outcome).map(Ok)),
                    Err(error) => {
                        self.ready.push_back(Err(error));
                        self.next = self.jobs.len();
                        break;
                    }
                }
            }
        }
        self.ready.pop_front()
    }
}

/// Results of the input records of the stage form.
pub(super) struct InputScanner<'a> {
    pub(super) run: Arc<Run<'a>>,
    pub(super) input: RecordStream<'a>,
    pub(super) files: Option<FileScanner<'a>>,
    pub(super) ready: VecDeque<FileResult>,
    pub(super) pending_line: Option<FileResult>,
    pub(super) done: bool,
}

impl<'a> InputScanner<'a> {
    /// Creates the iterator over the results of the input stream.
    pub(super) fn new(run: Arc<Run<'a>>, input: RecordStream<'a>) -> Self {
        Self {
            run,
            input,
            files: None,
            ready: VecDeque::new(),
            pending_line: None,
            done: false,
        }
    }

    /// Takes one input record. The lines of one file are joined until a
    /// record of another file or kind arrives.
    pub(super) fn take(&mut self, record: Record) -> Result<()> {
        if record.kind != RecordKind::Line {
            self.ready.extend(self.pending_line.take());
        }
        match record.kind {
            RecordKind::Entry => {
                let path = record_path(&record, self.run.ctx)?;
                let jobs = self.run.collect_jobs(std::slice::from_ref(&path))?;
                self.files = Some(FileScanner::new(Arc::clone(&self.run), jobs));
            }
            RecordKind::Content => {
                if let Some(result) = self.run.scan_content(record)? {
                    self.run.record_totals(&result.path, &result.scan);
                    self.ready.push_back(result);
                }
            }
            RecordKind::Line => {
                let result = self.run.scan_line(record)?;
                self.run.record_totals(&result.path, &result.scan);
                self.merge_line(result);
            }
            other => {
                return Err(Error::new(
                    ErrorCode::Type,
                    format!(
                        "`{COMMAND}` takes `entry`, `content` or `line` records, not `{other}`"
                    ),
                ));
            }
        }
        Ok(())
    }

    /// Merges the line result into the pending result.
    pub(super) fn merge_line(&mut self, result: FileResult) {
        match &mut self.pending_line {
            Some(pending) if pending.path == result.path => pending.scan.merge(result.scan),
            _ => self.ready.extend(self.pending_line.replace(result)),
        }
    }
}

impl Iterator for InputScanner<'_> {
    type Item = Result<FileResult>;

    /// Returns the next result of the stream.
    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if let Some(result) = self.ready.pop_front() {
                return Some(Ok(result));
            }
            if let Some(item) = self.files.as_mut().and_then(Iterator::next) {
                return Some(item);
            }
            self.files = None;
            if self.done {
                return None;
            }
            let Some(item) = self.input.next() else {
                self.done = true;
                self.ready.extend(self.pending_line.take());
                continue;
            };
            if let Err(error) = item.and_then(|record| self.take(record)) {
                self.done = true;
                self.ready.clear();
                self.pending_line = None;
                return Some(Err(error));
            }
        }
    }
}

/// Records of the results, in the order of `sort`.
pub(super) struct Emitter<'a> {
    pub(super) run: Arc<Run<'a>>,
    pub(super) results: ResultIter<'a>,
    pub(super) pending: VecDeque<Record>,
    pub(super) prepared: bool,
    pub(super) done: bool,
}

impl<'a> Emitter<'a> {
    /// Creates the iterator that turns the results into records.
    pub(super) fn new(run: Arc<Run<'a>>, results: ResultIter<'a>) -> Self {
        Self {
            run,
            results,
            pending: VecDeque::new(),
            prepared: false,
            done: false,
        }
    }

    /// Whether every file is searched before the first record.
    pub(super) fn collects_all(&self) -> bool {
        let params = &self.run.params;
        params.sort != SortKey::Path
            || (params.adaptive
                && params.output == Output::Matches
                && self.run.ctx.demand().limit.is_some())
    }

    /// Prepares all remaining results.
    pub(super) fn prepare_all(&mut self) -> Result<()> {
        self.prepared = true;
        let max = self.run.ctx.limits().max_records;
        let mut files = Vec::new();
        let mut held = 0_u64;
        for result in self.results.by_ref() {
            let result = result?;
            held += byte_count(result.scan.hits.len());
            if held > max {
                return Err(Error::new(
                    ErrorCode::Limit,
                    format!(
                        "`{COMMAND}` holds more than {max} hits for `{SORT}`: narrow the search or sort by path"
                    ),
                ));
            }
            files.push(result);
        }
        self.run.sort(&mut files);
        let full = match self.run.ctx.demand().limit {
            Some(limit) if self.run.params.adaptive => self.run.adaptive_selection(&files, limit),
            _ => vec![true; files.len()],
        };
        for (file, full) in files.iter().zip(full) {
            self.pending.extend(self.run.records(file, !full));
        }
        self.done = true;
        Ok(())
    }
}

impl Iterator for Emitter<'_> {
    type Item = Result<Record>;

    /// Returns the next record.
    fn next(&mut self) -> Option<Self::Item> {
        if !self.prepared
            && self.collects_all()
            && let Err(error) = self.prepare_all()
        {
            self.done = true;
            return Some(Err(error));
        }
        loop {
            if let Some(record) = self.pending.pop_front() {
                return Some(Ok(record));
            }
            if self.done {
                return None;
            }
            match self.results.next() {
                None => self.done = true,
                Some(Err(error)) => {
                    self.done = true;
                    return Some(Err(error));
                }
                Some(Ok(file)) => self.pending.extend(self.run.records(&file, false)),
            }
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
