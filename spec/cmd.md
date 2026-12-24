<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           spec/cmd.md -->
<!-- Responsibility:   Documents Batch interpreter (cmd). -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-23 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Batch interpreter (cmd)

This specification defines the behavior of the batch interpreter of Nurt: the
program that runs `.bat` and `.cmd` files and the command lines of the form
`cmd /C`, `cmd /K` and `cmd /R`. The reference behavior is that of `cmd.exe` of
Windows 11. The crate `nurt-cmd` implements this specification. The test corpus
that decides conformance is described in `tests/cmd/README.md`; the recording of
its expected results is described in `tools/cmd-oracle/README.md`.

## 1. Scope and conventions

1. The interpreter is selected by the name of the executable (`cmd`, `cmd.exe`),
   by the subcommand `nurt cmd`, or by the variable `NURT_PERSONALITY=cmd`. The
   exit code of the process is the status of the last command (section 5.5),
   without mapping to the exit codes of Nurt.
2. The rules below are normative. A statement marked **[oracle]** is the
   expected behavior of `cmd.exe` that is confirmed or corrected by the recording
   of `tools/cmd-oracle`; until the recording is committed, the statement is the
   best known behavior and the corpus file that covers it carries
   `source = "hand-written"`.
3. Messages of the interpreter are English and do not depend on the locale of the
   system. Error messages are written to the standard error stream with the text
   of `cmd.exe` and set `ERRORLEVEL`.
4. Paths are Windows paths: `\` separators, drive letters, `\\server\share` and
   the prefix `\\?\`. The path convention of Nurt (`/`) does not apply inside the
   interpreter; a `/` in a command argument is an option character as in
   `cmd.exe`.
5. The code and the text of Wine and ReactOS are not used as a source. Behavior
   is taken from the documentation of the commands (`cmd /?`, `<command> /?`)
   and from recordings of the real program.
6. Names of commands, options and variables are not case sensitive unless a rule
   states otherwise.

## 2. Command line

### 2.1 Options

The options are not case sensitive. The prefix `-` is not accepted (`-c` is not
an option). Options are read from the left up to `/C`, `/K` or `/R`; the rest of
the line after that option is the command text and is not split into options.

| Option | Type | Default | Effect |
|---|---|---|---|
| `/C text` | option and rest of line | none | runs the text and ends; the exit code is the status of the last command (section 5.5) |
| `/K text` | option and rest of line | none | runs the text and stays in the interactive session |
| `/R text` | option and rest of line | none | synonym of `/C` |
| `/S` | flag | off | changes the processing of quotes after `/C` or `/K` (section 2.2) |
| `/Q` | flag | off | starts with `echo off` |
| `/D` | flag | off | does not run the commands in the value `AutoRun` of the registry. Without it, the commands of `HKEY_LOCAL_MACHINE` and then those of `HKEY_CURRENT_USER` (key `Software\Microsoft\Command Processor`) run first. The values `EnableExtensions` and `DelayedExpansion` of the same keys give the defaults of `/E` and `/V`; the user wins over the machine |
| `/A` | flag | on | output of internal commands in the code page of the console |
| `/U` | flag | off | output of internal commands to files and pipes in UTF-16LE |
| `/T:fg` | color code | none | sets the colors of the console as the command `color` |
| `/E:ON`, `/E:OFF` | switch | `ON` | command extensions |
| `/F:ON`, `/F:OFF` | switch | `OFF` | file name completion in the interactive session |
| `/V:ON`, `/V:OFF` | switch | `OFF` | delayed expansion |
| `/X`, `/Y` | flag | none | synonyms of `/E:ON` and `/E:OFF` |
| `/?` | flag | none | prints the help text of `cmd /?` and ends with the exit code 0 |

Without `/C`, `/K` and `/R` the interpreter starts an interactive session. An
unknown option is ignored as in `cmd.exe` when it appears before the command
text. The `/E`, `/F` and `/V` switches have the forms `/E:ON`, `/E:OFF`
(a missing value means `ON`), and affect the whole run until a `setlocal`
changes them for a scope.

### 2.2 Quote processing after /C and /K

Let `text` be the command text that follows `/C` or `/K`, and `s` the presence of
the `/S` flag. The interpreter removes quotes from `text` as follows.

1. If `s` is absent and all of the following hold, `text` is used unchanged:
   (a) `text` contains exactly two `"` characters; (b) none of the characters
   `& < > ( ) @ ^ |` is between them; (c) the text between them contains a
   whitespace character; (d) the text between them names an existing executable
   file.
2. Otherwise, if the first character of `text` is `"`, that first character is
   removed and the last `"` of `text` is removed; the text after the last quote
   is preserved. If the first character is not `"`, `text` is used unchanged.
3. With `s` present, only the rule 2 applies, whether or not the conditions of
   the rule 1 hold.

