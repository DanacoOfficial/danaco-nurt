// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-bind::facade
// Responsibility:   Binding of program text with notation correction.
// Dependencies:     ScalarType, nurt_contracts, nurt_correct, nurt_syntax
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Binding of program text with notation correction.
//!
//! [`bind_with_correction`] reads the text with the lexical correction of
//! `nurt-correct` (character normalization, habits of other shells, other
//! syntax variants, token and repair rules), binds the tree with the
//! correction of names, values and literals, writes every correction into
//! the surface tree, checks the correction invariants, and applies the
//! budget and the policy of the correction classes before the program may
//! run.
//!
//! A text that the reading rejects is read once more with the unquoted paths
//! of the places of type `path` written as texts (see the `bare` module): the
//! lexer cannot tell `/tmp` or `/tmp/a*.txt` from a regular expression, but
//! the place can. The retry is silent, and positions of the corrections and of
//! the errors then refer to the text with the paths quoted. A text that still
//! does not read reports the error of the retry, which is the error of the
//! rest of the program and not of a path.

use nurt_contracts::ast::{
    AstDocument, Expr, Head, Pipeline, Ref, Stage as SurfaceStage, Statement,
};
use nurt_contracts::bound::{BoundDocument, BoundHead, BoundPipeline, BoundStatement, Phase};
use nurt_contracts::config::{Config, SyntaxConfig};
use nurt_contracts::error::{At, Candidate as ErrorCandidate, Error, ErrorCode, Stage};
use nurt_contracts::kinds::SyntaxVariant;
use nurt_contracts::report::TextPosition;
use nurt_contracts::spec::{ParamSpec, ParamType, ScalarType};
use nurt_correct::candidates::{self, Candidate, Clock, Store};
use nurt_correct::lexical::paths::{escape_error_in, escaped_texts};
use nurt_correct::lexical::tree::{TreeChange, TreeRule, reorder_arguments, split_missing_pipes};
use nurt_correct::lexical::{
    ArgumentShape, CatalogView, Front, Rule, front_for_binding, number_corrections,
};
use nurt_correct::policy::{
    Budget, Class, Decision, Facts, InvariantInput, ProgramKind, check_invariants, decide,
    is_effecting, over_budget,
};
use nurt_correct::record::{Correction, CorrectionKind};
use nurt_correct::tables::Tables;
use nurt_syntax::hash::ast_hash;
use nurt_syntax::print::try_print;

use crate::bare::quote_path_places;
use crate::binder::{bind_corrected, bind_document};
use crate::cast::expr_span;
use crate::catalog::Catalog;
use crate::context::{BindContext, Programs, UNCORRECTED_REV};
use crate::correct::{Applied, Change, Corrector, Edit, located};

/// Help topic of correction errors.
const HELP: &str = "corrections";

/// A program read, corrected and bound.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct Outcome {
    /// Bound tree of the corrected program.
    pub bound: BoundDocument,
    /// Surface tree of the corrected program.
    pub surface: AstDocument,
    /// Corrections in the order of their position, numbered `C1`, `C2`, …;
    /// empty for a program accepted as written.
    pub corrections: Vec<Correction>,
    /// The corrected program in canonical text of the requested variant.
    pub canonical: String,
}

