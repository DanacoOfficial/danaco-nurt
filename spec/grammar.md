<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           spec/grammar.md -->
<!-- Responsibility:   Grammar of program text in EBNF; the parser of the crate `nurt-syntax` is the reference. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Grammar

The grammar of program text in EBNF. The parser of the crate `nurt-syntax` is
the reference; the surface tree of every production is in
[`syntax-tree.md`](syntax-tree.md). The notation: `{ x }` is zero or more,
`[ x ]` is optional, `( a | b )` groups, a quoted word is a terminal, `NL` is a
line break that ends a statement, `IDENT` is `[a-z][a-z0-9_]*`.

## 1. Program and statements

```ebnf
program     = { NL } , statement , { NL , { NL } , statement } , { NL } ;
statement   = chain | single ;
single      = let | pipeline | when | each | repeat | while
            | "break" | "continue" | steps | define | params
            | try | on_exit | on_signal | return | exit | import | with ;
chain       = operand , ( "&&" | "||" ) , operand , { ( "&&" | "||" ) , operand } ;
operand     = pipeline | "break" | "continue" | return | exit ;
let         = "let" , IDENT , "=" , pipeline ;
pipeline    = head , { "|>" , stage } ;
head        = stage | call | ref ;
ref         = "@" , IDENT , { "." , IDENT } ;
```

A line break inside brackets does not end a statement, and a line that starts
with `|>` continues the pipeline of the line before. Inside the braces of a
block every line break ends a statement.

## 2. Conditions

```ebnf
when        = "when" , condition , block ,
              { "otherwise" , "when" , condition , block } ,
              [ "otherwise" , block ] ;
condition   = expression | "exists" , operand ;
block       = "{" , { NL } , statement , { NL , { NL } , statement } , { NL } , "}" ;
```

`otherwise` may follow the closing brace on the same line or after line
breaks. A condition is an expression of type `bool`: comparisons, `and`, `or`,
`not`, `exists <path>`, a reading pipeline in parentheses, `exit_code` and the
fields of the record of a `let`.

## 3. Loops

```ebnf
each        = "each" , expression , "as" , IDENT , { option } , block ;
repeat      = "repeat" , { option } , block ;
while       = "while" , condition , { option } , block ;
option      = IDENT , [ ":" , expression ] ;
```

Options: `parallel`, `atomic` and `step` for `each`; `until`, `every`, `limit`
and `atomic` for `repeat`, where `until` is required; `limit` and `atomic` for
`while`. `limit` is a duration or a number of iterations. An option written
without a value is `true`.

The source of an `each` is a list or a range with both bounds written
(`each 1..10 as n`). A range visits the integers from the first bound to the
last bound, both included, in steps of the option `step`, a positive integer
whose default is 1; a range whose first bound is greater than the last one
visits nothing. The loop limit `loop.max_iterations` applies to a range as to
any loop, and `step` is refused for a source that is not a range.

## 4. Several changes in one call

```ebnf
steps       = "steps" , block ;
```

The last statement of a `steps` block, or of a script, may be a `verify` that
stands alone, a pipeline of the one stage `verify` (`verify`, `verify (check)`,
`verify allow_incomplete: true`). It is not a step: it is the check of all the
steps before it. The binder takes it out of the block and binds it as the
`verify` stage of the `steps` construct; a script of several statements that
ends with such a `verify` is bound as one `steps` block, after its leading
`params` and `define` statements. No production is added: the form is the
existing pipeline of one stage. A `verify` of this kind in a block inside
another construct, and a block with only a `verify`, is `E_ARG`.

## 4a. Chains, error handling, cleanup and blocks with a context

```ebnf
try         = "try" , block , [ "on_error" , [ "as" , IDENT ] , block ] ,
              [ "finally" , block ] ;
on_exit     = "on_exit" , block ;
on_signal   = "on_signal" , IDENT , block ;
return      = "return" , [ expression ] ;
exit        = "exit" , [ expression ] ;
import      = "import" , TEXT , [ "names" , ":" , list ] ;
with        = "with" , { option } , block ;
```

`&&` and `||` join pipelines, calls, `break`, `continue`, `return` and `exit`
in one statement; they have the same precedence and associate to the left, a
line break after a connector continues the statement, and a connector never
joins a construct with a block (write the construct on its own line).
`on_error` and `finally` may follow the closing brace on the same line or
after line breaks, as `otherwise` does; a `try` has at least one of them.
`return` and `exit` have no value when the line, the block, a `&&` or a `||`
ends after them. The words `try`, `on_exit`, `on_signal`, `return`, `exit`,
`import` and `with` are reserved only where a statement starts. `with` takes
the options `cwd`, `env` and `trace` (at least one); the signals of `on_signal` are `interrupt`,
`terminate` and `hangup`. The meaning is in
[`syntax-tree.md`](syntax-tree.md), section 3.

