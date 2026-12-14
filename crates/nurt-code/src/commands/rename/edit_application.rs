// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-code::commands::rename::edit_application
// Responsibility:   Computation and application of the edits of a rename: candidates, text positions, leftovers and the applier with its verification.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

/// Languages whose files refer to each other's symbols.
pub(super) fn family(language: &LanguageId) -> &str {
    match language.as_str() {
        "typescript" | "tsx" | "javascript" | "jsx" => "javascript",
        "c" | "cpp" => "c",
        other => other,
    }
}

/// Converts text changes on `text` to byte edits with the class of the
/// replaced text.
pub(super) fn edits_for(
    text: &str,
    changes: &[TextChange],
    name: &str,
    service: Option<(&dyn CodeService, &LanguageId)>,
) -> Vec<Edit> {
    let starts = line_starts(text);
    let spans = service
        .and_then(|(code, language)| code.classify_spans(text.as_bytes(), language).ok())
        .unwrap_or_default();
    let mut edits: Vec<Edit> = changes
        .iter()
        .map(|change| {
            let start = offset_at(text, &starts, change.range.start);
            let end = offset_at(text, &starts, change.range.end).max(start);
            let class = spans
                .iter()
                .find(|span| span.bytes.contains(count(start)))
                .map_or(SpanClass::Code, |span| span.class);
            Edit {
                start,
                end,
                start_pos: change.range.start,
                end_pos: change.range.end,
                old_text: text[start..end].to_owned(),
                new_text: change.new_text.clone(),
                kind: edit_kind(class, text, &starts, start, name),
            }
        })
        .collect();
    edits.sort_by_key(|edit| edit.start);
    edits.dedup_by(|later, earlier| later.start < earlier.end);
    edits
}

/// Returns the kind of the edit for the class of the span.
pub(super) fn edit_kind(
    class: SpanClass,
    text: &str,
    starts: &[usize],
    offset: usize,
    name: &str,
) -> RenameEditKind {
    match class {
        SpanClass::Comment => RenameEditKind::Comment,
        SpanClass::String => RenameEditKind::String,
        _ => {
            let line = line_text(text, starts, offset).trim_start();
            let import = ["import ", "from ", "use ", "#include", "require"]
                .iter()
                .any(|keyword| line.starts_with(keyword))
                && line.contains(name);
            if import {
                RenameEditKind::Import
            } else {
                RenameEditKind::Code
            }
        }
    }
}

/// Server edits that do more than replace the old name by the new one.
pub(super) fn unexpected_edits(targets: &[Target], from: &str, to: &str) -> Vec<String> {
    let mut alarms = Vec::new();
    for target in targets {
        for edit in &target.edits {
            if edit.old_text != from || edit.new_text != to {
                alarms.push(format!(
                    "{}:{} replaces `{}` with `{}`",
                    target.path.display(),
                    edit.start_pos.line,
                    edit.old_text,
                    edit.new_text
                ));
            }
        }
    }
    alarms
}

/// Byte offsets of the occurrences of the identifier `name` in code.
pub(super) fn code_occurrences(
    ctx: &ExecCtx,
    language: Option<&LanguageId>,
    text: &str,
    name: &str,
) -> Vec<usize> {
    if let (Some(code), Some(language)) = (ctx.code(), language)
        && let Ok(found) = code.references(text.as_bytes(), language, name)
    {
        return found
            .into_iter()
            .filter(|reference| reference.class == SpanClass::Code)
            .filter_map(|reference| usize::try_from(reference.span.bytes.start).ok())
            .collect();
    }
    whole_words(text, name)
}

/// Byte offsets of the whole-word occurrences of `name`.
pub(super) fn whole_words(text: &str, name: &str) -> Vec<usize> {
    if name.is_empty() {
        return Vec::new();
    }
    text.match_indices(name)
        .filter(|(start, _)| {
            let before = text[..*start].chars().next_back();
            let after = text[start + name.len()..].chars().next();
            !before.is_some_and(is_ident_char) && !after.is_some_and(is_ident_char)
        })
        .map(|(start, _)| start)
        .collect()
}

/// Files to search for the old name.
#[derive(Debug, Default)]
pub(super) struct Candidates {
    /// Files under the roots, sorted, with the source file first.
    pub(super) files: Vec<PathBuf>,
    /// The listing stopped at `code.index_max_files`, so that files were
    /// left out.
    pub(super) truncated: bool,
    /// Directories that could not be read.
    pub(super) unreadable: u64,
}

