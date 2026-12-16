// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-core::refusal
// Responsibility:   Programs offered with a refusal of a change.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-03
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Programs offered with a refusal of a change.
//!
//! Every refusal of the engine carries a `fix`, a program ready to be sent
//! again, or an `expected` list. The refusals of a change in stage 5 that
//! name no program (`E_EXISTS`, `E_NOT_FOUND`) get theirs here, because only
//! the engine holds the text of the program: the same program with the
//! parameter that resolves the conflict, or with the path of the nearest entry
//! of the directory that exists.
//!
//! An `E_UNKNOWN_FIELD` about a field that the records of another shape of the
//! same command have gets the program with the parameter that selects that
//! shape. The shapes are data of the catalog (`shape` of a parameter), not a
//! list of commands in the code.

use std::path::{Component, Path, PathBuf};

use nurt_contracts::ast::{Arg, AstDocument, Expr, Head, MapEntry, Stage, Statement, Steps};
use nurt_contracts::bound::BoundHead;
use nurt_contracts::envelope::Request;
use nurt_contracts::error::{Error, ErrorCode};
use nurt_contracts::fs::{AbsPath, Follow, Fs};
use nurt_contracts::kinds::SyntaxVariant;
use nurt_contracts::record::TypedRecord;
use nurt_contracts::report::Report;
use nurt_contracts::spec::{IoSpec, ParamType, ScalarType};
use nurt_contracts::value::RecordKind;
use serde_json::json;

use crate::defaults::value_text;
use crate::engine::{Engine, Prepared, nested_pipelines, request_config};
use crate::frontend::Compiled;

/// Problem of a recipe of the project saved without a base directory; the
/// same program with `scope: account` saves it in the account.
const RECIPE_BASE: &str = "recipe_base";

/// Parameter of `run` that runs the command line by a shell.
const SHELL: &str = "shell";

/// Characters of a command line that only a shell gives a meaning.
const SHELL_SYNTAX: [char; 15] = [
    '|', '&', ';', '<', '>', '$', '`', '"', '\'', '*', '?', '(', ')', '\\', '~',
];

/// Parameters that decide what happens to an existing target.
const CONFLICT_PARAMS: [&str; 2] = ["mode", "on_conflict"];

/// Value of a conflict parameter that replaces the existing target.
const OVERWRITE: &str = "overwrite";

/// Value of the conflict parameter of `write` that extends the target.
const APPEND: &str = "append";

/// Largest edit distance, between names compared in lower case, at which an
/// entry of a directory is offered for a path that does not exist.
const MAX_NAME_DISTANCE: usize = 2;

/// Longest name of a program, in characters, for which a program of the path
/// is offered only at an edit distance of 1; a longer name is offered at 2.
const SHORT_PROGRAM_NAME: usize = 5;

/// Most entries of a directory that a refusal lists as the accepted names.
const MAX_LISTED: usize = 3;

/// The refusals that get a program or the accepted values here.
const REFUSALS: [ErrorCode; 15] = [
    ErrorCode::Exists,
    ErrorCode::NotFound,
    ErrorCode::UnknownField,
    ErrorCode::Stale,
    ErrorCode::Assert,
    ErrorCode::NoMatch,
    ErrorCode::Permission,
    ErrorCode::GitNotRepository,
    ErrorCode::ProgramNotFound,
    ErrorCode::OneEffect,
    ErrorCode::UnknownJob,
    ErrorCode::LogNoop,
    ErrorCode::GitSign,
    ErrorCode::InvalidValue,
    ErrorCode::MissingParam,
];

impl Engine {
    /// Gives the `E_EXISTS`, `E_NOT_FOUND` or `E_UNKNOWN_FIELD` of the report
    /// that has no `fix` the programs that resolve it. The report stays as it
    /// is when the program cannot be read again or has no such program.
    pub(crate) fn add_refusal_fix(
        &self,
        report: &mut Report,
        compiled: &Compiled,
        request: &Request,
        prepared: &Prepared,
    ) {
        if report
            .error
            .as_mut()
            .is_some_and(|error| error.fix.is_empty() && self.explain_dangling_link(error))
        {
            return;
        }
        let Some(error) = report.error.as_ref() else {
            return;
        };
        let code = error.code();
        if code == ErrorCode::GitConflict {
            if let Some(error) = report.error.as_mut() {
                keep_one_fix(error);
            }
            return;
        }
        if !error.fix.is_empty() || !REFUSALS.contains(&code) {
            return;
        }
        let Some(text) = compiled.ran.clone().or_else(|| request.program.clone()) else {
            return;
        };
        let config = request_config(prepared);
        let Ok(corrected) = self.inner.frontend.correct(&text, None, &config) else {
            return;
        };
        let mut document = corrected.ast;
        document.meta = None;
        let base = prepared
            .options
            .base
            .clone()
            .or_else(|| config.scope.base.clone());
        if code == ErrorCode::UnknownField {
            let fix = error
                .found
                .as_deref()
                .and_then(|field| self.shape_fix(&document, compiled, field));
            if let (Some(fix), Some(error)) = (fix, report.error.as_mut()) {
                error.message = format!(
                    "{}; `{}` returns records with it when `{}` is `{}`",
                    error.message, fix.command, fix.param, fix.value
                );
                error.fix.push(fix.program);
                error.details.insert(
                    "shape".to_owned(),
                    json!({"command": fix.command, "param": fix.param, "value": fix.value}),
                );
                if error.expected.is_none() {
                    error.expected = Some(json!(fix.current));
                }
            }
            return;
        }
        let fixed = self.fixes_for(&document, &report.kind, error, base.as_deref());
        if let Some(error) = report.error.as_mut() {
            let written = request.program.as_deref().unwrap_or(&text);
            fixed.apply(error, base.as_deref(), written);
        }
    }

