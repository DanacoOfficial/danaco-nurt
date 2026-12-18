// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-correct::bash::session::descriptors_and_coprocesses
// Responsibility:   Methods of the session that translate descriptors, sockets, coprocesses, process substitutions and job control.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

impl<'a> Session<'a> {
    /// A statement that opens, writes to, reads from or closes a connection
    /// or a coprocess kept as a descriptor of the shell. `Ok(None)` when the
    /// statement is not one of them; `Ok(Some(None))` when it translates to
    /// nothing because it only opens or closes.
    ///
    /// * `exec 3<>/dev/tcp/HOST/PORT` opens (`/dev/udp/` for a datagram),
    ///   `exec 3>&-` closes.
    /// * `echo TEXT >&3` and `printf TEXT >&3` collect the text to send.
    /// * `cat <&3` is the exchange: `net.tcp "HOST" PORT send: "TEXT" |> select
    ///   data`.
    /// * `coproc cmd args` starts the program as `run [...] coproc: "COPROC"`;
    ///   `echo TEXT >&"${COPROC[1]}"` sends a line to it.
    pub(super) fn stream_statement(
        &self,
        simple: &Simple,
    ) -> Result<Option<Option<Variants>>, Error> {
        let first = self.word(simple, 0);
        if first.as_deref() == Some("coproc") {
            return self
                .coproc_start(simple)
                .map(|variants| Some(Some(variants)));
        }
        if first.as_deref() == Some("exec") && simple.words.len() == 1 {
            let closed = self.exec_descriptors(simple)?;
            return match closed.as_slice() {
                [] => Ok(Some(None)),
                [socket] => Ok(Some(Some(self.socket_exchange(simple.span, socket, false)))),
                _ => Err(self.error(
                    ErrorCode::Uncorrectable,
                    "unsupported_syntax",
                    simple.span,
                    &[("reason", "several connections closed by one exec")],
                )),
            };
        }
        if self.sockets.borrow().is_empty() && self.coprocs.borrow().is_empty() {
            return Ok(None);
        }
        let [redirection] = simple.redirects.as_slice() else {
            return Ok(None);
        };
        let target = redirection
            .target
            .as_ref()
            .and_then(|target| descriptor_target(&target.value));
        let Some(target) = target else {
            return Ok(None);
        };
        match (first.as_deref(), redirection.redirect.fd, redirection.redirect.op) {
            (Some("echo" | "printf"), None | Some(1), RedirectOp::DupOut) => {
                let text = self.written_text(simple)?;
                if let Descriptor::Number(number) = target
                    && let Some(socket) = self
                        .sockets
                        .borrow_mut()
                        .iter_mut()
                        .find(|socket| socket.number == number)
                {
                    socket.sent.push_str(&text);
                    return Ok(Some(None));
                }
                if let Descriptor::Coproc(name, 1) = &target
                    && let Some(command) = self.coproc_command(name)
                {
                    let line = text.strip_suffix('\n').unwrap_or(&text).to_owned();
                    return Ok(Some(Some(self.coproc_call(
                        simple,
                        name,
                        command,
                        vec![named("send", plain_text(&line))],
                    ))));
                }
                Ok(None)
            }
            (Some("cat"), None | Some(0), RedirectOp::DupIn) if simple.words.len() == 1 => {
                match target {
                    Descriptor::Number(number) => {
                        let found = self
                            .sockets
                            .borrow()
                            .iter()
                            .position(|socket| socket.number == number);
                        let Some(position) = found else {
                            return Ok(None);
                        };
                        let socket = self.sockets.borrow_mut().remove(position);
                        Ok(Some(Some(self.socket_exchange(simple.span, &socket, true))))
                    }
                    Descriptor::Coproc(name, 0) if self.coproc_command(&name).is_some() => {
                        Err(self.error(
                            ErrorCode::Uncorrectable,
                            "unsupported_syntax",
                            simple.span,
                            &[(
                                "reason",
                                "reading a coprocess to its end; read a number of lines with `receive: N` or up to a line with `until: /pattern/` on the run of the coprocess",
                            )],
                        ))
                    }
                    Descriptor::Coproc(..) => Ok(None),
                }
            }
            (Some("read"), None | Some(0), RedirectOp::DupIn) => {
                if let Descriptor::Coproc(name, 0) = &target
                    && let Some(command) = self.coproc_command(name)
                {
                    let call = self.coproc_call(
                        simple,
                        name,
                        command,
                        vec![named(
                            "receive",
                            Expr::Int {
                                v: 1,
                                span: None,
                            },
                        )],
                    );
                    return Err(self.error(
                        ErrorCode::Uncorrectable,
                        "unsupported_syntax",
                        simple.span,
                        &[(
                            "reason",
                            "read of a variable from a connection or a coprocess; the line is the field `lines` of the result of the call",
                        )],
                    )
                    .with_fix(piece_text(call.primary())));
                }
                Ok(None)
            }
            _ => Ok(None),
        }
    }

