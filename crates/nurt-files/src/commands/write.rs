// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-files::commands::write
// Responsibility:   `write`: text, bytes or records written to one file, or a batch of files written in one transaction.
// Dependencies:     nurt_contracts, nurt_testkit, nurt_text, serde_json
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `write`: text, bytes or records written to one file, or a batch of files
//! written in one transaction.
//!
//! The plan step resolves the targets, reads what the new content depends on
//! (the encoding, byte order mark and line endings of an existing file, the
//! content named by `from`, the input records), encodes the content and
//! checks `if_match`; it changes nothing. Missing parent directories are
//! targets of their own, created before the file. The apply step declares
//! every target before the first change and applies the planned mutations
//! through the transaction, which checks again that no target changed after
//! the plan.
//!
//! Text written to a file of a known format is checked after the write as
//! `validate` requires: a syntax error that the previous content did not
//! have rolls the write back under `reject` and is reported as a warning
//! under `warn`. Bytes, sizes and registry values are not checked.
//!
//! | Mode | Missing file | Existing file |
//! |---|---|---|
//! | `auto` (the default) | created | content replaced as with `overwrite`, with the note `overwrote_existing` that gives the size of the previous content |
//! | `create` | created | `E_EXISTS` |
//! | `overwrite` | created | content replaced in the encoding, byte order mark and line endings of the file |
//! | `append` | created | text added at the end in the encoding and line endings of the file |
//! | `prepend` | created | text added at the start; the file keeps its encoding and line endings |
//!
//! A new file is UTF-8 without a byte order mark, with the line endings of
//! the configuration key `text.new_file_line_ending`. Content identical to
//! the file is not written and is reported as `unchanged`.
//!
//! Text that holds a carriage return (`\r`) is written exactly as given: the
//! line endings of the file and of the configuration are applied only to text
//! without one. The parameter `line_ending` converts every line ending of the
//! text in any case.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::io::{Read, SeekFrom};
use std::sync::Arc;

use nurt_contracts::config;
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::fs::{
    AbsPath, Durability, Etag, FileKind, FileMeta, Follow, Fs, FsErrorKind, ProviderValue,
    RegistryKind, WriteHandle,
};
use nurt_contracts::log::{
    Applied, Expect, FileOp, Mutation, MutationTx, Preserved, TargetAction, TargetPath, TargetSpec,
};
use nurt_contracts::record::Change;
use nurt_contracts::report::{Irreversible, IrreversibleEntry, Notable, NotableEntry};
use nurt_contracts::services::{
    DocFormatId, LineEnding, SerializeOptions, TextCodecService, TextEncoding,
};
use nurt_contracts::stage::{
    ArgValue, BoundArgs, EffectOutcome, EffectPlan, EffectStage, ExecCtx, InputKinds, StageData,
    StageDescriptor, StageImpl, StageInput, StageOutput,
};
use nurt_contracts::value::{Fields, Record, Size, Value};
use nurt_text::codec::{Codec, decode, encode};
use nurt_text::codec_service::line_ending;
use nurt_text::eol::{self, Terminator};
use serde_json::Value as Json;

use crate::commands::validate::{Validate, check_change, validate_param};
use crate::common::access::ensure_parents_writable;
use crate::common::etag::{Observed, check_expectation_hashed, observe};
use crate::common::mutation::{applied_change, fs_target, note_directory, planned_change};
use crate::common::notable::{at_path, preserved_text};
use crate::common::params::{
    EncodingParam, IfMatch, LineEndingParam, encoding_param, if_match_param, line_ending_param,
};
use crate::common::path::{path_arg_for_change, resolve, resolve_for_change};
use crate::common::text::{TextFile, read_text, record_line_ending, text_codec};
use crate::common::text_diff::TextDiff;
use crate::details::content::count_lines;
use crate::registry;

const COMMAND: &str = "write";

const PATH: &str = "path";
const TEXT: &str = "text";
const MODE: &str = "mode";
const FROM: &str = "from";
const BOM: &str = "bom";
const PARENTS: &str = "parents";
const ENSURE_NEWLINE: &str = "ensure_newline";
const FORMAT: &str = "format";
const FILES: &str = "files";
const VALUE_TYPE: &str = "value_type";
const FILE_MODE: &str = "file_mode";
const SIZE: &str = "size";
const DATA: &str = "data";
const OFFSET: &str = "offset";

const CONTENT_PARAMS: [&str; 4] = [TEXT, FROM, SIZE, DATA];
const ITEM_FIELDS: [&str; 3] = [PATH, TEXT, MODE];
const MODE_VALUES: [&str; 5] = ["auto", "create", "overwrite", "append", "prepend"];
const FORMAT_VALUES: [&str; 7] = ["auto", "json", "yaml", "toml", "csv", "tsv", "text"];
const VALUE_TYPES: [&str; 6] = [
    "string",
    "dword",
    "qword",
    "multi_string",
    "expand_string",
    "binary",
];

/// Permission bits of directories created for missing parents.
pub(crate) const DIRECTORY_MODE: u32 = 0o755;
const PERMISSION_BITS: u32 = 0o7777;
const OCTAL_RADIX: u32 = 8;
const OCTAL_PREFIX: &str = "0o";
const HEX_RADIX: u32 = 16;
const HEX_PREFIXES: [&str; 2] = ["0x", "0X"];

/// Files smaller than this are never reported as `size_shrunk`.
const SHRINK_MIN_BYTES: u64 = 1024;

/// Field of a record written as its line by `format: text`.
const TEXT_FIELD: &str = "text";
/// Column of scalar values written as a table.
const VALUE_COLUMN: &str = "value";
const CSV_DELIMITER: char = ',';
const TSV_DELIMITER: char = '\t';

/// Platform type code of `REG_BINARY`.
const REG_BINARY: u32 = 3;

/// Stage of `write`.
pub(crate) struct Write;

/// Stages of this module, for the registry of the engine.
pub(crate) fn stages() -> Vec<Arc<dyn StageImpl>> {
    vec![Arc::new(Write)]
}

impl StageImpl for Write {
    /// Returns the descriptor of the stage.
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: COMMAND.to_owned(),
            source: true,
            input: InputKinds::Any,
        }
    }

    /// Returns the stage as an effect stage.
    fn as_effect(&self) -> Option<&dyn EffectStage> {
        Some(self)
    }
}

impl EffectStage for Write {
    /// Plans the effect of the stage.
    fn plan<'a>(
        &'a self,
        args: &'a BoundArgs,
        input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<EffectPlan> {
        let settings = Settings::read(args, ctx)?;
        if let Some(raw) = registry_path(args) {
            return plan_registry(args, raw, Planner::new(ctx, settings));
        }
        if present(args, VALUE_TYPE) {
            return Err(Error::new(
                ErrorCode::InvalidValue,
                "`value_type` applies only to `registry:` paths: remove it for files",
            ));
        }
        let if_match = if_match_param(args, ctx)?;
        let items = items(args, input, ctx)?;
        let mut planner = Planner::new(ctx, settings);
        for item in items {
            ctx.checkpoint()?;
            planner.item(item, if_match.as_ref())?;
        }
        planner.ensure_writable()?;
        Ok(planner.finish())
    }

    /// Applies the planned effect of the stage.
    fn apply<'a>(
        &'a self,
        _args: &'a BoundArgs,
        mut plan: EffectPlan,
        tx: &mut dyn MutationTx,
        ctx: &'a ExecCtx,
    ) -> Result<EffectOutcome<'a>> {
        let planned = plan.take_state::<Planned>().ok_or_else(|| {
            Error::new(
                ErrorCode::StageFailed,
                format!("the plan of `{COMMAND}` holds no planned changes"),
            )
        })?;
        // The new text is known before the first byte is written, so a rejected
        // change leaves the files as they are even on a volume without the log,
        // where a written change could not be restored.
        for check in &planned.checks {
            check_change(
                ctx,
                COMMAND,
                &check.path,
                check.before.as_bytes(),
                check.after.as_bytes(),
                planned.validate,
            )?;
        }
        let changes = apply_planned(tx, planned.ops, ctx)?;
        Ok(EffectOutcome {
            changes,
            ..EffectOutcome::new(StageOutput::none())
        })
    }
}

/// One change planned by an effect stage of this crate: the declared
/// target, the work that performs the change and the `change` record shown
/// by a preview.
#[derive(Debug)]
pub(crate) struct PlannedOp {
    /// Declaration of the target.
    pub(crate) target: TargetSpec,
    /// Work of the apply step.
    pub(crate) work: Work,
    /// Planned `change` record; its encoding, line ending, byte order mark,
    /// link target and irreversibility fields are kept in the applied record.
    pub(crate) change: Change,
}

