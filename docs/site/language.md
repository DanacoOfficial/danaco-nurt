---
title: Language
order: 4
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/site/language.md -->
<!-- Responsibility:   Summary of the rules of the Nurt language that the documentation uses: programs, pipelines and values. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->
# Language

The language is defined by the specification: [syntax tree](../../spec/syntax-tree.md), [catalog](../../spec/catalog.md), [records](../../spec/records.md) and [stages](../../spec/stages.md). This page summarizes the rules that the documentation uses.

## Programs and pipelines

A program is a sequence of statements separated by line breaks. A statement is a pipeline or a `let` binding. A pipeline is a command followed by commands joined with `|>`. A line break before `|>` continues the pipeline.

```nurt example
let recent = find "/home/user/app/src" glob: "**/*.ts" |> filter modified > ago(1h)
@recent |> count
```

`let name = pipeline` stores the result under a name and `@name` uses it. There are no variables in text and no substitution of `$` in values.

A line that starts with the name of a program of the system (a file in `PATH`, on Windows with the extensions of `PATHEXT`) and not with the name of a command runs the program without a shell: `make test -j4` is `run ["make", "test", "-j4"]`. The words follow the quoting of the shell and are never split, expanded or matched against file names, and the arguments of `run` follow them (`make test cwd: "/srv/app" timeout: 10m`). A command of Nurt has precedence over a program of the same name; the prefix `^` runs the program instead: `^sort -u` is `run ["sort", "-u"]`. The precedence is in the [grammar](../../spec/grammar.md). The report shows the correction `B60` and the program that ran, so the line costs one call, the same as a command.

A `let` that holds one record with one value (`let i = evaluate 0`) is that value inside an expression: `@i + 1`, `(@i) < 3`, `@i == 0` and `-@i` use the number, while `@i |> …`, `each @i as r` and `@i.0.value` use the records. A `let` that holds several records is a list and is not a number: `@files < 3` is `E_TYPE`. A name defined by `let` inside a block is gone after the block, except a name that was already defined outside it: that `let` replaces the outer name, so a counter works in a loop.

```nurt example
let i = evaluate 0
while @i < 3 {
    let i = evaluate @i + 1
}
@i
```

## Variables and counters

`let name = expression` stores a value: `let i = 0`, `let limit = 10mb`, `let names = ["a", "b"]`, `let next = @i + 1`. The right side is an expression when it starts with a literal, `-`, `not`, `(`, `[`, `{`, or with a reference that an operator follows; every other right side is a pipeline (`let n = @files |> count`). The stored value is the result of `evaluate expression`, and the program is printed in that long form.

`name += expression` and the forms `-=`, `*=` and `/=` change a name that is already bound: `i += 1` is `let i = @i + 1`. The operator and the equals sign are written together. A name that is bound before a block and bound again inside it keeps the new value after the block, so a counter, a sum or a flag works in `while`, `each` and `repeat`; a name bound for the first time inside a block is gone after it.

```nurt example
let total = 0b
each (find "/home/user/app" glob: "**/*.log") as f {
    total += f.size
}
@total
```

```nurt example
let i = 0
while @i < 3 {
    i += 1
}
@i
```

## Values

| Kind | Written as | Example |
|---|---|---|
| Text | double quotes, escapes `\n \r \t \0 \\ \" \u{…}` | `"/home/user/app"` |
| Raw text | `r"…"` or `r#"…"#` | `r#"import "fmt""#` |
| Regular expression | between slashes, flags `i m s x` | `/oldName\(/i` |
| Integer, number | digits, `_` allowed | `1_000`, `1.5` |
| Size | number and unit `b kb mb gb tb kib mib gib tib` | `10mb` |
| Duration | numbers with units `ms s m h d w` | `1h30m` |
| Range | `5`, `1..5`, `40..`, `..9`, `all` | `10..20` |
| List, map | brackets, braces | `["a", "b"]`, `{CI: "1"}` |
| Boolean, null | `true`, `false`, `null` | `true` |

**Raw text.** Text between `r#"` and `"#` is taken as written: quotation marks, backslashes and line breaks need no escape, and `\n` stays the two characters `\` and `n`. Use it for source code, JSON, regular expressions in text and any content that contains `"`. When the content contains `"#`, add a `#` to both delimiters (`r##"…"##`); `r"…"` without `#` ends at the first `"`.

```nurt example
write "/home/user/app/settings.json" r#"{"debug": false}"# mode: create
```

A size written with decimal units (`mb`) counts 1 000 000 bytes for `1mb`; a binary unit (`mib`) counts 1 048 576 bytes.

## Arguments

Positional arguments follow the order of the positions in the catalog. Named arguments are written `name: value` and may appear anywhere after the positional ones. Parameters have types; the [type grammar](../../spec/catalog.md) lists them.

