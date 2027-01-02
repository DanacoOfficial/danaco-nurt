---
command: run
group: core
summary: Run a program without a shell; after wait it continues as a background job.
since: 0.1.0
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/run.md -->
<!-- Responsibility:   Reference of the `run` command: run a program without a shell; after wait it continues as a background job. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# run

## Synopsis

```text
run [<command>] [name: value]...
```

## Description

`run` starts a program with the arguments of `command` as a list. No shell
takes part: the arguments reach the program exactly as written, and shell
syntax such as `|`, `>`, `*` or `$NAME` has no meaning. What a shell line does
has a form in Nurt: a pipe is `|>`, `2>&1` is `merge_stderr: true`, `tail -20`
is `tail: 20`, a list joined with `&&` is `steps`, and a program of the system
is the line `make test -j4`.

Program line. The words of `command` can be written as the words of a shell
line, without `run` and without the list: a line that starts with the name of
a program found in `PATH` (on Windows with the extensions of `PATHEXT`), and not
with the name of a command, is `run` of that program. `make test -j4` is
`run ["make", "test", "-j4"]`, and `make test cwd: "/srv/app" timeout: 10m` is
`run ["make", "test"] cwd: "/srv/app" timeout: 10m`. The words follow the
quoting of POSIX shells (`"…"`, `'…'`, `\`); no word is split, expanded or
matched against file names, and an unquoted pattern is `E_UNCORRECTABLE` (quote
it to pass it as written). A command of Nurt has precedence over a program of
the same name (`find`, `sort`, `list`); the prefix `^` runs the program
instead: `^sort -u` is `run ["sort", "-u"]`. The report names the correction
`B60` and the program that ran, and the call costs one call, as a command does.
The order of precedence is in the [grammar](../../spec/grammar.md).

`cwd` is the working directory of the program. Without `cwd` the program runs
in the call parameter `base`, and without `base` in the current directory of
the console process; only a process without a usable current directory fails,
with `E_MISSING_PARAM`. A relative `cwd` is taken against `base`, and without
`base` it fails with `E_PATH_RELATIVE`. The console has no current directory
of its own: the messages of `run` name the working directory of the program
(`cwd`) and say so. On Windows a directory written with the prefix `\\?\` is given
to the program as its drive path, because `cmd` leaves a directory with the prefix;
a long path keeps it.

The first element of `command` names the program. A name with a directory,
such as `./tool` or `/usr/bin/tool`, is taken relative to `cwd`. Any other name
is looked up in `PATH` of the environment the program receives, so a `PATH`
given in `env` takes effect; empty entries of `PATH` are skipped. On Windows
the extensions of `PATHEXT` are tried in order after the name as written, and
variable names are compared without case.

On Windows, batch files (`.bat`, `.cmd`) are started through
`%SystemRoot%\System32\cmd.exe /e:ON /v:OFF /d /c`, with every argument quoted
for the command interpreter: arguments with spaces or metacharacters
(`& | < > ^ ( ) ! "`) are enclosed in quotes, `"` is doubled and `%` is written
so that `%NAME%` is not expanded. The interpreter is never looked up in
`PATH`. The static check lists the arguments with metacharacters in
`metacharacter_arguments`.

The names `sh`, `bash`, `cmd`, `pwsh`, `powershell`, `node`, `npm` and `npx`
also name the compatibility interpreters of Nurt. When `PATH` has no program of
that name, `run` starts the Nurt executable itself with the variable
`NURT_PERSONALITY` set to `sh`, `bash`, `cmd`, `pwsh` (for `powershell` too),
`node`, `npm` or `npx`, and the same arguments, so `run ["bash", "-c", "make"]`
works on a machine without bash when `run.denied_shells` does not name `bash`
(by default it names `bash`, `sh`, `dash` and `ash`). With `NURT_PREFER_INTERNAL=1` in the
environment the program receives, the order is reversed: the interpreter of
Nurt starts even when `PATH` has the program. A name with a directory, such as
`./sh`, always starts that file. On Windows a batch file starts in the
interpreter `cmd` of Nurt when `%SystemRoot%\System32\cmd.exe` does not exist or
`NURT_PREFER_INTERNAL=1` is set. The result names the Nurt executable as the
program. A process that is not the Nurt executable, for example a library of
the C interface loaded by another program, has no interpreter to start and
ends with `E_PROGRAM_NOT_FOUND` as before. When changes are detected and the
previous content of every watched file was kept (the automatic detection was
not skipped, `run.preimage` is not `off` and no limit of the previous content
was reached), the program receives the variable `NURT_RUN_WATCH` with the
watched directories, joined as `PATH` is, and the variable `NURT_RUN_MARKER`
with the path of a marker file in the state directory that the run holds
locked until it ends; npm of Nurt started under the run leaves the changes of
a project inside these directories to the entry of the run while the run
holds that lock. A process that the program leaves running after the run
ends keeps the variables, but the marker file is gone or no longer locked
(after a crash of the run): npm of Nurt that it starts later records the
changes in an entry of its own, and a marker that no run holds is removed.
Only a path of the shape that `run` gives (`…/run-markers/<pid>-<n>.run`, a
regular file) is a marker; another value is neither locked nor removed. npm
that leaves its changes to the run holds a shared lock on the file of the
users beside the marker (`<pid>-<n>.users`) while it works, and the run takes
the exclusive lock of that file before its last scan, so it waits for such
npm, also npm that the program left running, up to 10 minutes. The run keeps
that lock until its marker file is removed, so npm that starts from the last
scan on records its own entry. When the run stops waiting it removes its
marker at once and gives the note `detection_scope`, and npm still at work
writes a warning on the standard error, as its changes after the last scan of
the run are in no entry.

The previous content of the paths of `run.preimage_exclude` (`node_modules` by
default) is not kept, and their changes are not log items. A deletion or a
change in a `node_modules` directory marks the entry irreversible, one reason
per directory with the number of paths: `undo` of `npm uninstall` restores
`package.json` and `package-lock.json`, and `npm install` installs the
packages again.

The environment is built in layers, each overriding the earlier ones: the
environment of the console (`inherit_env: all`), the table `run.env_defaults`,
the variables of the session (`session env:`), and `env`. A variable of `env` with the value `null` is
removed; an empty text sets an empty value. With `inherit_env: none` the
program receives only `run.env_defaults` and `env`; on Windows `SystemRoot`,
`ComSpec` and `PATHEXT` are kept as well, because programs fail to start
without them. A program given by name is looked up in the `PATH` of that
environment, so on Unix it needs `PATH` in `env` (or in `run.env_defaults`)
with `inherit_env: none`, otherwise the result is `E_PROGRAM_NOT_FOUND`. The
result lists the names given in `env` in `env_keys`; values
never appear in the result or in the trash. The static check reports the
variables of `run.env_defaults` in `env_defaults`.

`PATH` follows the same layers. The virtual environment of the session
(`session venv:`) sets `VIRTUAL_ENV` and puts its `bin` directory (`Scripts` on
Windows) first in the `PATH` the program would receive otherwise; a `PATH` in
`env` still takes precedence. A program that runs with elevated rights
(`privilege: elevated`, `as_user`, or the elevated run of `privilege: auto`)
starts from an environment that keeps nothing of the account but the language
settings and `TERM`, with `HOME`, `USER` and `LOGNAME` of the target account on
Unix; its `PATH` there is `/usr/sbin:/usr/bin:/sbin:/bin`, so a program outside
these directories needs its full path or a `PATH` in `env`.

Without a terminal, standard input is empty (`/dev/null`, `NUL`) unless
`stdin` gives a text, written to the program and then closed, or a path,
opened as the input of the program. When the program closes its input before
all of the text is written, the rest is discarded and the report notes
`stdin_closed_early`. The program runs in its own process group (Windows: job
object); `timeout`, `idle_timeout`, `max_cpu` and `max_memory` apply to the
whole process tree.

Terminal. `terminal: true` starts the program on a pseudoterminal (Linux and
macOS: `posix_openpt`; Windows: ConPTY), so that the program sees a terminal
on its standard input, output and error and on `/dev/tty`: `isatty` holds, the
program is the leader of a session of its own and the pseudoterminal is its
controlling terminal, so password prompts of `sudo` and `ssh`, editors, pagers
and full-screen programs work. A pseudoterminal joins standard error to
standard output. `terminal: false` never gives a terminal.

* In an interactive session (`nurt repl`, or a command line that runs from a
  terminal) the program receives the terminal of the user: the terminal is
  switched to raw mode, the window size is passed on (the program receives
  `SIGWINCH` on Unix and the size of the pseudoconsole changes on Windows),
  `Ctrl-C` and the other control keys reach the program, and the state of the
  terminal is restored when the program ends or stops. A full-screen program
  that is stopped leaves the alternate screen first and gets it back on `fg`.
  The output of the program stays on the screen; the result keeps the counters
  and the changes of files. `Ctrl-Z` stops the program and returns to the
  prompt; the program stays in the jobs of the session, which `fg` and `bg`
  continue (see `nurt repl`). On Windows the console stops the program itself on
  the key `Ctrl-Z`: it suspends every process of the job object, which
  corresponds to the signal `SIGTSTP`; a program that reads `Ctrl-Z` as the end
  of its input gets the end of input from `stdin`.
* Outside a terminal (the protocol servers, a script, a command line whose
  input or output is not a terminal) the pseudoterminal is captured: the
  output is read as the output of the program, the size is 50 rows by 200
  columns, `TERM` is `dumb` unless `env` gives it, the input is not echoed,
  and `stdin` is written to the program and then followed by the end of input.
  Programs that insist on a terminal, such as those that ask for confirmation
  on `/dev/tty`, run this way. A control sequence in the output is removed as
  for every run.

`answers` gives the replies of a captured run: a list of `{prompt: /regex/,
text: "reply"}`. Each reply is written, followed by a line end, when the output
after the previous reply matches its `prompt`, so that `answers: [{prompt:
/Password: ?$/, text: "…"}]` replies to a password prompt. A program that stops
writing in the middle of a line that ends like a question (`:`, `?`, `>`, `]`,
`)`) and uses no processor time for a second, while no answer matches, is
ending the run: the call fails with `E_INTERACTIVE`, which names the question
and gives the call with an `answers` entry for it.

Without `terminal` the console decides from the command line. A program of the
list of interactive programs (editors such as `vim` and `nano`, pagers such as
`less` and `man`, `top` and `htop`, `ssh` without a command, `git commit`
without a message, `git rebase -i`, `git add -p`, interpreters and database
clients without a script or a statement) gets the terminal of the user in an
interactive session; so does `sudo` when it may ask for a password. Where there
is no terminal to give, the call fails before the program starts with
`E_INTERACTIVE`: the message names the form that works without a terminal (for
an editor the commands `edit`, `replace` and `write`, for `top` the form `top
-b -n 1` or the command `processes`, for `ssh` a command after the host, for
`git commit` the option `-m`) and `fix` is the call with `terminal: true`.
Pagers, `sudo` and the clients of containers run without a terminal as before.
A program that has its input (`stdin`) or its command given (`python -c`,
`mysql -e`) is not interactive. `GIT_EDITOR`, `GIT_SEQUENCE_EDITOR`, `EDITOR`
or `VISUAL` in `env` lets `git` run without a terminal.

A run with a terminal for the user has no `wait` and no `idle_timeout`: the
user sees the program. `track_changes`, `watch`, `timeout` and the trash
work as for a run without a terminal.

Output processing. The full output is kept in spool files; the parameters
below shape only the response, which is short by default. Each line is
decoded (`output_encoding`), cleaned (terminal control sequences, carriage
return redraws, which keep only the last state of the line, and trailing white
space are removed), checked against `summary` and `progress`, collapsed with
repeats according to `dedupe` (`identical` by default: consecutive lines that
are identical character for character become the first of them followed by
` (×N)`; `numbers` also groups consecutive lines that differ only in numbers,
versions or the names after a step word such as `Compiling`, and writes a
group as its first line, ` … `, its last line and ` (×N)`, for example
`item 1 … item 3 (×3)`; `off` keeps every line; `true` and `false` are read
as `identical` and `off`),
selected by `filter` with `context` lines around each match (or, for `show:
errors`, by the built-in error line patterns with 2 lines of context), limited
to the first `head` and the last `tail` lines when the call gives them, and
cut to 4000 characters per line (the rest becomes `… [+N characters]`).
Without `head` and `tail` every line is kept, and the budget of the response
(`output.budget_chars`, 4000 characters by default; see `next`) is the only
limit of the text: an output that fits in it is shown whole, a longer one ends
with `more: next`. The record keeps at most `max_bytes` bytes of the text of
all streams together (1048576 by default, key `output.max_bytes`, `0` is no
limit), filled in this order: the errors found in the output of a known tool,
the end of standard error, the end of standard output, the beginning of the
output; the end has precedence over the beginning. The whole output is in the
file that the result names. `quiet_on_success` and
`show: none` return no text but keep the counters, `summary_lines` and
`progress`. `shown` reports, per stream, the lines kept from the start and
from the end, the lines left out between them and the lines removed by the
filters.

Standard error is shown next to standard output with every `show` mode except
`stdout` and `none`, also after a run that exits with 0, because the
diagnostics of a program are written there; `shown.stderr` reports how many of
its lines the text holds, and `stderr_file` holds all of them.

With `show: auto` a run returns the whole output of each stream, up to the
budget of the response. `show: summary` returns the last 5 lines of each
stream and the field `digest`, one line with the exit code, the time, and the
lines and bytes of output (for a known tool also its counters, for example
`cargo: 0 errors, 3 warnings`).

Known formats. After a failure of output longer than 20 lines, `show: auto`
recognises the output of `cargo` and `rustc` (`error[E0308]` with
`--> file:line:col`) and of `pytest` (`FAILED file::test - message` with the
traceback line), of `tsc` (`file(line,col): error TS2322: message` and the
closing line `Found N errors`) and of `go` (`file.go:line:col: message` of the
compiler and of `go vet`, and `--- FAIL: TestName` of the tests). The field
`diagnostics` then has `tool`, `errors` and
`warnings` (the numbers of all of them), for `pytest` and `go` also `failed` (of the
errors, the tests that failed) and `first`, the first 10 distinct
errors, each with the one-line fields `file`, `line`, `col`, `code`, `message`
and `severity` (and `count` when the same error was reported in several
places). Errors with the same code whose messages differ only in numbers, paths
and addresses (`0x…`) are one error: the first is listed, with its original
message and `count`. Text between backticks is an identifier and is compared as
it is. When the errors have more distinct causes than `first` lists, the field
`distinct_errors` gives their number. A shorter output has no `diagnostics`, except with `show: summary`, which shows only the
last 5 lines and so keeps the `diagnostics` of a failed run of any length. A line `error: message` without a code and a location counts as
an error of `cargo` only when the output shows another mark of it.

Verdict in the text. A record with `diagnostics` is written as the verdict
first: a line with the counters (`cargo: 40 errors, 40 warnings`, or `cargo: 40 errors (12 distinct), 40
warnings` when `distinct_errors` is given; for `pytest` the failed tests are
counted apart from the errors outside a test: `pytest: 2 failed, 1 error, 0
warnings`), then one
line for each of the first at most 10 errors in the form
`file:line:col  code  message`, with `(×N)` when the error was reported in
several places, and a line `… N more errors` for the errors that are not
listed (`… 30 more errors (2 more distinct)` when `distinct_errors` is given). Below the verdict the text writes the whole output of each stream, as
it writes any output; the budget of the response is its only cut. A run with
`show: summary` that exits with 0 has a `digest`, and the text writes the line
`digest <text>` after the last lines when lines are left out; the stream then
has the caption `stdout last N of M lines (full: <file>; next page: cursor
<c>)`. The file and the cursor are named only when lines are left out. The line with `cwd`, `command`, `decoded` and `pid`, and the
line with the sizes of the streams belong to the verbosity `detailed`; at
`normal` the sizes are written only when lines are left out and there is no
`digest`. The formats `markdown` and
`compact` write the same verdict; `compact` has the lines `diagnostics` and
`diagnostic` after the line of the record. `jobs "jN" view: result` writes the
verdict of a finished job in the same way when the record `job` carries
`diagnostics` and `digest`; a job without them is written as before.

Verbosity `quiet` writes a run as one line, for example
`OK run · exit_code 0 · 3.2s · cargo: 0 errors, 3 warnings · full: /spool/j2-stdout.txt`:
no `cwd` and `command`, no line `targets 0`, no output. A run that did not
succeed adds below the line the first 3 errors of a known tool, or else the
last 5 lines of the output.

The call option `budget_chars` limits the text of the whole response; a longer
text is cut after the last line that fits and ends with a line
`[cut to N of M chars; full: <file>; more: next]`.

When the response leaves lines out or cuts lines, the report carries the field
`continuation` (`id`, `unit: lines`, `shown`, `remaining`, `cut_lines`) and the
first line of the text ends with the hint "more: next". `next` returns the lines left out from the output
file in parts of the size of the first response, `next 200` returns 200 lines,
`next all` everything that is left and `next full` the lines that the response
cut, whole; the program does not run again. Line numbers are those of the
file, so lines collapsed by `dedupe` count as the lines they stand for. A
response that shows a selection of lines (`show: errors`) is continued from the
first line of the file. The output file stays in the record (`output_file`,
`stdout_file`, `stderr_file`) and can still be read with `read` and `search`.

`run` waits up to `wait` for the program. A program that ends within `wait`
yields an `exec` record. A program still running after `wait` continues as a
background job and the result is a `job` record with `state: running`; the
stages after the effect are then skipped and the report notes
`post_stages_deferred`. `background: true` is the same as `wait: 0s`, except
that the program has 75 ms to show that it started: a program that ends within
them, for example one that fails at its start, yields its `exec` record with
the exit code, and its job is final in `jobs` when the call returns;
`wait: forever` waits until `timeout`. A `run` that other stages of the program
depend on does not move to the background after the default `wait`: a `run` in
`steps`, `each`, `when`, `repeat`, `while` or a function, the check of
`verify`, a `run` followed by a stage of its own pipeline
(`|> assert exit_code: 0`) and a `run` followed by another statement of the
program are waited for until the program ends or the `timeout` of the call
passes. A `wait` or `background` written in the call is kept. When the
`timeout` of the call passes, the processes of the program are ended before the
call goes on, the call fails with `E_TIMEOUT` and `steps` rolls its changes
back. The files that the program changes inside `steps` or in a pipeline with
further stages are recorded in the trash entry of that call, so one `undo`
restores them with the other changes. Parameters the program does not give
take their values from the configuration keys `run.timeout`, `run.wait`,
`run.idle_timeout`, `run.track_changes`, `run.parallel`, `output.head`,
`output.tail` and `output.max_bytes`.

The parameter `shell` (`sh`, `bash`, `powershell` or `cmd`; default `none`) is a
mode of compatibility that remains for a line of a shell that has no form in
Nurt; no translation, error or report proposes it. It is deprecated, as are the
calls `run ["bash", "-c", …]`, `run ["sh", "-c", …]`, `run ["pwsh", "-Command",
…]` and `run ["cmd", "/C", …]`: the run works as before unless the shell is denied, and the report carries
the note `deprecated_shell` (severity `warning`) whose `detail` is `deprecated:
shell; use: <program>` with the program of Nurt that the correction gives for
the line, or ``deprecated: shell; use: run ["program", "argument"] or a command
of Nurt; see `help skill: "bash-migration"` `` when the line has no translation
(the general replacement: a program started without a shell, or a command of
Nurt); when the program of Nurt does not fit in one line of 120 characters, `detail` points
to `help skill: "bash-migration"`. The note is given once for a session, in the
first report with a run of a shell, in one line, even when the program has
several such runs. A pipe
is `|>`, `2>&1` is `merge_stderr: true`, a list joined with `&&` is `steps`.
With a shell, `command` is one text, the line of the shell,
and the program is started as `sh -c "line"` (`bash -c`, `pwsh -NoProfile
-NonInteractive -Command` or `powershell` where `pwsh` is not installed,
`cmd /C`). The run has the jobs, the verdict, the limits, `cwd`, `env` and the
state of the session of any other `run`; the record shows the command line
that ran. The effect is classified as for a program that nurt does not know:
the changes of files are detected and kept, other effects are not known. A
shell that is not installed fails with `E_PROGRAM_NOT_FOUND` and a `fix` with a
shell that is; `shell` with input records is refused with `E_INVALID_VALUE`.

**Denied shells.** The configuration key `run.denied_shells` (by default
`["bash", "sh", "dash", "ash"]`, the shells that Nurt replaces) names the shells
that `run` does not start. A run whose command list starts one of them, also
behind `env`, `sudo`, `doas`, `nice`, `nohup`, `timeout`, `stdbuf`, `setsid` or
`time`, a run with `shell: sh` or `shell: bash`, and a `line` whose part starts
one of them are refused with `E_SHELL_DENIED` before anything of the program
runs; `found` names the shell and `fix` holds the program of Nurt that the
correction gives for a line of `-c`. A pipe of programs is written without a
shell as `run line: "git log | grep fix"`, and the output of a program is read
as lines with `run ["git", "diff"] |> lines |> filter text ~ /x/ |> first 20`.
The list is compared with the name of the program without its directory,
`.exe` and case; `run.denied_shells = []` allows every shell, and a list such as
`["bash"]` denies only the shells it names.

**Pipes and redirections without a shell.** Several programs form a pipe: the
standard output of each is the standard input of the next one, the programs
run at the same time and the bytes flow through channels of a few chunks, so a
slow reader stops the writer, no file holds the stream and its size has no
limit. A pipe is written as a chain, `run ["a"] |> run ["b"] input: stdin`, or
as a list of commands, `run [["a"], ["b"]]`; in a chain the later `run` may
give `cwd`, `env`, `inherit_env`, `timeout`, `idle_timeout`, `max_cpu`,
`max_memory`, `priority` and `merge_stderr`, in a list every program takes the
parameters of the call. The parameters of the result (`show`, `head`, `tail`,
`filter`, `watch`, `track_changes`, `stdout`, `stderr`, `tee`, `mode` and so on)
belong to the first `run`; written on a later `run` of a chain they move to
the first one, so `run ["a"] |> run ["b"] input: stdin stdout: "/x/out.txt"`
writes the output of `b`. `merge_stderr` on a program that is not the last
joins its standard error to the stream that flows on, as `2>&1 |` does; in a
list of commands it joins the standard error of every program to the captured
output. A pipe runs in the foreground until its programs end; `wait`,
`background`, `retry`, `batch`, `shell`, `parallel` and `bail` are refused.

The result is one `exec` record of the program whose end is the end of the
pipe. `stages` lists every program with `command`, `pid`, `exit_code`,
`status`, the running time, the bytes of both streams and, for a program that
stopped reading before the one before it ended, `input_closed_early`;
`pipe_status` is the list of the statuses as a shell reports them in
`PIPESTATUS` (the exit code, or 128 plus the number of the signal). The
`exit_code` is the one of the last program; with `pipefail: true` it is the
one of the last program that failed. A program that failed and is not the
decisive one is named in the note `exit_nonzero`. A program that stops reading
(`head`) ends the channel: the program before it is cut off from its output
and ends with a write error, as in a shell.

Input records can be written to standard input instead of becoming arguments:
`input: stdin` writes one line per record (the field `text` or `path`, or the
only field) to the standard input of the first program. A `run` with
`input: stdin` after another `run` is the next program of the pipe; after any
other command it receives the records.

`stdout` and `stderr` give files that receive the output instead of the
response: `mode: overwrite` (the default) replaces the file, `append` adds to
its end and `create` fails with `E_EXISTS` when it exists. `stderr: stdout`
sends the standard error where the standard output goes, in the order of the
events when both go to the same file or to the response (the response is
`merge_stderr: true`). `tee: ["a.log", "b.log"]` writes a copy of the standard
output of the last program to the files while it flows on. Relative paths are
taken against `cwd`. The files are changes of the run: their previous content
is kept before the program starts and the entry of the trash restores it
with `undo`; `exec.stdout_file` and `exec.stderr_file` name them, so
`run ... stdout: "/tmp/out.txt" |> lines` reads the file.

`as_file` is the process substitution of a shell: `as_file: {a: ["sort", "x.txt"]}` runs `sort x.txt` first, writes its standard output to a temporary file and replaces `<a>` in the arguments of `command` with the path of that file, so `run ["diff", "<a>", "<b>"] as_file: {a: ["sort", "x.txt"], b: ["sort", "y.txt"]}` is `diff <(sort x.txt) <(sort y.txt)`. The temporary files are plain files in the temporary directory of the host, on every system, and are removed when the run ends, also after a failure. The programs of `as_file` run in the working directory and the environment of the call, one after another, before the main program; their exit codes are not part of the verdict. A name that no argument uses is `E_ARG`; `as_file` with a pipe, a redirection of the pipe form, input records or a batch file is refused.

The stages `lines`, `parse` and `split` may follow `run`: `lines` reads the
file of the standard output of the finished run (`stdout_file`, or
`output_file` when the streams are merged), so `run ["git", "rev-parse",
"HEAD"] |> lines |> first 1` gives the lines of the output as records.

A program that outlives `wait` is not ended: it continues as a job. Without a
`timeout` of the call the program has no time limit (`run.timeout` is `0s`,
and `timeout: 0s` is the same); a `timeout` ends the program with `E_TIMEOUT`
as before. The result of the move to the background is the `job` record with
the identifier, the beginning and the end of the output so far within the
budget of the run (`head`, `tail`, `max_bytes`) and the files of the full
output (`output_file`, or `stdout_file` and `stderr_file`).

Priority and limits of the program. `priority` is `low`, `normal`, `high` or a
niceness from -20 to 19, as `nice -n` gives it (`low` is 10 and `high` is -5 on
Unix systems; Windows maps the value to the nearest priority class). A niceness
below the current one needs the privilege and falls back to the inherited
priority without it. `io_priority` (`idle`, `low`, `normal`, `high`) is the
priority of the disk input and output, `ionice`; Linux only. `max_open_files`
(`ulimit -n`), `max_processes` (`ulimit -u`), `max_file_size` (`ulimit -f`),
`max_stack` (`ulimit -s`) and `core_dump: false` (`ulimit -c 0`) set the limits
of the system on the program, together with `max_cpu` (`ulimit -t`) and
`max_memory` (`ulimit -v`); on Windows only `max_processes`, `max_cpu` and
`max_memory` exist, through the job object, and the others fail with
`E_OS_ONLY`. `umask` is the file mode creation mask in octal digits, written
`umask: "022"`; it exists on Unix systems only, because Windows creates files
with the default access control list of their directory (set it with
`attributes acl:`). The limits apply to the program and to everything it
starts, as they would after `ulimit` in the shell that starts it. The session
can keep the same values for every program (see `session`); the parameters of
the call have precedence. `limits` lists what a program inherits.

The session of the call can set the directory, variables and virtual
environment of every `run` (see `session`): the order of precedence of the
working directory is `cwd`, the call parameter `base`, the `base` of the
session, the current directory of the process; the variables of the session
come before `env` of the call, and the result of `run` does not repeat them.

A run that fails with a transient cause can repeat itself: `retry: N` (0 to 3,
default 0, which keeps the behaviour of a run without it) allows up to `N`
repeated attempts. The attempts are one logical run: the result is the `exec`
record of the last attempt with `attempts` (the number of attempts) and
`retried` (the cause of each repetition, in order, for example
`["ETIMEDOUT", "ETIMEDOUT"]`); `retried` is absent when no attempt was
repeated. The output files of every attempt stay in the state directory. After
an attempt that exited with a code other than 0 the last 200 lines of its
output are matched against the table `nurt-transient-rules/1`, which holds the
causes `ETIMEDOUT`, `ECONNRESET`, `EAI_AGAIN` (`Temporary failure in name
resolution`), `registry_5xx` (answers 502, 503 and 504 of package registries),
`file_lock` (`Blocking waiting for file lock`), `text_file_busy` and
`database_locked`. `retry_on: transient` (the default) repeats an attempt that
matches one of them; `retry_on: codes` repeats an attempt whose exit code is in
`retry_codes`, which it requires (`retry_codes` is refused with
`retry_on: transient`). The pause before the first repetition is `retry_delay`
(default `2s`); it doubles for each further repetition and is at most `30s`.

An attempt is repeated only when all of these hold: it exited with a code
other than 0 on its own (a run ended by `timeout`, `idle_timeout`, a resource
limit or cancellation is not repeated); its output holds no compiler error
(`error[E0308]`, `error TS2322`, `file.c:3:5: error:`, `SyntaxError`) and no
failed test (`test result: FAILED`, `--- FAIL:`, `FAILED tests/x.py::t`), even
when a transient cause appears in the same output; no error of a recognised
tool was found in it; and it changed no file, or the command line is
classified as idempotent in the table (`cargo fetch`, `npm ci`, `git fetch`,
`pip install` and similar, also behind wrappers such as `sudo` or `timeout`).
An attempt of a run whose changes are not detected (`track_changes: none` or
`watch: []`) counts as one that may have changed files. The rule is the same for
a run that a stage follows and for a run of `steps`: the changes of every attempt
are detected before it is repeated. A repetition that this rule
withholds is told in the result: the note `exit_nonzero` of the run gives, after
the exit code, the reason and the number of repeated attempts that were not
made (``exit code 1; `retry` did not repeat the run: the attempt changed files
and the command is not idempotent, so a repetition could do its effects twice;
2 repeated attempts not made``). A run over input records (`batch`)
is not repeated and `retry` with input records is refused. A call with `retry`
above 0 counts as waiting for the static check, because it may sleep between
attempts. A run that moves to the background after `wait` is not repeated.

Changes made by the program are detected with `track_changes`. The mode
`auto` is bounded so that it never stalls a run: it does not scan the file
system root, does not enter directories of other file systems, and gives up
when the watched directories hold more than 200 000 entries or one scan takes
longer than 3 s. The program then runs without detection and the report
carries a `detection_scope` note that gives the reason and says what to do:
name the directories the program changes in `watch`, or use
`track_changes: scan`. A session shows this note once for the same directories;
later reports keep it for the verbosity `detailed`. `watch: []` turns the detection off as
`track_changes: none` does: no directory is scanned or watched, the result has
no list of changes and no `detection_scope` note. A tracked run carries a
`detection_scope` note that
names the watched directories, the directories of other file systems that
were not entered and the number of directories that could not be read for lack
of permission; the count is part of this note and a scan of a directory such as
`/tmp` adds no warning of its own. The scans before and after the program end at cancellation
and at `timeout`; a scan before the program that reaches `timeout` fails the
run with `E_TIMEOUT` and one that is cancelled with `E_CANCELLED`. The scan
after the program may exceed `timeout` by up to 5 s, so that the changes of a
program ended by the limit are still recorded; a scan that stops early records
no changes and says so in a note. A `run` that changes no file does not report
`nothing_matched`, because the program is not a stage that selects targets.
With `quiet_on_success: true` and exit code 0 the report adds no note of
informational severity (`detection_scope`, `ignored`) to the result; notes of
higher severity, and every note of a run with another exit code, stay.

The text of the report lists the detected changes one file per line, except
that the files below one directory are reported in one line with the number of
files, their action and the sum of their sizes, for example
`+ .git/ 42 files created  4.1kib`; the header counts every file. A directory
is folded in two cases: it is an internal directory of a tool (`.git`, `.hg` or
`.svn`), whatever the number of its files, or at least 8 changed files lie
below it. The number 8 is the constant `FOLD_THRESHOLD` of the report. The
directory is the first directory below the working directory of the program;
for a file outside the working directory it is the directory that holds the
file, and a file directly in the working directory is never folded. The
format `json` and the verbosity `detailed` list every file.

`watch` observes directories, not the process: the change tracker compares the
watched directories before and after the program and, without the capability `CAP_SYS_ADMIN` on Linux and always on the other systems, cannot tell which process wrote a file; with the capability it leaves out a change that only processes outside the process tree of Nurt wrote. The text of the report therefore says `changes observed in
<directory> while the program ran`, and the `exec` record carries
`changes_scope`: `directory` for the changes observed in the watched
directories, `shared` when the watched directory is shared with other
processes, namely the temporary directory of the system (`/tmp`, `/var/tmp` or
the directory the host reports) or a directory in which other sessions changed
files while the program ran. A change below a path that the trash records
with an operation committed while the program ran, whether of another session
or of another call of the same session (a `write`, a `git` command, another
job in the background), is left out of the list and is not recorded in the
entry of the run; the report counts them in `other_sessions` and writes one
line `N changes by other sessions not shown`. The operations of the run itself
are not counted. A report with `changes_scope: shared`
carries a warning note `detection_scope` when it left changes out, with their
number and the advice to narrow `watch` to the directory of the program, for
example `watch: ["/home/user/project"]`. In the temporary directory of the
system and in a directory that every account may write to (mode `1777`) a change
counts as one of the program only when something shows it: the system names a
process of the run as the writer, or the command line or `watch` names the path
or a directory above it. Any other change there is not in the list and not in
the log, so `undo` never touches the files of another process. Changes of other
processes that the trash does not record, such as those of a program run
outside Nurt, cannot be told apart and stay in the list.

Names of the configuration key `run.track_ignore` (default `.git`) are not
scanned. An entry with such a name that the program creates, for example by
`git init`, is recorded in the trash as created together with everything
below it, so `undo` removes it. Changes below an entry with such a name that
existed before the program ran are not recorded and `undo` does not revert
them; when the change tracker saw such changes, the report carries the note
`ignored` that says so.

An exit code other than zero of the last or only line of a program is a result,
not an error: the status is `ok`, `exec.exit_code` holds the code and the report
notes `exit_nonzero`. In a line that other lines follow it stops the program: the
lines after it do not run and the error `E_ASSERT` names the command, its exit
code, the end of its output (`details.exec`) and the lines that did not run
(`details.skipped_lines`). The program goes on when the line states the codes it
accepts, `|> assert exit_code: 0..1` or `..` for any code and an end by a signal, and when a later line
reads `exit_code` before another program runs, as `when exit_code != 0 { … }`
does; `A || B` runs `B` after a failure of `A`. A search that found nothing did not
fail: exit code 1 of `rg`, `grep`, `egrep`, `fgrep`, `zgrep`, `ag`, `ack`, `findstr` and
`git grep` does not stop the program. Use `|> assert exit_code: 0` to
fail on the code in the last line too; inside `steps`, `each` and the other
constructs the same assertion fails the step and rolls the earlier steps back,
and without it the block and the lines after the block go on.
A program that the console ends
because of `timeout` or `idle_timeout` fails with `E_TIMEOUT`, one ended by
`max_cpu` or `max_memory` with `E_LIMIT`, and one ended by cancellation with
`E_CANCELLED`. The error is short and structured: `effect_applied: true`,
because the changes made until then remain, and flat details without a nested
record and without output text: `reason` (`timeout`, `idle`, `memory`, `cpu` or
`cancel`), `command`, `cwd`, `pid`, `exit_code` (`-1`), `elapsed` (milliseconds),
`timed_out`, `stalled`, `stdout_bytes`, `stderr_bytes`, `stdout_lines` and
`stderr_lines`; for a run over input records also `batches`, the number of
batches. The output of the program stays in the spool files of the
run.

With input records, the `path` of every `entry` or `match` record becomes an
argument after `command`. Without `batch` one process runs per record; with
`batch: n` the arguments are split into batches of up to `n`. `parallel` runs
that many batches at once; results keep the batch order. The changes of all the
batches are one entry of the log, so one `undo` brings them all back. All
batches run to
their end before the call returns, whatever `wait` says. The result is one
`exec` record: its `exit_code` is 0 when every batch exited with 0, otherwise
the code of the first failed batch in batch order; `stdout` and `stderr` hold the
output of the batches in batch order, a line break separating an output that
does not end in one from the next, so that the last line of one process and the
first line of the next never share a line (the output of one process is never
changed, and `stdout_bytes` counts the line breaks added); `batches` lists the number,
arguments, exit code and running time of every batch and `failed_batches`
counts the failures. After a failure the remaining batches still run, unless
`bail: true`, which starts no further batch. An empty input starts no
process. When `command` uses fields of the input record, the command is
computed per record and `batch` is not accepted.

A preview (`preview: true`) resolves the program and returns the program, the
arguments as the program receives them (`argv`; for batch files the command
line of the interpreter), the working directory, `launcher`, `env_keys`,
`stdin`, `timeout`, `wait`, `watch` (with the paths that the command line names
outside the working directory), `track_changes` and `outside_watch`, without
starting anything.

The command line of a batch file cannot hold a line break: the interpreter
ends the command there. An argument with `\r` or `\n` for a batch file, and an
argument with a NUL character for any program, fails with `E_ARG`;
`details.index` gives the position in `command` and `fix` passes the text on
standard input instead.

Every job of a run, a batch or a `retry` emits `job.started`, then
`job.output` and `job.progress`, then one `job.finished`, also when the job
continues in the background. The command emits no `exec.started` or
`exec.finished`: these events enclose the whole program and come from the
engine.

**Privilege.** `privilege: elevated` runs the program with the rights of the administrator, `as_user: "NAME"` as another account; `sudo`, `doas` and `run0` are not written in the argument list (a list that starts with `sudo` is corrected into the same `run` with `privilege: elevated`). The files that the program changes are reported, but they are not preserved: the entry is irreversible, and the report says so before the change.

```nurt
run ["systemctl", "daemon-reload"] cwd: "/" privilege: elevated
```

**Copy-on-write layer.** `sandbox: true` runs the program in a new layer `sb<N>` over the file systems of the host (Linux, `sandbox.enabled = true`). The program sees every file of the host, but every write, removal and change of attributes lands in the layer: the real files do not change, the run keeps no trash entry, and the `exec` record names the layer in its field `sandbox`. The writes are kept in a memory file system of `sandbox_limit` bytes (default `sandbox.max_size`, 2 GiB); above it the program gets `ENOSPC` and the layer the note `sandbox_limit`. With `sandbox.store = "disk"` the writes lie on the disk while the program runs, in `<sandbox.store_dir>/sb<N>` or in the directory of the layer, and a host whose kernel does not mount the overlay file system in a user name space builds the layer with `fuse-overlayfs` (mode `rootless_fuse`). `sandbox_net: block` (default `sandbox.net`) gives the program a network of its own with the loopback interface only, `allow` the real network; `sandbox_identity: root` makes the program identifier 0 inside the layer, with rights over the files of the account only; `sandbox_exit: discard` removes the changes of the layer when the program ended. With `privilege: elevated` (or run by the administrator) the layer is built in the mode `identity`: every identifier of the host is mapped, so the program writes in `/usr` or `/etc` and gives files other accounts inside the layer, `sandbox_identity: user` runs it as the account and `root` as the administrator, and every later call on the layer (`sandbox.show`, `sandbox.changes`, `sandbox.commit`, `sandbox.discard`, a further run) goes to the same backend. `sandbox: "sb<N>"` runs the program in an existing layer of the session that waits for a commit: the program sees the writes of the earlier runs, and the layer keeps the newer state of every entry, so `./configure`, `make` and `make install` build one layer. The state directory of Nurt, the runtime directory of the account, the directory of the agent of SSH and the paths of `sandbox.mask` are hidden in the layer. `sandbox.list` and `sandbox.show sb<N>` show the layer, `sandbox.changes sb<N> diff: true` lists its changes, `sandbox.commit "sb<N>"` moves them into the system as one log entry that `undo` reverses, and `sandbox.discard "sb<N>"` removes the layer.

| Refusal | Code | Reason |
|---|---|---|
| `watch`, `track_changes`, `batch`, `input`, `as_file`, `as_sink`, `retry` or `coproc` with `sandbox` | `E_PARAM_CONFLICT` | the layer keeps the changes itself and runs its programs once |
| `env`, `inherit_env`, `timeout`, `idle_timeout`, `max_cpu`, `max_memory`, `priority` or `fds` on a later `run` of a chain in a layer | `E_PARAM_CONFLICT` | every program of the pipe has the environment and the limits of the first one |
| `sandbox_net`, `sandbox_exit`, `sandbox_limit` or `sandbox_identity` without `sandbox` | `E_PARAM_CONFLICT` | the parameter applies only to a layer |
| layers turned off, another system, a call inside a layer, user name spaces turned off | `E_UNSUPPORTED` | `details.reason`: `disabled`, `os`, `nested`, `userns_disabled` and the other reasons of `sandbox.check` |
| a store on the disk that the overlays cannot keep out of their lower layers, or a `sandbox.store_dir` with `,`, `:` or `\` | `E_UNSUPPORTED` | `details.reason`: `store_dir` |
| `sandbox: "sb<N>"` of a layer that does not exist, of another session or that waits for nothing | `E_NOT_FOUND` | `problem = "sandbox"` |
| `sandbox: "sb<N>"` of a layer that runs or whose commit waits for its log entry | `E_IN_USE` | wait until the program or the commit ends |
| `sandbox: "sb<N>"` with other rights than those that built the layer, or with another `sandbox_identity` | `E_UNSUPPORTED`, `E_PARAM_CONFLICT` | `details.reason`: `mode`; the layer keeps its mode and identity |
| `sandbox.max_layers` layers or `sandbox.store_max_size` bytes in the store | `E_LIMIT` | `sandbox.discard` frees the store |

```nurt
run ["make", "install"] cwd: "/srv/app" sandbox: true
```

A pipe of programs runs in one layer: the writes of every program and the files of `stdout`, `stderr`, `tee` and of the redirections of `line` land in it. The `exec` record has the status of every program in `pipe_status` and no list `stages`. A file of a redirection that cannot be opened ends the run with 127 before a program starts.

```nurt
run line: "cat config.toml | tee /etc/app/config.toml" cwd: "/srv/app" sandbox: true
```

```nurt
run ["make", "install"] cwd: "/srv/app" sandbox: "sb3"
```

### Output of a program as a value

A pipeline in parentheses written where an argument takes a text or a path
is the value of that argument, as `$(…)` is in a shell:

```
run ["git", "tag", "release", (run ["git", "rev-parse", "HEAD"])]
run ["echo", format("{}/bin", (run ["git", "rev-parse", "--show-toplevel"]))]
lines (run ["git", "rev-parse", "--show-toplevel"])
```

* The value of an inner `run` is its standard output as one text, without the
  line breaks at its end. The text is one word of the outer command: it is
  never split at spaces and never read as a pattern, which is the difference
  from an unquoted `$(…)` of a shell.
* An inner program that ends with a code other than 0 fails the substitution
  with `E_STAGE_FAILED` and the outer stage does not start. Bash continues with
  an empty word; Nurt stops, because a value taken from a failed program is not
  the value the program was meant to give.
* The output is taken from the file that holds the complete standard output of
  the inner run, up to 16 MiB; a larger output fails with `E_LIMIT`.
* The inner pipeline may be a `run` or a reading pipeline (`find`, `git.branch`,
  `lines` …); its value is the only field of its only record. A pipeline that
  changes files is refused when the program is bound: `E_TYPE`, "a pipeline in
  parentheses where a text is taken only reads or runs a program".
* The inner pipelines run before the outer stage is bound, in the order in
  which they are written. In a preview the inner `run` is not started and its
  value is an empty text.
* The form is available for the parameters of type `text` and `path`, as an
  element of a list of them (`command`), and as an argument of `format`.
  Inside the condition of `when`, `while` and `verify` only reading pipelines
  are values.

### Descriptors above 2

`fds` gives the program files as descriptors above 2, as `3>file`, `3>>file`,
`3<file` and `3<>file` do in a shell:

```
run ["tool", "--status-fd=3"] fds: {"3": ">status.log"}
run ["tool", "--key-fd=4"] fds: {"4": "<key.bin"}
```

* The key is the number of the descriptor, 3 to 255; 0, 1 and 2 are given by
  `stdin`, `stdout` and `stderr`.
* The value is the operator and the file: `>file` creates the file and empties
  it, `>>file` creates it and writes at its end, `<file` opens an existing file
  for reading, `<>file` opens it for reading and writing and keeps its content.
  A relative file is taken against `cwd`.
* The files are opened before the program starts; a file that cannot be opened
  is `E_SPAWN` and the program does not start. A program that does not use a
  descriptor does not notice it, and a descriptor that is not given is closed
  in the program.
* A file that is written through a descriptor is a change of the run: `undo`
  restores its previous content.
* In a pipe of programs `fds` belongs to the program it is written for: to the
  first one in `run [["a"], ["b"]]`, and to the program of its own `run` in a
  chain.
* On Linux and macOS the descriptors are copied with `dup2` between `fork` and
  `exec`. On Windows they are given in the table of inherited descriptors of the
  C runtime (`lpReserved2` of the start information) and in the list of handles
  of `STARTUPINFOEX` (`PROC_THREAD_ATTRIBUTE_HANDLE_LIST`); only programs built
  with the C runtime of Microsoft see them, and other programs ignore them.

### A pipe written as one text

`line` writes the programs, the pipes and the redirections of a call as one
text, which Nurt reads and which no shell runs:

```
run line: "git log --oneline | grep fix | wc -l"
run line: "sort data.txt | uniq -c > counts.txt 2>&1" cwd: "/srv/app"
run line: "gzip -dc a.tar.gz | tar -t"
```

* Words are separated by white space. `'…'` keeps every character; `"…"` keeps
  every character except `\"` and `\\`; a backslash outside quotes makes the
  next character part of the word.
