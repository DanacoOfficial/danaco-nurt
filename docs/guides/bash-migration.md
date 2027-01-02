---
name: bash-migration
description: Habits from bash and how Nurt corrects or translates them, including conditions, loops, functions, script parameters and administration commands.
commands: [remove, move, copy, create, read, find, search, replace, write, run, list, lines, attributes]
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/guides/bash-migration.md -->
<!-- Responsibility:   Guide: habits from bash and how Nurt corrects or translates them, including conditions, loops, functions, script parameters and administration commands. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# bash-migration

## Start

<!-- chapter: start -->

A line that starts with a bash command is corrected before it runs; the result shows `corrected` and `ran`, the program that was executed. A translation that rests on an assumption and touches the target of a change is not applied: the answer is `E_AMBIGUOUS` with ready programs. A line with `|>` or a named argument such as `glob:` is always a Nurt program.

The habits of the shell that Nurt does not have: there is no `cd`, so a path is absolute and quoted, or relative to `session base: "/dir"`; there is no `$NAME`, so `let name = ...` and `@name`; there are no flags, so a named argument `name: value`; `A && B` and `A || B` run `B` after a success or a failure of `A`; a line is one command.

## The common lines

| Bash | Nurt |
|---|---|
| `rm -rf D` | `remove "D"` |
| `mv A B`, `cp -r A B` | `move "A" to: "B"`, `copy "A" to: "B"` |
| `mkdir -p D` | `create "D" type: directory` |
| `cat F`, `head -n 20 F` | `read "F"`, `read "F" lines: 1..20` |
| `ls D` | `list "D" hidden: false` |
| `find D -name '*.go'` | `find "D" glob: "**/*.go"` |
| `grep -rn re D` | `search /re/ "D"` |
| `sed -i 's/a/b/g' F` | `replace /a/ "b" in: "F"` |
| `echo x > F` | `write "F" "x\n"` |
| `make test \| tail -20` | `run ["make", "test"] tail: 20` |
| `sudo CMD` | `CMD` with the call parameter `privilege: elevated` |

## Rules that surprise

One changing stage per pipeline, placed last. A call takes a whole task, one pipeline in each line, and every line has its own `undo`; `steps { ... }` makes its lines all or nothing with one `undo`. `preview: true` shows the targets and the effect before anything changes, `assert exit_code: 0` checks a program, and `history` with `undo ID` reverts a change. A program that Nurt has no command for runs without a shell as `run ["program", "argument"]`; `bash -c 'line'` keeps working, and the note `deprecated_shell` gives the program that replaces the line.

## Where to look

| Chapter | Content |
|---|---|
| `translation` | how a line is read, flags, programs of the system, shortening the output |
| `text-tools` | `sed`, `tr`, `awk`, `cut`, `xargs`, dates, disks, `ping`, `dig` |
| `privileges-jobs` | `sudo`, terminal programs, `jobs`, `fg`, `bg` |
| `redirection-variables` | `>`, `<`, descriptors, sockets, variables, arithmetic |
| `pipes-processes` | pipes, lists, `kill`, `nice`, `ulimit`, detached programs |
| `control-flow` | `if`, `case`, loops, functions, script parameters |
| `servers-events-input` | HTTP server, file events, standard input |
| `administration` | accounts, mounts, kernel, firewall, routes, clock, background jobs |
| `shell-scripts` | `exit`, `trap`, options of the shell, `nurt migrate`, history |

## What is corrected

<!-- chapter: translation -->

A line that starts with a bash command is read with the rules of the POSIX shell and translated to a Nurt program. The result shows `corrected` and `ran`, the program that was executed. A translation that rests on an assumption and touches the target of a change is not applied: the answer is E_AMBIGUOUS with ready programs.

A line is a bash command when its first word is a bash command and it shows notation that only the shell has: a flag such as `-rf`, an operator such as `&&` or `>`, a quoted `'text'`, `$NAME`, an assignment before the program (`CI=1 npm test`) or an unquoted pattern. A first word that Nurt does not know at all (`touch`, `gzip`, `sha256sum`) needs none of these, and a word that Nurt reads as a synonym (`cat`, `ps`, `which`) is a bash command when its argument is a bare word that Nurt cannot take (`ps aux`, `which git`). A line with Nurt notation, a pipe `|>` or a named argument such as `glob:`, is always a Nurt program.

```text
rm -rf /srv/app/build
```

The line is corrected to `remove "/srv/app/build"`. The form to write directly uses a pattern, and the console lists the targets it computed:

```nurt
find "/srv/app" glob: "**/*.tmp" |> remove
```

## Commands and flags

`mv A B` becomes `move "A" to: "B"`, `cp -r A B` becomes `copy "A" to: "B"`, `mkdir -p D` becomes `create "D" type: directory`, `touch F` becomes `create "F" type: file on_exists: touch`, `cat F` becomes `read "F"`, and `ls D` becomes `list "D" hidden: false` (`ls` hides the names that start with a dot). Recursion and the creation of missing parents are the default, so `-r` and `-p` need no counterpart.

A long flag or a short flag becomes the named parameter of the command with the same meaning: `grep -i` becomes `case_sensitive: false`, `grep -v` becomes `invert: true`, `grep -l` becomes `output: files`.

## Flags without a counterpart

A flag without a counterpart does not end the call when the system has the program: the program runs as written, without a shell, as `run ["grep", "--null-data", "a", "/srv/app/a.txt"]`, and the report names the correction `B61` and the assumption `fallback: run: external program, not translated`. The same holds for a form with a missing or an extra operand (`du -h`, `date +%F`) and for a `find` predicate without a counterpart (`find . -type f -perm 600`). A pipe with such a command (`ls /srv | sort -V`, `cat F | cut -c1-3`) runs whole as one pipe of programs, `run line: "ls /srv | sort -V"`, because a program cannot take the records of a stage of Nurt. The call is an error that lists the parameters of the command only when a program is not in `PATH`, when a word is an unquoted pattern, or when a command of the pipe has a redirection, changes files or processes, or runs other programs (`rm`, `tee`, `xargs`, `find … -delete`, `sed -i`).

## Programs of the system

