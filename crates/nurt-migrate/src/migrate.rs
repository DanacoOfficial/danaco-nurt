// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-migrate::migrate
// Responsibility:   Translation of a whole script, statement by statement.
// Dependencies:     nurt_contracts, nurt_correct
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Translation of a whole script, statement by statement.

use nurt_contracts::ast::{AstDocument, Program, Statement};
use nurt_contracts::error::{Error, ErrorCode};
use nurt_contracts::report::CorrectionClass;
use nurt_correct::bash::{FunctionSignature, ScriptParam, rewrite_positionals};

use crate::language::ScriptLanguage;
use crate::output::{self, Block};
use crate::report::{Item, MigrationReport, Reason, Status};
use crate::segment::{self, Join, Part, Position, Segment, SegmentKind};
use crate::translate::{LetBinding, TableTranslator, TranslateRequest, Translation, Translator};

/// Assumption added to a statement that follows `;`.
const SEQUENCE_ASSUMPTION: &str = "the script stops on the first error; the shell runs a statement after `;` even when the previous one fails";

/// Script name written in the header of the program file when the options name none.
const DEFAULT_SCRIPT_STEM: &str = "script";

/// Options of a migration.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct MigrateOptions {
    /// Script path written in the header of the program file and in the
    /// report. Without a path the header names `script.sh` or `script.ps1`.
    pub script: Option<String>,
}

impl MigrateOptions {
    /// Creates options without a script path.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the script path written in the header and in the report.
    #[must_use]
    pub fn with_script(mut self, path: impl Into<String>) -> Self {
        self.script = Some(path.into());
        self
    }
}

/// Result of a migration: the program file and the report.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Migration {
    /// Content of the `.nurt` file.
    pub nurt: String,
    /// Report of the statements.
    pub report: MigrationReport,
}

/// Translates a bash, PowerShell or batch script into a program file with the
/// embedded habit tables.
///
/// Equivalent to [`migrate_with`] with a [`TableTranslator`] that uses the
/// embedded tables.
///
/// # Errors
///
/// Returns `E_INTERNAL` when the grammar of the language cannot be loaded.
///
/// # Examples
///
/// ```
/// use nurt_migrate::{MigrateOptions, ScriptLanguage, Status, migrate};
///
/// let options = MigrateOptions::new().with_script("/srv/clean.sh");
/// let migration = migrate("rm -rf /srv/app/build\n", ScriptLanguage::Bash, &options)?;
/// assert_eq!(migration.report.items[0].status, Status::Translated);
/// assert_eq!(migration.report.items[0].rules[0], "B01");
/// assert!(migration.nurt.contains("\nremove \"/srv/app/build\"\n"));
/// # Ok::<(), nurt_contracts::error::Error>(())
/// ```
///
/// The migration of a script returns the script and the report of its statements.
pub fn migrate(
    source: &str,
    language: ScriptLanguage,
    options: &MigrateOptions,
) -> Result<Migration, Error> {
    migrate_with(source, language, options, &TableTranslator::new())
}