* An unquoted `|` ends a program. `> F`, `>> F`, `2> F` and `2>&1` are the
  parameters `stdout`, `mode`, `stderr` and `merge_stderr` of the whole pipe,
  and `< F` is `stdin_file` of the first program; a call that also gives such a
  parameter is `E_INVALID_VALUE`.
* Nothing is expanded. A character that a shell would expand or execute, an
  unquoted `$`, `` ` ``, `;`, `&`, `(`, `)`, `*`, `?`, `[`, `]`, `{`, `}`, `~`
  or `#`, and a `$` or `` ` `` inside `"…"`, is `E_INVALID_VALUE`, so that a line
  never means something else than it reads. `'$HOME'` is the five characters.
* One program is `run ["git", "log"]`; two or more are the pipe
  `run [["git", "log"], ["wc", "-l"]]`, with the same `pipefail`, `pipe_status`
  and files as that form. `line` and `command` together are `E_ARG`.

The line is the shortest text for a pipe of programs: for
`producer --all | filter -x | consumer -n 5` (42 characters in a shell) the
chain `run [...] |> run [...] input: stdin` takes 106 characters, the list of
lists 70 and the line 54; for `tar -cf - src | gzip -9 | sha256sum` the same
forms take 35, 63 and 47. No form can reach 70% of the shell text, because the
words of the programs are the shell text; the line adds `run line: ""` and the
spaces of the pipe.