    /// `exec 3<>/dev/tcp/HOST/PORT`, `exec 3<>/dev/udp/HOST/PORT` and
    /// `exec 3>&-`; returns the connections that the statement closed.
    pub(super) fn exec_descriptors(&self, simple: &Simple) -> Result<Vec<Socket>, Error> {
        let unsupported = |redirection: &syntax::Redirection| {
            self.error(
                ErrorCode::Uncorrectable,
                "unsupported_redirection",
                redirection.span,
                &[("operator", redirection.redirect.op.as_str())],
            )
        };
        if simple.redirects.is_empty() {
            return Err(self.error(
                ErrorCode::Uncorrectable,
                "unsupported_syntax",
                simple.span,
                &[("reason", "exec without a redirection")],
            ));
        }
        let mut closed = Vec::new();
        for redirection in &simple.redirects {
            let Some(number) = redirection.redirect.fd.filter(|number| *number >= 3) else {
                return Err(unsupported(redirection));
            };
            let target = redirection
                .target
                .as_ref()
                .and_then(|target| target.value.literal())
                .ok_or_else(|| unsupported(redirection))?;
            match redirection.redirect.op {
                RedirectOp::DupOut | RedirectOp::DupIn if target == "-" => {
                    let mut sockets = self.sockets.borrow_mut();
                    if let Some(position) =
                        sockets.iter().position(|socket| socket.number == number)
                    {
                        closed.push(sockets.remove(position));
                    }
                }
                RedirectOp::ReadWrite => {
                    let socket =
                        socket_of(number, &target).ok_or_else(|| unsupported(redirection))?;
                    let mut sockets = self.sockets.borrow_mut();
                    sockets.retain(|known| known.number != number);
                    sockets.push(socket);
                }
                _ => return Err(unsupported(redirection)),
            }
        }
        Ok(closed)
    }

    /// The text that `echo` or `printf` writes: the words joined by spaces and
    /// a line break, or the formatted text; `-n` and `-e` are understood.
    pub(super) fn written_text(&self, simple: &Simple) -> Result<String, Error> {
        let unsupported = |reason: &str| {
            self.error(
                ErrorCode::Uncorrectable,
                "unsupported_syntax",
                simple.span,
                &[("reason", reason)],
            )
        };
        let mut texts = Vec::new();
        for word in simple.words.get(1..).unwrap_or_default() {
            texts.push(
                word.value
                    .literal()
                    .ok_or_else(|| unsupported("a value in the text written to a descriptor"))?,
            );
        }
        if self.word(simple, 0).as_deref() == Some("printf") {
            let Some((format, rest)) = texts.split_first() else {
                return Err(unsupported("printf without a format"));
            };
            if format.contains('%') || !rest.is_empty() {
                return Err(unsupported("printf with conversions"));
            }
            return Ok(unescape_text(format));
        }
        let mut newline = true;
        let mut escapes = false;
        let mut start = 0;
        for text in &texts {
            let flags = text.strip_prefix('-').filter(|flags| {
                !flags.is_empty() && flags.chars().all(|flag| matches!(flag, 'n' | 'e' | 'E'))
            });
            let Some(flags) = flags else { break };
            newline &= !flags.contains('n');
            escapes |= flags.contains('e');
            start += 1;
        }
        let joined = texts.get(start..).unwrap_or_default().join(" ");
        let mut text = if escapes {
            unescape_text(&joined)
        } else {
            joined
        };
        if newline {
            text.push('\n');
        }
        Ok(text)
    }