A program that Nurt has no command for needs neither `run` nor a list. A line that starts with the name of a program found in `PATH` (on Windows with the extensions of `PATHEXT`) runs that program without a shell, in the same call: `make test -j4` is `run ["make", "test", "-j4"]`, `cargo build --release` is `run ["cargo", "build", "--release"]`, and `node build.js cwd: "/srv/app"` is `run ["node", "build.js"] cwd: "/srv/app"`. The words keep the quoting of the shell and are never split, expanded or matched against file names; an unquoted pattern is an error, and the quoted word is passed as written. The correction is `B60`.

The order of precedence is the prefix `^`, a command of Nurt, a habit that the table translates, a program in `PATH`. `find /a -name x` is therefore translated to the command `find`, and `^find /a -name x` is `run ["find", "/a", "-name", "x"]`. A program that is not in `PATH` is not run: the line gets the usual correction of a name.

## Programs that the table runs as written

The table knows the following programs and runs them as written (`B62`), so that they need neither `PATH` nor a working directory in a script that `nurt migrate` translates: `tee`, `seq`, `ssh`, `scp`, `rsync`, `jq`, `yq`, `watch`, `yes`, `nl`, `column`, `paste`, `join`, `comm`, `split`, `fold`, `rev`, `shuf`, `tac`, `base64`, `xxd`, `od`, `hexdump`, `bc`, `expr`, `realpath`, `readlink`, `mktemp`, `install`, `truncate`, `sync`, `flock`, `envsubst`, `getent`, `id`, `groups`, `who`, `w`, `last`, `free`, `vmstat`, `lscpu`, `lsblk`, `findmnt`, `dmesg`, `nc`, `traceroute`, `7z`, `rg`, `fd`, `fzf`, `host`, `make`, `cmake`, `npm`, `npx`, `pnpm`, `yarn`, `node`, `python`, `python3`, `pip`, `pip3`, `cargo`, `go`, `dotnet`, `java`, `mvn`, `gradle`, `docker`, `kubectl` and `gh`. Every flag is passed to the program. A program of this list after a pipe has no translation, because the records of the previous stage are not its input. `git` commands that have no command of Nurt run as `run ["git", …]` in the repository.

## Shortening the output of a program

`head`, `tail` and `grep` after a program shorten its output with the parameters of `run` (`B24`): `make test | tail -20` is `run ["make", "test"] tail: 20`, `docker ps | head -n 5` is `head: 5` and `docker ps | grep -i web` is `filter: /web/i`. The forms are `-n N`, `-N`, no count (10), `-i` and `-E`; a pattern must be a plain regular expression (the same in the basic and the extended notation unless `-E` is given), and a parameter that the program already has is not repeated. Only the filters at the end of the pipe are folded, because the parameters shorten the text of the output and not the input of a later program: `a | grep x | b` is not translated this way. Every other form (`tail -f`, `tail -n +5`, `grep -v`, a file operand, a redirection of the stage) is an error.

## `sed` over lines

<!-- chapter: text-tools -->

`sed` after a command that gives lines (`cat F | sed …`) is a stage over the lines (`B16`, `B17`): `s/a/b/g` is `replace /a/ "b"` (without `g` the pattern is anchored to the first match of each line), `-n '5p'` is `filter no == 5`, `-n '2,4p'` is `filter no >= 2 and no <= 4`, `-n '$p'` is `last 1`, `-n '/re/p'` is `filter text ~ /re/`, `5d`, `2,4d` and `3,$d` are the filters of the other lines, and `/re/d` is `filter text !~ /re/`. A script with several commands, `-i`, a file operand and `$d` have no stage form. `find DIR -type f -empty` is `find "DIR" type: file |> filter size == 0`; `-empty` without `-type f` has no translation, because the size of a directory says nothing about its entries, and runs as the program when the system has it (`B61`).

## Programs with a command of Nurt

For some programs Nurt has a command, and the table translates their usual flags (`B63`):

| Bash | Nurt |
|---|---|
| `ping -c N HOST` | `network.ping "HOST" count: N` |
| `dig HOST`, `nslookup HOST` | `network.resolve "HOST"` |
| `journalctl -u UNIT -n N` | `logs unit: "UNIT" limit: N` |
| `cut -d, -f1,3 F` | `lines "F"`, then `split "," names: ["f1", "f2", "f3"]` and `select cells.f1 cells.f3`; after a stage that gives lines (`cat F \| cut …`) without `lines` |
| `zstd F`, `xz F`, `bzip2 F` | `compress "F" format: zstd` (`xz`, `bzip2`); `-d` gives `decompress`; `xz` and `bzip2` remove the source unless `-k` is given |

## `tr` over lines

`tr` after a command that gives lines (`cat F | tr …`) is a stage (`B63`): `tr -d SET` is `replace /[SET]/ ""`, `tr -s C` for one character is `replace /C+/ "C"`, and `tr A B` for single characters, or two lists of the same length that share no character, is one `replace` per pair. A range in the first list is a character class of the pattern (`a-c_` is `[a-c_]`, `[:digit:]` is `[0-9]`). The change of case is `select text: upper_ascii(text)` for `tr a-z A-Z` and `tr '[:lower:]' '[:upper:]'`, and `select text: lower_ascii(text)` for the reverse; like `tr` they change only the letters `a-z` and leave a letter outside ASCII as it is. Another range in the second list, `-c`, a set with a newline and `tr` at the head of a pipeline have no translation.

## Dates, disks and sizes

`date` without a format is `evaluate now()`. `df -h PATH` is `disks "PATH"`, the volume that contains the path. A format (`date +%F`) and `du -h` without a directory have no Nurt form, because the language has no function that formats an instant and Nurt has no current directory; the line runs as the program when the system has it (`B61`). `du -h DIR` without `-s` is `list "DIR" depth: 1 type: directory view: sizes`, the subdirectories of the first level with the total size of each; `du -sh DIR` runs as the program: it gives the space that the files take on the disk, while `summarize size` adds the lengths of their contents. `wc -l`, `sort -u` and `uniq -c` are translated (`count`, `sort` and `distinct`, `group by: text`).

## `awk`

`awk '{print $2}' F` is `lines "F" |> select text: default(at(split(text), 1), "")`: the line is cut at white space without empty fields at its start, and a missing field is an empty text, as in `awk`. `-F` with one character is the separator of `split`, several fields are joined with a space, `/re/` is `filter text ~ /re/`, and `$1 == "x"` compares the field as a text. A comparison with a number, another program and a longer separator run as the program when the system has it (`B61`).

## `cut` and `xargs`