## 5. Functions

```ebnf
define      = "define" , IDENT , "(" , [ param , { "," , param } ] , ")" ,
              [ ":" , type ] , block ;
param       = IDENT , ":" , type , [ "=" , expression ] ;
type        = IDENT , [ "<" , type , ">" | "(" , IDENT , { "," , IDENT } , ")" ] ;
call        = IDENT , "(" , [ call_arg , { "," , call_arg } ] , ")" ;
call_arg    = [ IDENT , ":" ] , expression ;
```

A call is written with parentheses and commas in all three syntax variants,
for a name defined earlier with `define`. A call is an operand of an
expression wherever an expression stands: in a condition, in a value of
`return`, and in an argument of a stage (`evaluate fact(5) + 1`,
`write "/srv/out.txt" label(3)`). A call in an argument of a stage runs once,
before the stage starts, and its value is the value of the argument; the
arguments of the call are evaluated at the same time, so they do not read the
fields of the records that the stage processes.

The arguments of a call in an expression may be named, `scale(@n, factor: 2)`,
as the arguments of a call written as a statement. A positional argument does
not follow a named one (`E_SYNTAX`, problem `positional_after_named`). The
binder gives each named argument to the parameter of that name and a skipped
parameter takes its default; a name that no parameter has is
`E_UNKNOWN_PARAM`, a parameter given twice, by position and by name or by name
twice, is `E_PARAM_CONFLICT`, and a parameter without an argument and without a
default is `E_MISSING_PARAM`. The built-in functions of expressions (`lower`,
`ago`, `contains`, …) take their arguments by position, so a named argument in
their call is `E_UNKNOWN_PARAM`. In variant B a call with named arguments that
is the whole value of a stage argument reads as a sub-pipeline; write it inside
an operation, or in variant A.

A `define` may stand in the body of a function, at the level of its
statements. The function it defines is a closure: its body sees the names of
the enclosing function, its parameters and its `let` names, with the values
that they had when the `define` ran. Functions are not values. A function is
called by its name, or through a text that holds its name, with the
expression function `call(name, argument, …)`, which lets a function be the
parameter of another one:
`define apply(f: text, x: int): int { return call(@f, @x) }`. The first
argument of `call` is the name; a name that no function has is
`E_UNKNOWN_NAME`. A function defined in a function is visible to the rest of
the program after the enclosing function has run, and has one set of values,
those of the last run of the enclosing function.

## 6. Script parameters

```ebnf
params      = "params" , "{" , { NL } , param , { param_sep , param } , { NL } , "}" ;
param_sep   = { NL } | "," , { NL } ;
```

`params` is the first statement of a file. Its parameters stand one per line,
or on one line separated by spaces or commas:
`params { dir: path  days: int = 30 }`.

## 6a. Facts of the session

```ebnf
session_ref = "@" , ( "last" | "changed" | "failed" ) , { "." , IDENT } ;   (* a `ref` *)
```

The three names are known to every program without a `let`; they are the facts
of the session of the call, as lists of records:

| Name | Records |
|---|---|
| `@last` | the records of the last call of the session that returned records, at most 200 |
| `@changed` | the files the session changed, one record `path`, `action`, `call` for each file, the file changed latest last, at most 500 |
| `@failed` | the calls that ended with an error, one record `call`, `program`, `code`, `message` for each, the latest first, at most 20 |

A call without a session, or an engine without a state directory, has empty
lists. A `let` or a script parameter of the same name takes precedence, and the
body of a function does not see the names (as it does not see any name of the
caller). The facts are kept in the state directory, one file for each session
(`<state>/context/<hash>.json`, the hash being the SHA-256 of the session
identifier), so that they survive between calls and between processes; a lost
or damaged file gives empty facts and is never an error of a call.

## 7. Stages and expressions

```ebnf
stage       = command , { argument }                        (* variant A *)
            | command , "(" , [ argument , { "," , argument } ] , ")"   (* variant B *)
            | command , { IDENT , "=" , expression } ;      (* variant C *)
command     = IDENT , { "." , IDENT } ;
argument    = [ IDENT , ":" ] , expression ;
expression  = or ;
or          = and , { "or" , and } ;
and         = not , { "and" , not } ;
not         = [ "not" ] , comparison ;
comparison  = sum , [ ( "==" | "!=" | "<" | "<=" | ">" | ">=" | "~" | "!~" | "in" ) , sum ] ;
sum         = product , { ( "+" | "-" ) , product } ;
product     = power , { ( "*" | "/" | "%" ) , power } ;
power       = unary , [ "**" , power ] ;
unary       = [ "-" ] , postfix ;
postfix     = operand , { "." , ( IDENT | TEXT ) } ;
operand     = literal | ref | IDENT | call | "(" , ( expression | pipeline ) , ")" | list | map ;
```