    /// `net.tcp "HOST" PORT send: "TEXT" |> select data`, the exchange of the
    /// text written to a descriptor and the answer read from it; without an
    /// answer, `net.tcp "HOST" PORT send: "TEXT" receive: none`.
    pub(super) fn socket_exchange(&self, span: Span, socket: &Socket, answer: bool) -> Variants {
        let mut args = vec![
            positional(plain_text(&socket.host)),
            positional(Expr::Int {
                v: i64::from(socket.port),
                span: None,
            }),
        ];
        if !socket.sent.is_empty() {
            args.push(named("send", plain_text(&socket.sent)));
        }
        if !answer {
            args.push(named(
                "receive",
                Expr::Ident {
                    v: "none".to_owned(),
                    span: None,
                },
            ));
        }
        let connect = Stage {
            name: if socket.udp { "net.udp" } else { "net.tcp" }.to_owned(),
            args,
            span: Some(span),
        };
        self.record(
            "B33",
            CorrectionClass::Certain,
            span,
            super::super::tree::print_stage(&connect),
            "habit",
        );
        if !answer {
            return Variants::one(vec![connect], "map");
        }
        let select = Stage {
            name: "select".to_owned(),
            args: vec![positional(Expr::Ident {
                v: "data".to_owned(),
                span: None,
            })],
            span: Some(span),
        };
        Variants::one(vec![connect, select], "map")
    }

    /// `coproc cmd args`: starts the program under the name `COPROC`.
    pub(super) fn coproc_start(&self, simple: &Simple) -> Result<Variants, Error> {
        let unsupported = |reason: &str| {
            self.error(
                ErrorCode::Uncorrectable,
                "unsupported_syntax",
                simple.span,
                &[("reason", reason)],
            )
        };
        let words = simple.words.get(1..).unwrap_or_default();
        if words.is_empty() {
            return Err(unsupported("coproc without a command"));
        }
        // `coproc NAME { cmd args; }` names the program; `coproc cmd args` is
        // named COPROC.
        let (name, words) = match words {
            [name, open, rest @ ..] if open.value.raw == "{" => {
                let name = name
                    .value
                    .literal()
                    .filter(|name| {
                        name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                            && !name.is_empty()
                    })
                    .ok_or_else(|| unsupported("a coprocess with a name that is not a word"))?;
                if rest.is_empty() {
                    return Err(unsupported("a coprocess group without a command"));
                }
                self.group_open.set(true);
                (name, rest)
            }
            _ => ("COPROC".to_owned(), words),
        };
        if words.iter().any(|word| word.value.raw == "{") {
            return Err(unsupported("a group inside a coprocess"));
        }
        let started = self.run_program_with(simple, words, None, &RunOptions::default(), false)?;
        let command = started
            .primary()
            .stages
            .first()
            .and_then(|stage| stage.args.first())
            .map(|arg| arg.value.clone())
            .ok_or_else(|| unsupported("coproc"))?;
        self.coprocs
            .borrow_mut()
            .retain(|(known, _)| *known != name);
        self.coprocs
            .borrow_mut()
            .push((name.clone(), command.clone()));
        Ok(self.coproc_call(simple, &name, command, Vec::new()))
    }

    /// Translates a coprocess command with the name.
    pub(super) fn coproc_command(&self, name: &str) -> Option<Expr> {
        self.coprocs
            .borrow()
            .iter()
            .find(|(known, _)| known == name)
            .map(|(_, command)| command.clone())
    }

