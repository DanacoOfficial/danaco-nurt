// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-correct::policy
// Responsibility:   Policy that decides whether a correction is applied.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Policy that decides whether a correction is applied.
//!
//! | Class | Reading program | Program that changes the world or runs a program |
//! |---|---|---|
//! | C | apply, show | apply, show |
//! | S | apply, show | apply when the structure is unambiguous and literal bytes are unchanged; otherwise `E_AMBIGUOUS` |
//! | F | apply, show | apply when the name is not an effecting stage; the name of an effecting stage is not applied: `E_AMBIGUOUS` with the corrected program as the candidate |
//! | P | apply the fixed-priority interpretation, show at most three alternatives | do not apply: `E_AMBIGUOUS` with ranked candidates |
//!
//! The number of corrections of one program is limited by [`Budget`]; a
//! program over budget is not run and `E_AMBIGUOUS` carries its full
//! canonical form as the single candidate.

use std::collections::HashMap;
use std::fmt;

use nurt_contracts::ast::{
    AstDocument, Expr, Head, Pipeline, Stage, Statement, is_block_verify, verified_script_head,
};
use nurt_contracts::bound::{
    BoundArg, BoundDocument, BoundExpr, BoundHead, BoundPipeline, BoundStage, BoundStatement, Phase,
};
use nurt_contracts::config::CorrectionConfig;
use nurt_contracts::error::{Error, ErrorCode};
use nurt_contracts::kinds::{Category, EffectKind};
use nurt_contracts::spec::StageSpec;

pub use nurt_contracts::report::CorrectionClass as Class;

use crate::distance::fold;
use crate::lexical::Rule;
use crate::lexical::paths::written_pattern;
use crate::record::{Correction, CorrectionKind, RuleId};
use crate::tables::Tables;
use crate::types::{self, Outcome, Written};

/// Default correction budget of a reading program (`correction.max_read`).
pub const DEFAULT_MAX_READ: u32 = 8;

/// Default correction budget of a changing program (`correction.max_effect`).
pub const DEFAULT_MAX_EFFECT: u32 = 4;

/// Largest number of alternatives shown for a probable correction of a
/// reading program.
pub const MAX_ALTERNATIVES: usize = 3;

/// Whether a program only reads or changes the world.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProgramKind {
    /// No stage of phase `mutate` or `run`.
    Read,
    /// A stage of phase `mutate` or `run`.
    Effect,
}

impl ProgramKind {
    /// Kind of a program with stages of the given phases.
    ///
    /// # Examples
    ///
    /// ```
    /// use nurt_contracts::bound::Phase;
    /// use nurt_correct::policy::ProgramKind;
    ///
    /// assert_eq!(ProgramKind::from_phases([Phase::Source, Phase::Transform]), ProgramKind::Read);
    /// assert_eq!(ProgramKind::from_phases([Phase::Source, Phase::Mutate]), ProgramKind::Effect);
    /// ```
    /// The example shows the use of `from_phases`.
    #[must_use]
    pub fn from_phases(phases: impl IntoIterator<Item = Phase>) -> Self {
        if phases
            .into_iter()
            .any(|phase| matches!(phase, Phase::Mutate | Phase::Run))
        {
            Self::Effect
        } else {
            Self::Read
        }
    }

    /// Kind of a bound program, from the phases of its top-level stages.
    #[must_use]
    pub fn of_bound(document: &BoundDocument) -> Self {
        let pipelines = bound_pipelines(&document.program.statements);
        Self::from_phases(pipelines.into_iter().flat_map(phases))
    }
}

/// Returns the phases of the pipeline.
fn phases(pipeline: &BoundPipeline) -> impl Iterator<Item = Phase> + '_ {
    let head = match &pipeline.head {
        BoundHead::Stage(stage) => Some(stage.phase),
        _ => None,
    };
    head.into_iter()
        .chain(pipeline.stages.iter().map(|stage| stage.phase))
}

/// Whether a catalog command changes the world or runs a program.
///
/// A command is effecting when its category is `change` or `run`, or when its
/// effect or the effect of any of its actions is other than `read` (this
/// covers `undo`, `redo` and the service actions).
#[must_use]
pub fn is_effecting(spec: &StageSpec) -> bool {
    matches!(spec.category, Category::Change | Category::Run)
        || spec.effect != EffectKind::Read
        || spec
            .effects
            .iter()
            .any(|action| action.effect != EffectKind::Read)
}

/// Facts about one correction that the policy needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Facts {
    /// Key `correction.enabled`.
    pub enabled: bool,
    /// The structure of the corrected program is unambiguous (class S).
    pub structure_unambiguous: bool,
    /// The bytes of every literal are unchanged (class S).
    pub literals_unchanged: bool,
    /// The corrected name is the name of an effecting stage (class F).
    pub effecting_name: bool,
}

impl Facts {
    /// Facts of a correction with no structural doubt and no effecting name.
    #[must_use]
    pub fn new(config: &CorrectionConfig) -> Self {
        Self {
            enabled: config.enabled,
            ..Self::default()
        }
    }

    /// Facts of a fuzzy name correction.
    #[must_use]
    pub fn fuzzy(mut self, effecting_name: bool) -> Self {
        self.effecting_name = effecting_name;
        self
    }

    /// Facts of a structural correction.
    #[must_use]
    pub fn structural(mut self, structure_unambiguous: bool, literals_unchanged: bool) -> Self {
        self.structure_unambiguous = structure_unambiguous;
        self.literals_unchanged = literals_unchanged;
        self
    }
}

impl Default for Facts {
    /// Returns the default policy.
    fn default() -> Self {
        Self {
            enabled: true,
            structure_unambiguous: true,
            literals_unchanged: true,
            effecting_name: false,
        }
    }
}

/// Decision of the policy for one correction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Decision {
    /// Apply the correction and show it.
    Apply,
    /// Apply the fixed-priority interpretation, show it and list at most
    /// [`MAX_ALTERNATIVES`] alternatives.
    ApplyWithAlternatives,
    /// Do not run; return `E_AMBIGUOUS` with ranked candidates.
    Ambiguous,
    /// Correction is disabled; report the original error.
    Disabled,
}