`cut` translates a delimiter of one character (a tab without `-d`) and a list of numbers, commas and closed ranges (`-f1`, `-f1,3`, `-f2-4`). The forms with characters or bytes (`-c`, `-b`), an open range (`-f2-`), `-s` and a longer delimiter have no translation and run as the program when the system has it. A form with more operands or another flag than the translation has (`dig +short A HOST`, `ping -W 2 HOST`) runs as the program when the system has it (`B61`).

`A | xargs CMD` becomes a run over the records of `A`. `-n N` is `batch: N` and `-P M` is `parallel: M` of `run`: `find "/srv/app" glob: "**/*.go" |> run ["gofmt", "-w"] cwd: "/srv/app" batch: 20 parallel: 2` is `find /srv/app -name '*.go' | xargs -n 20 -P 2 gofmt -w` (the directory of the program is its `cwd`). Without `-n`, `run` starts one process per record, which the report states as an assumption (`xargs_one_process_per_entry`).

## Privilege elevation

<!-- chapter: privileges-jobs -->

`sudo CMD`, `doas CMD` and `run0 CMD` become the translation of `CMD` with the call parameter `privilege: elevated`, and `sudo -u NAME CMD` (also `--user NAME`, `--user=NAME`) becomes the translation of `CMD` with `as_user: "NAME"`. The options `-n`, `-H`, `-E`, `-k`, `-b` and `--` are dropped. `sudo systemctl restart nginx` becomes `services name: "nginx" |> restart` with `privilege: elevated`; `sudo PROGRAM ARGS` where `PROGRAM` has no counterpart becomes `run ["PROGRAM", ARGS...] cwd: "..."` with `privilege: elevated`. `sudo -i`, `sudo -s`, `su` and `su -` open an elevated session, which is not a command: they end with `E_AMBIGUOUS` and a next step that gives the command with `privilege: elevated`. A group (`sudo -g`) and other options without a counterpart are reported with the option. The correction `run ["sudo", ...]` written in Nurt is replaced by the same `run` without `sudo` and with `privilege: elevated`.

## Terminal programs and jobs

A program that needs a terminal is an ordinary `run`: `vim notes.txt`, `less app.log`, `top`, `ssh host`, `python3` and `mysql` become `run ["vim", "notes.txt"] cwd: "..."` and so on, and in an interactive session (`nurt repl`) the program gets the terminal of the user without a parameter: raw mode, the size of the window, Ctrl-C, Ctrl-Z, `sudo` and `ssh` password prompts and the editor that `git commit` opens all work. Outside a terminal the same call ends with `E_INTERACTIVE` and the form that works without one; `terminal: true` with `answers:` runs the program on a captured terminal and replies to its questions.

## Jobs of the shell

The jobs of the shell have the same words in the session, and in a script they become the commands of the jobs of Nurt, which are named `j1`, `j2` and so on:

| Bash | Nurt |
|---|---|
| `jobs` | `jobs` |
| `fg %1`, `fg 1` | in the session `fg 1`; in a script `jobs "j1" wait: 1h` |
| `wait`, `wait %1` | `jobs wait: 1h until: all_finished`, `jobs "j1" wait: 1h` |
| `bg`, `bg %1` | `jobs state: suspended \|> resume`, `jobs "j1" \|> resume` |
| `kill %1`, `kill -9 %1` | `jobs "j1" \|> stop`, `jobs "j1" \|> stop signal: kill` |
| Ctrl-Z | stops the program on the terminal and returns to the prompt; `fg` and `bg` continue it |

`wait PID` and `kill PID` name a process, not a job, and keep their translation with `processes`. `wait 1234` has no job and ends with an error.

## Redirection and variables

<!-- chapter: redirection-variables -->

`echo "x" > F` becomes `write "F" "x\n" mode: overwrite` and `>>` becomes `mode: append`. A here-document written to a file becomes `write` with a raw text.

`$NAME` becomes `@NAME` when the program has a matching `let`.

```nurt
let files = find "/srv/app" glob: "**/*.go"
run ["wc", "-l", ...@files.path] cwd: "/srv/app"
```

## Sockets

`/dev/tcp/HOST/PORT` and `/dev/udp/HOST/PORT` are written with `net.tcp` and `net.udp`, which send, read and end in one call:

| Bash | Nurt |
|---|---|
| `exec 3<>/dev/tcp/H/P; echo X >&3; head -1 <&3` | `net.tcp "H" P send: "X\n" receive: line \|> select data` |
| `cat < /dev/tcp/H/P` | `net.tcp "H" P` |
| `echo X > /dev/udp/H/P` | `net.udp "H" P send: "X\n" receive: none` |
| `nc -l P` (one connection) | `net.tcp port: P listen: true \|> select data` |

## Bytes between programs and redirections

A pipe between programs that Nurt does not run as commands, and the redirections of their output, are written with `run` and need no shell:

| Bash | Nurt |
|---|---|
| `A \| B \| C` | `run ["A"] \|> run ["B"] input: stdin \|> run ["C"] input: stdin`, or `run [["A"], ["B"], ["C"]]` |
| `set -o pipefail; A \| B` | the same with `pipefail: true` |
| `${PIPESTATUS[@]}` | the field `pipe_status` of the result, and `stages` with the exit code of each program |
| `A 2>&1 \| B` | `run ["A"] merge_stderr: true \|> run ["B"] input: stdin` |
| `A 2>&1` | `run ["A"] merge_stderr: true` or `stderr: stdout` |
| `A > F`, `A >> F` | `run ["A"] stdout: "F"`, `run ["A"] stdout: "F" mode: append` |
| `A 2> F`, `A 2>> F` | `run ["A"] stderr: "F"`, `run ["A"] stderr: "F" mode: append` |
| `A &> F` | `run ["A"] stdout: "F" stderr: stdout` |
| `A < F` | `run ["A"] stdin_file: "F"` |
| `A 3> F`, `A 3>> F`, `A 3< F`, `A 3<> F` | `run ["A"] fds: {"3": ">F"}`, `{"3": ">>F"}`, `{"3": "<F"}`, `{"3": "<>F"}` |

## Copies, process substitution and coprocesses