    /// Rewrites the `E_NOT_FOUND` of a path that is a symbolic link whose
    /// target does not exist: the link exists, so listing it among the entries
    /// that would resolve the refusal would offer the same path again. Returns
    /// whether the refusal was rewritten.
    fn explain_dangling_link(&self, error: &mut Error) -> bool {
        if error.code() != ErrorCode::NotFound {
            return false;
        }
        let Some(fs) = self.inner.fs.as_deref() else {
            return false;
        };
        let Some(path) = error
            .details
            .get("path")
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned)
        else {
            return false;
        };
        let Ok(link) = AbsPath::new(&path) else {
            return false;
        };
        let Ok(target) = fs.read_link(&link) else {
            return false;
        };
        error.message = format!(
            "`{}` is a symbolic link to `{}`, which does not exist",
            link.to_language_string(),
            target.display()
        );
        error.expected = None;
        true
    }

    /// What resolves the refusal `error` of the command `command`: programs
    /// to send again, or the values that are accepted.
    fn fixes_for(
        &self,
        document: &AstDocument,
        command: &str,
        error: &Error,
        base: Option<&str>,
    ) -> Fixed {
        let skip = self.skip_missing(document, command, error);
        match error.code() {
            ErrorCode::Exists => self.exists_fixes(document, command),
            ErrorCode::NotFound => self.not_found_fixes(document, command, error, base, skip),
            ErrorCode::NoMatch => skip.map(Fixed::program).unwrap_or_default(),
            ErrorCode::Stale => self.stale_fixes(document, command, error),
            ErrorCode::Permission => self.elevated_fix(document, command, error),
            ErrorCode::GitNotRepository => self.repository_fixes(document, command, error, base),
            ErrorCode::ProgramNotFound => self.program_fixes(document, command, error),
            ErrorCode::OneEffect => self.steps_fix(document),
            ErrorCode::UnknownJob => self.job_fixes(document, error),
            ErrorCode::LogNoop => Self::log_noop_fixes(error),
            ErrorCode::GitSign => self
                .without_signing(document, command)
                .map(Fixed::program)
                .unwrap_or_default(),
            ErrorCode::InvalidValue => self.invalid_value_fixes(document, command, error),
            ErrorCode::MissingParam => self.missing_param_fixes(document, command, error),
            // No program is offered for `Assert`: `expect` raised to the number
            // found would accept every match, the unintended ones too. `actual`
            // and `sample` of the refusal carry the discrepancy and the matches.
            _ => Fixed::default(),
        }
    }

    /// The programs that resolve a missing target; when there are none, the
    /// program with `on_missing: skip` that the refusal names.
    fn not_found_fixes(
        &self,
        document: &AstDocument,
        command: &str,
        error: &Error,
        base: Option<&str>,
        skip: Option<String>,
    ) -> Fixed {
        let found = self.missing_fixes(document, command, error, base);
        if found.programs.is_empty() {
            skip.map(Fixed::program).unwrap_or(found)
        } else {
            found
        }
    }

    /// The program of a recipe without a base saved for the account, which
    /// needs no base; nothing for another missing parameter.
    fn missing_param_fixes(&self, document: &AstDocument, command: &str, error: &Error) -> Fixed {
        if error.problem.as_deref() != Some(RECIPE_BASE) {
            return Fixed::default();
        }
        self.edit_program(document, command, |stage| {
            set_param(stage, "scope", ident("account"));
            true
        })
        .map(Fixed::program)
        .unwrap_or_default()
    }

    /// The program `history` when the refusal of an operation of the log says
    /// that the history holds nothing to act on.
    fn log_noop_fixes(error: &Error) -> Fixed {
        if error.message.contains("history") {
            Fixed::program("history".to_owned())
        } else {
            Fixed::default()
        }
    }

    /// The program with `on_missing: skip`, when the command has that
    /// parameter and the refusal names it.
    fn skip_missing(&self, document: &AstDocument, command: &str, error: &Error) -> Option<String> {
        if !error.message.contains("`on_missing: skip`") {
            return None;
        }
        let spec = self.inner.registry.command(command)?;
        let param = spec.param("on_missing")?;
        if !param.ty.enum_values().contains(&"skip") {
            return None;
        }
        self.edit_program(document, command, |stage| {
            set_param(stage, "on_missing", ident("skip"));
            true
        })
    }

    /// The program that sends the call again after the file changed: with the
    /// entity tag the refusal reports, when the call guards with one, and
    /// as it is otherwise, because the plan reads the file again.
    fn stale_fixes(&self, document: &AstDocument, command: &str, error: &Error) -> Fixed {
        let guarded = self
            .inner
            .registry
            .command(command)
            .is_some_and(|spec| spec.param("if_match").is_some());
        let actual = error.actual.as_ref().and_then(serde_json::Value::as_str);
        if let (true, Some(actual)) = (guarded, actual) {
            let current = self.edit_program(document, command, |stage| {
                let written = stage
                    .args
                    .iter()
                    .any(|arg| arg.name.as_deref() == Some("if_match"));
                if written {
                    set_param(
                        stage,
                        "if_match",
                        Expr::Text {
                            v: actual.to_owned(),
                            span: None,
                        },
                    );
                }
                written
            });
            if let Some(program) = current {
                return Fixed::program(program);
            }
        }
        let carries_tag = guarded
            && self
                .edit_program(document, command, |stage| {
                    stage
                        .args
                        .iter()
                        .any(|arg| arg.name.as_deref() == Some("if_match"))
                })
                .is_some();
        if carries_tag {
            return Fixed::default();
        }
        self.print_program(document)
            .map(Fixed::program)
            .unwrap_or_default()
    }

    /// The program that runs with `privilege: elevated`, for a refusal of
    /// the system that elevation can lift.
    ///
    /// There is none for a command that removes or moves when a target is a
    /// protected path, or when the refusal comes from reading a directory
    /// that the command removes with its content: elevation would lift the
    /// last obstacle of the removal of a tree that the account does not own.
    fn elevated_fix(&self, document: &AstDocument, command: &str, error: &Error) -> Fixed {
        let removes = matches!(command, "remove" | "erase" | "move" | "rename");
        let tree = error.details.get("op").and_then(serde_json::Value::as_str) == Some("read_dir");
        if removes && tree {
            return Fixed::default();
        }
        let mut protected = false;
        if removes {
            self.edit_program(document, command, |stage| {
                protected = stage
                    .args
                    .iter()
                    .any(|arg| names_protected_path(&arg.value));
                false
            });
        }
        if protected {
            return Fixed::default();
        }
        self.edit_program(document, command, |stage| {
            if stage
                .args
                .iter()
                .any(|arg| arg.name.as_deref() == Some("privilege"))
            {
                return false;
            }
            set_param(stage, "privilege", ident("elevated"));
            true
        })
        .map(Fixed::program)
        .unwrap_or_default()
    }

    /// The program with the repository nearest to the path, or the program
    /// that creates a repository there.
    fn repository_fixes(
        &self,
        document: &AstDocument,
        command: &str,
        error: &Error,
        base: Option<&str>,
    ) -> Fixed {
        let Some(path) = error
            .details
            .get("path")
            .and_then(serde_json::Value::as_str)
        else {
            return Fixed::default();
        };
        let Some(fs) = self.inner.fs.as_deref() else {
            return Fixed::default();
        };
        let mut candidates: Vec<PathBuf> = Path::new(path)
            .ancestors()
            .skip(1)
            .filter(|ancestor| exists(fs, &ancestor.join(".git")))
            .map(Path::to_path_buf)
            .take(1)
            .collect();
        if candidates.is_empty() {
            candidates = repositories_below(fs, Path::new(path));
        }
        match candidates.as_slice() {
            [] if names_protected_path(&Expr::Text {
                v: path.to_owned(),
                span: None,
            }) =>
            {
                Fixed::default()
            }
            [] => Fixed::program(format!("git.init {}", quote(&display_path(path)))),
            [one] => {
                let target = display_path(&one.to_string_lossy());
                let program = self.edit_program(document, command, |stage| {
                    stage.args.iter_mut().fold(false, |any, arg| {
                        replace_path(&mut arg.value, path, &target, base) | any
                    })
                });
                match program {
                    Some(program) => Fixed::program(program),
                    None => Fixed::expected(vec![target]),
                }
            }
            several => Fixed::expected(
                several
                    .iter()
                    .map(|repo| display_path(&repo.to_string_lossy()))
                    .collect(),
            ),
        }
    }

    /// The program with the program of PATH that is nearest to the name that
    /// was not found.
    fn program_fixes(&self, document: &AstDocument, command: &str, error: &Error) -> Fixed {
        if let Some(program) = self.command_line_fix(document, command) {
            return Fixed::program(program);
        }
        let Some(name) = error.found.as_deref() else {
            return Fixed::default();
        };
        if let Some(own) = own_program(name) {
            return self
                .edit_program(document, command, |stage| {
                    stage.args.iter_mut().fold(false, |any, arg| {
                        replace_text(&mut arg.value, name, &own) | any
                    })
                })
                .map(Fixed::program)
                .unwrap_or_default();
        }
        let Some(fs) = self.inner.fs.as_deref() else {
            return Fixed::default();
        };
        let Some(path) = std::env::var_os("PATH") else {
            return Fixed::default();
        };
        let mut best: Option<(usize, String)> = None;
        for directory in std::env::split_paths(&path) {
            if let Some(found) = nearest_entry(fs, &directory, name)
                && best.as_ref().is_none_or(|known| &found < known)
            {
                best = Some(found);
            }
        }
        let Some((distance, nearest)) = best else {
            return Fixed::default();
        };
        if distance > program_distance_limit(name) {
            return Fixed::default();
        }
        self.edit_program(document, command, |stage| {
            stage.args.iter_mut().fold(false, |any, arg| {
                replace_text(&mut arg.value, name, &nearest) | any
            })
        })
        .map(|program| Fixed::program(program).nearest(name, &nearest))
        .unwrap_or_default()
    }

    /// The program for a command line written as one text in the first
    /// argument, which the command takes as the name of one program: the text
    /// run by `sh` when it uses the syntax of a shell (a pipe, a redirection,
    /// a variable, quotes, several commands) and the command has `shell`, the
    /// words as a list of arguments otherwise. `None` when the first argument
    /// is not a text with a space.
    fn command_line_fix(&self, document: &AstDocument, command: &str) -> Option<String> {
        let has_shell = self
            .inner
            .registry
            .command(command)
            .is_some_and(|spec| spec.param(SHELL).is_some());
        let takes_a_list = self.inner.registry.command(command).is_some_and(|spec| {
            spec.positional()
                .first()
                .is_some_and(|param| matches!(param.ty, ParamType::List(_)))
        });
        self.edit_program(document, command, |stage| {
            let Some(arg) = stage.args.iter_mut().find(|arg| arg.name.is_none()) else {
                return false;
            };
            let Expr::Text { v: line, .. } = &arg.value else {
                return false;
            };
            if !line.trim().contains(char::is_whitespace) || self.names_an_entry(line) {
                return false;
            }
            if line.contains(SHELL_SYNTAX) {
                if !has_shell {
                    return false;
                }
                set_param(stage, SHELL, ident("sh"));
                return true;
            }
            if !takes_a_list {
                return false;
            }
            let items = line
                .split_whitespace()
                .map(|word| Expr::Text {
                    v: word.to_owned(),
                    span: None,
                })
                .collect();
            arg.value = Expr::List { items, span: None };
            true
        })
    }

    /// Whether the text is the absolute path of an existing entry, such as the
    /// path of a program that contains a space, which is not a command line.
    fn names_an_entry(&self, line: &str) -> bool {
        let path = Path::new(line.trim());
        path.is_absolute() && self.inner.fs.as_deref().is_some_and(|fs| exists(fs, path))
    }

    /// The program that sends again as a read of all jobs, when the job
    /// exists in another session, and the list of the jobs otherwise.
    fn job_fixes(&self, document: &AstDocument, error: &Error) -> Fixed {
        if error.message.contains("all_sessions: true") {
            let all = self.edit_program(document, "jobs", |stage| {
                set_param(
                    stage,
                    "all_sessions",
                    Expr::Bool {
                        v: true,
                        span: None,
                    },
                );
                true
            });
            if let Some(program) = all {
                return Fixed::program(program);
            }
        }
        Fixed::program("jobs".to_owned())
    }

    /// The program with the signature of the commit switched off.
    fn without_signing(&self, document: &AstDocument, command: &str) -> Option<String> {
        let spec = self.inner.registry.command(command)?;
        spec.param("sign")?;
        self.edit_program(document, command, |stage| {
            set_param(
                stage,
                "sign",
                Expr::Bool {
                    v: false,
                    span: None,
                },
            );
            true
        })
    }

    /// The program with a range in the order that is accepted, or the
    /// listing of a directory that was given where a file is needed.
    fn invalid_value_fixes(&self, document: &AstDocument, command: &str, error: &Error) -> Fixed {
        if let Some((first, second)) = error.found.as_deref().and_then(split_range) {
            let swapped = self.edit_program(document, command, |stage| {
                stage.args.iter_mut().fold(false, |any, arg| {
                    swap_range(&mut arg.value, first, second) | any
                })
            });
            return swapped.map(Fixed::program).unwrap_or_default();
        }
        if error.message.contains("is a directory") {
            let path = error.message.split('`').nth(1).map(str::to_owned);
            if let Some(path) = path {
                return Fixed::program(format!("list {}", quote(&display_path(&path))));
            }
        }
        if let Some(serde_json::Value::Object(keys)) = &error.expected {
            let renamed = self.edit_program(document, command, |stage| {
                stage
                    .args
                    .iter_mut()
                    .fold(false, |any, arg| rename_keys(&mut arg.value, keys) | any)
            });
            if let Some(program) = renamed {
                return Fixed::program(program);
            }
        }
        Fixed::default()
    }

    /// The statements of the program as one `steps` block, which is one
    /// operation that changes several things.
    fn steps_fix(&self, document: &AstDocument) -> Fixed {
        let statements = &document.program.statements;
        let plain = statements
            .iter()
            .all(|statement| matches!(statement, Statement::Pipeline(_) | Statement::Let(_)));
        if statements.len() < 2 || !plain {
            return Fixed::default();
        }
        let mut copy = document.clone();
        copy.program.statements = vec![Statement::Steps(Steps {
            body: statements.clone(),
            span: None,
        })];
        self.print_program(&copy)
            .map(Fixed::program)
            .unwrap_or_default()
    }

    /// The program that edits the first stage named `command` of the program
    /// and prints the result; `None` when there is no such stage or the edit
    /// reports that it changed nothing.
    fn edit_program(
        &self,
        document: &AstDocument,
        command: &str,
        edit: impl FnOnce(&mut Stage) -> bool,
    ) -> Option<String> {
        let mut copy = document.clone();
        let location = locate_all(&copy)
            .into_iter()
            .find(|location| stage_name(&copy, *location) == Some(command))?;
        if !edit(stage_at_mut(&mut copy, location)?) {
            return None;
        }
        self.print_program(&copy)
    }

    /// The program with the parameter that selects the shape of records that
    /// has `field`, taken from the `shape` of the parameters of the command
    /// that produced the records; `None` when no parameter selects such a
    /// shape or the parameter already has that value.
    fn shape_fix(
        &self,
        document: &AstDocument,
        compiled: &Compiled,
        field: &str,
    ) -> Option<ShapeFix> {
        let mut pipelines = Vec::new();
        nested_pipelines(&compiled.bound.program.statements, &mut pipelines);
        for pipeline in pipelines {
            let BoundHead::Stage(stage) = &pipeline.head else {
                continue;
            };
            let Some(spec) = self.inner.registry.command(&stage.name) else {
                continue;
            };
            for param in &spec.params {
                let Some(shape) = &param.shape else {
                    continue;
                };
                let current = stage
                    .args
                    .iter()
                    .find(|arg| arg.name == param.name)
                    .and_then(value_text);
                let has: Vec<&str> = shape.output.iter().flat_map(kind_fields).collect();
                if current.as_deref() == Some(shape.value.as_str()) || !has.contains(&field) {
                    continue;
                }
                let value = literal_for(&param.ty, &shape.value)?;
                let mut copy = document.clone();
                let location = locate_all(&copy)
                    .into_iter()
                    .find(|location| stage_name(&copy, *location) == Some(stage.name.as_str()))?;
                set_param(stage_at_mut(&mut copy, location)?, &param.name, value);
                return Some(ShapeFix {
                    program: self.print_program(&copy)?,
                    command: stage.name.clone(),
                    param: param.name.clone(),
                    value: shape.value.clone(),
                    current: spec.output.iter().flat_map(kind_fields).collect(),
                });
            }
        }
        None
    }

    /// The program with the conflict parameter of the command set to
    /// `overwrite`. For `write` the value `append` is the other one that is
    /// accepted: it is listed in `expected`, not given as a second program,
    /// so that the refusal names one program.
    fn exists_fixes(&self, document: &AstDocument, command: &str) -> Fixed {
        let Some(spec) = self.inner.registry.command(command) else {
            return Fixed::default();
        };
        let Some(param) = spec.params.iter().find(|param| {
            CONFLICT_PARAMS.contains(&param.name.as_str())
                && param.ty.enum_values().contains(&OVERWRITE)
        }) else {
            return Fixed::default();
        };
        let name = param.name.clone();
        let program = self.edit_program(document, command, |stage| {
            set_param(stage, &name, ident(OVERWRITE));
            true
        });
        let mut fixed = program.map(Fixed::program).unwrap_or_default();
        if command == "write" && param.ty.enum_values().contains(&APPEND) {
            fixed.expected = Some(json!([OVERWRITE, APPEND]));
        }
        fixed
    }

    /// The program that creates the missing parent directory of a write, or
    /// the program with the path of the nearest existing entry of the
    /// directory in which the path ends.
    fn missing_fixes(
        &self,
        document: &AstDocument,
        command: &str,
        error: &Error,
        base: Option<&str>,
    ) -> Fixed {
        if command == "write"
            && error.message.contains("`parents: true`")
            && self
                .inner
                .registry
                .command(command)
                .is_some_and(|spec| spec.param("parents").is_some())
        {
            return self
                .edit_program(document, command, |stage| {
                    set_param(
                        stage,
                        "parents",
                        Expr::Bool {
                            v: true,
                            span: None,
                        },
                    );
                    true
                })
                .map(Fixed::program)
                .unwrap_or_default();
        }
        let missing = error
            .details
            .get("path")
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned)
            .or_else(|| {
                error
                    .found
                    .as_deref()
                    .and_then(|found| found.split(", ").next())
                    .map(str::to_owned)
            });
        let Some(missing) = missing else {
            return Fixed::default();
        };
        let Some(nearest) = self.nearest_existing(&missing) else {
            return self.entries_of_existing_parent(&missing);
        };
        // A path that the program already names is no fix: `diff` of a
        // missing file and its sibling would compare the sibling with itself.
        if self
            .print_program(document)
            .is_some_and(|written| written.contains(&format!("\"{nearest}\"")))
        {
            return self.entries_of_existing_parent(&missing);
        }
        let mut copy = document.clone();
        let mut replaced = false;
        for location in locate_all(&copy) {
            if let Some(stage) = stage_at_mut(&mut copy, location) {
                for arg in &mut stage.args {
                    replaced |= replace_path(&mut arg.value, &missing, &nearest, base);
                }
            }
        }
        if replaced {
            self.print_program(&copy)
                .map(|program| Fixed::program(program).nearest(&missing, &nearest))
                .unwrap_or_default()
        } else {
            self.entries_of_existing_parent(&missing)
        }
    }

    /// The names of the entries of the nearest directory above `missing` that
    /// exists, the most similar first, at most [`MAX_LISTED`]. Only names
    /// within half the length of the written name (at least 2 edits) are
    /// listed, so an unrelated file of the directory is not offered; the
    /// directory itself stands in the message, so the names are bare.
    fn entries_of_existing_parent(&self, missing: &str) -> Fixed {
        let Some(fs) = self.inner.fs.as_deref() else {
            return Fixed::default();
        };
        let Some(parent) = Path::new(missing)
            .ancestors()
            .skip(1)
            .find(|ancestor| exists(fs, ancestor))
        else {
            return Fixed::default();
        };
        let Ok(directory) = AbsPath::new(parent) else {
            return Fixed::default();
        };
        let Ok(entries) = fs.read_dir(&directory) else {
            return Fixed::default();
        };
        let wanted = Path::new(missing)
            .strip_prefix(parent)
            .ok()
            .and_then(|rest| rest.components().next())
            .map(|first| first.as_os_str().to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let mut names: Vec<(usize, String)> = entries
            .flatten()
            .map(|entry| entry.name.to_string_lossy().into_owned())
            .map(|name| (edit_distance(&wanted, &name.to_lowercase()), name))
            .collect();
        names.sort();
        let reach = (wanted.chars().count() / 2).max(2);
        let listed: Vec<String> = names
            .into_iter()
            .filter(|(distance, _)| *distance <= reach)
            .take(MAX_LISTED)
            .map(|(_, name)| name)
            .collect();
        if listed.is_empty() {
            Fixed::default()
        } else {
            Fixed::expected(listed)
        }
    }

    /// The path that replaces the first component of `missing` that does not
    /// exist by the entry of its directory that is nearest to it, and that
    /// exists as a whole; `None` when there is no such entry.
    fn nearest_existing(&self, missing: &str) -> Option<String> {
        let fs = self.inner.fs.as_deref()?;
        let mut current = PathBuf::new();
        let mut components = Path::new(missing).components();
        while let Some(component) = components.next() {
            let next = current.join(component.as_os_str());
            if matches!(component, Component::Prefix(_) | Component::RootDir) || exists(fs, &next) {
                current = next;
                continue;
            }
            let name = component.as_os_str().to_string_lossy().into_owned();
            let nearest = nearest_name(fs, &current, &name)?;
            let mut fixed = current.join(nearest);
            for rest in components {
                fixed.push(rest.as_os_str());
            }
            return exists(fs, &fixed)
                .then(|| {
                    AbsPath::new(fixed)
                        .ok()
                        .map(|path| path.to_language_string())
                })
                .flatten();
        }
        None
    }

    /// Prints a program in variant A without the trailing line break; a
    /// program of one pipeline is printed in one line, and a program with a
    /// block keeps the line breaks that separate its statements. A program on
    /// one line quotes a text with a line break with escapes, because a raw
    /// literal `r#"…"#` shown on one line would read back with the two
    /// characters `\` and `n`.
    fn print_program(&self, document: &AstDocument) -> Option<String> {
        let flat = matches!(
            document.program.statements.as_slice(),
            [Statement::Pipeline(_) | Statement::Let(_)]
        );
        let frontend = &self.inner.frontend;
        let text = if flat {
            frontend.print_on_one_line(document, SyntaxVariant::A)
        } else {
            frontend.print(document, SyntaxVariant::A)
        }
        .ok()?;
        let text = text.trim_end();
        Some(if flat {
            one_line(text)
        } else {
            text.to_owned()
        })
    }
}

