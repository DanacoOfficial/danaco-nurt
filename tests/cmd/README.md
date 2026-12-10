<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           tests/cmd/README.md -->
<!-- Responsibility:   Documents Batch interpreter conformance corpus. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-04 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Batch interpreter conformance corpus

The corpus decides whether the batch interpreter of the crate `nurt-cmd`
behaves like `cmd.exe` of Windows 11. The behavior is specified in
[spec/cmd.md](../../spec/cmd.md). The expected results are recorded from the real
`cmd.exe` by [tools/cmd-oracle](../../tools/cmd-oracle/README.md) and committed
here. This document defines the layout of the corpus and the exact format of
every file.

## 1. Layout

```text
tests/cmd/
  README.md                  this document
  corpus/                    T1: cases of the phases and commands
    <area>/
      README.md              scope of the area
      <case>.cmd             the script of the case
      <case>.golden          the expected result (TOML, section 3)
      <case>.run.json        optional run settings (section 2.2)
      <case>.files/          optional files copied into the working directory
  cases/                     T2: tables of edge cases (section 4)
    strip_quotes.toml        target 40 cases
    modifiers.toml           target 120 cases
    set_arith.toml           target 150 cases
    for_f.toml               target 100 cases
    escapes.toml             target 80 cases
  units/                     tables of the unit tests of the crate nurt-cmd (section 4.6)
  open-scripts.toml          T3: scripts of open projects (section 5)
  bat-args.toml              T4: escaping of arguments of batch files (section 6)
```

The areas of `corpus/` are:

| Area | Content |
|---|---|
| `expansion` | phase 1 and phase 3: `%` forms, modifiers, substrings, replacements, delayed expansion |
| `parser` | phase 2: `^`, quotes, operators, blocks, redirections in the text, labels |
| `interpreter` | `set`, `set /a`, `if`, `goto`, `call`, `exit`, `setlocal`, `shift`, `echo`, `ERRORLEVEL` |
| `for` | all forms of `for` |
| `processes` | programs, `PATH` and `PATHEXT`, pipes, handles, `start` |
| `files` | `dir copy move del ren md rd type cd pushd popd mklink` |
| `system` | `ver title color cls pause prompt path date time vol assoc ftype chcp where find findstr sort more timeout choice clip` |
| `front-end` | command lines of the form `cmd /C`, `/K`, `/S`, `/V` and the other options |
| `callers` | command lines used by npm, Rust, Python, MSBuild and Visual Studio |

A case name is lower case ASCII with `-` between words and is unique within its
area. Every case has a `<case>.cmd` file and a `<case>.golden` file. The case files carry no producer header: a header line would change the
output of a script that runs with echo on. The files of `corpus/` are test data
and are kept byte for byte (`.gitattributes` keeps `.cmd` files with CRLF line
endings).

## 2. A case

### 2.1 Script

`<case>.cmd` is a batch file. A case that must run without echo starts with
`@echo off`. A case does not read the clock, the random number generator, the
volume serial number or the user name, because the result must be the same on
every run. A case does not wait for input: the standard input is empty (`NUL`)
unless `<case>.run.json` supplies it.

### 2.2 Run settings

`<case>.run.json` is optional. All members are optional.

| Member | Type | Default | Meaning |
|---|---|---|---|
| `args_raw` | string | `""` | the text written after the script name in the call, exactly as typed |
| `stdin` | string | `""` | the text of the standard input; line breaks as written |
| `command_line` | string | none | the command line that follows `cmd.exe`; the marker `{SCRIPT}` in it is replaced by the path `W\case\<case>.cmd` (areas `front-end` and `callers`) |
| `env_report` | list of strings | `[]` | names of the variables written to `[env]` of the golden file |
| `platform` | `"any"` or `"windows"` | `"any"` | `"windows"` for a case that needs the file system, processes or the registry; `"any"` cases run on every system |

In `command_line`, the characters `^ & | < >` appear only inside double quotes,
because the launcher that starts the process parses the line first; the recorder
doubles every `%`.

Example:

```json
{
  "args_raw": "one \"two three\" four",
  "env_report": ["RESULT", "COUNT"],
  "platform": "any"
}
```

### 2.3 Execution

The harness and the recorder run a case the same way.

1. A fresh directory `W` is created with two subdirectories: `W\case` (the
   working directory, called the case directory) and `W\meta`.
2. The files of `<case>.files/` are copied into `W\case`, then `<case>.cmd` is
   copied into `W\case` under its own name.
3. For a case with `command_line`, the program is started in `W\case` as
   `cmd.exe` followed by the command line (with `{SCRIPT}` replaced), with the
   standard input from `NUL` or `stdin`, and its standard output and standard
   error are captured separately. The exit code is the exit code of the process.
   `env` and `cwd` are not collected. The file `<case>.cmd` of such a case holds
   the script that the command line starts through `{SCRIPT}`, or the line
   `@exit /b 0` when the command line does not use it.
