// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-correct::lexical::front
// Responsibility:   Front part of correction: from program text to a surface tree.
// Dependencies:     nurt_contracts, nurt_syntax
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Front part of correction: from program text to a surface tree.
//!
//! [`front`] runs the following steps in this order and stops at the first
//! that yields a tree:
//!
//! 1. Strict parse of the text as written. A program that parses strictly
//!    gets no correction, unless a statement of it is a habit of another
//!    shell: its first word is a habit word that is not a Nurt command and
//!    it shows notation that exists only in that shell (`rm -rf /srv/x`,
//!    `curl -s https://example.com`). Such a program continues with step 3,
//!    because the strict parser reads the flags and the URL as expressions.
//! 2. Character normalization: Unicode spaces and zero-width characters
//!    outside literals (`L17`).
//! 3. Habits of other shells: a statement that does not parse strictly and
//!    is a bash or PowerShell command is replaced by its translation, with
//!    the corrections of the translation rules.
//! 4. Another syntax variant (`L20`, only with `syntax.tolerant`): a
//!    statement that parses strictly neither as written nor after the token
//!    rules, but parses strictly in other variants with one tree, is written
//!    in the configured variant. Readings with different trees give
//!    `E_AMBIGUOUS`.
//! 5. Token rules `L03`, `L04`, `L07`, `L13`, `L16` and `L21`.
//! 6. Parse with the repair policy of the rules `L10`, `L11`, `L12`, `L13`,
//!    `L14`, `L15`, `L08`, `L09`: a strict parse first, then at most three
//!    repairs per statement; other repaired readings become alternatives.
//! 7. Tree rules `L14` (a command name after the arguments of a stage) and
//!    `L18` (positional arguments after named ones).
//!
//! Every correction has its position in the text as written, and the list
//! is sorted by position and numbered `C1`, `C2`, …. The rules that need
//! the type of an argument place (`L01`, `L02`, `L05`, `L06`, `L19`, `L22`,
//! `L23`, `L24`) run during binding.

use std::ops::Range;

use nurt_contracts::ast::{AstDocument, Expr, Head, Span, Statement};
use nurt_contracts::config::{CorrectionConfig, SyntaxConfig};
use nurt_contracts::error::{At, Candidate, Error, ErrorCode, Stage};
use nurt_contracts::report::TextPosition;
use nurt_syntax::parse::{
    ParseOptions, Repaired, Variant, parse, parse_keeping_escapes, parse_tolerant,
    parse_tolerant_keeping_escapes,
};
use nurt_syntax::print::try_print;

use super::locate::{Locator, offset_of};
use super::repairs::LexicalRepairs;
use super::rules::{Rule, number_corrections};
use super::scan::{Piece, PieceKind, scan};
use super::tokens::{TokenContext, prepares_literals, rewrite, rewrite_located};
use super::tree::{TreeChange, TreeRule, reorder_arguments, split_missing_pipes};
use super::{ArgumentShape, CatalogView};
use crate::bash::{self, Assumption, TranslateContext};
use crate::distance::NameKind;
use crate::normalize::{Edit, Normalized, PositionMap, apply_edits, normalize};
use crate::powershell;
use crate::record::{Correction, CorrectionKind};
use crate::tables::Tables;

/// Maximum number of alternatives of a result.
pub const MAX_ALTERNATIVES: usize = 3;

/// Every syntax variant, in the order in which other readings are tried.
const VARIANTS: [Variant; 3] = [Variant::A, Variant::B, Variant::C];

/// Operators after which a line break continues the statement.
const CONTINUING: [&str; 6] = ["|>", "|", "->", "|->", ",", "="];

/// Result of the front part of correction.
#[derive(Debug, Clone, PartialEq)]
pub struct Front {
    /// Surface tree of the corrected program. Its spans refer to
    /// [`Front::source`]; arguments moved by `L18` and stages split by `L14`
    /// keep the spans they were written with.
    pub document: AstDocument,
    /// Corrections in the order of their position in the text as written,
    /// numbered `C1`, `C2`, …; empty for a program that parses strictly.
    pub corrections: Vec<Correction>,
    /// Other readings with different trees, the likeliest first; at most
    /// [`MAX_ALTERNATIVES`]. Alternatives have no alternatives of their own.
    pub alternatives: Vec<Front>,
    /// Assumptions of the translation of habits of other shells.
    pub assumptions: Vec<Assumption>,
    /// The text after character normalization.
    pub normalized: String,
    /// The text the tree was parsed from.
    pub source: String,
    /// Map from byte offsets of [`Front::source`] to the text as written.
    pub positions: PositionMap,
}

impl Front {
    /// Builds the strict result of the document.
    fn strict(text: &str, document: AstDocument) -> Self {
        Self {
            document,
            corrections: Vec::new(),
            alternatives: Vec::new(),
            assumptions: Vec::new(),
            normalized: text.to_owned(),
            source: text.to_owned(),
            positions: PositionMap::identity(text.len()),
        }
    }

    /// Position in `written`, the text as written, of the position `at` of
    /// [`Front::source`]; the binder positions its corrections and errors in
    /// the source, which earlier corrections may have changed.
    #[must_use]
    pub fn written_position(&self, written: &str, at: TextPosition) -> TextPosition {
        let start = offset_of(&self.source, at.line, at.column);
        let chars = usize::try_from(at.length.unwrap_or(0)).unwrap_or(usize::MAX);
        let end = start
            + self
                .source
                .get(start..)
                .unwrap_or_default()
                .chars()
                .take(chars)
                .map(char::len_utf8)
                .sum::<usize>();
        let mut mapped = Locator::new(written, self.positions.clone()).at(start..end);
        if at.length.is_none() {
            mapped.length = None;
        }
        mapped
    }
}

/// Reads a program text with the lexical correction rules.
///
/// The steps and their order are described in the [module](self)
/// documentation. With `correction.enabled = false` the function is a strict
/// parse. With `syntax.tolerant = false` rule `L20` does not apply.
///
/// # Errors
///
/// Returns the error of the strict parse of the text as written (`E_SYNTAX`,
/// `E_LEXICAL`, `E_ESCAPE`, with ready fixes where the parser has them) when
/// correction is disabled or no reading yields a tree; `E_AMBIGUOUS` with
/// candidates when a statement reads differently in two other variants; and
/// the error of the translation of a habit of another shell, such as
/// `E_ONE_EFFECT`.
///
/// # Examples
///
/// ```
/// use nurt_contracts::config::{CorrectionConfig, SyntaxConfig};
/// use nurt_correct::lexical::{ArgumentShape, CatalogView, front};
/// use nurt_correct::tables::load_embedded;
///
/// struct Commands;
///
/// impl CatalogView for Commands {
///     fn is_command(&self, name: &str) -> bool {
///         ["find", "search"].contains(&name)
///     }
///     fn command_names(&self) -> &[&str] {
///         &["find", "search"]
///     }
///     fn is_mutating(&self, _: &str) -> bool {
///         false
///     }
///     fn can_take_argument(&self, _: &str, _: usize, _: ArgumentShape) -> bool {
///         false
///     }
/// }
///
/// let tables = load_embedded()?;
/// let syntax = SyntaxConfig::default();
/// let correction = CorrectionConfig::default();
/// let result = front("Find /srv/app | search /x/", &syntax, &correction, &tables, &Commands)?;
/// let rules: Vec<String> = result.corrections.iter().map(|c| c.rule.to_string()).collect();
/// assert_eq!(rules, ["L03", "L21", "L13"]);
/// assert_eq!(result.source, "find \"/srv/app\" |> search /x/");
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
/// The example shows the use of `front`.
pub fn front(
    text: &str,
    syntax: &SyntaxConfig,
    correction: &CorrectionConfig,
    tables: &Tables,
    catalog: &dyn CatalogView,
) -> Result<Front, Error> {
    read(text, syntax, correction, tables, catalog, None, false)
}

/// Reads a program text like [`front`], for the binder.
///
/// The translation of a habit of another shell takes the directory from the
/// call parameter `base` where the habit gives none, for example the working
/// directory of `timeout 60 make test`, and offers it in the fixes of its
/// errors. A text with escapes that the language does not have (`"\d+"`)
/// does not end the reading with `E_ESCAPE`: the tree keeps the characters of
/// the text and the binder reads it according to its place (`L24`), see
/// [`paths::reinterpret_escapes`](super::paths::reinterpret_escapes).
///
/// # Errors
///
/// As [`front`], except `E_ESCAPE` for a text that the program reads with no
/// other repair.
pub fn front_for_binding(
    text: &str,
    syntax: &SyntaxConfig,
    correction: &CorrectionConfig,
    tables: &Tables,
    catalog: &dyn CatalogView,
    base: Option<&str>,
) -> Result<Front, Error> {
    read(text, syntax, correction, tables, catalog, base, true)
}

