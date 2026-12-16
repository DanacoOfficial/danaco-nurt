// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-correct::bash::session::program_execution
// Responsibility:   Methods of the session that translate the run options of programs, directories, variables and the end of a translation.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

impl<'a> Session<'a> {
    /// `fg`, `bg` and `wait` without a job, and the refusal of other
    /// operands.
    pub(super) fn job_control_of_all(
        &self,
        name: &str,
        span: Span,
        operands: &[Located<Word>],
    ) -> Result<Variants, Error> {
        if let Some(extra) = operands.first() {
            return Err(self.error(
                ErrorCode::Uncorrectable,
                "unsupported_syntax",
                extra.span,
                &[("reason", "several jobs in one command")],
            ));
        }
        let stages = match name {
            "bg" => vec![
                jobs_stage(vec![named("state", ident("suspended"))]),
                plain_stage("resume", Vec::new()),
            ],
            "fg" | "wait" => vec![jobs_stage(vec![
                named("wait", hour()),
                named("until", ident("all_finished")),
            ])],
            _ => {
                return Err(self.error(
                    ErrorCode::Uncorrectable,
                    "unsupported_syntax",
                    span,
                    &[("reason", "kill without a job")],
                ));
            }
        };
        self.job_control_result(span, stages, name)
    }

    /// Builds the result of a job control command.
    pub(super) fn job_control_result(
        &self,
        span: Span,
        stages: Vec<Stage>,
        name: &str,
    ) -> Result<Variants, Error> {
        let kind = if name == "fg" || name == "wait" {
            "job"
        } else {
            "effect"
        };
        let variants = Variants::one(stages, kind);
        self.record(
            "B36",
            CorrectionClass::Certain,
            span,
            piece_text(variants.primary()),
            "habit",
        );
        Ok(variants)
    }