/// Reads, corrects and binds a program text.
///
/// The budget is `correction.max_read` or `correction.max_effect`; with
/// `correction.enabled = false` the text is bound as written. The `base` of
/// `context` falls back to `scope.base`. Positions of the corrections of
/// binding refer to the text after the lexical corrections.
///
/// # Errors
///
/// Returns the reading error (`E_SYNTAX`, `E_LEXICAL`), the binding error
/// of stage `1`, `E_AMBIGUOUS` with ranked candidates when the policy or
/// the budget rejects a correction, and `E_INTERNAL_CORRECTION` when a
/// correction would change the meaning of the program.
///
/// # Examples
///
/// ```
/// use std::path::Path;
///
/// use nurt_bind::{BindContext, Catalog, bind_with_correction};
/// use nurt_contracts::config::Config;
/// use nurt_contracts::kinds::SyntaxVariant;
/// use nurt_contracts::spec::Os;
/// use nurt_correct::tables::load_embedded;
///
/// let catalog = Catalog::load_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../catalog"))?;
/// let tables = load_embedded()?;
/// let outcome = bind_with_correction(
///     "find \"/srv/app\" |> sort size order: decs",
///     SyntaxVariant::A,
///     &catalog,
///     &tables,
///     &Config::default(),
///     &BindContext::new(Os::Linux),
/// )?;
/// assert_eq!(outcome.corrections[0].rule.to_string(), "V01");
/// assert!(outcome.canonical.ends_with("order: desc"));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
/// The example shows the use of `bind_with_correction`.
pub fn bind_with_correction(
    text: &str,
    variant: SyntaxVariant,
    catalog: &Catalog,
    tables: &Tables,
    config: &Config,
    context: &BindContext,
) -> Result<Outcome, Error> {
    let mut syntax = config.syntax.clone();
    syntax.variant = variant;
    let mut context = context.clone();
    if context.base.is_none() {
        context.base.clone_from(&config.scope.base);
    }
    let programs = context.programs.clone();
    let view = CommandView::new(catalog, &programs);
    let (read, as_written) = match front_for_binding(
        text,
        &syntax,
        &config.correction,
        tables,
        &view,
        context.base.as_deref(),
    ) {
        Ok(read) => (read, true),
        Err(error) if config.correction.enabled => (
            read_with_paths_quoted(text, &syntax, config, tables, &view, &context, catalog)
                .unwrap_or(Err(error))?,
            false,
        ),
        Err(error) => return Err(error),
    };
    let written = |at: TextPosition| {
        if as_written {
            read.written_position(text, at)
        } else {
            at
        }
    };
    if !config.correction.enabled {
        let context = context.with_corr_rev(UNCORRECTED_REV);
        let bound = bind_document(&read.document, catalog, &context).map_err(Error::from)?;
        let canonical = print(&read.document, variant)?;
        return Ok(Outcome {
            bound,
            surface: read.document,
            corrections: Vec::new(),
            canonical,
        });
    }
    let context = context.with_corr_rev(tables.corr_rev());
    let corrector =
        Corrector::new(tables, &config.correction, &read.source).with_lexical(&read.corrections);
    let Tree {
        document,
        mut changes,
        bound,
        mut applied,
    } = bind_tree(
        &read.document,
        catalog,
        &context,
        &corrector,
        &view,
        variant,
    )
    .map_err(|error| error_as_written(error, &written))?;
    check_escapes(&read.source, &applied)?;
    let mut surface = document.clone();
    write_edits(&mut surface, applied.iter().map(|applied| &applied.edit))?;
    if !applied.is_empty() {
        check_rebinding(&surface, &bound, catalog, &context)?;
    }
    for correction in changes
        .iter_mut()
        .chain(applied.iter_mut().map(|applied| &mut applied.correction))
    {
        correction.at = correction.at.map(&written);
        if as_written {
            unquote_prepared(correction, text);
        }
    }
    let mut lexical = read.corrections.clone();
    lexical.extend(changes);
    let corrections = merged(&lexical, &applied);
    let request = Request {
        read: &read,
        document: &document,
        lexical: &lexical,
        applied: &applied,
        corrections: &corrections,
        bound: &bound,
        catalog,
        view: &view,
        tables,
        context: &context,
        config,
        variant,
    };
    request.check_meaning()?;
    let canonical = print(&surface, variant)?;
    request.check_policy(&canonical)?;
    let alternatives = request.program_alternatives();
    let mut corrections = corrections;
    for correction in &mut corrections {
        let programs = alternatives.iter().find(|(applied, _)| {
            applied.rule == correction.rule
                && applied.at == correction.at
                && applied.from == correction.from
        });
        if let Some((_, programs)) = programs.filter(|(_, programs)| !programs.is_empty()) {
            correction.alternatives.clone_from(programs);
        }
    }
    Ok(Outcome {
        bound,
        surface,
        corrections,
        canonical,
    })
}

/// Reads a text that the first reading rejected once more, with the unquoted
/// paths of the places of type `path` written as texts.
///
/// The first reading quotes only the paths that rule `L21` would not; when it
/// fails too, the paths that `L21` quotes are written as texts as well, so
/// that the error is the one of the rest of the program and not the one of a
/// path that the strict reading reports first. `None` when the text has no
/// unquoted path in a place of type `path`.
fn read_with_paths_quoted(
    text: &str,
    syntax: &SyntaxConfig,
    config: &Config,
    tables: &Tables,
    view: &CommandView<'_>,
    context: &BindContext,
    catalog: &Catalog,
) -> Option<Result<Front, Error>> {
    let variant = syntax.variant;
    let read = |quoted: &str| {
        front_for_binding(
            quoted,
            syntax,
            &config.correction,
            tables,
            view,
            context.base.as_deref(),
        )
    };
    let narrow = quote_path_places(text, variant, catalog, false).map(|quoted| read(&quoted));
    if matches!(narrow, Some(Ok(_))) {
        return narrow;
    }
    let wide = quote_path_places(text, variant, catalog, true).map(|quoted| read(&quoted));
    wide.or(narrow)
}

/// Keeps the candidates of an `E_AMBIGUOUS` error in the store and gives
/// them the identifiers that `accept` takes; other errors are returned
/// unchanged.
///
/// # Examples
///
/// ```
/// use std::time::Duration;
///
/// use nurt_bind::offer_candidates;
/// use nurt_contracts::error::{Candidate, Error, ErrorCode};
/// use nurt_correct::candidates::{ManualClock, Store};
///
/// let clock = ManualClock::new();
/// let mut store = Store::new(Duration::from_secs(600), &clock);
/// let error = Error::new(ErrorCode::Ambiguous, "two readings").with_candidate(Candidate {
///     rank: 1,
///     reference: None,
///     program: "remove \"/srv/a\"".to_owned(),
///     why: None,
/// });
/// let offered = offer_candidates(error, &mut store);
/// assert_eq!(offered.candidates[0].reference.as_deref(), Some("c1"));
/// assert_eq!(store.accept("c1").unwrap(), "remove \"/srv/a\"");
/// ```
/// The example shows the use of `offer_candidates`.
#[must_use]
pub fn offer_candidates<C: Clock>(mut error: Error, store: &mut Store<C>) -> Error {
    if error.code() != ErrorCode::Ambiguous || error.candidates.is_empty() {
        return error;
    }
    let ranked = error
        .candidates
        .iter()
        .enumerate()
        .map(|(position, candidate)| Candidate {
            program: candidate.program.clone(),
            why: candidate.why.clone().unwrap_or_default(),
            probable: 0,
            targets: u64::try_from(position).unwrap_or(u64::MAX),
            distance: 0,
        })
        .collect();
    error.candidates = store.insert(ranked);
    error
}

