<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           spec/grammar.md -->
<!-- Responsibility:   Documents Grammar. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.6, 2026-12-03 -->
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
call        = IDENT , "(" , [ argument , { "," , argument } ] , ")" ;
```

A call is written with parentheses and commas in all three syntax variants,
for a name defined earlier with `define`. A call is an operand of an
expression wherever an expression stands: in a condition, in a value of
`return`, and in an argument of a stage (`evaluate fact(5) + 1`,
`write "/srv/out.txt" label(3)`). A call in an argument of a stage runs once,
before the stage starts, and its value is the value of the argument; the
arguments of the call are evaluated at the same time, so they do not read the
fields of the records that the stage processes.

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
params      = "params" , "{" , { NL } , param , { NL , { NL } , param } , { NL } , "}" ;
```

`params` is the first statement of a file.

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
product     = unary , { ( "*" | "/" ) , unary } ;
unary       = [ "-" ] , postfix ;
postfix     = operand , { "." , IDENT } ;
operand     = literal | ref | IDENT | call | "(" , ( expression | pipeline ) , ")" | list | map ;
```

A pipeline in parentheses is a value: in a condition or a source it runs and
yields the only field of its only record, the only record, or the list of
records. A pipeline of the form `((a …) |> b)` is the pipeline `a … |> b`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