impl PlannedOp {
    /// Planned operation of a file operation.
    pub(crate) fn from_op(op: FileOp) -> Self {
        let mut change = planned_change(&op.target);
        if matches!(op.mutation, Mutation::CreateDir { .. }) {
            note_directory(&mut change);
        }
        Self {
            target: op.target,
            work: Work::Apply(op.mutation),
            change,
        }
    }
}

/// How the apply step changes a target.
#[derive(Debug)]
pub(crate) enum Work {
    /// One mutation applied to the declared target.
    Apply(Mutation),
    /// Content written to a staged file that is switched in afterwards.
    Staged(Staged),
}

/// Content of a staged file.
#[derive(Debug)]
pub(crate) struct Staged {
    /// Bytes written at `offset`.
    pub(crate) bytes: Vec<u8>,
    /// Offset of the bytes; the range before it is zero.
    pub(crate) offset: u64,
    /// Length set after writing, when any.
    pub(crate) length: Option<u64>,
    /// Permission bits of the new file, when given.
    pub(crate) mode: Option<u32>,
}

/// Takes the planned operations out of a plan.
///
/// # Errors
///
/// Fails with `E_STAGE_FAILED` when the plan was not made by the stage.
pub(crate) fn take_ops(plan: &mut EffectPlan, command: &str) -> Result<Vec<PlannedOp>> {
    plan.take_state::<Vec<PlannedOp>>().ok_or_else(|| {
        Error::new(
            ErrorCode::StageFailed,
            format!("the plan of `{command}` holds no planned changes"),
        )
    })
}

/// Declares every target in one call and applies the planned work in order;
/// returns the `change` record of every target.
///
/// # Errors
///
/// Fails with the errors of the transaction, for example `E_STALE` when a
/// target changed after the plan, and with `E_CANCELLED` or `E_TIMEOUT`
/// between targets; the executor then rolls the transaction back.
pub(crate) fn apply_planned(
    tx: &mut dyn MutationTx,
    ops: Vec<PlannedOp>,
    ctx: &ExecCtx,
) -> Result<Vec<Change>> {
    if ops.is_empty() {
        return Ok(Vec::new());
    }
    let targets: Vec<TargetSpec> = ops.iter().map(|op| op.target.clone()).collect();
    let preserved = tx.preserve(&targets)?;
    ops.into_iter()
        .zip(preserved)
        .map(|(op, kept)| apply_one(tx, op, &kept, ctx))
        .collect()
}

/// Applies a planned operation through the transaction.
fn apply_one(
    tx: &mut dyn MutationTx,
    op: PlannedOp,
    kept: &Preserved,
    ctx: &ExecCtx,
) -> Result<Change> {
    ctx.checkpoint()?;
    let applied = match op.work {
        Work::Apply(mutation) => tx.apply(kept.index, mutation)?,
        Work::Staged(staged) => apply_staged(tx, kept, &staged, ctx)?,
    };
    Ok(merge_change(
        applied_change(&op.target, kept, &applied),
        op.change,
    ))
}

/// Joins the applied `change` record with the text details and the
/// difference that the plan computed.
fn merge_change(applied: Change, planned: Change) -> Change {
    Change {
        encoding_before: planned.encoding_before,
        encoding_after: planned.encoding_after,
        line_ending_before: planned.line_ending_before,
        line_ending_after: planned.line_ending_after,
        bom_before: planned.bom_before,
        bom_after: planned.bom_after,
        link_target: planned.link_target,
        irreversible: planned.irreversible.or(applied.irreversible),
        added: planned.added,
        removed: planned.removed,
        diff: planned.diff,
        ..applied
    }
}

/// Writes the staged content of the target through the transaction.
fn apply_staged(
    tx: &mut dyn MutationTx,
    kept: &Preserved,
    staged: &Staged,
    ctx: &ExecCtx,
) -> Result<Applied> {
    let mut handle = tx.stage(kept.index)?;
    fill_staged(handle.as_mut(), staged, ctx)?;
    drop(handle);
    tx.apply(kept.index, Mutation::CommitStaged)
}

/// Fills the staged file with the content.
fn fill_staged(handle: &mut dyn WriteHandle, staged: &Staged, ctx: &ExecCtx) -> Result<()> {
    let path = handle.path().clone();
    let failed = |error: std::io::Error| {
        Error::new(ErrorCode::Io, format!("writing `{path}` failed: {error}"))
    };
    if staged.offset > 0 {
        handle
            .seek(SeekFrom::Start(staged.offset))
            .map_err(&failed)?;
    }
    handle.write_all(&staged.bytes).map_err(&failed)?;
    if let Some(length) = staged.length {
        handle.set_length(length)?;
    }
    if let Some(mode) = staged.mode {
        let mut meta = ctx
            .require_fs()?
            .extended_metadata(&path, Follow::NoFollow)?;
        meta.basic.mode = mode;
        handle.apply_meta(&meta)?;
    }
    handle.sync(Durability::Full)?;
    Ok(())
}

/// Plans the creation of the missing parent directories of `path`, the
/// topmost first; directories already in `planned` count as present and
/// the new ones are added to it.
///
/// # Errors
///
/// Fails with `E_NOT_FOUND` when a parent is missing and `parents` is false,
/// with `E_INVALID_VALUE` when a parent is not a directory, and with the
/// errors of the file system.
pub(crate) fn plan_parents(
    fs: &dyn Fs,
    path: &AbsPath,
    parents: bool,
    planned: &mut BTreeSet<AbsPath>,
) -> Result<Vec<PlannedOp>> {
    let missing = missing_parents(fs, path, planned)?;
    if let Some(top) = missing.last()
        && !parents
    {
        return Err(Error::new(
            ErrorCode::NotFound,
            format!(
                "parent directory `{top}` of `{path}` does not exist: create it or set `parents: true`"
            ),
        )
        .with_detail("path", Json::from(top.to_language_string())));
    }
    Ok(missing
        .into_iter()
        .rev()
        .map(|dir| {
            planned.insert(dir.clone());
            PlannedOp::from_op(FileOp::create_dir(dir, DIRECTORY_MODE))
        })
        .collect())
}

/// Returns the parent directories that do not exist yet.
fn missing_parents(
    fs: &dyn Fs,
    path: &AbsPath,
    planned: &BTreeSet<AbsPath>,
) -> Result<Vec<AbsPath>> {
    let mut missing = Vec::new();
    let mut current = path.parent();
    while let Some(dir) = current {
        if planned.contains(&dir) {
            break;
        }
        match fs.metadata(&dir, Follow::Follow) {
            Ok(meta) if meta.kind == FileKind::Directory => break,
            Ok(_) => {
                return Err(Error::new(
                    ErrorCode::InvalidValue,
                    format!(
                        "`{dir}` is not a directory: the parents of a target must be directories"
                    ),
                ));
            }
            Err(error) if error.kind == FsErrorKind::NotFound => {
                current = dir.parent();
                missing.push(dir);
            }
            Err(error) => return Err(error.into()),
        }
    }
    Ok(missing)
}

/// Value of an enumeration parameter; `None` without a value.
///
/// # Errors
///
/// Fails with `E_UNKNOWN_VALUE` for a value outside `values` and with
/// `E_TYPE` for a value that is not an enumeration value.
pub(crate) fn choice<'a>(
    args: &'a BoundArgs,
    name: &str,
    values: &[&str],
) -> Result<Option<&'a str>> {
    match args.value(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Enum(text) | Value::Text(text)) if values.contains(&text.as_str()) => {
            Ok(Some(text.as_str()))
        }
        Some(Value::Enum(text) | Value::Text(text)) => Err(Error::new(
            ErrorCode::UnknownValue,
            format!(
                "`{text}` is not a value of `{name}`: use one of {}",
                values.join(", ")
            ),
        )
        .with_found(text.as_str())
        .with_expected(serde_json::json!(values))),
        Some(_) => Err(type_error(
            args.command(),
            name,
            "a value of the enumeration",
        )),
    }
}

/// Returns `true` when the parameter has a value.
pub(crate) fn present(args: &BoundArgs, name: &str) -> bool {
    !matches!(
        args.get(name),
        None | Some(ArgValue::Absent | ArgValue::Value(Value::Null))
    )
}

/// `E_PARAM_CONFLICT` for two parameters that exclude each other.
pub(crate) fn conflict(command: &str, first: &str, second: &str) -> Error {
    Error::new(
        ErrorCode::ParamConflict,
        format!("`{command}` takes `{first}` or `{second}`, not both"),
    )
}

/// `E_TYPE` for a parameter of another type.
pub(crate) fn type_error(command: &str, name: &str, expected: &str) -> Error {
    Error::new(
        ErrorCode::Type,
        format!("`{command}` expects {expected} for `{name}`"),
    )
}