/// Lists the files under the roots; a directory that cannot be read is
/// counted and skipped.
pub(super) fn candidates(ctx: &ExecCtx, roots: &[PathBuf], file: &FsPath) -> Result<Candidates> {
    let limit = usize::try_from(ctx.config().code.index_max_files).unwrap_or(usize::MAX);
    let mut found = BTreeSet::new();
    let mut listing = Candidates::default();
    for root in roots {
        if root == file {
            continue;
        }
        if let Some(files) = ctx.files() {
            let mut spec = WalkSpec::source_tree(root.clone());
            spec.exclude_presets.push(ExcludePreset::Build);
            match files.walk(&spec) {
                Ok(entries) => {
                    for entry in entries {
                        ctx.checkpoint()?;
                        match entry {
                            Ok(entry) => {
                                found.insert(entry.path);
                            }
                            Err(_) => listing.unreadable += 1,
                        }
                        if found.len() > limit {
                            listing.truncated = true;
                            break;
                        }
                    }
                }
                Err(_) => listing.unreadable += 1,
            }
        } else {
            listing.truncated = walk(ctx, root, &mut found, &mut listing.unreadable, limit)?;
        }
        if listing.truncated {
            break;
        }
    }
    while found.len() > limit {
        found.pop_last();
    }
    found.remove(file);
    listing.files.push(file.to_path_buf());
    listing.files.extend(found);
    Ok(listing)
}

/// Lists files below `root` through the read-only file system; `true` when
/// there are more than `limit` files in `found`. Directories that cannot be
/// read are added to `unreadable`.
pub(super) fn walk(
    ctx: &ExecCtx,
    root: &FsPath,
    found: &mut BTreeSet<PathBuf>,
    unreadable: &mut u64,
    limit: usize,
) -> Result<bool> {
    let fs = ctx.require_fs()?;
    if let Ok(abs) = AbsPath::new(root.to_path_buf())
        && fs
            .metadata(&abs, Follow::Follow)
            .is_ok_and(|meta| meta.kind == nurt_contracts::fs::FileKind::File)
    {
        found.insert(root.to_path_buf());
        return Ok(found.len() > limit);
    }
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        ctx.checkpoint()?;
        let entries = AbsPath::new(dir.clone())
            .ok()
            .and_then(|abs| fs.read_dir(&abs).ok());
        let Some(entries) = entries else {
            *unreadable += 1;
            continue;
        };
        for entry in entries.flatten() {
            let path = dir.join(&entry.name);
            let Ok(abs) = AbsPath::new(path.clone()) else {
                continue;
            };
            match fs.metadata(&abs, Follow::NoFollow) {
                Ok(meta) if meta.kind == nurt_contracts::fs::FileKind::Directory => {
                    if !SKIPPED_DIRS.iter().any(|skipped| entry.name == *skipped) {
                        pending.push(path);
                    }
                }
                Ok(meta) if meta.kind == nurt_contracts::fs::FileKind::File => {
                    found.insert(path);
                    if found.len() > limit {
                        return Ok(true);
                    }
                }
                _ => {}
            }
        }
    }
    Ok(false)
}

/// Reads a UTF-8 text file with its entity tag.
pub(super) fn read_text(ctx: &ExecCtx, path: &FsPath) -> Result<Loaded> {
    let fs = ctx.require_fs()?;
    let abs = AbsPath::new(path.to_path_buf())?;
    let meta = fs.metadata(&abs, Follow::Follow)?;
    let max = ctx.config().code.file_bytes_max.bytes();
    let too_large = || {
        Error::new(
            ErrorCode::Limit,
            format!(
                "{} is larger than `code.file_bytes_max` ({max} bytes); raise the limit to rename in it",
                path.display()
            ),
        )
    };
    if meta.size > max {
        return Err(too_large());
    }
    let read = read_bounded(fs.open_read(&abs)?, max).map_err(|error| {
        Error::new(
            ErrorCode::Io,
            format!("cannot read {}: {error}", path.display()),
        )
    })?;
    let Some(bytes) = read else {
        return Err(too_large());
    };
    let text = String::from_utf8(bytes).map_err(|_| {
        Error::new(
            ErrorCode::Encoding,
            format!(
                "{} is not UTF-8 text; convert it before renaming",
                path.display()
            ),
        )
    })?;
    Ok(Loaded {
        text,
        etag: meta.etag(),
    })
}