4. For a case with a script, the harness writes `W\meta\wrap.cmd` with these
   lines (CRLF line endings), where `<name>` is the case name and `<args>` is
   `args_raw`:

   ```bat
   @call "W\case\<name>.cmd" <args>
   @set "NURT_CASE_RC=%ERRORLEVEL%"
   @>"W\meta\cwd.txt" cd
   @>"W\meta\env.txt" set
   @exit %NURT_CASE_RC%
   ```

   and starts `cmd.exe /d /c "W\meta\wrap.cmd"` in `W\case`. The standard output
   and the standard error of the process are the output of the case; the lines
   of the wrapper are not shown because each one starts with `@`. The exit code
   is the exit code of the process. `cwd` is the content of `W\meta\cwd.txt` and
   `[env]` is taken from `W\meta\env.txt`. When the script ends the process with
   `exit` (without `/b`), the files `cwd.txt` and `env.txt` are not written; the
   golden file then has no `cwd` and no `[env]`, and the harness does not
   compare them.
5. The environment of the process is the environment of the runner. A script
   that depends on a variable sets it.

The wrapper is part of the definition: the state after the script is the state
after `call` returned, so the implicit `endlocal` at the end of the script has
already run.

## 3. Format of the `.golden` file

A golden file is a TOML document encoded in UTF-8 without a byte order mark, with
LF line endings. All strings are basic strings (double quotes) with the escapes
`\\`, `\"`, `\b`, `\t`, `\n`, `\f`, `\r` and `\uXXXX`. The keys appear in the
order of the table; the recorder writes them in this order.

| Key | Type | Required | Meaning |
|---|---|---|---|
| `source` | string | yes | `"oracle"` for a recording of `cmd.exe`; `"hand-written"` for an expected result written by hand from the known behavior of `cmd.exe` |
| `windows_build` | string | yes | the version of Windows of the recording, for example `"10.0.26100.4349"`; `""` for a hand-written file |
| `codepage` | integer | yes | the OEM code page that was active when the case started, for example `437` |
| `exit_code` | integer | yes | the exit code of the process, as a signed 32-bit number |
| `stdout` | string | yes | the standard output decoded with `codepage`, including every `\r\n`, after the normalization below |
| `stderr` | string | yes | the standard error, in the same form |
| `cwd` | string | no | the current directory after the script, after the normalization below |
| `[env]` | table | no | the variables named in `env_report`, as they are after the script |

Rules:

1. The values of `[env]` are strings. A variable that is not defined after the
   script is absent from the table. The table is absent when `env_report` is
   empty. The keys keep the spelling of `env_report`;
   the names are compared without regard to case.
2. A key that is not a bare TOML key (a name with a character other than letters,
   digits, `_` and `-`) is written as a quoted key.
3. The harness compares `exit_code`, `stdout`, `stderr`, `cwd` and every variable
   of `[env]` for equality. The comparison of `cwd` and of `[env]` is skipped when
   the key is absent. Extra variables in the actual environment are not compared.
4. When the output has bytes that the code page cannot decode, the case is not
   accepted into the corpus; the recorder reports it and writes no file.

### 3.1 Normalization of the case directory

The case directory `W\case` differs on every run. The recorder replaces every
occurrence of its full path, matched without regard to case, by the marker
`{CASE_DIR}` in `stdout`, `stderr`, `cwd` and in the values of `[env]`. The path
is replaced without its trailing `\`: `W\case\a.txt` becomes `{CASE_DIR}\a.txt`
and `W\case` becomes `{CASE_DIR}`. The harness does the inverse before the
comparison: it replaces `{CASE_DIR}` in the golden file by the case directory of
its own run. No other part of the output is normalized. A case whose real output
contains the text `{CASE_DIR}` is not accepted.

A case does not print a path outside the case directory: the temporary
directory, the user profile and the location of the repository differ between
machines.

### 3.2 Example

The case `corpus/expansion/percent-basic.cmd`:

```bat
@echo off
set x=1
echo value %x%
echo dir %CD%
```

has the golden file `corpus/expansion/percent-basic.golden`:

```toml
source = "hand-written"
windows_build = ""
codepage = 437
exit_code = 0
stdout = "value 1\r\ndir {CASE_DIR}\r\n"
stderr = ""
cwd = "{CASE_DIR}"