/// Whether a correction is the only reading its place admits: a text with an
/// unknown escape that a place of type `regex` (the right operand of `~`, a
/// parameter that takes no text) reads as a regular expression. The text
/// would fail with `E_TYPE` in that place, so no other reading exists and the
/// correction is not left to the caller, whatever the kind of the program.
/// The same holds for a path without quotes that the lexer read as an
/// expression (`/tmp/.cache/a.txt`) in a place that takes a path.
fn is_sole_reading(applied: &Applied) -> bool {
    if applied.sole {
        return true;
    }
    applied.correction.rule == Rule::L24.rule_id()
        && applied.alternatives.is_empty()
        && matches!(&applied.edit.change, Change::Expr(Expr::Regex { .. }))
}

/// Fails with `E_ESCAPE` for the first text of the program that has an escape
/// the language does not have and that no place read as written (`L24`).
fn check_escapes(source: &str, applied: &[Applied]) -> Result<(), Error> {
    let read = |at: TextPosition| {
        applied.iter().any(|applied| {
            applied.correction.rule == Rule::L24.rule_id()
                && applied
                    .correction
                    .at
                    .is_some_and(|found| (found.line, found.column) == (at.line, at.column))
        })
    };
    match escaped_texts(source).iter().find(|text| !read(text.at)) {
        Some(text) => Err(escape_error_in(source, text)),
        None => Ok(()),
    }
}

/// A tree bound with corrections, after the rules applied to the parsed
/// tree.
struct Tree {
    /// The tree read, with the changes of the parsed-tree rules.
    document: AstDocument,
    /// Corrections of the parsed-tree rules (`L14`, `L18`).
    changes: Vec<Correction>,
    bound: BoundDocument,
    applied: Vec<Applied>,
}

/// Binds a tree read with corrections. Positional arguments written after
/// named ones are moved in front (`L18`); a program that does not bind is
/// split before command names (`L14`) and reordered again, as the reading
/// does, and the first error is returned when that does not bind either.
fn bind_tree(
    read: &AstDocument,
    catalog: &Catalog,
    context: &BindContext,
    corrector: &Corrector<'_>,
    view: &CommandView<'_>,
    variant: SyntaxVariant,
) -> Result<Tree, Error> {
    let mut document = read.clone();
    let changes = reorder_arguments(&mut document, variant);
    let error = match bind_corrected(&document, catalog, context, corrector) {
        Ok((bound, applied)) => {
            return Ok(Tree {
                document,
                changes: tree_corrections(changes)?,
                bound,
                applied,
            });
        }
        Err(error) => Error::from(error),
    };
    let mut split = read.clone();
    let mut changes = split_missing_pipes(&mut split, view);
    if changes.is_empty() {
        return Err(error);
    }
    changes.extend(reorder_arguments(&mut split, variant));
    let Ok((bound, applied)) = bind_corrected(&split, catalog, context, corrector) else {
        return Err(error);
    };
    Ok(Tree {
        document: split,
        changes: tree_corrections(changes)?,
        bound,
        applied,
    })
}

/// Corrections of the changes made to the parsed tree, positioned at the
/// spans of the changed nodes.
fn tree_corrections(changes: Vec<TreeChange>) -> Result<Vec<Correction>, Error> {
    changes
        .into_iter()
        .map(|change| {
            let (rule, kind) = match change.rule {
                TreeRule::MissingPipe => (Rule::L14, CorrectionKind::Pipe),
                TreeRule::ArgumentOrder => (Rule::L18, CorrectionKind::Order),
                _ => {
                    return Err(internal(
                        "a change of the parsed tree has no correction rule",
                    ));
                }
            };
            let correction =
                Correction::new(rule.rule_id(), rule.class(), change.from, change.to, kind);
            Ok(located(correction, change.span, None))
        })
        .collect()
}

/// Facts of one correction request.
struct Request<'r> {
    read: &'r Front,
    /// The tree read, with the changes of the parsed-tree rules.
    document: &'r AstDocument,
    /// Corrections of reading and of the parsed-tree rules.
    lexical: &'r [Correction],
    applied: &'r [Applied],
    corrections: &'r [Correction],
    bound: &'r BoundDocument,
    catalog: &'r Catalog,
    view: &'r CommandView<'r>,
    tables: &'r Tables,
    context: &'r BindContext,
    config: &'r Config,
    variant: SyntaxVariant,
}