/// Decides how a correction of `class` is handled in a program of kind
/// `program`.
///
/// # Examples
///
/// ```
/// use nurt_correct::policy::{Class, Decision, Facts, ProgramKind, decide};
///
/// let facts = Facts::default();
/// assert_eq!(decide(Class::Probable, ProgramKind::Read, &facts), Decision::ApplyWithAlternatives);
/// assert_eq!(decide(Class::Probable, ProgramKind::Effect, &facts), Decision::Ambiguous);
/// let renamed = facts.fuzzy(true);
/// assert_eq!(decide(Class::Fuzzy, ProgramKind::Effect, &renamed), Decision::Ambiguous);
/// ```
/// The example shows the use of `decide`.
#[must_use]
pub fn decide(class: Class, program: ProgramKind, facts: &Facts) -> Decision {
    if !facts.enabled {
        return Decision::Disabled;
    }
    match (class, program) {
        (Class::Fuzzy, _) if facts.effecting_name => Decision::Ambiguous,
        (Class::Certain, _) | (Class::Structural | Class::Fuzzy, ProgramKind::Read) => {
            Decision::Apply
        }
        (Class::Probable, ProgramKind::Read) => Decision::ApplyWithAlternatives,
        (Class::Structural, ProgramKind::Effect) => {
            if facts.structure_unambiguous && facts.literals_unchanged {
                Decision::Apply
            } else {
                Decision::Ambiguous
            }
        }
        (Class::Fuzzy, ProgramKind::Effect) => Decision::Apply,
        _ => Decision::Ambiguous,
    }
}

/// Largest number of corrections of one program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Budget {
    /// Key `correction.max_read`.
    pub max_read: u32,
    /// Key `correction.max_effect`.
    pub max_effect: u32,
}

impl Budget {
    /// Budget of a program of the given kind.
    #[must_use]
    pub const fn limit(&self, program: ProgramKind) -> u32 {
        match program {
            ProgramKind::Read => self.max_read,
            ProgramKind::Effect => self.max_effect,
        }
    }
}

impl Default for Budget {
    /// Returns the default budgets.
    fn default() -> Self {
        Self {
            max_read: DEFAULT_MAX_READ,
            max_effect: DEFAULT_MAX_EFFECT,
        }
    }
}

impl From<&CorrectionConfig> for Budget {
    /// Builds the budgets from the configuration.
    fn from(config: &CorrectionConfig) -> Self {
        Self {
            max_read: config.max_read,
            max_effect: config.max_effect,
        }
    }
}

/// Whether `count` corrections exceed the budget of a program of kind
/// `program`.
///
/// # Examples
///
/// ```
/// use nurt_correct::policy::{Budget, ProgramKind, over_budget};
///
/// let budget = Budget::default();
/// assert!(!over_budget(8, ProgramKind::Read, &budget));
/// assert!(over_budget(5, ProgramKind::Effect, &budget));
/// ```
/// The example shows the use of `over_budget`.
#[must_use]
pub fn over_budget(count: usize, program: ProgramKind, budget: &Budget) -> bool {
    count > usize::try_from(budget.limit(program)).unwrap_or(usize::MAX)
}

/// Stages that select the targets of a change.
pub const SELECTING_STAGES: [&str; 5] = ["find", "list", "search", "filter", "assert"];

/// Stages whose integer arguments are never changed by correction.
pub const COUNTING_STAGES: [&str; 4] = ["assert", "first", "last", "skip"];

/// Parameters whose numbers are never changed by correction.
pub const NUMBER_PARAMS: [&str; 3] = ["depth", "limit", "timeout"];

/// Parameters that select the mode of an effect; `type` is one of them in
/// `create` only.
pub const MODE_PARAMS: [&str; 3] = ["mode", "on_conflict", "recursive"];

const CREATE_STAGE: &str = "create";
const TYPE_PARAM: &str = "type";

/// A correction invariant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Invariant {
    /// The bytes of path, glob, regular expression and replacement literals
    /// are kept, apart from the separator, repeated and trailing slashes and
    /// the case of a drive letter.
    LiteralBytes,
    /// The numbers of counting stages, ranges, `depth`, `limit` and
    /// `timeout` are kept.
    Numbers,
    /// No stage that selects targets is added, removed or replaced.
    Targets,
    /// The kind of the changing stage is kept and no effect is added or
    /// removed.
    EffectKind,
    /// Mode parameters come from the program or from an exact or table
    /// correction, never from a guess.
    ModeParameters,
    /// Relative paths are resolved only against an explicit base.
    Base,
}

impl Invariant {
    /// Number of the invariant, from 1 to 6.
    #[must_use]
    pub const fn number(self) -> u8 {
        match self {
            Self::LiteralBytes => 1,
            Self::Numbers => 2,
            Self::Targets => 3,
            Self::EffectKind => 4,
            Self::ModeParameters => 5,
            Self::Base => 6,
        }
    }
}

/// A correction that would change the meaning of the program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvariantViolation {
    /// Invariant broken.
    pub invariant: Invariant,
    /// What changed.
    pub detail: String,
}

impl InvariantViolation {
    /// Creates a violation of the invariant with the detail.
    fn new(invariant: Invariant, detail: impl Into<String>) -> Self {
        Self {
            invariant,
            detail: detail.into(),
        }
    }

    /// The `E_INTERNAL_CORRECTION` error returned instead of running the
    /// program.
    #[must_use]
    pub fn to_error(&self) -> Error {
        Error::new(
            ErrorCode::InternalCorrection,
            "correction would change the meaning of the program; nothing was run",
        )
        .with_problem(self.detail.clone())
        .with_help("corrections")
    }
}

impl fmt::Display for InvariantViolation {
    /// Writes the detail of the violation.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.detail)
    }
}

impl std::error::Error for InvariantViolation {}