/// Write mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// Creates a missing file and replaces an existing one, with a note that
    /// names the size of the previous content; the default.
    Auto,
    Create,
    Overwrite,
    Append,
    Prepend,
}

impl Mode {
    /// Parses the write mode from the text.
    fn parse(text: &str) -> Result<Self> {
        match text {
            "auto" => Ok(Self::Auto),
            "create" => Ok(Self::Create),
            "overwrite" => Ok(Self::Overwrite),
            "append" => Ok(Self::Append),
            "prepend" => Ok(Self::Prepend),
            other => Err(Error::new(
                ErrorCode::UnknownValue,
                format!(
                    "`{other}` is not a value of `mode`: use one of {}",
                    MODE_VALUES.join(", ")
                ),
            )
            .with_found(other)),
        }
    }

    /// Returns the name of the mode.
    fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Create => "create",
            Self::Overwrite => "overwrite",
            Self::Append => "append",
            Self::Prepend => "prepend",
        }
    }

    /// Reports whether the mode adds to the existing content.
    fn adds(self) -> bool {
        matches!(self, Self::Append | Self::Prepend)
    }
}

/// Returns the write mode given in the arguments.
fn mode_param(args: &BoundArgs) -> Result<Option<Mode>> {
    choice(args, MODE, &MODE_VALUES)?
        .map(Mode::parse)
        .transpose()
}

/// The mode of the call; `auto` when `mode` is not given: a missing file is
/// created and an existing one is replaced, with a note about the replaced
/// content. `mode: create` is the mode that never replaces content.
fn mode_or_default(args: &BoundArgs) -> Result<Mode> {
    Ok(mode_param(args)?.unwrap_or(Mode::Auto))
}

/// Serialization of written records.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Format {
    Auto,
    Json,
    Yaml,
    Toml,
    Csv,
    Tsv,
    Text,
}

impl Format {
    /// Parses the format of the content from the arguments.
    fn parse(args: &BoundArgs) -> Result<Self> {
        Ok(match choice(args, FORMAT, &FORMAT_VALUES)? {
            Some("json") => Self::Json,
            Some("yaml") => Self::Yaml,
            Some("toml") => Self::Toml,
            Some("csv") => Self::Csv,
            Some("tsv") => Self::Tsv,
            Some("text") => Self::Text,
            _ => Self::Auto,
        })
    }

    /// The format itself, or for `auto` the format of the extension of
    /// `path`, otherwise text.
    fn for_path(self, path: &AbsPath) -> Self {
        if self != Self::Auto {
            return self;
        }
        let extension = path
            .as_path()
            .extension()
            .and_then(OsStr::to_str)
            .map(str::to_ascii_lowercase);
        match extension.as_deref() {
            Some("json") => Self::Json,
            Some("yaml" | "yml") => Self::Yaml,
            Some("toml") => Self::Toml,
            Some("csv") => Self::Csv,
            Some("tsv") => Self::Tsv,
            _ => Self::Text,
        }
    }
}

/// Parameters that shape the written content.
struct Settings {
    encoding: EncodingParam,
    line_ending: LineEndingParam,
    bom: Option<bool>,
    parents: bool,
    ensure_newline: bool,
    file_mode: Option<u32>,
    new_line: Terminator,
    shrink_ratio: f64,
    validate: Validate,
}

impl Settings {
    /// Reads the text settings from the arguments.
    fn read(args: &BoundArgs, ctx: &ExecCtx) -> Result<Self> {
        let new_line = match ctx.config().text.new_file_line_ending {
            config::LineEnding::Lf => Terminator::Lf,
            config::LineEnding::Crlf => Terminator::CrLf,
        };
        Ok(Self {
            encoding: encoding_param(args)?.unwrap_or(EncodingParam::Auto),
            line_ending: line_ending_param(args)?,
            bom: args.bool(BOM)?,
            parents: args.bool(PARENTS)?.unwrap_or(true),
            ensure_newline: args.bool(ENSURE_NEWLINE)?.unwrap_or(false),
            file_mode: args.text(FILE_MODE)?.map(parse_file_mode).transpose()?,
            new_line,
            shrink_ratio: ctx.config().report.notable.shrink_ratio,
            validate: validate_param(args)?,
        })
    }

    /// Returns the line terminator the settings select.
    fn terminator(&self) -> Option<Terminator> {
        match self.line_ending {
            LineEndingParam::Convert(terminator) => Some(terminator),
            LineEndingParam::Keep => None,
        }
    }

    /// Form of a new file.
    fn new_form(&self) -> Form<'static> {
        let codec = match self.encoding {
            EncodingParam::Codec(codec) => codec,
            EncodingParam::Auto => Codec::Utf8,
        };
        Form {
            encoding: codec.text_encoding(self.bom.unwrap_or(false)),
            lines: Lines::Convert(self.terminator().unwrap_or(self.new_line)),
            fallback: self.new_line,
            explicit: self.terminator().is_some(),
        }
    }

    /// Form of an existing text file, with the explicit parameters applied.
    fn kept_form<'t>(&self, file: &'t TextFile, appending: bool) -> Form<'t> {
        let encoding = match self.encoding {
            EncodingParam::Codec(codec) if codec.label() != file.encoding.label => {
                codec.text_encoding(self.bom.unwrap_or(file.encoding.bom) && codec.bom().is_some())
            }
            _ => TextEncoding {
                label: file.encoding.label.clone(),
                bom: self.bom.unwrap_or(file.encoding.bom),
            },
        };
        let lines = match (self.terminator(), appending) {
            (Some(terminator), _) => Lines::Convert(terminator),
            (None, true) => {
                Lines::Convert(terminator_of(file.line_ending).unwrap_or(self.new_line))
            }
            (None, false) => Lines::Preserve(&file.text),
        };
        Form {
            encoding,
            lines,
            fallback: self.new_line,
            explicit: self.terminator().is_some(),
        }
    }
}

/// Parses the file mode from the text.
fn parse_file_mode(text: &str) -> Result<u32> {
    let trimmed = text.trim();
    let digits = trimmed.strip_prefix(OCTAL_PREFIX).unwrap_or(trimmed);
    u32::from_str_radix(digits, OCTAL_RADIX)
        .ok()
        .filter(|mode| {
            !digits.is_empty()
                && digits.bytes().all(|byte| byte.is_ascii_digit())
                && *mode <= PERMISSION_BITS
        })
        .ok_or_else(|| {
            Error::new(
                ErrorCode::InvalidValue,
                format!("`{text}` is not a permission mode: write octal digits such as \"0644\""),
            )
            .with_found(text)
        })
}

/// Encoding and line endings of written text.
struct Form<'t> {
    encoding: TextEncoding,
    lines: Lines<'t>,
    fallback: Terminator,
    /// The program named `line_ending`; without it, text that holds a
    /// carriage return is written exactly as given.
    explicit: bool,
}

/// Line endings of written text.
#[derive(Clone, Copy)]
enum Lines<'t> {
    /// Every line ending becomes the terminator.
    Convert(Terminator),
    /// Line endings follow the original text ([`eol::preserve`]).
    Preserve(&'t str),
}

impl Form<'_> {
    /// Returns the terminator of the lines.
    fn terminator(&self) -> Terminator {
        match self.lines {
            Lines::Convert(terminator) => terminator,
            Lines::Preserve(original) => {
                terminator_of(eol::detect(original.as_bytes())).unwrap_or(self.fallback)
            }
        }
    }

    /// Renders `text`; `given` is the part of it the program supplied, which
    /// decides whether the text is written exactly as given.
    fn render(&self, text: &str, given: &str, ensure_newline: bool) -> String {
        let verbatim = !self.explicit && given.contains('\r');
        let mut out = match self.lines {
            _ if verbatim => text.to_owned(),
            Lines::Convert(terminator) => eol::convert(text, terminator).into_owned(),
            Lines::Preserve(original) => eol::preserve(original, text).into_owned(),
        };
        if ensure_newline && !out.is_empty() && !out.ends_with(['\n', '\r']) {
            let added = if verbatim {
                terminator_of(eol::detect(text.as_bytes())).unwrap_or(self.terminator())
            } else {
                self.terminator()
            };
            out.push_str(added.as_str());
        }
        out
    }
}

/// Returns the terminator of the line ending.
fn terminator_of(ending: LineEnding) -> Option<Terminator> {
    match ending {
        LineEnding::Lf => Some(Terminator::Lf),
        LineEnding::CrLf => Some(Terminator::CrLf),
        LineEnding::Cr => Some(Terminator::Cr),
        _ => None,
    }
}

/// Returns the line ending of the existing and the added content combined.
fn combined(before: LineEnding, added: LineEnding) -> LineEnding {
    match (before, added) {
        (LineEnding::None, added) => added,
        (before, LineEnding::None) => before,
        (before, added) if before == added => before,
        _ => LineEnding::Mixed,
    }
}