/// Reads a program text and reads the corrected program again until it needs
/// no correction.
///
/// A correction can produce a text that is itself read differently: the
/// stray bracket of `if]` hides the shell keyword `if`, which the first
/// reading does not treat as a habit of another shell. The corrected program
/// is read once more, so that its reading is the reading of the same text
/// written directly: an error of that reading is the error of the program,
/// and its further corrections follow the first ones, without a position in
/// the text as written.
fn read(
    text: &str,
    syntax: &SyntaxConfig,
    correction: &CorrectionConfig,
    tables: &Tables,
    catalog: &dyn CatalogView,
    base: Option<&str>,
    keep_escapes: bool,
) -> Result<Front, Error> {
    let first = read_once(
        text,
        syntax,
        correction,
        tables,
        catalog,
        base,
        keep_escapes,
    )?;
    if first.corrections.is_empty() || first.source == text {
        return Ok(first);
    }
    let again = read_once(
        &first.source,
        syntax,
        correction,
        tables,
        catalog,
        base,
        keep_escapes,
    )?;
    if again.corrections.is_empty() {
        return Ok(first);
    }
    let mut corrections = first.corrections;
    let numbered = corrections.len();
    corrections.extend(
        again
            .corrections
            .into_iter()
            .enumerate()
            .map(|(index, mut later)| {
                later.at = None;
                later.id = format!("C{}", numbered + index + 1);
                later
            }),
    );
    let mut assumptions = first.assumptions;
    assumptions.extend(again.assumptions);
    Ok(Front {
        document: again.document,
        corrections,
        alternatives: first.alternatives,
        assumptions,
        normalized: first.normalized,
        source: again.source,
        positions: first.positions.then(&again.positions),
    })
}

/// Reads a program text once; see [`read`].
fn read_once(
    text: &str,
    syntax: &SyntaxConfig,
    correction: &CorrectionConfig,
    tables: &Tables,
    catalog: &dyn CatalogView,
    base: Option<&str>,
    keep_escapes: bool,
) -> Result<Front, Error> {
    let variant = syntax.variant;
    let options = ParseOptions::default();
    let is_habit = |word: &str| tables.habits().any(|habit| habit == word);
    let context = TokenContext {
        variant,
        catalog,
        is_habit: &is_habit,
        units: Some(tables),
    };
    let keep_escapes = keep_escapes && correction.enabled;
    let read_strict = if keep_escapes {
        parse_keeping_escapes
    } else {
        parse
    };
    let strict = match read_strict(text, variant, &options) {
        Ok(document)
            if !correction.enabled
                || !(has_habit_statement(text, &context, tables)
                    || prepares_literals(text, &context)) =>
        {
            return Ok(Front::strict(text, document));
        }
        Err(error) if !correction.enabled => return Err(error.into()),
        strict => strict,
    };
    let mut work = Work::new(text, normalize(text));
    work.translate_habits(&context, tables, base)?;
    if strict.is_ok() && work.text == work.normalized && !prepares_literals(&work.text, &context) {
        return strict
            .map(|document| Front::strict(text, document))
            .map_err(Into::into);
    }
    if syntax.tolerant {
        work.other_variants(&context)?;
    }
    work.rewrite(&context);
    let policy = LexicalRepairs::new(variant, catalog, &is_habit);
    let read_tolerant = if keep_escapes {
        parse_tolerant_keeping_escapes
    } else {
        parse_tolerant
    };
    let Ok(repaired) = read_tolerant(&work.text, variant, &options, &policy) else {
        return strict
            .map(|document| Front::strict(text, document))
            .map_err(Into::into);
    };
    Ok(work.finish(repaired, variant, catalog))
}

/// State of the text between the steps of [`front`].
struct Work<'a> {
    original: &'a str,
    normalized: String,
    text: String,
    map: PositionMap,
    corrections: Vec<Correction>,
    assumptions: Vec<Assumption>,
}

/// Result of the translation of one statement.
struct Habit {
    tree: AstDocument,
    rules: Vec<Correction>,
    assumptions: Vec<Assumption>,
}

impl<'a> Work<'a> {
    /// Creates the repair state for the original and the normalized text.
    fn new(original: &'a str, normalized: Normalized) -> Self {
        Self {
            original,
            text: normalized.text.clone(),
            normalized: normalized.text,
            map: normalized.positions,
            corrections: normalized.corrections,
            assumptions: Vec::new(),
        }
    }