[env]
x = "1"
```

with `"env_report": ["x"]` in `percent-basic.run.json`.

### 3.3 Hand-written files

A hand-written file has `source = "hand-written"` and `windows_build = ""`. The
recording replaces it with `source = "oracle"`. When the recording differs from
the hand-written file in a value other than `source` and `windows_build`, the
recording is the truth, and the difference is a finding about the specification:
`spec/cmd.md` is corrected in the same change.

## 4. Tables of edge cases (T2)

Each table is one TOML file in `cases/`. The file starts with these keys:

| Key | Type | Meaning |
|---|---|---|
| `table` | string | the name of the table, equal to the file name without extension |
| `target` | integer | the number of cases the table is to hold when complete |
| `source` | string | `"oracle"` or `"hand-written"`, as in section 3 |
| `windows_build` | string | as in section 3 |

followed by the cases as `[[case]]` tables. The key `id` is required in every
case, unique in the table, with the table prefix and a three-digit number
(`sq-001`). A string value that contains a line break uses `\r\n`. A path in a
case is a Windows path relative to the case directory unless the case says
otherwise; the marker `{CASE_DIR}` has the meaning of section 3.1 in every
string of a case.

A table holds the cases written so far, and `target` is the number the table has
when it is complete. The test that reads the table does not fail on a table with
fewer cases than `target`; the test of the repository checks that every `id` is
unique and that the number of cases is not above `target`. The change that
implements the feature a table covers adds the missing cases.

### 4.1 `strip_quotes.toml` (target 40)

Tests the rule of section 2.2 of the specification, function
`strip_quotes(cmdline, s_flag)`.

| Key | Type | Required | Meaning |
|---|---|---|---|
| `id` | string | yes | `sq-NNN` |
| `input` | string | yes | the text after `/C` or `/K` |
| `s_flag` | boolean | yes | whether `/S` was given |
| `files` | list of strings | no | files that exist, empty, relative to the working directory of the evaluation; they may be in subdirectories |
| `expected` | string | yes | the text that the function returns |

```toml
table = "strip_quotes"
target = 40
source = "hand-written"
windows_build = ""

[[case]]
id = "sq-001"
input = "\"app dir\\run.exe\" /x"
s_flag = false
files = ["app dir\\run.exe"]
expected = "\"app dir\\run.exe\" /x"

[[case]]
id = "sq-002"
input = "\"echo a\""
s_flag = false
expected = "echo a"

[[case]]
id = "sq-003"
input = "\"app dir\\run.exe\" /x"
s_flag = true
files = ["app dir\\run.exe"]
expected = "app dir\\run.exe /x"
```

### 4.2 `modifiers.toml` (target 120)

Tests the modifiers of section 4.4 of the specification and the forms `%~dp0`,
`%~$PATH:1` and the loop variable `%%~fi`. The case is evaluated in a script
that is `@echo off` followed by `echo <template>`; `expected` is the text that
follows `echo `.

| Key | Type | Required | Meaning |
|---|---|---|---|
| `id` | string | yes | `md-NNN` |
| `template` | string | yes | the text that is expanded, for example `[%~dp1]`; it contains no `&`, `\|`, `<` or `>` |
| `script` | string | no | the path under which the script is run (`%0`); default `{CASE_DIR}\t.cmd` |
| `args` | list of strings | no | the arguments `%1`, `%2`, and so on, each exactly as it is written on the command line, with its own quotes; the harness joins them with single spaces and adds no quotes; default `[]` |
| `files` | list of tables | no | files that exist; each table has `path` (string) and optional `size` (integer, the number of bytes) and `attributes` (a string of the letters `a`, `h`, `r`, `s`) |
| `for_variable` | table | no | `{ name = "i", value = "..." }`: the line is `for %%i in ("value") do echo <template>`, with the loop variable written as `%%i` in the template |
| `expected` | string | yes | the expanded text |

```toml
[[case]]
id = "md-001"
template = "[%~dp1][%~n1][%~x1]"
args = ["\"C:\\dir one\\file.name.txt\""]
expected = "[C:\\dir one\\][file.name][.txt]"
```

### 4.3 `set_arith.toml` (target 150)

Tests `set /a` (section 4.3 of the specification).

| Key | Type | Required | Meaning |
|---|---|---|---|
| `id` | string | yes | `ar-NNN` |
| `expr` | string | yes | the text after `set /a`, as in a batch file |
| `env_in` | table | no | variables defined before the command |
| `stdout` | string | no | the standard output; default `""` |
| `stderr` | string | no | the standard error; default `""` |
| `errorlevel` | integer or `"nonzero"` | no | `ERRORLEVEL` after the command; default `0`; `"nonzero"` accepts every value other than 0 and is used until the oracle records the number |
| `env_out` | table | no | variables that have these values afterwards |

```toml
[[case]]
id = "ar-001"
expr = "x=7*6"
env_out = { x = "42" }