## Expressions

`filter`, `sort`, `select`, `assert` and `evaluate` take expressions evaluated on each record. Operators, from the loosest binding, are `or`, `and`, `not`, `== != < <= > >= ~ !~ in`, `+ -`, `* / %`, `**` and the unary `-`. `~` matches a regular expression. `%` is the remainder with the sign of the left operand and `**` is the power, which associates to the right (`2 ** 3 ** 2` is `2 ** 9`) and applies to a negated operand as written (`-2 ** 2` is `(-2) ** 2`). Neither operator has a node of its own in the syntax tree: `a % b` is the call `mod(a, b)` and `a ** b` is the call `pow(a, b)`, and the printer writes the call. A hyphen joined to the words around it after a path is part of the key: `headers.content-type` is the key `content-type` of `headers` in `select` and in `filter` alike, and a bare `content-type` is the field of that name when the input records have it; otherwise it is a subtraction. A subtraction is written with spaces (`end - start`). The key can also be written as a text after the dot, `headers."content-type"`, or in brackets, `headers["content-type"]`.

### Numeric functions

| Function | Result |
|---|---|
| `mod(a, b)` | the remainder of `a / b`; an `int` for integers; division by zero is `E_INVALID_VALUE` |
| `pow(a, b)` | the power; an `int` for integers and a non-negative exponent, otherwise a `number`; a result that does not fit is `E_INVALID_VALUE` with the problem `overflow` |
| `quotient(a, b)` | the integer part of `a / b`, truncated towards zero |
| `bit_and(a, b)`, `bit_or(a, b)`, `bit_xor(a, b)`, `bit_not(a)` | bit operations on integers |
| `shift_left(a, n)`, `shift_right(a, n)` | a shift by `n` places, from 0 to 63; a left shift that loses a bit is an overflow |
| `choose(condition, then, otherwise)` | `then` for `true`, `otherwise` for `false` and `null`; both values are evaluated before the call |
| `to_int(value)`, `to_int(text, base)` | an integer from a text of digits, from a number (truncated towards zero) or from a `bool`; the base is from 2 to 36 |
| `to_number(value)` | a number from a text or an integer |

A `null` argument gives `null`, except in `choose`. An integer result lies within ±(2^53 - 1), the range of an integer literal, as the result of an operator does: `pow(2, 53)`, `shift_left(1, 60)`, `to_int("9007199254740992")`, and also `round` and `sum` of a larger integer, are `E_INVALID_VALUE` with the problem `overflow`.

```nurt example
let n = 17
let remainder = @n % 5
let power = 2 ** 10
let kind = evaluate choose(@n % 2 == 0, "even", "odd")
let flags = evaluate bit_and(255, 6)
```

### Text functions

Positions count characters. A function that maps one text to one text keeps the type of its argument, so a `path` stays a `path`. A `null` argument gives `null`, except in `default` and `require`. A `let` that holds one record with one value is that value in an argument.

| Function | Result |
|---|---|
| `substring(text, start)`, `substring(text, start, length)` | a slice; a negative `start` counts from the end, a negative `length` stops that many characters before the end (`${v:0:5}` is `substring(@v, 0, 5)`) |
| `strip_prefix(text, pattern)`, `strip_suffix(text, pattern)` | the text without the shortest prefix or suffix that the pattern matches; a third argument `true` removes the longest. The pattern is a text, `glob("*/")` or a regular expression, and must match the whole removed part (`${v#p}`, `${v##p}`, `${v%p}`, `${v%%p}`) |
| `glob(text)` | a glob pattern, for `strip_prefix` and `strip_suffix` |
| `replace_text(text, from, to)`, `replace_first(text, from, to)` | every occurrence, or the first one, replaced (`${v//a/b}`, `${v/a/b}`) |
| `split(text)`, `split(text, separator)`, `split(text, separator, limit)` | a list of texts; without a separator the text is cut at white space, an empty separator gives the characters, a regular expression is a separator too |
| `join(list)`, `join(list, separator)` | the items written as text, joined |
| `pad_left(text, width)`, `pad_left(text, width, fill)`, `pad_right(…)` | the text widened to `width` characters with a fill of one character; a number is written as text first |
| `repeat_text(text, count)` | the text repeated, up to 1 MiB |
| `index_of(text, needle)`, `index_of(list, item)` | the position of the first occurrence, or `-1` |
| `len(text)` | the number of characters (`${#v}`) |
| `upper(text)`, `lower(text)`, `upper_first(text)`, `lower_first(text)` | the case of the whole text or of the first letter (`${v^^}`, `${v,,}`, `${v^}`, `${v,}`) |
| `upper_ascii(text)`, `lower_ascii(text)` | the case of the letters `a` to `z` alone, as `tr a-z A-Z` changes it; every other letter stays |
| `default(value, fallback)` | the fallback for `null`, an empty text and an empty list (`${v:-x}`) |
| `require(value, message)` | the value, or `E_INVALID_VALUE` with the message when the value is `null` or empty (`${v:?message}`) |
| `regex_replace(text, pattern, replacement)` | every match of the regular expression replaced; `$1` and `${name}` in the replacement are groups of the match; a pattern given as a text has no flags |
| `regex_escape(text)` | the text with the characters of the pattern syntax written as themselves, for a value inside a regular expression |
| `to_text(value)`, `text(value)` | the text of one value; a list, a map and a record are not one value (`E_TYPE`) |
| `text + number`, `number + text`, `text + bool` | `+` joins text with a number or a truth value written as text: `"n=" + 1` is `"n=1"` |
| `format(template, argument…)` | the template with its placeholders filled |