The condition (d) is evaluated by the function that applies the rules, with the
file system: a name with a path is looked up as written, a name without a path
in the current directory and then in the directories of `PATH`, with the
extensions of `PATHEXT` (section 7). Leading whitespace of `text` is part of
`text` **[oracle]**. The table `tests/cmd/cases/strip_quotes.toml` holds the
cases of this rule; a case lists the files that exist in the working directory
of the evaluation.

### 2.3 Invocation by other programs

The following invocations must work without change of the calling program:

| Caller | Command line |
|---|---|
| Rust `std::process::Command` for a batch file | `cmd.exe /e:ON /v:OFF /d /c "file.bat" arguments` |
| Node.js `child_process.exec` and npm scripts | `%COMSPEC% /d /s /c "command"` |
| Python `subprocess` with `shell=True` | `%COMSPEC% /c "command"` |
| Visual Studio Developer Command Prompt | `%comspec% /k "...\VsDevCmd.bat" arguments` |
| MSBuild task `Exec` | a temporary `.cmd` file run through the interpreter |
| CMake, make, Gradle, Maven, Java `Runtime.exec` | `cmd /c command` and `cmd.exe /c command` |

Arguments reach the interpreter as the raw command line of the process, not as
the parsed argument vector, so that the rules of section 2.2 see the quotes as
the caller wrote them.

## 3. Processing of a line

### 3.1 Phases

A line is processed by the phases below. The numbers identify the phases in the
structure of the crate; section 3.9 states the observable order of the phases 3
and 4.

| Phase | Task |
|---|---|
| 0 | reading of a logical line, joining of continued lines and of blocks |
| 1 | percent expansion |
| 2 | analysis of special characters and quotes, recognition of statements |
| 3 | delayed expansion |
| 4 | substitution of the variable of a `for` loop |
| 5 | display of the line when echo is on |
| 6 | opening of redirections and pipes |
| 7 | execution of an internal command, a batch file or an external program |

### 3.2 Phase 0: reading

1. The bytes of the file are decoded with the active code page (section 8).
   Lines end with LF or CRLF. A line that ends in the middle of a block belongs
   to the logical line of the block.
2. A `^` as the last character of a line (before the line break) joins the next
   line to the current one; the `^` and the line break are removed, and the first
   character of the next line is taken literally.
3. A logical line that begins a block `(` continues up to the matching `)`. The
   interpreter reads and percent-expands every physical line of the block before
   it runs the first command of the block.
4. A line that begins with `:` (after optional whitespace) is a label. The
   label name is the text up to the first whitespace, `=`, `,` or `;`; labels are
   not case sensitive. A line that begins with `::` is a comment. A label that
   appears twice resolves to the first occurrence.
5. The index of labels is built before the first command runs, but a `goto`
   that looks for a label in a file that cannot be read again fails as
   `cmd.exe` does.
6. A line longer than 8191 characters after phase 1 is rejected (section 9).

### 3.3 Phase 1: percent expansion

The rules apply to the text of one physical line, from left to right, in batch
files. The interactive session differs only where noted.

| Form | Result |
|---|---|
| `%%` | one `%` (in the interactive session `%%` stays unchanged) |
| `%0` to `%9` | the argument of that index; empty when absent; `%0` is the name used to run the file, or `:label` after `call :label` |
| `%*` | all arguments from the first one, as written; not changed by `shift` |
| `%~modifiers` followed by `0`-`9` or a loop variable | the path modifiers of section 4.4 |
| `%name%` | the value of the variable; a missing variable gives empty text in a batch file and stays unchanged in the interactive session |
| `%name:old=new%` | the value with every occurrence of `old` replaced by `new` (case insensitive); an empty `new` deletes `old` |
| `%name:*old=new%` | the text up to and including the first `old` is replaced by `new` |
| `%name:~n,m%` | the substring that starts at `n` with the length `m`; a negative `n` counts from the end; a negative `m` leaves that many characters off the end; `%name:~n%` runs to the end |

Further rules:

1. A digit after `%` is always an argument reference; `%1abc` is the first
   argument followed by `abc`.
2. A single `%` that does not form a valid reference is removed in a batch file
   **[oracle]**.
3. The expansion does not depend on quotes or on `^`; it applies also to the text
   of `rem` and to labels.
4. The name of the variable ends at the next `%`; the characters between the two
   `%` are the name, with the optional `:` form after it. A name that contains no
   variable and no valid form gives empty text.
5. The result of one expansion is not scanned again in this phase.
6. `%~` modifiers on `%0` use the full path of the batch file, also in a frame of
   `call :label`, until `shift` moves another argument to `%0`.

### 3.4 Phase 2: special characters and statements

1. Outside quotes the characters `& | < > ( ) ^` are special; inside a pair of
   `"` they are literal. A `"` toggles the quote state; an unpaired `"` extends
   the quote state to the end of the line.