impl Request<'_> {
    /// Checks the correction invariants against the tree read before the
    /// corrections of binding; a regular expression read as a path is
    /// compared as the path it was read as.
    fn check_meaning(&self) -> Result<(), Error> {
        let mut before = self.document.clone();
        let readings: Vec<Edit> = self
            .applied
            .iter()
            .filter_map(|applied| {
                applied.reading.as_ref().map(|written| Edit {
                    span: applied.edit.span,
                    change: Change::Expr(Expr::Text {
                        v: written.clone(),
                        span: None,
                    }),
                })
            })
            .collect();
        write_edits(&mut before, readings.iter())?;
        let effecting = |name: &str| effecting_stage(self.bound, self.catalog, name);
        check_invariants(&InvariantInput {
            before: Some(&before),
            after: self.bound,
            corrections: self.corrections,
            base: self.context.base.as_deref(),
            tables: self.tables,
            effecting: &effecting,
        })
        .map_err(|violation| violation.to_error().with_stage(Stage::Bind))
    }

    /// Applies the budget and the policy of the correction classes.
    fn check_policy(&self, canonical: &str) -> Result<(), Error> {
        let kind = ProgramKind::of_bound(self.bound);
        let budget = Budget::from(&self.config.correction);
        // A relative path resolved against the call parameter `base` (`L23`) is
        // the documented use of `base`, not a repair of the program, so it
        // does not count against the budget.
        let counted = self
            .corrections
            .iter()
            .filter(|correction| correction.rule.to_string() != "L23")
            .count();
        if over_budget(counted, kind, &budget) {
            return Err(self.over_budget(kind, budget.limit(kind), canonical));
        }
        let general =
            Facts::new(&self.config.correction).structural(self.read.alternatives.is_empty(), true);
        let mut doubtful: Vec<&Correction> = self
            .lexical
            .iter()
            .filter(|correction| decide(correction.class, kind, &general) == Decision::Ambiguous)
            .collect();
        for applied in self.applied {
            let correction = &applied.correction;
            let facts =
                if correction.kind == CorrectionKind::Command && correction.class == Class::Fuzzy {
                    general.fuzzy(applied.effecting)
                } else if applied.reading.is_some() {
                    general.structural(self.read.alternatives.is_empty(), false)
                } else {
                    general
                };
            if decide(correction.class, kind, &facts) == Decision::Ambiguous
                && !is_sole_reading(applied)
            {
                doubtful.push(correction);
            }
        }
        match doubtful.first() {
            None => Ok(()),
            Some(first) => Err(self.ambiguous(first, canonical)),
        }
    }

    /// Creates the error of a program that exceeds the budget.
    fn over_budget(&self, kind: ProgramKind, limit: u32, canonical: &str) -> Error {
        let program = match kind {
            ProgramKind::Read => "a program that reads",
            ProgramKind::Effect => "a program that changes the world",
        };
        Error::new(
            ErrorCode::Ambiguous,
            format!(
                "the program needs {} corrections and {program} takes at most {limit}; send the corrected program",
                self.corrections.len()
            ),
        )
        .with_stage(Stage::Bind)
        .with_help(HELP)
        .with_candidate(ErrorCandidate {
            rank: 1,
            reference: None,
            program: canonical.to_owned(),
            why: Some("Applies every correction.".to_owned()),
        })
    }

    /// Creates the error of an ambiguous correction.
    fn ambiguous(&self, first: &Correction, canonical: &str) -> Error {
        let probable = self
            .corrections
            .iter()
            .filter(|correction| correction.class == Class::Probable)
            .count();
        let mut offered = vec![Candidate {
            program: canonical.to_owned(),
            why: format!("Reads `{}` as `{}`.", first.from, first.to),
            probable,
            targets: 0,
            distance: self.corrections.len(),
        }];
        offered.extend(self.alternative_programs(probable));
        let mut error = Error::new(
            ErrorCode::Ambiguous,
            format!(
                "the correction of `{}` to `{}` is not certain in this program; send one of the candidates",
                first.from, first.to
            ),
        )
        .with_stage(Stage::Bind)
        .with_found(first.from.clone())
        .with_help(HELP);
        if let Some(at) = first.at {
            error = error.with_at(At {
                line: Some(at.line),
                column: Some(at.column),
                length: at.length,
                stage: Some(Stage::Bind),
            });
        }
        for (position, candidate) in candidates::rank(offered).into_iter().enumerate() {
            error = error.with_candidate(ErrorCandidate {
                rank: u32::try_from(position + 1).unwrap_or(u32::MAX),
                reference: None,
                program: candidate.program,
                why: Some(candidate.why),
            });
        }
        error
    }

    /// For every correction with other readings, the whole programs with
    /// each other reading, which the caller can send as they are.
    fn program_alternatives(&self) -> Vec<(Correction, Vec<String>)> {
        self.applied
            .iter()
            .enumerate()
            .filter(|(_, applied)| !applied.alternatives.is_empty())
            .map(|(index, applied)| {
                let programs = applied
                    .alternatives
                    .iter()
                    .filter_map(|alternative| {
                        let mut edits: Vec<Edit> = self
                            .applied
                            .iter()
                            .map(|other| other.edit.clone())
                            .collect();
                        edits.get_mut(index)?.change = Change::Expr(alternative.clone());
                        let mut surface = self.document.clone();
                        write_edits(&mut surface, edits.iter()).ok()?;
                        print(&surface, self.variant).ok()
                    })
                    .collect();
                (applied.correction.clone(), programs)
            })
            .collect()
    }

    /// Programs with the other readings of the probable corrections, and
    /// the other readings of the lexical repairs.
    fn alternative_programs(&self, probable: usize) -> Vec<Candidate> {
        let mut programs = Vec::new();
        for (index, applied) in self.applied.iter().enumerate() {
            for (rank, alternative) in applied.alternatives.iter().enumerate() {
                let mut edits: Vec<Edit> = self
                    .applied
                    .iter()
                    .map(|other| other.edit.clone())
                    .collect();
                if let Some(edit) = edits.get_mut(index) {
                    edit.change = Change::Expr(alternative.clone());
                }
                let mut surface = self.document.clone();
                if write_edits(&mut surface, edits.iter()).is_err() {
                    continue;
                }
                if let Ok(program) = print(&surface, self.variant) {
                    programs.push(Candidate {
                        program,
                        why: format!(
                            "Reads `{}` as `{}`.",
                            applied.correction.from,
                            applied
                                .correction
                                .alternatives
                                .get(rank)
                                .cloned()
                                .unwrap_or_default()
                        ),
                        probable,
                        targets: u64::try_from(rank + 1).unwrap_or(u64::MAX),
                        distance: self.corrections.len(),
                    });
                }
            }
        }
        for (rank, reading) in self.read.alternatives.iter().enumerate() {
            if let Some(program) = self.corrected_reading(reading) {
                programs.push(Candidate {
                    program,
                    why: "Reads the program with another repair.".to_owned(),
                    probable,
                    targets: u64::try_from(rank + 1).unwrap_or(u64::MAX),
                    distance: reading.corrections.len(),
                });
            }
        }
        programs
    }

    /// Returns the text of the corrected reading, if there is one.
    fn corrected_reading(&self, reading: &Front) -> Option<String> {
        let corrector = Corrector::new(self.tables, &self.config.correction, &reading.source);
        let tree = bind_tree(
            &reading.document,
            self.catalog,
            self.context,
            &corrector,
            self.view,
            self.variant,
        )
        .ok()?;
        let mut surface = tree.document;
        write_edits(
            &mut surface,
            tree.applied.iter().map(|applied| &applied.edit),
        )
        .ok()?;
        print(&surface, self.variant).ok()
    }
}