A template of `format` holds `{}` for the next argument, `{n}` for argument `n` counted from 0, and `{:layout}` or `{n:layout}` for a layout. `{{` and `}}` are the braces themselves. A layout is, in this order, an optional fill character and an alignment (`<`, `>`, `^`), `0` to pad a number with zeros, a width, `.` and a precision, and a type. The precision is the number of fraction digits of a number and the longest length of a text; the types `x`, `X`, `o` and `b` write an integer in base 16, 8 and 2. `null` is written as empty text, and a list of more than one value is `E_TYPE`.

### Lists, time and URLs

The commands `sort` and `summarize` work on records; these functions work on a list that an expression holds. A `null` argument gives `null`.

| Function | Result |
|---|---|
| `sum(list)` | the sum of integers (an `int`) or of numbers (a `number`); `0` for an empty list; an overflow is `E_INVALID_VALUE` |
| `sort(list)`, `sort(list, "desc")` | the items in ascending or descending order; items of different families are `E_TYPE` |
| `reverse(list)` | the items in the opposite order |
| `at(list, index)`, `list[index]` | the item at a position counted from 0, from the end when negative, `null` outside the list; `@xs[0]` written right after a value is `at(@xs, 0)` |
| `at(map, key)`, `map[key]` | the value under a text key of a map or a field of a record, `null` when absent; `headers["content-type"]` reads a key that is not a name |
| `format_time(instant, layout)`, `format_time(instant, layout, zone)` | the instant written by a `strftime` layout such as `%Y-%m-%d %H:%M`; the zone is an IANA name such as `"Europe/Warsaw"`, UTC without it |
| `time_parts(instant)`, `time_parts(instant, zone)` | a map with `year`, `month`, `day`, `hour`, `minute`, `second`, `weekday` (1 is Monday), `day_of_year` and `unix` |
| `tz()` | the IANA name of the time zone of the evaluation, `"UTC"` unless the environment says otherwise |
| `url_encode(text)` | the text as a part of a URL: every byte but a letter, a digit, `-`, `_`, `.` and `~` is `%` and two hexadecimal digits |

### Facts of the running program

| Function | Result |
|---|---|
| `pid()` | the identifier of the process of the engine (`$$`, `$PID`) |
| `parent_pid()` | the identifier of its parent (`$PPID`); known on Linux only, `E_UNSUPPORTED` elsewhere, where the command `processes` gives it |
| `hostname()` | the name of the host (`$HOSTNAME`, `$env:COMPUTERNAME`) |
| `elapsed()` | the `duration` since the program started; a call in an argument is evaluated for every record |
| `env(name)` | the value of the environment variable of the engine process, or `null`; `default(env("X"), "y")` is `${X:-y}`. A variable that `session env:` sets reaches the programs of `run` and is not read by `env` |
| `random(0..32767)` | `$RANDOM` of bash |

The functions end with `E_UNSUPPORTED` in an evaluation that has no running program, as in a check of a text outside the engine.

### Values in text

A quoted text may hold places for values: `"{@dir}/file"` and `"{@f.name}.bak"`. A place is `{@name}` or `{@name.field}`; the text is the call `format("{}/file", @dir)`, which the printer writes. The value is inserted as one piece of text. It is never split into words, never read as a pattern and never expanded, so a value with spaces, `*` or `$` stays what it is.

- Only `{@` opens a place. A `{` that is not followed by `@` is the character itself, and `{{@` is the characters `{@`. A place that is not a reference and `}` (`"{@}"`, `"{@A}"`, `"{@a"`) is `E_SYNTAX`.
- A raw text (`r#"…"#`) holds no places.
- The value must be one value: a list with one record with one field is that field, any other list is `E_TYPE`. `null` is empty text.
- The places are rejected where the text is read as code, because a value could change the code: the statements of `sql` (use `params: [@id]`), the one text of a line of a shell in `run` (use `run ["program", @argument]`) and a regular expression (write `format("^{}$", regex_escape(@name))`; `regex_escape(text)` writes every character of the pattern syntax as itself).