2. The character `^` outside quotes makes the next character literal. A `^` as
   the last character of a line is handled in phase 0. Inside quotes `^` is
   literal.
3. Delimiters between a command name and its arguments are space, tab, `,`, `;`
   and `=`.
4. The keywords `if`, `for` and `rem` are recognized only at the start of a
   command: at the start of the line, after `&`, `&&`, `||`, `|`, after `(` and
   after `@` that begins a command. A command name with a leading `@` suppresses
   the display of that command (phase 5).
5. Operators and their binding, from the strongest: redirections of one command,
   `|`, then `&&` and `||` with equal binding from left to right, then `&`
   **[oracle]**. `a & b && c` is `a & (b && c)`.
6. `&&` runs the right side when the left side ends with the status 0; `||`
   when it ends with another one (section 5.5).
7. The text after `rem` up to the end of the logical line is a comment: the
   operators `& | < >` in it are not parsed **[oracle]**.
8. A block `( ... )` contains commands separated by line breaks or `&`; a `)`
   closes the block only where a command may begin or follow a command
   (unquoted and not escaped). A `)` where a command may begin and no block is
   open makes the rest of the line a comment.
9. A logical line that cannot be parsed produces `text was unexpected at this
   time.`, or `The syntax of the command is incorrect.` when the line ends too
   early. A batch file ends there with `ERRORLEVEL` and exit code 255; after `/C`
   the exit code is 1.

### 3.5 Phase 3: delayed expansion

Delayed expansion is on after `setlocal EnableDelayedExpansion` or `cmd /V:ON`
and off by default.

1. `!name!`, `!name:old=new!` and `!name:~n,m!` are expanded with the same
   rules as in phase 1, but when the command runs, so they see assignments made
   earlier in the same block or the same logical line.
2. `^!` yields a literal `!`; the caret is removed in the same step. In text
   that is inside quotes `^` is literal and `!` is still special.
3. A `!` that has no closing `!` in the line is removed. An unknown variable gives
   empty text.
4. Delayed expansion is applied to the text of the command after phase 2 split
   the line, so characters that came from the value of a variable are not
   special for phase 2.
5. With delayed expansion off, `!` is an ordinary character.

### 3.6 Phase 4: variable of a for loop

In the body of `for`, the references `%%v` and `%%~modifiersv` (in a file; `%v`
in an interactive session) are replaced by the current value of the loop
variable. The variable name is one character and is case sensitive. A reference
outside a loop with that name is left as written after phase 1 removed one `%`.

### 3.7 Phase 5: display

When echo is on, the interpreter writes an empty line, the prompt and the command
before each logical line of a batch file and before each run of the body of `for`,
also after `/C`. A block is displayed once, as a whole. A command that begins with
`@` is not displayed; inside a displayed command its place stays empty, except
for the body of `for`, which is displayed with its `@`. The
prompt is the expansion of the variable `PROMPT` (default `$P$G`), for example
`C:\work>`.

The displayed text is written back from the analysis of the line after phases 1
and 4, before delayed expansion:

| Command | Displayed form |
|---|---|
| `echo a` | the name and the arguments, then a blank; a command without arguments has no blank |
| `echo a>x.txt` | `echo a 1>x.txt `: the redirections follow the arguments, each with its handle |
| `echo a&echo b` | `echo a  & echo b ` |
| a block of several lines | `(`, each command on a line of its own, `) ` |
| `if /i a==b echo c` | `if /I a == b echo c `; the operators in upper case |
| `for /l %%i in (1,1,2) do …` | `for /L %i in (1 1 2) do …`; the set of `/F` stays as written |

### 3.8 Phases 6 and 7: redirections, pipes, execution

1. Redirections `<`, `>`, `>>`, `n>`, `n>>`, `n<`, `>&n`, `<&n` with handles 0 to 9
   are opened from left to right before the command runs. The names `nul`,
   `con`, `aux`, `prn`, `com1` to `com9` and `lpt1` to `lpt9` are device names
   in every directory and with any extension.
2. A redirection that cannot be opened prints the system message (`The system
   cannot find the path specified.`, `Access is denied.`, or `The process cannot
   access the file because it is being used by another process.`), skips the
   command and gives the status 1; `ERRORLEVEL` does not change.
3. Of several redirections of one handle only the last one is opened, in its own
   place: `echo a>x>y` creates only `y`, and `>x 2>&1 >y` leaves the errors on the
   standard output of the caller.
4. A redirection may stand anywhere in the command, including before the command
   name. `echo a>file` writes `a` and a line break; a digit directly before the
   operator is a handle number when it is the last character of the preceding
   token.