/// The programs and values that resolve a refusal.
#[derive(Debug, Default)]
struct Fixed {
    programs: Vec<String>,
    expected: Option<serde_json::Value>,
    /// The name that was written and the entry that stands for it.
    nearest: Option<(String, String)>,
}

impl Fixed {
    /// Creates the details that name the program.
    fn program(program: String) -> Self {
        Self {
            programs: vec![program],
            ..Self::default()
        }
    }

    /// Creates the details that list the expected values.
    fn expected(values: Vec<String>) -> Self {
        Self {
            expected: Some(json!(values)),
            ..Self::default()
        }
    }

    /// Adds the nearest suggestion for the written text.
    fn nearest(mut self, written: &str, nearest: &str) -> Self {
        self.nearest = Some((written.to_owned(), nearest.to_owned()));
        self
    }

    /// Writes the programs and the values into the refusal. A path that the
    /// program of the call gave as relative stays relative to the base, and
    /// a name that the fix replaced is named in `found`, so that the
    /// replacement is visible.
    fn apply(self, error: &mut Error, base: Option<&str>, written: &str) {
        let relative = base.filter(|base| !written.contains(base));
        error
            .fix
            .extend(self.programs.into_iter().map(|program| match relative {
                Some(base) => strip_base(&program, base),
                None => program,
            }));
        if error.expected.is_none() {
            error.expected = self.expected;
        }
        if let Some((missing, nearest)) = self.nearest {
            let show = |path: &str| {
                relative
                    .and_then(|base| {
                        Path::new(path)
                            .strip_prefix(base)
                            .ok()
                            .map(|rest| rest.to_string_lossy().into_owned())
                    })
                    .unwrap_or_else(|| path.to_owned())
            };
            error.found = Some(format!("{}, nearest {}", show(&missing), show(&nearest)));
            error.details.insert("nearest".to_owned(), json!(nearest));
        }
    }
}