A field whose name is not an `IDENT` (a hyphen, an upper-case letter) is written
as a text after the dot: `headers."content-type"`. The text has no space before
it and is the name of the field. In an expression `a-b` stays the subtraction
of the fields `a` and `b`. In a place of type `field` (the fields of `select`
and `sort`, `by` of `group`) words joined by hyphens with no space around them
name one field: `select headers.content-type` reads the field `content-type` of
`headers`, and the printed program keeps the name as written. `a - b` with
spaces stays a subtraction there as well.

A pipeline in parentheses is a value: in a condition or a source it runs and
yields the only field of its only record, the only record, or the list of
records. A pipeline of the form `((a …) |> b)` is the pipeline `a … |> b`.

## 8. Values and assignment

```ebnf
let         = "let" , IDENT , "=" , ( pipeline | value_expression ) ;
statement   = … | assignment ;
assignment  = IDENT , ( "+=" | "-=" | "*=" | "/=" ) , expression ;
value_expression = literal | "-" , postfix | "not" , comparison
                 | "(" , expression , ")" | list | map
                 | ref , binary_operator , expression ;
```

The right side of a `let` is an expression when it starts with a literal, `-`,
`not`, `(`, `[`, `{` or `..`, or with a reference that a binary operator
follows. Any other right side is a pipeline, so `let b = @a`, `let b = @a |> count`
and `let n = f(1)` keep their meaning. The surface tree has no node for the
expression form: `let i = @i + 1` is the `let` of the pipeline
`evaluate @i + 1`, and the printer writes that long form.

`name op= expression` is the `let` of the same name whose value is
`@name op expression`: `i += 1` is `let i = evaluate @i + 1`. The operator and the
equals sign are written together; the statement is a compound assignment only
when an identifier at the start of a statement is followed by one of the four
operators and `=` without whitespace between them.

A name that is bound before a block and bound again inside it keeps the new value
after the block, so a counter or a sum works in `while`, `each` and `repeat`. A
name that is bound for the first time inside a block is gone after it.

`%` and `**` bind as written in section 7: `%` with `*` and `/`, `**` tighter and
associating to the right, the unary `-` tighter than `**`. They have no node in
the tree: `a % b` is the call `mod(a, b)` and `a ** b` is the call `pow(a, b)`.
`name %= expression` and `name **= expression` are assignments like the four of
the production `assignment`.

## 9. Values in text

```ebnf
text        = '"' , { character | place | "{{@" } , '"' ;
place       = "{@" , IDENT , { "." , IDENT } , "}" ;
```

A place inserts the value of a reference into a quoted text. The parser reads the
text `"a{@x}b"` as the call `format("a{}b", @x)`, so the tree has no node for a
place; the other `{` and every `}` of the text are doubled in the template. Only
`{@` opens a place: `{` followed by another character is itself, and `{{@` is the
two characters `{@`. A `{@` that is not followed by a name, optional fields and `}`
is `E_SYNTAX`. A raw text holds no places. The printer writes the call of `format`
and writes `{@` in a text as `{{@`.

### 9a. Bytes literal

```ebnf
bytes       = "b" , '"' , { ascii-character | byte-escape } , '"' ;
byte-escape = "\\" , ( "\\" | '"' | "n" | "r" | "t" | "0" | "x" , HEX , HEX ) ;
```

A bytes literal is the value of type `bytes`: `b"MZ\x90\x00"` is the four bytes
`4D 5A 90 00`. The letter `b` opens a literal only when the quote follows it
directly and no word precedes it without a space (`ab"x"` is not a literal). The
characters between the quotes are printable ASCII or one of the escapes above; each
escape is one byte, and `\xNN` takes two hexadecimal digits. A character outside
ASCII is `E_SYNTAX` with the problem `non_ascii_in_bytes` and a `fix` that writes
its UTF-8 bytes as `\xNN`; an unknown escape is `E_SYNTAX` with the problem
`unknown_escape`. A bytes literal holds no places. The parameter `data` of `write`
takes a bytes literal; a text written there is `E_TYPE`, and its `fix` is the same
text written as `b"…"`. The printer writes every byte outside printable ASCII, the
quote and the backslash as an escape.

## 10. Program lines

```ebnf
program-line = [ "^" ] , NAME , { word } , { IDENT , ":" , expression } ;
NAME         = ( letter | digit ) , { letter | digit | "." | "_" | "+" | "-" } ;
```

