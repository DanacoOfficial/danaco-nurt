<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           spec/shell-compat.md -->
<!-- Responsibility:   Documents the POSIX sh and bash compatibility interpreter. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-23 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

<a id="shell-compatibility-interpreter"></a>

# Shell compatibility interpreter

The crate `nurt-shcompat` is an interpreter of the POSIX shell language and of
the bash language that is part of Nurt. It runs scripts and command lines that
the translator of the crate `nurt-correct` does not turn into Nurt programs,
and every existing script written for `sh` or `bash`. When Nurt is installed
as `/bin/sh` and `/bin/bash`, the programs `sh` and `bash` can be removed from
the system and the scripts of the system, of packages and of tools still run.

The interpreter executes every construct itself. It does not start another
shell. It starts external programs directly (`fork` and `execve` on Unix).

<a id="1-dialects-and-invocation"></a>

## 1. Dialects and invocation

| Dialect | Name in reports | Selected by |
|---|---|---|
| `Sh` | `sh` | the personality `Sh` of the interpreter host: `argv[0]` is `sh`, `dash` or `ash`, `NURT_PERSONALITY=sh`, or the subcommand `nurt sh` |
| `Bash` | `bash` | the personality `Bash` of the interpreter host: `argv[0]` is `bash`, `NURT_PERSONALITY=bash`, or the subcommand `nurt bash` |

The selection of the personality belongs to the crate `nurt-interp-host` and
to `nurt-cli`. The crate `nurt-shcompat` receives the personality in the
invocation (section 2). The program name is the basename of `argv[0]` without a
directory and without the suffix `.exe`. A name that begins with `-` is a login
shell: the profile files are read as the dialect prescribes.

`Sh` implements the POSIX.1-2024 shell command language with the extensions
that `dash` provides, among them `local` and `echo -n`. `Bash` implements the language of bash 5.2 as documented
in its reference manual. The behaviours that differ between `bash` and
`bash --posix` follow the option `posix` of `set -o`; `Sh` starts with that
option on.

<a id="11-command-line"></a>

### 1.1 Command line

The shell command line follows the shell it replaces:

| Form | Meaning |
|---|---|
| `-c COMMAND [NAME [ARG...]]` | run `COMMAND`; `NAME` becomes `$0` and the `ARG` words become `$1`, `$2`, ... |
| `-s [ARG...]` | read commands from standard input; the words are the positional parameters |
| `SCRIPT [ARG...]` | read commands from the file `SCRIPT`; `$0` is `SCRIPT` |
| `-i`, `-l`, `--login` | interactive shell, login shell |
| `-e -u -x -n -f -v -C -a -b -h -m -o NAME +o NAME` | the options of `set` |
| `-O SHOPT`, `+O SHOPT` | set and clear a `shopt` option |
| `--norc`, `--noprofile`, `--posix`, `--rcfile FILE` | bash startup options |
| `--version`, `--help` | print and exit with status 0 |
| `--` | end of options |

An unknown option ends the shell with status 2 and the message
`NAME: -X: invalid option` followed by the usage line, where `NAME` is the
program name of the dialect.

<a id="2-interface-of-the-crate"></a>

## 2. Interface of the crate

The interface is the only part of the crate that other crates use. It does not
depend on other crates of the workspace.

| Item | Purpose |
|---|---|
| `Dialect` | `Sh` or `Bash`; `as_str()` gives `sh` or `bash`; `from_program_name(&str)` selects the dialect from `argv[0]`; `compat_label()` gives `compat: sh` or `compat: bash` |
| `Source` | the text to run: `Command(String)` for `-c`, `Script(PathBuf)` for a file, `Stdin` for `-s` |
| `Request` | `dialect`, `source`, `arg0`, `args`, `cwd`, `env`, `stdin`, `options` |
| `Outcome` | `status` (the exit status), `stdout`, `stderr` (captured bytes), `dialect` |
| `ShellOptions` | the initial state of `set -e -u -x -f -C -o pipefail` and of `shopt` |
| `ParseError` | a syntax error with the line, the column and the message of the dialect |
| `parse(source, dialect)` | parses a complete text into a syntax tree without running it; used by `-n` |
| `execute(request)` | runs the request in a forked process, with the working directory and the environment of the request, and captures the output |
| `execute_in_process(request)` | runs the request in the current process on its standard descriptors; returns the exit status |
| `run(invocation)` | the entry point of the interpreter contract: takes a `nurt_interp_host::Invocation`, reads the shell command line of section 1.1 from `invocation.args`, uses `invocation.personality` to choose the dialect and `invocation.program` for `$0` and the login shell, and returns the exit status of the process |