/// Makes the first of the separate calls that a refused pipeline names its
/// `fix`; the calls that follow stay in `next_steps`, in the order to send them.
pub(crate) fn offer_first_step(report: &mut Report) {
    let Some(error) = report.error.as_mut() else {
        return;
    };
    if error.code() == ErrorCode::OneEffect && error.fix.is_empty() && !error.next_steps.is_empty()
    {
        let first = error.next_steps.remove(0);
        error.fix.push(one_line(&first));
    }
}

/// Keeps the first program of a refusal as its `fix`; the others are steps
/// that come after it.
fn keep_one_fix(error: &mut Error) {
    if error.fix.len() > 1 {
        let rest = error.fix.split_off(1);
        for program in rest {
            if !error.next_steps.contains(&program) {
                error.next_steps.push(program);
            }
        }
    }
}

/// Removes the directory `base` from the paths that start a text of a program,
/// so that the program stays relative to the base of the call.
fn strip_base(program: &str, base: &str) -> String {
    let prefix = format!("\"{}/", base.trim_end_matches('/'));
    program.replace(&prefix, "\"")
}

/// Puts the line breaks of the layout of a program on one line. Line breaks
/// inside a text are written as escapes, so every one that is read here is
/// a break of the layout.
fn one_line(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_text = false;
    let mut escaped = false;
    let mut characters = text.chars().peekable();
    while let Some(character) = characters.next() {
        if in_text {
            out.push(character);
            if escaped {
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if character == '"' {
                in_text = false;
            }
            continue;
        }
        match character {
            '"' => {
                in_text = true;
                out.push(character);
            }
            '\n' => {
                while characters
                    .peek()
                    .is_some_and(|next| *next == ' ' || *next == '\t')
                {
                    characters.next();
                }
                let next = characters.peek().copied();
                let opening = out.ends_with(['[', '(', '{']);
                let closing = next.is_none_or(|next| matches!(next, ']' | ')' | '}'));
                if !opening && !closing && !out.ends_with(' ') {
                    out.push(' ');
                }
            }
            _ => out.push(character),
        }
    }
    out
}

/// The identifier `value` as an argument.
fn ident(value: &str) -> Expr {
    Expr::Ident {
        v: value.to_owned(),
        span: None,
    }
}

/// `text` as a text literal of a program.
fn quote(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The path in the form of a program, with `/` as the separator.
fn display_path(path: &str) -> String {
    AbsPath::new(path).map_or_else(|_| path.to_owned(), |path| path.to_language_string())
}

/// The directories one level below `directory` that hold a repository, in
/// the order of their names.
fn repositories_below(fs: &dyn Fs, directory: &Path) -> Vec<PathBuf> {
    let Some(entries) = AbsPath::new(directory)
        .ok()
        .and_then(|path| fs.read_dir(&path).ok())
    else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| directory.join(entry.name))
        .filter(|path| exists(fs, &path.join(".git")))
        .collect();
    found.sort();
    found
}

/// The two numbers of a text `5..2` whose first is greater than the second.
fn split_range(text: &str) -> Option<(i64, i64)> {
    let (first, second) = text.split_once("..")?;
    let (first, second) = (first.trim().parse().ok()?, second.trim().parse().ok()?);
    (first > second).then_some((first, second))
}

/// Swaps the bounds of the range `first..second` written in `expr`; returns
/// whether it found one.
fn swap_range(expr: &mut Expr, first: i64, second: i64) -> bool {
    match expr {
        Expr::Range { lo, hi, .. } if *lo == Some(first) && *hi == Some(second) => {
            *lo = Some(second);
            *hi = Some(first);
            true
        }
        Expr::List { items, .. } => items
            .iter_mut()
            .fold(false, |any, item| swap_range(item, first, second) | any),
        _ => false,
    }
}

/// Replaces the text `from` written in `expr` by `to`; returns whether it
/// found one.
fn replace_text(expr: &mut Expr, from: &str, to: &str) -> bool {
    match expr {
        Expr::Text { v, .. } if v == from => {
            *v = to.to_owned();
            true
        }
        Expr::List { items, .. } => items
            .iter_mut()
            .fold(false, |any, item| replace_text(item, from, to) | any),
        _ => false,
    }
}

/// Renames the keys of the maps written in `expr` after `keys`, an object of
/// the key found and the key the command takes; a key `outer.inner` lifts the
/// entry `inner` of the map under `outer` into the enclosing map. A key is not
/// renamed when its map already has the new key. Returns whether a key was
/// renamed.
fn rename_keys(expr: &mut Expr, keys: &serde_json::Map<String, serde_json::Value>) -> bool {
    match expr {
        Expr::List { items, .. } => items
            .iter_mut()
            .fold(false, |any, item| rename_keys(item, keys) | any),
        Expr::Map { entries, .. } => {
            let mut renamed = lift_nested(entries, keys);
            for index in 0..entries.len() {
                let Some(target) = entries
                    .get(index)
                    .and_then(|entry| keys.get(&entry.k))
                    .and_then(serde_json::Value::as_str)
                else {
                    continue;
                };
                if entries.iter().any(|entry| entry.k == target) {
                    continue;
                }
                if let Some(entry) = entries.get_mut(index) {
                    target.clone_into(&mut entry.k);
                    renamed = true;
                }
            }
            renamed
        }
        _ => false,
    }
}

/// Lifts the maps under `outer` that have a key `outer.inner` of `keys` into
/// `entries`, in the place of `outer`: every entry of such a map moves up,
/// under the new key when `keys` names one and under its own key otherwise.
/// Returns whether a map was lifted.
fn lift_nested(
    entries: &mut Vec<MapEntry>,
    keys: &serde_json::Map<String, serde_json::Value>,
) -> bool {
    let mut lifted = false;
    let mut index = 0;
    while index < entries.len() {
        let Some(moved) = nested_entries(entries, index, keys) else {
            index += 1;
            continue;
        };
        let count = moved.len();
        entries.splice(index..=index, moved);
        index += count;
        lifted = true;
    }
    lifted
}

/// The entries of the map under `entries[index]` with their keys after
/// `keys`; `None` when the entry is no map, when `keys` names none of its
/// keys, or when a key would be taken twice in the enclosing map.
fn nested_entries(
    entries: &[MapEntry],
    index: usize,
    keys: &serde_json::Map<String, serde_json::Value>,
) -> Option<Vec<MapEntry>> {
    let outer = entries.get(index)?;
    let Expr::Map { entries: inner, .. } = &outer.v else {
        return None;
    };
    let target = |item: &MapEntry| {
        keys.get(&format!("{}.{}", outer.k, item.k))
            .and_then(serde_json::Value::as_str)
    };
    if !inner.iter().any(|item| target(item).is_some()) {
        return None;
    }
    let moved: Vec<MapEntry> = inner
        .iter()
        .map(|item| MapEntry {
            k: target(item).unwrap_or(&item.k).to_owned(),
            v: item.v.clone(),
            span: None,
        })
        .collect();
    let taken = |at: usize, key: &str| {
        entries
            .iter()
            .enumerate()
            .any(|(place, entry)| place != index && entry.k == key)
            || moved.iter().take(at).any(|earlier| earlier.k == key)
    };
    let clash = moved
        .iter()
        .enumerate()
        .any(|(at, entry)| taken(at, &entry.k));
    (!clash).then_some(moved)
}

/// The program and the facts of the fix of an `E_UNKNOWN_FIELD`.
struct ShapeFix {
    program: String,
    command: String,
    param: String,
    value: String,
    /// Fields of the records the command returns by default.
    current: Vec<&'static str>,
}

/// Names of the fields of a record kind; empty for a kind without a typed
/// structure.
fn kind_fields(kind: &IoSpec) -> Vec<&'static str> {
    let IoSpec::Record(name) = kind else {
        return Vec::new();
    };
    name.parse::<RecordKind>()
        .ok()
        .and_then(TypedRecord::field_types)
        .map(|fields| fields.iter().map(|&(field, _)| field).collect())
        .unwrap_or_default()
}