    /// `run [...] coproc: "NAME" ...` with the working directory of the run.
    pub(super) fn coproc_call(
        &self,
        simple: &Simple,
        name: &str,
        command: Expr,
        extra: Vec<Arg>,
    ) -> Variants {
        let mut args = vec![positional(command)];
        if let Some(directory) = self.cwd.borrow().clone() {
            args.push(named("cwd", plain_text(&directory)));
        }
        args.push(named("coproc", plain_text(name)));
        args.extend(extra);
        let stage = Stage {
            name: "run".to_owned(),
            args,
            span: Some(simple.span),
        };
        Variants::one(vec![stage], "map")
    }

    /// Translates a command whose words hold process substitutions:
    /// `P <(A) >(B)` is `run ["P", "<p1>", "<p2>"] as_file: {p1: ["A"]} as_sink:
    /// {p2: ["B"]}`. The program runs as a program of `run`, whatever the table
    /// says about it, because the files stand where it takes its arguments.
    pub(super) fn process_substitutions(
        &self,
        simple: &Simple,
        words: &[Located<Word>],
        input: Option<&str>,
        options: &RunOptions,
    ) -> Result<Variants, Error> {
        let unsupported = |reason: &str, span: Span| {
            self.error(
                ErrorCode::Uncorrectable,
                "unsupported_syntax",
                span,
                &[("reason", reason)],
            )
        };
        if input.is_some() {
            return Err(unsupported(
                "a process substitution after a pipe",
                simple.span,
            ));
        }
        if let Some(first) = words.first()
            && first.value.process_substitution().is_some()
        {
            return Err(unsupported(
                "a process substitution as the program",
                first.span,
            ));
        }
        let mut main = Vec::with_capacity(words.len());
        let mut files = Vec::new();
        let mut sinks = Vec::new();
        for word in words {
            let Some((output, body)) = word.value.process_substitution() else {
                main.push(word.clone());
                continue;
            };
            let command = self.substituted_command(body, word.span)?;
            let name = format!("p{}", files.len() + sinks.len() + 1);
            main.push(engine::located(&format!("<{name}>"), word.span));
            let entry = MapEntry {
                k: name,
                v: command,
                span: None,
            };
            if output {
                sinks.push(entry);
            } else {
                files.push(entry);
            }
        }
        let translated = self.run_program_with(simple, &main, None, options, false)?;
        let translated = translated.map(|mut piece| {
            if let Some(first) = piece.stages.first_mut()
                && first.name == "run"
            {
                let mut extra = Vec::new();
                if !files.is_empty() {
                    extra.push(named(
                        "as_file",
                        Expr::Map {
                            entries: files.clone(),
                            span: None,
                        },
                    ));
                }
                if !sinks.is_empty() {
                    extra.push(named(
                        "as_sink",
                        Expr::Map {
                            entries: sinks.clone(),
                            span: None,
                        },
                    ));
                }
                append_args(first, extra);
            }
            piece
        });
        self.apply_run_options(translated, options, simple.span)
    }

