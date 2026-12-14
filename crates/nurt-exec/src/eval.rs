// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-exec::eval
// Responsibility:   Binding of bound arguments to the expression evaluator.
// Dependencies:     nurt_contracts, nurt_testkit, nurt_types
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Binding of bound arguments to the expression evaluator.

use std::fmt;
use std::sync::{Arc, PoisonError, RwLock};

use nurt_contracts::bound::{BoundExpr, BoundMapEntry, BoundStage};
use nurt_contracts::env::{Clock, Host};
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::fs::{AbsPath, Follow, FsErrorKind};
use nurt_contracts::stage::{ArgValue, BoundArgs, ExecCtx, ExprEvaluator};
use nurt_contracts::value::{Fields, Record, Value};
use nurt_types::{ClockEnv, Evaluator, RandomSource, RunFacts};

use crate::facts::ExecFacts;

/// Functions whose value differs between calls with the same arguments; an
/// argument that calls one is evaluated per record.
const PER_RECORD_FUNCTIONS: [&str; 3] = ["random", "uuid", "elapsed"];

/// Evaluator of the expressions of bound arguments over the evaluator of the
/// language, with the named results of the execution.
///
/// The executor installs one binding per execution as the
/// [`ExprEvaluator`] of every stage context, so that
/// [`BoundArgs::eval`] computes `ƒ` parameters per record. Named results
/// are snapshots: [`ExprBinding::define`] stores the value once and every
/// later reference reads the same value.
///
/// # Examples
///
/// ```
/// use std::sync::Arc;
/// use nurt_contracts::ast::BinOp;
/// use nurt_contracts::bound::BoundExpr;
/// use nurt_contracts::value::{Record, RecordKind, Value};
/// use nurt_exec::ExprBinding;
/// use nurt_testkit::clock::VirtualClock;
///
/// let binding = ExprBinding::with_seed(7);
/// binding.define("limit", Value::Int(10));
/// let expr = BoundExpr::Bin {
///     op: BinOp::Lt,
///     l: Box::new(BoundExpr::Field { name: "size".to_owned(), of: None }),
///     r: Box::new(BoundExpr::Ref(nurt_contracts::bound::BoundRef {
///         name: "limit".to_owned(),
///         fields: Vec::new(),
///     })),
/// };
/// let record = Record::new(RecordKind::Entry).with("size", Value::Int(3));
/// let clock = VirtualClock::new();
/// assert_eq!(binding.evaluate(&expr, Some(&record), &clock)?, Value::Bool(true));
/// # Ok::<(), nurt_contracts::error::Error>(())
/// ```
pub struct ExprBinding {
    evaluator: Evaluator,
    random: RandomSource,
    names: RwLock<Arc<Fields>>,
    facts: RwLock<Option<Arc<dyn RunFacts>>>,
}

impl ExprBinding {
    /// Binding with random numbers seeded from the entropy of the process.
    #[must_use]
    pub fn new() -> Self {
        Self::with_random(RandomSource::new())
    }

    /// Binding with a fixed seed of `random()` and `uuid()`.
    #[must_use]
    pub fn with_seed(seed: u64) -> Self {
        Self::with_random(RandomSource::with_seed(seed))
    }

    /// Creates the evaluator with the given source of random numbers.
    fn with_random(random: RandomSource) -> Self {
        Self {
            evaluator: Evaluator::new(),
            random,
            names: RwLock::new(Arc::new(Fields::new())),
            facts: RwLock::new(None),
        }
    }

    /// Gives the expressions of the binding the facts about the running
    /// program, which `pid()`, `parent_pid()`, `hostname()`, `elapsed()` and
    /// `env(name)` read.
    pub fn set_facts(&self, facts: Arc<dyn RunFacts>) {
        *self.facts.write().unwrap_or_else(PoisonError::into_inner) = Some(facts);
    }

    /// Starts the facts of an execution that reads `host` and `clock`.
    pub(crate) fn start_facts(&self, host: Arc<dyn Host>, clock: Arc<dyn Clock>) {
        self.set_facts(Arc::new(ExecFacts::start(host, clock)));
    }

    /// A binding for another thread: the same names, its own random source.
    #[must_use]
    pub fn forked(&self) -> Self {
        let fork = Self::new();
        *fork.names.write().unwrap_or_else(PoisonError::into_inner) = self.names();
        *fork.facts.write().unwrap_or_else(PoisonError::into_inner) = self.current_facts();
        fork
    }