    /// Returns the locator of the original text.
    fn locator(&self) -> Locator<'a> {
        Locator::new(self.original, self.map.clone())
    }

    /// Applies the edits to the text.
    fn edit(&mut self, edits: &[Edit]) {
        if edits.is_empty() {
            return;
        }
        let (text, map) = apply_edits(&self.text, edits);
        self.map = self.map.then(&map);
        self.text = text;
    }

    /// Rewrites the text for the context of the token.
    fn rewrite(&mut self, context: &TokenContext<'_>) {
        let locator = self.locator();
        let (text, corrections, map) = rewrite_located(&self.text, context, &locator);
        self.corrections.extend(corrections);
        self.map = self.map.then(&map);
        self.text = text;
    }

    /// Step 3: statements written as habits of other shells; a statement
    /// that the token rules make valid is not a habit, unless it starts with
    /// a word that is both a habit and a command and shows a shell feature
    /// (`sort -u /a/b`).
    fn translate_habits(
        &mut self,
        context: &TokenContext<'_>,
        tables: &Tables,
        base: Option<&str>,
    ) -> Result<(), Error> {
        let variant = context.variant;
        let locator = self.locator();
        let mut edits = Vec::new();
        for range in with_variable_uses(&self.text, statements(&self.text)) {
            let statement = self.text.get(range.clone()).unwrap_or_default();
            let kind = habit_statement(statement, context, tables);
            if parses(statement, variant) && kind.is_none() {
                continue;
            }
            if parses(&rewrite(statement, context).text, variant) && kind.is_none() {
                continue;
            }
            if kind == Some(HabitKind::Program) {
                if let Some(stage) = program_stage(&self.text, &range, variant, base)? {
                    let written = self.text.get(stage.range.clone()).unwrap_or_default();
                    let offset = stage.range.start;
                    self.corrections.extend(
                        stage
                            .habit
                            .rules
                            .into_iter()
                            .map(|correction| relocate(correction, written, offset, &locator)),
                    );
                    self.assumptions.extend(stage.habit.assumptions);
                    edits.push(Edit::new(stage.range, stage.printed));
                }
                continue;
            }
            let by_word = kind == Some(HabitKind::Word);
            let Some(habit) = translate_statement(statement, by_word, base, context.catalog)?
            else {
                continue;
            };
            let Ok(printed) = try_print(&habit.tree, variant) else {
                continue;
            };
            self.corrections.extend(
                habit
                    .rules
                    .into_iter()
                    .map(|correction| relocate(correction, statement, range.start, &locator)),
            );
            self.assumptions.extend(habit.assumptions);
            edits.push(Edit::new(range, printed.trim_end()));
        }
        self.edit(&edits);
        Ok(())
    }

    /// Step 4: statements written in another syntax variant (`L20`).
    fn other_variants(&mut self, context: &TokenContext<'_>) -> Result<(), Error> {
        let variant = context.variant;
        let locator = self.locator();
        let mut edits = Vec::new();
        for range in statements(&self.text) {
            let owned = self.text.get(range.clone()).unwrap_or_default().to_owned();
            let statement = owned.as_str();
            if parses(statement, variant) || parses(&rewrite(statement, context).text, variant) {
                continue;
            }
            match other_readings(statement, variant, context.catalog).as_slice() {
                [] => self.other_variant_stages(&range, context, &locator, &mut edits)?,
                [(_, reading)] => {
                    let at = locator.at(range.clone());
                    self.corrections.push(Rule::L20.record(
                        at,
                        statement,
                        reading.clone(),
                        CorrectionKind::Syntax,
                    ));
                    edits.push(Edit::new(range, reading.clone()));
                }
                readings => return Err(self.ambiguous_variant(&range, readings, &locator)),
            }
        }
        self.edit(&edits);
        Ok(())
    }

    /// Stage by stage `L20` for a statement that reads in no other variant
    /// as a whole: each stage that does not read in the configured variant
    /// is written in it when exactly one other variant reads it. The
    /// statement is changed only when the result reads in the configured
    /// variant.
    fn other_variant_stages(
        &mut self,
        range: &Range<usize>,
        context: &TokenContext<'_>,
        locator: &Locator<'_>,
        edits: &mut Vec<Edit>,
    ) -> Result<(), Error> {
        let variant = context.variant;
        let text = self.text.clone();
        let mut staged = Vec::new();
        for stage in stage_ranges(&text, range) {
            let source = text.get(stage.clone()).unwrap_or_default();
            if parses(source, variant) || parses(&rewrite(source, context).text, variant) {
                continue;
            }
            match other_readings(source, variant, context.catalog).as_slice() {
                [] => return Ok(()),
                [(_, reading)] => staged.push((stage, reading.clone())),
                readings => return Err(self.ambiguous_variant(&stage, readings, locator)),
            }
        }
        if staged.is_empty() {
            return Ok(());
        }
        let mut changed = text.clone();
        for (stage, reading) in staged.iter().rev() {
            changed.replace_range(stage.clone(), reading);
        }
        let statement = changed
            .get(range.start..changed.len() - (text.len() - range.end))
            .unwrap_or_default();
        if !parses(statement, variant) && !parses(&rewrite(statement, context).text, variant) {
            return Ok(());
        }
        for (stage, reading) in staged {
            let source = text.get(stage.clone()).unwrap_or_default();
            self.corrections.push(Rule::L20.record(
                locator.at(stage.clone()),
                source,
                reading.clone(),
                CorrectionKind::Syntax,
            ));
            edits.push(Edit::new(stage, reading));
        }
        Ok(())
    }

    /// Builds the ambiguity of the readings of the range.
    fn ambiguous_variant(
        &self,
        range: &Range<usize>,
        readings: &[(Variant, String)],
        locator: &Locator<'_>,
    ) -> Error {
        let at = locator.at(range.clone());
        let mut error = Error::new(
            ErrorCode::Ambiguous,
            "the statement reads differently in two syntax variants; write it in the configured variant",
        )
        .with_stage(Stage::Parse)
        .with_at(to_at(at))
        .with_found(self.text.get(range.clone()).unwrap_or_default())
        .with_help("help corrections");
        for (rank, (variant, reading)) in readings.iter().take(MAX_ALTERNATIVES).enumerate() {
            let mut program = self.text.clone();
            program.replace_range(range.clone(), reading);
            error = error.with_candidate(Candidate {
                rank: u32::try_from(rank + 1).unwrap_or(u32::MAX),
                reference: None,
                program,
                why: Some(format!("read in variant {}", variant_name(*variant))),
            });
        }
        error
    }

    /// Steps 6 and 7 for the repaired reading and its alternatives.
    fn finish(&self, mut repaired: Repaired, variant: Variant, catalog: &dyn CatalogView) -> Front {
        let others: Vec<Repaired> = repaired
            .alternatives
            .drain(..)
            .take(MAX_ALTERNATIVES)
            .collect();
        let mut result = self.reading(repaired, variant, catalog);
        result.alternatives = others
            .into_iter()
            .map(|other| self.reading(other, variant, catalog))
            .collect();
        result
    }

    /// Returns the reading of the repaired text under the variant.
    fn reading(&self, repaired: Repaired, variant: Variant, catalog: &dyn CatalogView) -> Front {
        let mut corrections = self.corrections.clone();
        let locator = self.locator();
        let mut edits = Vec::with_capacity(repaired.repairs.len());
        for applied in &repaired.repairs {
            let Some(rule) = Rule::ALL
                .iter()
                .copied()
                .find(|rule| rule.id() == applied.rule)
            else {
                continue;
            };
            let start = offset_of(
                &self.text,
                applied.at.line.unwrap_or(1),
                applied.at.column.unwrap_or(1),
            );
            let range = start..start + applied.from.len();
            corrections.push(rule.record(
                locator.at(range.clone()),
                applied.from.clone(),
                applied.to.clone(),
                repair_kind(rule),
            ));
            edits.push(Edit::new(range, applied.to.clone()));
        }
        edits.sort_by_key(|edit| edit.range.start);
        let (replayed, map) = apply_edits(&self.text, &edits);
        let source_map = if replayed == repaired.source {
            self.map.then(&map)
        } else {
            self.map.clone()
        };
        let source_locator = Locator::new(self.original, source_map.clone());
        let mut document = repaired.document;
        let changes: Vec<TreeChange> = split_missing_pipes(&mut document, catalog)
            .into_iter()
            .chain(reorder_arguments(&mut document, variant))
            .collect();
        for change in changes {
            let at = span_range(&repaired.source, change.span)
                .map_or_else(|| source_locator.at(0..0), |range| source_locator.at(range));
            let (rule, kind) = match change.rule {
                TreeRule::MissingPipe => (Rule::L14, CorrectionKind::Pipe),
                TreeRule::ArgumentOrder => (Rule::L18, CorrectionKind::Order),
            };
            corrections.push(rule.record(at, change.from, change.to, kind));
        }
        corrections.sort_by_key(|correction| correction.at.map(|at| (at.line, at.column)));
        number_corrections(&mut corrections);
        Front {
            document,
            corrections,
            alternatives: Vec::new(),
            assumptions: self.assumptions.clone(),
            normalized: self.normalized.clone(),
            source: repaired.source,
            positions: source_map,
        }
    }
}

/// Whether a statement of the text is a habit of another shell although the
/// text may parse strictly.
fn has_habit_statement(text: &str, context: &TokenContext<'_>, tables: &Tables) -> bool {
    statements(text).into_iter().any(|range| {
        text.get(range)
            .is_some_and(|statement| habit_statement(statement, context, tables).is_some())
    })
}

/// What shows that a statement is a habit of another shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HabitKind {
    /// Notation that only the shell has: a flag, an operator, an assignment.
    Notation,
    /// The first word alone, because Nurt has no command or synonym of that
    /// name (`touch /srv/app/a.txt`).
    Word,
    /// A program of the system that Nurt has no command of the name of
    /// (`make test -j4`), or a program forced with the prefix `^`
    /// (`^find /a -name x`).
    Program,
}

/// Words that start a statement of the language, which are never programs.
const KEYWORDS: [&str; 20] = [
    "let",
    "when",
    "otherwise",
    "each",
    "repeat",
    "while",
    "break",
    "continue",
    "steps",
    "define",
    "params",
    "exists",
    "as",
    "and",
    "or",
    "not",
    "in",
    "true",
    "false",
    "null",
];

/// Whether a word has the form of a program name: letters, digits and the
/// characters `. _ + -`, starting with a letter or a digit.
fn is_program_word(word: &str) -> bool {
    word.starts_with(|c: char| c.is_ascii_alphanumeric())
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '+' | '-'))
}

/// Whether a statement starts with a program of the system and not with a
/// command of Nurt or a word that Nurt corrects to one.
///
/// The precedence is: the prefix `^` (a program, always); a command of the
/// catalog, its case-folded name or a synonym of it (the command); a habit
/// word of another shell (its translation by the bash table, which also runs
/// the programs the table knows); a program found in the search path (a
/// program run). A word followed by `(` is a call, not a program.
///
/// A habit word that the table translates only when the statement shows the
/// notation of the shell is a program line when the statement shows Nurt
/// notation instead (`make test cwd: "/srv/app"`, `make test |> lines`): the
/// table knows the program, so no lookup in the search path is needed.
fn program_statement(
    statement: &str,
    first: &str,
    context: &TokenContext<'_>,
    tables: &Tables,
) -> bool {
    if let Some(name) = first.strip_prefix('^') {
        return is_program_word(name);
    }
    if !is_program_word(first) || KEYWORDS.contains(&first) {
        return false;
    }
    if statement[first.len()..].starts_with('(') {
        return false;
    }
    let folded = first.to_ascii_lowercase();
    let is_nurt = [first, folded.as_str()].into_iter().any(|name| {
        context.catalog.is_command(name) || tables.synonym_entry(NameKind::Command, name).is_some()
    });
    if is_nurt {
        return false;
    }
    if (context.is_habit)(first) {
        let shows_nurt_notation =
            !bash::split_run_options(statement).1.is_empty() || statement.contains("|>");
        return shows_nurt_notation && !bash::detect(statement) && !bash::detect_by_word(statement);
    }
    context.catalog.is_program(first)
}

