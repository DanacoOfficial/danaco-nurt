---
command: code.read
group: code
summary: Read the definition of a symbol instead of the whole file.
since: 0.1.5
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/code.read.md -->
<!-- Responsibility:   Documents code.read. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-11-30 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# code.read

## Synopsis

```text
code.read <path> <symbol> [name: value]...
```

## Description

Reads the definition of one named symbol, a function, a method, a class, a
structure or a constant, instead of the whole file. The result is the lines
of the definition, so a call costs the size of the definition and not the
size of the file.

`path` is a source file or a directory. A directory is searched for the
symbol in the files that have a grammar, in path order; `glob` and `exclude`
narrow the files, and the directories of dependencies, version control and
caches are skipped as `code.symbols` skips them. `symbol` is a name
(`push`) or a qualified name whose parts are separated by `.` or `::`
(`Stack.push`, `shapes::area`); a qualified name matches the definition whose
container is the container named or ends with it. `kind` keeps only the
definitions of one kind.

Every definition found is one `content` record, written like the result of
`read`: the lines of the definition with their numbers, the file, the range of
the lines in `range`, the number of lines of the file in `total_lines`, the
`etag` of the file, which `if_match` of the changing commands accepts, and the
`symbol` record of the definition in `symbols`. `context` adds that many lines
before and after the definition; `signature_only` gives the lines of the
signature up to the body, without the body.

When the name has several definitions, all of them are read, in path and line
order. With `single: true` the call lists them instead, as `symbol` records
with the file, the line, the kind and the container, and reads none; the
list is a result and not an error, and one of the definitions is then read by
its qualified name or by the file of its record.

A name that has no definition fails with `E_SYMBOL_NOT_FOUND`. The error lists
the closest names, compared without regard to letter case, with an edit
distance of at most 2, the nearest first and then in alphabetical order, and
the `fix` is the call with the nearest name.

The definitions are found by syntax analysis, as `code.symbols` and
`code.outline` find them. A file without a built-in grammar is asked of its
language server when `source` allows it and a server is available.
Attributes, decorators and documentation comments above a definition are part
of it only when the grammar of the language makes them part of it; use
`context` to read them.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `path` | `path` | required | Source file, or a directory whose files are searched for the symbol. |
| `symbol` | `text` | required | Symbol name, or a qualified name such as Class.method or module::function. |
| `kind` | `enum(function\|method\|class\|struct\|interface\|enum\|variable\|constant\|field\|module\|type\|macro\|any)` | `any` | Kind of symbol. |
| `context` | `int` | `0` | Lines read before and after the definition. |
| `signature_only` | `bool` | `false` | Read the signature of the definition without its body. |
| `single` | `bool` | `false` | When the name has several definitions, list them as symbol records instead of reading all of them. |
| `glob` | `glob` | `"**"` | Only files of a directory whose path matches this pattern. |
| `exclude` | `list<glob>` | `[]` | Paths of a directory to skip, in gitignore syntax. |
| `source` | `enum(auto\|lsp\|syntax)` | `auto` | Language server, syntax analysis, or the server when available. |
| `language` | `text` | `"auto"` | Programming language; auto detects it from file extensions. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `content`, `symbol` |

## Effect

| Property | Value |
|---|---|
| Category | `source` |
| Effect | `read` |
| Reversibility | `read` |
| Implementation | `builtin` |
| External use | `language_server`; Uses a language server for files without a grammar when one is installed; syntax analysis answers every file that has a grammar. |

## Examples

Read one method by its qualified name.

```nurt example
code.read "/home/user/app/src/stack.py" "Stack.push"
```

Read a function with the two lines around it.

```nurt example
code.read "/home/user/app/src/lib.rs" "total" context: 2
```

Read the signature of every function named `parse` in a directory, without the
bodies.

```nurt example
code.read "/home/user/app/src" "parse" kind: function signature_only: true glob: "**/*.go"
```

List the definitions of a name instead of reading them.

```nurt example
code.read "/home/user/app/src" "run" single: true
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_MISSING_PARAM` | `path` or `symbol` was not given. | Give both. |
| `E_SYMBOL_NOT_FOUND` | No definition has the name; the error lists the closest names. | Use one of the listed names, or list the symbols with `code.outline` or `code.symbols`. |
| `E_UNSUPPORTED_LANGUAGE` | The file has no grammar and no language server answered. | Give `language`, or install the server. |
| `E_INVALID_VALUE` | `symbol` is empty, `kind` is unknown or `context` is negative. | Correct the value. |
| `E_NOT_FOUND` | The file or the directory does not exist. | Check the path. |
| `E_ENCODING` | The file is not UTF-8 text. | Read lines of it with `read`. |
| `E_LIMIT` | A file is larger than `code.file_bytes_max`. | Raise the limit. |
| `E_EXTERNAL_MISSING` | `source: lsp` and no server for the language. | Install the server or use `source: syntax`. |

## Related

`read symbol:`, `code.outline`, `code.symbols`, `code.definition`,
`code.edit`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