| Bash | Nurt |
|---|---|
| `A \| tee F` | `run ["A"] tee: ["F"]` |
| `A \| tee -a F1 F2` | `run ["A"] tee: ["F1", "F2"] mode: append` |
| `set -C; A > F` | `run ["A"] stdout: "F" mode: create` |
| `$(A)` for the lines of the output | `run ["A"] \|> lines` |
| `P <(A) <(B)` | `run ["P", "<a>", "<b>"] as_file: {a: ["A"], b: ["B"]}` |
| `P >(A)` | `run ["P", "<a>"] as_sink: {a: ["A"]}`; the sink starts after `P` ended |
| `coproc C { A; }`, `echo x >&${C[1]}; read y <&${C[0]}` | `run ["A"] coproc: "C" send: "x" receive: 1`; `close: true` ends it |

The files of a redirection are changes of the run: `undo` restores their previous content.

## Assignments, text and arithmetic

`NAME=value` alone on a line is `let name = evaluate "value"`; the name is the lower-case variable. A value of bare digits is a number (`i=0` is `let i = evaluate 0`), any other value is text. Another variable inside the value or inside a word is a place for its value, written `"{@name}"`: `DIR="$BASE/app"` is `let dir = evaluate "{@base}/app"`. The value is one piece of text, so there is no word splitting and no expansion of patterns, as in a shell word with the quotes. A variable that no earlier `let` or assignment defines keeps its error. `FOO=1 program` on one line is the parameter `env:` of `run`.

`export NAME=value` and `unset NAME` with no program after them are `session env: {"NAME": "value"}` and `session env: {"NAME": null}`: the session keeps the variable, and every later `run` of the session gets it. Before a program the variable stays in that run (`env:`), as with `FOO=1 program`. `export NAME` without a value has no translation. Persistent variables of the account or of the machine are not changed by `session`; on Windows they are written with `write "registry:/HKCU/Environment/NAME"`.

## Arithmetic and parameter expansions

`$(( … ))` is an expression: `+ - * % **`, the comparisons, `&& || !`, `<< >> & | ^ ~` and `a ? b : c` are translated, and the integer division `/` is `quotient(a, b)` because `/` of Nurt gives a number. `i=$((i + 1))` is `let i = evaluate @i + 1`. Octal and hexadecimal literals, assignments inside the expression and `$1` are not translated.

The parameter expansions are translated to the functions of the expression language:

| Bash | Nurt |
|---|---|
| `${v#p}`, `${v##p}` | `strip_prefix(@v, "p")`, `strip_prefix(@v, glob("p"), true)` |
| `${v%p}`, `${v%%p}` | `strip_suffix(@v, "p")`, `strip_suffix(@v, glob("p"), true)` |
| `${v/a/b}`, `${v//a/b}` | `replace_first(@v, "a", "b")`, `replace_text(@v, "a", "b")` |
| `${v:0:5}`, `${v: -3}` | `substring(@v, 0, 5)`, `substring(@v, -3)` |
| `${#v}` | `len(@v)` |
| `${v^^}`, `${v,,}`, `${v^}`, `${v,}` | `upper(@v)`, `lower(@v)`, `upper_first(@v)`, `lower_first(@v)` |
| `${v:-x}`, `${v:?msg}`, `${v:+x}` | `default(@v, "x")`, `require(@v, "msg")`, `choose(default(@v, "") != "", "x", "")` |

## Variables set by the shell

The variables that the shell sets itself are facts of the running program: `$$` is `pid()`, `$PPID` is `parent_pid()`, `$HOSTNAME` is `hostname()`, `$RANDOM` is `random(0..32767)` and, in a script, `$#` is `len(@args)`. A variable of the script with the same name wins. `$HOME`, `$USER`, `$PWD` and `$TMPDIR` keep their error with the hint to `host` and `base`, `$?` is the name `exit_code` that a condition of `when` and `while` reads, and `$SECONDS` is `to_int(elapsed() / 1s)`, the whole seconds of the run, in a value, in arithmetic and in a condition. `${PIPESTATUS[n]}` is not translated; its error points to the field `pipe_status` of the result of `run` (`let r = run […]`, then `@r.pipe_status`).

## Assignment while reading

`${v:=x}` assigns while it reads: it becomes the statement `let v = evaluate default(@v, "x")` before the command, and the expansion reads `@v`; `: ${v:=x}` is only that statement. An assignment inside arithmetic does the same: `$((i += 2))` becomes `let i = evaluate @i + 2` and reads `@i`, `$((++i))` and `$((i++))` step the value and read it after or before the step, and the operators `=`, `+=`, `-=`, `*=`, `/=`, `%=`, `<<=`, `>>=`, `&=`, `|=`, `^=` and `**=` are read. A pattern with `*`, `?` or `[` is a glob for `#` and `%` and is refused for `/`.

```nurt example
let base = "/home/user/app"
let dir = "{@base}/build"
let i = 0
let i = @i + 1
let name = evaluate strip_suffix("report.txt", ".txt")
```

## Descriptors and connections

The translation writes the forms of this table, and these two more:

| Bash | Nurt |
|---|---|
| `exec 3<>/dev/tcp/H/80; printf 'GET /\r\n' >&3; cat <&3` | `net.tcp "H" 80 send: "GET /\r\n" \|> select data` |
| `exec 3<>/dev/tcp/H/80; echo ping >&3; exec 3>&-` | `net.tcp "H" 80 send: "ping\n" receive: none` |

A connection that is opened and never read from sends what was written to it and does not wait for an answer; `/dev/udp/` is `net.udp`. A process substitution with a pipe or a list inside, a coprocess group of several commands and the reading of a coprocess to its end are refused with the reason, because each needs a program of its own or a count of lines (`receive: N`, `until: /pattern/`).

## Pipes, lists and sequences

<!-- chapter: pipes-processes -->

A pipe `A | B` becomes `A |> B` when both sides translate. `find D -name P -delete` becomes `find "D" glob: "**/P" |> remove`. `xargs` and `find -exec` become a changing stage after `find`, or a `run` that receives `...@files.path`.

A command substitution `$(CMD)` in an argument is a pipeline in parentheses: `git tag v1 "$(git rev-parse HEAD)"` is `run ["git", "tag", "v1", (run ["git", "rev-parse", "HEAD"])]`. The output is one word without the line breaks at its end, as in `"$(…)"`, and it is never split at spaces; an inner program that fails stops the outer one, where bash would continue with an empty word. The translator does not write this form yet.