5. A pipe `a | b` connects the standard output of `a` to the standard input of
   `b`. Each side runs in its own context: an internal command runs in a thread
   of the interpreter with a copy of the environment, a program runs in a process.
   Changes of the environment and of the current directory do not survive the pipe.
   The `ERRORLEVEL` of the pipe is the value of its last command.

   A side that is not a program is written back as text and read again as a line
   after `/C`, as `cmd.exe` does by starting itself. So `echo a^^b| sort` gives
   `ab`; delayed expansion applies to a single command and not to a block; each
   command of a block is followed by a blank (`(echo a)| sort` gives `a `); echo is
   on, so the body of `for` is displayed unless it begins with `@`; `goto` and
   `call :label` do not reach the labels of the file. Three commands work here
   although `cmd.exe` breaks them: `if errorlevel`, `if exist` and `rem` in a block.
6. Phase 7 resolves the command name in this order: internal command; file in the
   current directory; directories of `PATH`; extensions of `PATHEXT` (section 7).

### 3.9 Observable order of phases 3 and 4

For one command, the substitution of the loop variable (phase 4) is applied
before the delayed expansion (phase 3). A `!` that comes from the value of a loop
variable is therefore subject to delayed expansion **[oracle]**. The numbering of
the phases follows the structure of the implementation and does not define the order of application.

## 4. Variables

### 4.1 Environment

| Element | Behavior |
|---|---|
| names | not case sensitive; the spelling of the first assignment is kept; `set` without arguments lists variables sorted alphabetically without regard to case |
| environment block of a child | sorted as the system sorts it, and includes the hidden variables of the current directories (`=C:`) |
| `set x=value` | everything after the first `=` is the value, including leading and trailing spaces; spaces before the `=` belong to the name |
| `set "x=value"` | the text after the last `"` of the line is ignored |
| `set x=` | deletes the variable |
| `set prefix` | lists variables whose name begins with `prefix`; `ERRORLEVEL` 1 when none |
| `set /p x=prompt` | writes the prompt without the blanks at its start and without quotes around it, and reads one line from standard input; on end of input the variable is not changed and `ERRORLEVEL` is 1 |
| value length | up to 32767 characters; a longer value is an error as in `cmd.exe` |

### 4.2 Dynamic variables

A dynamic variable is computed at every read unless the user defined a variable
of that name.

