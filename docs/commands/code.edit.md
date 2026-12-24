---
command: code.edit
group: code
summary: Change, insert or remove the definition of a symbol in one file.
since: 0.1.5
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/code.edit.md -->
<!-- Responsibility:   Documents code.edit. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-05 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# code.edit

## Synopsis

```text
code.edit <path> <symbol> action: <enum(replace_body|replace|insert_before|insert_after|add_member|remove)> [name: value]...
```

## Description

Changes a definition named by its symbol, without line numbers and without
the old text of the definition. The symbol names exactly one definition in
the file: a name (`push`) or a qualified name whose parts are separated by `.`
or `::` (`Stack.push`, `shapes::area`); `kind` and `line` tell definitions of
one name apart. Several definitions fail with `E_AMBIGUOUS`: the `candidates`
are the same call with the `line` of each definition, ready to run, and the
`fix` is the first of them. A name without a definition fails with
`E_SYMBOL_NOT_FOUND` and lists the closest names. A file whose language has no
grammar fails with `E_UNSUPPORTED_LANGUAGE` and lists the languages
`code.languages` reports.

The `action` selects the change; `with` is its text, which is indented as the
surroundings of the definition are, by the indentation unit of the file, and
which keeps its own relative indentation:

| Action | Result |
|---|---|
| `replace_body` | the body of a function or a method is replaced and the signature is kept; a body in braces gets the new lines between the braces, an indented body (Python) gets them at the indentation of the old body |
| `replace` | the whole definition is replaced by `with`; the first line takes the place of the start of the definition |
| `insert_before` | `with` is inserted before the definition and before the attributes and documentation comments above it, and a blank line separates it from them |
| `insert_after` | `with` is inserted after the definition, and a blank line separates it from the definition |
| `add_member` | `with` is added at the end of the body of a class, a structure, an enumeration, an interface or a module; a blank line separates a member of several lines from the member before it. In Rust a function given to a `struct` or an `enum` goes to the end of the `impl` block of the type that holds its other methods |
| `remove` | the definition, the attributes and documentation comments above it and one blank line around it are removed; `with` is not given |

The file is written as `edit` writes it, through the transaction of the
executor: the preview shows the change, one log operation holds it and one
`undo` restores the file, the file is declared with the entity tag it was read
with, and `if_match` or a change made in the meantime fails with `E_STALE`.
The line endings of the file are kept: in a file whose lines all end with
`\r\n`, the new lines do too. A file that is not UTF-8 text fails with
`E_ENCODING`; change it with `edit`. Because the change takes part in the
transaction, several calls, also of other commands, written in `steps` are
written and undone together.

After the change the file is checked as `edit` checks it (`validate`): a
change that adds a syntax error is not written. The call fails with
`E_ROLLED_BACK`, the `cause` holds the position of the first new error, and
the file is unchanged; errors that the file had before the change do not
count.

The preview holds a `map` record with `symbol`, `action`, `language`,
`before`, the lines of the definition before the change, and `after`, the
lines of the changed definition or of the inserted text after it. The `effect`
record has the same lines in `summary` as `before_first`, `before_last`,
`after_first` and `after_last`; a removal has no `after_first` and no
`after_last`, and the `diff` of the change shows every hunk with its line
numbers.

Attributes (`#[...]`), decorators (`@...`) and documentation comments
(`///`) on the lines directly above a definition belong to it for
`insert_before` and `remove`. `replace` replaces the definition itself and
leaves those lines where they are; `replace_body` and `add_member` do not touch
them.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `path` | `path` | required | Source file of the symbol, or, with `symbol`, a directory: the file below it that defines the symbol is used. |
| `symbol` | `text` | required | Symbol name, or a qualified name such as Class.method or module::function; it must name one definition. |
| `action` | `enum(replace_body\|replace\|insert_before\|insert_after\|add_member\|remove)` | required | What to do: replace the body and keep the signature, replace or remove the definition, insert text before or after it, or add a member at the end of its body. |
| `with` | `text` | none | New text of the action; not given with remove. It is indented as its surroundings are. |
| `kind` | `enum(function\|method\|class\|struct\|interface\|enum\|variable\|constant\|field\|module\|type\|macro\|any)` | `any` | Kind of symbol, to tell definitions of one name apart. |
| `line` | `int` | none | Line of the definition, counted from 1, to tell definitions of one name apart. |
| `if_match` | `text` | none | Expected etag of the file. |
| `validate` | `enum(off\|warn\|reject)` | `reject` | Do not write a change that adds a new syntax error. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `effect` |

## Effect

| Property | Value |
|---|---|
| Category | `change` |
| Effect | `local` |
| Reversibility | `reversible` |
| Implementation | `builtin` |
| Reversibility conditions | The file is restored by one undo. |

## Examples

Replace the body of a method and keep its signature.

```nurt example
code.edit "/home/user/app/src/stack.py" "Stack.push" action: replace_body with: "self.items.append(item)\nreturn len(self.items)"
```

Add a method at the end of a class.

```nurt example
code.edit "/home/user/app/src/stack.py" "Stack" action: add_member with: "def peek(self):\n    return self.items[-1]"
```

Insert a function after another and remove a third one in one transaction.

```nurt example
steps {
    code.edit "/home/user/app/src/lib.rs" "total" action: insert_after with: "pub fn average(a: u32, b: u32) -> u32 {\n    total(a, b) / 2\n}"
    code.edit "/home/user/app/src/lib.rs" "legacy_total" action: remove
}
```

Change the second of two definitions of one name.

```nurt example
code.edit "/home/user/app/src/shapes.py" "area" action: replace_body with: "return self.width * self.height" line: 14
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_MISSING_PARAM` | `path`, `symbol` or `action` was not given, or `with` is missing for an action that needs text. | Give the parameter. |
| `E_UNKNOWN_VALUE` | `action` is not one of the six actions. | Use a listed action. |
| `E_PARAM_CONFLICT` | `with` was given with `action: remove`. | Remove `with`, or use `action: replace`. |
| `E_SYMBOL_NOT_FOUND` | No definition has the name; the error lists the closest names. | Use one of the listed names. |
| `E_AMBIGUOUS` | The name has several definitions; `candidates` lists one call for each, with its `line`. | Run one of the candidates, or qualify the name. |
| `E_UNSUPPORTED_LANGUAGE` | The file has no grammar. | Use `edit` for files of languages that `code.languages` does not list. |
| `E_INVALID_VALUE` | `replace_body` of a definition without a body, or `line` is not positive. | Use `replace`, or give a positive line. |
| `E_NO_MATCH` | `add_member` of a function to a Rust type without an `impl` block that has methods. | Add the `impl` block with `insert_after`. |
| `E_ROLLED_BACK` | The change adds a syntax error; the file is unchanged. | Correct `with`, or pass `validate: warn`. |
| `E_STALE` | The file changed after it was read, or `if_match` does not match. | Run the call again. |
| `E_ENCODING` | The file is not UTF-8 text. | Change it with `edit`. |
| `E_NOT_FOUND` | The file does not exist. | Check the path. |

## Related

`code.read`, `code.rename`, `code.outline`, `edit`, `replace`, `insert`,
`undo`, `steps`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