`grep -o P F | sort | uniq -c`, with `| sort -rn` and `| head -N` after it, counts the matches: it becomes `search /P/ "F" only_matching: true |> sort text |> group by: text`, then `|> sort count order: desc` and `|> first N`. `sort -n` without `-r` ends with `sort count`.

## Lists as one block of steps

A list `A && B && C` or `A ; B` with several changing commands becomes one `steps` block: the steps run in order, the block is one trash entry, and a failure in any step rolls back the earlier ones (a `run` step is listed as not reversible). For two changing commands in one pipeline the answer is `E_ONE_EFFECT`; `candidates` has the `steps` block as the first program and `next_steps` has the separate calls.

```text
mkdir -p /srv/out && cp -a /srv/in/data.csv /srv/out/
```

```nurt
steps {
    create "/srv/out" type: directory
    copy "/srv/in/data.csv" into: "/srv/out"
}
```

A list with one changing command stays that command. `cd D && make && make install` becomes a `steps` block of two `run` steps with `cwd: "D"`.

## Processes, signals and limits

Commands that control processes translate to Nurt commands, not to a shell:

| Bash | Nurt |
|---|---|
| `kill -9 4132`, `kill -KILL 4132` | `processes pid: 4132 \|> stop signal: kill` |
| `kill -USR1 4132`, `kill -s USR1 4132`, `kill -n 10 4132` | `processes pid: 4132 \|> signal usr1` (a number is read as `kill` reads it, on the running system) |
| `kill -l` | `signals` |
| `killall -HUP nginx`, `pkill -USR1 nginx` | `processes name: "nginx" \|> stop signal: hangup`, `processes name: "nginx" \|> signal usr1` (`pkill` matches the name, not the whole command line, and is a probable translation) |

## Limits and priorities

| Bash | Nurt |
|---|---|
| `ulimit -n 4096`, `-u`, `-c 0`, `-t`, `-v`, `-s`, `-f` | `session max_open_files: 4096`, `max_processes:`, `core_dump: false`, `max_cpu:`, `max_memory:`, `max_stack:`, `max_file_size:` (kibibytes and seconds are converted); `ulimit -a` is `limits` |
| `umask 022` | `session umask: "022"`; `umask` alone is `limits` |
| `nice -n 10 CMD`, `nice -10 CMD` | `run [...] priority: 10` (the translation of `CMD` with the parameter `priority`; `CMD` must be a program) |
| `ionice -c 3 CMD`, `ionice -c 2 -n 7 CMD` | `run [...] io_priority: idle`, `io_priority: low` |
| `renice -n 10 -p 4132`, `renice 10 4132` | `processes pid: 4132 \|> renice 10` |
| `ionice -c 3 -p 4132` | `processes pid: 4132 \|> renice io_priority: idle` |

`ulimit` and `umask` typed alone change the shell, so they become the state of
the session; `limits` reads what the programs inherit. A limit in kibibytes is
converted to a size, and `unlimited` has no translation. A flag that has no
parameter, such as `ulimit -l`, ends with `E_UNCORRECTABLE` that lists the
parameters.

## Detached programs, jobs and `exec`

| Bash | Nurt |
|---|---|
| `nohup CMD`, `nohup CMD &` | `run [...] background: true`; the supervisor of the job is detached from the terminal and from the session, so no hang-up reaches the program; a `CMD` that is not a program is translated without the prefix |
| `disown`, `disown %1` | `jobs state: running \|> disown`, `jobs "j1" \|> disown` |
| `wait`, `wait %1` | `jobs wait: 1h until: all_finished`, `jobs "j1" wait: 1h`; the records carry the exit codes |
| `exec CMD ARGS` | `exec [...] cwd: "D"`: the process is replaced after the program ended (see `exec`) |

## Conditions

<!-- chapter: control-flow -->

`if`, `elif` and `else` become `when`, `otherwise when` and `otherwise`. The tests `[ … ]`, `[[ … ]]` and `test` become a `bool` expression: `-e`, `-f`, `-d`, `-L`, `-s` (file tests, checked with `exists` and `info`), `-z`, `-n`, `=`, `==`, `!=`, `=~` (a regular expression), `-eq`, `-ne`, `-gt`, `-ge`, `-lt`, `-le`, with `!`, `-a`, `-o`, `&&` and `||` as `not`, `and` and `or`. A command used as a condition (`if systemctl is-active x`) has a translation only when it is a `run`; its exit code is `@r.exit_code == 0` after `let r = run …`, and the translation puts both in a `steps` block, because a `let` that binds a `run` is allowed only inside `steps { … }`; at the top level the same `let` is `E_ONE_EFFECT`.

```text
if [ -f /srv/a ]; then rm /srv/a; fi
```

```nurt
when exists("/srv/a") and ((info "/srv/a" |> first 1)).type == "file" {
    remove "/srv/a" on_missing: error
}
```

## `case` and conditional lists

`case` becomes the same chain: every pattern is `==` for a literal and `~` for a pattern with `*`, `?` or `[…]`, `a|b)` is `or`, `*)` is `otherwise`.

`test -f F || CMD` and `[ … ] || CMD` become `when not (…) { CMD }`. `CMD || true` is `CMD` with the assumption that its failure is no longer ignored. Any other `A || B`, and a list that mixes `&&` and `||`, becomes a chain of the language, `A || B` or `A && B || C`, when every member translates to one line: `make || exit 2` is `run ["make"] cwd: "/srv/app" || exit 2`. A member that is a compound command has no translation: the error lists the members as separate programs. `[ … ] && CMD` is `when … { CMD }`.

## Loops

`for x in PATTERN; do … done` becomes `each (find … ) as x { … }`: the variable is a record and `$x` becomes `@x.path`. `for x in $(CMD)` is `each (CMD) as x` when `CMD` reads records. `for x in a b c` is `each ["a", "b", "c"] as x`. `for x in "$@"` is `each @args as x` with the script parameter `args`. `while [ … ]; do … done` becomes `while … { … }`, and `until [ … ]; do …; sleep N; done` becomes `repeat until: … every: Ns { … }` (the body runs once before the first test, which the translation reports as an assumption). `break` and `continue` stay as they are.

