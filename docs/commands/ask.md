---
command: ask
group: text
summary: Ask the user a question at the terminal and return the answer.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/ask.md -->
<!-- Responsibility:   Reference of the `ask` command: ask the user a question at the terminal and return the answer. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# ask

## Synopsis

```text
ask <prompt> [name: value]...
```

## Description

`ask` writes a question to the standard error output of the process and reads
one line from its standard input. It is the Nurt form of `read -p` and
`select` of a shell and of `Read-Host`. The result is one `value` record with
the answer as text, which a `let` keeps (`let name = ask "Name: "`, then
`@name.value`).

With `choices` the question is a menu. The choices are listed with their
numbers from 1, and the answer is the number or the text of a choice; the
result is the text of the choice. An answer that is not a choice is asked
again, and the third such answer ends the question with `E_INVALID_VALUE`.
With `default` an empty line is the answer `default`; without it an empty line
of a free question is an empty text.

`ask` needs a user at a terminal: the process runs in an interactive session
(`nurt repl`, or a command line that runs from a terminal) and both its
standard input and its standard output are terminals. A call without one, such
as a calling program, a script run from a pipe or a service, has nobody to ask, and
`ask` ends with `E_INTERACTIVE` before it reads anything. Its `fix` is the
form that works without a terminal: the answer is a parameter of the script,
declared with `params` and given on the command line (`nurt run script.nurt
answer: "value"`), and a menu is a parameter of the type `enum(a, b, c)`.
The input that ends before the answer is `E_INTERACTIVE` as well.

The answer is not hidden while it is typed, so `ask` is not the form for a
password; a program that asks for one runs with `run … terminal: true`.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `prompt` | `text` | required | The question. |
| `choices` | `list<text>` | none | Make the question a menu: the answer is a number or the text of one of the choices. |
| `default` | `text` | an empty answer is an empty text | The answer of an empty line. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `value` |

## Effect

| Property | Value |
|---|---|
| Category | `source` |
| Effect | `read` |
| Reversibility | `read` |
| Implementation | `builtin` |

## Examples

Ask for a name and keep the answer.

```nurt example
let name = ask "Name: "
```

Ask the user to choose one of three values.

```nurt example
ask "Colour? " choices: ["red", "green", "blue"]
```

Offer an answer for an empty line.

```nurt example
ask "Port? " default: "8080"
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_INTERACTIVE` | the call has no terminal for the user, or the input ended | declare the answer as a parameter of the script with `params` and give it on the command line |
| `E_INVALID_VALUE` | three answers in a row were not one of the choices | answer with the number or the text of a choice |
| `E_TYPE` | the question or the default is not text, or the choices are not a list of text | give text, and a list of text for `choices` |
| `E_MISSING_PARAM` | the question is missing | give the question as the first argument |

## Related

`run`, `evaluate`, `eval`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