/// Returns the entity tag of the file.
pub(super) fn etag_of(ctx: &ExecCtx, path: &FsPath) -> Result<Etag> {
    let fs = ctx.require_fs()?;
    Ok(fs.etag(&AbsPath::new(path.to_path_buf())?, Follow::Follow)?)
}

/// Returns the base text of the change.
pub(super) fn base_text(ctx: &ExecCtx, base: &Base) -> Result<String> {
    match base {
        Base::Disk(path) => Ok(read_text(ctx, path)?.text),
        Base::Empty => Ok(String::new()),
    }
}

/// Applies the edits to the text.
pub(super) fn apply_edits(text: &str, edits: &[Edit]) -> String {
    let mut result = String::with_capacity(text.len());
    let mut cursor = 0;
    for edit in edits {
        result.push_str(&text[cursor..edit.start]);
        result.push_str(&edit.new_text);
        cursor = edit.end;
    }
    result.push_str(&text[cursor..]);
    result
}

/// Returns the starts of the lines of the text.
pub(super) fn line_starts(text: &str) -> Vec<usize> {
    std::iter::once(0)
        .chain(text.match_indices('\n').map(|(index, _)| index + 1))
        .collect()
}

/// Byte offset of a one-based position counted in characters; positions
/// past the end of a line or of the text are clamped to it.
pub(super) fn offset_at(text: &str, starts: &[usize], at: TextPosition) -> usize {
    let index = usize::try_from(at.line.saturating_sub(1)).unwrap_or(usize::MAX);
    let Some(&start) = starts.get(index) else {
        return text.len();
    };
    let line = line_text(text, starts, start);
    let column = usize::try_from(at.column.saturating_sub(1)).unwrap_or(usize::MAX);
    start
        + line
            .char_indices()
            .nth(column)
            .map_or(line.len(), |(offset, _)| offset)
}

/// Returns the position of the offset in the text.
pub(super) fn position_at(text: &str, starts: &[usize], offset: usize) -> TextPosition {
    let index = starts
        .partition_point(|start| *start <= offset)
        .saturating_sub(1);
    let start = starts.get(index).copied().unwrap_or(0);
    let column = text
        .get(start..offset)
        .map_or(0, |prefix| prefix.chars().count());
    TextPosition {
        line: u32::try_from(index + 1).unwrap_or(u32::MAX),
        column: u32::try_from(column + 1).unwrap_or(u32::MAX),
    }
}

/// The line holding `offset`, without its line ending.
pub(super) fn line_text<'t>(text: &'t str, starts: &[usize], offset: usize) -> &'t str {
    let index = starts
        .partition_point(|start| *start <= offset)
        .saturating_sub(1);
    let start = starts.get(index).copied().unwrap_or(0);
    let end = starts.get(index + 1).map_or(text.len(), |next| next - 1);
    text.get(start..end)
        .unwrap_or_default()
        .trim_end_matches('\r')
}

/// The identifier containing `offset` or ending at it.
pub(super) fn identifier_at(text: &str, offset: usize) -> Option<(usize, usize)> {
    let offset = offset.min(text.len());
    let at = text[offset..].chars().next().filter(|c| is_ident_char(*c));
    let anchor = match at {
        Some(_) => offset,
        None => {
            let (index, previous) = text[..offset].char_indices().next_back()?;
            if !is_ident_char(previous) {
                return None;
            }
            index
        }
    };
    let start = text[..anchor]
        .char_indices()
        .rev()
        .take_while(|(_, c)| is_ident_char(*c))
        .last()
        .map_or(anchor, |(index, _)| index);
    let end = text[anchor..]
        .char_indices()
        .find(|(_, c)| !is_ident_char(*c))
        .map_or(text.len(), |(index, _)| anchor + index);
    let first = text[start..end].chars().next()?;
    (!first.is_ascii_digit()).then_some((start, end))
}