A brace expansion is expanded as the shell does before the program runs: `rm -f /srv/{a,b}.tmp` is `remove "/srv/a.tmp" "/srv/b.tmp"`, and `{1..3}`, `{01..10}`, `{1..10..2}` and `{a..e}` give their items. Several groups give every combination, left to right, as in bash. A group in quotes, a group without a comma or `..` (`{}`, `{a}`) and a word of more than 1000 expanded items are not expanded. In `for`, `for i in {1..10}` is `each 1..10 as i { … }`, and any other list is the list of its words.

## Counted loops and `select`

The arithmetic `for ((i=A; i<=B; i+=S))` with whole-number bounds becomes `each A..B as i step: S { … }` (`i<B` ends at `B - 1`). `select v in a b; do … done` becomes `repeat until: false { let v = ask "#? " choices: ["a", "b"] … }`, which a `break` in the body ends. `while read l; do … done < FILE` becomes `each (lines "FILE") as l { … }`. Not translated: an arithmetic `for` whose bounds are not whole numbers written out, a loop body that uses `$x` inside a longer text (write `@x.path`), and a pipe into `while read`.

## Functions and script parameters

`f() { … }` and `function f { … }` become `define f(…) { … }`. A parameter is named after the variable that takes `$1`, `$2` (`dir="$1"`, `days=${2:-30}`), and is `arg1`, `arg2` otherwise, with a note in the report. A call `f x y` becomes `f("x", "y")`.

In a script, `$1`, `$2` and `$@` outside functions become the `params` block that starts the program, the type is taken from the use (`path` for the operand of `rm`, `cp` and the file tests, `int` for `-eq`, `-gt` and the other numeric tests, `text` otherwise), a default `${2:-30}` is the default of the parameter, `shift` moves the numbering, `$@` is the list `args`, `${10}` and above are parameters as `$1` to `$9` (`$10` is `$1` followed by `0`, as in bash), and `getopts` declares one parameter per option: `bool` for a flag, `text` for an option with an argument. The program is called with `nurt run script.nurt dir: "/srv" days: 7`.

```text
dir="$1"
keep=${2:-7}
rm -rf "$dir"
```

```nurt
params {
    dir: path
    keep: text = "7"
}
remove @dir
```

## HTTP server and WebSocket

<!-- chapter: servers-events-input -->

| Bash | Nurt |
|---|---|
| `python3 -m http.server 8080` | `http.serve 8080 root: "/home/user/www"` |
| `python3 -m http.server 8080 --bind 0.0.0.0` | `http.serve 8080 host: "0.0.0.0" root: "/home/user/www"` |
| a server that answers `/health` with `ok` | `http.serve 8080 handler: (filter path == "/health" \|> select status: 200 body: "ok")` |
| `websocat ws://localhost:8080/ws` with one message | `ws.connect "ws://localhost:8080/ws" send: "hello"` |
| `websocat -n1 wss://host/ws` | `ws.connect "wss://host/ws" receive: 1` |

The server stops on cancellation, after `duration` or after `max_requests`
responses, and returns a record with its counters.

## File events

| Bash | Nurt |
|---|---|
| `inotifywait -m -e modify,create /home/user/incoming` | `watch "/home/user/incoming" events: [modify, create]` |
| `inotifywait -e create -t 600 /home/user/incoming` | `watch "/home/user/incoming" events: [create] count: 1 duration: 10m` |
| `fswatch -r /home/user/app/src` | `watch "/home/user/app/src"` |

The command only reads and ends after `count` records or `duration`.

## Standard input

| Bash | Nurt |
|---|---|
| `cat` or `while read line` over a pipe | `stdin \|> filter text ~ /error/i` |
| `jq '.[] \| select(.status != "ok")'` on a pipe | `stdin as: json \|> filter status != "ok"` |

The command refuses a terminal unless `terminal: true` and reads at most `max_bytes`.

## Administration of accounts, mounts and the kernel

<!-- chapter: administration -->

| Bash | Nurt |
|---|---|
| `mkfifo [-m MODE] P` | `create "P" type: fifo mode: "MODE"` |
| `mknod P p`, `mknod P c|b MAJOR MINOR` | `create "P" type: fifo`, `create "P" type: device kind: char|block major: MAJOR minor: MINOR` |
| `useradd [-m] [-s SHELL] [-d HOME] [-G G1,G2] [-c TEXT] [-u UID] [-r] NAME` | `accounts.create name: "NAME" …` |
| `usermod [-s] [-d] [-G] [-c] [-L or -U] NAME` | `accounts.modify name: "NAME" …` (`-L` is `lock: true`, `-U` is `lock: false`) |
| `usermod -aG GROUP NAME` | `groups.add_member name: "GROUP" member: "NAME"` |
| `userdel [-r] NAME` | `accounts.remove name: "NAME" keep_home: true`; with `-r`, `keep_home: false` |
| `groupadd [-g GID] [-r] NAME`, `groupdel NAME` | `groups.create name: "NAME" …`, `groups.remove name: "NAME"` |
| `gpasswd -a USER GROUP`, `gpasswd -d USER GROUP` | `groups.add_member`, `groups.remove_member` |
| `passwd NAME` | `accounts.password name: "NAME"`; the password comes from a secret reference of the engine, never from the program |
| `mount [-t T] [-o O1,O2] DEVICE TARGET`, `umount TARGET` | `mount device: "DEVICE" target: "TARGET" type: "T" options: ["O1", "O2"]`, `unmount target: "TARGET"` |
| `sysctl -w KEY=VALUE` (one key per call) | `sysctl.set key: "KEY" value: "VALUE"` |

## Modules and firewall

| Bash | Nurt |
|---|---|
| `modprobe MODULE [PARAM…]`, `modprobe -r MODULE`, `rmmod MODULE` | `modules.load name: "MODULE" params: […]`, `modules.unload name: "MODULE"` |
| `ufw allow or deny PORT[/PROTO]`, `ufw allow from SOURCE to any port PORT proto PROTO` | `firewall.allow` or `firewall.deny` with `port: PORT protocol: "PROTO" source: "SOURCE"` |
| `firewall-cmd [--zone=Z] --add-port=PORT/PROTO`, `--remove-port=…` | `firewall.allow port: PORT protocol: "PROTO" zone: "Z"`, `firewall.remove …` |
| `nft add rule … input or output tcp or udp dport PORT accept or drop`, `iptables -A INPUT or OUTPUT -p tcp or udp --dport PORT -j ACCEPT or DROP [-s SOURCE]` | `firewall.allow` or `firewall.deny` with `port: PORT protocol: "tcp" direction: "in"` or `"out"` |