/// Input of [`check_invariants`].
#[derive(Clone, Copy)]
pub struct InvariantInput<'a> {
    /// Surface tree of the program before name, type and value correction;
    /// absent for a program received as a tree.
    pub before: Option<&'a AstDocument>,
    /// Bound tree after correction.
    pub after: &'a BoundDocument,
    /// Corrections applied.
    pub corrections: &'a [Correction],
    /// Explicit base of relative paths.
    pub base: Option<&'a str>,
    /// Correction tables, for literals rewritten by type rules.
    pub tables: &'a Tables,
    /// Whether a command name is a command that changes the world or runs
    /// a program.
    pub effecting: &'a dyn Fn(&str) -> bool,
}

/// Checks that the corrections of a program keep its meaning.
///
/// The check compares the surface tree before correction with the bound
/// tree after it: literal bytes, protected numbers, the stages that select
/// targets, the changing stages, the mode parameters and the base of
/// relative paths. Arguments filled from catalog defaults are not
/// corrections and are not checked.
///
/// # Errors
///
/// Returns the first [`InvariantViolation`] found; the caller converts it
/// with [`InvariantViolation::to_error`] and does not run the program.
pub fn check_invariants(input: &InvariantInput<'_>) -> Result<(), InvariantViolation> {
    check_renamed_effects(input)?;
    let Some(before) = input.before else {
        return Ok(());
    };
    let before = SurfaceFacts::collect(before, input);
    let after = BoundFacts::collect(input.after);
    check_stages(&before, &after, input)?;
    check_literals(&before, &after, input.base)?;
    check_numbers(&before, &after)?;
    check_modes(&before, &after, input)
}

/// Result of comparing a written path with its bound form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathCheck {
    /// Only the allowed rewrites were made.
    Preserved,
    /// A relative path was resolved without an explicit base.
    BaseChosen,
    /// The path was changed.
    Changed,
}

/// Compares the path `written` in the program with the path `bound` after
/// correction.
///
/// The allowed rewrites are `\` to `/`, repeated `/` to one (except the `//`
/// of a UNC path, which binding keeps only on Windows: elsewhere a leading
/// `//` names the root), removal of a trailing `/` (except of a root), an
/// upper-case drive letter, removal of a `.` segment and of a `..` segment
/// together with the segment it leaves (as binding does), resolution of a
/// relative path against an explicit `base`, and resolution of `~` to a home
/// directory. The case of path segments is never changed.
///
/// # Examples
///
/// ```
/// use nurt_correct::policy::{PathCheck, path_check};
///
/// assert_eq!(path_check("c:\\proj\\src\\", "C:/proj/src", None), PathCheck::Preserved);
/// assert_eq!(path_check("./src", "/srv/app/src", Some("/srv/app")), PathCheck::Preserved);
/// assert_eq!(path_check("src", "/srv/app/src", None), PathCheck::BaseChosen);
/// assert_eq!(path_check("./f.txt", "f.txt", Some("/srv/app")), PathCheck::Preserved);
/// assert_eq!(path_check("f.txt", "g.txt", None), PathCheck::Changed);
/// assert_eq!(path_check("/srv/app/../app/src", "/srv/app/src", None), PathCheck::Preserved);
/// assert_eq!(path_check("/Srv/App", "/srv/app", None), PathCheck::Changed);
/// assert_eq!(path_check("//srv/app", "/srv/app", None), PathCheck::Preserved);
/// ```
/// The example shows the use of `path_check`.
#[must_use]
pub fn path_check(written: &str, bound: &str, base: Option<&str>) -> PathCheck {
    let normalized = normalize_path(written);
    if is_absolute(&normalized) {
        return if same_path(&normalized, bound) {
            PathCheck::Preserved
        } else {
            PathCheck::Changed
        };
    }
    // Only `~` and `~/…` name the home directory; binding reads `~name` as a
    // relative path (a file such as `~$report.docx`).
    if let Some(home) = normalized
        .strip_prefix('~')
        .filter(|home| home.is_empty() || home.starts_with('/'))
    {
        let tail = home.trim_start_matches('/');
        let preserved =
            is_absolute(bound) && (tail.is_empty() || bound.ends_with(&format!("/{tail}")));
        return if preserved {
            PathCheck::Preserved
        } else {
            PathCheck::Changed
        };
    }
    let relative = strip_current(&normalized);
    // A path that binding keeps relative, such as a path inside the
    // repository of a `git.*` command, is preserved when it names the same
    // relative path; the base does not apply to it.
    if !is_absolute(bound) {
        return if strip_current(&normalize_path(bound)) == relative {
            PathCheck::Preserved
        } else {
            PathCheck::Changed
        };
    }
    match base {
        Some(base) => {
            if same_path(&normalize_path(&format!("{base}/{relative}")), bound) {
                PathCheck::Preserved
            } else {
                PathCheck::Changed
            }
        }
        None if bound.ends_with(&format!("/{relative}")) => PathCheck::BaseChosen,
        None => PathCheck::Changed,
    }
}

/// Whether the written path names the bound path, as written or with its
/// `..` segments removed. A written path that starts with `//` is a share on
/// Windows and the root on other systems, where binding writes it with one
/// `/`, so both readings name it.
fn same_path(written: &str, bound: &str) -> bool {
    let rooted = written
        .strip_prefix('/')
        .filter(|rest| rest.starts_with('/'));
    [Some(written), rooted]
        .into_iter()
        .flatten()
        .any(|written| written == bound || collapse_parent_segments(written) == bound)
}

/// Removes the `.` segments of a path and the `..` segments together with the
/// segment each one leaves, as binding does, so that a relative path resolved
/// against a base compares equal to the bound path; `..` above the root stays
/// at the root.
fn collapse_parent_segments(path: &str) -> String {
    if !path
        .split('/')
        .any(|segment| segment == ".." || segment == ".")
    {
        return path.to_owned();
    }
    let rooted = path.starts_with('/');
    let mut kept: Vec<&str> = Vec::new();
    for segment in path.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                if kept.last().is_some_and(|last| !last.ends_with(':')) {
                    kept.pop();
                }
            }
            other => kept.push(other),
        }
    }
    let joined = kept.join("/");
    if rooted { format!("/{joined}") } else { joined }
}