/// Whether a command name is a changing or running stage of the program;
/// a name that is not a stage of the program is judged by the catalog.
fn effecting_stage(bound: &BoundDocument, catalog: &Catalog, name: &str) -> bool {
    let mut found = false;
    for pipeline in program_pipelines(&bound.program.statements) {
        for (stage, phase) in stage_phases(pipeline) {
            if stage == name {
                if matches!(phase, Phase::Mutate | Phase::Run) {
                    return true;
                }
                found = true;
            }
        }
    }
    !found && catalog.command(name).is_some_and(is_effecting)
}

/// The pipelines of the top level and of the `steps` blocks.
fn program_pipelines(statements: &[BoundStatement]) -> Vec<&BoundPipeline> {
    let mut found = Vec::new();
    for statement in statements {
        match statement {
            BoundStatement::Let(binding) => found.push(&binding.value),
            BoundStatement::Pipeline(pipeline) => found.push(pipeline),
            BoundStatement::Steps(steps) => found.extend(program_pipelines(&steps.body)),
            BoundStatement::Chain(chain) => found.extend(program_pipelines(&chain.items)),
            BoundStatement::With(block) => found.extend(program_pipelines(&block.body)),
            BoundStatement::Try(construct) => {
                found.extend(program_pipelines(&construct.body));
                if let Some(handler) = &construct.on_error {
                    found.extend(program_pipelines(&handler.body));
                }
                if let Some(body) = &construct.finally {
                    found.extend(program_pipelines(body));
                }
            }
            _ => {}
        }
    }
    found
}

/// Returns the names and phases of the stages of the pipeline.
fn stage_phases(pipeline: &BoundPipeline) -> impl Iterator<Item = (&str, Phase)> {
    let head = match &pipeline.head {
        BoundHead::Stage(stage) => Some(stage),
        _ => None,
    };
    head.into_iter()
        .chain(pipeline.stages.iter())
        .map(|stage| (stage.name.as_str(), stage.phase))
}

/// Binds the corrected surface tree without correction and checks that it
/// gives the tree bound with corrections.
fn check_rebinding(
    surface: &AstDocument,
    bound: &BoundDocument,
    catalog: &Catalog,
    context: &BindContext,
) -> Result<(), Error> {
    let rebound = bind_document(surface, catalog, context).map_err(|error| {
        internal(format!(
            "the corrected program does not bind: {}",
            error.error().message
        ))
    })?;
    let same = match (ast_hash(&rebound), ast_hash(bound)) {
        (Ok(left), Ok(right)) => left == right,
        _ => false,
    };
    if same {
        Ok(())
    } else {
        Err(internal(
            "the corrected program binds to another tree than the corrections",
        ))
    }
}