/// Encodes the text in the encoding.
fn encode_text(text: &str, encoding: &TextEncoding, path: &AbsPath) -> Result<Vec<u8>> {
    encode(text, encoding).map_err(|error| error.into_error(Some(&path.to_language_string())))
}

/// Returns the length of the bytes as an unsigned number.
fn byte_len(bytes: &[u8]) -> u64 {
    u64::try_from(bytes.len()).unwrap_or(u64::MAX)
}

/// Content of one target.
#[derive(Debug, PartialEq, Eq)]
enum Content {
    Text(String),
    Bytes(Vec<u8>),
    Data { bytes: Vec<u8>, offset: u64 },
    Size(u64),
}

/// One file to write.
#[derive(Debug)]
struct Item {
    path: AbsPath,
    mode: Mode,
    content: Content,
}

/// Returns the items to write from the arguments and the input.
fn items(args: &BoundArgs, input: StageInput<'_>, ctx: &ExecCtx) -> Result<Vec<Item>> {
    let path = path_arg_for_change(args, PATH, ctx)?;
    let files = args
        .value(FILES)
        .filter(|value| !matches!(value, Value::Null));
    match (path, files) {
        (Some(_), Some(_)) => Err(conflict(COMMAND, PATH, FILES)),
        (Some(path), None) => {
            let mode = mode_or_default(args)?;
            let content = content(args, input, &path, ctx)?;
            Ok(vec![Item {
                path,
                mode,
                content,
            }])
        }
        (None, Some(files)) => batch(args, files, &input, ctx),
        (None, None) => Err(Error::new(
            ErrorCode::MissingParam,
            "`write` needs `path` or `files`: give the file to write",
        )),
    }
}

/// Builds the error of an argument that conflicts with the input.
fn input_conflict(name: &str) -> Error {
    Error::new(
        ErrorCode::ParamConflict,
        format!("`write` received input records and `{name}`: write either the input or `{name}`"),
    )
}

/// Builds the content to write for the path.
fn content(
    args: &BoundArgs,
    input: StageInput<'_>,
    path: &AbsPath,
    ctx: &ExecCtx,
) -> Result<Content> {
    let sources: Vec<&str> = CONTENT_PARAMS
        .into_iter()
        .filter(|name| present(args, name))
        .collect();
    if let [first, second, ..] = sources.as_slice() {
        return Err(conflict(COMMAND, first, second));
    }
    if !input.is_none()
        && let Some(first) = sources.first()
    {
        return Err(input_conflict(first));
    }
    if present(args, OFFSET) && sources.first() != Some(&DATA) {
        return Err(Error::new(
            ErrorCode::ParamConflict,
            "`offset` needs `data`: give the bytes written at the offset",
        ));
    }
    let format = Format::parse(args)?.for_path(path);
    match sources.first().copied() {
        Some(TEXT) => text_value(args, ctx).map(Content::Text),
        Some(FROM) => from_content(args, format, ctx),
        Some(SIZE) => size_content(args),
        Some(DATA) => data_content(args),
        _ => data_of(input.data, format, ctx),
    }
}

/// Returns the text value of the arguments.
fn text_value(args: &BoundArgs, ctx: &ExecCtx) -> Result<String> {
    match args.eval(TEXT, None, ctx)? {
        Some(Value::Text(text)) => Ok(text),
        None | Some(Value::Null) => Ok(String::new()),
        Some(Value::List(_) | Value::Map(_) | Value::Record(_)) => Err(Error::new(
            ErrorCode::Type,
            format!(
                "`{COMMAND}` expects a text for `{TEXT}`, found a named result; it holds records: \
                 give its value as `@name.value` or inside a text as \"{{@name}}\""
            ),
        )
        .with_found("a named result")),
        Some(_) => Err(type_error(COMMAND, TEXT, "a text")),
    }
}

/// Builds the content from the content argument.
fn from_content(args: &BoundArgs, format: Format, ctx: &ExecCtx) -> Result<Content> {
    match args.get(FROM) {
        Some(ArgValue::Pipeline(pipeline)) => {
            let output = ctx.pipelines()?.run(pipeline, StageInput::none(), ctx)?;
            data_of(output.data, format, ctx)
        }
        Some(ArgValue::Value(Value::Path(text) | Value::Text(text))) => {
            file_content(&resolve(ctx, text)?, ctx)
        }
        Some(ArgValue::Value(value)) => value_content(value.clone(), format, ctx),
        _ => Err(type_error(
            COMMAND,
            FROM,
            "a pipeline, a named result or a path",
        )),
    }
}

/// Builds the content of the requested size.
fn size_content(args: &BoundArgs) -> Result<Content> {
    match args.value(SIZE) {
        Some(Value::Size(size)) => Ok(Content::Size(size.bytes())),
        Some(Value::Int(number)) => u64::try_from(*number)
            .map(Content::Size)
            .map_err(|_| negative(SIZE, *number)),
        _ => Err(type_error(COMMAND, SIZE, "a size")),
    }
}

/// Builds the content from the data argument.
fn data_content(args: &BoundArgs) -> Result<Content> {
    let bytes = match args.value(DATA) {
        Some(Value::Bytes(bytes)) => bytes.as_slice().to_vec(),
        _ => return Err(type_error(COMMAND, DATA, "bytes")),
    };
    match args.int(OFFSET)? {
        None => Ok(Content::Bytes(bytes)),
        Some(offset) => u64::try_from(offset)
            .map(|offset| Content::Data { bytes, offset })
            .map_err(|_| negative(OFFSET, offset)),
    }
}

/// Builds the error of a negative value.
fn negative(name: &str, value: i64) -> Error {
    Error::new(
        ErrorCode::InvalidValue,
        format!("`{name}` cannot be negative: give 0 or more"),
    )
    .with_found(value.to_string())
}

/// Builds the content from the input data.
fn data_of(data: StageData<'_>, format: Format, ctx: &ExecCtx) -> Result<Content> {
    match data {
        StageData::None => Ok(Content::Text(String::new())),
        StageData::Records(stream) => {
            let records = stream.collect_bounded(ctx.limits().max_records)?;
            serialize(
                Payload::Many(records.into_iter().map(Value::Record).collect()),
                format,
                ctx,
            )
        }
        StageData::Value(value) => value_content(value, format, ctx),
        _ => Err(Error::new(
            ErrorCode::Type,
            "`write` cannot write this input: pass records or a value",
        )),
    }
}

/// Builds the content from the value.
fn value_content(value: Value, format: Format, ctx: &ExecCtx) -> Result<Content> {
    match value {
        Value::Text(text) => Ok(Content::Text(text)),
        Value::Bytes(bytes) => Ok(Content::Bytes(bytes.into_vec())),
        Value::List(items) => serialize(Payload::Many(items), format, ctx),
        other => serialize(Payload::One(other), format, ctx),
    }
}

/// Builds the content from the file.
fn file_content(path: &AbsPath, ctx: &ExecCtx) -> Result<Content> {
    let bytes = read_bytes(ctx, path)?;
    match text_codec(ctx).detect(&bytes).encoding {
        Some(encoding) => decode(&bytes, &encoding)
            .map(Content::Text)
            .map_err(|error| error.into_error(Some(&path.to_language_string()))),
        None => Ok(Content::Bytes(bytes)),
    }
}

/// Reads a whole file within the text size limit.
fn read_bytes(ctx: &ExecCtx, path: &AbsPath) -> Result<Vec<u8>> {
    let limit = ctx.limits().max_file_bytes_text;
    let mut handle = ctx.require_fs()?.open_read(path)?;
    let size = handle.meta()?.size;
    let mut bytes = Vec::new();
    if size <= limit {
        Read::take(&mut handle, limit.saturating_add(1))
            .read_to_end(&mut bytes)
            .map_err(|error| {
                Error::new(ErrorCode::Io, format!("reading `{path}` failed: {error}"))
            })?;
    }
    let read = size.max(byte_len(&bytes));
    if read > limit {
        return Err(Error::new(
            ErrorCode::Limit,
            format!("`{path}` has {read} bytes, more than the {limit} bytes `write` reads"),
        )
        .with_expected(serde_json::json!(limit))
        .with_actual(serde_json::json!(read)));
    }
    Ok(bytes)
}

/// Values to serialize: one value, or a list.
enum Payload {
    One(Value),
    Many(Vec<Value>),
}

impl Payload {
    /// Returns the values of the payload.
    fn items(&self) -> &[Value] {
        match self {
            Self::One(value) => std::slice::from_ref(value),
            Self::Many(items) => items,
        }
    }