/// Offset of the symbol given by `line` and `column`; without `column`, the
/// first identifier of the line.
pub(super) fn position_offset(
    request: &Request,
    text: &str,
    starts: &[usize],
    code: Option<&dyn CodeService>,
    language: Option<&LanguageId>,
) -> Result<usize> {
    let line = request.line.unwrap_or(1);
    if let Some(column) = request.column {
        return Ok(offset_at(text, starts, TextPosition { line, column }));
    }
    let index = usize::try_from(line - 1).unwrap_or(usize::MAX);
    let start = *starts.get(index).ok_or_else(|| {
        Error::new(
            ErrorCode::InvalidValue,
            format!(
                "{} has {} lines; give a `line` inside the file",
                request.path.display(),
                starts.len()
            ),
        )
    })?;
    let end = start + line_text(text, starts, start).len();
    if let (Some(code), Some(language)) = (code, language)
        && let Ok(tokens) = code.tokens(text.as_bytes(), language)
    {
        let first = tokens.into_iter().find(|token| {
            let at = usize::try_from(token.bytes.start).unwrap_or(usize::MAX);
            at >= start && at < end && token.kind.ends_with("identifier")
        });
        if let Some(token) = first {
            return usize::try_from(token.bytes.start).map_err(|_| limit_error());
        }
    }
    Ok(text[start..end]
        .char_indices()
        .find(|(_, c)| c.is_alphabetic() || *c == '_')
        .map_or(start, |(index, _)| start + index))
}

/// Identifier of a plan: a digest of the edits and of the entity tags of
/// the files they read.
pub(super) fn plan_id(state: &RenameState) -> String {
    let mut hasher = DefaultHasher::new();
    state.from.hash(&mut hasher);
    state.to.hash(&mut hasher);
    for target in &state.targets {
        target.path.hash(&mut hasher);
        if let Some((path, etag)) = &target.etag {
            path.hash(&mut hasher);
            etag.hash(&mut hasher);
        }
        for edit in &target.edits {
            (edit.start, edit.end, &edit.new_text).hash(&mut hasher);
        }
    }
    format!("plan-{:016x}", hasher.finish())
}

/// Occurrences of the old name in the files of the scope after the change,
/// with `overrides` giving the content of changed files.
pub(super) fn leftovers(
    ctx: &ExecCtx,
    state: &RenameState,
    overrides: &BTreeMap<PathBuf, Option<String>>,
) -> Result<Vec<Leftover>> {
    let mut found = Vec::new();
    let first = state
        .targets
        .first()
        .map_or_else(|| state.root.clone(), |target| target.path.clone());
    let mut paths: BTreeSet<PathBuf> = candidates(ctx, &state.roots, &first)?
        .files
        .into_iter()
        .collect();
    paths.extend(overrides.keys().cloned());
    for path in paths {
        ctx.checkpoint()?;
        let text = match overrides.get(&path) {
            Some(text) => text.clone(),
            None => match read_text(ctx, &path) {
                Ok(loaded) => Some(loaded.text),
                Err(error) => {
                    let unreadable = matches!(error.code(), ErrorCode::Encoding | ErrorCode::Limit);
                    if unreadable && file_contains(ctx, &path, state.from.as_bytes()) {
                        found.push(Leftover {
                            path: path.clone(),
                            line: 0,
                            category: "unreadable",
                        });
                    }
                    None
                }
            },
        };
        if let Some(text) = text {
            found.extend(leftovers_in(ctx, state, &path, &text));
        }
        let file_name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned());
        if file_name.is_some_and(|name| !whole_words(&name, &state.from).is_empty()) {
            found.push(Leftover {
                path,
                line: 0,
                category: "filename",
            });
        }
    }
    Ok(found)
}

/// Returns `true` when the file holds `needle` as bytes; only the first
/// [`UNREADABLE_SCAN_MAX`] bytes are searched, and a file that cannot be read
/// does not hold it.
pub(super) fn file_contains(ctx: &ExecCtx, path: &FsPath, needle: &[u8]) -> bool {
    if needle.is_empty() {
        return false;
    }
    let Ok(fs) = ctx.require_fs() else {
        return false;
    };
    let Ok(abs) = AbsPath::new(path.to_path_buf()) else {
        return false;
    };
    let Ok(mut handle) = fs.open_read(&abs) else {
        return false;
    };
    let keep = needle.len() - 1;
    let mut window: Vec<u8> = Vec::new();
    let mut chunk = vec![0_u8; UNREADABLE_SCAN_CHUNK];
    let mut scanned = 0_u64;
    while scanned < UNREADABLE_SCAN_MAX {
        if ctx.checkpoint().is_err() {
            return false;
        }
        let Ok(read) = handle.read(&mut chunk) else {
            return false;
        };
        if read == 0 {
            return false;
        }
        window.extend_from_slice(chunk.get(..read).unwrap_or_default());
        if window.windows(needle.len()).any(|part| part == needle) {
            return true;
        }
        let surplus = window.len().saturating_sub(keep);
        window.drain(..surplus);
        scanned += count(read);
    }
    false
}