## Routes, name servers, clock, power and disks

| Bash | Nurt |
|---|---|
| `ip route add DEST via GW dev IF metric N`, `ip route del DEST` | `network.route_add destination: "DEST" gateway: "GW" interface: "IF" metric: N`, `network.route_remove destination: "DEST"` |
| `resolvectl dns IF SERVER…` | `network.dns_set interface: "IF" servers: ["SERVER", …]` |
| `timedatectl set-timezone ZONE`, `date -s "TIME"` | `clock.timezone_set "ZONE"`, `clock.set "TIME"` |
| `shutdown -r or -h [now or +MINUTES] [MESSAGE]`, `shutdown -c`, `reboot`, `poweroff`, `halt` | `power.restart` or `power.shutdown` with `delay: Nm` and `message: "…"`, `power.cancel`, `power.restart`, `power.shutdown` |
| `parted -s DEVICE rm N`, `parted -s DEVICE mkpart … START END` | `disks.partition device: "DEVICE" action: "delete" number: N`, `action: "create" start: "START" end: "END"` |
| `mkfs.FS [-L LABEL] DEVICE`, `mkfs -t FS DEVICE` | `disks.format device: "DEVICE" fs: "FS" label: "LABEL"` |
| `sqlite3 DB "SQL"` | `sql "DB" "SQL"` |

A rule beyond a port rule (`iptables -t nat …`, a rule with a match module) is run with `run ["iptables", …] cwd: "/"`, and with `privilege: elevated` when written with `sudo`. A form with an option that has no counterpart is an error that names the option. `sudo` before any of these commands adds `privilege: elevated`, as for every command.

## Background jobs and waiting

| Bash | Nurt |
|---|---|
| `CMD &` | `run ["CMD"] background: true`, which returns a job with an identifier |
| `wait` | `jobs until: all_finished wait: 10m` |
| `wait PID1 PID2` | `jobs ["j1", "j2"] until: all_finished wait: 10m` |
| `wait -n` | `jobs ["j1", "j2"] until: any_finished wait: 10m` |
| `wait` that stops at the first failure | `jobs ["j1", "j2"] until: any_failed wait: 10m` |
| `kill %1 %2` | `jobs ["j1", "j2"] state: running \|> stop` |
| `xargs -P4 -n8 CMD` | `find … \|> run ["CMD"] batch: 8 parallel: 4` |

See [parallel-tasks](parallel-tasks.md).

## Exit, return, source and trap

<!-- chapter: shell-scripts -->

`exit N` is `exit N`: the exit code of the process `nurt`, which the cleanups below do not change. `exit` inside a function ends the script in bash and is refused here; end the function with `return`. `return N` is `return N`, the value of the function and not an exit status that fails the caller, so the translation is probable and names the assumption. `source F` and `. F` with a written-out file are `import "F"`: the functions of the file are loaded before the program is bound.

## Traps, groups and options of the shell

`trap 'CMD' EXIT` is `on_exit { CMD }`, and `trap 'CMD' INT`, `TERM` and `HUP` are `on_signal interrupt { CMD }`, `on_signal terminate { CMD }` and `on_signal hangup { CMD }`; a trap on `ERR` is rejected, because the form of the language is `try { … } on_error { … }` around the commands. A group `{ …; }` with several changing commands is a `steps` block. `set -e`, `set -u` and `set -o pipefail` are the behaviour of the language: a program stops at the first error, an unknown name is an error before any effect, and a pipeline fails when one of its stages fails. `set -x` … `set +x` is the block `with trace: true { … }`, and `set -x` at the start of a script is the option `--trace`; the trace is the report member `trace`, one line for every statement, branch and iteration.

```text
trap 'rm -f /srv/app/.lock' EXIT
make || exit 2
```

```nurt
on_exit {
    remove "/srv/app/.lock" on_missing: skip
}
run ["make"] cwd: "/srv/app" || exit 2
```

## What is rejected

A subshell `( … )` is a `steps { … }` block (a single command stays as it is). `read -p "Q: " v` is `let v = ask "Q: "`, and `$v` becomes `@v.value`. `eval "text"` with a text written out in the script is the translation of that text; `eval "$cmd"` has no translation, because the program that is built at run time is the `eval` command of the language. Only forms that depend on the shell itself have no translation: `read -s`, `read -t`, `read` of several names, an `eval` of a text built at run time and here-documents other than `cat > file`. `cd D && CMD` is translated only for an absolute path in the same line, as the `cwd` of `run` or as paths resolved against `D`; other uses of `cd` are rejected with a note on the call parameter `base`. A script that needs one of them runs unchanged as an executable file with a `#!` line, `run ["/srv/app/script.sh"] cwd: "/srv/app"`; `run ["bash", "script.sh"]` is refused with `E_SHELL_DENIED` while `run.denied_shells` names `bash` (the default). A form without a translation is named with its place in the script and its problem; write it in Nurt (`each`, `while`, `repeat`, `when`, `steps`) or send its commands as separate programs. The error never proposes a shell.

## Scripts

The command `nurt migrate` translates a script to a Nurt program with conditions, loops, functions and `params`, and reports what it could not translate. The header of the program file and the report (`untranslated`, for example `lines 7, 12`) name the place of every statement without a translation; each of them is kept as a comment with its error code, its problem and its fix. A function defined in the script is a `define`, and the later calls of it are calls.

The parameter `shell` of `run` and the calls `run ["bash", "-c", …]`, `run ["sh", "-c", …]`, `run ["pwsh", "-Command", …]` and `run ["cmd", "/C", …]` remain only as a mode of compatibility; no translation, error or report proposes them, and the shells of `run.denied_shells` (by default `bash`, `sh`, `dash` and `ash`) are refused with `E_SHELL_DENIED`.

## Script state

`nurt migrate` follows the state that the script builds. A variable that is assigned a literal (`out=build`, `n=$((a + b))` with known `a` and `b`) is replaced by its value where the shell would expand it; the quoting keeps the meaning, and a value that would change how the shell splits a word is not placed, so the variable keeps its error. A variable that is assigned from a command, in a branch, in a loop or by `read` is not known from there on and is never guessed. Inside a condition, a loop or a function only a variable that the whole script assigns once is read as known.