### Programs that read a file the program writes

`as_sink` is `>(...)` of a shell. The program receives the path of a temporary
file where `<name>` stands, and the program of the sink reads that file as its
standard input:

```
run ["tool", "--log", "<log>"] as_sink: {log: ["gzip", "-c"]}
run ["tool", "--log", "<log>"] as_sink: {log: {command: ["gzip", "-c"], stdout: "tool.log.gz"}}
```

* A shell starts the reader at once and streams the data to it. Here the sink
  starts after the program ended and reads the whole file, so a program that
  needs its reader to run while it writes, or that writes without end, does not
  fit. For every other program the result is the same.
* The program is waited for until it ends, as with `wait: forever`; `background`
  is refused with `as_sink`.
* The output of a sink is dropped, unless the sink is a map with `stdout`: the
  file then receives it, and `undo` restores its previous content.
* A sink that ends with a code other than 0 fails the call with
  `E_STAGE_FAILED`, after the main program ended.
* A name that no argument uses is `E_ARG`. `as_sink` does not apply to a pipe of
  programs, to a run over input records or to a batch file.

### A program that stays running

`coproc` is the coprocess of a shell. The first call with a name starts the
program; later calls with the same name and the same command talk to it:

```
run ["bc", "-l"] coproc: "calc" send: "1/3" receive: 1
run ["bc", "-l"] coproc: "calc" send: ["2+2", "3*3"] receive: 2
run ["bc", "-l"] coproc: "calc" close: true
```