    /// Converts the payload into a list of values.
    fn into_items(self) -> Vec<Value> {
        match self {
            Self::One(value) => vec![value],
            Self::Many(items) => items,
        }
    }
}

/// Serializes the payload in the format.
fn serialize(payload: Payload, format: Format, ctx: &ExecCtx) -> Result<Content> {
    match format {
        Format::Json => json_text(&payload).map(Content::Text),
        Format::Csv => Ok(Content::Text(table(payload.items(), CSV_DELIMITER))),
        Format::Tsv => Ok(Content::Text(table(payload.items(), TSV_DELIMITER))),
        Format::Yaml => documents(payload.into_items(), &DocFormatId::YAML, ctx),
        Format::Toml => documents(payload.into_items(), &DocFormatId::TOML, ctx),
        Format::Auto | Format::Text => Ok(Content::Text(lines_text(payload.items()))),
    }
}

/// Returns the payload as JSON text.
fn json_text(payload: &Payload) -> Result<String> {
    let json = match payload {
        Payload::One(value) => value.to_plain_json(),
        Payload::Many(items) => Json::Array(items.iter().map(Value::to_plain_json).collect()),
    };
    let mut text = serde_json::to_string_pretty(&json).map_err(|error| {
        Error::new(
            ErrorCode::Format,
            format!("the records cannot be written as JSON: {error}"),
        )
    })?;
    text.push('\n');
    Ok(text)
}

/// Returns the fields of the value, if it has any.
fn fields_of(value: &Value) -> Option<&Fields> {
    match value {
        Value::Record(record) => Some(&record.fields),
        Value::Map(fields) => Some(fields),
        _ => None,
    }
}

/// Returns the value as plain text.
fn plain_text(value: &Value) -> String {
    match value.to_plain_json() {
        Json::String(text) => text,
        Json::Null => String::new(),
        other => other.to_string(),
    }
}

/// Returns the fields as a JSON object text.
fn fields_json(fields: &Fields) -> String {
    Json::Object(
        fields
            .iter()
            .map(|(name, value)| (name.clone(), value.to_plain_json()))
            .collect(),
    )
    .to_string()
}

/// Text of one value as a line: the `text` field of a record, the plain
/// form of a scalar, otherwise compact JSON.
fn line_of(value: &Value) -> String {
    match fields_of(value) {
        Some(fields) => match fields.get(TEXT_FIELD) {
            Some(Value::Text(text)) => text.clone(),
            _ => fields_json(fields),
        },
        None => plain_text(value),
    }
}

/// Returns the items as lines of text.
fn lines_text(items: &[Value]) -> String {
    items
        .iter()
        .map(|item| {
            let mut line = line_of(item);
            line.push('\n');
            line
        })
        .collect()
}

/// Rows of records under a header of every field name, in order of first
/// appearance; scalar values form the single column `value`.
fn table(items: &[Value], delimiter: char) -> String {
    let mut columns: Vec<String> = Vec::new();
    for fields in items.iter().filter_map(fields_of) {
        for name in fields.keys() {
            if !columns.contains(name) {
                columns.push(name.clone());
            }
        }
    }
    if columns.is_empty() {
        columns.push(VALUE_COLUMN.to_owned());
    }
    let mut out = row(columns.iter().map(String::as_str), delimiter);
    for item in items {
        let cells: Vec<String> = match fields_of(item) {
            Some(fields) => columns
                .iter()
                .map(|name| fields.get(name).map(plain_text).unwrap_or_default())
                .collect(),
            None => vec![plain_text(item)],
        };
        out.push_str(&row(cells.iter().map(String::as_str), delimiter));
    }
    out
}

/// Joins the cells into a row.
fn row<'c>(cells: impl Iterator<Item = &'c str>, delimiter: char) -> String {
    let mut line = cells
        .map(|cell| cell_text(cell, delimiter))
        .collect::<Vec<_>>()
        .join(&delimiter.to_string());
    line.push('\n');
    line
}

/// A cell quoted as RFC 4180 requires for CSV; for TSV, tab, line breaks
/// and backslash escaped with a backslash.
fn cell_text(cell: &str, delimiter: char) -> String {
    if delimiter == TSV_DELIMITER {
        return cell
            .replace('\\', "\\\\")
            .replace('\t', "\\t")
            .replace('\n', "\\n")
            .replace('\r', "\\r");
    }
    if cell.contains([delimiter, '"', '\n', '\r']) {
        format!("\"{}\"", cell.replace('"', "\"\""))
    } else {
        cell.to_owned()
    }
}

/// Serializes the items as a document of the format.
fn documents(items: Vec<Value>, format: &DocFormatId, ctx: &ExecCtx) -> Result<Content> {
    let records = items
        .into_iter()
        .map(|item| match item {
            Value::Record(record) => Ok(record),
            _ => Err(Error::new(
                ErrorCode::Type,
                format!("`format: {format}` writes records, not single values: use `format: json` or `format: text`"),
            )),
        })
        .collect::<Result<Vec<Record>>>()?;
    let service = ctx.doc().ok_or_else(|| {
        Error::new(
            ErrorCode::Unsupported,
            format!("`format: {format}` needs the documents group: load it or use `format: json`"),
        )
    })?;
    let bytes = service.serialize_records(&records, format, &SerializeOptions::default())?;
    Ok(match String::from_utf8(bytes) {
        Ok(text) => Content::Text(text),
        Err(error) => Content::Bytes(error.into_bytes()),
    })
}

/// Builds the items of a batch write.
fn batch(
    args: &BoundArgs,
    files: &Value,
    input: &StageInput<'_>,
    ctx: &ExecCtx,
) -> Result<Vec<Item>> {
    if let Some(name) = [TEXT, FROM, SIZE, DATA, OFFSET]
        .into_iter()
        .find(|name| present(args, name))
    {
        return Err(conflict(COMMAND, name, FILES));
    }
    if !input.is_none() {
        return Err(input_conflict(FILES));
    }
    let default = mode_or_default(args)?;
    let Value::List(entries) = files else {
        return Err(type_error(
            COMMAND,
            FILES,
            "a list of maps with `path`, `text` and `mode`",
        ));
    };
    entries
        .iter()
        .enumerate()
        .map(|(index, entry)| batch_item(index + 1, entry, default, ctx))
        .collect()
}

/// Builds the error of a bad batch item.
fn item_error(number: usize, problem: &str) -> Error {
    Error::new(
        ErrorCode::Type,
        format!("item {number} of `files` {problem}: give a map with `path`, `text` and `mode`"),
    )
}

/// Builds one item of a batch write.
fn batch_item(number: usize, entry: &Value, default: Mode, ctx: &ExecCtx) -> Result<Item> {
    let fields = fields_of(entry).ok_or_else(|| item_error(number, "is not a map"))?;
    if let Some(name) = fields
        .keys()
        .find(|name| !ITEM_FIELDS.contains(&name.as_str()))
    {
        return Err(Error::new(
            ErrorCode::UnknownField,
            format!(
                "item {number} of `files` has the field `{name}`: use `path`, `text` and `mode`"
            ),
        )
        .with_found(name.as_str()));
    }
    let path = match fields.get(PATH) {
        Some(Value::Path(text) | Value::Text(text)) => resolve_for_change(ctx, text)?,
        Some(_) => return Err(item_error(number, "has a `path` that is not a path")),
        None => return Err(item_error(number, "has no `path`")),
    };
    let text = match fields.get(TEXT) {
        None | Some(Value::Null) => String::new(),
        Some(Value::Text(text)) => text.clone(),
        Some(_) => return Err(item_error(number, "has a `text` that is not a text")),
    };
    let mode = match fields.get(MODE) {
        None | Some(Value::Null) => default,
        Some(Value::Enum(text) | Value::Text(text)) => Mode::parse(text)?,
        Some(_) => return Err(item_error(number, "has a `mode` that is not a mode")),
    };
    Ok(Item {
        path,
        mode,
        content: Content::Text(text),
    })
}

/// A resolved file target: the path the change is made at, after a link in
/// the last component is followed, and its state as observed.
struct Target {
    path: AbsPath,
    observed: Observed,
}

/// The file at a target, as far as the change needs it.
enum Existing {
    None,
    Special,
    Binary(FileMeta),
    Text(Box<TextFile>),
}

/// Builds the error of a path that already exists.
fn exists_error(path: &AbsPath) -> Error {
    Error::new(
        ErrorCode::Exists,
        format!("`{path}` already exists: add `mode: overwrite` or `mode: append`"),
    )
    .with_detail("path", Json::from(path.to_language_string()))
}

/// Builds the error of a path that is a directory.
fn directory_error(path: &AbsPath) -> Error {
    Error::new(
        ErrorCode::InvalidValue,
        format!("`{path}` is a directory: give the path of a file"),
    )
}