    /// The command of a process substitution as the list of a `run`; the body
    /// is one simple command.
    pub(super) fn substituted_command(&self, body: &str, span: Span) -> Result<Expr, Error> {
        let unsupported = |reason: &str| {
            self.error(
                ErrorCode::Uncorrectable,
                "unsupported_syntax",
                span,
                &[("reason", reason)],
            )
        };
        let tokens = lex(body).map_err(|_| unsupported("a process substitution"))?;
        let script = syntax::parse(&tokens).map_err(|_| unsupported("a process substitution"))?;
        let [item] = script.items.as_slice() else {
            return Err(unsupported("a process substitution of several commands"));
        };
        let [Command::Simple(inner)] = item.first.commands.as_slice() else {
            return Err(unsupported(
                "a process substitution that is not one command",
            ));
        };
        if !item.rest.is_empty()
            || item.first.negated
            || inner.words.is_empty()
            || !inner.redirects.is_empty()
            || !inner.assignments.is_empty()
            || item.first.commands.len() != 1
        {
            return Err(unsupported(
                "a process substitution with a pipe, a list or a redirection; run it as a program of its own",
            ));
        }
        let words: Vec<Located<Word>> = inner
            .words
            .iter()
            .map(|word| Located {
                value: word.value.clone(),
                span,
            })
            .collect();
        let simple = Simple {
            assignments: Vec::new(),
            words: words.clone(),
            redirects: Vec::new(),
            span,
        };
        let variants =
            self.run_program_with(&simple, &words, None, &RunOptions::default(), false)?;
        variants
            .primary()
            .stages
            .first()
            .and_then(|stage| stage.args.first())
            .map(|arg| arg.value.clone())
            .ok_or_else(|| unsupported("a process substitution"))
    }

    /// A command of the table that cannot be translated with the flags it was
    /// given runs as the program, as written and without a shell, when the
    /// system has the program. The report marks the correction `B61` and the
    /// assumption `fallback: run`; otherwise the error of the translation
    /// stays.
    pub(super) fn external_program(
        &self,
        error: Error,
        name: &str,
        simple: &Simple,
        words: &[Located<Word>],
        input: Option<&str>,
        options: &RunOptions,
    ) -> Result<Variants, Error> {
        let untranslated = error
            .data()
            .problem
            .as_deref()
            .is_some_and(|problem| FALLBACK_PROBLEMS.contains(&problem));
        if input.is_some() || !untranslated || !self.has_program(name) {
            return Err(error);
        }
        let variants = self.run_program_as(simple, words, None, options, true, FALLBACK_RULE)?;
        self.assume(FALLBACK_RULE, "external_untranslated");
        Ok(variants)
    }

    /// A program that the table knows and Nurt has no command for: it runs
    /// as written, without a shell and without a working directory of its
    /// own (it runs where the call runs). After a pipe it has no
    /// translation, because the records of the previous stage are not its
    /// input.
    pub(super) fn table_program(
        &self,
        entry: &CommandEntry,
        simple: &Simple,
        words: &[Located<Word>],
        input: Option<&str>,
        options: &RunOptions,
    ) -> Result<Variants, Error> {
        if input.is_some() {
            return Err(self.error(
                ErrorCode::Uncorrectable,
                "unsupported_stage",
                simple.span,
                &[("command", &entry.words.join(" "))],
            ));
        }
        self.run_program_as(simple, words, None, options, true, &entry.rule)
    }

    /// Translates the environment prefix of a command.
    pub(super) fn env_prefix(
        &self,
        simple: &Simple,
        words: &[Located<Word>],
        input: Option<&str>,
        options: &RunOptions,
    ) -> Result<Variants, Error> {
        let mut options = options.clone();
        let mut rest = words;
        while let Some((first, tail)) = rest.split_first() {
            let Some(text) = first.value.literal() else {
                break;
            };
            let Some((name, value)) = text.split_once('=') else {
                break;
            };
            options.env.push((
                name.to_owned(),
                self.text_bound(value.to_owned(), first.span),
            ));
            rest = tail;
        }
        if rest.is_empty() {
            return Err(self.error(
                ErrorCode::Uncorrectable,
                "environment_without_program",
                simple.span,
                &[],
            ));
        }
        self.nested_words(simple, rest, input, &options)
    }

