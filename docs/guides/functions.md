---
name: functions
description: Define and call functions of a program with define, results, return, recursion, calls in expressions and in arguments of stages, closures and the call of a function by name.
commands: [evaluate, eval]
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/guides/functions.md -->
<!-- Responsibility:   Guide: define and call functions of a program with define, results, return, recursion, calls in expressions and in arguments of stages, closures and the call of a function by name. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# functions

## Define and call

`define name(parameter: type = default, …) { … }` defines a function and `name(value, parameter: value)` calls it. A function is defined before its first call. The body sees its parameters (`@dir`) and its own `let` names, and nothing of the caller. A parameter without a default must be given; the error `E_MISSING_PARAM` lists the signature. A name that is a command of the catalog cannot be a function (`E_ARG`), and a function is defined once.

```text
define rotate_logs(dir: path, keep: int = 7) {
    find @dir glob: "*.log.*" |> sort modified order: desc |> skip @keep |> remove
}
rotate_logs("/var/log/app1")
rotate_logs("/var/log/app2", keep: 14)
```

## Results and types

The value of the last statement of the body is the result, or the value of `return`, which ends the function at once. A type after the parameters, `define fact(n: int): int { … }`, makes the engine check the result when the function ends (`E_TYPE`); without it the result is what the last statement gave, a list of records for a pipeline. A function that changes the world is called as a statement; it is one trash entry, and it is refused in an expression.

## Calls in expressions

A call is an operand of an expression: in a condition (`when fact(5) == 120 { … }`), in the value of `return` (`return @n * fact(@n - 1)`) and in an argument of a stage (`evaluate fact(5) + 1`, `write "/srv/out.txt" label(3)`). A call in an argument runs once, before the stage, and its arguments do not read the fields of the records of the stage.

The arguments of a call in an expression may be named, as in a call written as a statement: `when scale(3, n: 2) == 6 { … }`, `return f(@x, m: 5)`. The named arguments come last. Each goes to the parameter of its name, in any order, and a skipped parameter takes its default. A name that no parameter has is `E_UNKNOWN_PARAM`, a parameter given twice (by position and by name, or by name twice) is `E_PARAM_CONFLICT`, a parameter without an argument and without a default is `E_MISSING_PARAM`, and a positional argument after a named one is `E_SYNTAX`. The built-in functions of expressions (`lower`, `ago`, `contains`, `len`, …) take their arguments by position; a named argument in their call is `E_UNKNOWN_PARAM`. In syntax variant B, a call with named arguments that is the whole value of a stage argument reads as a sub-pipeline, so write it inside an operation or in variant A.

## Recursion and limits

A function may call itself. The depth ends with `E_LIMIT` at the configuration key `function.max_depth` (64), and the error names the function.

## Closures and the call of a function by name

A `define` in the body of a function is a closure: its body also sees the parameters and the `let` names of the enclosing function, with the values they had when the `define` ran. Functions are not values. `call("name", argument, …)` calls the function that a text names, so a function can be the parameter of another one:

```text
define double(x: int): int {
    return @x * 2
}
define apply(f: text, x: int): int {
    return call(@f, @x)
}
when apply("double", 21) == 42 {
    write "/srv/out.txt" "42" mode: overwrite
}
```

`call` refuses a function that changes the world, and a name that no function has is `E_UNKNOWN_NAME`.

## Files of functions

`import "/srv/lib/deploy.nurt"` loads the functions of a file before the program is bound. The file holds only `define` and `import` statements.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