/// The literal of a parameter of type `ty` that writes `value`.
fn literal_for(ty: &ParamType, value: &str) -> Option<Expr> {
    if matches!(ty, ParamType::Scalar(ScalarType::Bool)) {
        return value
            .parse::<bool>()
            .ok()
            .map(|v| Expr::Bool { v, span: None });
    }
    if ty.enum_values().contains(&value) {
        return Some(Expr::Ident {
            v: value.to_owned(),
            span: None,
        });
    }
    if matches!(ty, ParamType::Scalar(ScalarType::Int)) {
        return value
            .parse::<i64>()
            .ok()
            .map(|v| Expr::Int { v, span: None });
    }
    Some(Expr::Text {
        v: value.to_owned(),
        span: None,
    })
}

/// Whether the entry exists, without following a link.
fn exists(fs: &dyn Fs, path: &Path) -> bool {
    AbsPath::new(path)
        .ok()
        .is_some_and(|path| fs.metadata(&path, Follow::NoFollow).is_ok())
}

/// The entry of `directory` whose name, in lower case, is within
/// [`MAX_NAME_DISTANCE`] of `name` in lower case and nearest to it; among
/// equally near entries the first in lexicographic order of the names as
/// stored. An entry whose distance is not smaller than the length of the name
/// is not offered.
fn nearest_name(fs: &dyn Fs, directory: &Path, name: &str) -> Option<String> {
    nearest_entry(fs, directory, name).map(|(_, name)| name)
}