* `send` is a line or a list of lines; the line break is added. `receive: N`
  reads `N` lines; `until: /pattern/` reads up to the first line that matches,
  that line included. Both end at `timeout`, 10 seconds when the call gives none;
  a read that ends so is not an error: `timed_out` is `true`, the lines read so
  far are returned and the next call reads the rest.
* `close: true` closes the input, reads what is left and waits for the program
  to end, up to `timeout`; a program that does not end is ended.
* The result is one `map` record: `coproc`, `pid`, `started` (the call started
  the program), `sent`, `received`, `lines`, `matched`, `timed_out`, `exited`
  and `exit_code`.
* The program lives in the process that runs the Nurt program: a script, a
  session, a program of several statements. A call of `nurt` that runs one
  statement ends with it and takes the program with it.
* The standard error of the program is dropped. The program is not a job: it has
  no limits other than `timeout` of a read and is not listed by `jobs`.
* A name that was started with another command is `E_ARG`. A name has letters,
  digits, `_` and `-`. `coproc` does not combine with `pipe`, `as_file`,
  `as_sink`, `input`, `batch` and `shell`.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `command` | `list<text> \| list<list<text>>` | none | Program and arguments; the first element is the program. A list of such lists is a pipe of programs. With shell, one text: the line of the shell. Required unless line is given. |