[[case]]
id = "ar-002"
expr = "1/0"
stderr = "Division by zero error.\r\n"
errorlevel = "nonzero"
```

### 4.4 `for_f.toml` (target 100)

Tests `for /f` with `tokens`, `delims`, `skip`, `eol` and `usebackq`.

| Key | Type | Required | Meaning |
|---|---|---|---|
| `id` | string | yes | `ff-NNN` |
| `options` | string | no | the text of the options in quotes, without the quotes; default none |
| `source` | string | yes | `"file"` (the lines of `input_lines` are in the file `in.txt`), `"string"` (the first element of `input_lines` is the quoted text) or `"command"` (the first element is the command in apostrophes) |
| `input_lines` | list of strings | yes | the input lines without line breaks |
| `usebackq` | boolean | no | whether `usebackq` is among the options; default `false` |
| `variable` | string | no | the first loop variable; default `"a"` |
| `body` | string | yes | the command of `do`, for example `echo [%%a][%%b]`, with the loop variables written as `%%` |
| `expected_lines` | list of strings | yes | the lines of the standard output, without line breaks |
| `errorlevel` | integer | no | default `0` |

```toml
[[case]]
id = "ff-001"
options = "tokens=1,3 delims=,"
source = "file"
input_lines = ["a,b,c", "d,e,f"]
body = "echo [%%a][%%b]"
expected_lines = ["[a][c]", "[d][f]"]
```

### 4.5 `escapes.toml` (target 80)

Tests the characters `^`, `!`, `%`, `&`, `|`, `<`, `>`, `(`, `)` and quotes in
phases 1 to 3.

| Key | Type | Required | Meaning |
|---|---|---|---|
| `id` | string | yes | `es-NNN` |
| `line` | string | yes | one batch line; it is the only line after `@echo off` |
| `delayed` | boolean | no | whether the script starts with `setlocal EnableDelayedExpansion`; default `false` |
| `env_in` | table | no | variables defined before the line |
| `stdout` | string | no | the standard output; default `""` |
| `stderr` | string | no | the standard error; default `""` |
| `errorlevel` | integer or `"nonzero"` | no | default `0` |

```toml
[[case]]
id = "es-001"
line = "echo a^&b"
stdout = "a&b\r\n"

[[case]]
id = "es-002"
line = "echo hi^!"
delayed = true
stdout = "hi!\r\n"
```

### 4.6 Unit tables of the crate (`units/`)

The directory `units/` holds tables read by the unit and integration tests of
the crate `crates/nurt-cmd` (for example `set-a.toml`, `strip-quotes.toml`,
`for-f.toml`, `modifiers.toml`, `percent.toml`, `escapes.toml`). They test one
function of the crate without starting a script, so they need no recording
and no Windows runner. Each file documents its own fields in its header. The
tables of `cases/` (T2) are run as scripts by the harness and are the ones
the oracle records; a value in `units/` that disagrees with a recording in
`cases/` or `corpus/` is corrected to the recording.

## 5. Scripts of open projects (T3)

`open-scripts.toml` lists the batch files of open projects that the interpreter
must run like `cmd.exe`. The files are not stored in the repository: a CI step
downloads each one from `url`, checks `sha256` and runs it with a stand-in for
the tools it starts (a program that writes its arguments). The file starts with
the same keys as a table of section 4 (`table = "open_scripts"`) and has one
`[[script]]` table per file.

| Key | Type | Meaning |
|---|---|---|
| `id` | string | `os-NNN` |
| `project` | string | the project |
| `path` | string | the path of the file in the repository of the project |
| `ref` | string | the tag of the version that is used |
| `url` | string | the address of the raw file at `ref` |
| `license` | string | the SPDX name of the license of the project |
| `sha256` | string | the SHA-256 of the file as lower case hexadecimal; `""` until the first CI download fills it |
| `verified` | boolean | `true` when the address was checked to exist |
| `note` | string | the arguments and the stand-in used for the run |

A file is downloaded only for the run. The licenses in the list (Apache-2.0, MIT,
BSD-3-Clause) permit the use; the files are not redistributed.

## 6. Escaping of arguments (T4)

`bat-args.toml` lists command lines that a program writes when it starts a batch
file, with the arguments that the batch file then sees. The cases are written
independently from the tests of the Rust project for arguments of batch files
(`windows-bat-args`, license MIT OR Apache-2.0), whose subject is the same.

| Key | Type | Meaning |
|---|---|---|
| `id` | string | `ba-NNN` |
| `command_line` | string | the command line of the call, for example `cmd.exe /e:ON /v:OFF /d /c "t.bat" "a b"` |
| `expected_args` | list of strings | the values of `%1`, `%2`, and so on, with the quotes as they are |
| `expected_star` | string | the value of `%*` |

## 7. Running

The crate `nurt-cmd` reads the corpus with the integration tests of
`crates/nurt-cmd/tests`. The cases with `platform = "any"` run on Linux, macOS
and Windows; the cases with `platform = "windows"` run on Windows. The files
`.golden` are recorded with `tools/cmd-oracle/record.cmd` on a Windows runner
(see its README).

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