/// Moves the position of a binding error from the source of the reading to the
/// text as written.
fn error_as_written(mut error: Error, written: &impl Fn(TextPosition) -> TextPosition) -> Error {
    if let Some(at) = error.at.as_mut()
        && let (Some(line), Some(column)) = (at.line, at.column)
    {
        let moved = written(TextPosition {
            line,
            column,
            length: at.length,
        });
        at.line = Some(moved.line);
        at.column = Some(moved.column);
        at.length = moved.length;
    }
    error
}

/// Fragment of `text` at a position with a length.
fn fragment(text: &str, at: TextPosition) -> Option<&str> {
    let line = text
        .split('\n')
        .nth(usize::try_from(at.line.checked_sub(1)?).ok()?)?;
    let skip = usize::try_from(at.column.checked_sub(1)?).ok()?;
    let length = usize::try_from(at.length?).ok()?;
    let start = line.char_indices().nth(skip).map(|(offset, _)| offset)?;
    let end = line
        .get(start..)?
        .char_indices()
        .nth(length)
        .map_or(line.len(), |(offset, _)| start + offset);
    line.get(start..end)
}

/// Writes the text as written into a correction of a literal that the
/// reading quoted for its typed place (`10 megabytes` read as the text
/// `"10 megabytes"`).
fn unquote_prepared(correction: &mut Correction, text: &str) {
    let Some(written) = correction.at.and_then(|at| fragment(text, at)) else {
        return;
    };
    let quoted = correction.from.len() == written.len() + 2
        && correction.from.starts_with('"')
        && correction.from.ends_with('"')
        && correction.from.get(1..correction.from.len() - 1) == Some(written);
    if quoted {
        correction.from = written.to_owned();
    }
}

/// The lexical corrections and the corrections of binding, in the order of
/// their position, numbered.
fn merged(lexical: &[Correction], applied: &[Applied]) -> Vec<Correction> {
    let mut corrections: Vec<Correction> = lexical.to_vec();
    corrections.extend(applied.iter().map(|applied| applied.correction.clone()));
    corrections.sort_by_key(|correction| {
        correction
            .at
            .map_or((u32::MAX, u32::MAX), |at| (at.line, at.column))
    });
    number_corrections(&mut corrections);
    corrections
}

/// Prints the document in the variant.
fn print(document: &AstDocument, variant: SyntaxVariant) -> Result<String, Error> {
    try_print(document, variant)
        .map(|text| text.trim_end().to_owned())
        .map_err(|error| {
            internal(format!(
                "the corrected program cannot be printed: {error:?}"
            ))
        })
}

/// Creates the internal error of a correction.
fn internal(problem: impl Into<String>) -> Error {
    Error::new(
        ErrorCode::InternalCorrection,
        "correction would change the meaning of the program; nothing was run",
    )
    .with_stage(Stage::Bind)
    .with_problem(problem)
    .with_help(HELP)
}

/// Writes the edits into a surface tree; every distinct edit must find its
/// node.
fn write_edits<'e>(
    document: &mut AstDocument,
    edits: impl Iterator<Item = &'e Edit>,
) -> Result<(), Error> {
    let mut unique: Vec<&Edit> = Vec::new();
    for edit in edits {
        if edit.span.is_none() {
            return Err(internal("a correction has no position in the program"));
        }
        if !unique.contains(&edit) {
            unique.push(edit);
        }
    }
    if unique.is_empty() {
        return Ok(());
    }
    let mut editor = Editor {
        placed: vec![false; unique.len()],
        edits: unique,
    };
    editor.statements(&mut document.program.statements);
    if editor.placed.iter().all(|placed| *placed) {
        Ok(())
    } else {
        Err(internal(
            "a correction could not be written into the program",
        ))
    }
}

/// Places edits on the surface nodes with their spans.
struct Editor<'e> {
    edits: Vec<&'e Edit>,
    placed: Vec<bool>,
}