```nurt example
let dir = "/home/user/app"
let log = evaluate "{@dir}/build.log"
find "{@dir}/src" glob: "*.rs" |> count
```

```nurt example
let name = "report.final.txt"
let stem = evaluate strip_suffix(@name, glob(".*"), true)
let parts = evaluate split("a,b,c", ",")
let row = evaluate format("{:>8} | {:05} | {:.2}", "total", 42, 3.14159)
```

### Output of a program as a value

A pipeline in parentheses where an argument takes a text or a path is the value of that argument, as `$(…)` of a shell is: `run ["git", "tag", "v1", (run ["git", "rev-parse", "HEAD"])]`, `lines (run ["git", "rev-parse", "--show-toplevel"])` and `run ["echo", format("{}/bin", (run ["git", "rev-parse", "--show-toplevel"]))]`. The value of a `run` is its standard output without the line breaks at its end; it is one word of the outer command and is never split at spaces. A program that ends with a code other than 0 fails with `E_STAGE_FAILED` and the outer stage does not start. A reading pipeline (`find`, `git.branch`, …) gives the only field of its only record. A pipeline that changes files is `E_TYPE`. In the condition of `when`, `while` and `verify` only reading pipelines are values. The details are in the page of `run`.

## Conditions

`when` runs one branch. The condition is a `bool` expression: comparisons, `and`, `or`, `not`, `exists <path>`, a reading pipeline in parentheses (`(processes name: "nginx" |> count) > 0`), `exit_code` and the fields of a record held by a `let`. `otherwise when` repeats and `otherwise` is optional. The condition is evaluated once, before its branch; the report gives its value and the number of the branch. A condition that is not `bool` is `E_TYPE` before any effect when its type is known at binding: a comparison, a bare pipeline, `exit_code`, and a field of the loop record whose type the output record of the source command declares. The same holds for every use of such a field that no value of its type can satisfy: `f.size ~ "x"`, `f.name < 3`, `f.name == 3`, `not f.name`, `f.path - 1`, `1 in f.size`. The only exception is a field typed `any` or `json`, whose type depends on the data: it is checked when the condition is evaluated, and a failure then restores the construct. A pipeline in a condition only reads: a stage that may change the world and takes its action from a value that is not a literal (`http.request … method: @m`, `git.branch delete: @a`) is `E_TYPE` at binding.

```nurt example
when (read "/etc/app.toml" key: "mode") == "prod" {
    replace /debug = true/ "debug = false" in: "/etc/app.toml" expect: 1
} otherwise when exists "/srv/app/.staging" {
    write "/srv/app/.ready" "staging\n" mode: overwrite
} otherwise {
    write "/srv/app/.dev" "1\n" mode: overwrite
}
```

## Loops

`each <records> as name { … }` runs the block once per record, in order; `name` is the record and `name.path` a field. A list of values visits the values, and a range with both bounds visits its integers: `each 1..10 as n { … }` runs ten times and `n` is an integer (`for n in {1..10}`); `step: 2` visits every second one, and a range whose first bound is greater than the last visits nothing. A range written in the `each` that is longer than `loop.max_iterations` is `E_LIMIT`; a range held in a value with more than 100 000 items, and a range without one of its bounds, is `E_INVALID_VALUE`. `repeat until: <bool> every: <duration> limit: <duration or number> { … }` runs the block and then tests the condition; `while <bool> limit: <duration or number> { … }` tests before each run. Without `limit` a loop ends at `loop.max_iterations` (10 000) or `loop.max_time` (10 minutes): `repeat` then ends with `E_LIMIT`, `while` ends normally and the report says that the limit ended it. A `repeat` that changes the world is rolled back at its limit and ends with `E_ROLLED_BACK` whose cause is `E_LIMIT`; with `atomic: false` it keeps its iterations and ends with `E_LIMIT`. With `limit` the loop ignores the configured defaults: a number of iterations is then not bounded by time, and a duration is not bounded by the number of iterations. `preview` plans one iteration of a `repeat` or a `while`, because the number of iterations is known only by running; an `each` plans every iteration. `and` and `or` evaluate both operands, so a pipeline in the right operand also runs when the left one decides. `break` and `continue` work inside a loop, usually after `when`. `each` accepts `parallel: N`; every loop accepts `atomic: false`, which keeps the iterations completed before a failure in the one entry of the loop, restores only the changes of the failed iteration and names it; nothing after the loop in the enclosing construct runs then. The result of an `each` that only reads is the records of all its iterations, in order, up to the limit of records of a result; an `each` that changes the world reports the effects of its iterations, and `parallel` does not gather records. After a program that was run, also by a statement of its own, `exit_code` in a condition is the exit code of the last program that ran.