/// Translates a bash or PowerShell script into a program file with the given
/// translator.
///
/// Each statement is translated by `translator` in script order. A list
/// joined with `&&` or `;` that the translator rejects with `E_ONE_EFFECT`
/// is translated part by part into consecutive pipelines. Loops, conditions,
/// definitions, blocks and dynamic evaluation are reported as impossible. A
/// syntax error affects only the statement that contains it. The result is
/// deterministic for a deterministic translator.
///
/// # Errors
///
/// Returns `E_INTERNAL` when the grammar of the language cannot be loaded.
///
/// # Examples
///
/// ```
/// use nurt_contracts::ast::AstDocument;
/// use nurt_contracts::error::{Error, ErrorCode};
/// use nurt_migrate::{
///     MigrateOptions, ScriptLanguage, Status, TranslateRequest, Translation, Translator,
///     migrate_with,
/// };
///
/// struct Untranslated;
///
/// impl Translator for Untranslated {
///     fn translate(&self, _: &TranslateRequest<'_>) -> Result<Translation, Error> {
///         Err(Error::new(ErrorCode::Uncorrectable, "no translation rule"))
///     }
///     fn print(&self, _: &AstDocument) -> String {
///         "run [\"bash\", \"/srv/a.sh\"]".to_owned()
///     }
///     fn check(&self, _: &str) -> Result<(), Error> {
///         Ok(())
///     }
/// }
///
/// let options = MigrateOptions::new().with_script("/srv/a.sh");
/// let migration = migrate_with("for f in *; do echo $f; done\n", ScriptLanguage::Bash, &options, &Untranslated)?;
/// assert_eq!(migration.report.items[0].status, Status::Impossible);
/// assert!(migration.nurt.contains("# untranslated: E_UNCORRECTABLE: for f in *"));
/// # Ok::<(), Error>(())
/// ```
///
/// The language of the script selects the segmentation and the habit table.
pub fn migrate_with(
    source: &str,
    language: ScriptLanguage,
    options: &MigrateOptions,
    translator: &dyn Translator,
) -> Result<Migration, Error> {
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let normalized = source.replace("\r\n", "\n");
    // The positional parameters of a bash script become the names of its
    // `params`; the rewritten text is what the statements are read from.
    let (normalized, params) = match language {
        ScriptLanguage::Bash => {
            let rewritten = rewrite_positionals(&normalized);
            (rewritten.text, rewritten.params)
        }
        ScriptLanguage::PowerShell | ScriptLanguage::Cmd => (normalized, Vec::new()),
    };
    let segments = segment::segment(&normalized, language)?;
    let script = options.script.clone().unwrap_or_else(|| {
        let extension = match language {
            ScriptLanguage::Bash => "sh",
            ScriptLanguage::PowerShell => "ps1",
            ScriptLanguage::Cmd => "bat",
        };
        format!("{DEFAULT_SCRIPT_STEM}.{extension}")
    });
    let mut session = Session {
        source: &normalized,
        language,
        translator,
        lets: Vec::new(),
        functions: Vec::new(),
        let_statements: Vec::new(),
        report: MigrationReport::new(language, &script),
        blocks: Vec::new(),
        directories: Vec::new(),
    };
    session.declare_params(&params);
    for segment in &segments {
        session.segment(segment);
    }
    Ok(session.finish())
}

struct Session<'a> {
    source: &'a str,
    language: ScriptLanguage,
    translator: &'a dyn Translator,
    lets: Vec<LetBinding>,
    functions: Vec<FunctionSignature>,
    let_statements: Vec<String>,
    report: MigrationReport,
    blocks: Vec<Block>,
    directories: Vec<String>,
}

/// Statement or part of a statement being translated.
struct Unit<'p> {
    start: Position,
    end_line: u32,
    text: &'p str,
    part: Option<&'p Part>,
    or_list: bool,
}