`execute` isolates the caller: the working directory, the environment, the
variables, the traps and an `exit` of the script do not reach the calling
process. The caller must not hold a lock that the child could need; the Nurt
command line calls it from a single-threaded state.

<a id="21-parser-and-syntax-tree"></a>

### 2.1 Parser and syntax tree

`parse(source, dialect)` reads a complete text. `Parser::new(source, dialect)`
reads incrementally: `next_line()` returns the items of one line of commands,
or of the whole compound command that the line starts, and `None` at the end of
the text. An interpreter defines an alias or a function from one line before it
asks for the next, so that the definition applies to the following lines as in
bash. `Parser::set_aliases` gives the aliases that the parser expands at the
position of a command name; a name is not expanded again inside its own
expansion.

The syntax tree is the public module `ast`. A word is a list of parts, each of
which is unquoted text, single-quoted text, an escaped character, `$'...'` text,
double-quoted parts, a parameter expansion, a command substitution, an
arithmetic expansion, a process substitution or a tilde prefix. Expansions are
not evaluated by the parser. A here-document body is stored in the redirection
and is filled when the parser has read the lines that follow the command line.
The depth of nested constructs is limited to 256; a deeper text is a syntax
error.

The error of the parser is a `ParseError` with the line, the column and the
message of bash (``syntax error near unexpected token `X'``,
`syntax error: unexpected end of file`, ``unexpected EOF while looking for matching `"'``).
`incomplete` is true when more text could complete the construct.

<a id="22-report-marker"></a>

### 2.2 Report marker

A report of Nurt for a run by this interpreter carries the note
`compat: sh` or `compat: bash` (`Dialect::compat_label`). A run by the
translator of `nurt-correct` carries no such note.

<a id="3-language"></a>

## 3. Language

<a id="31-lexical-rules"></a>

### 3.1 Lexical rules

Tokens, quoting (`\`, `'...'`, `"..."`, `$'...'` and `$"..."` in bash),
comments, line continuation, operators and reserved words follow POSIX
section 2.3 to 2.5. Here-documents (`<<`, `<<-`, quoted and unquoted
delimiters) are read after the line that names them, also when several of
them are on one line and inside `$( ... )`. Alias expansion is done at the time
a command is read: a script is parsed and run one complete command at a time,
so an alias, a function or `shopt -s extglob` defined on one line applies to
the following lines.

A syntax error is reported as bash and dash report it
(``NAME: line N: syntax error near unexpected token `X'``) and ends a
non-interactive shell with status 2; the commands that precede the error have
already run.

<a id="32-commands"></a>

### 3.2 Commands

| Construct | Dialects |
|---|---|
| simple command with assignments and redirections | both |
| pipeline `a \| b`, negation `! a`, `time` | both |
| pipeline with standard error `a \|& b` | bash |
| lists `;`, `&`, `&&`, `\|\|`, newlines | both |
| group `{ ...; }`, subshell `( ... )` | both |
| `if`, `elif`, `else`, `while`, `until`, `for ... in`, `case` | both |
| `for (( ; ; ))`, `select`, `[[ ... ]]`, `(( ... ))` | bash |
| `case` terminators `;;`, `;&`, `;;&` | `;;` in both, `;&` and `;;&` in bash |
| function `name() compound` | both |
| function `function name [()] compound` | bash |
| `coproc [NAME] command` | bash |

<a id="33-words-and-expansions"></a>

### 3.3 Words and expansions

The order is the one of POSIX section 2.6 and of the bash manual: brace
expansion (bash), tilde expansion, parameter expansion, command substitution,
arithmetic expansion and process substitution (bash), word splitting with
`IFS`, pathname expansion, quote removal.

| Expansion | Forms |
|---|---|
| parameters | `$name`, `${name}`, `${#name}`, `${name:-w}`, `${name-w}`, `${name:=w}`, `${name=w}`, `${name:?w}`, `${name?w}`, `${name:+w}`, `${name+w}`, `${name#p}`, `${name##p}`, `${name%p}`, `${name%%p}` |
| bash parameter forms | `${name/p/r}`, `${name//p/r}`, `${name/#p/r}`, `${name/%p/r}`, `${name:o}`, `${name:o:l}`, `${name^}`, `${name^^}`, `${name,}`, `${name,,}`, `${!name}`, `${!prefix*}`, `${!prefix@}`, `${!name[@]}`, `${name@Q}`, `${name@E}`, `${name@P}`, `${name@A}`, `${name@a}`, `${name@U}`, `${name@L}`, `${name@u}`, `${name@K}`, `${name@k}` |
| arrays (bash) | indexed and associative arrays; `name=(...)`, `name+=(...)`, `name[i]=v`, `${name[i]}`, `${name[@]}`, `${name[*]}`, `${#name[@]}`, `${!name[@]}`, `${name[@]:o:l}` |
| special parameters | `$@ $* $# $? $- $$ $! $0 $_` and positional parameters `$1`..`${N}` |
| command substitution | `$( ... )` and `` `...` ``; trailing newlines removed |
| arithmetic | `$(( ... ))` and `(( ... ))` with the C operators, `**`, the assignment operators, `?:`, `,`, pre and post `++` and `--`, constants `0x..`, `0..` and `base#digits`, variables by name with and without `$`, array elements; 64-bit signed integers with wrapping |
| brace expansion | `{a,b}`, `{1..10}`, `{a..e}`, `{01..10}`, `{1..10..2}`, nesting and prefixes (bash) |
| tilde | `~`, `~user`, `~+`, `~-`, and after `:` and `=` in assignments |
| process substitution | `<( ... )` and `>( ... )` through a pipe and `/dev/fd/N` (bash) |
| pathname expansion | `*`, `?`, `[...]` with classes, ranges, negation by `!` and `^`; with `shopt -s extglob`: `?(p)`, `*(p)`, `+(p)`, `@(p)`, `!(p)`; `nullglob`, `failglob`, `dotglob`, `nocaseglob`, `globstar`, `GLOBIGNORE` |
| word splitting | `IFS` rules of POSIX section 2.6.5: whitespace characters in `IFS` collapse, other characters delimit one field each |

<a id="34-redirections"></a>

### 3.4 Redirections

`<`, `>`, `>|`, `>>`, `<>`, `n<&m`, `n>&m`, `n<&-`, `n>&-`, `n>&m-` (bash),
`&>`, `&>>`, `>&` word (bash), `<<`, `<<-`, `<<<` (bash). A descriptor number
before the operator, or `{name}` before the operator (bash) that allocates a
descriptor of 10 or more. `/dev/stdin`, `/dev/stdout`, `/dev/stderr`,
`/dev/fd/N` are real files; `/dev/tcp/HOST/PORT` and `/dev/udp/HOST/PORT` open
a socket (bash). With `set -C` (`noclobber`) `>` refuses an existing regular
file.

<a id="35-builtin-commands"></a>

### 3.5 Builtin commands

Special builtins of POSIX: `: . break continue eval exec exit export readonly
return set shift times trap unset`.

Regular builtins of both dialects: `alias bg cd command false fc fg getopts
hash jobs kill pwd read true type ulimit umask unalias wait echo printf test [
local`.

Builtins of `Bash` only: `builtin caller compgen complete declare typeset dirs
disown enable help history let logout mapfile readarray popd pushd shopt source
suspend bind`.

Each builtin reproduces the options, the output format, the diagnostics and the
exit status of bash 5.2 (of dash for `Sh` where the two differ). A builtin
that Nurt has natively as a command (`pwd`, `echo`, `test`, file operations)
uses the engine of Nurt only where the result is identical.

<a id="36-variables"></a>

### 3.6 Variables

Scalar, indexed array and associative array variables with the attributes
`export`, `readonly`, `integer` (`-i`), `lowercase` (`-l`), `uppercase` (`-u`),
`capitalize` (`-c`), `nameref` (`-n`), `trace` (`-t`). Functions have dynamic
scope for `local`. A prefix assignment (`VAR=value command`) is visible to the
command only. The variables of bash that the interpreter maintains:
`BASH`, `BASHPID`, `BASH_ALIASES`, `BASH_ARGC`, `BASH_ARGV`, `BASH_CMDS`,
`BASH_COMMAND`, `BASH_LINENO`, `BASH_SOURCE`, `BASH_SUBSHELL`, `BASH_VERSINFO`,
`BASH_VERSION`, `COMP_WORDS`, `DIRSTACK`, `EPOCHREALTIME`, `EPOCHSECONDS`,
`EUID`, `FUNCNAME`, `GROUPS`, `HISTCMD`, `HOSTNAME`, `HOSTTYPE`, `LINENO`,
`MACHTYPE`, `OLDPWD`, `OPTARG`, `OPTIND`, `OPTERR`, `OSTYPE`, `PIPESTATUS`,
`PPID`, `PWD`, `RANDOM`, `SECONDS`, `SHELLOPTS`, `BASHOPTS`, `SHLVL`, `UID`,
`REPLY`, `IFS`, `PATH`, `HOME`, `PS1`..`PS4`, `PROMPT_COMMAND`, `TIMEFORMAT`,
`TMOUT`.

<a id="37-options"></a>

### 3.7 Options

`set -o`: `allexport`, `braceexpand`, `emacs`, `errexit`, `errtrace`,
`functrace`, `hashall`, `histexpand`, `history`, `ignoreeof`, `interactive-comments`,
`keyword`, `monitor`, `noclobber`, `noexec`, `noglob`, `nolog`, `notify`,
`nounset`, `onecmd`, `physical`, `pipefail`, `posix`, `privileged`, `verbose`,
`vi`, `xtrace`. `shopt`: `assoc_expand_once`, `autocd`, `cdable_vars`,
`cdspell`, `checkhash`, `checkjobs`, `checkwinsize`, `cmdhist`, `compat31` to
`compat52`, `dirspell`, `dotglob`, `execfail`, `expand_aliases`, `extdebug`,
`extglob`, `extquote`, `failglob`, `force_fignore`, `globasciiranges`,
`globskipdots`, `globstar`, `gnu_errfmt`, `histappend`, `histreedit`,
`histverify`, `hostcomplete`, `huponexit`, `inherit_errexit`,
`interactive_comments`, `lastpipe`, `lithist`, `localvar_inherit`,
`localvar_unset`, `login_shell`, `mailwarn`, `no_empty_cmd_completion`,
`nocaseglob`, `nocasematch`, `noexpand_translation`, `nullglob`, `patsub_replacement`,
`progcomp`, `progcomp_alias`, `promptvars`, `restricted_shell`, `shift_verbose`,
`sourcepath`, `varredir_close`, `xpg_echo`. An option that has no effect in a
non-interactive interpreter is accepted, stored and reported by `shopt -p`.

<a id="38-exit-statuses-and-traps"></a>

### 3.8 Exit statuses and traps

`$?` follows POSIX: 0 success; 1 to 125 failure of the command; 126 a found
file that cannot be executed; 127 command not found; 128+N termination by
signal N; 2 for a syntax error and misuse of a builtin. `set -e` applies the
rules of POSIX (and `inherit_errexit` in bash). `trap` handles `EXIT`,
`ERR`, `DEBUG`, `RETURN` and every signal; a trap for a signal runs between
two commands, and after a foreground command that was interrupted.

<a id="39-job-control"></a>

### 3.9 Job control

With `set -m` (the default of an interactive shell) every pipeline runs in its
own process group, the terminal is given to the foreground group, `jobs`, `fg`,
`bg`, `wait`, `kill %N`, `disown` and `suspend` work and the shell prints the
status of finished jobs. Without it, a background command (`&`) runs in the
process group of the shell, with standard input from `/dev/null`, and
`wait` waits for it.

`wait %N` and `wait PID` remove only the job that they name; another job that
finished in the meantime stays, and a later `wait` returns its status. `wait PID`
returns the status of an ended process again until `wait` without arguments
forgets the statuses. A new job has the number after that of the last job of the
table. When the current job leaves the table, the last stopped job or, without one,
the last running job takes its place. `jobs` describes a job that a signal ended
with the words of the signal, such as `Terminated`.

<a id="310-interactive-shell"></a>

### 3.10 Interactive shell

The shell is interactive with `-i`, or when it reads the commands from standard
input and both standard input and standard error are terminals. An interactive
shell ignores `SIGINT`, `SIGQUIT`, `SIGTERM`, `SIGTSTP`, `SIGTTIN` and
`SIGTTOU`, becomes the leader of its process group, takes the terminal and
turns `set -m` on; the processes that it starts get the default handling of
these signals. It reads the startup files in the order of the dialect:

| Shell | Login shell | Other interactive shell | Non-interactive shell |
| --- | --- | --- | --- |
| `bash` | `/etc/profile`, then the first of `~/.bash_profile`, `~/.bash_login`, `~/.profile` | `/etc/bash.bashrc`, `~/.bashrc` (or the file of `--rcfile`) | the file named by `BASH_ENV` |
| `sh` | `/etc/profile`, `~/.profile` | the file named by `ENV` | none |

`--noprofile` skips the profile files of a login shell and `--norc` skips the
startup file of an interactive bash. `bash` turns `expand_aliases` and
`histexpand` on in an interactive shell.

On a terminal the line editor (reedline) reads each line with an editing mode
in the style of Emacs, a history file (`HISTFILE`, by default `~/.bash_history`
for bash and `~/.sh_history` for sh, with `HISTSIZE` lines, 500 by default) and
completion on `Tab` for command names (builtins, functions, aliases, keywords
and the executables of `PATH`), variables after `$`, the words of the
specifications stored by `complete`, and file names. Without a terminal the
prompt is written to standard error and the line is read without the editor.

Before each prompt the shell reports the jobs that finished or stopped, runs
`PROMPT_COMMAND` and the pending traps, and expands `PS1` (backslash escapes
`\u \h \H \w \W \s \v \V \$ \! \# \j \l \t \T \@ \A \d \D{format} \n \r \e \a \[ \]
\nnn \\`, then the parameter, command and arithmetic expansions when
`promptvars` is on). A line that is not finished (an open quote, a compound
command or a here-document, or a final backslash) is continued after `PS2`.
`Ctrl-C` abandons the line with status 130, `Ctrl-D` on an empty line ends the
shell after printing `exit` (`logout` in a login shell) unless `ignoreeof` is
on. With `histexpand` on, `!!`, `!$`, `!^`, `!*`, `!n`, `!-n`, `!prefix` and
`^old^new` refer to the lines typed in the session; the expanded line is
printed before it runs.

<a id="4-process-model"></a>

## 4. Process model

External programs are started with `fork` and `execve` on Unix after the
redirections of the command have been set up in the child. The search of the
program follows `PATH` with the hash table; a file without the `#!` line and
rejected by `execve` with `ENOEXEC` is run by this interpreter in a subshell
with the dialect of the caller. A subshell `( ... )`, a command substitution,
a pipeline element, a process substitution and an asynchronous command run in
a forked copy of the interpreter. Builtins run in the process of the shell
unless they are a pipeline element. In a subshell, in a pipeline element, in an
asynchronous command and in the body of a function `break` and `continue` find
no loop of the caller and write ``only meaningful in a `for', `while', or `until' loop``;
a command substitution and a process substitution keep the loops of the
shell, so `break` and `continue` end their commands without a message.

Strings are Unicode text (UTF-8). A byte that is not part of a valid UTF-8
sequence counts as one character and keeps its value: a script, a word, a
variable, a file name, the input of `read` and `mapfile`, the output of a
command substitution, the environment and the arguments of external programs
leave the interpreter with the bytes with which they entered it. `printf %q`,
`${name@Q}` and `declare -p` write such a byte as an octal escape in `$'...'`.

The interpreter runs on Unix systems. On Windows the crate provides the parser
and `parse`; `execute`, `execute_in_process` and `run` report that the
interpreter needs a Unix system and return the status 1, and `nurt -c` keeps
translating lines with `nurt-correct`. The interpreters of `.bat`, `.cmd` and
`.ps1` files are separate packages of the release.

<a id="5-conformance"></a>

## 5. Conformance

Conformance is measured with the spec tests of the project Oils
(`oils-for-unix/oils`, directory `spec`, licensed under Apache-2.0) and with
the own cases of the crate. The runner of each case executes the case with the
reference shell on the machine (`bash` for `Bash`, `dash` for `Sh`) and with
`nurt` as the same dialect, and compares standard output, standard error and
the exit status. The result is the percentage of passing cases per dialect and
per group, written to the report file of the runner (`--report`; the repository does not keep a report). The Oils sources are not
copied into the repository: `tools/shcompat/fetch-oils.sh` downloads a pinned
revision and verifies its SHA-256 sum. The case counts and the percentage of
the last run are stated in the description of the pull request.

`tools/shcompat/spec_runner.py` is the runner. It parses the spec files
(`####` cases, `## stdout:`, `## STDOUT:` blocks, `-json` forms, `## status:`
and the qualified lines `OK`, `BUG` and `N-I` per shell), feeds each case to the
standard input of the shell in a new directory, and applies the expectations by
the label of the shell: `bash` for `nurt bash`, `dash` for `nurt sh`. The helper
programs of `spec/bin` run with `python3`. A file counts for a shell only when
its `compare_shells` line names the label. The report states three rates for
each dialect: the cases that pass, the cases that pass among those that the
reference shell passes, and the cases whose output and status equal those of the
reference shell. `tools/shcompat/run-conformance.sh --nurt PATH` fetches the
revision, runs the spec tests, writes the report and runs the integration
scenarios of `tests/shcompat/integration`:

| Scenario | Check |
|---|---|
| `initramfs-tools.sh` | every script of initramfs-tools parses (`-n`); as root, `mkinitramfs` builds an image whose file list equals the list of the image built under dash |
| `dpkg-scripts.sh` | every `preinst`, `postinst`, `prerm`, `postrm` and `config` script in `/var/lib/dpkg/info` is accepted with `-n` exactly when the reference shell accepts it |
| `rustup-init.sh` | `rustup-init.sh --help` prints the same text and status as under dash |
| `configure.sh` | a `configure` script made by autoconf runs under `sh` and `bash` (also as `CONFIG_SHELL`), and the program that `make` builds from the result works |

The acceptance scenario of decisions D2 and D8 is the script
`tools/shcompat/debian-acceptance.sh`. On a disposable Debian 13 machine its
`install` phase builds the package `nurt-shell-accept` (it provides `bash` and
`dash`, conflicts with them and links `sh`, `bash`, `rbash` and `dash` to
`nurt`), so that apt removes the packages `bash` and `dash`; after a restart the
`verify` phase checks the links, the language, a login with `su` and `ssh`, apt
install, reinstall and remove, `systemctl restart`, a systemd unit and a cron
job that run `/bin/sh`, `make`, hooks of `git` in sh and bash,
`update-initramfs -u`, an interactive shell on a terminal and the four
integration scenarios; the `restore` phase installs `bash` and `dash` again.

The target is full agreement with `bash` for the constructs that the scripts
of the system, the maintainer scripts of `dpkg` and `rpm`, `initramfs-tools`,
`make`, `git` hooks, CI files and the installers `rustup-init.sh` and
`nvm install.sh` use.

<a id="6-differences-from-bash"></a>

## 6. Differences from bash

| Area | Behaviour |
|---|---|
| `bind`, `complete`, `compgen` | `compgen -W`, `-A`, `-f`, `-d`, `-c`, `-v`, `-b`, `-k`, `-u`, `-g`, `-j`, `-s`, `-a`, `-e`, `-S`, `-P` and `complete -p`, `-r`, `-F` store and report specifications; programmable completion in the interactive editor uses them |
| `enable -f`, loadable builtins | shared objects built for bash 5.3 are loaded on Linux and macOS; `enable -d` removes them; a build without a dynamic linker returns status 1 with `cannot open shared object` |
| restricted shell `rbash`, `-r` | the option sets `restricted_shell` and the restrictions of bash are enforced |
| translations by `$"..."` | the string is used unchanged (no message catalogues) |

<a id="7-log-and-undo"></a>

## 7. Log and undo

By default `nurt sh` and `nurt bash` record a script file or a command line
(`-c`) as one entry of the log, so that one `nurt undo` restores the files that
the script changed. The shell runs in the process that the caller started: its
standard descriptors, terminal, process group, signals and exit status are those
of the caller, and a shell that a signal ended gives the exit status 128 and the
number of the signal. The entry is kept by a recorder process, a hidden start of
the executable (`nurt shell-recorder`) in a process group of its own, that holds
one end of a connected socket; the interpreter holds the other end. A copy of
the interpreter that is forked does not use the socket.

The interpreter calls an observer of the host before every step that can change
a file, and goes on only after the recorder has answered:

| Step | What the recorder does |
|---|---|
| a redirection opens a file for writing (`>`, `>|`, `>>`, `<>`, `&>`) | keeps the previous content of the file, when the file lies outside the scanned directories or below a name that the scan leaves out; scans first when it did not scan yet |
| a program that is not in the list of programs that cannot write starts (`echo`, `cat`, `grep`, `wc`, `head`, `tail`, `test` and the like are in it) | scans first when it did not scan yet; for `rm`, `rmdir`, `unlink`, `touch`, `mkdir`, `chmod`, `chown`, `chgrp`, `truncate`, `shred`, `tee`, `mv`, `ln`, `install`, `patch`, `cp` (its last operand), `sed -i` and `perl -i` (the files) and `dd` (`of=`) keeps the previous content of the files they name that lie outside the scanned directories or below a name that the scan leaves out |
| a copy of the interpreter is forked (a subshell, a pipeline element, a command or process substitution, an asynchronous list) | scans first when it did not scan yet, and keeps the working directory when it lies outside the scanned directories |
| a process becomes a program in place (`exec`) | the same as for a program; the entry is closed when that process ends |

The scan is made once, before the first step that needs it. It covers the
working directory and the directories of the variable `NURT_SHELL_WATCH`
(joined as `PATH` is; absolute directories that exist), with the bounds of the
automatic detection of `run`: a directory of more than 200 000 entries, or a
scan of more than 3 s, skips the scan, narrows the record to the files that the
script names, and says so in one line on the standard error. A script that
starts only programs that cannot write scans nothing and starts no recorder.
When the script ends, the interpreter waits up to `NURT_SHELL_SETTLE_MS`
(default `2000`) for children that it left in the background before it asks the
recorder to close the entry.

The record is off when the variable `NURT_SHELL_TRASH` is `off` or the key
`run.shell_undo` is `false`. The shell runs without a record when it is
interactive (`-i`, `-s`, or no script and no `-c`), prints its version or help,
when a run of Nurt or a recorded script already watches the working directory
(`NURT_RUN_WATCH`) and when an argument is not Unicode. A link `sh`, `bash`,
`dash` or `ash` to the executable is recorded as `nurt bash` is. The shell of the
system is the exception: when `/bin/sh` or `/bin/bash` itself is the executable,
every command line of every program goes through it, so a shell that was not
started as `nurt` is then recorded only with `NURT_SHELL_TRASH=on`. The programs
that a recorded script starts receive `NURT_RUN_WATCH` with the scanned
directories, so that an interpreter of Nurt among them adds no entry of its own. A recorder that cannot
start, or ends, never stops the script: the script runs on, and one line on the
standard error says that `nurt undo` does not restore all of its changes. A
script that the shell ended with a signal, or that `exec` replaced, is closed
when its process is gone.

Every interpreter that is started through `nurt` (`nurt bash`, `nurt sh`,
`nurt cmd`, `nurt pwsh`, `nurt node`, `nurt npm`, `nurt npx`) notes its command
line and its start in the facts of the session. When the script leaves no entry
in the log, because it changed nothing or because its changes were not recorded,
`nurt undo` without a number fails with `E_LOG_NOOP` and names the earlier
operation by its number instead of undoing it.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