```nurt example
each (find "/srv/app" glob: "**/*.log") as f {
    lines f.path |> filter text ~ /ERROR/ |> write "/srv/reports/" + f.name + ".err" mode: overwrite
}
```

## Programs that exchange bytes

A `run` that follows a `run` and gives `input: stdin` is the next program of a pipe: the bytes of the standard output of the first flow into the standard input of the second while both run, without a file and without a shell, and the result lists the exit code of every program in `pipe_status`. `run [["a"], ["b"]]` is the same pipe as a list. `stdout:`, `stderr:`, `mode:` and `tee:` send the output to files, which the trash can restore. After `run` the stage `lines` reads the output of the program as records.

```nurt example
run ["gzip", "-dc", "/srv/backup/app.tar.gz"] cwd: "/srv" |> run ["tar", "-t"] input: stdin |> select pipe_status
run ["make"] cwd: "/srv/app" stdout: "/srv/app/build.log" stderr: stdout mode: append
run ["git", "rev-parse", "HEAD"] cwd: "/srv/app" |> lines |> first 1
```

## Several changes in one call

`steps { … }` holds pipelines that each change; `let` passes results to later steps.

```nurt example
steps {
    find "/srv/app/old" glob: "*.conf" |> move to: "/srv/app/conf"
    replace /old\/path/ "conf/path" in: "/srv/app/app.toml" expect: 3
}
```

### Change, check, undo in one call

A `verify` that ends the block checks all the steps: change many files, check the result and roll everything back when the check fails, in one call and one trash entry. Without `check` the check is `project.check` of the project of the changed files. An `incomplete` check, in which a tool is missing or no tests ran, is not a pass and rolls the change back; `allow_incomplete: true` accepts it.

```nurt example
steps {
    replace /oldName\(/ "newName(" in: ["/home/user/app/src/main.go", "/home/user/app/src/util.go"]
    write "/home/user/app/VERSION" text: "1.4.0" mode: overwrite
    verify
}
```

When the check passes, the result is one line with the number of files and changes, the digest of the check and `op`, the number of the one trash entry. `undo <op>` then reverts all the files of the block. When the check fails, no file is changed, and the error `E_ROLLED_BACK` carries the cause (the diagnostics of the check as `file:line:column  code  message`, the failed tests) and the difference of the changes that were rolled back, so the change need not be rebuilt. An error in a step rolls back the steps already done and names the step. A `run` step is waited for until the program ends, however long it takes; an exit code other than zero is not an error of the step unless the step has `|> assert exit_code: 0`. The files the program changes belong to the same entry, so `undo <op>` restores them with the others. A preview plans every step, runs no check and writes nothing. A script of several pipelines that ends with `verify` is the same block, without `steps`.

```nurt example
write "/home/user/app/a.txt" text: "alpha" mode: overwrite
write "/home/user/app/b.txt" text: "beta" mode: overwrite
verify (lines "/home/user/app/b.txt" |> assert contains: "beta")
```

## Functions

`define name(parameter: type = default, …) { … }` defines a function; a call is written `name(value, parameter: value)`. The body sees its parameters (`@dir`) and its own `let`, nothing of the caller. The value of the last statement is the result, or the value of `return`, which ends the function at once: `return @n * 2`. A result type after the parameters, `define fact(n: int): int { … }`, makes the engine check the value that the function gives (`E_TYPE`). A function may call itself, and a call may stand in an expression of a construct, in a condition or in the value of `return`: `return @n * fact(@n - 1)`; a function that changes the world is called as a statement. The arguments of a call in an expression may be named too, after the positional ones: `when scale(3, n: 2) == 6 { … }`; an unknown name is `E_UNKNOWN_PARAM`, a parameter given twice `E_PARAM_CONFLICT`, and the built-in functions (`lower`, `ago`, …) take positional arguments only. A call may also stand in an argument of a stage, such as `evaluate fact(5) + 1` or `write "/srv/out.txt" label(3)`: it runs once, before the stage, and its arguments do not read the fields of the records of the stage. Recursion ends with `E_LIMIT` at `function.max_depth` (64). A `define` in the body of a function is a closure: its body also sees the parameters and the `let` names of the enclosing function, with the values they had when the `define` ran. Functions are not values; `call("name", argument, …)` calls the function that a text names, so a function can be the parameter of another one (`define apply(f: text, x: int): int { return call(@f, @x) }`), and `call` refuses a function that changes the world. A function defined in a function is visible to the rest of the program after the enclosing function has run, with the values of its last run.

```nurt example
define rotate_logs(dir: path, keep: int = 7) {
    find @dir glob: "*.log.*" |> sort modified order: desc |> skip @keep |> remove
}
rotate_logs("/var/log/app1")
rotate_logs("/var/log/app2", keep: 14)
```