/// Returns the occurrences that remain in the file.
pub(super) fn leftovers_in(
    ctx: &ExecCtx,
    state: &RenameState,
    path: &FsPath,
    text: &str,
) -> Vec<Leftover> {
    if !text.contains(&state.from) {
        return Vec::new();
    }
    let starts = line_starts(text);
    let language = ctx
        .code()
        .and_then(|code| code.language_of(Some(path), text.as_bytes()));
    let classified = match (ctx.code(), &language) {
        (Some(code), Some(language)) => {
            code.references(text.as_bytes(), language, &state.from).ok()
        }
        _ => None,
    };
    if let Some(references) = classified {
        let same_family = language.as_ref().map(family) == state.language.as_ref().map(family);
        return references
            .into_iter()
            .map(|reference| Leftover {
                path: path.to_path_buf(),
                line: reference.span.start.line,
                category: match reference.class {
                    SpanClass::Comment => "comment",
                    SpanClass::String => "string",
                    _ if same_family => "code",
                    _ => "other_code",
                },
            })
            .collect();
    }
    let category = text_category(path);
    whole_words(text, &state.from)
        .into_iter()
        .map(|offset| Leftover {
            path: path.to_path_buf(),
            line: position_at(text, &starts, offset).line,
            category,
        })
        .collect()
}

/// Returns the category of the text of the path.
pub(super) fn text_category(path: &FsPath) -> &'static str {
    let extension = path
        .extension()
        .map(|extension| extension.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if DOC_EXTENSIONS.contains(&extension.as_str()) {
        "docs"
    } else if CONFIG_EXTENSIONS.contains(&extension.as_str()) {
        "config"
    } else {
        "text"
    }
}

/// Notable effects of the completeness check.
pub(super) fn leftover_notes(state: &RenameState) -> Vec<NotableEntry> {
    if state.leftovers.is_empty() {
        return Vec::new();
    }
    let mut by_category: BTreeMap<&str, usize> = BTreeMap::new();
    for leftover in &state.leftovers {
        *by_category.entry(leftover.category).or_default() += 1;
    }
    let counts: Vec<String> = by_category
        .iter()
        .map(|(category, number)| format!("{category} {number}"))
        .collect();
    let sample: Vec<String> = state
        .leftovers
        .iter()
        .take(SAMPLE)
        .map(|leftover| {
            format!(
                "{}:{} ({})",
                leftover.path.display(),
                leftover.line,
                leftover.category
            )
        })
        .collect();
    let mut left = NotableEntry::new(Notable::ReferencesLeft);
    left.count = Some(count(state.leftovers.len()));
    left.path = state
        .leftovers
        .first()
        .map(|leftover| leftover.path.display().to_string());
    left.detail = Some(format!(
        "`{}` remains {} times ({}): {}",
        state.from,
        state.leftovers.len(),
        counts.join(", "),
        sample.join(", ")
    ));
    let mut notes = vec![left];
    let in_code: Vec<&Leftover> = state
        .leftovers
        .iter()
        .filter(|leftover| leftover.category == "code")
        .collect();
    if !in_code.is_empty() {
        let mut incomplete = NotableEntry::new(Notable::RenameIncomplete);
        incomplete.count = Some(count(in_code.len()));
        incomplete.path = in_code
            .first()
            .map(|leftover| leftover.path.display().to_string());
        incomplete.detail = Some(format!(
            "{} occurrences of `{}` in code were not renamed; check them before relying on the change",
            in_code.len(),
            state.from
        ));
        notes.push(incomplete);
    }
    notes
}

impl RenameState {
    /// Returns the changes of the state.
    pub(super) fn changes(&self) -> Vec<Change> {
        self.targets.iter().map(Target::change).collect()
    }

    /// Returns the total number of the edits.
    pub(super) fn total(&self) -> usize {
        self.targets.iter().map(|target| target.edits.len()).sum()
    }