impl Editor<'_> {
    /// Writes the edits into the statements, the blocks of the constructs
    /// included.
    fn statements(&mut self, statements: &mut [Statement]) {
        for statement in statements {
            match statement {
                Statement::Let(binding) => self.pipeline(&mut binding.value),
                Statement::Pipeline(pipeline) => self.pipeline(pipeline),
                Statement::When(construct) => {
                    for branch in &mut construct.branches {
                        self.expr(&mut branch.cond);
                        self.statements(&mut branch.body);
                    }
                    if let Some(body) = &mut construct.otherwise {
                        self.statements(body);
                    }
                }
                Statement::Each(construct) => {
                    self.expr(&mut construct.source);
                    self.statements(&mut construct.body);
                }
                Statement::Repeat(construct) => self.statements(&mut construct.body),
                Statement::While(construct) => {
                    self.expr(&mut construct.cond);
                    self.statements(&mut construct.body);
                }
                Statement::Steps(construct) => self.statements(&mut construct.body),
                Statement::Define(construct) => self.statements(&mut construct.body),
                Statement::Chain(construct) => self.statements(&mut construct.items),
                Statement::Try(construct) => {
                    self.statements(&mut construct.body);
                    if let Some(handler) = &mut construct.on_error {
                        self.statements(&mut handler.body);
                    }
                    if let Some(body) = &mut construct.finally {
                        self.statements(body);
                    }
                }
                Statement::OnExit(construct) => self.statements(&mut construct.body),
                Statement::OnSignal(construct) => self.statements(&mut construct.body),
                Statement::With(construct) => self.statements(&mut construct.body),
                Statement::Return(construct) => {
                    if let Some(value) = &mut construct.value {
                        self.expr(value);
                    }
                }
                Statement::Exit(construct) => {
                    if let Some(code) = &mut construct.code {
                        self.expr(code);
                    }
                }
                _ => {}
            }
        }
    }

    /// Takes the first edit not yet placed at the span whose change fits.
    fn take(
        &mut self,
        span: Option<nurt_contracts::ast::Span>,
        fits: impl Fn(&Change) -> bool,
    ) -> Option<Change> {
        let span = span?;
        let position = self
            .edits
            .iter()
            .zip(&self.placed)
            .position(|(edit, placed)| !placed && edit.span == Some(span) && fits(&edit.change))?;
        if let Some(flag) = self.placed.get_mut(position) {
            *flag = true;
        }
        self.edits.get(position).map(|edit| edit.change.clone())
    }

    /// Applies the corrections to the pipeline.
    fn pipeline(&mut self, pipeline: &mut Pipeline) {
        match &mut pipeline.head {
            Head::Stage(stage) => self.stage(stage),
            Head::Ref(reference) => self.reference(reference),
            _ => {}
        }
        for stage in &mut pipeline.stages {
            self.stage(stage);
        }
    }

    /// Applies the corrections to the stage.
    fn stage(&mut self, stage: &mut SurfaceStage) {
        if let Some(Change::Elevate {
            index,
            command,
            extra,
        }) = self.take(stage.span, |change| {
            matches!(change, Change::Elevate { .. })
        }) {
            if let Some(arg) = stage.args.get_mut(index) {
                arg.value = command;
            }
            stage.args.extend(extra);
        }
        if let Some(Change::Command(name)) =
            self.take(stage.span, |change| matches!(change, Change::Command(_)))
        {
            stage.name = name;
        }
        if let Some(Change::Synonym { name, extra }) = self.take(stage.span, |change| {
            matches!(change, Change::Synonym { .. })
        }) {
            stage.name = name;
            stage.args.extend(extra);
        }
        for arg in &mut stage.args {
            if arg.name.is_some()
                && let Some(Change::Param(name)) =
                    self.take(arg.span, |change| matches!(change, Change::Param(_)))
            {
                arg.name = Some(name);
            }
            self.expr(&mut arg.value);
        }
    }

    /// Applies the corrections to the reference.
    fn reference(&mut self, reference: &mut Ref) {
        if let Some(Change::Ref(name)) =
            self.take(reference.span, |change| matches!(change, Change::Ref(_)))
        {
            reference.name = name;
        }
    }

    /// Applies the corrections to the expression.
    fn expr(&mut self, expr: &mut Expr) {
        if let Some(Change::Expr(replacement)) =
            self.take(expr_span(expr), |change| matches!(change, Change::Expr(_)))
        {
            *expr = replacement;
            return;
        }
        match expr {
            Expr::Ref(reference) => self.reference(reference),
            Expr::Call {
                function,
                args,
                span,
                ..
            } => {
                if let Some(Change::Function(name)) =
                    self.take(*span, |change| matches!(change, Change::Function(_)))
                {
                    *function = name;
                }
                for arg in args {
                    self.expr(arg);
                }
            }
            Expr::List { items, .. } => {
                for item in items {
                    self.expr(item);
                }
            }
            Expr::Map { entries, .. } => {
                for entry in entries {
                    self.expr(&mut entry.v);
                }
            }
            Expr::Spread { x, .. } | Expr::Un { x, .. } => self.expr(x),
            Expr::Field { of: Some(of), .. } => self.expr(of),
            Expr::Bin { l, r, .. } => {
                self.expr(l);
                self.expr(r);
            }
            Expr::Sub { p, .. } => self.pipeline(p),
            _ => {}
        }
    }
}

/// View of the catalog needed by the lexical correction rules.
struct CommandView<'c> {
    catalog: &'c Catalog,
    programs: &'c Programs,
    names: Vec<&'c str>,
}

impl<'c> CommandView<'c> {
    /// Creates the view of the catalog and the programs.
    fn new(catalog: &'c Catalog, programs: &'c Programs) -> Self {
        Self {
            catalog,
            programs,
            names: catalog
                .commands()
                .iter()
                .map(|command| command.name.as_str())
                .collect(),
        }
    }
}

impl CatalogView for CommandView<'_> {
    /// Reports whether the name is a command.
    fn is_command(&self, name: &str) -> bool {
        self.catalog.command(name).is_some()
    }

    /// Returns the names of the commands.
    fn command_names(&self) -> &[&str] {
        &self.names
    }

    /// Reports whether the command changes state.
    fn is_mutating(&self, name: &str) -> bool {
        self.catalog.command(name).is_some_and(is_effecting)
    }

    /// Reports whether the name is a program.
    fn is_program(&self, name: &str) -> bool {
        self.programs.contains(name)
    }

    /// Reports whether the command takes an argument of the shape at the position.
    fn can_take_argument(&self, command: &str, position: usize, shape: ArgumentShape) -> bool {
        let Some(spec) = self.catalog.command(command) else {
            return false;
        };
        let signature: Vec<&str> = spec
            .positional()
            .into_iter()
            .map(|param| param.name.as_str())
            .collect();
        std::iter::once(signature)
            .chain(
                spec.forms
                    .iter()
                    .map(|form| form.positional.iter().map(String::as_str).collect()),
            )
            .any(|names| {
                positional_at(&names, position, |name| spec.param(name))
                    .is_some_and(|param| takes(&param.ty, shape))
            })
    }
}