## Chains

`A && B` runs `B` when `A` succeeded and `A || B` runs `B` when `A` failed; the connectors have the same precedence and associate to the left, so `A && B || C` is `(A && B) || C`. A statement succeeds when it ends without an error and, for a program run, with the exit code 0; a statement that is skipped leaves the outcome of the one before it. The members are pipelines, calls of functions, `break`, `continue`, `return` and `exit`; a construct stands on its own line. A statement that fails with an error is rolled back before the next one runs, and cancellation and the time limit end the chain. A chain that ends with an error rolls back all of it, as every construct does.

```nurt
run ["make"] cwd: "/srv/app" && write "/srv/app/.built" "1\n" mode: overwrite
remove "/srv/app/cache" || write "/srv/app/cache.failed" "1\n" mode: overwrite
run ["make", "test"] cwd: "/srv/app" || exit 2
```

## Errors, cleanup and exit

`try { … } on_error as e { … } finally { … }` guards a block. When a statement of the block fails, the changes of the block are restored first; then the handler runs, with `e` bound to a record of texts: `e.code` (`E_NOT_FOUND`), `e.message` and `e.step` (the step of the processing that raised it); at last `finally` runs, whatever happened. A `try` has `on_error`, `finally` or both; the name after `as` is optional. The handler is not run for cancellation or for the time limit. An error of the handler ends the construct after `finally` ran, and the construct is one trash entry as any other.

```nurt
try {
    run ["make", "test"] cwd: "/srv/app" |> assert exit_code: 0
} on_error as e {
    write "/srv/app/failure.txt" e.message mode: overwrite
} finally {
    remove "/srv/app/.lock" on_missing: skip
}
```

`on_exit { … }` and `on_signal interrupt { … }` register a cleanup at the top of a program; they run nothing where they stand. The cleanups run after the last statement, after an error, after `exit` and after a cancellation, the last registered first, each as a trash entry of its own and in an execution that is not cancelled, so that `remove` of a lock file still runs after Ctrl-C. `on_signal` takes `interrupt`, `terminate` or `hangup` and runs only when the program was ended by that signal; `on_exit` runs always. A failure of the program is rolled back before the cleanups run, and a failure of a cleanup does not replace the error of the program.

```nurt
on_exit {
    remove "/srv/app/.lock" on_missing: skip
}
on_signal interrupt {
    write "/srv/app/interrupted" "1\n" mode: overwrite
}
run ["make"] cwd: "/srv/app"
```

`exit N` ends the program with the exit code `N` of the process `nurt`, an integer from 0 to 255; `exit` alone is `exit 0`, and the report has the member `exit`. A program that ends with a program run whose exit code is not 0 ends with that code, as a shell does. `exit` is refused inside a function, which ends with `return`.

## Blocks with a directory and an environment

`with cwd: "/srv/app" env: {"CI": "1"} { … }` runs a block whose programs and commands start in `cwd` and receive the variables of `env`: the options are given to every stage of the block that takes a parameter `cwd` or `env` and does not give it. A stage that gives its own `env` keeps its entries over those of the block. Nothing is visible after the block, and relative paths of other parameters are still resolved against the call parameter `base`.

```nurt
with cwd: "/srv/app" env: {"CI": "1"} {
    run ["npm", "ci"]
    run ["npm", "test"]
}
```

## Trace of the execution

`nurt --trace <program>` (call option `trace: true`) and the block `with trace: true { … }` write the trace of the execution into the report member `trace`, the equivalent of `set -x` of a shell and of `Set-PSDebug -Trace 1`. A line is `+`, one more `+` for every enclosing block, `L` and the line of the statement in the program, and the statement as written; the decision of a `when` (`when: branch 2`, `when: otherwise`) and every iteration of a loop (`iteration 3`) have a line of their own, and a `let` writes the value it gave. A block `with trace: false { … }` switches the trace off inside the block. The trace shows what ran; an error stays in the member `error`.

```nurt
each 1..2 as n {
    write "/srv/app/out.txt" "x" mode: overwrite
}
```

With `--trace` the result of this program ends with the lines `+ L1  each 1..2 as n {`, `+ L1  iteration 1`, `++ L2  write "/srv/app/out.txt" "x" mode: overwrite`, `+ L1  iteration 2` and the line of the second write.

## Running text as a program

`eval "<program>"` runs a text as a Nurt program and returns its records, as `eval` of a shell and `Invoke-Expression` do for the text of a command; the text goes through the same parser, binder, planner and executor as any program, so it has the same checks and limits. `eval` runs only a program that reads: a text that changes the world, and a text that calls `eval`, is refused with `E_ARG`, and a change is made by a call of its own, with its own trash entry. The text does not see the names of the program around it; a value reaches it by being joined into it with `+`.