    /// Returns the facts of the current run, if they are set.
    fn current_facts(&self) -> Option<Arc<dyn RunFacts>> {
        self.facts
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Named results defined so far, by name without `@`.
    #[must_use]
    pub fn names(&self) -> Arc<Fields> {
        Arc::clone(&self.names.read().unwrap_or_else(PoisonError::into_inner))
    }

    /// Value of the named result `@name`.
    #[must_use]
    pub fn named(&self, name: &str) -> Option<Value> {
        self.names().get(name).cloned()
    }

    /// Replaces every name, returning the names that were defined: a
    /// function sees its parameters and nothing of its caller.
    pub fn replace_names(&self, names: Fields) -> Arc<Fields> {
        let mut current = self.names.write().unwrap_or_else(PoisonError::into_inner);
        std::mem::replace(&mut *current, Arc::new(names))
    }

    /// Restores the names returned by [`ExprBinding::names`] or
    /// [`ExprBinding::replace_names`]: the names defined since are dropped.
    pub fn restore_names(&self, names: Arc<Fields>) {
        *self.names.write().unwrap_or_else(PoisonError::into_inner) = names;
    }

    /// Ends a block: restores the names that were defined before it, with
    /// the values they hold now, and drops the names the block defined.
    ///
    /// A `let` of a name that is already defined outside the block therefore
    /// replaces that name for the rest of the program, which is what a
    /// counter or a sum in a loop needs. `except` is a name that is
    /// restored to its earlier value or dropped, such as the variable of an
    /// `each`.
    pub fn restore_scope(&self, outer: Arc<Fields>, except: Option<&str>) {
        let mut current = self.names.write().unwrap_or_else(PoisonError::into_inner);
        let mut restored = (*outer).clone();
        for (name, value) in &mut restored {
            if except == Some(name.as_str()) {
                continue;
            }
            if let Some(now) = current.get(name.as_str()) {
                *value = now.clone();
            }
        }
        *current = Arc::new(restored);
    }

    /// Stores the snapshot of a named result; a later definition of the same
    /// name replaces it.
    pub fn define(&self, name: impl Into<String>, value: Value) {
        let mut names = self.names.write().unwrap_or_else(PoisonError::into_inner);
        Arc::make_mut(&mut names).insert(name.into(), value);
    }

    /// Value of `expr` for `record`, with the time read from `clock`.
    ///
    /// # Errors
    ///
    /// Fails with the errors of the evaluator of the language, for example
    /// `E_UNKNOWN_FIELD`, `E_UNKNOWN_NAME` or `E_TYPE`.
    pub fn evaluate(
        &self,
        expr: &BoundExpr,
        record: Option<&Record>,
        clock: &dyn Clock,
    ) -> Result<Value> {
        let names = self.names();
        let facts = self.current_facts();
        let env = ClockEnv::new(clock, &self.random)
            .with_names(&names)
            .with_facts(facts.as_deref());
        self.evaluator.eval(expr, record, &env)
    }

    /// Bound arguments of a stage.
    ///
    /// Every argument of the bound stage is present in signature order with
    /// its default mark. A `null` value is absent, a sub-pipeline is a
    /// pipeline argument, an expression that reads the current record or
    /// calls a function with a new value per call stays an expression
    /// evaluated per record, and every other expression, including references
    /// to named results, is evaluated once here.
    ///
    /// # Errors
    ///
    /// Fails with the error of the evaluation of a constant argument, for
    /// example `E_UNKNOWN_NAME` for an unknown named result.
    pub fn bind(&self, stage: &BoundStage, clock: &dyn Clock) -> Result<BoundArgs> {
        let mut args = BoundArgs::new(stage.name.clone());
        for arg in &stage.args {
            let value = match &arg.value {
                BoundExpr::Null => ArgValue::Absent,
                BoundExpr::Sub { p } => ArgValue::Pipeline(p.clone()),
                expr if is_per_record(expr) => ArgValue::Expr(expr.clone()),
                // `evaluate @name` of a named result that holds one value is
                // that value, as the operand of an operator is.
                BoundExpr::Ref(reference)
                    if stage.name == "evaluate" && reference.fields.is_empty() =>
                {
                    ArgValue::Value(nurt_types::single_value(
                        self.evaluate(&arg.value, None, clock)?,
                    ))
                }
                // `@name.field` of a named result that holds one record is the
                // field of that record, not a list of one value.
                BoundExpr::Ref(reference) if !reference.fields.is_empty() => ArgValue::Value(
                    nurt_types::single_item(self.evaluate(&arg.value, None, clock)?),
                ),
                expr => ArgValue::Value(self.evaluate(expr, None, clock)?),
            };
            args.insert(arg.name.clone(), value, arg.default);
        }
        Ok(args)
    }
}

impl Default for ExprBinding {
    /// Creates the default evaluator.
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for ExprBinding {
    /// Writes the debug description of the evaluator with its function names.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names = self.names();
        f.debug_struct("ExprBinding")
            .field("names", &names.keys().collect::<Vec<_>>())
            .finish_non_exhaustive()
    }
}

impl ExprEvaluator for ExprBinding {
    /// Evaluates the expression for the record and returns its value.
    fn eval(&self, expr: &BoundExpr, record: Option<&Record>, ctx: &ExecCtx) -> Result<Value> {
        if calls_exists(expr) {
            let resolved = self.resolve_exists(expr, record, ctx)?;
            return self.evaluate(&resolved, record, ctx.clock());
        }
        self.evaluate(expr, record, ctx.clock())
    }
}

impl ExprBinding {
    /// Replaces every call of `exists` by the boolean it gives, asking the
    /// file system of the context, so that the function works in every
    /// expression and not only in the condition of a construct.
    fn resolve_exists(
        &self,
        expr: &BoundExpr,
        record: Option<&Record>,
        ctx: &ExecCtx,
    ) -> Result<BoundExpr> {
        let each = |item: &BoundExpr| self.resolve_exists(item, record, ctx);
        Ok(match expr {
            BoundExpr::Call { function, args } if function == "exists" => {
                let [arg] = args.as_slice() else {
                    return Err(Error::new(ErrorCode::Arity, "`exists` takes one path"));
                };
                let arg = each(arg)?;
                let value = self.evaluate(&arg, record, ctx.clock())?;
                let (Value::Text(path) | Value::Path(path)) = &value else {
                    return Err(Error::new(
                        ErrorCode::Type,
                        format!("`exists` takes a path, found {}", value.type_name()),
                    ));
                };
                BoundExpr::Bool {
                    v: path_exists(ctx, path)?,
                }
            }
            BoundExpr::Un { op, x } => BoundExpr::Un {
                op: *op,
                x: Box::new(each(x)?),
            },
            BoundExpr::Spread { x } => BoundExpr::Spread {
                x: Box::new(each(x)?),
            },
            BoundExpr::Bin { op, l, r } => BoundExpr::Bin {
                op: *op,
                l: Box::new(each(l)?),
                r: Box::new(each(r)?),
            },
            BoundExpr::Field { name, of: Some(of) } => BoundExpr::Field {
                name: name.clone(),
                of: Some(Box::new(each(of)?)),
            },
            BoundExpr::Call { function, args } => BoundExpr::Call {
                function: function.clone(),
                args: args.iter().map(each).collect::<Result<Vec<_>>>()?,
            },
            BoundExpr::List { items } => BoundExpr::List {
                items: items.iter().map(each).collect::<Result<Vec<_>>>()?,
            },
            BoundExpr::Map { entries } => BoundExpr::Map {
                entries: entries
                    .iter()
                    .map(|entry| {
                        Ok(BoundMapEntry {
                            k: entry.k.clone(),
                            v: each(&entry.v)?,
                        })
                    })
                    .collect::<Result<Vec<_>>>()?,
            },
            other => other.clone(),
        })
    }
}

/// Whether the entry at `path` exists, without following a final link.
fn path_exists(ctx: &ExecCtx, path: &str) -> Result<bool> {
    let fs = ctx.fs().ok_or_else(|| {
        Error::new(
            ErrorCode::Config,
            "`exists` needs a file system, and the context of this evaluation has none",
        )
    })?;
    let absolute = AbsPath::new(path)
        .map_err(|error| Error::new(ErrorCode::InvalidValue, error.to_string()))?;
    match fs.metadata(&absolute, Follow::NoFollow) {
        Ok(_) => Ok(true),
        Err(error) if error.kind == FsErrorKind::NotFound => Ok(false),
        Err(error) => Err(Error::new(ErrorCode::Io, format!("{path}: {error}"))),
    }
}

/// Whether the expression calls `exists` at any depth.
fn calls_exists(expr: &BoundExpr) -> bool {
    match expr {
        BoundExpr::Call { function, args } => function == "exists" || args.iter().any(calls_exists),
        BoundExpr::Un { x, .. } | BoundExpr::Spread { x } => calls_exists(x),
        BoundExpr::Bin { l, r, .. } => calls_exists(l) || calls_exists(r),
        BoundExpr::Field { of: Some(of), .. } => calls_exists(of),
        BoundExpr::List { items } => items.iter().any(calls_exists),
        BoundExpr::Map { entries } => entries.iter().any(|entry| calls_exists(&entry.v)),
        _ => false,
    }
}

/// Returns `true` when the value of `expr` depends on the current record or
/// changes between evaluations: it reads a field of the record or calls
/// `random()` or `uuid()`.
///
/// ```
/// use nurt_contracts::bound::BoundExpr;
/// use nurt_exec::is_per_record;
///
/// assert!(is_per_record(&BoundExpr::Field { name: "size".to_owned(), of: None }));
/// assert!(!is_per_record(&BoundExpr::Int { v: 3 }));
/// ```
/// The example shows the use of `is_per_record`.
#[must_use]
pub fn is_per_record(expr: &BoundExpr) -> bool {
    match expr {
        BoundExpr::Field { of: None, .. } => true,
        BoundExpr::Field { of: Some(base), .. } => is_per_record(base),
        BoundExpr::Call { function, args } => {
            PER_RECORD_FUNCTIONS.contains(&function.as_str()) || args.iter().any(is_per_record)
        }
        BoundExpr::Un { x, .. } | BoundExpr::Spread { x } => is_per_record(x),
        BoundExpr::Bin { l, r, .. } => is_per_record(l) || is_per_record(r),
        BoundExpr::List { items } => items.iter().any(is_per_record),
        BoundExpr::Map { entries } => entries.iter().any(|entry| is_per_record(&entry.v)),
        _ => false,
    }
}

#[cfg(test)]
#[path = "tests/eval.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