/// The entry that [`nearest_name`] finds, with its distance.
fn nearest_entry(fs: &dyn Fs, directory: &Path, name: &str) -> Option<(usize, String)> {
    let wanted = name.to_lowercase();
    let length = wanted.chars().count();
    let entries = fs.read_dir(&AbsPath::new(directory).ok()?).ok()?;
    let mut best: Option<(usize, String)> = None;
    for entry in entries.flatten() {
        let candidate = entry.name.to_string_lossy().into_owned();
        if candidate == name {
            continue;
        }
        let distance = edit_distance(&wanted, &candidate.to_lowercase());
        if distance > MAX_NAME_DISTANCE || distance >= length {
            continue;
        }
        let better = best
            .as_ref()
            .is_none_or(|(known, kept)| (distance, &candidate) < (*known, kept));
        if better {
            best = Some((distance, candidate));
        }
    }
    best
}

/// Largest edit distance at which a program of the path is offered for a
/// program that was not found: 1 for a short name, so that `nurt` is not
/// answered with `chrt`, and the distance of a path entry for a longer one.
fn program_distance_limit(name: &str) -> usize {
    if name.chars().count() <= SHORT_PROGRAM_NAME {
        1
    } else {
        MAX_NAME_DISTANCE
    }
}

/// The full path of the running executable when `name` is its name, so that a
/// program that starts the product again can be written with it.
fn own_program(name: &str) -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    let stem = exe.file_stem()?.to_str()?;
    (stem == name).then(|| display_path(&exe.to_string_lossy()))
}