impl Session<'_> {
    /// Declares the parameters found in the script as the `params` block that
    /// starts the program.
    fn declare_params(&mut self, params: &[ScriptParam]) {
        if params.is_empty() {
            return;
        }
        let mut text = String::from("params {");
        for param in params {
            text.push_str("\n    ");
            text.push_str(&param.declaration());
        }
        text.push_str("\n}");
        let names: Vec<&str> = params.iter().map(|param| param.name.as_str()).collect();
        let source = format!("positional parameters: {}", names.join(", "));
        let notes: Vec<String> = params
            .iter()
            .filter_map(|param| param.note.clone())
            .collect();
        let status = if notes.is_empty() {
            Status::Translated
        } else {
            Status::Assumption
        };
        let mut item = Item::new(1, 1, &source, status);
        item.rules.push("B42".to_owned());
        item.assumptions = notes;
        item.output = Some(text.clone());
        self.blocks.push(Block {
            start_line: 1,
            end_line: 1,
            lines: output::item_lines(&item),
        });
        self.report.items.push(item);
        self.let_statements.push(text);
        for param in params {
            self.lets.push(LetBinding {
                variable: param.name.clone(),
                name: param.name.clone(),
                record: None,
            });
        }
    }

    /// Handles one segment of the script and records its outcome in the report.
    fn segment(&mut self, segment: &Segment) {
        let text = segment.text(self.source);
        let unit = Unit {
            start: segment.start,
            end_line: segment.end_line,
            text,
            part: None,
            or_list: false,
        };
        match &segment.kind {
            SegmentKind::Comment(lines) => self.blocks.push(Block {
                start_line: segment.start.line,
                end_line: segment.end_line,
                lines: lines.clone(),
            }),
            SegmentKind::Construct(reason) => {
                let mut item =
                    Item::new(unit.start.line, unit.start.column, text, Status::Impossible);
                item.code = Some(ErrorCode::Uncorrectable);
                item.reason = Some(*reason);
                item.problem = Some(construct_problem(*reason).to_owned());
                self.push(&unit, item);
            }
            SegmentKind::Invalid(at) => {
                let mut item = Item::new(unit.start.line, unit.start.column, text, Status::Error);
                item.code = Some(ErrorCode::Syntax);
                item.reason = Some(Reason::Syntax);
                item.problem = Some(format!(
                    "the script has a syntax error at {}:{}; correct the script and migrate it again",
                    at.line, at.column
                ));
                self.push(&unit, item);
            }
            SegmentKind::Statement(statement) => self.statement(segment, statement, unit),
        }
    }

    /// Translates one statement, as a whole or part by part when it consists of several commands.
    fn statement(&mut self, segment: &Segment, statement: &segment::Statement, unit: Unit<'_>) {
        let or_list = statement.joins.contains(&Join::Or);
        let [part] = statement.parts.as_slice() else {
            let outcome = self.translate(unit.text);
            match outcome {
                Ok(translation) => {
                    let extra = sequence_assumption(statement, &translation.tree);
                    self.accept(&unit, translation, extra);
                }
                Err(error) if error.code() == ErrorCode::OneEffect && !or_list => {
                    self.parts(segment, statement);
                }
                Err(error) => self.reject(&Unit { or_list, ..unit }, &error),
            }
            return;
        };
        let unit = Unit {
            part: Some(part),
            ..unit
        };
        match self.translate(unit.text) {
            Ok(translation) => self.accept(&unit, translation, Vec::new()),
            Err(error) => self.reject(&unit, &error),
        }
    }

    /// Translates the parts of a list into consecutive statements.
    fn parts(&mut self, segment: &Segment, statement: &segment::Statement) {
        let source = self.source;
        for (index, part) in statement.parts.iter().enumerate() {
            let after_sequence = index
                .checked_sub(1)
                .and_then(|previous| statement.joins.get(previous))
                .is_some_and(|join| *join == Join::Sequence);
            let unit = Unit {
                start: part.start,
                end_line: segment.end_line,
                text: part.text(source),
                part: Some(part),
                or_list: false,
            };
            let extra = if after_sequence {
                vec![SEQUENCE_ASSUMPTION.to_owned()]
            } else {
                Vec::new()
            };
            match self.translate(unit.text) {
                Ok(translation) => self.accept(&unit, translation, extra),
                Err(error) => self.reject(&unit, &error),
            }
        }
    }

    /// Translates the statement text with the translator, passing the known variables and functions.
    fn translate(&self, statement: &str) -> Result<Translation, Error> {
        self.translator.translate(&TranslateRequest {
            language: self.language,
            statement,
            lets: &self.lets,
            functions: &self.functions,
        })
    }

    /// Adds the translated statement to the output script and to the report with the extra assumptions.
    fn accept(&mut self, unit: &Unit<'_>, translation: Translation, extra: Vec<String>) {
        let output = self.translator.print(&translation.tree);
        let mut script = self.let_statements.join("\n");
        if !script.is_empty() {
            script.push('\n');
        }
        script.push_str(&output);
        // A statement that only sets the strict mode of the shell translates
        // to no program; there is nothing to parse, and an empty program is
        // not a valid one.
        let nothing_to_check = translation.tree.program.statements.is_empty();
        if let (false, Err(error)) = (nothing_to_check, self.translator.check(&script)) {
            let mut item = error_item(unit, Status::Error, &error);
            item.reason = Some(Reason::Translation);
            item.output = Some(output);
            self.push(unit, item);
            return;
        }
        let probable = translation
            .rules
            .iter()
            .any(|correction| correction.class == CorrectionClass::Probable);
        let mut assumptions = translation.assumptions;
        assumptions.extend(extra);
        let status = if probable || !assumptions.is_empty() {
            Status::Assumption
        } else {
            Status::Translated
        };
        let mut item = Item::new(unit.start.line, unit.start.column, unit.text, status);
        for correction in &translation.rules {
            if !item.rules.contains(&correction.rule) {
                item.rules.push(correction.rule.clone());
            }
        }
        item.assumptions = assumptions;
        item.output = Some(output);
        self.record_lets(unit, &translation.tree, &translation.records);
        self.record_functions(&translation.tree);
        self.record_params(&translation.tree);
        self.push(unit, item);
    }

    /// Remembers the parameters a statement declares (the options of
    /// `getopts`), so that the statements after it read them as names.
    fn record_params(&mut self, tree: &AstDocument) {
        for statement in &tree.program.statements {
            let Statement::Params(params) = statement else {
                continue;
            };
            let single = AstDocument::new(Program {
                statements: vec![statement.clone()],
            });
            self.let_statements.push(self.translator.print(&single));
            for param in &params.params {
                self.lets.push(LetBinding {
                    variable: param.name.clone(),
                    name: param.name.clone(),
                    record: None,
                });
            }
        }
    }

    /// Remembers the functions a statement defines, so that a later call of
    /// one is translated as a call.
    fn record_functions(&mut self, tree: &AstDocument) {
        for statement in &tree.program.statements {
            if let Statement::Define(define) = statement {
                self.functions.retain(|known| known.name != define.name);
                self.functions.push(FunctionSignature {
                    name: define.name.clone(),
                    params: define.params.len(),
                });
            }
        }
    }

    /// Records the variables that the statement assigns for the later statements.
    fn record_lets(
        &mut self,
        unit: &Unit<'_>,
        tree: &AstDocument,
        records: &[(String, Option<String>)],
    ) {
        let mut last = None;
        for statement in &tree.program.statements {
            if let Statement::Let(binding) = statement {
                let single = AstDocument::new(Program {
                    statements: vec![statement.clone()],
                });
                self.let_statements.push(self.translator.print(&single));
                last = Some(binding.name.clone());
            }
        }
        let variable = unit.part.and_then(|part| part.variable.clone());
        if let (Some(variable), Some(name)) = (variable, last) {
            self.lets.retain(|existing| existing.variable != variable);
            let record = records
                .iter()
                .rev()
                .find(|(bound, _)| *bound == name)
                .and_then(|(_, record)| record.clone());
            self.lets.push(LetBinding {
                variable,
                name,
                record,
            });
        }
    }

    /// Records the statement that cannot be translated, with the reason derived from the error.
    fn reject(&mut self, unit: &Unit<'_>, error: &Error) {
        let directory = unit.part.and_then(|part| part.directory.clone());
        let here_document = unit.part.is_some_and(|part| part.here_document);
        let reason = if unit.or_list {
            Reason::OrList
        } else if directory.is_some() || error.code() == ErrorCode::PathRelative {
            Reason::CurrentDirectory
        } else if here_document {
            Reason::HereDocument
        } else {
            Reason::Rule
        };
        if let Some(directory) = directory {
            self.directories.push(directory);
        }
        let mut item = error_item(unit, Status::Impossible, error);
        item.reason = Some(reason);
        self.push(unit, item);
    }

    /// Appends the item to the report and its lines to the output blocks.
    fn push(&mut self, unit: &Unit<'_>, item: Item) {
        self.blocks.push(Block {
            start_line: unit.start.line,
            end_line: unit.end_line,
            lines: output::item_lines(&item),
        });
        self.report.items.push(item);
    }

    /// Completes the migration and returns it.
    fn finish(mut self) -> Migration {
        let untranslated = self
            .report
            .items
            .iter()
            .any(|item| !item.status.is_translated());
        if untranslated {
            self.report.untranslated = Some(untranslated_places(&self.report.items));
        }
        self.report.base = proposed_base(&self.directories);
        let nurt = output::render(&self.report, &self.blocks);
        Migration {
            nurt,
            report: self.report,
        }
    }
}