    /// The identifier of the job of Nurt that a job specification of the
    /// shell names: `%1` is `j1`. A bare number is a job only for `fg` and
    /// `bg`; for `wait` and `kill` it is a process identifier.
    pub(super) fn job_id(&self, word: &Located<Word>, bare_number: bool) -> Result<Expr, Error> {
        let text = word.value.literal().unwrap_or_default();
        let digits = match text.strip_prefix('%') {
            Some(digits) => digits,
            None if bare_number => text.as_str(),
            None => "",
        };
        if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(self.error(
                ErrorCode::Uncorrectable,
                "invalid_value",
                word.span,
                &[("value", &text)],
            ));
        }
        Ok(Expr::Text {
            v: format!("j{digits}"),
            span: Some(word.span),
        })
    }

    /// `E_AMBIGUOUS`: an elevated session is not a command.
    pub(super) fn elevated_session(&self, span: Span, program: &str) -> Error {
        self.error(
            ErrorCode::Ambiguous,
            "elevated_session",
            span,
            &[("program", program)],
        )
        .with_next_step("give the command itself with the call parameter `privilege: elevated`")
        .with_next_step(
            "give the account with the call parameter `as_user: \"NAME\"` to run as another account",
        )
    }

    /// `nice [-n N] CMD`, `nice -N CMD`, `nice --adjustment=N CMD`: the
    /// translation of `CMD` with the parameter `priority: N` of `run`; the
    /// adjustment is 10 without a flag.
    pub(super) fn nice_prefix(
        &self,
        simple: &Simple,
        words: &[Located<Word>],
        input: Option<&str>,
        options: &RunOptions,
        span: Span,
    ) -> Result<Variants, Error> {
        let mut niceness: i64 = DEFAULT_ADJUSTMENT;
        let mut inner = words;
        while let Some((first, tail)) = inner.split_first() {
            let flag = first.value.raw.as_str();
            if flag == "--" {
                inner = tail;
                break;
            }
            if !flag.starts_with('-') || flag == "-" {
                break;
            }
            if flag == "-n" || flag == "--adjustment" {
                let Some((value, rest)) = tail.split_first() else {
                    return Err(self.flag_without_value(first.span, flag));
                };
                niceness = self.niceness_word(value)?;
                inner = rest;
            } else if let Some(text) = flag.strip_prefix("--adjustment=") {
                niceness = self.niceness_text(text, first.span)?;
                inner = tail;
            } else if let Some(text) = flag.strip_prefix("-n") {
                niceness = self.niceness_text(text, first.span)?;
                inner = tail;
            } else if flag[1..].bytes().all(|byte| byte.is_ascii_digit()) {
                niceness = self.niceness_text(&flag[1..], first.span)?;
                inner = tail;
            } else {
                return Err(self.unsupported_flag(first.span, flag, "nice", "run", "priority"));
            }
        }
        if inner.is_empty() {
            return Err(self.error(
                ErrorCode::Uncorrectable,
                "no_translation",
                simple.span,
                &[("command", "nice")],
            ));
        }
        let variants = self.nested_words(simple, inner, input, options)?;
        let priority = named(
            "priority",
            Expr::Int {
                v: niceness,
                span: None,
            },
        );
        self.with_run_argument(variants, priority, span)
    }

    /// `ionice [-c CLASS] [-n LEVEL] CMD`: the translation of `CMD` with the
    /// parameter `io_priority` of `run`. `ionice -c CLASS [-n LEVEL] -p PID`
    /// changes a running process: `renice io_priority: ...` on the process.
    pub(super) fn ionice_command(
        &self,
        simple: &Simple,
        words: &[Located<Word>],
        input: Option<&str>,
        options: &RunOptions,
        span: Span,
    ) -> Result<Variants, Error> {
        let mut class: Option<i64> = None;
        let mut level: Option<i64> = None;
        let mut pid: Option<Bound> = None;
        let mut inner = words;
        while let Some((first, tail)) = inner.split_first() {
            let flag = first.value.raw.as_str();
            if flag == "--" {
                inner = tail;
                break;
            }
            if !flag.starts_with('-') || flag == "-" {
                break;
            }
            let (name, value, rest) = match flag {
                "-c" | "--class" | "-n" | "--classdata" | "-p" | "--pid" => {
                    let Some((value, rest)) = tail.split_first() else {
                        return Err(self.flag_without_value(first.span, flag));
                    };
                    (flag, value, rest)
                }
                "-t" | "--ignore" => {
                    inner = tail;
                    continue;
                }
                other => {
                    return Err(self.unsupported_flag(
                        first.span,
                        other,
                        "ionice",
                        "run",
                        "io_priority",
                    ));
                }
            };
            match name {
                "-c" | "--class" => class = Some(self.small_number(value)?),
                "-n" | "--classdata" => level = Some(self.small_number(value)?),
                _ => pid = Some(self.operand(value)?),
            }
            inner = rest;
        }
        let Some(name) = io_priority_name(class.unwrap_or(2), level) else {
            return Err(self.error(
                ErrorCode::Uncorrectable,
                "invalid_value",
                span,
                &[("value", "ionice class")],
            ));
        };
        let priority = named(
            "io_priority",
            Expr::Ident {
                v: name.to_owned(),
                span: None,
            },
        );
        if let Some(pid) = pid {
            let target = self.convert(&pid, Conversion::Int).map_err(|_| {
                self.error(
                    ErrorCode::Uncorrectable,
                    "invalid_number",
                    span,
                    &[("value", "pid")],
                )
            })?;
            let processes = Stage {
                name: "processes".to_owned(),
                args: vec![named("pid", target)],
                span: Some(simple.span),
            };
            let renice = Stage {
                name: "renice".to_owned(),
                args: vec![priority],
                span: Some(simple.span),
            };
            let stages = vec![processes, renice];
            self.record(
                "B36",
                CorrectionClass::Certain,
                span,
                print_pipeline(&pipeline(&stages)),
                "habit",
            );
            return Ok(Variants::one(stages, "effect"));
        }
        if inner.is_empty() {
            return Err(self.error(
                ErrorCode::Uncorrectable,
                "no_translation",
                simple.span,
                &[("command", "ionice")],
            ));
        }
        let variants = self.nested_words(simple, inner, input, options)?;
        self.with_run_argument(variants, priority, span)
    }

    /// `exec CMD ARGS`: the program `CMD` replaces the console process, the
    /// command `exec`. The options of the line (`VAR=x exec CMD`) are kept
    /// as `env`.
    pub(super) fn exec_command(
        &self,
        simple: &Simple,
        words: &[Located<Word>],
        _input: Option<&str>,
        options: &RunOptions,
        span: Span,
    ) -> Result<Variants, Error> {
        let Some(head) = words.first() else {
            return Err(self.error(
                ErrorCode::Uncorrectable,
                "unsupported_syntax",
                simple.span,
                &[("reason", "`exec` without a command")],
            ));
        };
        if head.value.raw.starts_with('-') {
            return Err(self.unsupported_flag(
                head.span,
                head.value.raw.as_str(),
                "exec",
                "exec",
                "command, cwd, env, inherit_env",
            ));
        }
        if options.timeout.is_some() || options.background {
            return Err(self.error(
                ErrorCode::Uncorrectable,
                "options_without_program",
                options.span.unwrap_or(span),
                &[],
            ));
        }
        let translated = self.run_program_with(simple, words, None, options, false)?;
        let translated = self.apply_run_options(translated, options, simple.span)?;
        Ok(translated.map(|mut piece| {
            if let Some(stage) = piece.stages.last_mut()
                && stage.name == "run"
            {
                "exec".clone_into(&mut stage.name);
            }
            piece
        }))
    }

    /// `ulimit` with flags that set a limit: the call `session` with the
    /// parameters of the limits, which apply to every program of the session.
    /// Without a value, or with `-a`, the limits are read: `limits`.
    pub(super) fn ulimit(
        &self,
        simple: &Simple,
        words: &[Located<Word>],
        span: Span,
    ) -> Result<Variants, Error> {
        let mut args: Vec<Arg> = Vec::new();
        let mut index = 0;
        while let Some(flag_word) = words.get(index) {
            let flag = flag_word.value.raw.as_str();
            index += 1;
            match flag {
                "-a" | "--all" | "-S" | "-H" => {}
                "-n" | "-u" | "-c" | "-t" | "-v" | "-s" | "-f" => {
                    let Some(value) = words
                        .get(index)
                        .filter(|next| !next.value.raw.starts_with('-'))
                    else {
                        continue;
                    };
                    index += 1;
                    args.push(self.limit_argument(flag, value)?);
                }
                other => {
                    return Err(self.unsupported_flag(
                        flag_word.span,
                        other,
                        "ulimit",
                        "session",
                        "max_open_files, max_processes, max_file_size, max_stack, max_cpu, max_memory, core_dump",
                    ));
                }
            }
        }
        let stage = Stage {
            name: (if args.is_empty() { "limits" } else { "session" }).to_owned(),
            args,
            span: Some(simple.span),
        };
        self.record(
            "B36",
            CorrectionClass::Certain,
            span,
            super::super::tree::print_stage(&stage),
            "habit",
        );
        Ok(Variants::one(vec![stage], "other"))
    }

    /// Argument of `session` for the limit `flag` of `ulimit` with the value
    /// in `word`: the units of `ulimit` are seconds for `-t`, kibibytes for
    /// `-v`, `-s` and `-f`, and a count for `-n` and `-u`; `-c` has a
    /// translation only for 0.
    pub(super) fn limit_argument(&self, flag: &str, word: &Located<Word>) -> Result<Arg, Error> {
        let invalid = |value: &str| {
            self.error(
                ErrorCode::Uncorrectable,
                "invalid_number",
                word.span,
                &[("value", value)],
            )
        };
        let text = word.value.literal().unwrap_or_default();
        let number: u64 = text.parse().map_err(|_| invalid(&text))?;
        let kibibytes = |number: u64| {
            number
                .checked_mul(KIBIBYTE)
                .map(|v| Expr::Size { v, span: None })
                .ok_or_else(|| invalid(&text))
        };
        let count = |number: u64| {
            i64::try_from(number)
                .map(|v| Expr::Int { v, span: None })
                .map_err(|_| invalid(&text))
        };
        Ok(match flag {
            "-n" => named("max_open_files", count(number)?),
            "-u" => named("max_processes", count(number)?),
            "-t" => named(
                "max_cpu",
                Expr::Dur {
                    v: number.checked_mul(1000).ok_or_else(|| invalid(&text))?,
                    span: None,
                },
            ),
            "-v" => named("max_memory", kibibytes(number)?),
            "-s" => named("max_stack", kibibytes(number)?),
            "-f" => named("max_file_size", kibibytes(number)?),
            _ if number == 0 => named(
                "core_dump",
                Expr::Bool {
                    v: false,
                    span: None,
                },
            ),
            _ => return Err(invalid(&text)),
        })
    }

    /// Adds `argument` to the `run` of the translation of a prefix command
    /// such as `nice`; any other translation cannot take it.
    pub(super) fn with_run_argument(
        &self,
        variants: Variants,
        argument: Arg,
        span: Span,
    ) -> Result<Variants, Error> {
        let is_run = variants
            .primary()
            .stages
            .last()
            .is_some_and(|stage| stage.name == "run");
        if !is_run {
            return Err(self.error(
                ErrorCode::Uncorrectable,
                "options_without_program",
                span,
                &[],
            ));
        }
        let variants = variants.map(|mut piece| {
            if let Some(stage) = piece.stages.last_mut() {
                append_args(stage, vec![argument.clone()]);
            }
            piece
        });
        self.record(
            "B30",
            CorrectionClass::Certain,
            span,
            piece_text(variants.primary()),
            "habit",
        );
        Ok(variants)
    }

    /// Niceness written in `word`.
    pub(super) fn niceness_word(&self, word: &Located<Word>) -> Result<i64, Error> {
        let text = word.value.literal().unwrap_or_default();
        self.niceness_text(&text, word.span)
    }

    /// Niceness from -20 to 19 written in `text`.
    pub(super) fn niceness_text(&self, text: &str, span: Span) -> Result<i64, Error> {
        text.parse::<i64>()
            .ok()
            .filter(|niceness| (-20..=19).contains(niceness))
            .ok_or_else(|| {
                self.error(
                    ErrorCode::Uncorrectable,
                    "invalid_value",
                    span,
                    &[("value", text)],
                )
            })
    }

    /// Small non-negative number written in `word`.
    pub(super) fn small_number(&self, word: &Located<Word>) -> Result<i64, Error> {
        let text = word.value.literal().unwrap_or_default();
        text.parse::<i64>()
            .ok()
            .filter(|number| (0..=7).contains(number))
            .ok_or_else(|| {
                self.error(
                    ErrorCode::Uncorrectable,
                    "invalid_number",
                    word.span,
                    &[("value", text.as_str())],
                )
            })
    }

    /// `E_UNCORRECTABLE`: a flag of `command` that its translation into
    /// `target` does not have; `params` lists the parameters of the target.
    pub(super) fn unsupported_flag(
        &self,
        span: Span,
        flag: &str,
        command: &str,
        target: &str,
        params: &str,
    ) -> Error {
        self.error(
            ErrorCode::Uncorrectable,
            "flag_without_equivalent",
            span,
            &[
                ("flag", flag),
                ("command", command),
                ("target", target),
                ("params", params),
            ],
        )
    }

    /// `E_UNCORRECTABLE`: a flag that needs a value has none.
    pub(super) fn flag_without_value(&self, span: Span, flag: &str) -> Error {
        self.error(
            ErrorCode::Uncorrectable,
            "flag_without_value",
            span,
            &[("flag", flag)],
        )
    }

    /// `E_UNCORRECTABLE`: a flag of an elevating program that Nurt cannot
    /// keep.
    pub(super) fn elevated_option(&self, span: Span, flag: &str) -> Error {
        self.error(
            ErrorCode::Uncorrectable,
            "elevated_option",
            span,
            &[("flag", flag)],
        )
    }

    /// Adds run options to the translated program; they apply only to
    /// `run`.
    pub(super) fn apply_run_options(
        &self,
        variants: Variants,
        options: &RunOptions,
        span: Span,
    ) -> Result<Variants, Error> {
        if options.is_empty() {
            return Ok(variants);
        }
        let last_stage = variants.primary().stages.last();
        let is_run = last_stage.is_some_and(|stage| stage.name == "run");
        let only_timeout = options.timeout.is_some()
            && options.env.is_empty()
            && !options.background
            && !options.merge_stderr
            && !options.quiet
            && options.stderr_file.is_none()
            && options.descriptors.is_empty();
        let accepts_timeout = last_stage.is_some_and(|stage| {
            self.table
                .params
                .get(&stage.name)
                .is_some_and(|params| params.iter().any(|param| param == "timeout"))
        });
        if !is_run && !(only_timeout && accepts_timeout) {
            let problem = if options.background {
                "background_change"
            } else {
                "options_without_program"
            };
            return Err(self.error(
                ErrorCode::Uncorrectable,
                problem,
                options.span.unwrap_or(span),
                &[],
            ));
        }
        let args = self.run_args(options);
        let variants = variants.map(|mut piece| {
            if let Some(stage) = piece.stages.last_mut() {
                append_args(stage, args.clone());
            }
            piece
        });
        let text = piece_text(variants.primary());
        if !options.env.is_empty() {
            self.record(
                "B31",
                CorrectionClass::Certain,
                options.span.unwrap_or(span),
                text.clone(),
                "habit",
            );
        }
        if options.background {
            self.record(
                "B29",
                CorrectionClass::Certain,
                options.span.unwrap_or(span),
                text,
                "habit",
            );
        }
        Ok(variants)
    }

    /// The map `{NAME: value, …}` of the variables of a call.
    pub(super) fn env_map(&self, variables: &[(String, Bound)]) -> Expr {
        let entries = variables
            .iter()
            .filter_map(|(name, value)| {
                self.convert(value, Conversion::Text)
                    .ok()
                    .map(|v| MapEntry {
                        k: name.clone(),
                        v,
                        span: None,
                    })
            })
            .collect();
        Expr::Map {
            entries,
            span: None,
        }
    }

    /// Returns the arguments of the run command for the options.
    pub(super) fn run_args(&self, options: &RunOptions) -> Vec<Arg> {
        let mut args = Vec::new();
        if !options.env.is_empty() {
            args.push(named("env", self.env_map(&options.env)));
        }
        if let Some(timeout) = &options.timeout
            && let Ok(value) = self.convert(timeout, Conversion::Duration)
        {
            args.push(named("timeout", value));
        }
        if options.background {
            args.push(named(
                "background",
                Expr::Bool {
                    v: true,
                    span: None,
                },
            ));
        }
        if options.merge_stderr {
            args.push(named(
                "merge_stderr",
                Expr::Bool {
                    v: true,
                    span: None,
                },
            ));
        }
        if let Some((target, mode)) = &options.stderr_file
            && let Ok(path) = self.convert(target, Conversion::Path)
        {
            args.push(named("stderr", path));
            args.push(named(
                "mode",
                Expr::Ident {
                    v: (*mode).to_owned(),
                    span: None,
                },
            ));
        }
        if !options.descriptors.is_empty() {
            let entries = options
                .descriptors
                .iter()
                .map(|(number, operator, path)| MapEntry {
                    k: number.to_string(),
                    v: Expr::Text {
                        v: format!("{operator}{path}"),
                        span: None,
                    },
                    span: None,
                })
                .collect();
            args.push(named(
                "fds",
                Expr::Map {
                    entries,
                    span: None,
                },
            ));
        }
        if options.quiet {
            args.push(named(
                "show",
                Expr::Ident {
                    v: "none".to_owned(),
                    span: None,
                },
            ));
        }
        args
    }

    /// Translates a program that is not in the table into `run`; the
    /// working directory comes only from `cd` in the same line.
    pub(crate) fn run_program(
        &self,
        simple: &Simple,
        words: &[Located<Word>],
        cwd: Option<String>,
    ) -> Result<Variants, Error> {
        self.run_program_with(simple, words, cwd, &RunOptions::default(), false)
    }

    /// The program of a command that receives the paths of entries, which
    /// are given in full: without a `cd` in the line it runs where the call
    /// runs, and the paths do not depend on that directory.
    pub(crate) fn run_program_in_place(
        &self,
        simple: &Simple,
        words: &[Located<Word>],
    ) -> Result<Variants, Error> {
        self.run_program_with(simple, words, None, &RunOptions::default(), true)
    }

    /// Like [`Session::run_program`]; the options of the program (`env`,
    /// `timeout`, …) are part of the fixes of the missing directory, as they
    /// are part of the translation that has one.
    pub(super) fn run_program_with(
        &self,
        simple: &Simple,
        words: &[Located<Word>],
        cwd: Option<String>,
        options: &RunOptions,
        in_place: bool,
    ) -> Result<Variants, Error> {
        let program_line = self.bare_programs.get();
        let rule = if program_line {
            PROGRAM_LINE_RULE
        } else {
            "B38"
        };
        self.run_program_as(simple, words, cwd, options, program_line || in_place, rule)
    }

    /// Builds the `run` of the words as written. `bare` allows a program
    /// without a directory (it runs where the call runs); `rule` is the rule
    /// that is reported for the translation.
    pub(super) fn run_program_as(
        &self,
        simple: &Simple,
        words: &[Located<Word>],
        cwd: Option<String>,
        options: &RunOptions,
        bare: bool,
        rule: &str,
    ) -> Result<Variants, Error> {
        self.reject_glob(words)?;
        let mut items = Vec::new();
        for word in words {
            items.push(match self.operand(word)? {
                Bound::Node(Expr::Ref(reference)) => Expr::Spread {
                    x: Box::new(Expr::Ref(reference)),
                    span: Some(word.span),
                },
                bound => self.convert(&bound, Conversion::Text)?,
            });
        }
        let command = Expr::List { items, span: None };
        let cwd = cwd.or_else(|| self.cwd.borrow().clone());
        let mut args = vec![positional(command.clone())];
        match cwd {
            Some(directory) => args.push(named(
                "cwd",
                Expr::Text {
                    v: directory,
                    span: None,
                },
            )),
            None if bare => {}
            None => return Err(self.missing_directory(simple, command, words, options)),
        }
        let stage = Stage {
            name: "run".to_owned(),
            args,
            span: Some(simple.span),
        };
        self.record(
            rule,
            CorrectionClass::Certain,
            simple.span,
            super::super::tree::print_stage(&stage),
            "habit",
        );
        Ok(Variants::one(vec![stage], "exec"))
    }

    /// Builds the error of a missing directory.
    pub(super) fn missing_directory(
        &self,
        simple: &Simple,
        command: Expr,
        words: &[Located<Word>],
        options: &RunOptions,
    ) -> Error {
        let mut error = self.error(
            ErrorCode::Uncorrectable,
            "working_directory",
            simple.span,
            &[],
        );
        for candidate in self.directory_candidates(words) {
            let mut args = vec![
                positional(command.clone()),
                named(
                    "cwd",
                    Expr::Text {
                        v: candidate,
                        span: None,
                    },
                ),
            ];
            args.extend(self.run_args(options));
            let stage = Stage {
                name: "run".to_owned(),
                args,
                span: None,
            };
            error = error.with_fix(super::super::tree::print_stage(&stage));
        }
        error
    }

    /// Candidates of a working directory taken only from explicit data:
    /// the call parameter `base` and the directories of absolute paths in
    /// the command.
    pub(crate) fn directory_candidates(&self, words: &[Located<Word>]) -> Vec<String> {
        let mut candidates: Vec<String> = self
            .context
            .base
            .map(trim_trailing_slash)
            .into_iter()
            .collect();
        for word in words {
            let Some(text) = word.value.literal() else {
                continue;
            };
            if !is_absolute(&text) {
                continue;
            }
            let trimmed = trim_trailing_slash(&text);
            let parent = match trimmed.rfind('/') {
                Some(0) => "/".to_owned(),
                Some(index) => trimmed[..index].to_owned(),
                None => continue,
            };
            if !candidates.contains(&parent) {
                candidates.push(parent);
            }
        }
        candidates.truncate(MAX_ALTERNATIVES);
        candidates
    }

    /// Rejects unquoted shell patterns, which the shell expands before the
    /// command runs.
    pub(crate) fn reject_glob(&self, words: &[Located<Word>]) -> Result<(), Error> {
        match words.iter().find(|word| is_glob(&word.value)) {
            Some(word) => Err(self.pattern_error(word)),
            None => Ok(()),
        }
    }

    /// Builds the error of a pattern that cannot be translated.
    pub(crate) fn pattern_error(&self, word: &Located<Word>) -> Error {
        self.error(
            ErrorCode::Uncorrectable,
            "unsupported_pattern",
            word.span,
            &[("pattern", &word.value.raw)],
        )
    }

    /// Binds an operand word: literal text, a `let` reference for `$NAME`,
    /// or a named result for `$(…)`. Empty quotes around a single expansion
    /// (`"$NAME"`) do not change it.
    pub(crate) fn operand(&self, word: &Located<Word>) -> Result<Bound, Error> {
        if let Some(text) = word.value.literal() {
            return Ok(Bound::Word {
                text,
                span: word.span,
                bare: word.value.is_bare(),
            });
        }
        let parts: Vec<&WordPart> = word
            .value
            .parts
            .iter()
            .filter(|part| !matches!(part, WordPart::Literal { text, .. } if text.is_empty()))
            .collect();
        match parts.as_slice() {
            [WordPart::Variable { name, .. }] if is_plain_name(name) => self.variable(name, word),
            [
                WordPart::Substitution {
                    body,
                    arithmetic: false,
                    ..
                },
            ] => produce::substitution(self, body, word),
            _ if is_value_word(&word.value) && self.names_known(&word.value) => {
                self.value_word(word).map(Bound::Node)
            }
            _ => Err(self.expansion_error(word)),
        }
    }

    /// Builds the error of a variable that cannot be translated.
    pub(crate) fn variable(&self, name: &str, word: &Located<Word>) -> Result<Bound, Error> {
        let lower = name.to_ascii_lowercase();
        if self.is_named(&lower) {
            let reference = Ref {
                name: lower.clone(),
                fields: Vec::new(),
                span: Some(word.span),
            };
            self.record(
                "B25",
                CorrectionClass::Certain,
                word.span,
                format!("@{lower}"),
                "ref",
            );
            return Ok(Bound::Node(Expr::Ref(reference)));
        }
        if let Some(expr) = self.special_variable(name, word.span) {
            return Ok(Bound::Node(expr));
        }
        Err(self.unknown_variable(name, word.span, "unknown_variable"))
    }

    /// Error for a variable that is not substituted; a variable of the host
    /// (`$HOME`, `$PWD`) points to `host` or `base`.
    pub(crate) fn unknown_variable(&self, name: &str, span: Span, problem: &str) -> Error {
        let base_name = name.split('[').next().unwrap_or(name);
        match self.table.value_str("host_variables", base_name) {
            Some(hint) => self.error(
                ErrorCode::Uncorrectable,
                "host_variable",
                span,
                &[("name", name), ("hint", hint)],
            ),
            None => {
                let lower = name.to_ascii_lowercase();
                self.error(
                    ErrorCode::Uncorrectable,
                    problem,
                    span,
                    &[("name", name), ("lower", &lower)],
                )
            }
        }
    }

    /// Builds the error of an expansion that cannot be translated.
    pub(super) fn expansion_error(&self, word: &Located<Word>) -> Error {
        let variable = word.value.parts.iter().find_map(|part| match part {
            WordPart::Variable { name, .. } => Some(name.clone()),
            _ => None,
        });
        let in_text = word.value.parts.len() > 1
            && word.value.parts.iter().any(|part| {
                matches!(
                    part,
                    WordPart::Substitution {
                        arithmetic: false,
                        ..
                    }
                )
            });
        match variable {
            Some(name) => self.unknown_variable(&name, word.span, "variable_in_text"),
            None if in_text => self.error(
                ErrorCode::Uncorrectable,
                "command_substitution_in_text",
                word.span,
                &[],
            ),
            None => self.error(
                ErrorCode::Uncorrectable,
                "command_substitution",
                word.span,
                &[],
            ),
        }
    }

    /// Resolves a path word: absolute paths are kept, relative paths are
    /// joined to the directory of `cd` in the same line or to the call
    /// parameter `base`; without either they are an error.
    pub(super) fn path(&self, text: &str, span: Span, bare: bool) -> Result<Expr, Error> {
        if is_absolute(text) {
            let value = trim_trailing_slash(text);
            if bare {
                self.record(
                    "L21",
                    CorrectionClass::Certain,
                    span,
                    super::super::tree::print_text(&value),
                    "path",
                );
            }
            return Ok(Expr::Text {
                v: value,
                span: Some(span),
            });
        }
        if bare && (text == "~" || text.starts_with("~/")) {
            return Ok(Expr::Text {
                v: trim_trailing_slash(text),
                span: Some(span),
            });
        }
        if let Some(directory) = self.cwd.borrow().as_deref() {
            return Ok(Expr::Text {
                v: join_path(directory, text),
                span: Some(span),
            });
        }
        if let Some(base) = self.context.base {
            let value = join_path(&trim_trailing_slash(base), text);
            self.record(
                "L23",
                CorrectionClass::Certain,
                span,
                super::super::tree::print_text(&value),
                "path",
            );
            return Ok(Expr::Text {
                v: value,
                span: Some(span),
            });
        }
        Err(self.error(
            ErrorCode::PathRelative,
            "relative_path",
            span,
            &[("path", text)],
        ))
    }

    /// Runs `f` with a working directory set for the resolution of
    /// relative operands, restoring the previous one afterwards.
    pub(crate) fn with_directory<T>(&self, directory: Option<String>, f: impl FnOnce() -> T) -> T {
        let previous = self.cwd.replace(directory);
        let result = f();
        *self.cwd.borrow_mut() = previous;
        result
    }

    /// Whether the command being translated is the head of a pipeline with
    /// further commands.
    pub(crate) fn followed(&self) -> bool {
        self.followed.get()
    }

    /// Returns the current directory of the session, if it is known.
    pub(crate) fn directory(&self) -> Option<String> {
        self.cwd.borrow().clone()
    }

    /// Records a named result for a command substitution and returns its
    /// name.
    pub(crate) fn bind_let(&self, pipeline: Pipeline) -> String {
        let mut log = self.log.borrow_mut();
        let mut name = "x".to_owned();
        let mut suffix = 1;
        while self.context.lets.contains(&name) || log.lets.iter().any(|known| known.name == name) {
            suffix += 1;
            name = format!("x{suffix}");
        }
        log.lets.push(Let {
            name: name.clone(),
            value: pipeline,
            span: None,
        });
        name
    }

    /// Records the named result of `NAME=$(CMD)` and returns its text.
    pub(crate) fn bind_named_let(&self, name: &str, pipeline: Pipeline) -> String {
        let value = Let {
            name: name.to_owned(),
            value: pipeline,
            span: None,
        };
        let text = print_program(vec![Statement::Let(value.clone())]);
        let mut log = self.log.borrow_mut();
        log.lets.push(value);
        log.named.push(name.to_owned());
        text
    }

    /// Whether `name` is a result of the call or of an assignment before.
    pub(crate) fn is_named(&self, name: &str) -> bool {
        self.context.lets.iter().any(|known| known == name)
            || self.log.borrow().named.iter().any(|known| known == name)
    }

    /// Records a correction of the rule.
    pub(crate) fn record(
        &self,
        rule: &str,
        class: CorrectionClass,
        span: Span,
        to: String,
        kind: &'static str,
    ) {
        let mut log = self.log.borrow_mut();
        if log
            .corrections
            .iter()
            .any(|known| known.rule == rule && known.span == span)
        {
            return;
        }
        log.corrections.push(Pending {
            rule: rule.to_owned(),
            class,
            span,
            shown: None,
            to,
            kind,
        });
    }

    /// Records the correction of a pipe (`B24`) for the command at `span`
    /// that became the stage `stage`. The correction shows the pipe sign
    /// before the command and its Nurt form `|>`: the command itself is the
    /// correction of its own rule. When the sign is not on the line of the
    /// command, the correction shows the command and the stage.
    pub(crate) fn record_pipe(&self, span: Span, stage: String) {
        const RULE: &str = "B24";
        let sign = self.pipe_sign(span);
        let mut log = self.log.borrow_mut();
        if log
            .corrections
            .iter()
            .any(|known| known.rule == RULE && known.span == span)
        {
            return;
        }
        log.corrections.push(Pending {
            rule: RULE.to_owned(),
            class: CorrectionClass::Certain,
            span,
            shown: sign,
            to: if sign.is_some() {
                "|>".to_owned()
            } else {
                stage
            },
            kind: "pipe",
        });
    }

    /// Span of the pipe sign written before the command at `span`, on its
    /// line and with only spaces between them.
    fn pipe_sign(&self, span: Span) -> Option<Span> {
        let chars = self.lines.get(span.line.checked_sub(1)? as usize)?;
        let before = chars.get(..span.column.checked_sub(1)? as usize)?;
        let at = before.iter().rposition(|sign| *sign == '|')?;
        if !before
            .get(at + 1..)?
            .iter()
            .all(|space| space.is_whitespace())
        {
            return None;
        }
        let column = u32::try_from(at + 1).ok()?;
        Some(Span {
            line: span.line,
            column,
            end_line: span.line,
            end_column: column + 1,
        })
    }

    /// Records an assumption of the rule for the key.
    pub(crate) fn assume(&self, rule: &str, key: &str) {
        let Some(text) = self.table.assumption(key) else {
            return;
        };
        let mut log = self.log.borrow_mut();
        if !log
            .assumptions
            .iter()
            .any(|known| known.rule == rule && known.text == text)
        {
            log.assumptions.push(Assumption {
                rule: rule.to_owned(),
                text: text.to_owned(),
            });
        }
    }

    /// Text of the source between the positions of a span.
    pub(crate) fn source(&self, span: Span) -> String {
        let mut text = String::new();
        for line in span.line..=span.end_line {
            let Some(chars) = self.lines.get(line as usize - 1) else {
                break;
            };
            let start = if line == span.line {
                span.column as usize - 1
            } else {
                0
            };
            let end = if line == span.end_line {
                span.end_column as usize - 1
            } else {
                chars.len()
            };
            text.extend(chars.iter().take(end.min(chars.len())).skip(start));
            if line != span.end_line {
                text.push('\n');
            }
        }
        text
    }

    /// Builds an error from the message table.
    pub(crate) fn error(
        &self,
        code: ErrorCode,
        problem: &str,
        span: Span,
        vars: &[(&str, &str)],
    ) -> Error {
        let message = self.table.message(problem);
        let mut text = message.map_or_else(|| problem.replace('_', " "), |m| m.message.clone());
        for (name, value) in vars {
            text = text.replace(&format!("{{{name}}}"), value);
        }
        let length = if span.line == span.end_line {
            span.end_column.saturating_sub(span.column)
        } else {
            0
        };
        let error = Error::new(code, text)
            .with_stage(ErrorStage::Parse)
            .with_at(At::new(span.line, span.column, length))
            .with_found(self.source(span))
            .with_problem(problem);
        match message.and_then(|m| m.help.as_deref()) {
            Some(help) => error.with_help(help),
            None => error,
        }
    }

    /// The error of a construct that has no translation. The error names the
    /// construct and the forms of Nurt that replace it; it never offers a
    /// shell as the way to run the text unchanged.
    pub(crate) fn loop_error(&self, span: Span, keyword: &str) -> Error {
        self.error(
            ErrorCode::Uncorrectable,
            "loop",
            span,
            &[("keyword", keyword)],
        )
    }

    /// Returns the alternative branch of the steps from the index.
    pub(super) fn alternative_branch(&self, steps: &[Step<'_>], index: usize) -> Error {
        let span = steps.get(index).map_or(
            Span {
                line: 1,
                column: 1,
                end_line: 1,
                end_column: 1,
            },
            |step| step.pipe.span,
        );
        let mut error = self.error(ErrorCode::Uncorrectable, "alternative_branch", span, &[]);
        let quiet = Session::new(self.table, self.context, "");
        let left = Session {
            lines: self.lines.clone(),
            ..quiet
        };
        if let Ok(statements) = left.statements(steps.get(..index).unwrap_or_default()) {
            for (variants, _) in statements {
                error = error.with_fix(left.program_text(&variants));
            }
        }
        let right = Session {
            lines: self.lines.clone(),
            ..Session::new(self.table, self.context, "")
        };
        let mut tail: Vec<Step<'_>> = steps.get(index..).unwrap_or_default().to_vec();
        if let Some(head) = tail.first_mut() {
            head.link = Link::First;
        }
        if let Ok(statements) = right.statements(&tail) {
            for (variants, _) in statements {
                error = error.with_next_step(right.program_text(&variants));
            }
        }
        error
    }

    /// Program text of the primary interpretation with the named results it
    /// uses.
    pub(crate) fn program_text(&self, variants: &Variants) -> String {
        let mut statements: Vec<Statement> = self
            .log
            .borrow()
            .lets
            .iter()
            .cloned()
            .map(Statement::Let)
            .collect();
        statements.push(Statement::Pipeline(pipeline(&variants.primary().stages)));
        print_program(statements)
    }

    /// Finishes the translation of a live command.
    pub(super) fn finish_live(
        &self,
        statements: Vec<(Variants, Span)>,
    ) -> Result<Translation, Error> {
        if statements.len() > 1 {
            return Err(self.several_programs(&statements));
        }
        let Some((variants, _)) = statements.into_iter().next() else {
            return self.results_only();
        };
        let effect = self.has_effect(variants.primary());
        let probable = self
            .log
            .borrow()
            .corrections
            .iter()
            .any(|c| c.class == CorrectionClass::Probable);
        if probable && effect {
            return Err(self.ambiguous(&variants));
        }
        Ok(self.translation(vec![variants]))
    }

    /// Finishes the translation of a script.
    pub(super) fn finish_script(
        &self,
        statements: Vec<(Variants, Span)>,
    ) -> Result<Translation, Error> {
        if statements.is_empty() {
            return self.results_only();
        }
        Ok(self.translation(
            statements
                .into_iter()
                .map(|(variants, _)| variants)
                .collect(),
        ))
    }

    /// Translation of a line that only names results; without them the line
    /// has no program.
    pub(super) fn results_only(&self) -> Result<Translation, Error> {
        if self.log.borrow().lets.is_empty() && !self.strict_only.get() {
            return Err(self.error(
                ErrorCode::Uncorrectable,
                "current_directory",
                first_span(&self.lines),
                &[],
            ));
        }
        Ok(self.translation(Vec::new()))
    }

    /// Builds the error of statements that run several programs.
    pub(super) fn several_programs(&self, statements: &[(Variants, Span)]) -> Error {
        let effects: Vec<String> = statements
            .iter()
            .flat_map(|(variants, _)| variants.primary().stages.iter())
            .filter(|stage| self.table.has_effect(&stage.name))
            .map(|stage| stage.name.clone())
            .collect();
        let span = statements
            .iter()
            .map(|(_, span)| *span)
            .reduce(syntax::join)
            .unwrap_or_else(|| first_span(&self.lines));
        let (code, problem) = if effects.is_empty() {
            (ErrorCode::Uncorrectable, "several_programs")
        } else {
            (ErrorCode::OneEffect, "one_effect")
        };
        let names = effects.join(", ");
        let mut error = self.error(code, problem, span, &[("stages", &names)]);
        let programs: Vec<String> = statements
            .iter()
            .map(|(variants, _)| self.program_text(variants))
            .collect();
        if code == ErrorCode::OneEffect {
            error = error.with_candidate(Candidate {
                rank: 1,
                reference: None,
                program: steps_text(&programs),
                why: None,
            });
        }
        for program in programs {
            error = error.with_next_step(program);
        }
        error
    }

    /// Builds the error of ambiguous variants.
    pub(super) fn ambiguous(&self, variants: &Variants) -> Error {
        let span = self
            .log
            .borrow()
            .corrections
            .iter()
            .find(|c| c.class == CorrectionClass::Probable)
            .map_or_else(|| first_span(&self.lines), |c| c.span);
        let mut error = self.error(ErrorCode::Ambiguous, "probable_change", span, &[]);
        for (rank, piece) in variants.0.iter().take(MAX_ALTERNATIVES).enumerate() {
            let text = self.program_text(&Variants(vec![piece.clone()]));
            error = error.with_candidate(Candidate {
                rank: u32::try_from(rank + 1).unwrap_or(u32::MAX),
                reference: None,
                program: text,
                why: piece
                    .why
                    .as_deref()
                    .and_then(|key| self.table.assumption(key))
                    .map(str::to_owned),
            });
        }
        error
    }

    /// Builds the translation: the primary program, at most three distinct
    /// alternatives and the corrections ordered by their position.
    pub(super) fn translation(&self, statements: Vec<Variants>) -> Translation {
        let log = self.log.borrow();
        let lets: Vec<Statement> = log.lets.iter().cloned().map(Statement::Let).collect();
        let build = |index: usize| -> AstDocument {
            let mut all = lets.clone();
            for variants in &statements {
                let piece = variants.0.get(index).unwrap_or_else(|| variants.primary());
                all.push(Statement::Pipeline(pipeline(&piece.stages)));
            }
            document(all)
        };
        let tree = build(0);
        let mut texts = vec![print_document(&tree)];
        let mut alternatives = Vec::new();
        for index in 1..=MAX_ALTERNATIVES {
            if statements.iter().all(|variants| variants.0.len() <= index) {
                break;
            }
            let alternative = build(index);
            let text = print_document(&alternative);
            if !texts.contains(&text) {
                texts.push(text);
                alternatives.push(alternative);
            }
        }
        let alternative_texts = texts.split_off(1);
        let mut pending: Vec<&Pending> = log.corrections.iter().collect();
        pending.sort_by_key(|item| (item.span.line, item.span.column));
        let rules = pending
            .into_iter()
            .enumerate()
            .filter_map(|(index, item)| self.correction(index, item, &alternative_texts))
            .collect();
        Translation {
            tree,
            rules,
            assumptions: log.assumptions.clone(),
            alternatives,
        }
    }

    /// Builds the correction of the pending item at the index.
    pub(super) fn correction(
        &self,
        index: usize,
        pending: &Pending,
        alternatives: &[String],
    ) -> Option<Correction> {
        let span = pending.shown.unwrap_or(pending.span);
        let length =
            (span.line == span.end_line).then(|| span.end_column.saturating_sub(span.column));
        let written = report::Correction {
            id: format!("C{}", index + 1),
            rule: pending.rule.clone(),
            class: pending.class,
            at: Some(TextPosition {
                line: span.line,
                column: span.column,
                length,
            }),
            from: self.source(span),
            to: pending.to.clone(),
            kind: Some(pending.kind.to_owned()),
            alternatives: if pending.class == CorrectionClass::Probable {
                alternatives.to_vec()
            } else {
                Vec::new()
            },
        };
        Correction::try_from(written).ok()
    }

    /// Builds the translation of a program of constructs written as text:
    /// the corrections of the session and of the translated parts, and the
    /// tree read back from the text, so that the result always parses.
    pub(crate) fn construct_translation(
        &self,
        text: String,
        parts: Vec<Correction>,
        assumptions: Vec<Assumption>,
    ) -> Result<Translation, Error> {
        let tree = nurt_syntax::parse::parse(
            &text,
            nurt_syntax::parse::Variant::A,
            &nurt_syntax::parse::ParseOptions::default(),
        )
        .map_err(|error| {
            Error::new(
                ErrorCode::InternalCorrection,
                format!("the translated program does not parse: {error}\n{text}"),
            )
        })?;
        let log = self.log.borrow();
        let mut pending: Vec<&Pending> = log.corrections.iter().collect();
        pending.sort_by_key(|item| (item.span.line, item.span.column));
        let mut rules: Vec<Correction> = pending
            .into_iter()
            .enumerate()
            .filter_map(|(index, item)| self.correction(index, item, &[]))
            .collect();
        rules.extend(parts);
        for (index, rule) in rules.iter_mut().enumerate() {
            rule.id = format!("C{}", index + 1);
        }
        let mut all = log.assumptions.clone();
        all.extend(assumptions);
        Ok(Translation {
            tree,
            rules,
            assumptions: all,
            alternatives: Vec::new(),
        })
    }

    /// Reports whether the piece has an effect.
    pub(crate) fn has_effect(&self, piece: &Piece) -> bool {
        piece
            .stages
            .iter()
            .any(|stage| self.table.has_effect(&stage.name))
    }

    /// Returns the kind of the redirection operator.
    pub(crate) fn redirect_kind(op: RedirectOp) -> Option<&'static str> {
        match op {
            RedirectOp::Out | RedirectOp::Clobber | RedirectOp::OutErr => Some("overwrite"),
            RedirectOp::Append | RedirectOp::AppendOutErr => Some("append"),
            _ => None,
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