```nurt
eval "evaluate 6 * 7"
```

## Asking the user

`ask "<question>"` reads one line from the user at a terminal and returns it as a `value` record, as `read -p` of a shell and `Read-Host` do; `choices: ["a", "b"]` makes the question a menu, as `select` does, and `default: "x"` is the answer of an empty line. A call without a terminal for the user (an agent, a script run from a pipe) ends with `E_INTERACTIVE`, whose `fix` is the form that works there: the answer is a parameter of the script, declared with `params` and given on the command line.

```nurt
let name = ask "Name: "
```

## Importing functions

`import "/srv/lib/deploy.nurt"` loads the functions of a script file before the program is bound; `names: ["rotate"]` loads only the functions named. The file holds only `define` and `import` statements, so loading it runs nothing, and the program that is bound, hashed and recorded holds the code that runs. A relative path is relative to the directory of the importing file, or to the call parameter `base` for the program itself. A cycle, a file that holds another statement, a file that is not a regular file, a file of another account and a file that its group or others can write are refused. A function that is named twice is `E_ARG`.

```nurt
import "/srv/lib/deploy.nurt"
rotate_logs("/var/log/app1", keep: 14)
```

## Script parameters

A file starts with `params { … }`; each line is a name, a type and an optional default. `nurt run cleanup.nurt dir: "/srv/app" days: 7 dry` passes the values, `nurt run cleanup.nurt --help` prints the declaration, and the engine takes the values in the `params` member of the request. A host that calls the tool `nurt` (MCP) or the method `run` gives them in the argument `params`, an object of the envelope and not of the options of the call: `{"program": "params { dir: path }\nlist @dir", "params": {"dir": "/srv/app"}}`. A missing value, an unknown name (with the nearest name) or a value of the wrong type is reported before anything runs.

```nurt example
params {
    dir: path
    days: int = 30
    dry: bool = false
}
find @dir glob: "**/*.log" |> filter modified < ago(@days * 1d) |> remove preview: @dry
```

## Saved programs

A program that is written again and again is kept under a name with `recipe save "name" program: "…"` and run with `recipe run "name"`. A recipe of a project is kept in the file `.nurt.recipes.toml` of the project, which is meant for a repository, and a recipe of the account in `recipes.toml` in the configuration directory of the account; the project is searched first. The recipe is the whole program of the call: it is corrected, bound, planned, approved, recorded and limited exactly as the program that it holds, and the result has one line before it that names the recipe. A recipe that starts with `params { … }` takes its values from `with: {name: value}`; the values are bound to the declared types and are never joined to the text of the program. A recipe that runs itself, directly or through other recipes, is refused. The command is described on its [page](../commands/recipe.md) and the files in the [specification](../../spec/recipes.md).

## Rules of every construct

A construct is one trash entry: one `undo` reverses all of it. It is all or nothing: when a part fails, the changes already made are rolled back, and the parts that cannot be rolled back (a program run, a restart) are listed before the change and named in the error. `preview` computes the chosen branch, the iterations and every effect without a change. A step is planned on the files as the steps before it would leave them, so `write "/d/a" "x"` and then `copy "/d/a" "/d/b"` shows both files. What a program, a database, an archive or a repository would leave is not known before it runs: a later step that does not find what it needs is then shown as planned, with the note `source_unavailable` and the present reason. A step that cannot succeed after the steps before it, as the copy of a file that none of them makes, is an error of the preview. Types, names and arity are checked before any effect, and constructs are part of the syntax tree: no text is evaluated.

## Boolean shorthand

A parameter of type `bool` written without a value is `true`: `remove "/tmp/x" preview`, `nurt run cleanup.nurt dry`. `false` is always written out (`preview: false`). A parameter that is not `bool` written without a value is `E_MISSING_PARAM` with the expected type.

## Corrections

Nurt accepts the habits of other shells and forms with small errors. A correction changes the form of the program and never its meaning. Corrections that touch a target of a change are reported with ranked candidates instead of being applied. The habits of bash and PowerShell and the form of each in Nurt are listed on the cheat sheets for [bash](../cheatsheets/nurt-for-bash-users.md) and [PowerShell](../cheatsheets/nurt-for-powershell-users.md).

A habit of another shell with a flag that has no equivalent in Nurt is not an error when the system has the program: the program runs as written, without a shell, and the report marks the correction `B61` and the assumption `fallback: run` (external program, not translated). The error stays for a program that is not installed.

A bare word where a text belongs is read as that text in a program that only reads: `help run` runs as `help "run"` and the report names the correction. A program that changes something is not run; the answer is `E_AMBIGUOUS` with the corrected program. The key `correction.auto_accept` set to `case_only` runs, without `accept`, a program whose only candidate differs from the written program by the letter case of command names; the default is `none`.