/// The assumption of a list joined with `;` that the translator turned into
/// several pipelines: the script stops where the shell would continue.
fn sequence_assumption(statement: &segment::Statement, tree: &AstDocument) -> Vec<String> {
    let pipelines = tree
        .program
        .statements
        .iter()
        .filter(|statement| matches!(statement, Statement::Pipeline(_)))
        .count();
    if pipelines > 1 && statement.joins.contains(&Join::Sequence) {
        vec![SEQUENCE_ASSUMPTION.to_owned()]
    } else {
        Vec::new()
    }
}

/// Builds the report item of a statement from the error, with the fix and the candidate programs.
fn error_item(unit: &Unit<'_>, status: Status, error: &Error) -> Item {
    let data = error.data();
    let mut item = Item::new(unit.start.line, unit.start.column, unit.text, status);
    item.code = Some(data.code);
    item.problem = Some(problem_text(&data.message, data.problem.as_deref()));
    let candidates = data.candidates.iter().map(|candidate| &candidate.program);
    for program in data.fix.iter().chain(candidates) {
        if !item.fix.contains(program) {
            item.fix.push(program.clone());
        }
    }
    item
}

/// Problem of a rejected statement: a problem written as a sentence, or the
/// error message followed by the problem identifier, such as
/// `privilege_elevation`.
fn problem_text(message: &str, problem: Option<&str>) -> String {
    match problem {
        Some(key) if is_identifier(key) => format!("{message} ({key})"),
        Some(text) => text.to_owned(),
        None => message.to_owned(),
    }
}