/// Builds the error of a special file.
fn special_error(path: &AbsPath, name: &str) -> Error {
    Error::new(
        ErrorCode::InvalidValue,
        format!(
            "`{path}` is a special file, which `{name}` cannot change: write text or bytes to it"
        ),
    )
}

/// Builds the error of a mode that conflicts with the arguments.
fn mode_conflict(name: &str, mode: Mode) -> Error {
    Error::new(
        ErrorCode::ParamConflict,
        format!(
            "`{name}` cannot be used with `mode: {}`: use `mode: overwrite`",
            mode.as_str()
        ),
    )
}

/// Builds the specification of an existing target.
fn existing_spec(path: &AbsPath, action: TargetAction, meta: &FileMeta, etag: Etag) -> TargetSpec {
    TargetSpec {
        size_hint: Some(meta.size),
        ..fs_target(path, action, Expect::Etag(etag))
    }
}

/// Builds the work that writes the bytes.
fn new_work(bytes: Vec<u8>, file_mode: Option<u32>) -> Work {
    match file_mode {
        None => Work::Apply(Mutation::WriteBytes(bytes)),
        Some(mode) => Work::Staged(Staged {
            bytes,
            offset: 0,
            length: None,
            mode: Some(mode),
        }),
    }
}

/// Fills the text fields of a `change` record: encodings, line endings and
/// byte order marks before and after, and the size after.
fn describe_text(
    change: &mut Change,
    before: Option<&TextFile>,
    encoding: &TextEncoding,
    written: &[u8],
) {
    if let Some(file) = before {
        change.encoding_before = Some(file.encoding.label.clone());
        change.line_ending_before = Some(record_line_ending(file.line_ending));
        change.bom_before = Some(file.encoding.bom);
    }
    change.encoding_after = Some(encoding.label.clone());
    change.line_ending_after = Some(record_line_ending(line_ending(written, encoding)));
    change.bom_after = Some(encoding.bom);
    change.size_after = Some(Size::from_bytes(byte_len(written)));
}

/// Text of a file before and after a write, checked as `validate` requires
/// once the write is applied.
#[derive(Debug)]
struct TextCheck {
    path: AbsPath,
    before: String,
    after: String,
}

/// State of a planned `write`: the planned operations and the text checks.
#[derive(Debug)]
struct Planned {
    ops: Vec<PlannedOp>,
    checks: Vec<TextCheck>,
    validate: Validate,
}

/// Collects the planned operations and the notable and irreversible effects
/// of one `write`.
struct Planner<'c> {
    ctx: &'c ExecCtx,
    settings: Settings,
    ops: Vec<PlannedOp>,
    checks: Vec<TextCheck>,
    notable: Vec<NotableEntry>,
    irreversible: Vec<IrreversibleEntry>,
    dirs: BTreeSet<AbsPath>,
    files: BTreeSet<AbsPath>,
}

impl<'c> Planner<'c> {
    /// Creates the planner with the settings.
    fn new(ctx: &'c ExecCtx, settings: Settings) -> Self {
        Self {
            ctx,
            settings,
            ops: Vec::new(),
            checks: Vec::new(),
            notable: Vec::new(),
            irreversible: Vec::new(),
            dirs: BTreeSet::new(),
            files: BTreeSet::new(),
        }
    }

    /// Finishes the planning and returns the effect plan.
    fn finish(self) -> EffectPlan {
        let mut plan = EffectPlan::new();
        plan.changes = self.ops.iter().map(|op| op.change.clone()).collect();
        plan.notable = self.notable;
        plan.irreversible = self.irreversible;
        plan.bulk = self.ops.len() > 1;
        plan.with_state(Planned {
            ops: self.ops,
            checks: self.checks,
            validate: self.settings.validate,
        })
    }

    /// Checks that the directory of every file the plan creates or rewrites
    /// can be written, so that a preview does not promise a change the apply
    /// step refuses.
    ///
    /// # Errors
    ///
    /// Fails with `E_PERMISSION` and the problem `parent_not_writable`,
    /// listing every directory that cannot be written. A directory that does
    /// not exist yet is created by the plan and is not checked.
    fn ensure_writable(&self) -> Result<()> {
        let fs = self.ctx.require_fs()?;
        let paths = self.ops.iter().filter_map(|op| {
            let TargetPath::Fs(path) = &op.target.path else {
                return None;
            };
            matches!(
                op.target.action,
                TargetAction::Create | TargetAction::Modify
            )
            .then_some(path)
        });
        ensure_parents_writable(fs, paths)
    }

    /// Adds the operation to the plan.
    fn push(&mut self, target: TargetSpec, work: Work, change: Change) {
        self.ops.push(PlannedOp {
            target,
            work,
            change,
        });
    }

    /// Records a note about the path.
    fn note(&mut self, code: Notable, path: &AbsPath, detail: Option<String>) {
        self.notable.push(NotableEntry {
            detail,
            ..at_path(code, path)
        });
    }

    /// Keeps the text of a written file for the check of `validate`.
    fn check(&mut self, path: &AbsPath, before: &str, after: String) {
        if self.settings.validate != Validate::Off {
            self.checks.push(TextCheck {
                path: path.clone(),
                before: before.to_owned(),
                after,
            });
        }
    }

    /// Claims the path for this write, or fails when it was claimed.
    fn claim(&mut self, path: &AbsPath) -> Result<()> {
        if self.files.insert(path.clone()) {
            Ok(())
        } else {
            Err(Error::new(
                ErrorCode::ParamConflict,
                format!("`{path}` is written twice: give every file once"),
            ))
        }
    }

    /// Plans the write of the item.
    fn item(&mut self, item: Item, if_match: Option<&IfMatch>) -> Result<()> {
        let ctx = self.ctx;
        let fs = ctx.require_fs()?;
        self.claim(&item.path)?;
        let observed = observe(fs, &item.path)?;
        let expected = if_match.and_then(|tags| tags.expected(&item.path));
        check_expectation_hashed(fs, &item.path, &observed, expected)?;
        let target = self.target(fs, &item, observed)?;
        if !target.observed.exists() {
            let parents = plan_parents(fs, &target.path, self.settings.parents, &mut self.dirs)?;
            self.ops.extend(parents);
        }
        match item.content {
            Content::Text(text) => self.text(&target, item.mode, &text),
            Content::Bytes(bytes) => self.bytes(&target, item.mode, bytes),
            Content::Data { bytes, offset } => self.data(&target, item.mode, bytes, offset),
            Content::Size(length) => self.size(&target, item.mode, length),
        }
    }

    /// Resolves the target of the item.
    fn target(&mut self, fs: &dyn Fs, item: &Item, observed: Observed) -> Result<Target> {
        match observed.meta().map(|meta| meta.kind) {
            None => Ok(Target {
                path: item.path.clone(),
                observed,
            }),
            Some(_) if item.mode == Mode::Create => Err(exists_error(&item.path)),
            Some(FileKind::Directory) => Err(directory_error(&item.path)),
            Some(FileKind::Symlink | FileKind::Junction) => self.follow(fs, &item.path),
            Some(_) => Ok(Target {
                path: item.path.clone(),
                observed,
            }),
        }
    }

    /// Follows a link to the file it names; the change is made there and the
    /// link stays a link.
    fn follow(&mut self, fs: &dyn Fs, link: &AbsPath) -> Result<Target> {
        let real = fs.real_path(link).map_err(|error| match error.kind {
            FsErrorKind::NotFound => Error::new(
                ErrorCode::NotFound,
                format!("link `{link}` points to a missing entry: create the target first"),
            ),
            _ => error.into(),
        })?;
        let observed = observe(fs, &real)?;
        if observed
            .meta()
            .is_some_and(|meta| meta.kind == FileKind::Directory)
        {
            return Err(directory_error(link));
        }
        if link.parent().is_none_or(|dir| !real.starts_with(&dir)) {
            self.note(
                Notable::SymlinkFollowed,
                link,
                Some(real.to_language_string()),
            );
        }
        if real != *link {
            self.claim(&real)?;
        }
        Ok(Target {
            path: real,
            observed,
        })
    }

    /// Returns how the existing target is handled in the mode.
    fn existing(&self, target: &Target, mode: Mode) -> Result<Existing> {
        let Some(meta) = target.observed.meta() else {
            return Ok(Existing::None);
        };
        if meta.kind == FileKind::Special {
            return Ok(Existing::Special);
        }
        let encoding = if matches!(mode, Mode::Overwrite | Mode::Auto) {
            EncodingParam::Auto
        } else {
            self.settings.encoding
        };
        match read_text(self.ctx, &target.path, encoding) {
            Ok(file) => Ok(Existing::Text(Box::new(file))),
            Err(error)
                if matches!(
                    error.code(),
                    ErrorCode::Binary | ErrorCode::Limit | ErrorCode::Encoding
                ) =>
            {
                Ok(Existing::Binary(meta.clone()))
            }
            Err(error) => Err(error),
        }
    }