A number written without a unit where a `size` or a `duration` belongs is `E_TYPE` with the replacement program in `fix`: `sleep 5` gives `sleep 5s` (seconds) and `size: 3000` gives `size: 3kb` (bytes). A value that is the whole line (`5`, `"text"`, `10mb`, `true`) is not a command; the `fix` is `evaluate` before it.

## Errors

An error has a stable code such as `E_UNKNOWN_PARAM`, a message and, where known, the stage, the position and a replacement program. [Error codes](../../spec/errors.md) lists the codes.

Every refusal carries a `fix`, a complete program to send again, or an `expected` list of the accepted values, so that no second call is needed to learn how to continue. A target that exists gets the program with `mode: overwrite`, and `expected` lists the other accepted value (`append`); a missing parent directory gets `parents: true`; a missing name gets the nearest name of its directory, with the replacement named in `found` (`B.txt, nearest b.txt`), and a missing name that has no near entry gets `expected` with the entries of its directory; a missing enumeration gets the safest value; an option of the call written inside a program (`limit:`, `save_to:`) gets the program without it; and a field that only another shape of the records has (`subject` of `git.show`) gets the program with the parameter that selects that shape (`hunks: false`). Paths that the program wrote relative to the base stay relative in the `fix`, and the `fix` of one pipeline is one line. The text of the result shows a `fix` longer than 300 characters as `accept: c1` with the text that it changes, and the call parameter `accept` with that reference runs it, so that a long program is not sent twice; the JSON form keeps the whole program.

The other refusals follow the same rule: a stale file gets the program with the `if_match` that the file has now; a `replace` whose `expect` was wrong gets the program with the number found; an operation that needs more rights gets `privilege: elevated`; a directory that is not a repository gets `run ["git", "init"] cwd: …` or the repository above or below it; a program that is not in the path gets the nearest program; a program with two changing stages gets its first call, and `next_steps` has the calls that follow; an unknown job gets `jobs`; an operation that is not in the trash gets `history`; a signature that cannot be made gets the program with `sign: false`; a range written backwards gets the range in the right order; and a directory given for a file gets `list` of it. An enumeration value is a bare word: a text such as `"ours"` in its place is `E_TYPE` whose `fix` writes it as `ours`, also inside a map such as `hunks: {"1": ours}`. Where no program is certain, the refusal lists `expected` and leaves the choice to the caller.

A changing program that leaves to its default a parameter that decides the effect reports it in the text as `defaulted mode=auto`.

## Choosing a construct

| The task | Write | Trash and failure |
|---|---|---|
| one change | a pipeline with one changing stage at its end | one entry |
| a whole task: read, write, edit, run the tests | one pipeline in each line of one program | one entry for each line; a line that ends with an error, also a `run` with an exit code other than 0 or a `test.run`, `project.check` or `task` that does not pass, stops the lines after it; `\|> assert exit_code: ..` at its end lets the program go on |
| several changes that stand or fall together | `steps { … }` | one entry, all or nothing |
| several changes, checked as a whole | `steps { … verify … }`, or a script that ends with `verify` | one entry; a failed check or step rolls all of it back |
| a change that depends on the state found | `when … otherwise …` | one entry with the chosen branch |
| the same change for many records | `each … as name { … }` | one entry; `atomic: false` keeps the completed iterations |
| poll for a state, or repeat until a limit | `repeat until:` or `while`, with `limit` | one entry; the limit ends with `E_LIMIT` in `repeat` |
| a change used several times in a file | `define name(…) { … }` | part of the entry of the caller |
| a file that takes values | `params { … }`, then `nurt run file.nurt name: value` | checked before any effect |

A single pipeline that has more than one changing stage is `E_ONE_EFFECT`; the correction proposes the same pipelines inside `steps` as the first candidate. A program of several lines needs no block: every line is an operation with a trash entry of its own. The call parameter `script: false` accepts one changing pipeline only.

## Where the other features are described

- `sql` changes a database without `write: true`, accepts `BEGIN`, `COMMIT`, `ROLLBACK`, `ATTACH`, `VACUUM` and `VACUUM INTO`, and records every database file it changes: see the [command](../commands/sql.md).
- `create` makes named pipes (`type: fifo`) and device nodes (`type: device`): see the [guide for Linux and macOS](../guides/unix.md).
- Accounts, groups, mounts, kernel parameters, firewall, network, clock, power and disks, and elevated work with `privilege` and `as_user`: see the [administration guide](../guides/administration.md).
- The habits of bash and PowerShell and their form in Nurt: see the guides for [bash](../guides/bash-migration.md) and [PowerShell](../guides/powershell-migration.md).

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