    /// `sudo CMD`, `doas CMD`, `run0 CMD`: the translation of `CMD` with the
    /// call parameter `privilege: elevated` written on its last stage, and
    /// `as_user: "NAME"` for `-u NAME`. An elevated session (`sudo -i`, `sudo -s`) is not a command
    /// and ends with `E_AMBIGUOUS`.
    pub(super) fn elevated(
        &self,
        program: &str,
        span: Span,
        simple: &Simple,
        words: &[Located<Word>],
        input: Option<&str>,
        options: &RunOptions,
    ) -> Result<Variants, Error> {
        let mut inner = words;
        let mut user: Option<String> = None;
        while let Some((first, tail)) = inner.split_first() {
            let flag = first.value.raw.as_str();
            if flag == "--" {
                inner = tail;
                break;
            }
            if !flag.starts_with('-') || flag == "-" {
                break;
            }
            if ELEVATION_SESSION_FLAGS.contains(&flag) {
                return Err(self.elevated_session(simple.span, program));
            }
            if let Some(name) = flag.strip_prefix("--user=") {
                user = Some(name.to_owned());
                inner = tail;
            } else if ELEVATION_USER_FLAGS.contains(&flag) {
                let Some((name, rest)) = tail.split_first() else {
                    return Err(self.elevated_option(first.span, flag));
                };
                let Some(literal) = name.value.literal() else {
                    return Err(self.elevated_option(name.span, flag));
                };
                user = Some(literal);
                inner = rest;
            } else if ELEVATION_PLAIN_FLAGS.contains(&flag) {
                inner = tail;
            } else {
                return Err(self.elevated_option(first.span, flag));
            }
        }
        if inner.is_empty() {
            return Err(self.elevated_session(simple.span, program));
        }
        let variants = self.nested_words(simple, inner, input, options)?;
        let call = match &user {
            Some(name) => named(
                "as_user",
                Expr::Text {
                    v: name.clone(),
                    span: None,
                },
            ),
            None => named(
                "privilege",
                Expr::Ident {
                    v: "elevated".to_owned(),
                    span: None,
                },
            ),
        };
        let variants = variants.map(|mut piece| {
            if let Some(stage) = piece.stages.last_mut() {
                append_args(stage, vec![call.clone()]);
            }
            piece
        });
        self.record(
            "B28",
            CorrectionClass::Certain,
            span,
            piece_text(variants.primary()),
            "habit",
        );
        Ok(variants)
    }

    /// `fg`, `bg`, `wait` and `kill` on jobs of the shell (`%1`): the jobs of
    /// Nurt are `j1`, `j2` and so on, so `fg %1` waits for the job (`jobs "j1"
    /// wait: 1h`), `bg %1` continues it (`jobs "j1" |> resume`) and `kill %1`
    /// stops it (`jobs "j1" |> stop`). Without a job the forms act on every job
    /// that fits: `wait` waits for all, `bg` continues the suspended ones.
    pub(super) fn job_control(
        &self,
        name: &str,
        span: Span,
        words: &[Located<Word>],
    ) -> Result<Variants, Error> {
        let mut operands = words.get(1..).unwrap_or_default();
        let mut signal: Option<&'static str> = None;
        if name == "kill" {
            while let Some((flag, tail)) = operands.split_first() {
                let text = flag.value.raw.as_str();
                if !text.starts_with('-') {
                    break;
                }
                signal = match text {
                    "-9" | "-KILL" | "-SIGKILL" => Some("kill"),
                    "-15" | "-TERM" | "-SIGTERM" => None,
                    _ => {
                        return Err(self.error(
                            ErrorCode::Uncorrectable,
                            "unsupported_syntax",
                            flag.span,
                            &[("reason", "signal of kill")],
                        ));
                    }
                };
                operands = tail;
            }
        }
        let [job] = operands else {
            return self.job_control_of_all(name, span, operands);
        };
        let id = self.job_id(job, name == "fg" || name == "bg")?;
        let stages = match name {
            "fg" | "wait" => vec![jobs_stage(vec![positional(id), named("wait", hour())])],
            "bg" => vec![
                jobs_stage(vec![positional(id)]),
                plain_stage("resume", Vec::new()),
            ],
            _ => {
                let args = signal
                    .map(|word| named("signal", ident(word)))
                    .into_iter()
                    .collect();
                vec![jobs_stage(vec![positional(id)]), plain_stage("stop", args)]
            }
        };
        self.job_control_result(span, stages, name)
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