    /// Returns the bytes of the text for the new file.
    fn new_bytes_of(&self, text: &str, path: &AbsPath) -> Result<Vec<u8>> {
        let form = self.settings.new_form();
        let rendered = form.render(text, text, self.settings.ensure_newline);
        encode_text(&rendered, &form.encoding, path)
    }

    /// Plans the write of the text to the target.
    fn text(&mut self, target: &Target, mode: Mode, text: &str) -> Result<()> {
        match self.existing(target, mode)? {
            Existing::None => self.new_text(&target.path, text),
            Existing::Special => {
                let bytes = self.new_bytes_of(text, &target.path)?;
                self.special(&target.path, mode, bytes)
            }
            Existing::Binary(meta) => {
                let bytes = self.new_bytes_of(text, &target.path)?;
                self.existing_bytes(&target.path, &meta, mode, bytes)
            }
            Existing::Text(file) => match mode {
                Mode::Append => self.append_text(&file, text),
                Mode::Prepend => {
                    self.rewrite_text(&file, &format!("{text}{}", file.text), text, false)
                }
                Mode::Auto | Mode::Create | Mode::Overwrite => {
                    self.rewrite_text(&file, text, text, true)
                }
            },
        }
    }

    /// Plans the creation of a text file.
    fn new_text(&mut self, path: &AbsPath, text: &str) -> Result<()> {
        let form = self.settings.new_form();
        let rendered = form.render(text, text, self.settings.ensure_newline);
        let bytes = encode_text(&rendered, &form.encoding, path)?;
        let target = fs_target(path, TargetAction::Create, Expect::Absent);
        let mut change = planned_change(&target);
        describe_text(&mut change, None, &form.encoding, &bytes);
        change.added = Some(count_lines(&rendered));
        self.push(target, new_work(bytes, self.settings.file_mode), change);
        self.check(path, "", rendered);
        Ok(())
    }

    /// Plans the replacement of the text of an existing file: its change
    /// record carries the encoding details and the difference of the text.
    fn rewrite_text(
        &mut self,
        file: &TextFile,
        text: &str,
        given: &str,
        overwrite: bool,
    ) -> Result<()> {
        let form = self.settings.kept_form(file, false);
        let rendered = form.render(text, given, self.settings.ensure_newline);
        let bytes = encode_text(&rendered, &form.encoding, &file.path)?;
        if self.same_content(&file.path, file.size, &bytes)? {
            self.note(Notable::Unchanged, &file.path, None);
            return Ok(());
        }
        self.preserved_notes(file);
        self.change_notes(file, &form);
        self.replaced(&file.path, file.size, byte_len(&bytes), overwrite);
        let target = existing_spec(&file.path, TargetAction::Modify, &file.meta, file.etag());
        let mut change = planned_change(&target);
        describe_text(&mut change, Some(file), &form.encoding, &bytes);
        let max_hunks =
            usize::try_from(self.ctx.config().report.diff_max_hunks).unwrap_or(usize::MAX);
        TextDiff::between(&file.path, &file.text, &rendered, max_hunks).write_into(&mut change);
        self.push(target, Work::Apply(Mutation::WriteBytes(bytes)), change);
        self.check(&file.path, &file.text, rendered);
        Ok(())
    }

    /// Plans the appending of the text to the file.
    fn append_text(&mut self, file: &TextFile, text: &str) -> Result<()> {
        let form = self.settings.kept_form(file, true);
        let rendered = form.render(text, text, self.settings.ensure_newline);
        if rendered.is_empty() {
            self.note(Notable::Unchanged, &file.path, None);
            return Ok(());
        }
        let encoding = TextEncoding {
            label: form.encoding.label.clone(),
            bom: form.encoding.bom && file.size == 0,
        };
        let bytes = encode_text(&rendered, &encoding, &file.path)?;
        self.preserved_notes(file);
        let target = existing_spec(&file.path, TargetAction::Append, &file.meta, file.etag());
        let mut change = planned_change(&target);
        describe_text(&mut change, Some(file), &encoding, &bytes);
        let added = line_ending(&bytes, &encoding);
        change.line_ending_after = Some(record_line_ending(combined(file.line_ending, added)));
        change.bom_after = Some(file.encoding.bom || encoding.bom);
        change.size_after = Some(Size::from_bytes(file.size.saturating_add(byte_len(&bytes))));
        change.added = Some(count_lines(&rendered));
        if !file.text.is_empty() && !file.text.ends_with(['\n', '\r']) {
            // The first line of the text joins the last line of the file, which
            // changes; it is not a new line.
            change.removed = Some(1);
        }
        self.push(target, Work::Apply(Mutation::AppendBytes(bytes)), change);
        self.check(&file.path, &file.text, format!("{}{rendered}", file.text));
        Ok(())
    }

    /// `encoding_preserved` and `line_ending_preserved` for the parts of the
    /// form taken from the file.
    fn preserved_notes(&mut self, file: &TextFile) {
        let auto = self.settings.encoding == EncodingParam::Auto;
        let keep = self.settings.line_ending == LineEndingParam::Keep;
        self.notable
            .extend(preserved_text(file).into_iter().filter(|entry| {
                if entry.code == Notable::EncodingPreserved {
                    auto
                } else {
                    keep
                }
            }));
    }

    /// `encoding_changed`, `bom_changed` and `line_ending_changed` for a file
    /// rewritten in another form.
    fn change_notes(&mut self, file: &TextFile, form: &Form<'_>) {
        if form.encoding.label != file.encoding.label {
            let detail = format!("{} -> {}", file.encoding.label, form.encoding.label);
            self.note(Notable::EncodingChanged, &file.path, Some(detail));
        }
        if form.encoding.bom != file.encoding.bom {
            self.note(Notable::BomChanged, &file.path, None);
        }
        let changed = self.settings.terminator().is_some_and(|terminator| {
            file.line_ending != LineEnding::None
                && terminator_of(file.line_ending) != Some(terminator)
        });
        if changed {
            self.note(Notable::LineEndingChanged, &file.path, None);
        }
    }

    /// `overwrote_existing` for `mode: overwrite` and `mode: auto`, with the
    /// size of the replaced content, and the size notes.
    fn replaced(&mut self, path: &AbsPath, before: u64, after: u64, overwrite: bool) {
        if overwrite {
            self.note(
                Notable::OverwroteExisting,
                path,
                Some(format!("replaced {before} bytes")),
            );
        }
        self.size_notes(path, before, after);
    }

    /// Records the notes about the change of the size.
    fn size_notes(&mut self, path: &AbsPath, before: u64, after: u64) {
        if after == 0 && before > 0 {
            self.note(Notable::FileEmptied, path, None);
        } else if before >= SHRINK_MIN_BYTES
            && after < before
            && ((before - after) as f64) >= (before as f64) * self.settings.shrink_ratio
        {
            self.note(
                Notable::SizeShrunk,
                path,
                Some(format!("{before} -> {after} bytes")),
            );
        }
    }

    /// Reports whether the file already holds the bytes.
    fn same_content(&self, path: &AbsPath, size: u64, bytes: &[u8]) -> Result<bool> {
        if byte_len(bytes) != size || size > self.ctx.limits().max_file_bytes_text {
            return Ok(false);
        }
        Ok(read_bytes(self.ctx, path)? == bytes)
    }

    /// Plans the write of the bytes to the target.
    fn bytes(&mut self, target: &Target, mode: Mode, bytes: Vec<u8>) -> Result<()> {
        match target.observed.meta() {
            None => {
                self.new_file(&target.path, bytes);
                Ok(())
            }
            Some(meta) if meta.kind == FileKind::Special => self.special(&target.path, mode, bytes),
            Some(meta) => self.existing_bytes(&target.path, meta, mode, bytes),
        }
    }

    /// Plans the creation of the file with the bytes.
    fn new_file(&mut self, path: &AbsPath, bytes: Vec<u8>) {
        let target = fs_target(path, TargetAction::Create, Expect::Absent);
        let mut change = planned_change(&target);
        change.size_after = Some(Size::from_bytes(byte_len(&bytes)));
        self.push(target, new_work(bytes, self.settings.file_mode), change);
    }

    /// Plans the write of the bytes into an existing file.
    fn existing_bytes(
        &mut self,
        path: &AbsPath,
        meta: &FileMeta,
        mode: Mode,
        bytes: Vec<u8>,
    ) -> Result<()> {
        match mode {
            Mode::Append => {
                self.append_bytes(path, meta, bytes);
                Ok(())
            }
            Mode::Prepend => {
                let mut whole = bytes;
                whole.extend(read_bytes(self.ctx, path)?);
                self.replace_bytes(path, meta, whole, false)
            }
            Mode::Auto | Mode::Create | Mode::Overwrite => {
                self.replace_bytes(path, meta, bytes, true)
            }
        }
    }