/// Edit distance of two texts: insertions, deletions and substitutions of
/// one character.
pub(crate) fn edit_distance(left: &str, right: &str) -> usize {
    let right: Vec<char> = right.chars().collect();
    let mut previous: Vec<usize> = (0..=right.len()).collect();
    for (index, character) in left.chars().enumerate() {
        let mut current = vec![index + 1];
        for (column, other) in right.iter().enumerate() {
            let diagonal = previous.get(column).copied().unwrap_or(0);
            let above = previous.get(column + 1).copied().unwrap_or(0);
            let before = current.last().copied().unwrap_or(0);
            current.push(if character == *other {
                diagonal
            } else {
                diagonal.min(above).min(before) + 1
            });
        }
        previous = current;
    }
    previous.last().copied().unwrap_or(0)
}

/// Where a stage stands in a document: the statement and, for a stage after
/// the head, its position among the stages.
#[derive(Debug, Clone, Copy)]
struct Location {
    statement: usize,
    stage: Option<usize>,
}

/// Places of the stages of the pipelines and `let` bindings of the top level.
fn locate_all(document: &AstDocument) -> Vec<Location> {
    let mut found = Vec::new();
    for (statement, node) in document.program.statements.iter().enumerate() {
        let pipeline = match node {
            Statement::Pipeline(pipeline) => pipeline,
            Statement::Let(binding) => &binding.value,
            _ => continue,
        };
        if matches!(pipeline.head, Head::Stage(_)) {
            found.push(Location {
                statement,
                stage: None,
            });
        }
        for stage in 0..pipeline.stages.len() {
            found.push(Location {
                statement,
                stage: Some(stage),
            });
        }
    }
    found
}

/// The stage at `location`.
fn stage_at(document: &AstDocument, location: Location) -> Option<&Stage> {
    let pipeline = match document.program.statements.get(location.statement)? {
        Statement::Pipeline(pipeline) => pipeline,
        Statement::Let(binding) => &binding.value,
        _ => return None,
    };
    match location.stage {
        None => match &pipeline.head {
            Head::Stage(stage) => Some(stage),
            _ => None,
        },
        Some(position) => pipeline.stages.get(position),
    }
}