/// Returns the path without the leading current directory segments.
fn strip_current(path: &str) -> &str {
    let mut rest = path;
    while let Some(stripped) = rest.strip_prefix("./") {
        rest = stripped;
    }
    if rest == "." { "" } else { rest }
}

/// Reports whether the path starts with a drive letter.
fn has_drive(path: &str) -> bool {
    let bytes = path.as_bytes();
    matches!(bytes, [letter, b':', ..] if letter.is_ascii_alphabetic())
}

/// Reports whether the path is absolute.
fn is_absolute(path: &str) -> bool {
    path.starts_with('/')
        || (has_drive(path) && path.as_bytes().get(2) == Some(&b'/'))
        || is_scheme(path)
}

/// Reports whether the path starts with a scheme.
fn is_scheme(path: &str) -> bool {
    path.split_once(":/").is_some_and(|(scheme, _)| {
        scheme.len() > 1 && scheme.bytes().all(|b| b.is_ascii_lowercase())
    })
}

/// Returns the normalized form of the path.
fn normalize_path(path: &str) -> String {
    let slashed = path.replace('\\', "/");
    let unc = slashed.starts_with("//");
    let mut out = String::with_capacity(slashed.len());
    for c in slashed.chars() {
        if c == '/' && out.ends_with('/') && !(unc && out.len() == 1) {
            continue;
        }
        out.push(c);
    }
    if has_drive(&out) {
        let drive = out[..1].to_ascii_uppercase();
        out.replace_range(..1, &drive);
    }
    let root = if has_drive(&out) { 3 } else { 1 };
    while out.len() > root && out.ends_with('/') && !(unc && out.len() <= 2) {
        out.pop();
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LiteralKind {
    Path,
    Glob,
    Regex,
    Text,
}

#[derive(Debug, Default)]
struct SurfaceFacts {
    texts: Vec<String>,
    ints: Vec<i64>,
    durations: Vec<u64>,
    pipelines: Vec<Vec<String>>,
}

impl SurfaceFacts {
    /// Collects the facts of the surface document.
    fn collect(document: &AstDocument, input: &InvariantInput<'_>) -> Self {
        let renames = command_renames(input.corrections);
        let mut facts = Self::default();
        for pipeline in surface_pipelines(&document.program.statements) {
            let mut names: Vec<String> = Vec::new();
            for stage in surface_stages(pipeline) {
                let name = rename(&renames, &stage.name);
                // The binder moves a `run` that reads the output of the
                // previous `run` into the pipe of that `run`, so both are
                // one changing stage.
                if name == "run"
                    && names.last().is_some_and(|last| last == "run")
                    && is_pipe_link(stage)
                {
                    continue;
                }
                names.push(name);
            }
            facts.pipelines.push(names);
            facts.walk_pipeline(pipeline);
        }
        // A bare word whose case the lexical rules folded is written in the
        // program as it was typed; a text read from it (`L25`) keeps that
        // form, so the written form counts as a literal of the program.
        let folding = [RuleId::L03, RuleId::L04];
        facts.texts.extend(
            input
                .corrections
                .iter()
                .filter(|correction| {
                    correction.kind == CorrectionKind::Value && folding.contains(&correction.rule)
                })
                .map(|correction| correction.from.clone()),
        );
        // A text read as a regular expression (`L24`) becomes the characters
        // between its quotes; the tree holds the text decoded, which differs
        // when the text also has an escape of the language (`"\\\d+"`).
        let escapes = Rule::L24.rule_id();
        facts.texts.extend(
            input
                .corrections
                .iter()
                .filter(|correction| {
                    correction.kind == CorrectionKind::Regex && correction.rule == escapes
                })
                .filter_map(|correction| written_pattern(&correction.from)),
        );
        facts.add_text_numbers(input.tables);
        facts
    }

    /// Walks the stages of the pipeline.
    fn walk_pipeline(&mut self, pipeline: &Pipeline) {
        for stage in surface_stages(pipeline) {
            for arg in &stage.args {
                self.walk(&arg.value);
            }
        }
    }

    /// Walks the expression and collects its facts.
    fn walk(&mut self, expr: &Expr) {
        match expr {
            Expr::Text { v, .. } | Expr::Ident { v, .. } | Expr::Regex { v, .. } => {
                self.texts.push(v.clone())
            }
            Expr::Int { v, .. } => self.ints.push(*v),
            Expr::Num { v, .. } => self.add_number(*v),
            Expr::Bool { v, .. } => self.texts.push(v.to_string()),
            Expr::Dur { v, .. } => self.durations.push(*v),
            Expr::Range { lo, hi, .. } => self.ints.extend(lo.iter().chain(hi.iter())),
            Expr::List { items, .. } => items.iter().for_each(|item| self.walk(item)),
            Expr::Map { entries, .. } => entries.iter().for_each(|entry| self.walk(&entry.v)),
            Expr::Spread { x, .. } | Expr::Un { x, .. } => self.walk(x),
            Expr::Field { of: Some(of), .. } => self.walk(of),
            Expr::Call { args, .. } => args.iter().for_each(|arg| self.walk(arg)),
            Expr::Bin { l, r, .. } => {
                self.walk(l);
                self.walk(r);
            }
            Expr::Sub { p, .. } => self.walk_pipeline(p),
            _ => {}
        }
    }

    /// Keeps a number with a zero fraction as an integer; the range check
    /// makes the conversion exact.
    fn add_number(&mut self, value: f64) {
        if value.fract() == 0.0 && value.abs() < I64_LIMIT {
            self.ints.push(num_traits::AsPrimitive::<i64>::as_(value));
        }
    }

    /// Adds the numbers that the texts contain. An integer is read as from a
    /// quoted text, so that a plain one (`"5"`, which `T05` converts) counts.
    fn add_text_numbers(&mut self, tables: &Tables) {
        for text in &self.texts {
            for outcome in [
                types::integer(Written::quoted(text)),
                types::range(Written::bare(text)),
                types::duration(Written::quoted(text), tables),
            ] {
                if let Outcome::Converted(converted) = outcome {
                    match converted.value {
                        BoundExpr::Int { v } => self.ints.push(v),
                        BoundExpr::Range { lo, hi } => self.ints.extend(lo.iter().chain(hi.iter())),
                        BoundExpr::Dur { v } => self.durations.push(v),
                        _ => {}
                    }
                }
            }
        }
    }
}

/// Largest magnitude of a number with a fraction that is compared as an
/// integer (2^63).
const I64_LIMIT: f64 = 9_223_372_036_854_775_808.0;

/// The pipelines of a program that the policy compares with the bound ones:
/// those of the top level, of the `steps` blocks and of a script that ends
/// with a `verify` (which the binder reads as one block). The closing
/// `verify` is not a step.
fn surface_pipelines(statements: &[Statement]) -> Vec<&Pipeline> {
    let mut found = Vec::new();
    match verified_script_head(statements) {
        Some(head) => collect_surface(
            statements
                .get(head..statements.len().saturating_sub(1))
                .unwrap_or_default(),
            &mut found,
        ),
        None => collect_surface(statements, &mut found),
    }
    found
}

/// Collects the pipelines of the surface statements.
fn collect_surface<'a>(statements: &'a [Statement], found: &mut Vec<&'a Pipeline>) {
    for statement in statements {
        match statement {
            Statement::Let(binding) => found.push(&binding.value),
            Statement::Pipeline(pipeline) => found.push(pipeline),
            Statement::Steps(steps) => {
                let body = match steps.body.split_last() {
                    Some((last, rest)) if is_block_verify(last) => rest,
                    _ => steps.body.as_slice(),
                };
                collect_surface(body, found);
            }
            _ => {}
        }
    }
}

/// The bound pipelines of the top level and of the `steps` blocks.
fn bound_pipelines(statements: &[BoundStatement]) -> Vec<&BoundPipeline> {
    let mut found = Vec::new();
    for statement in statements {
        match statement {
            BoundStatement::Let(binding) => found.push(&binding.value),
            BoundStatement::Pipeline(pipeline) => found.push(pipeline),
            BoundStatement::Steps(steps) => found.extend(bound_pipelines(&steps.body)),
            _ => {}
        }
    }
    found
}

/// Returns the stages of the surface pipeline.
fn surface_stages(pipeline: &Pipeline) -> impl Iterator<Item = &Stage> {
    let head = match &pipeline.head {
        Head::Stage(stage) => Some(stage),
        _ => None,
    };
    head.into_iter().chain(pipeline.stages.iter())
}

/// Returns the stages of the bound pipeline.
fn bound_stages(pipeline: &BoundPipeline) -> impl Iterator<Item = &BoundStage> {
    let head = match &pipeline.head {
        BoundHead::Stage(stage) => Some(stage),
        _ => None,
    };
    head.into_iter().chain(pipeline.stages.iter())
}

/// Returns the renames of the commands of the corrections.
fn command_renames(corrections: &[Correction]) -> HashMap<String, String> {
    corrections
        .iter()
        .filter(|correction| correction.kind == CorrectionKind::Command)
        .map(|correction| (fold(&correction.from), correction.to.clone()))
        .collect()
}

/// Returns the new name of the command.
fn rename(renames: &HashMap<String, String>, name: &str) -> String {
    renames
        .get(&fold(name))
        .cloned()
        .unwrap_or_else(|| name.to_owned())
}

/// Whether `stage` gives `input: stdin`, so that after a `run` it is the next
/// program of a pipe.
fn is_pipe_link(stage: &Stage) -> bool {
    stage.args.iter().any(|arg| {
        arg.name.as_deref() == Some("input")
            && matches!(&arg.value, Expr::Ident { v, .. } | Expr::Text { v, .. } if v == "stdin")
    })
}

/// Statement index of a value and whether it belongs to the head stage of
/// the statement.
type Origin = (usize, bool);

#[derive(Debug)]
struct BoundFacts {
    literals: Vec<(LiteralKind, String)>,
    ints: Vec<(Origin, i64)>,
    durations: Vec<(Origin, u64)>,
    pipelines: Vec<Vec<(String, Phase)>>,
    modes: Vec<(String, String, String)>,
    at: Origin,
}

impl BoundFacts {
    /// Collects the facts of the bound document.
    fn collect(document: &BoundDocument) -> Self {
        let mut facts = Self {
            literals: Vec::new(),
            ints: Vec::new(),
            durations: Vec::new(),
            pipelines: Vec::new(),
            modes: Vec::new(),
            at: (0, false),
        };
        for (position, pipeline) in bound_pipelines(&document.program.statements)
            .into_iter()
            .enumerate()
        {
            facts.pipelines.push(
                bound_stages(pipeline)
                    .map(|stage| (stage.name.clone(), stage.phase))
                    .collect(),
            );
            facts.walk_pipeline(pipeline, position, false);
        }
        facts
    }

    /// Walks the bound pipeline.
    fn walk_pipeline(&mut self, pipeline: &BoundPipeline, position: usize, nested: bool) {
        for (index, stage) in bound_stages(pipeline).enumerate() {
            for arg in stage.args.iter().filter(|arg| !arg.default) {
                self.at = (position, !nested && index == 0);
                self.add_arg(stage, arg);
            }
        }
    }

    /// Records the argument of the stage.
    fn add_arg(&mut self, stage: &BoundStage, arg: &BoundArg) {
        let protected = COUNTING_STAGES.contains(&stage.name.as_str())
            || NUMBER_PARAMS.contains(&arg.name.as_str());
        self.walk(&arg.value, protected);
        let mode = MODE_PARAMS.contains(&arg.name.as_str())
            || (stage.name == CREATE_STAGE && arg.name == TYPE_PARAM);
        if let (true, Some(value)) = (mode, scalar_text(&arg.value)) {
            self.modes
                .push((stage.name.clone(), arg.name.clone(), value));
        }
    }

    /// Walks the bound expression and collects its facts.
    fn walk(&mut self, expr: &BoundExpr, protected: bool) {
        match expr {
            BoundExpr::Path { v } => self.literals.push((LiteralKind::Path, v.clone())),
            BoundExpr::Glob { v } => self.literals.push((LiteralKind::Glob, v.clone())),
            BoundExpr::Regex { v, .. } => self.literals.push((LiteralKind::Regex, v.clone())),
            BoundExpr::Text { v } => self.literals.push((LiteralKind::Text, v.clone())),
            BoundExpr::Int { v } if protected => self.ints.push((self.at, *v)),
            BoundExpr::Dur { v } if protected => self.durations.push((self.at, *v)),
            BoundExpr::Range { lo, hi } => {
                let at = self.at;
                self.ints
                    .extend(lo.iter().chain(hi.iter()).map(|bound| (at, *bound)));
            }
            BoundExpr::List { items } => items.iter().for_each(|item| self.walk(item, protected)),
            BoundExpr::Map { entries } => entries
                .iter()
                .for_each(|entry| self.walk(&entry.v, protected)),
            BoundExpr::Spread { x } | BoundExpr::Un { x, .. } => self.walk(x, protected),
            BoundExpr::Field { of: Some(of), .. } => self.walk(of, protected),
            BoundExpr::Call { args, .. } => args.iter().for_each(|arg| self.walk(arg, protected)),
            BoundExpr::Bin { l, r, .. } => {
                self.walk(l, protected);
                self.walk(r, protected);
            }
            BoundExpr::Sub { p } => {
                let saved = self.at;
                self.walk_pipeline(p, saved.0, true);
                self.at = saved;
            }
            _ => {}
        }
    }
}

/// Returns the text of a scalar expression, if it is one.
fn scalar_text(expr: &BoundExpr) -> Option<String> {
    match expr {
        BoundExpr::Enum { v } | BoundExpr::Text { v } => Some(v.clone()),
        BoundExpr::Bool { v } => Some(v.to_string()),
        _ => None,
    }
}

/// Checks that the effects of the renamed commands are unchanged.
fn check_renamed_effects(input: &InvariantInput<'_>) -> Result<(), InvariantViolation> {
    let renamed = input.corrections.iter().find(|correction| {
        correction.kind == CorrectionKind::Command
            && (input.effecting)(&correction.from)
            && fold(&correction.from) != fold(&correction.to)
    });
    match renamed {
        Some(correction) => Err(InvariantViolation::new(
            Invariant::EffectKind,
            format!(
                "the changing command `{}` was replaced by `{}`",
                correction.from, correction.to
            ),
        )),
        None => Ok(()),
    }
}

/// Checks that the literals are unchanged.
fn check_literals(
    before: &SurfaceFacts,
    after: &BoundFacts,
    base: Option<&str>,
) -> Result<(), InvariantViolation> {
    // A written literal may stand for several bound ones: an expansion of a
    // source form can repeat a path, so a literal is not used up by its first
    // match.
    for (kind, value) in &after.literals {
        let found = before.texts.iter().any(|text| match kind {
            LiteralKind::Path => path_check(text, value, base) == PathCheck::Preserved,
            LiteralKind::Glob | LiteralKind::Regex | LiteralKind::Text => text == value,
        });
        if found {
            continue;
        }
        let base_chosen = *kind == LiteralKind::Path
            && before
                .texts
                .iter()
                .any(|text| path_check(text, value, base) == PathCheck::BaseChosen);
        return Err(if base_chosen {
            InvariantViolation::new(
                Invariant::Base,
                format!("the relative path was resolved to `{value}` without a base"),
            )
        } else {
            InvariantViolation::new(
                Invariant::LiteralBytes,
                format!("the literal `{value}` does not appear in the program"),
            )
        });
    }
    Ok(())
}

/// Statements whose head stage was added by the expansion of a source form
/// (`remove "/a"` binds as `find "/a" depth: 0 |> remove`).
fn expanded_heads(before: &SurfaceFacts, after: &BoundFacts) -> Vec<bool> {
    let selecting = |name: &str| SELECTING_STAGES.contains(&name);
    before
        .pipelines
        .iter()
        .zip(&after.pipelines)
        .map(|(written, bound)| {
            written.first().is_some_and(|head| !selecting(head))
                && bound.first().is_some_and(|(head, _)| selecting(head))
                && bound.len() == written.len() + 1
        })
        .collect()
}

/// Checks that the numbers are unchanged.
fn check_numbers(before: &SurfaceFacts, after: &BoundFacts) -> Result<(), InvariantViolation> {
    let expanded = expanded_heads(before, after);
    let checked =
        |&(statement, head): &Origin| !(head && expanded.get(statement).copied().unwrap_or(false));
    let int = after
        .ints
        .iter()
        .filter(|(origin, _)| checked(origin))
        .map(|&(_, value)| value)
        .find(|value| !before.ints.contains(value));
    if let Some(value) = int {
        return Err(InvariantViolation::new(
            Invariant::Numbers,
            format!("the number {value} does not appear in the program"),
        ));
    }
    let duration = after
        .durations
        .iter()
        .filter(|(origin, _)| checked(origin))
        .map(|&(_, value)| value)
        .find(|value| !before.durations.contains(value));
    match duration {
        Some(value) => Err(InvariantViolation::new(
            Invariant::Numbers,
            format!("the duration of {value} ms does not appear in the program"),
        )),
        None => Ok(()),
    }
}

/// Checks that the stages are unchanged.
fn check_stages(
    before: &SurfaceFacts,
    after: &BoundFacts,
    input: &InvariantInput<'_>,
) -> Result<(), InvariantViolation> {
    if before.pipelines.len() != after.pipelines.len() {
        return Err(InvariantViolation::new(
            Invariant::Targets,
            "the number of statements changed",
        ));
    }
    for (written, bound) in before.pipelines.iter().zip(&after.pipelines) {
        check_selecting(written, bound)?;
        check_effects(written, bound, input.effecting)?;
    }
    Ok(())
}

/// Checks that the selecting stages are unchanged.
fn check_selecting(
    written: &[String],
    bound: &[(String, Phase)],
) -> Result<(), InvariantViolation> {
    let selecting = |name: &str| SELECTING_STAGES.contains(&name);
    let mut before: Vec<&str> = written
        .iter()
        .map(String::as_str)
        .filter(|name| selecting(name))
        .collect();
    let mut after: Vec<&str> = bound
        .iter()
        .map(|(name, _)| name.as_str())
        .filter(|name| selecting(name))
        .collect();
    let expanded_head = written.first().is_some_and(|head| !selecting(head))
        && bound.first().is_some_and(|(head, _)| selecting(head));
    if expanded_head && after.len() == before.len() + 1 {
        after.remove(0);
    }
    before.sort_unstable();
    after.sort_unstable();
    if before == after {
        Ok(())
    } else {
        Err(InvariantViolation::new(
            Invariant::Targets,
            format!("the stages that select targets changed from {before:?} to {after:?}"),
        ))
    }
}

/// Checks that the effecting stages are unchanged.
fn check_effects(
    written: &[String],
    bound: &[(String, Phase)],
    effecting: &dyn Fn(&str) -> bool,
) -> Result<(), InvariantViolation> {
    let mut before: Vec<&str> = written
        .iter()
        .map(String::as_str)
        .filter(|name| effecting(name))
        .collect();
    let mut after: Vec<&str> = bound
        .iter()
        .filter(|(name, phase)| {
            matches!(phase, Phase::Mutate | Phase::Run) || effecting(name.as_str())
        })
        .map(|(name, _)| name.as_str())
        .collect();
    before.sort_unstable();
    after.sort_unstable();
    if before == after {
        Ok(())
    } else {
        Err(InvariantViolation::new(
            Invariant::EffectKind,
            format!("the changing stages changed from {before:?} to {after:?}"),
        ))
    }
}

/// Checks that the modes are unchanged.
fn check_modes(
    before: &SurfaceFacts,
    after: &BoundFacts,
    input: &InvariantInput<'_>,
) -> Result<(), InvariantViolation> {
    for (stage, param, value) in &after.modes {
        let written = before.texts.iter().any(|text| fold(text) == fold(value));
        let corrected = input
            .corrections
            .iter()
            .any(|correction| is_mode_correction(correction, value));
        if !written && !corrected {
            return Err(InvariantViolation::new(
                Invariant::ModeParameters,
                format!("`{param}: {value}` of `{stage}` does not come from the program"),
            ));
        }
    }
    Ok(())
}

/// A mode value may come from a value correction of the written text (an
/// exact, table or fuzzy match), never from a prefix.
fn is_mode_correction(correction: &Correction, value: &str) -> bool {
    matches!(
        correction.kind,
        CorrectionKind::Value | CorrectionKind::Bool
    ) && correction.rule != RuleId::L05
        && fold(&correction.to) == fold(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    const READ: ProgramKind = ProgramKind::Read;
    const EFFECT: ProgramKind = ProgramKind::Effect;

    /// Builds the bound facts of the paths for the tests.
    fn bound_paths(paths: &[&str]) -> BoundFacts {
        BoundFacts {
            literals: paths
                .iter()
                .map(|path| (LiteralKind::Path, (*path).to_owned()))
                .collect(),
            ints: Vec::new(),
            durations: Vec::new(),
            pipelines: Vec::new(),
            modes: Vec::new(),
            at: (0, false),
        }
    }

    /// Covers the case: a written path may be repeated by the bound tree.
    #[test]
    fn a_written_path_may_be_repeated_by_the_bound_tree() {
        let before = SurfaceFacts {
            texts: vec!["/srv/a".to_owned()],
            ..SurfaceFacts::default()
        };
        assert_eq!(
            check_literals(&before, &bound_paths(&["/srv/a", "/srv/a"]), None),
            Ok(())
        );
        let violation = check_literals(&before, &bound_paths(&["/srv/a", "/srv/b"]), None)
            .expect_err("a path that was not written");
        assert_eq!(violation.invariant, Invariant::LiteralBytes);
    }

    /// Covers the case: applies certain corrections everywhere.
    #[test]
    fn applies_certain_corrections_everywhere() {
        let facts = Facts::default();
        assert_eq!(decide(Class::Certain, READ, &facts), Decision::Apply);
        assert_eq!(decide(Class::Certain, EFFECT, &facts), Decision::Apply);
    }

    /// Covers the case: applies structural corrections of effects only without doubt.
    #[test]
    fn applies_structural_corrections_of_effects_only_without_doubt() {
        let facts = Facts::default();
        assert_eq!(
            decide(Class::Structural, READ, &facts.structural(false, false)),
            Decision::Apply
        );
        assert_eq!(decide(Class::Structural, EFFECT, &facts), Decision::Apply);
        assert_eq!(
            decide(Class::Structural, EFFECT, &facts.structural(false, true)),
            Decision::Ambiguous
        );
        assert_eq!(
            decide(Class::Structural, EFFECT, &facts.structural(true, false)),
            Decision::Ambiguous
        );
    }

    /// Covers the case: never applies fuzzy names of effecting stages.
    #[test]
    fn never_applies_fuzzy_names_of_effecting_stages() {
        let facts = Facts::default();
        for program in [READ, EFFECT] {
            assert_eq!(
                decide(Class::Fuzzy, program, &facts.fuzzy(false)),
                Decision::Apply
            );
            assert_eq!(
                decide(Class::Fuzzy, program, &facts.fuzzy(true)),
                Decision::Ambiguous
            );
        }
    }

    /// Covers the case: never applies probable corrections of effects.
    #[test]
    fn never_applies_probable_corrections_of_effects() {
        let facts = Facts::default();
        assert_eq!(
            decide(Class::Probable, READ, &facts),
            Decision::ApplyWithAlternatives
        );
        assert_eq!(decide(Class::Probable, EFFECT, &facts), Decision::Ambiguous);
    }

    /// Covers the case: respects the switch.
    #[test]
    fn respects_the_switch() {
        let mut config = CorrectionConfig::default();
        config.enabled = false;
        let facts = Facts::new(&config);
        for class in Class::ALL {
            assert_eq!(decide(*class, READ, &facts), Decision::Disabled);
        }
        assert!(Facts::new(&CorrectionConfig::default()).enabled);
    }

    /// Covers the case: counts the budget by program kind.
    #[test]
    fn counts_the_budget_by_program_kind() {
        let budget = Budget::from(&CorrectionConfig::default());
        assert_eq!(budget, Budget::default());
        assert_eq!(budget.limit(READ), DEFAULT_MAX_READ);
        assert_eq!(budget.limit(EFFECT), DEFAULT_MAX_EFFECT);
        assert!(!over_budget(4, EFFECT, &budget));
        assert!(over_budget(9, READ, &budget));
        assert!(!over_budget(
            0,
            READ,
            &Budget {
                max_read: 0,
                max_effect: 0
            }
        ));
    }

    /// Covers the case: classifies programs by phase.
    #[test]
    fn classifies_programs_by_phase() {
        assert_eq!(ProgramKind::from_phases([]), READ);
        assert_eq!(ProgramKind::from_phases([Phase::Run]), EFFECT);
        assert_eq!(
            ProgramKind::from_phases([Phase::Check, Phase::Transform]),
            READ
        );
    }

    /// Covers the case: compares changing stages that bind as a source.
    #[test]
    fn compares_changing_stages_that_bind_as_a_source() {
        let written = vec!["http.request".to_owned()];
        let bound = vec![("http.request".to_owned(), Phase::Source)];
        let effecting = |name: &str| name == "http.request";
        assert_eq!(check_effects(&written, &bound, &effecting), Ok(()));
    }

    /// Covers the case: reports a changing stage that disappeared.
    #[test]
    fn reports_a_changing_stage_that_disappeared() {
        let written = vec!["remove".to_owned()];
        let bound = vec![("find".to_owned(), Phase::Source)];
        let effecting = |name: &str| name == "remove";
        let violation = check_effects(&written, &bound, &effecting).unwrap_err();
        assert_eq!(violation.invariant, Invariant::EffectKind);
        assert!(violation.detail.contains("[\"remove\"] to []"));
    }

    /// Covers the case: reports a changing stage that was added.
    #[test]
    fn reports_a_changing_stage_that_was_added() {
        let written = vec!["find".to_owned()];
        let bound = vec![
            ("find".to_owned(), Phase::Source),
            ("remove".to_owned(), Phase::Mutate),
        ];
        let effecting = |name: &str| name == "remove";
        let violation = check_effects(&written, &bound, &effecting).unwrap_err();
        assert_eq!(violation.invariant, Invariant::EffectKind);
    }

    /// Covers the case: normalizes written paths.
    #[test]
    fn normalizes_written_paths() {
        assert_eq!(normalize_path("c:\\proj\\src\\"), "C:/proj/src");
        assert_eq!(normalize_path("//srv//share///dir/"), "//srv/share/dir");
        assert_eq!(normalize_path("/"), "/");
        assert_eq!(normalize_path("C:/"), "C:/");
        assert_eq!(normalize_path("/zażółć//x/"), "/zażółć/x");
        assert_eq!(normalize_path(""), "");
    }

    /// Covers the case: classifies absolute paths and schemes.
    #[test]
    fn classifies_absolute_paths_and_schemes() {
        assert!(is_absolute("/srv"));
        assert!(is_absolute("C:/x"));
        assert!(is_absolute("file:///x"));
        assert!(!is_absolute("C:"));
        assert!(!is_absolute("src/a"));
        assert!(!is_absolute(""));
    }

    /// Covers the case: strips current directory prefixes.
    #[test]
    fn strips_current_directory_prefixes() {
        assert_eq!(strip_current("./././a"), "a");
        assert_eq!(strip_current("."), "");
        assert_eq!(strip_current("../a"), "../a");
    }

    /// Covers the case: checks multibyte and home paths.
    #[test]
    fn checks_multibyte_and_home_paths() {
        assert_eq!(
            path_check("/zażółć//x/", "/zażółć/x", None),
            PathCheck::Preserved
        );
        assert_eq!(
            path_check("/zażółć/x", "/zazolc/x", None),
            PathCheck::Changed
        );
        assert_eq!(
            path_check("~/src", "/home/u/src", None),
            PathCheck::Preserved
        );
        assert_eq!(path_check("~", "/home/u", None), PathCheck::Preserved);
        assert_eq!(
            path_check("~/src", "relative/src", None),
            PathCheck::Changed
        );
        assert_eq!(
            path_check("../x", "/srv/x", Some("/srv/app")),
            PathCheck::Preserved
        );
    }

    /// Covers the case: numbers the invariants.
    #[test]
    fn numbers_the_invariants() {
        assert_eq!(Invariant::LiteralBytes.number(), 1);
        assert_eq!(Invariant::Base.number(), 6);
    }

    /// Covers the case: violations become internal correction errors.
    #[test]
    fn violations_become_internal_correction_errors() {
        let violation = InvariantViolation::new(
            Invariant::Numbers,
            "the number 7 does not appear in the program",
        );
        assert_eq!(
            violation.to_string(),
            "the number 7 does not appear in the program"
        );
        assert_eq!(violation.to_error().code(), ErrorCode::InternalCorrection);
    }

    /// Covers the case: a mode value from a prefix is a guess.
    #[test]
    fn a_mode_value_from_a_prefix_is_a_guess() {
        let exact = Correction::new(
            RuleId::V01,
            Class::Fuzzy,
            "overwrte",
            "overwrite",
            CorrectionKind::Value,
        );
        let prefix = Correction::new(
            RuleId::L05,
            Class::Fuzzy,
            "over",
            "overwrite",
            CorrectionKind::Value,
        );
        assert!(is_mode_correction(&exact, "overwrite"));
        assert!(!is_mode_correction(&prefix, "overwrite"));
        assert!(!is_mode_correction(&exact, "append"));
    }

    /// Covers the case: renames commands by folded name.
    #[test]
    fn renames_commands_by_folded_name() {
        let corrections = [Correction::new(
            RuleId::L01,
            Class::Fuzzy,
            "Remvoe",
            "remove",
            CorrectionKind::Command,
        )];
        let renames = command_renames(&corrections);
        assert_eq!(rename(&renames, "remvoe"), "remove");
        assert_eq!(rename(&renames, "find"), "find");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