/// Whether a statement is a habit of another shell that the strict parser
/// may read as a Nurt program.
///
/// - An assignment before the program (`CI=1 npm test`) is shell notation.
/// - A habit word that is a Nurt command counts only with a dashed flag
///   (`sort -u`), as no Nurt command has that notation.
/// - A habit word that is neither a command nor a synonym of one counts
///   whatever follows it.
/// - A habit word that is a synonym of a command (`cat`, `ps`, `which`)
///   counts with a feature of the shell, when the statement gives the
///   command a bare word that it cannot take (`ps aux`, `which git`), or
///   when the reading command of the shell means another thing without its
///   options and the table translates the statement (`ls` hides the names
///   that start with a dot, `list` does not).
fn habit_statement(
    statement: &str,
    context: &TokenContext<'_>,
    tables: &Tables,
) -> Option<HabitKind> {
    let first = statement
        .split(char::is_whitespace)
        .next()
        .unwrap_or_default();
    if is_assignment(first) {
        return bash::detect(statement).then_some(HabitKind::Notation);
    }
    if program_statement(statement, first, context, tables) {
        return Some(HabitKind::Program);
    }
    if !(context.is_habit)(first) {
        return None;
    }
    if context.catalog.is_command(first) {
        return command_habit(statement, context);
    }
    let Some(synonym) = tables.synonym_entry(NameKind::Command, first) else {
        if bash::detect(statement) || powershell::detect(statement) {
            return Some(HabitKind::Notation);
        }
        return bash::detect_by_word(statement).then_some(HabitKind::Word);
    };
    if bash::detect(statement) || powershell::detect(statement) {
        return Some(HabitKind::Notation);
    }
    let foreign_argument = gives_bare_word(statement, &synonym.to, context)
        || gives_unquoted_path(statement, &synonym.to, context)
        || shell_default_differs(statement, first, context);
    (foreign_argument && bash::detect_by_word(statement)).then_some(HabitKind::Word)
}

/// Whether the statement is a reading command of the shell that means another
/// thing without its options than the Nurt command of its name
/// ([`bash::default_differs`]), written with an argument in a form that the
/// table translates. A form that the table does not translate keeps the
/// translation of the name, so the statement gets no error that it did not
/// have.
fn shell_default_differs(statement: &str, first: &str, context: &TokenContext<'_>) -> bool {
    statement.split_whitespace().nth(1).is_some()
        && bash::default_differs(first)
        && bash::detect_by_word(statement)
        && matches!(
            translate_statement(statement, true, None, context.catalog),
            Ok(Some(_))
        )
}

/// Whether a statement gives the command `target` an argument of the shell
/// that the command cannot take at its place: an unquoted absolute path
/// where no text is taken (`head /srv/a.log` read as `first`, which takes a
/// count) or a number where no number is taken (`kill 4132` read as `stop`,
/// which takes no argument).
fn gives_unquoted_path(statement: &str, target: &str, context: &TokenContext<'_>) -> bool {
    statement
        .split_whitespace()
        .skip(1)
        .filter(|word| !word.starts_with('-'))
        .enumerate()
        .any(|(position, word)| {
            let shape = if word.len() > 1 && word.starts_with('/') {
                ArgumentShape::Text
            } else if word.bytes().all(|byte| byte.is_ascii_digit()) {
                ArgumentShape::Number
            } else {
                return false;
            };
            !context.catalog.can_take_argument(target, position, shape)
        })
}

/// Joins a statement that assigns a PowerShell variable, `$files = …`, with the
/// statements after it that use the variable, so that the translation of the
/// assignment and of its uses is one statement with `let` and `@files`.
fn with_variable_uses(text: &str, ranges: Vec<Range<usize>>) -> Vec<Range<usize>> {
    let mut joined: Vec<Range<usize>> = Vec::new();
    let mut assigned: Vec<String> = Vec::new();
    for range in ranges {
        let statement = text.get(range.clone()).unwrap_or_default();
        let uses = assigned.iter().any(|name| uses_variable(statement, name));
        match joined.last_mut() {
            Some(last) if uses => last.end = range.end,
            _ => {
                assigned.clear();
                joined.push(range.clone());
            }
        }
        if let Some(name) = variable_assignment(statement) {
            assigned.push(name.to_owned());
        }
    }
    joined
}

/// Name of the variable that a statement `$name = …` assigns.
fn variable_assignment(statement: &str) -> Option<&str> {
    let rest = statement.trim_start().strip_prefix('$')?;
    let end = rest
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(rest.len());
    let (name, after) = rest.split_at(end);
    let after = after.trim_start();
    let assigns = after.starts_with('=') && !after.starts_with("==");
    (!name.is_empty() && assigns).then_some(name)
}

/// Whether a statement uses the variable `$name`.
fn uses_variable(statement: &str, name: &str) -> bool {
    let pattern = format!("${name}");
    statement.match_indices(&pattern).any(|(at, _)| {
        statement
            .get(at + pattern.len()..)
            .and_then(|rest| rest.chars().next())
            .is_none_or(|next| !(next.is_ascii_alphanumeric() || next == '_'))
    })
}

/// Whether a word is an assignment of the shell, `NAME=value`.
fn is_assignment(word: &str) -> bool {
    word.split_once('=').is_some_and(|(name, _)| {
        name.starts_with(|c: char| c == '_' || c.is_ascii_alphabetic())
            && name.chars().all(|c| c == '_' || c.is_ascii_alphanumeric())
    })
}

/// Whether a statement gives the command `target` a positional argument
/// written as a bare word that the command cannot take: `ps aux` read as
/// `processes aux`, where a bare word is neither text nor a path.
fn gives_bare_word(statement: &str, target: &str, context: &TokenContext<'_>) -> bool {
    let Ok(document) = parse(statement, context.variant, &ParseOptions::default()) else {
        return false;
    };
    let Some(Statement::Pipeline(pipeline)) = document.program.statements.first() else {
        return false;
    };
    let Head::Stage(stage) = &pipeline.head else {
        return false;
    };
    stage
        .args
        .iter()
        .filter(|arg| arg.name.is_none())
        .enumerate()
        .any(|(position, arg)| {
            matches!(arg.value, Expr::Ident { .. })
                && !context
                    .catalog
                    .can_take_argument(target, position, ArgumentShape::Word)
        })
}

/// Whether a statement starts with a word that is a habit of another shell
/// and also a Nurt command, and has an argument written as a dashed flag
/// (`sort -u`) or a list separator `;` (`select c in a b; do …`), which Nurt
/// has no notation for, or is that word alone when the word exists only in
/// the shell (`disown`).
fn command_habit(statement: &str, context: &TokenContext<'_>) -> Option<HabitKind> {
    let first = statement
        .split(char::is_whitespace)
        .next()
        .unwrap_or_default();
    if !(context.is_habit)(first) || !context.catalog.is_command(first) {
        return None;
    }
    let pieces = scan(statement);
    let has_flag = pieces.windows(3).any(|window| {
        let [space, dash, word] = window else {
            return false;
        };
        space.kind == PieceKind::Space
            && dash.kind == PieceKind::Punct
            && matches!(dash.text(statement), "-" | "--")
            && word.kind == PieceKind::Word
    });
    let has_list = pieces
        .iter()
        .any(|piece| piece.kind == PieceKind::Punct && piece.text(statement) == ";");
    let alone = statement.trim() == first;
    // `sleep 5`: an integer where the command of the same name takes a
    // duration with a unit.
    let foreign_argument =
        statement
            .split_whitespace()
            .skip(1)
            .enumerate()
            .any(|(position, word)| {
                word.bytes().all(|byte| byte.is_ascii_digit())
                    && context
                        .catalog
                        .can_take_argument(first, position, ArgumentShape::Number)
                    && !context
                        .catalog
                        .can_take_argument(first, position, ArgumentShape::Integer)
            });
    if (has_flag || has_list || alone) && bash::detect(statement) {
        return Some(HabitKind::Notation);
    }
    (foreign_argument && bash::detect_by_word(statement)).then_some(HabitKind::Word)
}

