<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/cli/nurt.md -->
<!-- Responsibility:   Reference of the `nurt` executable: invocation, interactive session and the protocol servers that it hosts. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# nurt

The `nurt` executable runs programs of the language, offers an interactive session and hosts the protocol servers.

## Invocation

```
nurt [OPTIONS] <program>
nurt <subcommand> [arguments]
nurt <subcommand> -h | --help
nurt -V | --version | -h | --help
nurt -c <program> [name: value ...]
nurt [-l | --login] [-i]
nurt - | nurt <file.nurt> [name: value | flag ...]
```

The first argument selects a subcommand only when it equals the name of a subcommand exactly. Any other first argument starts a program of the language, and all arguments are joined with single spaces into the program text. `nurt exec` is always unambiguous. Names are case-sensitive; an argument in quotes or with surrounding white space is a program.

Without arguments the executable starts the interactive session.

A first argument that is `-c`, `-l`, `--login`, `-i`, `--posix`, `-`, or a group of the letters `l`, `i` and `c` after one dash (`-lc`), calls the executable as a shell; see [Shell entry](#shell-entry). A first argument that is an existing file with the extension `.nurt` runs the file with the remaining arguments as its parameters, as `nurt run`, so that an executable file that starts with `#!/usr/bin/env nurt` runs when the kernel starts it.

The executable is also the compatibility interpreter of `sh`, `bash`, `cmd`, `pwsh`, `node`, `npm` and `npx`; see [Compatibility interpreters](#compatibility-interpreters). When it starts under one of those names, or with `NURT_PERSONALITY` set to one of them, it runs that interpreter instead of the language. The names `sh`, `dash`, `ash` and `bash` run the interpreter when the build links it (feature `sh`); a build without it answers them with the shell entry above.

The shell removes the quotes of its own before it starts the program, so a text of the language needs quotes that reach the program. In PowerShell write `nurt find '"C:/logs"'`. Windows PowerShell 5.1 also drops the inner quotes of an argument of a program; there write them escaped, `nurt find '\"C:/logs\"'`, or put the program in a file and run it with `nurt run` or `nurt script`. The texts of the language take `/` as the separator of paths on every system, without escapes.

| Option | Type | Default | Meaning |
|---|---|---|---|
| `-V` | flag | | Print `nurt <version>`. |
| `--version` | flag | | Print the version with the build data, the copyright and the license. |
| `-h`, `--help` | flag | | Print the usage. As the first argument after the name of a subcommand it prints the usage of that subcommand and ends with exit code 0, without running it. |

The options of a program (`--variant`, `--preview`, `--approve`, `--trace`, `--answer`, `--json`, `--format`, `--limit`, `--cursor`, `--verbosity`, `--privilege`, `--as-user`) are accepted before the first word of a program, so `nurt --preview remove ...` equals `nurt exec --preview remove ...`. Words after the first word of a program belong to the program. The language has no options with a dash, so an option written after the program, as in `nurt 'evaluate 1' --format=json`, is refused as a part of the program; the command line then names the option on the standard error output and says that it stands before the program.

## Output and colour

The result is written to the standard output in the requested format. Errors of the command line are written to the standard error output. A language error of `check`, `fmt`, `ast` and `schema` is written to the standard error output as text, except with an explicit `--format json` or `--json`: then it is a JSON document on the standard output (`{"error": {...}}`, and `{"diagnostics": [], "error": {...}}` for `check`, as in `docs/reference/c-abi.md`), the standard error output stays empty and the exit code is the one the error has in the text form. Errors that are not language errors, such as an invalid option or an unreadable file, are always written to the standard error output as text. Colours follow `output.color` (`NURT_COLOR`): with `auto`, only a terminal is coloured and the variable `NO_COLOR` disables colours. The banner of an interactive session is written only to an interactive terminal.

## Compatibility interpreters

After the installation of Nurt the programs `pwsh`, `cmd` and `node`, and on Linux and macOS also `bash` and `sh`, can be removed from the machine: Nurt runs the scripts and the commands written for them. The Windows build has no interpreter of `sh` and `bash`. One executable holds every interpreter; the interpreter is the personality of the process. The personality is chosen in this order:

1. The first argument, when the process starts as `nurt` and the argument equals `sh`, `bash`, `cmd`, `pwsh`, `node`, `npm` or `npx` exactly: `nurt bash -c "echo hi"` equals `bash -c "echo hi"`.
2. The variable `NURT_PERSONALITY`, when its value equals one of `nurt`, `sh`, `bash`, `cmd`, `pwsh`, `node`, `npm` or `npx`. An empty or unknown value is ignored. The variable wins over the name of the file; Nurt removes it from its own environment, so the programs that an interpreter starts do not inherit it.
3. The file name of argv[0] without the directory and the extension, in lower case: `sh`, `dash` and `ash` select `sh`; `bash` selects `bash`; `cmd` selects `cmd`; `pwsh`, `powershell` and `pwsh-preview` select `pwsh`; `node` and `nodejs` select `node`; `npm` and `npx` select themselves. Every other name, `nurt` included, selects the language. On Windows the name is compared with `\` and `/` as separators and without case, so `C:\Windows\System32\CMD.EXE` selects `cmd`.

The exit code of the process is the exit code of the interpreter (`ERRORLEVEL`, `$LASTEXITCODE`, `process.exitCode`, `$?`), without a mapping to the codes of Nurt. On Windows the interpreter also receives the raw command line of the process (`GetCommandLineW` without the program name), so `cmd` and `pwsh` see the quotes as the caller wrote them.

The installers register the names. The Linux and macOS archives hold the links `sh`, `bash`, `pwsh`, `node`, `npm` and `npx` to `nurt`; the Windows installer, with its option "Use nurt in place of cmd, PowerShell and Node.js" (off by default), creates the files `cmd.exe`, `pwsh.exe`, `powershell.exe`, `node.exe`, `npm.exe` and `npx.exe` in the directory of Nurt (hard links, or copies when the directory is on another volume), puts the directory at the start of the `PATH` of the machine and sets `ComSpec`. See [Installation](../site/installation.md).

`run` falls back to the same interpreters (for `bash`, `sh`, `dash` and `ash` only when `run.denied_shells` does not name them; by default it does): `run ["bash", "-c", "echo hi"]` starts the program `bash` of `PATH`, and when `PATH` has none, the Nurt executable with `NURT_PERSONALITY=bash`. The same holds for `sh`, `cmd`, `pwsh`, `powershell` (the interpreter `pwsh`), `node`, `npm` and `npx`. With `NURT_PREFER_INTERNAL=1` in the environment of the program the order is reversed: the interpreter of Nurt is started even when `PATH` has the program. A name with a directory (`./sh`, `/usr/bin/bash`) always starts that file. The reference of `run` has the details.

Windows also has the hidden entry `nurt cmd-ifeo <image> [arguments]`: the debugger value of the installer option "Replace cmd.exe everywhere" makes Windows start it in place of `cmd.exe`; it runs the interpreter `cmd` with `[arguments]`, without the path of the image.

## Build features

The subcommands `mcp`, `lsp`, `migrate`, `service` and `trash` and the compatibility interpreters are implemented by optional components. Each component is linked by a Cargo feature of the `nurt-cli` crate; the default build links all of them (the default features of `nurt-cli`); a build with `--no-default-features` links none. A subcommand whose component is not part of the build writes `nurt: <subcommand> is not available in this build` to the standard error output and ends with exit code 3. `nurt doctor` lists these subcommands with the feature each one needs.

| Feature | Links | Subcommand |
|---|---|---|
| `mcp` | `nurt-mcp` | `mcp --stdio` |
| `mcp-http` | `nurt-mcp` with the HTTP transport | `mcp --http` |
| `lsp` | `nurt-langserver` | `lsp` |
| `migrate` | `nurt-migrate` | `migrate` |
| `service` | `nurt-service` | `service` |
| `trash` | `nurt-trash` | `trash salvage` |
| `sh` | `nurt-shcompat` | `sh`, `bash` |
| `cmd` | `nurt-cmd` | `cmd` |
| `pwsh` | `nurt-ps` | `pwsh` |
| `node` | `nurt-nodehost`, `nurt-npm` | `node`, `npm`, `npx` |
| `stub` | `nurt-ffi` with recorded answers | `serve` (testing only) |
| `native` | the loading of native extension libraries, off by default | none; the commands of the extensions installed with `ext.native = true` |

## Shell entry

Other programs (`login`, `su -`, `sshd`, `make`, `npm`, the hooks of `git`, editors) call the shell of an account with `-c`, `-l` and similar options. `nurt` accepts them.

| Call | Meaning |
|---|---|
| `nurt -c <program> [name: value ...]` | Runs one program and ends. Relative paths are resolved against the directory of the process (the call parameter `base`). The arguments after the program are the values of the `params` of the program. |
| `nurt -l`, `nurt --login` | A login shell. On a terminal the session reads `profile.nurt` of the system and of the account before the startup files. |
| `nurt -i` | An interactive session, also when the input is not a terminal. |
| `nurt -` | Reads the program from the standard input and runs it as `nurt script -` does. Without a terminal and without arguments the executable does the same. |
| `nurt --posix` | Marks the executable as the stand-in for the shell of the system: a file that is not a program of the language is shell text. |

The options can be grouped (`-lc`). The name under which the executable is started also selects the mode: a name that starts with `-` (`-nurt`, the name that `login`, `su -` and `sshd` give to the shell of an account) adds `--login`, and the name `sh`, `bash`, `dash` or `ash` adds `--posix`. This is an exception to the rule that the language has no options with a dash: the shell options are accepted only as the first arguments.

`-c` runs the line in this order. A protocol command (`git-upload-pack`, `git-receive-pack`, `git-upload-archive`, `scp -t`, `scp -f`, `rsync --server`, `sftp-server`) starts its program with the standard streams of the shell. A line that the engine accepts, a program of the language or text in bash notation that the correction translates, is run and reported. A simple command that the engine does not know starts its program without a shell with the standard streams. Other shell text, which has no translation, runs with the interpreter of bash in the same program, as `nurt bash -c`, and its exit status is the one of the line; the words after the line are `$0`, `$1` and so on. A program of the language with a mistake keeps its own error and never goes to that interpreter. No step starts `/bin/sh`. The guide `login-shell` describes the setup of an account, the files of the profile, the packages that list `nurt` in `/etc/shells`, the return to bash and the scenarios of the acceptance check.

Exit code: the code of the program that ran; for a program of the language see `exit-codes.md`.

`cd`, `export`, `unset`, `alias`, `unalias` and `source` change the state of a session. With a session name (`session.id`, the variable `NURT_SESSION`) the changes are kept between the calls of `-c`: the base directory, the variables, the aliases and the functions are written to a file of the account in the state directory (`shell-sessions/<name>.json`, readable by the account only) and read by the next call, which resolves its relative paths against the directory that `cd` set and starts the programs that it starts without the engine in that directory with those variables. A session that has not been used for `session.ttl` (24 hours) is forgotten. Without a session name a call ends with the note `the change lasts only for this call`.

Example:

```
nurt -c 'cd /srv/app && ls'
nurt -lc 'list "/etc" depth: 1'
ssh ann@host 'git-upload-pack /srv/repo.git'
```

## `exec`

Runs a program given as arguments.

Syntax:

```
nurt exec [--variant a|b|c] [--preview] [--approve] [--trace] [--answer] [--json | --format F] [--limit N]
          [--cursor C] [--verbosity V] [--privilege P] [--as-user NAME] <program>
```

| Parameter | Type | Default | Meaning |
|---|---|---|---|
| `--variant` | `a`, `b`, `c` | configured variant | Notation of the program text. |
| `--preview` | flag | off | Compute the effect without applying it. |
| `--approve` | flag | off | Approve a critical command or a run with elevated rights; without it the plan is returned and the error is `E_APPROVAL_REQUIRED`. Sets the call option `approve: true`; the command `erase` is a critical command and needs it. |
| `--trace` | flag | off | Write the trace of the execution into the result: a line for every statement, branch and iteration, with the line of the program (`spec/report.md`, section 2.3). Sets the call option `trace: true`; the equivalent of `set -x` and `Set-PSDebug -Trace 1`. |
| `--answer` | flag | off | Put a short answer in sentences, with the program that was run, at the beginning of the text of the result (at most 300 characters). Sets the call option `answer: true`; a program given as a sentence in natural language gets the answer without this option. |
| `--json` | flag | off | Same as `--format json`. |
| `--format` | `text`, `json`, `markdown`, `compact` | `text` | Format of the result. |
| `--limit` | integer 1 to 5000 | 50 | Records per page. |
| `--cursor` | text | none | Read a further page of an earlier result; no program is given. |
| `--verbosity` | `quiet`, `normal`, `detailed` | `normal` | Level of detail. `verbose` is accepted as `detailed`. |
| `--privilege` | `account`, `elevated`, `auto` | `privilege.default` | Rights of the operation. |
| `--as-user` | account name | none | Account that runs the operation (Linux and macOS). |

Result: the rendered result of the program; with `--json` the response document. Exit code: see `exit-codes.md`.

Errors: a language error is part of the result and sets the exit code; an invalid option is a usage error (2).

Example:

```
nurt exec --preview remove "/tmp/build/old.log"
```

## Program files: `nurt run`

Runs a program file with the values of its parameters. The file is one program: several statements, `when`, loops, `steps` and functions are allowed; several pipelines that change are written with `steps`. A first line starting with `#!` is ignored.

```text
nurt run <file> [name: value | flag ...] [--variant a|b|c] [--preview] [--approve] [--trace] [--answer] [--json | --format F] [--limit N] [--verbosity V] [--privilege P] [--as-user NAME]
nurt run <file> --help
```

The file declares its parameters with `params { … }` as its first statement. `name: value` gives a value (two arguments, or `name:value` in one); a name alone is a flag of type `bool` and means `true`, and `name: false` is `false`. The command line passes every value as text and the declared type reads it (`7` for `int`, `10mb` for `size`, `/srv/app` for `path`). Before anything runs the engine checks that every required parameter has a value (`E_MISSING_PARAM`), that every name is declared (`E_UNKNOWN_PARAM`, with the nearest name) and that every value fits its type (`E_TYPE`); the error lists the declaration. A file without `params` takes no values.

The options stand before `run`, before the file or after it: `nurt --approve run f.nurt`, `nurt run --approve f.nurt` and `nurt run f.nurt --approve` are the same call. The word after `name:` is always the value of that parameter, and the words after `--` are never options.

`nurt run <file> --help` prints the declaration with the types and the defaults and the usage line:

```text
$ nurt run cleanup.nurt --help
Usage: nurt run cleanup.nurt dir: <path> [days: <int>] [dry: <bool>]

Parameters of cleanup.nurt:
  dir: path
  days: int = 30
  dry: bool = false
```

Exit codes are those of `exec`. `nurt run` followed by a name that ends with `.nurt` runs the file; any other `nurt run …` is the program of the command `run`.

Examples:

```text
nurt run cleanup.nurt dir: /srv/app days: 7 dry
nurt run cleanup.nurt dir: /srv/app --preview
```

## `script`

Runs a script file. Each pipeline of the file is its own operation. A first line starting with `#!` is ignored, so a file can start with `#!/usr/bin/env nurt`.

Syntax:

```
nurt script <file | -> [--preview] [--approve] [--trace] [--answer] [--json | --format F] [--limit N] [--verbosity V] [--privilege P] [--as-user NAME]
```

The file `-` is the standard input. The options are those of `exec`.

Errors: an unreadable file ends with exit code 1.

Example:

```
nurt script clean.nurt --preview
```

## `test`

Runs the tests of Nurt scripts and reports them: the counterpart of `node --test`, Pester and bats. Every function `define test_NAME() { … }` without parameters in a file is a test. A file without such a function is one test that passes when the program ends without an error.

Syntax:

```
nurt test [--filter TEXT] [--timeout T] [--bail] [--list] [--json | --format F] [--verbosity V] [PATH...]
```

| Option | Type | Default | Meaning |
|---|---|---|---|
| `PATH` | file or directory | `.` | A file is taken as it is. A directory is searched at any depth for files named `*.test.nurt`, in the order of their names; directories that start with `.` and the directories `node_modules` and `target` are skipped. |
| `--filter` | text | none | Run only the tests whose name `FILE::test_NAME` contains the text. |
| `--timeout` | duration | `120s` | Time limit of one test, as the call option `timeout`. |
| `--bail` | flag | off | Stop after the first failed test. |
| `--list` | flag | off | List the names of the tests and run none. |
| `--json`, `--format` | | `text` | `json` writes one document with the counts and every test. |
| `--verbosity` | `quiet`, `normal`, `detailed` | `normal` | `detailed` lists the tests that passed too. |

A test runs as the program of its file followed by the call of the function, the way `nurt run` runs a file, so a body that changes more than one thing is a `steps` block. Each test has a test directory: a fresh directory is the call option `base`, so a relative path of the test leads into it; the session of the test is undone with `undo session: true` and the directory is removed when the test ends, whether it passed or not. The assertions are the stages `assert` and `verify`: a test fails with the error of the first one that does not hold, and the report gives its code and message.

Result: the text lists each failed test with its error and ends with the line `tests: P passed, F failed (N total, T ms)`; the format `json` has `passed`, `failed`, `total`, `elapsed_ms` and `tests`, a list of `name`, `status` (`passed` or `failed`), `elapsed_ms` and, for a failed test, `error`.

Exit codes: 0 when every test passed, 1 when a test failed or no test was found, 2 for an invalid option.

Example:

```
nurt test tests --filter rotate
```

## `repl`

Starts an interactive session.

Syntax:

```
nurt repl
```

On a terminal the session offers a history kept in the state directory, completion of command names and parameters from the command catalog, highlighting and a banner: the mark of the product, a silver chevron and a gold chevron, drawn with half blocks (with 7-bit ASCII characters on a terminal without UTF-8), with the name, the canonical sentence, the version, a hint and the copyright line beside it. The banner stands three columns from the left edge, with one empty line above and below it. On a terminal too narrow for both, the text stands below the drawing, and on a terminal narrower than the drawing the banner is the text alone. The cursor is a blinking underscore while a line is typed. The banner, the prompt and the highlighting of the line use the colours of the product: silver and gold of the mark and the cyan of its blue. A terminal that reports 24-bit colour (`COLORTERM=truecolor`, Windows Terminal) shows exactly these colours, any other terminal the nearest colours of the 256-colour palette; `NO_COLOR` and `output.color` turn them off. Input that is not a terminal is read line by line without the banner. A line is a program, or one of these session words:

| Word | Meaning |
|---|---|
| `help [topic]` | Show the introduction or a topic. |
| `bg <program>` | Run a program in the background as a numbered job. |
| `bg [id]` | Let a stopped program on a terminal run without the terminal; the current job without `id`. |
| `jobs` | List the jobs: those started with `bg` and the programs on a terminal, with their state (`running`, `stopped`, `done`). |
| `fg [id]` | Wait for a job and show its result; the newest job without `id`. A stopped program on a terminal gets the terminal back and continues; the newest stopped job is the current one. |
| `wait [id]` | Wait for a job, or for every job of the session without `id`, and show the results. |
| `kill [id]` | Cancel a job, or ask a program on a terminal to end; the newest job without `id`. |

A job is named by its number, with or without a leading `%`: `fg %1` is `fg 1`.
| `cd [directory]` | Make a directory the base directory of the session; without a directory, write the base directory. |
| `alias NAME = "text"`, `unalias NAME`, `alias` | Define, remove and list aliases of the first word of a stage. |
| `prompt "format"`, `prompt right "format"`, `prompt function`, `prompt default` | Set the left and the right prompt; the format uses `{dir}`, `{git}`, `{code}`, `{time}`, `{user}`, `{host}` and colours. |
| `edit_mode emacs\|vi`, `bind "key" action` | Choose the edit mode and bind keys. |
| `source "file"` | Run the statements of a file; a file that is not `.nurt`, such as `~/.bashrc`, is translated. |
| `shell_history [count]`, `fc ...` | List the lines of the session; edit, list and repeat them. |
| `complete ...` | Declare, import and list the completion of the arguments of other programs. |
| `exit`, `quit` | End the session. |

An interactive session reads `init.nurt` of the system and of the account before the first prompt, expands the references `!!`, `!$`, `!n`, `!prefix` and `^old^new` to earlier lines, and edits a statement of many lines as one. A line in the notation of bash or PowerShell that configures the shell (`alias ll='ls -l'`, `PS1=...`, `set -o vi`, `Set-Alias`) is translated into these words and the translation is written. The guide `interactive-shell` describes the startup file, the prompt, the key bindings, the history and the completion.

On a terminal the session has a base directory: the directory from which the program was started. The prompt shows it, `nurt /srv/app>`, and every program typed in the session runs with it as the call parameter `base`, so a relative path such as `list "."` or `read "src/main.rs"` is resolved against it. The text of the response does not list these resolutions as corrections; its records name absolute paths. `cd` changes it; a relative directory is taken below the present one, and `.` and `..` are resolved. The base directory is a state of the session only: the language has no current directory, the trash records absolute paths, and a call outside a session (`nurt 'list "."'`, a script, the MCP server) still needs an absolute path or `base`. Input that is not a terminal has no base directory until `cd` gives one.

Ctrl-C while a program runs cancels it and returns to the prompt; the program reports `E_CANCELLED` and the session continues. Ctrl-C at the prompt discards the line; Ctrl-D ends the session. The exit code is that of the last program that ran.

A program that needs a terminal (an editor such as `vim`, a pager such as `less` or `man`, `top`, `ssh` without a command, `sudo` that asks for a password, `git commit` without a message, `git rebase -i`, `python` or `mysql` without a script) gets the terminal of the user, as described in `run`, without a parameter. While it runs, Ctrl-C and the other keys reach the program, not the session, and a change of the size of the window reaches it as well. Ctrl-Z stops the program and returns to the prompt, which reports `[1]+ Stopped  vim notes`; `jobs` lists it as `stopped`, `fg` gives it the terminal and continues it, and `bg` continues it without the terminal. The terminal returns to the state it had before the program, also after a full-screen program was stopped. On Windows the session suspends the processes of the program on Ctrl-Z, which has the same effect. A program started with `bg <program>` has no terminal.

Example:

```
printf 'find "/srv"\nexit\n' | nurt repl
```

## `check`

Parses, corrects and binds a program and reports what it would touch, without running it.

Syntax:

```
nurt check <file | -e program> [--variant a|b|c] [--json | --format F]
```

| Parameter | Type | Default | Meaning |
|---|---|---|---|
| `file` | path or `-` | none | Program file; `-` is the standard input. |
| `-e` | text | none | Program text given on the command line. |

Result: `ok`, the number of corrections and the summary of the check; with `--json`, the check document. Errors: a language error is written to the standard error output; with `--json` or `--format json` it is the document `{"diagnostics": [], "error": {...}}` on the standard output, with the same exit code. The check reports the errors of the program that the run would report at the binding of its stages, among them `E_INVALID_VALUE` and `E_TYPE` for a literal compared with a field of a known type (`filter size > "abc"`), at the position of the literal.

Example:

```
nurt check -e 'remove "/tmp/build/old.log"'
```

## `fmt`

Prints a program in canonical form.

Syntax:

```
nurt fmt <file | -> [--variant a|b|c] [--json | --format F]
```

Result: the program text in the given variant, by default the configured variant. Errors: a language error is written as described in "Output and colour"; the successful result is the program text in every format. Comments are kept: a comment on a line of its own stays before the statement or stage that follows it, and a comment at the end of a line stays at the end of the line of the stage that ended there; blank lines are removed.

Example:

```
nurt fmt clean.nurt --variant b
```

## `ast`

Converts a syntax tree between notations.

Syntax:

```
nurt ast [--from a|b|c|json] [--to json|cbor|a|b|c] [--json | --format F] <input | ->
```

| Parameter | Type | Default | Meaning |
|---|---|---|---|
| `--from` | `a`, `b`, `c`, `json` | `json` | Notation of the input. |
| `--to` | `json`, `cbor`, `a`, `b`, `c` | `json` | Notation of the output. |
| `--json`, `--format` | flag, `text`, `json`, `markdown`, `compact` | `text` | With `json`, a language error is a JSON document. |
| `input` | text or `-` | none | The input itself (program text or JSON tree), not a file path; `-` is the standard input. |

Unlike `check`, `fmt` and `run`, which read a file, `ast` takes the text of the program as its argument. A file is converted with the standard input: `nurt ast --from a - < clean.nurt`.

Result: the tree in the requested notation; `cbor` is binary. The format only selects the form of a language error, as described in "Output and colour"; the notation of a successful result is selected by `--to`.

Example:

```
nurt ast --from a --to json 'find "/srv"'
```

## `schema`

Prints a published JSON Schema, or the definition of the `nurt` tool for an AI platform.

Syntax:

```
nurt schema ast|bound|report|request|config|tool [--json | --format json|text]
nurt schema tool [--format <format>] [--language en|pl] [--groups core|all|<group>,<group>...]
```

`nurt schema tool` without options prints the published schema `nurt-tool/1`, the schema of the neutral definition. With at least one option other than `--json`, `--format json` or `--format text` it prints the definition of the tool, rendered from the description texts and the revision of the command catalog of the installed engine: `--format` selects the platform (`anthropic`, `openai`, `openai-strict`, `openai-responses`, `openai-responses-strict`, `gemini`, `mcp` or `json-schema`; default `json-schema`), `--language` the language of the description (default `en`) and `--groups` the command groups described besides the core group (default `core`). The formats, the arguments of the tool and the rules per platform are in [Tool definition](../integrators/tool-definition.md).

Errors: an unknown name, format, language or group is `E_UNKNOWN_VALUE` with the known values; an unknown option or a missing value is a usage error. With `--json` or `--format json` an unknown name is written as a JSON document on the standard output, as described in "Output and colour".

Examples:

```
nurt schema report
nurt schema tool --format anthropic
```

## `catalog`

Describes the command catalog, a group or a command.

Syntax:

```
nurt catalog [command | group]
```

Without an argument the command prints the summary of the catalog.

Example:

```
nurt catalog remove
```

## `help`

Shows the built-in help.

Syntax:

```
nurt help [topic]
```

Without a topic the command prints an introduction; the first line names the product and its version. A topic is a command, a group or `core`.

Example:

```
nurt help remove
```

## `history`

Lists recorded operations. The command is a shortcut for the program `history` with the given arguments.

Syntax:

```
nurt history [arguments of the history command]
```

The options of `exec` are accepted before the arguments.

Example:

```
nurt history limit: 5
```

## `undo`

Undoes recorded operations. The command is a shortcut for the program `undo` with the given arguments.

Syntax:

```
nurt undo [arguments of the undo command]
```

Example:

```
nurt undo
```

## `redo`

Redoes undone operations. The command is a shortcut for the program `redo` with the given arguments.

Syntax:

```
nurt redo [arguments of the redo command]
```

Example:

```
nurt redo
```

## `serve`

Serves the request protocol to a client process.

Syntax:

```
nurt serve --stdio | --socket <path> [--framing ndjson|content-length] [--stub <directory>]
```

| Parameter | Type | Default | Meaning |
|---|---|---|---|
| `--stdio` | flag | none | Serves one client on the standard input and output. |
| `--socket <path>` | path | none | Serves any number of clients of the account on a Unix domain socket at `<path>`, on Windows on the named pipe `\\.\pipe\<name>`. |
| `--framing` | `ndjson` or `content-length` | `ndjson` | Framing of the messages. |
| `--stub <directory>` | path | none | Answers requests from recorded cases instead of the engine. Needs the `stub` feature; without it the command ends with exit code 3. |

Exactly one attachment is required. Nothing is written to the standard output except protocol messages, and no banner is printed. The exit code is 0 after `shutdown` or at the end of the input and 1 when the input cannot be read or the output cannot be written. Invalid arguments end with exit code 2.

With `--socket` every connection has its own session, as a process started with `--stdio` has, and the end of one connection does not end the others. Only the account that started the server can connect: the socket has mode 0600, and the pipe admits the account and `SYSTEM` and refuses clients of other computers. A socket file that no process serves is replaced; a path that another process serves, or that is another file, ends the command with exit code 1. The server runs until `SIGTERM`, `SIGINT` or `SIGHUP`, then closes the connections, removes the socket and ends with exit code 0; on Windows the pipe ends with the process.

Examples:

```
nurt serve --stdio
nurt serve --socket /run/user/1000/nurt.sock
nurt serve --socket \\.\pipe\nurt-editor
```

## `mcp`

Serves the tool interface of the Model Context Protocol.

Syntax:

```
nurt mcp [--stdio | --http <address>]
```

Without the component in the build the command ends with exit code 3.

Example:

```
nurt mcp --stdio
```

## `lsp`

Serves the language protocol for `.nurt` files.

Syntax:

```
nurt lsp
```

Without the component in the build the command ends with exit code 3.

Example:

```
nurt lsp
```

## `migrate`

Translates a shell script to a Nurt script.

Syntax:

```
nurt migrate <file.sh | file.ps1 | file.bat | file.cmd> [--base DIR] [--language bash|powershell|cmd]
```

The language of the script comes from the extension (`.sh` and `.bash` are bash, `.ps1` is PowerShell, `.bat` and `.cmd` are `cmd`) or from the `#!` line, or from `--language`.

A batch file is divided into statements with the reader and the parser of `nurt-cmd`, the batch-file parser of Nurt; `nurt migrate` has no second parser of batch files. `rem` and `::` lines become comments of the program; labels, `goto`, `exit`, `if`, `for` and blocks in parentheses have no equivalent and are reported as statements without a translation. The rules of the statements have the identifiers `C01` and up:

| Rule | Statement | Program |
|---|---|---|
| `C01` | `echo text` | `evaluate "text"` |
| `C02` | `echo on`, `echo off`, `setlocal`, `endlocal` | no program |
| `C03` | `cls`, `title`, `color`, `prompt`, `chcp` | no program, with an assumption |
| `C04` | `mkdir`, `md` | `create <paths> type: directory` |
| `C05` | `rmdir`, `rd` | `remove <paths> on_missing: error`; without `/s` with the assumption that the directory is empty |
| `C06` | `copy` | `copy "a" to: "b" preserve: false`, or `into:` for a destination that ends with `\` |
| `C07` | `move` | `move "a" to: "b"`, or `into:` |
| `C08` | `del`, `erase` | `remove <paths>` |
| `C09` | `ren`, `rename` | `move "a" to: "<directory of a>/<new name>"` |
| `C10` | `type` | `read <paths>` |
| `C11` | `echo text > file`, `echo text >> file` | `write "file" "text\n" mode: overwrite` or `mode: append` |
| `C12` | `dir` | `list "path"`, or a `find` with `glob:` for a wildcard |

A path is written with `/` in the program. A wildcard in the last part of a source path becomes a `find` with `glob:` that is piped into `copy`, `move` or `remove`. `&&` joins two statements; `&` joins them with the assumption that the script stops on the first error; `||` and `|` have no translation. A redirection that only discards output (`>nul`, `2>&1`) is left out with an assumption. A variable or a parameter of the batch file (`%x%`, `%1`, `!x!`) and every command without a rule are reported as `E_UNCORRECTABLE` with the reason.

A program has no current directory, so its paths are absolute. `--base DIR` names the directory in which the script runs: the relative paths of the script are joined to it. Without the option a relative path is reported as `E_PATH_RELATIVE`, and a command that changes the directory (`cd`, `pushd`, `Set-Location`) with a literal directory makes the report propose that directory as the value of `--base`.

A statement without a translation stays in the program as a comment with its error code, its problem and its fix. The header of the program and the field `untranslated` of the report name the places of these statements (`line 7`, `lines 7, 12`). `nurt migrate` never proposes a shell (`bash`, `pwsh`) as the way to run what it could not translate.

A bash command whose meaning is known only while the script runs (an `eval` of a text that the script builds, a `source` of a file that it names then, `getopts`, a `read` of a terminal, `${!name}`, a background command with redirections) is translated with a fragment: that command alone is run by the built-in interpreter of Nurt (`run ["nurt", "bash", "-c", ...]`, never the shell of the system, so `run.denied_shells` and the log of the changes apply to it). The fragment receives the variables that its text names (every variable for an `eval` or a `source`, up to 256), the functions that it can call, the arguments, the options of the shell and the directory of the program, and what it changes of them comes back to the program. The report gives such a statement the status `interpreted`, lists each fragment (`fragments` of the item, the lines `# interpreted:` of the program) and counts them in the summary (`interpreted`, `fragments`). An `interpreted` statement has a program, so it is not an untranslated one. A function without a form of Nurt stays a text of the shell, and each call of it is a fragment. A statement that changes the shell for those after it (`ulimit`, a `trap` in a function, an associative array, `kill $!`) starts the last fragment, which holds the rest of the script; the report marks each of its statements as `interpreted`. A whole script is never passed to the interpreter. An `eval` of a text that the script gives to a variable once is translated in place, and so is a `source` of a file that exists when the script is translated.

Without the component in the build the command ends with exit code 3.

Example:

```
nurt migrate deploy.sh --base /srv/app
```

## `service`

Manages the background service.

Syntax:

```
nurt service install | uninstall | status | run
nurt service install --elevation [--account <name>]... | uninstall --elevation
```

Without the component in the build the command ends with exit code 3.

Example:

```
nurt service status
```

## `trash`

Maintains the trash.

Syntax:

```
nurt trash salvage <volume>
```

`salvage` repairs entries marked corrupt on a volume. Without the component in the build the command ends with exit code 3.

Example:

```
nurt trash salvage /
```

## `ext`

Manages extensions: the installation of a directory, an archive, an address, a Git repository or a registry entry, the update of the packages of the lock file, removal, listing and the keys that may sign extensions. The forms, the lock file `.nurt.ext.lock` and the verification of packages are described in [Extensions](../reference/extensions.md).

Syntax:

```
nurt ext install [SOURCE] [--replace] [--sha256 HEX] [--signature FILE] [--registry URL] [--no-lock]
nurt ext update [NAME] [--registry URL]
nurt ext remove NAME [--no-lock]
nurt ext list [--format text|json]
nurt ext trust KEY | FILE | --list
```

| Operation | Result |
|---|---|
| `install SOURCE` | Fetches, verifies and installs the package and records it in `.nurt.ext.lock` of the current directory. |
| `install` | Installs the packages of the lock file; each archive must have the digest that the lock file names. |
| `update [NAME]` | Installs the newer versions that the requirements of the registry packages of the lock file allow. |
| `remove NAME` | Removes the extension and its entry in the lock file. |
| `list` | One line per extension: name, version, interface version and commands. |
| `trust` | Adds a public key, given as text or as a file of keys, to `trusted-keys`, or lists the keys with their fingerprints. |

The registry is `--registry URL` or the environment variable `NURT_EXT_REGISTRY`. Exit codes are those of `exec`.

Example:

```
nurt ext install acme@^1.2 --registry https://example.org/ext
```

## `sh`

Runs the POSIX `sh` interpreter of Nurt. Every argument after the name belongs to the interpreter, including `-h` and `--help`.

Syntax:

```
nurt sh [arguments of sh]
```

Without the component in the build the command ends with exit code 3. The exit code is the exit code of the script. By default a script file or a `-c` line is one operation of the log: `nurt undo` restores the files that the script changed in the working directory, in the directories of `NURT_SHELL_WATCH` and in the files that the script names itself. The shell runs in the process that the caller started, with its terminal and signals. `NURT_SHELL_TRASH=off` or the key `run.shell_undo = false` runs the shell without the log.

Example:

```
nurt sh -c "test -d /tmp && echo yes"
```

## `bash`

Runs the `bash` interpreter of Nurt. Every argument after the name belongs to the interpreter. It is linked by the same feature as `sh` and records the changes of a script in the same way.

Syntax:

```
nurt bash [arguments of bash]
```

Example:

```
nurt bash ./deploy.sh --dry-run
```

## `cmd`

Runs the `cmd.exe` interpreter of Nurt: command lines and files `.bat` and `.cmd`. Every argument after the name belongs to the interpreter.

Syntax:

```
nurt cmd [arguments of cmd]
```

Example:

```
nurt cmd /c build.cmd release
```

## `pwsh`

Runs the PowerShell interpreter of Nurt: commands and files `.ps1`. The name `powershell` selects the same interpreter when the executable starts under that name. Every argument after the name belongs to the interpreter.

Syntax:

```
nurt pwsh [arguments of pwsh]
```

Example:

```
nurt pwsh -NoProfile -Command "Get-ChildItem | Measure-Object"
```

## `node`

Runs the JavaScript interpreter of Nurt with the modules of Node.js. Every argument after the name belongs to the interpreter. On Linux and macOS a program is by default one operation of the log: `nurt undo` restores the files that it changed itself and those that a program changed for which it waited. `NURT_NODE_UNDO=off` or the key `run.shell_undo = false` runs it without the log.

Syntax:

```
nurt node [arguments of node]
```

Example:

```
nurt node -e "console.log(process.version)"
```

## `npm`

Runs the `npm` package manager of Nurt. Every argument after the name belongs to the program. It is linked by the same feature as `node`.

Syntax:

```
nurt npm [arguments of npm]
```

Example:

```
nurt npm run build
```

## `npx`

Runs the `npx` package runner of Nurt. Every argument after the name belongs to the program. It is linked by the same feature as `node`.

Syntax:

```
nurt npx [arguments of npx]
```

Example:

```
nurt npx prettier --check .
```

## `doctor`

Checks the installation and prints a table of checks: version, platform, formats, features, state directory (created and removed probe file), configuration files (system, user and the file of `NURT_CONFIG`, which fails when the variable names a missing file or a relative path; an empty variable names no file), configuration keys (fails and names every key that the format does not define, with its file, because the engine ignores such a key), services (the shared services that the engine registered, by name), trash, language components and the subcommands that are not available. A part that the build cannot examine is listed as `unavailable`. The exit code is 1 when a check failed, otherwise 0. When the engine cannot be opened, for example because a configuration file is not valid TOML or `NURT_CONFIG` names a missing file, the table holds the version, the checks of the configuration files and the failed check `engine` with the error, the error is written to the standard error output, and the exit code is that of the error.

Syntax:

```
nurt doctor
```

Example:

```
nurt doctor
```

## `setup`

Prepares the system directories of the trash on Linux; the administrator runs it once. It creates the roots `/var/lib/nurt.log` (command log), `/var/lib/nurt.trash` (trash of the system volume) and `<mount>/.nurt.trash` (trash of every other volume) with the user and group `0` and mode `0711`, and in every root the directory of the account that called `sudo` (`SUDO_UID`, `SUDO_GID`) with mode `0700`. Without arguments the volumes are the local mounts of `/proc/self/mounts` (ext4, ext3, xfs, btrfs, f2fs, zfs, bcachefs) outside `/boot`, `/snap`, `/proc`, `/sys`, `/dev` and `/run`; mount points given as arguments replace them. Every line of the result names a directory as `created` or `kept`. A second run changes nothing that is already right. The trash of the account uses the directories at its next operation and moves its earlier entries there. Run by an account that is not the administrator, the command fails with exit code 2; on macOS and Windows it reports that the trash keeps `.nurt/nurt.log` and `.nurt/nurt.trash` on each volume.

Syntax:

```
sudo nurt setup [MOUNT...]
```

Example:

```
sudo nurt setup /srv
```

## `version`

Prints the full version, the same text as `nurt --version`.

Syntax:

```
nurt version
```

Result: three lines. The first is `nurt <version> (<commit> <date>)`; a build without repository data omits the parenthesis. The second is the copyright line, the third `License: Danaco Nurt License 1.0`. Exit code 0.

Example:

```
nurt version
```

## Hidden subcommand `job-host`

`nurt job-host` is not listed in `--help` and is not meant to be typed. The
command line starts it itself, from its own executable, when a run outlives
its `wait` (`run.supervisor: auto`): the process serves as the detached
supervisor of the jobs in the state directory of the caller, which it reads
from the same environment and configuration as the caller. It starts in a
session of its own (`setsid` on Unix, a detached process group without a
window on Windows) with its standard streams closed, so the shell of the
caller does not wait for it. It ends by itself after a minute without a job
or a request, and returns at once when another supervisor serves the
directory. With `run.supervisor: none` the command line starts no
supervisor and waits for every run until it ends. `nurt serve` and `nurt mcp`
supervise the runs with threads of their own process.

## Hidden subcommand `sandbox-init`

`nurt sandbox-init` is not listed in `--help` and is not meant to be typed.
The engine starts it in place of the program of `run` with `sandbox: true`,
with the variable `NURT_SANDBOX_SPEC` naming the description of the run,
`spec.json` with mode 0600 in the directory of the layer
`<state>/sandbox/sb<N>/`. The helper reads the description and removes it,
runs the program in a copy-on-write layer over the file systems of the host
and writes the changes of the layer to `entries.jsonl` and `files/` of the
same directory. It ends with the exit code of the program, or with the
signal that ended it; a step of the helper that failed ends it with code
125 and the layer in the state `failed`. The subcommand is recognised
before any other argument and only as the single argument, because the
helper must start with one thread. On a system other than Linux and in a
build without the group `sandbox` it ends with code 125.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
