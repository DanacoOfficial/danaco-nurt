---
title: Batch files (cmd)
order: 14
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/site/cmd.md -->
<!-- Responsibility:   Documents the cmd interpreter of Nurt. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-23 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->
# Batch files (cmd)

The `cmd` personality of the executable runs batch files (`.bat`, `.cmd`) and
command lines with the rules of `cmd.exe`, without `cmd.exe` on the machine.
The personality is selected by the name under which the executable starts
(`cmd` or `cmd.exe`), by the environment variable `NURT_PERSONALITY=cmd`, or by
the subcommand `nurt cmd`. The Windows setup can register it as `cmd.exe` and
as the command of the file types `.bat` and `.cmd`. The complete behavior is
specified in `spec/cmd.md`.

## Starting

| Form | Effect |
|---|---|
| `cmd /C command` | runs the command and ends with its exit code |
| `cmd /K command` | runs the command and stays in the interactive session |
| `cmd` | the interactive session: a prompt and one line at a time until the end of the input or `exit` |
| `cmd /C script.cmd arguments` | runs the batch file in the same process |

The switches before `/C` or `/K` are `/S` (the quotes of the command are always
removed), `/Q` (echo off), `/D` (no AutoRun commands), `/E:ON` and `/E:OFF`
(command extensions), `/V:ON` and `/V:OFF` (delayed expansion with `!`), and
`/A`, `/U`, `/F:ON`, `/F:OFF`, `/T:fg`, which are accepted. The quote rule of
`cmd.exe` after `/C` and `/K` applies: the quotes are kept when the text holds
exactly two, nothing special between them, a blank between them, and the quoted
text names an executable file; otherwise the first and the last quote are
removed. The command lines that npm (`/d /s /c "..."`), Rust
`std::process::Command`, Python `subprocess` with `shell=True`, MSBuild `Exec`
(`/Q /D /C file.cmd`) and `vcvarsall.bat` write run unchanged.

## Language

The interpreter reproduces the phases of `cmd.exe`: percent expansion, the
special characters `^ & && || | < > ( )`, delayed expansion, the variables of
`for`, the display of commands with echo on, redirections and pipes. The
statements are `if` (with `exist`, `defined`, `errorlevel`, comparisons and
`/i`), `for` in all its forms, `goto`, `call` (labels and batch files), `exit`,
`setlocal` and `endlocal`, `shift`, and `set` with `/a` and `/p`.

### for

| Form | Values of the variable |
|---|---|
| `for %i in (set) do ...` | each item; an item with `*` or `?` stands for the matching files |
| `for /d %i in (set)` | the matching directories |
| `for /r [root] %i in (set)` | each item in the root and every directory below it, as a full path |
| `for /l %i in (start,step,end)` | the numbers from `start` to `end` by `step` |
| `for /f ["options"] %i in (files)` | the tokens of the lines of the files |
| `for /f ["options"] %i in ("text")` | the tokens of the text |
| `for /f ["options"] %i in ('command')` | the tokens of the lines that the command writes |

The options of `for /f` are `eol=`, `skip=`, `delims=`, `tokens=` and
`usebackq`. In a batch file the variable is written `%%i`. The modifiers
`%~f`, `%~d`, `%~p`, `%~n`, `%~x`, `%~s`, `%~a`, `%~t`, `%~z` and `%~$PATH:`
apply to it.

## Commands

The internal commands are `assoc`, `break`, `call`, `cd`, `chdir`, `chcp`,
`cls`, `color`, `copy`, `date`, `del`, `dir`, `echo`, `endlocal`, `erase`,
`exit`, `for`, `ftype`, `goto`, `if`, `md`, `mkdir`, `mklink`, `move`, `path`,
`pause`, `popd`, `prompt`, `pushd`, `rd`, `rem`, `ren`, `rename`, `rmdir`,
`set`, `setlocal`, `shift`, `start`, `time`, `title`, `type`, `ver`, `verify`
and `vol`. The programs `where`, `find`, `findstr`, `sort`, `more`, `timeout`,
`choice` and `clip` are built in and run without the files of `System32`.

| Command | Switches |
|---|---|
| `dir` | `/A[:attributes]`, `/B`, `/S`, `/O[:order]`, `/W`, `/D`, `/L`, `/X`, `/T[:field]`, `/-C`, `/-N`, `/P`, `/Q`, `/R`; the variable `DIRCMD` |
| `copy` | `/Y`, `/-Y`; `a+b target` joins files; the variable `COPYCMD`; `con` as the target writes to the console also when the output is redirected (`copy a.txt con > out.txt` writes the file to the console and only the count of the copied files to `out.txt`) |
| `move` | `/Y`, `/-Y` |
| `del`, `erase` | `/P`, `/F`, `/S`, `/Q`, `/A[:attributes]` |
| `md`, `mkdir` | several levels at once |
| `rd`, `rmdir` | `/S`, `/Q` |
| `ren`, `rename` | wildcards in the new name (`ren *.txt *.bak`) |
| `mklink` | `/D`, `/H`, `/J`; with several switches `/J` wins over `/H` and `/H` over `/D`; another switch gives `Invalid switch - "x".`; a command without two operands writes `The syntax of the command is incorrect.` and its description to the standard error |
| `color` | `color bf`, `color f`, `color`; an operand that is no color writes the description of the command and leaves `ERRORLEVEL` as it is |
| `cd`, `chdir` | `/D` |

Every internal command and every built-in program describes its forms for the
switch `/?` (`dir /?`, `copy /?`, `where /?`); `cd`, `chdir`, `color`, `echo`
and `mklink` write the description in the layout of `cmd.exe`.

A command that is not internal is searched in the current directory and in
`PATH` with the extensions of `PATHEXT`. A batch file runs in the same process;
a program runs with the literal command line, the standard handles and the
current directory of the interpreter.

## Trash and undo

The file changes of `del`, `erase`, `copy`, `move`, `ren`, `rename`, `md`,
`mkdir`, `rd`, `rmdir` and `mklink` go through the file layer and the trash
of Nurt, so `nurt undo` reverses them after the batch file ended. Each change
is one operation of the log. The variable `NURT_CMD_TRASH=off` turns the
trash off for the process. The redirections `>` and `>>` and the changes that
a started program makes are not recorded.

## Exit codes

| Code | Meaning |
|---|---|
| the code of `exit` | `exit [code]` ended the interpreter |
| the ERRORLEVEL | the command or the batch file ended without `exit` |
| 9009 | the last command was not found |
| 255 | a line that cannot be parsed ended the batch file |

## Variables

| Variable | Effect |
|---|---|
| `NURT_CMD_TRASH` | `off` turns the trash of file changes off |
| `NURT_CMD_TRACE` | `1` writes every executed command to standard error as `+<depth> <text>` |
| `DIRCMD`, `COPYCMD` | default switches of `dir`, and of `copy` and `move` |
| `PROMPT`, `PATH`, `PATHEXT` | as in `cmd.exe` |

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