/// The stage at `location`, to be changed.
fn stage_at_mut(document: &mut AstDocument, location: Location) -> Option<&mut Stage> {
    let pipeline = match document.program.statements.get_mut(location.statement)? {
        Statement::Pipeline(pipeline) => pipeline,
        Statement::Let(binding) => &mut binding.value,
        _ => return None,
    };
    match location.stage {
        None => match &mut pipeline.head {
            Head::Stage(stage) => Some(stage),
            _ => None,
        },
        Some(position) => pipeline.stages.get_mut(position),
    }
}

/// Name of the stage at `location`.
fn stage_name(document: &AstDocument, location: Location) -> Option<&str> {
    stage_at(document, location).map(|stage| stage.name.as_str())
}

/// Sets a named argument of a stage, replacing the one written.
fn set_param(stage: &mut Stage, name: &str, value: Expr) {
    stage.args.retain(|arg| arg.name.as_deref() != Some(name));
    stage.args.push(Arg {
        name: Some(name.to_owned()),
        value,
        span: None,
    });
}

/// Whether a text of the argument, or of a list in it, is a protected path.
fn names_protected_path(expr: &Expr) -> bool {
    match expr {
        Expr::Text { v, .. } => {
            nurt_contracts::protect::protection(&nurt_contracts::protect::Facts::default(), v)
                .is_some()
        }
        Expr::List { items, .. } => items.iter().any(names_protected_path),
        _ => false,
    }
}

/// Replaces the text that names `missing`, as written or relative to `base`,
/// by `nearest`; a relative text stays relative when `nearest` lies under
/// `base`. Returns whether a text was replaced.
fn replace_path(expr: &mut Expr, missing: &str, nearest: &str, base: Option<&str>) -> bool {
    match expr {
        Expr::Text { v, .. } => {
            let written = Path::new(v.as_str());
            let resolved = if written.is_absolute() {
                written.to_path_buf()
            } else if let Some(base) = base {
                Path::new(base).join(written)
            } else {
                return false;
            };
            if resolved != Path::new(missing) {
                return false;
            }
            let replacement = match base {
                Some(base) if !written.is_absolute() => {
                    Path::new(nearest).strip_prefix(base).map_or_else(
                        |_| nearest.to_owned(),
                        |rest| rest.to_string_lossy().into_owned(),
                    )
                }
                _ => nearest.to_owned(),
            };
            *v = replacement;
            true
        }
        Expr::List { items, .. } => items.iter_mut().fold(false, |any, item| {
            replace_path(item, missing, nearest, base) | any
        }),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: measures the edit distance.
    #[test]
    fn measures_the_edit_distance() {
        assert_eq!(edit_distance("config", "config"), 0);
        assert_eq!(edit_distance("config", "confg"), 1);
        assert_eq!(edit_distance("config", "cnofig"), 2);
        assert_eq!(edit_distance("", "ab"), 2);
        assert_eq!(edit_distance("kitten", "sitting"), 3);
    }

    /// Covers the case: a short program name is offered a program of the path
    /// at 1 edit, a longer one at 2, and a name of the running executable is
    /// written with its full path.
    #[test]
    fn limits_the_distance_of_an_offered_program() {
        assert_eq!(program_distance_limit("nurt"), 1);
        assert_eq!(program_distance_limit("sleep"), 1);
        assert_eq!(program_distance_limit("sleeep"), MAX_NAME_DISTANCE);
        assert!(edit_distance("nurt", "chrt") > program_distance_limit("nurt"));
        assert!(edit_distance("sleeep", "sleep") <= program_distance_limit("sleeep"));
        let exe = std::env::current_exe().unwrap();
        let stem = exe.file_stem().and_then(|stem| stem.to_str()).unwrap();
        assert!(own_program(stem).is_some());
        assert!(own_program("not-the-name-of-this-test-binary").is_none());
    }

    /// A map entry with the key `k` and the value `v`.
    fn entry(k: &str, v: Expr) -> MapEntry {
        MapEntry {
            k: k.to_owned(),
            v,
            span: None,
        }
    }

    /// A text expression.
    fn text(v: &str) -> Expr {
        Expr::Text {
            v: v.to_owned(),
            span: None,
        }
    }

    /// Covers the case: a nested map with other keys is lifted whole.
    #[test]
    fn a_nested_map_with_other_keys_is_lifted_whole() {
        let inner = vec![
            entry("old", text("a")),
            entry("new", text("b")),
            entry(
                "whole_word",
                Expr::Bool {
                    v: true,
                    span: None,
                },
            ),
        ];
        let mut change = Expr::Map {
            entries: vec![entry(
                "replace",
                Expr::Map {
                    entries: inner,
                    span: None,
                },
            )],
            span: None,
        };
        let keys = json!({"replace.old": "replace", "replace.new": "with"});
        let keys = keys.as_object().unwrap();
        assert!(rename_keys(&mut change, keys));
        let Expr::Map { entries, .. } = &change else {
            unreachable!()
        };
        let names: Vec<&str> = entries.iter().map(|entry| entry.k.as_str()).collect();
        assert_eq!(names, ["replace", "with", "whole_word"]);
        assert!(matches!(&entries[0].v, Expr::Text { v, .. } if v == "a"));
    }

    /// The keys of a change written flat, `{old, new}`, become `replace` and
    /// `with`; a key that the map already has is not taken twice.
    #[test]
    fn a_flat_change_gets_the_keys_of_the_command() {
        let keys = json!({"old": "replace", "new": "with"});
        let keys = keys.as_object().unwrap();
        let names = |change: &Expr| -> Vec<String> {
            let Expr::Map { entries, .. } = change else {
                unreachable!()
            };
            entries.iter().map(|entry| entry.k.clone()).collect()
        };
        let mut flat = Expr::Map {
            entries: vec![entry("old", text("a")), entry("new", text("b"))],
            span: None,
        };
        assert!(rename_keys(&mut flat, keys));
        assert_eq!(names(&flat), ["replace", "with"]);
        let mut taken = Expr::Map {
            entries: vec![entry("old", text("a")), entry("replace", text("b"))],
            span: None,
        };
        assert!(!rename_keys(&mut taken, keys));
        assert_eq!(names(&taken), ["old", "replace"]);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