A lone `cd D` with a literal directory moves the directory in which the next statements are read, and a program without `cd` runs in the directory of `--base` (`cwd`). Any other `cd` makes the directory unknown, and a relative path is then refused.

## Whole scripts

When this reading leaves a statement without a translation, the compiler of `nurt migrate` takes over the whole script. A variable becomes a named value that is read when the program runs (`let home = evaluate default(env("HOME"), "")`), `$(CMD)` a value with the output of the command, `cd` the `cwd` of the commands after it, `set -e` an `|| exit exit_code`, and the body of a function stands where the function is called. The arguments of the script are the parameter `args`: `nurt run FILE args: '["a", "b"]'`. Each command of the script is then a `run`, so the program does what the script did and is longer than one written by hand. `source` reads the files that only set variables: the `activate` of a virtual environment, `~/.local/bin/env`, `~/.cargo/env` and `/etc/os-release`. A statement that has no translation leaves what it would set unknown: a later statement that reads the variable, runs in the directory or calls the function is not translated either, so no command runs with an old or an empty value.

## Fragments of the interpreter

A command whose meaning is known only when the script runs is passed alone to the built-in interpreter of Nurt, `run ["nurt", "bash", "-c", …]`; the shell of the system stays denied. The report names it: the status `interpreted`, the field `fragments` and the lines `# interpreted:` of the program.

| Bash | Translation |
|---|---|
| `eval $text` of a value that the script gave once, at its top level | the text, translated in place |
| `eval "$text"` of any other value | a fragment that sees every variable and function |
| `source F`, `. F` of a file that exists when the script is translated | the file, translated in place: its variables, functions and directory are those of the program |
| `source F` of a file that the script names when it runs | a fragment that sees every variable and function; the functions that the file defines are not known to the program, so when a later command is neither a command of the shell nor a function of the script, the last fragment starts at the `source` |
| `getopts SPEC NAME` | a fragment; `OPTIND`, `OPTARG` and `NAME` come back |
| `read` of a terminal, `-n`, `-t`, `-d` or a prompt | a fragment; the names that it reads come back, `REPLY` without a name, and the array of `read -a` |
| `${!name}` | a fragment that prints the value |

## State that the interpreter keeps

| Bash | Translation |
|---|---|
| `umask go-w` | the interpreter works out the mask and `session umask` sets it |
| `exec 3>&1`, later `>&3` | `>&3` writes to the standard output of the script, also inside `$( … )` |
| `${PIPESTATUS[n]}` | the field `pipe_status` of the pipe before |
| `CMD > F 2>&1 &` | the interpreter runs the command with its redirections as the job; `$!` is the identifier of the job |
| `wait`, `wait $!` | `jobs wait: 1h until: all_finished`, `jobs "j1" wait: 1h` |
| any other statement without a form of Nurt, such as a `case` with `;;&` | a fragment; the variables and arrays that it sets come back |
| a function without a form of Nurt | the function stays a text of the shell, and each call of it is a fragment |
| a statement that changes the shell for the statements after it (`ulimit`, a `trap` for a signal or in a function, `declare -A`, `kill $!`), a file of functions named when the script runs | the last fragment: this statement and the rest of the script, with the state so far; the program ends with its exit code |

## What a fragment sees

A fragment sees only the variables that its text names, except an `eval` and a `source` of a text or a file that is not known, which see every variable (up to 256; a script with more is refused as `fragment_state`). Its changes of the variables, of the directory and an `exit` come back to the program. A fragment never holds the whole script: when no statement before it was translated, the statement is refused. The programs that a fragment starts have the same blocks and the same log as the rest of the program. The report marks each statement that the last fragment holds as `interpreted` and says why the fragment starts where it does.

## Script output

A text of `echo` or `printf` with a value known only at run time (a loop variable, a parameter) is written with `format`. `A > F` writes a file only where the bytes equal those of the shell: `cat F > G` is `copy`, and the count of a pipe is `count`; `ls`, `grep`, `head` and the like show a table in Nurt, so their redirection is refused. The result of a command (`v=$(cat file)`) is a list, not a text, and does not enter a text. The measured coverage is in `docs/conventions/migration-measures.md`.

## Configuring the shell

The statements of `~/.bashrc` and `~/.inputrc` that configure an interactive shell have a word of the shell of `nurt`. In a session or in `init.nurt` they are translated when they are written in bash notation, and `source ~/.bashrc` translates the whole file statement by statement, skips the compound commands and names the number of statements it could not translate. See [interactive-shell](interactive-shell.md).

| Bash | Nurt |
|---|---|
| `alias ll='ls -l'`, `unalias ll`, `unalias -a` | `alias ll = "ls -l"`, `unalias ll`, `unalias -a` |
| `source F`, `. F` | `source "F"`; a leading `~` or `$HOME/` is the home directory |
| `PS1='\u@\h:\w\$ '` | `prompt "{user}@{host}:{dir}{sigil} "`; `\W`, `\t`, `\j`, `\n`, `\e[…m` colours and `$(__git_ps1 " (%s)")` are translated, any other substitution is dropped |
| `bind '"\C-x": clear-screen'`, `bind -m vi-command '"x": undo'`, `bind '"\C-g": "git status"'` | `bind "ctrl-x" clear-screen`, `bind normal "x" undo`, `bind "ctrl-g" insert "git status"`; `\M-x` and `\ex` are `alt-x` |
| `set -o vi`, `set -o emacs`, `bind 'set editing-mode vi'` | `edit_mode vi`, `edit_mode emacs` |

## History and completion

| Bash | Nurt |
|---|---|
| `history 20`, `fc -ln -5`, `fc -s old=new cmd` | `shell_history 20`, `fc -l -n -5`, `fc -s old=new cmd` |
| `!!`, `!$`, `!n`, `!prefix`, `^old^new` | The same forms in an interactive session |
| `complete -W 'a b' cmd`, `complete -f cmd`, `complete -A hostname ssh` | `complete cmd words: "a b"`, `complete cmd args: files`, `complete ssh args: ssh-hosts` |
| `compgen -W 'a b' -- x`, `compgen -f x` | `complete list words: "a b" prefix: "x"`, `complete list args: files prefix: "x"` |
| `bash -c 'LINE'`, `sh -c 'LINE'` | `nurt -c 'LINE'`; the line is translated as above |

A completion function (`complete -F`), a key bound to a shell command (`bind -x`) and a prompt that runs commands are not translated.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