/// Byte ranges of the stages of a statement: the parts between the pipes
/// `|>` and `|` outside brackets and literals, without surrounding space.
fn stage_ranges(text: &str, statement: &Range<usize>) -> Vec<Range<usize>> {
    let slice = text.get(statement.clone()).unwrap_or_default();
    let mut stages = Vec::new();
    let mut depth = 0usize;
    let mut start = statement.start;
    for piece in scan(slice) {
        if piece.kind != PieceKind::Punct {
            continue;
        }
        match piece.text(slice) {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth = depth.saturating_sub(1),
            "|>" | "|" if depth == 0 => {
                stages.push(start..statement.start + piece.range.start);
                start = statement.start + piece.range.end;
            }
            _ => {}
        }
    }
    stages.push(start..statement.end);
    stages
        .into_iter()
        .filter_map(|stage| {
            let source = text.get(stage.clone())?;
            let lead = source.len() - source.trim_start().len();
            let trimmed = source.trim();
            (!trimmed.is_empty()).then(|| stage.start + lead..stage.start + lead + trimmed.len())
        })
        .collect()
}

/// Reports whether the text parses under the variant.
fn parses(text: &str, variant: Variant) -> bool {
    parse(text, variant, &ParseOptions::default()).is_ok()
}

/// Readings of a statement in the other variants, written in `variant`;
/// readings with the same text are listed once. A reading that takes a
/// command name for an argument value (`find("/a") count()` read in word
/// notation) is not a reading of the statement.
fn other_readings(
    statement: &str,
    variant: Variant,
    catalog: &dyn CatalogView,
) -> Vec<(Variant, String)> {
    let mut readings: Vec<(Variant, String)> = Vec::new();
    for other in VARIANTS.into_iter().filter(|other| *other != variant) {
        let Ok(document) = parse(statement, other, &ParseOptions::default()) else {
            continue;
        };
        if names_a_command_as_value(&document, catalog) {
            continue;
        }
        let Ok(printed) = try_print(&document, variant) else {
            continue;
        };
        let reading = printed.trim_end().to_owned();
        let known = readings.iter().any(|(_, text)| *text == reading);
        if !known && parses(&reading, variant) {
            readings.push((other, reading));
        }
    }
    readings
}

/// Whether a positional argument of a stage is a command name, bare
/// (`count`) or called (`count()`).
fn names_a_command_as_value(document: &AstDocument, catalog: &dyn CatalogView) -> bool {
    let stages = document
        .program
        .statements
        .iter()
        .filter_map(|statement| match statement {
            Statement::Let(binding) => Some(&binding.value),
            Statement::Pipeline(pipeline) => Some(pipeline),
            _ => None,
        })
        .flat_map(|pipeline| {
            let head = match &pipeline.head {
                Head::Stage(stage) => Some(stage),
                _ => None,
            };
            head.into_iter().chain(pipeline.stages.iter())
        });
    stages
        .flat_map(|stage| stage.args.iter())
        .filter(|arg| arg.name.is_none())
        .any(|arg| match &arg.value {
            Expr::Ident { v, .. } => catalog.is_command(v),
            Expr::Call { function, .. } => catalog.is_command(function),
            _ => false,
        })
}

/// The programs of the system, as the catalog view answers for them.
struct ViewPrograms<'a>(&'a dyn CatalogView);

impl std::fmt::Debug for ViewPrograms<'_> {
    /// Writes the debug form of the catalog.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ViewPrograms")
    }
}

impl bash::ProgramFinder for ViewPrograms<'_> {
    /// Reports whether the name is a program of the catalog.
    fn is_program(&self, name: &str) -> bool {
        self.0.is_program(name)
    }
}

/// A program line translated to `run`: the stage it replaces and the text
/// that replaces it.
struct ProgramStage {
    range: Range<usize>,
    printed: String,
    habit: Habit,
}

/// Translates the first stage of a statement that starts with a program of
/// the system. The words of the program follow the quoting of the shell; the
/// named parameters of `run` after them (`cwd:`, `timeout:`) are kept as
/// written, so that the line is one program run with its options. A statement
/// with a Nurt pipe changes only its first stage (`make test |> lines`); a
/// statement without one is read as a whole, with the structure of the shell
/// (`make test 2>&1`, `npm run build &`).
fn program_stage(
    text: &str,
    statement: &Range<usize>,
    variant: Variant,
    base: Option<&str>,
) -> Result<Option<ProgramStage>, Error> {
    let whole = text.get(statement.clone()).unwrap_or_default();
    let range = if whole.contains("|>") {
        stage_ranges(text, statement).into_iter().next()
    } else {
        Some(statement.clone())
    };
    let Some(range) = range else {
        return Ok(None);
    };
    let source = text.get(range.clone()).unwrap_or_default();
    let (words, options) = bash::split_run_options(source);
    let context = TranslateContext {
        base,
        ..TranslateContext::default()
    };
    let Some(translated) = bash::translate_program(words, &context) else {
        return Ok(None);
    };
    let translation = translated?;
    let Ok(printed) = try_print(&translation.tree, variant) else {
        return Ok(None);
    };
    let mut printed = printed.trim_end().to_owned();
    if !options.is_empty() {
        if !is_single_run(&translation.tree) {
            return Ok(None);
        }
        printed.push(' ');
        printed.push_str(options);
    }
    Ok(Some(ProgramStage {
        range,
        printed,
        habit: Habit {
            tree: translation.tree,
            rules: translation.rules,
            assumptions: translation.assumptions,
        },
    }))
}

/// Whether the tree is one statement that is a single `run` stage, to which
/// the options of `run` can be appended.
fn is_single_run(document: &AstDocument) -> bool {
    matches!(
        document.program.statements.as_slice(),
        [Statement::Pipeline(pipeline)]
            if pipeline.stages.is_empty()
                && matches!(&pipeline.head, Head::Stage(stage) if stage.name == "run")
    )
}

/// Translates a statement of another shell; `by_word` says that its first
/// word alone shows the habit.
fn translate_statement(
    statement: &str,
    by_word: bool,
    base: Option<&str>,
    catalog: &dyn CatalogView,
) -> Result<Option<Habit>, Error> {
    let context = TranslateContext {
        base,
        ..TranslateContext::default()
    };
    let programs = ViewPrograms(catalog);
    let bash = if bash::detect(statement) {
        bash::translate_with_programs(statement, &context, &programs)
    } else if by_word {
        bash::translate_by_word_with_programs(statement, &context, &programs)
    } else {
        None
    };
    if let Some(translated) = bash {
        return match translated {
            Ok(translation) => Ok(Some(Habit {
                tree: translation.tree,
                rules: translation.rules,
                assumptions: translation.assumptions,
            })),
            // A statement that both shells read (`if (Test-Path …) { … }`)
            // and that bash does not translate is tried as PowerShell.
            Err(error) => match powershell_habit(statement, &context) {
                Some(Ok(habit)) => Ok(Some(habit)),
                _ => Err(error),
            },
        };
    }
    // The PowerShell translator itself tells a habit or a control statement
    // (`try { … } catch { … }`) from a line of Nurt.
    powershell_habit(statement, &context).transpose()
}

/// Translation of a statement written in PowerShell notation.
fn powershell_habit(
    statement: &str,
    context: &TranslateContext<'_>,
) -> Option<Result<Habit, Error>> {
    powershell::translate_with(statement, context).map(|translated| {
        translated.map(|translation| Habit {
            tree: translation.tree,
            rules: translation
                .rules
                .into_iter()
                .filter_map(|rule| Correction::try_from(rule).ok())
                .collect(),
            assumptions: translation.assumptions,
        })
    })
}

/// Moves the position of a correction made on `statement` alone, which starts
/// at byte `offset` of the current text, to the text as written; earlier
/// passes may have changed the text before and inside the statement.
fn relocate(
    mut correction: Correction,
    statement: &str,
    offset: usize,
    locator: &Locator<'_>,
) -> Correction {
    if let Some(at) = correction.at {
        let start = offset_of(statement, at.line, at.column);
        let chars = usize::try_from(at.length.unwrap_or(0)).unwrap_or(usize::MAX);
        let end = start
            + statement
                .get(start..)
                .unwrap_or_default()
                .chars()
                .take(chars)
                .map(char::len_utf8)
                .sum::<usize>();
        let mut mapped = locator.at(offset + start..offset + end);
        if at.length.is_none() {
            mapped.length = None;
        }
        correction.at = Some(mapped);
    }
    correction
}