A stage whose name is not a command is a program line when `NAME` is a program
of the system: a file found in the entries of `PATH` (on Windows also with the
extensions of `PATHEXT`) that can be started. The line is the call
`run ["NAME", word, …]`; the named arguments after the words are the arguments
of `run`. The words follow the quoting of POSIX shells (`"…"`, `'…'` and the
escape `\`), and nothing else is done to them: a word is never split, never
expanded and never matched against file names. An unquoted `*`, `?` or `[…]`
is `E_UNCORRECTABLE`: quote the word to pass it as written, or select the
files with `find`. A name followed by `(` is a call, not a program line.

The prefix `^` forces the program: `^find /a -name x` is
`run ["find", "/a", "-name", "x"]` whether or not Nurt has a command of that
name. The order of precedence, from the first rule that applies:

1. the prefix `^` (a program);
2. a command of the catalog, its spelling variants and its synonyms (the
   command);
3. a word of a habit of another shell that the correction translates (the
   translation);
4. a program found in `PATH` (a program line);
5. otherwise the correction of the name, or `E_UNKNOWN_COMMAND`.

The words of the statement language (`let`, `when`, `each`, `repeat`, `while`,
`steps`, `define`, `params`, `exists`, `as`, `and`, `or`, `not`, `in`) are never
program names.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->

## 10. Programs written as text

The parameter `line` of `run` is a text that Nurt reads as programs, pipes and
redirections, with no shell. Its grammar, over the characters of the text:

```text
line        = ws , program , { ws , "|" , ws , program } , { ws , redirect } , ws ;
program     = word , { ws , word } ;
redirect    = ( ">" | ">>" | "2>" | "<" ) , ws , word | "2>&1" ;
word        = piece , { piece } ;
piece       = char | "'" , { any - "'" } , "'"
            | '"' , { any - '"' - "\" - "$" - "`" | "\" , ( '"' | "\" ) } , '"'
            | "\" , any ;
char        = any - ws - "|" - ">" - "<" - "$" - "`" - ";" - "&" - "(" - ")"
              - "*" - "?" - "[" - "]" - "{" - "}" - "~" ;
```

A `#` at the start of a word is not a `char` either. The redirections describe
the whole pipe: `>`, `>>` and `2>` are `stdout`, `stderr` and `mode`, `2>&1` is
`merge_stderr` and `<` is `stdin_file` of the first program; an input
redirection after a `|` is an error. The line is the text of the parameter,
not a syntax of the language: the surface tree holds `run` with the argument
`line: "…"`, and the executor turns it into `command` and the redirections
before the program is planned. The line is the shortest form of a pipe of
programs; the measured sizes are in `docs/commands/run.md`.

## 11. Sentences in natural language

A text that does not compile and has the form of a sentence, in Polish or in
English, is read by the rules of intents of the engine. No model of a language
takes part: the rules and the dictionary of intents (the stems of the words of
both languages, folded to lower case without the Polish diacritics) give the
same program for the same sentence on every system.

A text is a sentence when it has at least two words, none of the marks of a
program (`|>`, `{`, `}`, `=`, `[`, `]`, `(`, `)`, `@`, `$`, a word that ends
with `:`, a `#` or a quote at the start), and its compilation ends with a
syntax, lexical, naming or form error. The rules read what the sentence says
and not the order of its words:

| The sentence names | The program |
|---|---|
| the largest, the smallest, the newest or the oldest files, with a number | `find "P" type: file \|> sort size order: desc \|> first N` (`sort modified` for the newest and the oldest; `N` is 10 without a number) |
| how many files or directories | `find "P" type: file \|> count` |
| files larger than a size, files changed in a number of days or hours | `filter size > 1mb`, `filter modified > ago(7d)` after `find` |
| lines of code, for each directory or in total, of a language | `search /^/ "P" glob: "**/*.rs" \|> summarize by: directory`, `… \|> count` |
| build, lint, test or check, in a sentence | `project.check steps: [build, test]` (`project.check` without `steps` for check; a path after a word of place is the project) |
| how many files changed, how many calls failed | `@changed \|> count`, `@failed \|> count` |
| what changed, what failed, the summary of the session | `@changed \|> sort path`, `@failed \|> first 20`, `context` |

`P` is the text after a word of place (`w`, `in`) or the first path of the
sentence, and `.` without one. The name of a language (`rust`, `python`,
`typescript`, `javascript`, `go`, `java`) or of a file (`main.rs`) is the glob
of the files.

A sentence with one program that compiles runs as that program, and `ran` of
the report is the program. A sentence with several programs that compile (lines
of code without a language have one for each of `rs`, `py`, `ts` and `go`) is an
error whose `candidates` are the programs, each with a sentence that says what it
does; `accept` runs the one that was chosen. A sentence that no rule understands
keeps the error of its parsing.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