/// Reports whether the text consists of lower case letters, digits and underscores.
fn is_identifier(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
}

/// Returns the text of the problem for a construct that has no equivalent.
fn construct_problem(reason: Reason) -> &'static str {
    match reason {
        Reason::Loop => {
            "loops have no equivalent; a pattern or a pipeline over records replaces a loop"
        }
        Reason::Condition => {
            "conditional statements have no equivalent; assert checks a precondition"
        }
        Reason::Function => "definitions of functions and types have no equivalent",
        Reason::Block => "command groups and block statements have no equivalent",
        Reason::Eval => "evaluation of text as code has no equivalent",
        Reason::Source => {
            "loading a script into the current shell has no equivalent; run executes a script"
        }
        Reason::Parameters => "script parameters have no equivalent",
        Reason::Control => "flow control statements have no equivalent",
        Reason::OrList
        | Reason::HereDocument
        | Reason::CurrentDirectory
        | Reason::Rule
        | Reason::Syntax
        | Reason::Translation => "the statement has no equivalent",
    }
}

/// The places of the statements that were not translated: `line 7` or
/// `lines 7, 12`, in script order.
fn untranslated_places(items: &[Item]) -> String {
    let mut lines: Vec<u32> = items
        .iter()
        .filter(|item| !item.status.is_translated())
        .map(|item| item.line)
        .collect();
    lines.dedup();
    let numbers: Vec<String> = lines.iter().map(u32::to_string).collect();
    let noun = if numbers.len() == 1 { "line" } else { "lines" };
    format!("{noun} {}", numbers.join(", "))
}

/// The only absolute target of the untranslated directory changes; none
/// when a target is relative or the targets differ.
fn proposed_base(directories: &[String]) -> Option<String> {
    let (first, rest) = directories.split_first()?;
    let unique = rest.iter().all(|directory| directory == first);
    (unique && is_absolute(first)).then(|| first.clone())
}

/// Absolute path on any system: `/a`, `//server/share`, `\\server\share`,
/// `C:/a` or `C:\a`.
fn is_absolute(path: &str) -> bool {
    let bytes = path.as_bytes();
    match bytes {
        [b'/', ..] | [b'\\', b'\\', ..] => true,
        [drive, b':', b'/' | b'\\', ..] => drive.is_ascii_alphabetic(),
        _ => false,
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