/// Byte ranges of the statements of a text, from the first to the last
/// significant character; a line break inside brackets, after a continuing
/// operator or before a line that starts with a pipe does not end a
/// statement.
fn statements(text: &str) -> Vec<Range<usize>> {
    let pieces: Vec<Piece> = scan(text)
        .into_iter()
        .filter(|piece| !piece.kind.is_trivia())
        .collect();
    let mut ranges = Vec::new();
    let mut depth = 0usize;
    let mut current: Option<Range<usize>> = None;
    let mut body_end = 0usize;
    for (index, piece) in pieces.iter().enumerate() {
        if piece.range.start < body_end {
            continue;
        }
        let slice = piece.text(text);
        if piece.kind == PieceKind::Newline {
            if let Some(open) = current.clone()
                && let Some(end) = here_document_end(text, open.clone(), piece.range.end)
            {
                current = Some(open.start..end);
                body_end = end;
                ranges.extend(current.take());
                continue;
            }
            let after_operator = index
                .checked_sub(1)
                .and_then(|before| pieces.get(before))
                .is_some_and(|before| {
                    before.kind == PieceKind::Punct && CONTINUING.contains(&before.text(text))
                });
            let before_pipe = pieces
                .get(index + 1..)
                .unwrap_or_default()
                .iter()
                .find(|next| next.kind != PieceKind::Newline)
                .is_some_and(|next| matches!(next.text(text), "|>" | "|"));
            if depth == 0 && !after_operator && !before_pipe {
                ranges.extend(current.take());
            }
            continue;
        }
        if piece.kind == PieceKind::Punct {
            match slice {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => depth = depth.saturating_sub(1),
                _ => {}
            }
        }
        current = Some(match current {
            Some(range) => range.start..piece.range.end,
            None => piece.range.clone(),
        });
    }
    ranges.extend(current);
    ranges
}

/// Delimiters of the here-documents that a statement opens, in order, with
/// whether each strips leading tabs (`<<-`). A `<<` inside quotes, and the
/// here-string `<<<`, open nothing.
fn here_document_openers(statement: &str) -> Vec<(String, bool)> {
    let chars: Vec<char> = statement.chars().collect();
    let mut openers = Vec::new();
    let mut quote: Option<char> = None;
    let mut index = 0;
    while let Some(&current) = chars.get(index) {
        if let Some(open) = quote {
            if current == open {
                quote = None;
            }
        } else if current == '\'' || current == '"' {
            quote = Some(current);
        } else if current == '\\' {
            index += 1;
        } else if current == '<' && chars.get(index..index + 3) == Some(&['<', '<', '<']) {
            index += 3;
            continue;
        } else if current == '<' && chars.get(index + 1) == Some(&'<') {
            index += 2;
            let strip = chars.get(index) == Some(&'-');
            if strip {
                index += 1;
            }
            while chars.get(index).is_some_and(|c| *c == ' ' || *c == '\t') {
                index += 1;
            }
            let delimiter = read_delimiter(&chars, &mut index);
            if !delimiter.is_empty() {
                openers.push((delimiter, strip));
            }
            continue;
        }
        index += 1;
    }
    openers
}

/// The delimiter word of a here-document that starts at `index`, without its
/// quotes; `index` moves past the word.
fn read_delimiter(chars: &[char], index: &mut usize) -> String {
    let mut delimiter = String::new();
    let mut inner: Option<char> = None;
    while let Some(&next) = chars.get(*index) {
        match inner {
            Some(open) if next == open => inner = None,
            Some(_) => delimiter.push(next),
            None if next == '\'' || next == '"' => inner = Some(next),
            None if next.is_whitespace() || "|&;<>()".contains(next) => break,
            None => delimiter.push(next),
        }
        *index += 1;
    }
    delimiter
}

/// End, as a byte offset, of the here-documents that the statement `open`
/// starts when its line ends at `body_start`: the end of the line of the last
/// terminator, or of the text when a terminator is missing (the translation
/// then reports the unterminated document). `None` when the statement opens
/// no here-document.
fn here_document_end(text: &str, open: Range<usize>, body_start: usize) -> Option<usize> {
    let openers = here_document_openers(text.get(open)?);
    if openers.is_empty() {
        return None;
    }
    let mut position = body_start;
    let mut end = body_start.saturating_sub(1);
    for (delimiter, strip) in openers {
        loop {
            let rest = text.get(position..)?;
            if rest.is_empty() {
                return Some(text.trim_end().len().max(end));
            }
            let line_len = rest.find('\n').unwrap_or(rest.len());
            let line = rest.get(..line_len)?.trim_end_matches('\r');
            let line = if strip {
                line.trim_start_matches('\t')
            } else {
                line
            };
            end = position + line_len;
            position = (end + 1).min(text.len());
            if line == delimiter {
                break;
            }
        }
    }
    Some(text.get(..end)?.trim_end_matches(['\r', '\n']).len())
}

/// Byte range of a span in the text it refers to.
fn span_range(text: &str, span: Option<Span>) -> Option<Range<usize>> {
    let span = span?;
    let start = offset_of(text, span.line, span.column);
    let end = offset_of(text, span.end_line, span.end_column).max(start);
    Some(start..end)
}

/// Returns the kind of the correction of the rule.
fn repair_kind(rule: Rule) -> CorrectionKind {
    match rule {
        Rule::L08 | Rule::L09 => CorrectionKind::Quote,
        Rule::L10 | Rule::L11 | Rule::L12 => CorrectionKind::Bracket,
        Rule::L13 | Rule::L14 => CorrectionKind::Pipe,
        Rule::L15 => CorrectionKind::Separator,
        _ => CorrectionKind::Syntax,
    }
}

/// Returns the name of the variant.
fn variant_name(variant: Variant) -> &'static str {
    match variant {
        Variant::A => "a",
        Variant::B => "b",
        Variant::C => "c",
    }
}

/// Converts the position of the text to a location.
fn to_at(position: TextPosition) -> At {
    At {
        line: Some(position.line),
        column: Some(position.column),
        length: position.length,
        stage: Some(Stage::Parse),
    }
}

#[cfg(test)]
mod tests {
    use nurt_contracts::report::CorrectionClass;
    use nurt_syntax::print::print;

    use super::*;
    use crate::lexical::ArgumentShape;
    use crate::tables::load_embedded;

    const COMMANDS: [&str; 11] = [
        "find", "search", "count", "verify", "run", "replace", "remove", "list", "first", "filter",
        "sort",
    ];

    struct Commands;

    impl CatalogView for Commands {
        /// Reports whether the name is a command of the test table.
        fn is_command(&self, name: &str) -> bool {
            self.command_names().contains(&name)
        }
        /// Returns the names of the commands of the test table.
        fn command_names(&self) -> &[&str] {
            &COMMANDS
        }
        /// Reports whether the command mutates.
        fn is_mutating(&self, name: &str) -> bool {
            matches!(name, "run" | "replace" | "remove")
        }
        /// Reports whether the command can take another argument.
        fn can_take_argument(&self, command: &str, _: usize, _: ArgumentShape) -> bool {
            command == "filter"
        }
    }

    /// Builds the configuration of the syntax of the variant.
    fn syntax(variant: Variant, tolerant: bool) -> SyntaxConfig {
        let mut config = SyntaxConfig::default();
        config.variant = variant;
        config.tolerant = tolerant;
        config
    }

    /// Runs the front with the syntax and the correction configuration.
    fn run_with(
        text: &str,
        syntax: &SyntaxConfig,
        correction: &CorrectionConfig,
    ) -> Result<Front, Error> {
        let tables = load_embedded().expect("embedded tables");
        front(text, syntax, correction, &tables, &Commands)
    }

    /// Runs the front on the text for the tests.
    fn run(text: &str) -> Front {
        run_with(
            text,
            &syntax(Variant::A, true),
            &CorrectionConfig::default(),
        )
        .expect("corrected")
    }

    /// Returns the identifiers of the rules that corrected the text.
    fn rules(result: &Front) -> Vec<String> {
        result
            .corrections
            .iter()
            .map(|correction| correction.rule.to_string())
            .collect()
    }

    /// Returns the canonical text of the document.
    fn canonical(result: &Front) -> String {
        print(&result.document, Variant::A).trim_end().to_owned()
    }