/// Parameter that receives the positional argument at `position`: the
/// parameter at that place, or the last one when it is repeated and collects
/// every further argument (`select FIELDS...`).
fn positional_at<'a>(
    names: &[&str],
    position: usize,
    param: impl Fn(&str) -> Option<&'a ParamSpec>,
) -> Option<&'a ParamSpec> {
    if let Some(name) = names.get(position) {
        return param(name);
    }
    names
        .last()
        .and_then(|name| param(name))
        .filter(|last| last.repeated)
}

/// Whether a value of the shape fits a place of the type.
fn takes(ty: &ParamType, shape: ArgumentShape) -> bool {
    match ty {
        ParamType::Scalar(scalar) => scalar_takes(*scalar, shape),
        ParamType::Enum(_) => shape == ArgumentShape::Word,
        ParamType::List(inner) => takes(inner, shape),
        ParamType::Union(alternatives) => alternatives
            .iter()
            .any(|alternative| takes(alternative, shape)),
        _ => false,
    }
}

/// Reports whether the scalar type takes an argument of the shape.
fn scalar_takes(scalar: ScalarType, shape: ArgumentShape) -> bool {
    use ScalarType as S;
    let open = matches!(scalar, S::Any | S::Expression);
    open || match shape {
        ArgumentShape::Word => matches!(
            scalar,
            S::Field | S::Pipeline | S::NamedExpression | S::Bool
        ),
        ArgumentShape::Text => matches!(
            scalar,
            S::Text
                | S::Bytes
                | S::Path
                | S::Glob
                | S::Key
                | S::Instant
                | S::Percent
                | S::Size
                | S::Duration
        ),
        ArgumentShape::Regex => scalar == S::Regex,
        ArgumentShape::Number => matches!(
            scalar,
            S::Int | S::Number | S::Size | S::Duration | S::Range | S::Percent
        ),
        ArgumentShape::Integer => matches!(scalar, S::Int | S::Number | S::Range),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use nurt_contracts::ast::{Arg, Program, Span};

    use super::*;

    /// Creates a span for the tests.
    fn span(column: u32, end_column: u32) -> Option<Span> {
        Some(Span {
            line: 1,
            column,
            end_line: 1,
            end_column,
        })
    }

    /// Creates the document used by the tests.
    fn document() -> AstDocument {
        let stage = SurfaceStage {
            name: "sotr".to_owned(),
            args: vec![Arg {
                name: Some("ordr".to_owned()),
                value: Expr::Ident {
                    v: "decs".to_owned(),
                    span: span(18, 22),
                },
                span: span(12, 22),
            }],
            span: span(1, 22),
        };
        AstDocument::new(Program {
            statements: vec![Statement::Pipeline(Pipeline {
                head: Head::Stage(stage),
                stages: Vec::new(),
                span: span(1, 22),
            })],
        })
    }

    /// Covers the case: writes names and values at their spans.
    #[test]
    fn writes_names_and_values_at_their_spans() {
        let mut tree = document();
        let edits = [
            Edit {
                span: span(1, 22),
                change: Change::Command("sort".to_owned()),
            },
            Edit {
                span: span(12, 22),
                change: Change::Param("order".to_owned()),
            },
            Edit {
                span: span(18, 22),
                change: Change::Expr(Expr::Ident {
                    v: "desc".to_owned(),
                    span: None,
                }),
            },
        ];
        write_edits(&mut tree, edits.iter()).unwrap();
        let printed = print(&tree, SyntaxVariant::A).unwrap();
        assert_eq!(printed, "sort order: desc");
    }

    /// Covers the case: rejects an edit without its node.
    #[test]
    fn rejects_an_edit_without_its_node() {
        let mut tree = document();
        let edits = [Edit {
            span: span(30, 32),
            change: Change::Command("sort".to_owned()),
        }];
        let error = write_edits(&mut tree, edits.iter()).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InternalCorrection);
        let unplaced = [Edit {
            span: None,
            change: Change::Command("sort".to_owned()),
        }];
        assert!(write_edits(&mut tree, unplaced.iter()).is_err());
    }

    /// Covers the case: matches argument shapes to types.
    #[test]
    fn matches_argument_shapes_to_types() {
        let path: ParamType = "path".parse().unwrap();
        let pattern: ParamType = "text | regex".parse().unwrap();
        let order: ParamType = "enum(asc|desc)".parse().unwrap();
        assert!(takes(&path, ArgumentShape::Text));
        assert!(!takes(&path, ArgumentShape::Word));
        assert!(takes(&pattern, ArgumentShape::Regex));
        assert!(takes(&order, ArgumentShape::Word));
        assert!(!takes(&order, ArgumentShape::Number));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