| `line` | `text` | none | Programs, pipes and redirections written as one text and run without a shell: `git log \| grep fix \| wc -l`. Words are split at white space, '…' and "…" quote, \| separates programs, > >> 2> 2>&1 < redirect; nothing is expanded, and a character that a shell would expand (`` $ ` ; & ( ) * ? [ ] { } ~ ``) is an error unless quoted with '…'. |
| `cwd` | `path` | the call parameter base, otherwise the current directory of the process | Working directory of the program. |
| `env` | `map<text>` | none | Environment variables to set; null removes a variable. The program is looked up in the PATH of the resulting environment, so a PATH given here takes effect. |
| `inherit_env` | `enum(all\|none)` | `all` | Inherit the environment of the console, or start with run.env_defaults and env only; with none, a program given by name needs PATH in env or run.env_defaults. |
| `stdin` | `text \| path` | none | Text or file given on standard input; the input is empty otherwise. |
| `terminal` | `bool` | none | Run the program on a pseudoterminal: the terminal of the user in an interactive session, otherwise a captured one. Absent: a known interactive program gets one in a session. |
| `answers` | `list<map<any>>` | none | Answers to the questions of a program on a captured terminal: a list of {prompt: /regex/, text: "answer"}; a question no answer matches ends the run with E_INTERACTIVE. |
| `timeout` | `duration` | `0s` | Time limit of the program; 0s is no limit. |
| `idle_timeout` | `duration` | `60s` | Time limit during which the program writes no output, uses no processor time and waits for no file lock or disk; 0s is no limit. On Linux a program that waits for a lock that another process holds (`flock`, `fcntl`) or sits in an uninterruptible disk wait is not idle, and only `timeout` ends it. The changes of a run that a limit ended are recorded in full and `undo` reverts them; inside `steps` the whole entry is rolled back. |
| `wait` | `duration \| enum(forever)` | `3s` | Time to wait for the program before it continues as a job; forever waits until timeout. |
| `background` | `bool` | `false` | Start as a job at once, the same as wait: 0s. |
| `merge_stderr` | `bool` | `false` | Merge standard error into standard output. |
| `inverse` | `text` | none | Program of Nurt that undoes the effects of the run outside the file system. The engine checks it before the run and keeps it in the log with the entry, and `undo` of the entry runs it; without it those effects stay irreversible. It does not undo the changes of files, which the log restores. |
| `show` | `enum(auto\|both\|stdout\|stderr\|errors\|summary\|none)` | `auto` | Output returned in the result; the full output is always kept in a file. |
| `head` | `int` | none | Number of first output lines returned; without head and tail every line is returned and the budget of the response cuts the text. |
| `tail` | `int` | none | Number of last output lines returned; without head and tail every line is returned and the budget of the response cuts the text. |
| `max_bytes` | `int` | `1048576` | Bytes of output text kept in all streams together (the whole output is in the file); 0 is no limit. |
| `filter` | `regex` | none | Return only output lines that match. |
| `context` | `int` | `0` | Lines of context around lines matching filter. |
| `dedupe` | `bool \| enum(off\|identical\|numbers)` | `identical` | Collapse consecutive identical output lines; numbers also collapses lines that differ only in numbers. |
| `quiet_on_success` | `bool` | `false` | Return no output when the exit code is 0. |
| `output_encoding` | `text` | `"auto"` | Encoding of the program output; auto detects it. |
| `watch` | `list<path>` | none | Directories observed for changes while the program runs; the list may hold changes of other processes. |
| `track_changes` | `enum(auto\|scan\|events\|none)` | `auto` | Method of detecting changes made by the program. |
| `sandbox` | `bool \| text` | `false` | Run the program in a copy-on-write layer sb<N>: its writes stay in the layer and the real files do not change; Linux only, turned on by sandbox.enabled. |
| `sandbox_net` | `enum(block\|log\|allow)` | none | Network of a program in a layer: block gives it only the loopback interface, log the network of the host with the attempts to connect recorded, allow the network of the host; default sandbox.net. |
| `sandbox_exit` | `enum(keep\|discard)` | `keep` | What becomes of the layer when the program ends: keep waits for a commit or a discard, discard removes it after its changes were counted. |
| `sandbox_limit` | `size` | none | Largest size of the writes of the layer; above it the program gets ENOSPC; default sandbox.max_size. |
| `sandbox_identity` | `enum(user\|root)` | none | Identity of a program in a layer: user keeps the identifier of the account, root gives it 0, with rights over the files of the account only in the mode rootless and over every file of the layer in the mode identity of the administrator; default sandbox.identity. |
| `max_cpu` | `duration` | none | Limit of processor time. |
| `max_memory` | `size` | none | Limit of memory. |
| `priority` | `enum(low\|normal\|high) \| int` | `normal` | Scheduling priority: low, normal, high, or a niceness from -20 to 19 as nice -n gives it; a negative niceness needs the privilege. |
| `io_priority` | `enum(idle\|low\|normal\|high)` | none | Priority of the disk input and output of the program (ionice); Linux only. |
| `umask` | `text \| int` | none | File mode creation mask of the program in octal digits, 022 or "022"; Unix only. |
| `max_open_files` | `int` | none | Limit of open files of the program (ulimit -n); Unix only. |
| `max_processes` | `int` | none | Limit of processes: of the account on Unix systems (ulimit -u), of the whole tree on Windows. |
| `max_file_size` | `size` | none | Limit of the size of a file the program writes (ulimit -f); Unix only. |
| `max_stack` | `size` | none | Limit of the stack of the program (ulimit -s); Unix only. |
| `core_dump` | `bool` | none | false forbids core files (ulimit -c 0). |
| `label` | `text` | none | Short name of the job. |
| `description` | `text` | none | Description of the job. |
| `progress` | `regex` | none | Pattern of output lines that report progress. |
| `summary` | `list<regex>` | none | Patterns whose latest matches form the status line. |
| `batch` | `int` | none | Run the program once per batch of this many input arguments. |
| `parallel` | `int` | `1` | Number of batches run at the same time; results keep the batch order. |
| `bail` | `bool` | `false` | Stop starting batches after the first failed batch. |
| `shell` | `enum(none\|sh\|bash\|powershell\|cmd)` | `none` | Deprecated. Run command, one text, as a line of this shell, with pipes and redirections; none runs the program without a shell. Replacement: `run ["program", "argument"]` without a shell, or a command of Nurt; the report carries the note `deprecated_shell`. A shell named in `run.denied_shells` (by default `sh` and `bash`) is refused with `E_SHELL_DENIED` before anything runs. |
| `stdin_file` | `path` | none | File whose content is the standard input of the program. |
| `fds` | `map<text>` | none | Files given to the program as descriptors above 2: the key is the number, 3 to 255, the value is `>file`, `>>file`, `<file` or `<>file`, as `3>file`, `3>>file`, `3<file` and `3<>file` are in a shell. On Windows only programs built with the C runtime of Microsoft see the descriptors. |
| `input` | `enum(args\|stdin)` | `args` | Use of the input records: args passes their paths as arguments; stdin writes one line of text per record to standard input of the program. |
| `pipe` | `list<map<any>>` | none | Programs after the first one in a pipe, each a map of its parameters (command, cwd, env, timeout, merge_stderr); written as `run [...] \|> run [...] input: stdin`. |
| `pipefail` | `bool` | `false` | The exit code of a pipe is the one of the last program that failed, not of the last program. |
| `as_file` | `map<list<text>>` | none | Programs whose standard output is written to temporary files; `<name>` in an argument of command is replaced by the path of the file of name, as `<(...)` is in a shell. |
| `as_sink` | `map<any>` | none | Programs that read a file the program writes, as `>(...)` does in a shell: `<name>` in an argument of command is replaced by the path of a temporary file, and after the program ended the program of name reads the file as its standard input. A value is a command, or a map of `command` and `stdout`, the file that receives the output of the sink. |
| `coproc` | `text` | none | Name of a program that stays running between calls, as `coproc` does in a shell: the first call with the name starts command, later calls with the name and the same command talk to it with send, receive, until and close. The result is one map record. |
| `send` | `text \| list<text>` | none | With coproc: the lines written to the standard input of the program; the line break is added. |
| `receive` | `int` | none | With coproc: the number of lines read from the standard output of the program, until timeout. |
| `until` | `regex` | none | With coproc: read lines up to the first one that matches, that line included, until timeout. |
| `close` | `bool` | `false` | With coproc: close the input, read what is left and wait for the program to end. |
| `stdout` | `path` | none | File that receives the standard output; the output is not returned in the result. |
| `stderr` | `path \| enum(stdout)` | none | File that receives the standard error; stdout sends it where the standard output goes. |
| `mode` | `enum(create\|overwrite\|append)` | `overwrite` | How the files of stdout, stderr and tee are opened: create fails when the file exists, overwrite replaces it, append adds to its end. |
| `tee` | `list<path>` | none | Files that receive a copy of the standard output while it still flows on. |
| `retry` | `int` | `0` | Number of repeated attempts, 0 to 3, after a transient failure; compiler errors and failed tests are never repeated, nor is an attempt that changed files or whose changes are not detected (track_changes: none) unless the command is idempotent; the note exit_nonzero then gives the reason and the number of attempts not made. |
| `retry_on` | `enum(transient\|codes)` | `transient` | Failure that is repeated: output of a known transient cause, or the exit codes of retry_codes. |
| `retry_codes` | `list<int>` | none | Exit codes that are repeated with retry_on: codes. |
| `retry_delay` | `duration` | `2s` | Pause before the first repeated attempt; doubled for each further one, at most 30s. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none`, `any` | `exec`, `job`, `map` |

## Effect

| Property | Value |
|---|---|
| Category | `run` |
| Effect | `process` |
| Reversibility | `reversible_if_preserved` |
| Implementation | `user_program` |
| Reversibility conditions | Changes of files under watch are reversible when their previous content was kept; effects outside the file system are irreversible. |

Changes of files under `watch` are recorded in the trash and are
reversible when their previous content was kept; effects outside the file
system are irreversible. A run that changes no file creates no trash entry.

A command line that matches the built-in table of programs with effects
outside the computer (for example `git push` or `kubectl apply`, also behind
wrappers such as `sudo` or `env`) or a pattern of `run.irreversible_patterns`
lists the matched rules in `exec.external_effect`, and the report marks the
call `irreversible: external_effect`.

Approval. A command line with an external or irreversible effect starts
without an approval; the report marks it irreversible. With the rule of the
zones of risk on (`scope.zones`, default `true`), `run` needs an approval
before the program starts only when the program runs with elevated rights
(`privilege: elevated`, `as_user`, or the elevated run of
`privilege: auto`). Without the approval the program does not start: the
operation ends with the status `planned` and `E_APPROVAL_REQUIRED`, whose `fix`
repeats the same program and whose `details.approve` names the approval. The
approval is the call option `approve: true`, or the variable `NURT_APPROVE` set
to `1`, `true` or `yes` in the environment of the console. The files a program
changes are not known before it starts, so the thresholds
`scope.approve_targets` and `scope.approve_bytes` do not
hold back a run. With `scope.zones = false` a run never waits for an approval.

### What `undo` restores after a run

Besides the content of the files that the program changed or removed, `undo`
brings back what the scan before the run recorded without content:

* a symbolic link that the program removed or pointed at another target is
  made again with its previous target (Linux, macOS);
* a name of a file that the program removed while the file kept another name
  in the watched directories becomes a name of the same file again (a hard
  link), not an independent copy; when the program removed every name of the
  file, the kept content is put back under one name and the other names are
  linked to it, so they stay one file;
* the permission bits of a file or directory that the program changed, and for
  a directory also its owner, its extended attributes and its ACL
  (Linux, macOS);
* a directory that the program removed, with its permission bits and its time,
  and on Linux and macOS also with its owner, its extended attributes and its
  ACL. When a part of them was not recorded or cannot be set, `irreversible` of
  the undo names the directory and what it lacks.

A change whose previous state was not kept stays in `irreversible` of the run.
`undo` of such a run restores the rest and names those paths in the note
`rollback_partial`, so its `OK` does not stand for them.

### Paths outside the watched directories

A run watches its working directory, or the directories of `watch`. A change
that the program makes anywhere else is not detected and not recorded, so
`undo` cannot bring it back; every tracked run says so in its `detection_scope`
note, and the preview says so in the field `outside_watch`. To keep the run
reversible where it can be, the paths that the command line names
(`rm /var/tmp/a/old.log`, `sed -i s/a/b/ /srv/app/app.conf`, `dd of=/var/tmp/a/out`,
the words of the script of `sh -c`) are added to the watched scope when they lie
outside it: their previous content is kept before the program starts and their
changes are recorded after it ended. The preview lists them in `watch`. A path
that is a system directory, the root, or a tree of more than 2000 entries is not
added. A program that removes or overwrites such a path (`rm`, `rmdir`, `unlink`,
`mv`, `shred`, `truncate`, `dd`, `sed`, `tee`) is announced in the plan as
`irreversible: previous_content_not_kept` and starts without an approval, as
described above.
A device, a pipe, a socket and a path below `/proc` or `/sys` is not a place of
the scope at all: `curl -o /dev/null` names no file whose content could be kept,
so `/dev/null` is neither watched nor reported as left out.
On Windows a word that starts with a slash is a switch of the program
(`ipconfig /all`, `cmd /c`, `dir /b`) and names no path, unless it names an
entry on the drive of `cwd`.
A path that the program computes itself, for example inside a script file, cannot
be known beforehand: only the `detection_scope` note tells that changes there are
not recorded. Recording every change in the file system would need a trace of every
system call of the program (`ptrace`, `seccomp` notifications), which stops the
program on each call; Nurt does not do that. The places that are recorded are
`watch`, the paths that the command line names and the files that the program
writes through a descriptor. Inside `watch` the call learns which process wrote a
file when it has the rights for it (fanotify on Linux, an event trace on Windows,
`fs_usage` on macOS) and leaves out a change of a process outside the process tree
of the program.

## Examples

Run the tests of a project and show only the error lines:

```nurt example
run ["cargo", "test"] cwd: "/home/user/app" show: errors head: 5 tail: 10
```

Start a build in the background with a label:

```nurt example
run ["npm", "run", "build"] cwd: "/home/user/app" background: true label: "build"
```

Open an editor on the terminal of the user in a session (`terminal` is the
default for `vim`, so it can be left out):

```nurt example
run ["vim", "notes.txt"] cwd: "/home/user/app" terminal: true
```

Run an installer that asks a question, outside a terminal, and reply to it:

```nurt example
run ["./install.sh"] cwd: "/home/user/app" terminal: true answers: [{prompt: /Continue\?/, text: "y"}]
```

Format the Go files found in a project, 20 files per process, two processes
at a time:

```nurt example
find "/home/user/app" glob: "**/*.go" |> run ["gofmt", "-w"] batch: 20 parallel: 2 cwd: "/home/user/app"
```

Give text on standard input, with an environment of its own:

```nurt example
run ["sort"] cwd: "/home/user" stdin: "b\na\n" inherit_env: none env: {"LC_ALL": "C", "PATH": "/usr/bin:/bin"}
```

Download the dependencies, repeating the run up to twice when the network fails
for a moment:

```nurt example
run ["cargo", "fetch"] cwd: "/home/user/app" retry: 2 retry_delay: 5s
```

Repeat a run that exits with code 75, which the program uses for a busy
resource:

```nurt example
run ["./sync.sh"] cwd: "/home/user/app" retry: 3 retry_on: codes retry_codes: [75]
```

Merge standard error into standard output and keep the last 20 lines, as the
shell line `cargo test 2>&1 | tail -20` does:

```nurt example
run ["cargo", "test"] cwd: "/home/user/app" merge_stderr: true tail: 20
```

Count the files of an archive without a file between the programs; the result
lists the status of both programs:

```nurt example
run ["gzip", "-dc", "/home/user/backup/app.tar.gz"] cwd: "/home/user" |> run ["tar", "-t"] input: stdin |> select pipe_status
```

The same pipe as a list of commands, with the verdict of the last program that
failed:

```nurt example
run [["cat", "/home/user/app/app.log"], ["grep", "ERROR"], ["wc", "-l"]] cwd: "/home/user" pipefail: true
```

Write the output and the error of a build to files, adding to the log:

```nurt example
run ["make"] cwd: "/home/user/app" stdout: "/home/user/app/build.log" stderr: "/home/user/app/build.err" mode: append
```

Send the error where the output goes and keep a copy of the output:

```nurt example
run ["make"] cwd: "/home/user/app" stderr: stdout tee: ["/home/user/app/copy.log"]
```

Compare the sorted content of two files, as `diff <(sort x.txt) <(sort y.txt)` does:

```nurt example
run ["diff", "<a>", "<b>"] cwd: "/home/user/app" as_file: {a: ["sort", "x.txt"], b: ["sort", "y.txt"]}
```

Read the lines of the output of a program as records:

```nurt example
run ["git", "rev-parse", "HEAD"] cwd: "/home/user/app" |> lines |> first 1
```

Fail when the program exits with a code other than zero:

```nurt example
run ["go", "build", "./..."] cwd: "/home/user/app" |> assert exit_code: 0
```

A response that leaves lines out carries `more: next` in its first line and the field
`continuation`; the command `next` returns the next part without running the
command again.

```text
ERROR run · exit_code 1 · 41.2s · more: next
  stdout last 5 of 3000 lines (full: /home/user/.local/state/nurt/spool/j3-stdout.txt)
    ./internal/server/handler.go:88:2: undefined: Serve
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_PROGRAM_NOT_FOUND` | The program is not in `PATH` or the named file does not exist; `candidates` lists up to five similar names of the search path. | Accept a candidate, give the full path, or add the directory to `PATH` in `env`. |
| `E_SPAWN` | The program could not be started: the working directory is missing or not a directory, the file is a directory or has no execute permission, or the format is unknown. | Give an existing `cwd`; grant execute permission or start the file through its interpreter. |
| `E_ARG` | An argument or variable cannot be passed without changing its meaning: a NUL character, a line break in an argument of a batch file, `=` in a variable name. | Use the `fix`, which passes the text on standard input. |
| `E_MISSING_PARAM` | Neither `cwd` nor `base` is given and the console process has no current directory. | Add `cwd`. |
| `E_PATH_RELATIVE` | `cwd` is relative and `base` is not given. | Give an absolute `cwd`. |
| `E_INVALID_VALUE` | `batch` or `parallel` is below 1, or `batch` is used with a `command` computed per record. | Give a count of 1 or more; remove `batch`. |
| `E_INVALID_VALUE` | `retry` is outside 0 to 3, `retry_on` is unknown, `retry_on: codes` has no `retry_codes`, `retry_codes` is given with `retry_on: transient`, or `retry` is used with input records. | Give `retry` from 0 to 3 and the matching `retry_on` and `retry_codes`; remove `retry` for a run over input records. |
| `E_PROGRAM_NOT_FOUND` | With `shell`, no program of the shell is installed; the `fix` names an installed shell. | Run the `fix`. |
| `E_INVALID_VALUE` | `shell` is used with input records, or `command` is not one text. | Remove `shell`, or give one text. |
| `E_NOT_FOUND` | The `stdin` file does not exist. | Give an existing file or a text. |
| `E_ARG` | A list of commands is given together with `pipe`, a later program of a chain gives a parameter of the whole pipe (`show`, `stdout`, `tee`, …) or one it does not have, or `stdin` is given together with `input: stdin`. | Write the pipe in one form; give the parameters of the result on the first `run`. |
| `E_TYPE` | `command` mixes texts and lists, or a record of the input has no `text` or `path` and more than one field. | Give a list of texts for one program or a list of lists for a pipe; select the field to write. |
| `E_INVALID_VALUE` | `wait`, `background`, `retry`, `batch`, `shell`, `parallel` or `bail` is given for a pipe or a run with a redirection, or `mode` is unknown. | Remove the parameter. |
| `E_EXISTS` | `mode: create` and a file of `stdout`, `stderr` or `tee` exists. | Use `mode: overwrite` or `mode: append`. |
| `E_INTERACTIVE` | A known interactive program was started where there is no terminal to give, or a program on a captured terminal asked a question that no `answers` entry matches; the details name the `prompt`. | Use the form that needs no terminal, or run the `fix`: `terminal: true` with an `answers` entry. |
| `E_INVALID_VALUE` | `terminal: true` is used with input records, or a `prompt` of `answers` is not a regular expression. | Remove `terminal`, or write a valid expression. |
| `E_TIMEOUT` | The program reached `timeout` or `idle_timeout`; the details give `reason`, `command`, `cwd`, `pid`, `elapsed`, `timed_out`, `stalled` and the sizes of the output, without a nested record. | Raise the limit or start the program with `background: true`. |
| `E_LIMIT` | The program exceeded `max_cpu` or `max_memory`. | Raise the limit. |
| `E_APPROVAL_REQUIRED` | The program runs with elevated rights and the call is not approved; the program did not start. | Repeat the call with `approve: true`. |
| `E_CANCELLED` | The call was cancelled while the program ran. | Run the call again. |

## Related

`jobs`, `stop`, `retry`, `suspend`, `resume`, `assert`, `verify`, `undo`,
`test.run`, `analyze.check`.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