    /// Covers the case: here document body stays in the statement that opens it.
    #[test]
    fn here_document_body_stays_in_the_statement_that_opens_it() {
        let text = "cat > /srv/a.txt <<'EOF'\nline | one\n$HOME\nEOF\nlist \"/srv\"";
        let found: Vec<&str> = statements(text)
            .into_iter()
            .map(|range| &text[range])
            .collect();
        assert_eq!(
            found,
            [
                "cat > /srv/a.txt <<'EOF'\nline | one\n$HOME\nEOF",
                "list \"/srv\""
            ]
        );
        let stripped = "cat >> /srv/a.txt <<-EOF\n\tx\n\tEOF";
        assert_eq!(statements(stripped).len(), 1);
        assert_eq!(statements("cat <<EOF\nx").len(), 1);
        assert_eq!(statements("cat <<< word\nlist \"/srv\"").len(), 2);
        assert_eq!(statements("echo \"<<EOF\"\nlist \"/srv\"").len(), 2);
    }

    /// Covers the case: translates a habit that the strict parser reads as a program.
    #[test]
    fn translates_a_habit_that_the_strict_parser_reads_as_a_program() {
        let removed = run("rm -rf /srv/app/build");
        assert_eq!(rules(&removed), ["B01", "L21"]);
        assert_eq!(canonical(&removed), "remove \"/srv/app/build\"");
        let fetched = run("curl -s https://example.com/health");
        assert_eq!(rules(&fetched), ["B32"]);
        assert_eq!(
            canonical(&fetched),
            "http.request \"https://example.com/health\" follow_redirects: false"
        );
    }

    /// Covers the case: translates a habit word without a meaning in nurt whatever follows it.
    #[test]
    fn translates_a_habit_word_without_a_meaning_in_nurt_whatever_follows_it() {
        let created = run("touch /srv/app/a.txt");
        assert_eq!(rules(&created), ["B06", "L21"]);
        assert_eq!(
            canonical(&created),
            "create \"/srv/app/a.txt\" type: file on_exists: touch"
        );
    }

    /// Covers the case: translates a synonym that is given a bare word it cannot take.
    #[test]
    fn translates_a_synonym_that_is_given_a_bare_word_it_cannot_take() {
        assert_eq!(canonical(&run("ps aux")), "processes");
        let read = run("cat \"/srv/app/a.txt\"");
        assert!(read.corrections.is_empty());
        assert_eq!(canonical(&read), "cat \"/srv/app/a.txt\"");
    }

    /// Covers the case: translates an assignment before any program to run where the call runs.
    #[test]
    fn translates_an_assignment_before_any_program_to_run_where_the_call_runs() {
        let syntax = syntax(Variant::A, true);
        let correction = CorrectionConfig::default();
        let tables = load_embedded().expect("embedded tables");
        let translated = front("CI=1 npm test", &syntax, &correction, &tables, &Commands)
            .expect("the program runs in the directory of the call");
        assert_eq!(
            translated.source,
            "run [\"npm\", \"test\"] env: {\"CI\": \"1\"}"
        );
        let bound = front_for_binding(
            "CI=1 npm test",
            &syntax,
            &correction,
            &tables,
            &Commands,
            Some("/srv/app"),
        )
        .expect("the base of the call is not needed");
        assert!(
            bound.source.starts_with("run [\"npm\", \"test\"]"),
            "{}",
            bound.source
        );
    }

    /// Covers the case: keeps a nurt program that uses a habit word as a command.
    #[test]
    fn keeps_a_nurt_program_that_uses_a_habit_word_as_a_command() {
        for text in [
            "find \"/srv/app\" |> sort size order: desc",
            "sort size order: desc",
            "remove \"/srv/app/build\"",
        ] {
            assert!(run(text).corrections.is_empty(), "{text}");
        }
    }

    /// Covers the case: a while loop of the language written on one line is
    /// not read as a loop of the shell.
    #[test]
    fn keeps_a_while_loop_written_on_one_line() {
        for (text, canonical_text) in [
            (
                "while true { evaluate 1 }",
                "while true {\n    evaluate 1\n}",
            ),
            (
                "while (true) { evaluate 1 }",
                "while true {\n    evaluate 1\n}",
            ),
            (
                "while not false { break }",
                "while not false {\n    break\n}",
            ),
        ] {
            let result = run(text);
            assert!(result.corrections.is_empty(), "{text}");
            assert_eq!(canonical(&result), canonical_text, "{text}");
        }
    }

    /// Covers the case: gives no correction to a valid program.
    #[test]
    fn gives_no_correction_to_a_valid_program() {
        let text = "find \"/srv/app\" glob: \"*.go\"\n|> filter size > 1mb\n|> first 20";
        let result = run(text);
        assert!(result.corrections.is_empty());
        assert_eq!(result.source, text);
        assert!(result.alternatives.is_empty());
    }