    /// Builds the records of the preview.
    pub(super) fn preview_records(&self) -> Vec<Record> {
        let mut records: Vec<Record> = self
            .targets
            .iter()
            .flat_map(|target| {
                target.edits.iter().map(|edit| {
                    Record::from(RenameEdit {
                        path: Path::new(target.path.to_string_lossy()),
                        line: u64::from(edit.start_pos.line),
                        column: u64::from(edit.start_pos.column),
                        end_line: u64::from(edit.end_pos.line),
                        end_column: u64::from(edit.end_pos.column),
                        old_text: edit.old_text.clone(),
                        new_text: edit.new_text.clone(),
                        kind: edit.kind,
                        source: self.source,
                    })
                })
            })
            .collect();
        records.push(self.summary());
        records
    }

    /// Summary of the plan as a `map` record.
    pub(super) fn summary(&self) -> Record {
        let mut fields = Fields::new();
        let text = |value: &str| Value::Text(value.to_owned());
        fields.insert("plan".to_owned(), text(&self.id));
        fields.insert("from".to_owned(), text(&self.from));
        fields.insert("to".to_owned(), text(&self.to));
        fields.insert(
            "source".to_owned(),
            Value::Enum(self.source.as_str().to_owned()),
        );
        if let Some(server) = &self.server {
            fields.insert("server".to_owned(), text(server));
        }
        let confidence = match self.source {
            SymbolSource::Lsp => "semantic",
            _ => "identifier",
        };
        fields.insert("confidence".to_owned(), Value::Enum(confidence.to_owned()));
        fields.insert(
            "root".to_owned(),
            Value::Path(self.root.to_string_lossy().into_owned()),
        );
        fields.insert("files".to_owned(), Value::Int(int(self.targets.len())));
        fields.insert("total".to_owned(), Value::Int(int(self.total())));
        fields.insert(
            "alarms".to_owned(),
            Value::List(self.alarms.iter().map(|alarm| text(alarm)).collect()),
        );
        fields.insert(
            "leftovers".to_owned(),
            Value::List(
                self.leftovers
                    .iter()
                    .map(|leftover| {
                        text(&format!(
                            "{}:{} {}",
                            leftover.path.display(),
                            leftover.line,
                            leftover.category
                        ))
                    })
                    .collect(),
            ),
        );
        Record {
            kind: RecordKind::Map,
            fields,
        }
    }
}

/// Converts the number to a 64-bit integer.
pub(super) fn int(value: usize) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

impl Target {
    /// Builds the change of the target.
    pub(super) fn change(&self) -> Change {
        let (action, from) = match &self.action {
            TargetKind::Modify => (ChangeAction::Modify, None),
            TargetKind::Create => (ChangeAction::Create, None),
            TargetKind::Delete => (ChangeAction::Delete, None),
            TargetKind::Rename { from, .. } => (
                ChangeAction::Rename,
                Some(Path::new(from.display().to_string())),
            ),
        };
        let mut change = Change::new(self.path.display().to_string(), action);
        change.from = from;
        if !self.edits.is_empty() {
            change.replacements = Some(count(self.edits.len()));
            let lines: BTreeSet<u32> = self.edits.iter().map(|edit| edit.start_pos.line).collect();
            change.added = Some(count(lines.len()));
            change.removed = Some(count(lines.len()));
        }
        change
    }

    /// State the log must find before the change. A target the plan did
    /// not read has no known state, and the rename does not overwrite it
    /// blindly: it fails with `E_STALE` instead of declaring
    /// [`Expect::Unchecked`].
    pub(super) fn expectation(&self) -> Result<Expect> {
        match (&self.action, &self.etag) {
            (TargetKind::Rename { .. }, Some((_, etag))) => Ok(Expect::Etag(etag.clone())),
            (_, Some((path, etag))) if *path == self.path => Ok(Expect::Etag(etag.clone())),
            (TargetKind::Create, _) => Ok(Expect::Absent),
            _ => Err(Error::new(
                ErrorCode::Stale,
                format!(
                    "{} was not read when the rename was planned, so it is not changed without a check; run `code.rename` again",
                    self.path.display()
                ),
            )
            .with_found(self.path.display().to_string())),
        }
    }