| Name | Value |
|---|---|
| `CD` | the current directory without a trailing `\` except for a root |
| `DATE` | the short name of the day and the date in the short format of the user, with two digits for day and month, for example `Wed 12/23/2026` or `śr. 23.12.2026` |
| `TIME` | the current time `H:MM:SS.cc` with the separators of the user; a blank replaces the leading zero of the hour |
| `RANDOM` | an integer from 0 to 32767 |
| `ERRORLEVEL` | the current exit code as decimal text |
| `CMDEXTVERSION` | `2` |
| `CMDCMDLINE` | the original command line of the interpreter |
| `HIGHESTNUMANSIVERSION` | the value recorded by the oracle for Windows 11 (`windows_build` of the golden file) |

The hidden variables `=C:` (one per drive), `=ExitCode` and `=ExitCodeAscii` keep
the current directory of each drive and the last code of `exit`.

### 4.3 Arithmetic: set /a

1. The arithmetic is on 32-bit signed integers. The operators, from the strongest
   to the weakest: `( )`; `! ~ -` (unary); `* / %`; `+ -`; `<< >>`; `&`; `^`; `|`;
   `= += -= *= /= %= &= ^= |= <<= >>=`; `,`.
2. Numbers are decimal, octal (leading `0`) or hexadecimal (`0x`). A name in the
   expression is a variable; an unset variable is 0; the text of a variable is
   read as a number. In a batch file `%` is the operator written as `%%`.
3. Overflow wraps around. `/` and `%` truncate toward zero.
4. An error is written to standard error and sets `ERRORLEVEL`:

   | Message | `ERRORLEVEL` |
   |---|---|
   | `Unbalanced parenthesis.` | 1073750988 |
   | `Missing operand.` | 1073750989 |
   | `Missing operator.` | 1073750990 |
   | `Invalid number.  Numeric constants are either decimal (17),` and a second line `hexadecimal (0x11), or octal (021).` | 1073750991 |
   | `Invalid number.  Numbers are limited to 32-bits of precision.` | 1073750992 |
   | `Divide by zero error.` | 1073750993 |

5. Without `/a` the text is not evaluated. After `/C` and in the interactive
   session the final value is written without a line break; a batch file writes
   nothing.
6. The result of the last evaluated expression is the value of `set /a`.

The cases of the table `tests/cmd/cases/set_arith.toml` define the expected
results.

### 4.4 Path modifiers

The modifiers apply to `%0` to `%9`, to the loop variables and to the form
`%~$NAME:n`. They may be combined; the order of the parts in the result is the order of
the rows below (`a`, `t`, `z` first as the attribute, time and size fields,
then the path parts), as recorded by the oracle **[oracle]**.

| Modifier | Result |
|---|---|
| `~` alone | the value with surrounding quotes removed |
| `f` | the full path |
| `d` | the drive letter and colon |
| `p` | the path without the drive and without the file name, with the trailing `\` |
| `n` | the file name without the extension |
| `x` | the extension with the leading dot |
| `s` | the short (8.3) form of the path; applies to `f`, `d`, `p`, `n`, `x` |
| `a` | the attributes in the form `d--a--------` |
| `t` | the last write time |
| `z` | the size in bytes |
| `$NAME:` | the first match of the argument in the directories of the variable `NAME`, as a full path; empty when absent |

A modifier that needs the file system (`a`, `t`, `z`, `s`, `$NAME:`) yields empty
text for a missing file. The modifiers `f`, `d`, `p`, `n`, `x` are computed from
the text and need no file. The cases of `tests/cmd/cases/modifiers.toml` define
the expected results.

### 4.5 Arguments and shift

`shift` moves every argument one position to the left, so `%0` receives `%1`.
`shift /n` moves the arguments from position `n` (0 to 8) only, so `shift /1` keeps
`%0`; another operand gives
`Invalid parameter to SHIFT command`. `%*` is not changed.

### 4.6 setlocal and endlocal

1. `setlocal` pushes a snapshot of the environment, of the current directories of
   all drives and of the switches for command extensions and delayed expansion.
   `endlocal` pops it and restores the state.
2. The options are `EnableExtensions`, `DisableExtensions`,
   `EnableDelayedExpansion` and `DisableDelayedExpansion`.
3. The end of a batch file, or the return from a `call :label` frame, runs an
   implicit `endlocal` for each `setlocal` made in that file or frame.
4. `endlocal & set x=%y%` takes the value of `y` at the time of reading the line,
   so the value survives the restore (phase 1 runs before the `endlocal`).
5. `setlocal` more than 32 levels deep fails as `cmd.exe` fails.
6. Outside a batch file (after `/C` and in the interactive session) `setlocal` and
   `endlocal` have no effect.

### 4.7 Command extensions off

`/E:OFF`, `/Y`, the registry and `setlocal DisableExtensions` turn the command
extensions off. Then:

1. the dynamic variables of section 4.2 and the modifiers `%~` are not expanded;
2. `assoc`, `color` and `ftype` are not internal commands;
3. `set` without `=` is an error of syntax, `/a` and `/p` are part of a name;
4. `md` needs the directory above; `cd` takes only the first word and refuses `/d`;
5. `call :label`, `if /i`, `for` with a switch, `date /t`, `time /t` and `pushd` with
   a share path are refused with the messages of `cmd.exe`; `shift` ignores its
   operand.

## 5. Statements

### 5.1 if

| Form | Condition |
|---|---|
| `if [/I] [not] a==b` | the texts are equal, with quotes as part of the text; `/I` ignores case |
| `if [/I] [not] a OP b` | with `OP` one of `EQU NEQ LSS LEQ GTR GEQ`; a numeric comparison when both operands are decimal, octal or hexadecimal numbers, otherwise a string comparison |
| `if [not] exist path` | the path exists; wildcards are allowed |
| `if [not] defined name` | the variable is defined |
| `if [not] errorlevel n` | `ERRORLEVEL` is greater than or equal to `n` |
| `if [not] cmdextversion n` | the version of extensions is greater than or equal to `n` |

An `else` belongs to the `if` when it follows the closing `)` of the true branch
on the same logical line (`) else (`) or follows the single command of the true
branch on the same line. A `else` on a new line is not recognized and is
executed as a command.

### 5.2 for

| Form | Items |
|---|---|
| `for %v in (set) do command` | words of the set, with wildcards expanded to existing file names |
| `for /d %v in (set)` | directory names that match the wildcards |
| `for /r [path] %v in (set)` | the files that match the set in the tree below the path (current directory by default); a set item without wildcards is returned for every directory |
| `for /l %v in (start,step,end)` | the integers from `start` to `end` inclusive |
| `for /f ["options"] %v in (file-set)` | the lines of the files |
| `for /f ["options"] %v in ("text")` | the lines of the text |
| `for /f ["options"] %v in ('command')` | the output lines of the command run as `cmd /C command` in a child process with the standard output captured |

The options of `for /f` are `eol=c`, `skip=n`, `delims=chars`, `tokens=x,y,m-n,*`
and `usebackq`. With `usebackq`, the command is in backquotes, a file name may be
in double quotes, and the text is in single quotes. The first token goes to the
named variable; the next tokens go to the following letters in the order of the
alphabet. An empty line is skipped. The default delimiters are space and tab.
The table `tests/cmd/cases/for_f.toml` defines the results.

### 5.3 goto and call

1. `goto label` continues at the first line of the file that is the label; a
   label with a trailing text after a space is matched on the first word. `goto
   :eof` ends the current batch file or `call` frame.
2. A missing label prints `The system cannot find the batch label specified -
   label` and ends the current batch file with `ERRORLEVEL` 1. Outside a batch
   file `goto` does nothing and has the status 1, and `call :label` writes
   `Invalid attempt to call batch label outside of batch script.`
3. `call :label args` runs the label in a new frame with its own `%0` to `%9`;
   `exit /b` or the end of the file returns to the caller. `call file args` runs
   a batch file in a new frame in the same process. `call command` runs the
   command after a second percent expansion.
4. A batch file named without `call` replaces the rest of the current file: the
   current file does not continue after the named file ends.
5. The depth of nested `call` frames is limited (section 9).

### 5.4 exit

`exit [/b] [code]` ends the interpreter. `exit /b` ends the current batch file or
`call` frame and sets `ERRORLEVEL` to `code` (the current value when omitted).
`exit` without `/b` ends the process with `code`, and with the current value when
`code` is omitted.

### 5.5 ERRORLEVEL

A command leaves two values. `ERRORLEVEL` is read by the dynamic variable
`%ERRORLEVEL%` (unless the user defined a variable of that name) and by
`if errorlevel n`, which tests for a value greater than or equal to `n`. The status
is what `&&` and `||` test and what the interpreter returns as its exit code. An
external program sets both to its exit code as a 32-bit signed number. They differ
in these cases:

| Case | `ERRORLEVEL` | Status |
|---|---|---|
| success of a command that leaves `ERRORLEVEL` (section 6.3) | unchanged | 0 |
| `rd` fails | unchanged | the error code of Windows: 2 no directory, 3 no directory above, 145 not empty, 267 a file |
| `popd` with an empty stack | unchanged | 1 |
| `goto :eof`, `exit /b` without a code | unchanged | 0 |
| a command that is not found | 9009 | 1 |
| a line after `/C` that cannot be parsed | 255 | 1 |
| `start /wait` | the exit code of the program | 0 |

`call` sets both values: after a batch file or a label to its `ERRORLEVEL`, after
another command to its status.

## 6. Commands

### 6.1 Internal commands

The interpreter runs these commands itself:

`assoc break call cd chcp chdir cls color copy date del dir echo endlocal erase
exit for ftype goto if md mkdir mklink move path pause popd prompt pushd rd rem
ren rename rmdir set setlocal shift start time title type ver verify vol`

| Command | Required elements |
|---|---|
| `dir` | `/A[:attributes] /B /-C /D /L /-N /O[:order] /P /Q /R /S /T[:field] /W /X`; `/P` waits for a key after each window of the console; `/C`, `/N` and `/4` ask for the default; another switch gives `Invalid switch - "x".`; the date format and the thousands separator of the user; the header (`Volume in drive`, `Volume Serial Number`, `Directory of`), the footer (`File(s)`, `Dir(s)`, `bytes free`); links as `<SYMLINK>`, `<SYMLINKD>` and `<JUNCTION>` with their target; `ERRORLEVEL` 1 with `File Not Found` |
| `copy` | `/A /B /D /V /N /Y /-Y /Z`; joining with `a+b dest`; `con` and `nul` as source and target, where the target `con` is the standard output of the interpreter and the source `con` is its standard input, also when the output or the input of the command is redirected (`copy a.txt con > out.txt` writes the file to the console and only `        1 file(s) copied.` to `out.txt`); the question `Overwrite ... (Yes/No/All)?` only for a command typed at the prompt or with `/-Y`; the message `1 file(s) copied.` |
| `move` | `/Y /-Y`; files and directories; with wildcards the path of each file; the message `1 file(s) moved.` |
| `del`, `erase` | `/P /F /S /Q /A[:attributes]`; wildcards that match short (8.3) names |
| `mkdir`, `md`, `rmdir`, `rd` | creation of several levels; `rd /s /q` |
| `type` | several files, wildcards and `con`; no conversion of the encoding |
| `echo` | `echo`, `echo.`, `echo(`, `echo:`, `echo on`, `echo off`, `echo text` |
| `cd`, `chdir`, `pushd`, `popd` | `cd /d` changes also the drive; `cd D:\dir` sets the directory of another drive, `cd D:` prints it and `D:` changes to it; `pushd \\server\share` maps the last free drive letter and `popd` removes it; `cd` alone prints the directory and refuses a share path |
| `start` | `"title" /D dir /I /MIN /MAX /WAIT /B /LOW /NORMAL /HIGH /REALTIME /ABOVENORMAL /BELOWNORMAL /AFFINITY /NODE /SEPARATE /SHARED`; a console program, a program with a window, a document (the verb from the association), a URL; the exit code only with `/WAIT` |
| `ver` | `Microsoft Windows [Version 10.0.build.revision]`; operands are ignored |
| `title cls pause prompt path vol verify break chcp` | the behavior of `cmd /?` for the command |
| `color` | one or two hexadecimal digits; another operand writes the description of the command to the standard output, in the layout of `color /?`, and leaves `ERRORLEVEL` as it is; the same digit twice sets `ERRORLEVEL` to 1; without an operand the colors of the start return and `ERRORLEVEL` is 1 |
| `date`, `time` | `/t` writes the value in the format of the user; without it the current value and a question; a new value sets the clock; without the privilege of the system, and on Linux and macOS, it gives `A required privilege is not held by the client.` |
| `assoc`, `ftype` | read and change the associations of the registry; `name=value` writes a value and `name=` removes it; without the rights, and on Linux and macOS, a change gives `Access is denied.` |
| `mklink` | `/D /H /J`; a symbolic link, a hard link or a junction; with several switches `/J` wins over `/H` and `/H` over `/D`; a switch that is none of them gives `Invalid switch - "x".` (the text of the switch as written, without `/`), also when the operands are missing; with fewer than two operands the message `The syntax of the command is incorrect.` and the description of the command follow on the standard error (no message and only the description for a command without arguments), with more than two operands only the message; `ERRORLEVEL` 1 in all these cases |

With the switch `/?` every command of the table, `if`, `for` and `rem`, and every
native program of section 6.2 writes a description of its forms in the words of
Nurt to the standard output; no command is without one. The descriptions of `cd`
and `chdir`, `color`, `echo` and `mklink` have the layout of the texts of `cmd.exe`
line by line (the summary, an empty line, the forms, an empty line, the
explanation of each operand). `echo` describes itself only when `/?` is its first
word (`echo a /?` writes `a /?`). The status of an internal command is then 1, and 0
for `if`, `for` and `rem`; a native program ends with the exit code of its own
help. The messages of `copy` go to the standard output, except the one of a missing
target directory. The reply
to a question that does not come from the console is written after the question.

### 6.2 Native replacements of external programs

The following programs of Windows are provided by the interpreter, so scripts do
not depend on the files in `System32`. Each one implements the options and the
exit codes of the program of the same name.

| Name | Options and behavior | Exit code |
|---|---|---|
| `where` | `/R dir`, `/Q`, `/F`, `/T`, patterns, `$ENV:pattern` | 0 found, 1 not found, 2 error |
| `find` | `/V /C /N /I /OFF`, a string in quotes, files or standard input | 0 found, 1 not found, 2 error |
| `findstr` | `/B /E /L /R /S /I /X /V /N /M /O /P /F:file /C:string /G:file /D:dirs /A:attr /OFF /C` | 0 match, 1 no match, 2 error |
| `sort` | `/R /+n /M /L /REC /T /O` | 0 |
| `more` | `/E /C /P /S /Tn +n`; reads standard input or files | 0 |
| `timeout` | `/T n /NOBREAK`; a count down on the console | 0 |
| `choice` | `/C /N /CS /T /D /M`; the exit code is the position of the chosen letter, starting at 1 | position, 255 on error |
| `clip` | copies standard input to the clipboard | 0 |

The exit codes marked here are those of the documentation of the programs and are
confirmed by the recording **[oracle]**. The command resolution (section 7) uses
these implementations before it searches `PATH`.

### 6.3 ERRORLEVEL after internal commands

The table gives the effect of an internal command on `ERRORLEVEL`, measured with
`cmd.exe` of Windows 11.

| Command | On success | On failure |
|---|---|---|
| `rem`, `echo`, `title`, `cls`, `pause`, `break`, a change of the drive (`D:`) | unchanged | 1 for an error of syntax |
| `set x=v`, `prompt`, `path` | 0 in a `.cmd` file, otherwise unchanged | not applicable |
| `set prefix` (no match) | not applicable | 1 |
| `set /a` | 0 in a `.cmd` file, otherwise unchanged | the codes of section 4.3 |
| `cd`, `chdir`, `pushd` | 0 | 1 |
| `popd` | unchanged | unchanged with an empty stack |
| `dir` | 0 | 1 (`File Not Found`) |
| `copy`, `move`, `ren`, `rename` | 0 | 1 |
| `del`, `erase` | 0 | 1 for an access error or a missing directory; 0 with `Could Not Find` |
| `mkdir`, `md`, `type`, `mklink` | 0 | 1 |
| `rmdir`, `rd` | unchanged | unchanged |
| `setlocal` | 0 in a batch file, otherwise unchanged | 1 |
| `if`, `for`, `goto`, `shift`, `endlocal` | unchanged | `goto` to a missing label and `shift` with a bad operand 1 |
| `call` | section 5.5 | section 5.5 |
| `exit /b n` | `n` | not applicable |
| `start` | unchanged; with `/WAIT` the exit code of the program | 1 |
| `color` | 0; 1 without an operand | 1 for two equal digits |
| `date`, `time`, `ver`, `vol`, `chcp`, `verify` | 0 | 1 |
| `assoc` | 0 in a `.cmd` file, otherwise unchanged | 1; 2 for the removal of a type that does not exist |
| `ftype` | 0 in a `.cmd` file, otherwise unchanged | 2 for an unknown type |
| a command that is not found | not applicable | 9009 |

The extension that decides is the one of the outermost batch file: a `.bat` file that
a `.cmd` file calls behaves as a `.cmd` file, and the reverse.

The message of a command that is not found is `'name' is not recognized as an
internal or external command,` followed by a line break and `operable program or
batch file.`; it goes to standard error.

## 7. Running programs

1. Resolution of a command name: internal command; native replacement (section
   6.2); a file in the current directory; the directories of `PATH`. A name with
   a path separator is not searched in `PATH`. For a name without an extension,
   the extensions of `PATHEXT` are tried in order (default
   `.COM;.EXE;.BAT;.CMD;.VBS;.VBE;.JS;.JSE;.WSF;.WSH;.MSC`); the search stops
   at the first existing file.
2. A `.bat` or `.cmd` file runs in the same process, in a new frame, without a
   new process. Run without `call` from a batch file, it replaces the current
   file after its end (section 5.3).
3. A program runs with the literal command line of the call (no re-quoting), with
   the standard handles and the current directory of the interpreter, and the
   interpreter waits for its end, except for the command `start` without
   `/WAIT`.
4. A program with a window that is run without `start` does not block the
   interactive session and blocks a batch file.
5. Ctrl+C is ignored by the interpreter while a child program runs. In a batch
   file, without a child program, the interpreter writes `Terminate batch job
   (Y/N)?` and reads the answer; `Y` ends the file with `ERRORLEVEL` -1073741510.
6. The environment of the child is the current environment, sorted as the system
   sorts it.

## 8. Encoding

| Element | Behavior |
|---|---|
| reading a batch file | the bytes are decoded with the active code page of the console (the OEM code page by default, for example 437 or 852); after `chcp 65001` as UTF-8; the byte order mark of UTF-8 at the start is skipped only with the code page 65001 |
| output of internal commands | in the same code page; UTF-16LE with `/U` |
| `chcp` | sets the input and output code page of the console and of the interpreter; `chcp` alone prints `Active code page: n` |
| line breaks | CRLF and LF are accepted; the label search defects of `cmd.exe` for LF files at 512-byte boundaries are not reproduced |
| paths | Windows paths; names may contain any character of the active code page |

The supported code pages include 437, 850, 852, 1250, 1252 and 65001.

## 9. Limits

| Limit | Default | Behavior at the limit |
|---|---|---|
| length of a line after expansion | 8191 characters | `The input line is too long.` and `ERRORLEVEL` 1 |
| length of a variable value | 32767 characters | an error as in `cmd.exe` |
| depth of `call` frames | 10000 | `Out of memory` and `ERRORLEVEL` 1 |
| depth of `setlocal` | 32 | an error as in `cmd.exe` |

## 10. Trash and undo

Every command that changes files or directories goes through the file layer of
Nurt (`nurt-fs`) and the trash (`nurt-trash`), so the change can be undone
with `nurt undo` after the process ended. The commands are `del`, `erase`,
`copy`, `move`, `ren`, `rename`, `md`, `mkdir`, `rd`, `rmdir` and `mklink`, and
the redirections `>` and `>>` that create, truncate or extend a file.

1. One command line that changes files is one operation of the log.
2. The trash never refuses an operation for lack of space: when it cannot keep
   the previous content, the operation proceeds and the trash marks the target
   as not undoable (the principle of space priority in [trash.md](trash.md)).
3. The variable `NURT_CMD_TRASH` with the value `off` turns the trash off for
   the process and the processes it starts as interpreter instances; any other
   value, or an unset variable, leaves it on.
4. A program started by the interpreter changes files by its own means; those
   changes are not recorded.

## 11. Variables of the interpreter

| Variable | Values | Default | Effect |
|---|---|---|---|
| `NURT_CMD_TRASH` | `off` or `on` | `on` | turns the trash of file changes off or on for the process |
| `NURT_CMD_TRACE` | `1` | unset | writes every command to standard error before it runs, in the form `+<depth> <text>`, where `<depth>` is the number of active frames (1 for the outermost file) and `<text>` the command after phases 1, 3 and 4 |
| `NURT_PERSONALITY` | `cmd`, `nurt` | unset | overrides the selection of the interpreter by the name of the executable |

## 12. Conformance

Conformance is the equality of the standard output, the standard error, the exit
code, the selected variables and the final current directory between a run by
Nurt and the recording of `cmd.exe` for every case of the corpus. The layout of
the corpus, the format of the expected results and the normalization of paths are
defined in `tests/cmd/README.md`. The areas of the corpus are `expansion`,
`parser`, `interpreter`, `for`, `processes`, `files`, `system`, `front-end` and
`callers`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