    /// Plans the appending of the bytes to the file.
    fn append_bytes(&mut self, path: &AbsPath, meta: &FileMeta, bytes: Vec<u8>) {
        if bytes.is_empty() {
            self.note(Notable::Unchanged, path, None);
            return;
        }
        let target = existing_spec(path, TargetAction::Append, meta, meta.etag());
        let mut change = planned_change(&target);
        change.size_after = Some(Size::from_bytes(meta.size.saturating_add(byte_len(&bytes))));
        self.push(target, Work::Apply(Mutation::AppendBytes(bytes)), change);
    }

    /// Plans the replacement of the bytes of the file.
    fn replace_bytes(
        &mut self,
        path: &AbsPath,
        meta: &FileMeta,
        bytes: Vec<u8>,
        overwrite: bool,
    ) -> Result<()> {
        if self.same_content(path, meta.size, &bytes)? {
            self.note(Notable::Unchanged, path, None);
            return Ok(());
        }
        self.replaced(path, meta.size, byte_len(&bytes), overwrite);
        let target = existing_spec(path, TargetAction::Modify, meta, meta.etag());
        let mut change = planned_change(&target);
        change.size_after = Some(Size::from_bytes(byte_len(&bytes)));
        self.push(target, Work::Apply(Mutation::WriteBytes(bytes)), change);
        Ok(())
    }

    /// Bytes written to a device, a pipe or a socket: appended without
    /// truncation and never undoable.
    fn special(&mut self, path: &AbsPath, mode: Mode, bytes: Vec<u8>) -> Result<()> {
        if mode == Mode::Prepend {
            return Err(special_error(path, "mode: prepend"));
        }
        let target = fs_target(path, TargetAction::Append, Expect::Unchecked);
        let mut change = planned_change(&target);
        change.irreversible = Some(Irreversible::SpecialFile);
        self.note(Notable::SpecialFile, path, None);
        self.irreversible.push(IrreversibleEntry {
            path: Some(path.to_language_string()),
            raw_path: path.raw_bytes(),
            ..IrreversibleEntry::new(Irreversible::SpecialFile)
        });
        self.push(target, Work::Apply(Mutation::AppendBytes(bytes)), change);
        Ok(())
    }

    /// Plans the write of the data at the offset.
    fn data(&mut self, target: &Target, mode: Mode, bytes: Vec<u8>, offset: u64) -> Result<()> {
        if mode.adds() {
            return Err(mode_conflict(OFFSET, mode));
        }
        let end = offset.saturating_add(byte_len(&bytes));
        match target.observed.meta() {
            None => {
                let spec = fs_target(&target.path, TargetAction::Create, Expect::Absent);
                let mut change = planned_change(&spec);
                change.size_after = Some(Size::from_bytes(end));
                let staged = Staged {
                    bytes,
                    offset,
                    length: None,
                    mode: self.settings.file_mode,
                };
                self.push(spec, Work::Staged(staged), change);
                Ok(())
            }
            Some(meta) if meta.kind == FileKind::Special => {
                Err(special_error(&target.path, OFFSET))
            }
            Some(meta) => {
                let spec = existing_spec(&target.path, TargetAction::Modify, meta, meta.etag());
                let mut change = planned_change(&spec);
                change.size_after = Some(Size::from_bytes(end.max(meta.size)));
                self.push(
                    spec,
                    Work::Apply(Mutation::WriteAt { offset, bytes }),
                    change,
                );
                Ok(())
            }
        }
    }

    /// Plans the change of the length of the target.
    fn size(&mut self, target: &Target, mode: Mode, length: u64) -> Result<()> {
        if mode.adds() {
            return Err(mode_conflict(SIZE, mode));
        }
        match target.observed.meta() {
            None => {
                let spec = fs_target(&target.path, TargetAction::Create, Expect::Absent);
                let mut change = planned_change(&spec);
                change.size_after = Some(Size::from_bytes(length));
                let staged = Staged {
                    bytes: Vec::new(),
                    offset: 0,
                    length: Some(length),
                    mode: self.settings.file_mode,
                };
                self.push(spec, Work::Staged(staged), change);
                Ok(())
            }
            Some(meta) if meta.kind == FileKind::Special => Err(special_error(&target.path, SIZE)),
            Some(meta) if meta.size == length => {
                self.note(Notable::Unchanged, &target.path, None);
                Ok(())
            }
            Some(meta) => {
                self.size_notes(&target.path, meta.size, length);
                let spec = existing_spec(&target.path, TargetAction::Truncate, meta, meta.etag());
                let mut change = planned_change(&spec);
                change.size_after = Some(Size::from_bytes(length));
                self.push(spec, Work::Apply(Mutation::SetLength(length)), change);
                Ok(())
            }
        }
    }
}

/// Returns the registry path of the arguments, if there is one.
fn registry_path(args: &BoundArgs) -> Option<&str> {
    match args.value(PATH) {
        Some(Value::Path(text) | Value::Text(text))
            if registry::is_registry_path(text.as_str()) =>
        {
            Some(text.as_str())
        }
        _ => None,
    }
}

/// Plans the write of the registry value.
fn plan_registry(args: &BoundArgs, raw: &str, mut planner: Planner<'_>) -> Result<EffectPlan> {
    let registry = registry::access(planner.ctx, raw)?;
    if let Some(name) = [FROM, SIZE, OFFSET, FILES]
        .into_iter()
        .find(|name| present(args, name))
    {
        return Err(Error::new(
            ErrorCode::ParamConflict,
            format!("`{name}` cannot be used with a registry path"),
        ));
    }
    let (action, expect) = match mode_or_default(args)? {
        Mode::Create => (TargetAction::Create, Expect::Absent),
        Mode::Auto | Mode::Overwrite => (TargetAction::Modify, Expect::Unchecked),
        other => {
            return Err(Error::new(
                ErrorCode::InvalidValue,
                format!(
                    "`mode: {}` is not available for registry values: use `create` or `overwrite`",
                    other.as_str()
                ),
            ));
        }
    };
    let target = TargetSpec {
        path: TargetPath::Provider(registry.address(raw, RegistryKind::Value)?.key),
        action,
        expect,
        size_hint: None,
    };
    let value = registry_value(args, planner.ctx)?;
    let change = planned_change(&target);
    planner.push(target, Work::Apply(Mutation::ProviderSet(value)), change);
    Ok(planner.finish())
}

/// Builds the registry value from the arguments.
fn registry_value(args: &BoundArgs, ctx: &ExecCtx) -> Result<ProviderValue> {
    let kind = choice(args, VALUE_TYPE, &VALUE_TYPES)?.unwrap_or("string");
    if kind == "binary" {
        return match args.value(DATA) {
            Some(Value::Bytes(bytes)) => Ok(ProviderValue::Binary {
                raw_type: REG_BINARY,
                bytes: bytes.as_slice().to_vec(),
            }),
            _ => Err(Error::new(
                ErrorCode::MissingParam,
                "a `binary` registry value needs `data`: give its bytes",
            )),
        };
    }
    if present(args, DATA) {
        return Err(Error::new(
            ErrorCode::ParamConflict,
            format!("`data` is written only to `binary` registry values, not `{kind}`: use `text`"),
        ));
    }
    let text = text_value(args, ctx)?;
    match kind {
        "dword" => registry_number(&text).and_then(|number| {
            u32::try_from(number)
                .map(ProviderValue::U32)
                .map_err(|_| number_error(&text))
        }),
        "qword" => registry_number(&text).map(ProviderValue::U64),
        "multi_string" => Ok(ProviderValue::TextList(
            text.lines().map(str::to_owned).collect(),
        )),
        "expand_string" => Ok(ProviderValue::ExpandableText(text)),
        _ => Ok(ProviderValue::Text(text)),
    }
}

/// Parses the number of a registry value.
fn registry_number(text: &str) -> Result<u64> {
    let trimmed = text.trim();
    let parsed = match HEX_PREFIXES
        .into_iter()
        .find_map(|prefix| trimmed.strip_prefix(prefix))
    {
        Some(hex) => u64::from_str_radix(hex, HEX_RADIX),
        None => trimmed.parse(),
    };
    parsed.map_err(|_| number_error(text))
}

/// Builds the error of a number that cannot be parsed.
fn number_error(text: &str) -> Error {
    Error::new(
        ErrorCode::InvalidValue,
        format!("`{text}` is not a number for this registry value: write a decimal or 0x hexadecimal number"),
    )
    .with_found(text)
}

#[cfg(test)]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