    /// Covers the case: applies token rules and numbers corrections by position.
    #[test]
    fn applies_token_rules_and_numbers_corrections_by_position() {
        let result = run("Find /srv/app glob: '*.go' | count");
        assert_eq!(
            canonical(&result),
            "find \"/srv/app\" glob: \"*.go\"\n|> count"
        );
        assert_eq!(rules(&result), ["L03", "L21", "L07", "L13"]);
        let ids: Vec<&str> = result.corrections.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, ["C1", "C2", "C3", "C4"]);
    }

    /// Covers the case: closes a windows path that ends in an escaped quote.
    #[test]
    fn closes_a_windows_path_that_ends_in_an_escaped_quote() {
        let tables = load_embedded().expect("embedded tables");
        let result = front_for_binding(
            r#"find "C:\proj\src\" glob: "*.go""#,
            &syntax(Variant::A, true),
            &CorrectionConfig::default(),
            &tables,
            &Commands,
            None,
        )
        .expect("corrected");
        assert_eq!(rules(&result), ["L08"]);
        assert_eq!(result.source, r#"find "C:\proj\src" glob: "*.go""#);
    }
    /// Covers the case: closes brackets and reports the repair in the text as written.
    #[test]
    fn closes_brackets_and_reports_the_repair_in_the_text_as_written() {
        let result = run("verify (run [\"go\", \"build\"] cwd: \"/a\"");
        assert_eq!(rules(&result), ["L10"]);
        assert_eq!(result.corrections[0].class, CorrectionClass::Structural);
        let at = result.corrections[0].at.expect("position");
        assert_eq!((at.line, at.column), (1, 38));
    }

    /// Covers the case: positions of repairs skip earlier normalization.
    #[test]
    fn positions_of_repairs_skip_earlier_normalization() {
        let result = run("find\u{a0}\"/a\" |> count)");
        assert_eq!(rules(&result), ["L17", "L12"]);
        let at = result.corrections[1].at.expect("position");
        assert_eq!((at.line, at.column), (1, 19));
    }

    /// Covers the case: closes an unterminated text as a probable correction.
    #[test]
    fn closes_an_unterminated_text_as_a_probable_correction() {
        let result = run("replace \"x\" \"newName(");
        assert_eq!(rules(&result), ["L08"]);
        assert_eq!(result.corrections[0].class, CorrectionClass::Probable);
    }

    /// Covers the case: writes another variant in the configured one.
    #[test]
    fn writes_another_variant_in_the_configured_one() {
        let result = run("find(\"/srv\", glob: \"*.go\")");
        assert_eq!(rules(&result), ["L20"]);
        assert_eq!(canonical(&result), "find \"/srv\" glob: \"*.go\"");
        let called = run_with(
            "find \"/srv\" glob: \"*.go\"",
            &syntax(Variant::B, true),
            &CorrectionConfig::default(),
        )
        .expect("corrected");
        assert_eq!(rules(&called), ["L20"]);
    }

    /// Covers the case: writes the stages of a mixed statement in the configured variant.
    #[test]
    fn writes_the_stages_of_a_mixed_statement_in_the_configured_variant() {
        let result = run("find(\"/srv\", glob: \"*.go\") |> first 5 |> count()");
        assert_eq!(rules(&result), ["L20", "L20"]);
        assert_eq!(
            canonical(&result),
            "find \"/srv\" glob: \"*.go\"\n|> first 5\n|> count"
        );
        let piped = run("find(\"/srv\") | count()");
        assert_eq!(rules(&piped), ["L13", "L20"]);
        let ordered: Vec<u32> = result
            .corrections
            .iter()
            .filter_map(|correction| correction.at.map(|at| at.column))
            .collect();
        assert_eq!(ordered, [1, 42]);
    }

    /// Covers the case: leaves a mixed statement whose stages do not read alone.
    #[test]
    fn leaves_a_mixed_statement_whose_stages_do_not_read_alone() {
        let result = run_with(
            "find(\"/srv\") |> count(",
            &syntax(Variant::A, true),
            &CorrectionConfig::default(),
        );
        assert!(result.is_err());
        let strict = run_with(
            "find(\"/srv\") |> count()",
            &syntax(Variant::A, false),
            &CorrectionConfig::default(),
        );
        assert!(strict.is_err());
    }

    /// Covers the case: translates a habit that is also a command after the token rules.
    #[test]
    fn translates_a_habit_that_is_also_a_command_after_the_token_rules() {
        let result = run("sort -u /a/b\nfind /srv -name x");
        let rules = rules(&result);
        assert!(rules.contains(&"B37".to_owned()), "{rules:?}");
        assert!(canonical(&result).starts_with("lines \"/a/b\""));
        let called = run("sort size\nfind \"/srv\" |> count)");
        assert!(canonical(&called).starts_with("sort size"));
    }

    /// Covers the case: keeps other variants when the syntax is not tolerant.
    #[test]
    fn keeps_other_variants_when_the_syntax_is_not_tolerant() {
        let error = run_with(
            "find(\"/srv\", glob: \"*.go\")",
            &syntax(Variant::A, false),
            &CorrectionConfig::default(),
        );
        assert!(error.is_err());
    }

    /// Covers the case: parses strictly when correction is disabled.
    #[test]
    fn parses_strictly_when_correction_is_disabled() {
        let mut correction = CorrectionConfig::default();
        correction.enabled = false;
        let error =
            run_with("Find \"/a\"", &syntax(Variant::A, true), &correction).expect_err("strict");
        assert_eq!(error.code, ErrorCode::Lexical);
        let valid = run_with("find \"/a\"", &syntax(Variant::A, true), &correction).expect("valid");
        assert!(valid.corrections.is_empty());
    }

    /// Covers the case: moves positional arguments in a corrected program.
    #[test]
    fn moves_positional_arguments_in_a_corrected_program() {
        let result = run("Find glob: \"*.go\" \"/srv/app\"");
        assert_eq!(rules(&result), ["L03", "L18"]);
        assert_eq!(canonical(&result), "find \"/srv/app\" glob: \"*.go\"");
    }

    /// Covers the case: returns the strict error when nothing reads.
    #[test]
    fn returns_the_strict_error_when_nothing_reads() {
        let error = run_with(
            "find \"/a\" ; ; )(",
            &syntax(Variant::A, true),
            &CorrectionConfig::default(),
        )
        .expect_err("no reading");
        assert_eq!(error.code, ErrorCode::Uncorrectable);
    }

    /// Covers the case: running front on its result makes no correction.
    #[test]
    fn running_front_on_its_result_makes_no_correction() {
        for text in [
            "Find /srv/app glob: '*.go' | count",
            "verify (run [\"go\", \"build\"] cwd: \"/a\"",
            "find(\"/srv\", glob: \"*.go\")",
        ] {
            let first = run(text);
            let again = run(&print(&first.document, Variant::A));
            assert!(again.corrections.is_empty(), "{text}");
        }
    }

    /// Covers the case: splits statements at line ends outside brackets.
    #[test]
    fn splits_statements_at_line_ends_outside_brackets() {
        let text = "find \"/a\"\n|> count\nlist [\n\"/b\"\n]\nfind \"/c\" |>\n  count";
        let ranges: Vec<&str> = statements(text)
            .into_iter()
            .map(|range| &text[range])
            .collect();
        assert_eq!(
            ranges,
            [
                "find \"/a\"\n|> count",
                "list [\n\"/b\"\n]",
                "find \"/c\" |>\n  count"
            ]
        );
    }

    /// Regular expressions of the top-level stages of a tree.
    fn patterns(document: &AstDocument) -> Vec<String> {
        document
            .program
            .statements
            .iter()
            .filter_map(|statement| match statement {
                Statement::Pipeline(pipeline) => Some(pipeline),
                _ => None,
            })
            .flat_map(|pipeline| {
                let head = match &pipeline.head {
                    Head::Stage(stage) => Some(stage),
                    _ => None,
                };
                head.into_iter().chain(pipeline.stages.iter())
            })
            .flat_map(|stage| stage.args.iter())
            .filter_map(|arg| match &arg.value {
                Expr::Regex { v, .. } => Some(v.clone()),
                _ => None,
            })
            .collect()
    }

    /// Covers the case: keeps the bytes of a regex after a command name.
    #[test]
    fn keeps_the_bytes_of_a_regex_after_a_command_name() {
        for text in [
            "search/ oldName/ \"/srv/app\" -> count",
            "search/ Pending/i \"/srv\"",
            "find \"/a\" | > search /\u{a0}x/",
        ] {
            for variant in VARIANTS {
                let Ok(result) =
                    run_with(text, &syntax(variant, true), &CorrectionConfig::default())
                else {
                    continue;
                };
                for pattern in patterns(&result.document) {
                    assert!(
                        text.contains(&pattern),
                        "{text:?} in {variant:?}: {pattern:?}"
                    );
                }
            }
        }
    }

    /// Covers the case: translates a bash habit and keeps its rules.
    #[test]
    fn translates_a_bash_habit_and_keeps_its_rules() {
        let result = run("cd /srv/app && touch .ready");
        let rules = rules(&result);
        assert!(rules.iter().any(|rule| rule.starts_with('B')), "{rules:?}");
        assert!(canonical(&result).starts_with("create \"/srv/app/.ready\""));
    }

    /// Covers the case: returns the error of a powershell translation.
    #[test]
    fn returns_the_error_of_a_powershell_translation() {
        let error = run_with(
            "Get-ChildItem src -Recurse",
            &syntax(Variant::A, true),
            &CorrectionConfig::default(),
        );
        assert!(error.is_err());
    }

    /// Covers the case: statement of two variant readings is ambiguous with candidates.
    #[test]
    fn statement_of_two_variant_readings_is_ambiguous_with_candidates() {
        let text = "x\nfind(\"/a\")";
        let work = Work::new(text, normalize(text));
        let readings = [
            (Variant::B, "find \"/a\"".to_owned()),
            (Variant::C, "find \"/b\"".to_owned()),
        ];
        let error = work.ambiguous_variant(&(2..text.len()), &readings, &work.locator());
        assert_eq!(error.code, ErrorCode::Ambiguous);
        let at = error.at.expect("position");
        assert_eq!((at.line, at.column), (Some(2), Some(1)));
        let programs: Vec<&str> = error
            .candidates
            .iter()
            .map(|candidate| candidate.program.as_str())
            .collect();
        assert_eq!(programs, ["x\nfind \"/a\"", "x\nfind \"/b\""]);
        let why: Vec<Option<&str>> = error
            .candidates
            .iter()
            .map(|candidate| candidate.why.as_deref())
            .collect();
        assert_eq!(why, [Some("read in variant b"), Some("read in variant c")]);
        assert_eq!(variant_name(Variant::A), "a");
    }

    /// Covers the case: splits stages outside brackets and trims white space.
    #[test]
    fn splits_stages_outside_brackets_and_trims_white_space() {
        let text = "find \"/ä\" |>  count (a |> b) | first 1";
        let stages: Vec<&str> = stage_ranges(text, &(0..text.len()))
            .into_iter()
            .map(|range| &text[range])
            .collect();
        assert_eq!(stages, ["find \"/ä\"", "count (a |> b)", "first 1"]);
        assert!(stage_ranges("", &(0..0)).is_empty());
    }

    /// Covers the case: finds the byte range of a span in multibyte text.
    #[test]
    fn finds_the_byte_range_of_a_span_in_multibyte_text() {
        let text = "ä\nb ö";
        let span = Span {
            line: 2,
            column: 3,
            end_line: 2,
            end_column: 4,
        };
        assert_eq!(span_range(text, Some(span)), Some(5..7));
        assert_eq!(span_range(text, None), None);
    }

    /// Covers the case: relocates statement corrections to the text as written.
    #[test]
    fn relocates_statement_corrections_to_the_text_as_written() {
        let correction = Rule::L13.record(
            TextPosition {
                line: 1,
                column: 3,
                length: Some(1),
            },
            "|",
            "|>",
            CorrectionKind::Pipe,
        );
        let text = "x\n\n a | b";
        let locator = Locator::identity(text);
        let at = relocate(correction, " a | b".trim_start(), 4, &locator)
            .at
            .expect("position");
        assert_eq!((at.line, at.column, at.length), (3, 4, Some(1)));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