    /// Builds the specification of the target.
    pub(super) fn spec(&self) -> Result<TargetSpec> {
        let expect = self.expectation()?;
        let (path, action) = match &self.action {
            TargetKind::Modify => (&self.path, TargetAction::Modify),
            TargetKind::Create => (&self.path, TargetAction::Create),
            TargetKind::Delete => (&self.path, TargetAction::Delete),
            TargetKind::Rename { from, replace } => (
                from,
                TargetAction::Rename {
                    to: AbsPath::new(self.path.clone())?,
                    replace: *replace,
                },
            ),
        };
        Ok(TargetSpec {
            path: TargetPath::Fs(AbsPath::new(path.clone())?),
            action,
            expect,
            size_hint: None,
        })
    }
}

pub(super) struct Applier<'a> {
    pub(super) ctx: &'a ExecCtx,
    pub(super) semantic: Option<&'a dyn SemanticProvider>,
    pub(super) state: &'a RenameState,
}

/// Error found by a check of one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Problem {
    pub(super) line: u32,
    pub(super) column: u32,
    pub(super) message: String,
}

impl Applier<'_> {
    /// Applies the changes of the state to the transaction.
    pub(super) fn apply(&self, tx: &mut dyn MutationTx) -> Result<EffectOutcome<'static>> {
        self.check_fresh()?;
        let mut contents = Vec::new();
        let mut bases = Vec::new();
        for target in &self.state.targets {
            self.ctx.checkpoint()?;
            let content = match target.action {
                TargetKind::Modify | TargetKind::Create => {
                    let base = base_text(self.ctx, &target.base)?;
                    let after = apply_edits(&base, &target.edits);
                    let before = self.problems(target, &base);
                    bases.push(Some(base));
                    Some((after, before))
                }
                TargetKind::Delete | TargetKind::Rename { .. } => {
                    bases.push(None);
                    None
                }
            };
            contents.push(content);
        }
        let specs = self
            .state
            .targets
            .iter()
            .map(Target::spec)
            .collect::<Result<Vec<_>>>()?;
        tx.preserve(&specs)?;
        self.mutate(tx, &contents)?;
        self.verify(&contents)?;
        let mut outcome = self.outcome();
        for ((change, base), content) in outcome.changes.iter_mut().zip(&bases).zip(&contents) {
            if let (Some(base), Some((after, _))) = (base, content)
                && let Some((hunk, added, removed)) =
                    crate::commands::edit::difference(change.path.as_str(), base, after)
            {
                change.added = Some(added);
                change.removed = Some(removed);
                change.diff = Some(vec![hunk]);
            }
        }
        Ok(outcome)
    }

    /// Fails with `E_STALE` when a file read by the plan changed since.
    pub(super) fn check_fresh(&self) -> Result<()> {
        for target in &self.state.targets {
            if let Some((path, planned)) = &target.etag {
                let current = etag_of(self.ctx, path).ok();
                if current
                    .as_ref()
                    .is_none_or(|current| !current.matches(planned))
                {
                    return Err(Error::new(
                        ErrorCode::Stale,
                        format!(
                            "{} changed after the rename was planned; run `code.rename` again",
                            path.display()
                        ),
                    )
                    .with_found(path.display().to_string()));
                }
            }
        }
        Ok(())
    }

    /// Mutates the targets of the transaction with the contents.
    pub(super) fn mutate(
        &self,
        tx: &mut dyn MutationTx,
        contents: &[Option<(String, Vec<Problem>)>],
    ) -> Result<()> {
        let order = [0_u8, 1, 2];
        for phase in order {
            for (index, target) in self.state.targets.iter().enumerate() {
                let content = contents.get(index).and_then(Option::as_ref);
                let mutation = match (&target.action, content) {
                    (TargetKind::Rename { .. }, _) if phase == 0 => Mutation::Rename,
                    (TargetKind::Delete, _) if phase == 1 => Mutation::Remove,
                    (TargetKind::Modify | TargetKind::Create, Some((after, _))) if phase == 2 => {
                        Mutation::WriteBytes(after.clone().into_bytes())
                    }
                    _ => continue,
                };
                let index = TargetIndex(u32::try_from(index).map_err(|_| limit_error())?);
                tx.apply(index, mutation)?;
            }
        }
        Ok(())
    }

    /// Compares errors before and after the change; a new error fails with
    /// `E_ROLLED_BACK`, after which the executor restores every file.
    pub(super) fn verify(&self, contents: &[Option<(String, Vec<Problem>)>]) -> Result<()> {
        for (target, content) in self.state.targets.iter().zip(contents) {
            let Some((after, before)) = content else {
                continue;
            };
            let after_problems = self.problems(target, after);
            let new = new_problems(before, &after_problems, &self.state.from, &self.state.to);
            if let Some(problem) = new.first() {
                return Err(Error::new(
                    ErrorCode::RolledBack,
                    format!(
                        "renaming `{}` to `{}` introduced an error at {}:{}:{}: {}; every file was restored",
                        self.state.from,
                        self.state.to,
                        target.path.display(),
                        problem.line,
                        problem.column,
                        problem.message
                    ),
                )
                .with_found(format!("{}:{}:{}", target.path.display(), problem.line, problem.column))
                .with_effect_applied(false));
            }
        }
        Ok(())
    }

    /// Syntax errors and language server errors of `text` as the content of
    /// the target.
    pub(super) fn problems(&self, target: &Target, text: &str) -> Vec<Problem> {
        let mut problems = Vec::new();
        if let (Some(code), Some(language)) = (self.ctx.code(), &target.language)
            && let Ok(issues) = code.check_syntax(text.as_bytes(), language)
        {
            problems.extend(
                issues
                    .into_iter()
                    .filter(|issue| issue.severity == IssueSeverity::Error)
                    .map(|issue| Problem {
                        line: issue.span.start.line,
                        column: issue.span.start.column,
                        message: issue.message,
                    }),
            );
        }
        if let (Some(semantic), SymbolSource::Lsp) = (self.semantic, self.state.source) {
            let scope = SemanticScope {
                root: self.state.root.clone(),
                language: target.language.clone(),
                timeout: None,
            };
            if let Ok(found) = semantic.diagnostics(self.ctx, &scope, &target.path, Some(text)) {
                problems.extend(
                    found
                        .into_iter()
                        .filter(|found| {
                            found.severity == nurt_contracts::record::DiagnosticSeverity::Error
                        })
                        .map(|found| Problem {
                            line: found.range.start.line,
                            column: found.range.start.column,
                            message: found.message,
                        }),
                );
            }
        }
        problems
    }

    /// Builds the outcome of the rename.
    pub(super) fn outcome(&self) -> EffectOutcome<'static> {
        let state = self.state;
        let changes = state.changes();
        let mut notable = state.plan_notes.clone();
        if state.check_references {
            let actual = leftovers(self.ctx, state, &BTreeMap::new()).unwrap_or_default();
            let checked = RenameState {
                leftovers: actual,
                ..state.clone()
            };
            notable.extend(leftover_notes(&checked));
        }
        let mut summary = indexmap::IndexMap::new();
        for target in &state.targets {
            let key = match target.action {
                TargetKind::Modify => "files_modified",
                TargetKind::Create => "files_created",
                TargetKind::Delete => "files_deleted",
                TargetKind::Rename { .. } => "files_renamed",
            };
            *summary.entry(key.to_owned()).or_insert(0) += 1;
        }
        summary.insert("replacements".to_owned(), count(state.total()));
        let engine = match state.source {
            SymbolSource::Lsp => "lsp_edits",
            _ => "syntax_edits",
        };
        summary.insert(engine.to_owned(), count(state.total()));
        let effect = Effect {
            status: EffectStatus::Ok,
            kind: COMMAND.to_owned(),
            targets: Some(count(state.targets.len())),
            summary: Some(summary),
            changes: Some(changes.clone()),
            notable: (!notable.is_empty()).then(|| {
                notable
                    .iter()
                    .map(|entry| entry.code.as_str().to_owned())
                    .collect()
            }),
            ..Effect::default()
        };
        let mut outcome = EffectOutcome::new(StageOutput::records(RecordStream::once(
            Record::from(effect),
        )));
        outcome.changes = changes;
        outcome.notable = notable;
        outcome
    }
}

/// Problems of `after` that `before` does not have. Messages are compared
/// with the new name read as the old one, so a message that names the
/// symbol is not counted as new.
pub(super) fn new_problems(
    before: &[Problem],
    after: &[Problem],
    from: &str,
    to: &str,
) -> Vec<Problem> {
    let mut known: BTreeMap<String, usize> = BTreeMap::new();
    for problem in before {
        *known.entry(problem.message.clone()).or_default() += 1;
    }
    let mut new = Vec::new();
    for problem in after {
        let key = problem.message.replace(to, from);
        match known.get_mut(&key) {
            Some(left) if *left > 0 => *left -= 1,
            _ => new.push(problem.clone()),
        }
    }
    new
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
