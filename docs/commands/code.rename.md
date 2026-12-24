---
command: code.rename
group: code
summary: Rename a symbol and its references across files in one operation.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/code.rename.md -->
<!-- Responsibility:   Documents code.rename. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# code.rename

## Synopsis

```text
symbol |> code.rename <to> [name: value]...
code.rename <to> path: <path> [name: value]...
```

## Description

Renames one symbol and every reference to it. The source form addresses the
symbol by `path` with `line` and `column`, or by `symbol`, a name or a
qualified name such as `Parser.parse`. Without `column`, the first identifier
of `line` is used. The stage form renames the symbol of each input `symbol`
record at the `path` and `line` of the record, with the same choice of
language server as the source form. Records that name the same symbol more
than once, as a repeated record does, are renamed once: a record whose name
lies in an edit planned for an earlier record is skipped. Records of symbols
with different names are refused with `E_INVALID_VALUE`, because all of them
would receive the one new name.

The new name is the first positional argument, as in `rename`, and the path is
named: `code.rename "newName" path: "/src" symbol: "oldName"`. A path written
first is bound to `path` as well: `code.rename "/src" "newName"` and
`code.rename "/src" to: "newName"` mean the same call. Two positional
names that are not paths are refused with `E_ARITY`.

The edits come from the language server of the language (`source: lsp`) or
from syntax analysis (`source: syntax`), which replaces the whole identifier
in code of the files of the same language family (TypeScript and JavaScript
form one family, C and C++ another). `source: auto` uses the server when one
is available and syntax analysis otherwise; a server that fails, times out
or returns no edits is reported as `semantic_fallback`. Occurrences in
comments and string literals are renamed only with `include_comments` and
`include_strings`.

Syntax analysis leaves the parameters and the variables of functions alone when
they only have the same name as the symbol, in its own file and in others. The
rename of such a parameter or variable changes it in its function and nowhere
else; the name of an argument in a call (`f(size=1)`) is left as it is and
reported as `rename_incomplete`. The analysis knows the variables of functions
in C, C++, C#, Go, Java, JavaScript, Kotlin, PHP, Python, Rust, Swift and
TypeScript.

The engine is stated in the result. The preview has `source` (`lsp` or
`syntax`), `server` and `confidence` in its `map` record, and the `effect`
record counts the edits in `lsp_edits` or in `syntax_edits`, and the first
line of the result of the rename names the engine that made the changes, from
the same counters of `summary` of the report:

```text
OK code.rename · 7 repl · 3 files · engine lsp · undo 5
OK code.rename · 7 repl · 3 files · engine syntax · undo 6
```

When both engines made edits the line gives the count of each:
`engine lsp 4 + syntax 3`. A rename that
went by syntax analysis although `source: auto` allows a server carries a
`semantic_fallback` note with the cause and what to do about it: the server
was not found in the `PATH` of the engine (install it, or set
`code.servers.<language>.command`, and check `code.servers_allow`), it gave no
answer in time (raise `code.timeout`), or it failed (run the call again with
`source: lsp` to get its error). An engine opened without language servers
says so in the same note.

The project root decides which files the server knows and which files the
rename searches and changes: a reference in a directory outside it is neither
found by the server nor changed. The root is `root` when given. Otherwise it
is the nearest directory above the file that holds `.git`, `pyproject.toml`,
`setup.py`, `setup.cfg`, `pyrightconfig.json`, `Pipfile`, `package.json`,
`tsconfig.json`, `jsconfig.json`, `deno.json`, `go.work`, `go.mod`,
`Cargo.toml`, `compile_commands.json`, `compile_flags.txt`, `.clangd`,
`pom.xml`, `build.gradle`, `build.gradle.kts`, `settings.gradle`,
`settings.gradle.kts`, `composer.json`, `Gemfile` or `Package.swift`. Without
a marker, the root of a Python package is the directory above its outermost
package (the directories with `__init__.py`), then the base directory of the
call when the file lies under it, and last the directory of the file. In that
last case the plan carries a `rename_incomplete` note that names the
directory, because files in other directories were not searched; give `root`
or `paths` to include them. Syntax analysis reads at most
`code.index_max_files` files; in a larger project the files around the symbol
are read first and the note says that others were left out.

The plan is checked before anything is written:

- an edit outside the scope is not applied and is reported as
  `outside_project` (outside `root` and `paths`) or `rename_incomplete`
  (another file under `scope: file`);
- a changed file that already uses the new name in code fails with
  `E_RENAME_CONFLICT`;
- syntax analysis that finds more than one definition of the name fails
  with `E_SYMBOL_AMBIGUOUS`, because every definition would be renamed;
- server edits that do more than replace the old name are listed in the
  `alarms` field of the plan summary.

The result holds one `rename_edit` record per edit and a `map` record with the
plan summary: `plan` (identifier), `from`, `to`, `source`, `server`,
`confidence` (`semantic` for server edits, `identifier` for syntax
analysis), `root`, `files`, `total`, `alarms` and `leftovers`.

Execution writes every file in one log operation, together with the file
creations, renames and deletions requested by the server. A file changed
after it was read fails with `E_STALE` before anything is written, and a
file the plan did not read is never changed without that check. All problems
found before the first change (a path that is invalid or too long, an
existing target, a missing or read-only file, a directory that is missing or
not writable) are reported together in one error whose detail `problems`
lists them. After the
change, syntax errors and language server errors of every written file are
compared with the errors before the change; a new error restores every file
and fails with `E_ROLLED_BACK`. With `check_references`, occurrences of the
old name left in code, comments, strings, documentation, configuration and
file names are reported as `references_left`; occurrences left in code of the
same language family are also reported as `rename_incomplete`. The search
leaves out the files that the ignore files of the project exclude and the
directories of version control, dependencies and builds (`.git`,
`node_modules`, `venv`, `target`, `build`, `dist`).

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `to` | `text` | required | New name of the symbol. |
| `path` | `path` | none | Source file of the symbol, or, with `symbol`, a directory: the file below it that defines the symbol is used. |
| `line` | `int` | none | Line of the symbol in the source form, counted from 1. |
| `column` | `int` | none | Column of the symbol in the source form, counted from 1. |
| `symbol` | `text` | none | Symbol name, optionally qualified as Container.name, instead of a position. |
| `scope` | `enum(project\|file)` | `project` | Rename in the whole project or only in the file. |
| `paths` | `list<path>` | the project | Files and directories to rename in. |
| `include_comments` | `bool` | `false` | Also rename occurrences in comments. |
| `include_strings` | `bool` | `false` | Also rename occurrences in string literals. |
| `source` | `enum(auto\|lsp\|syntax)` | `auto` | Language server, syntax analysis with confidence, or the server when available. |
| `check_references` | `bool` | `true` | Report references to the old name left after the change. |
| `language` | `text` | `"auto"` | Programming language; auto detects it from the file extension. |
| `root` | `path` | detected from the location of the file | Project root for the language server. |

## Input and output

| Form | Input | Output |
|---|---|---|
| `stage` | `symbol` | `effect` |
| `source` | `none` | `effect` |

The `effect` record has `kind: "code.rename"`, the changed files in
`changes`, the counters `files_modified`, `files_created`, `files_deleted`,
`files_renamed`, `replacements` and `lsp_edits` or `syntax_edits` in
`summary`, and the codes of the notable effects in `notable`.

## Effect

| Property | Value |
|---|---|
| Category | `change` |
| Effect | `local` |
| Reversibility | `reversible` |
| Implementation | `language_server` |
| Reversibility conditions | All changed files are restored together by one undo. |
| Fallback | `builtin` |

## Examples

Rename the function `total` defined in `math.py`.

```nurt example
code.rename "sum_all" path: "/srv/app/src/math.py" symbol: "total"
```

Rename the symbol at line 12, column 5, also in comments.

```nurt example
code.rename "parse_header" path: "/srv/app/src/reader.py" line: 12 column: 5 include_comments: true
```

Rename a method found by name, with syntax analysis limited to one
directory.

```nurt example
code.symbols "loadConfig" path: ["/srv/app/src"] kind: method match: exact |> code.rename "readConfig" source: syntax paths: ["/srv/app/src"]
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_INVALID_VALUE` | `to` is not an identifier or equals the current name, or the input names symbols with different names. | Give another name, or rename each name in its own call. |
| `E_MISSING_PARAM` | Neither `symbol` nor `line` was given. | Give `symbol`, or `line` and `column`. |
| `E_SYMBOL_NOT_FOUND` | No identifier at the position, no definition of `symbol`, or the server found nothing to rename. | Check the position or the name. |
| `E_SYMBOL_AMBIGUOUS` | `symbol` has several definitions in the file, or syntax analysis found several definitions of the name; `candidates` lists one call for each definition. | Give `line` and `column`, narrow `paths`, or use `source: lsp`. |
| `E_RENAME_CONFLICT` | The new name is already used in a changed file. | Choose another name. |
| `E_UNSUPPORTED_LANGUAGE` | No grammar for the file and no server. | Give `language` or install the server. |
| `E_EXTERNAL_MISSING` | `source: lsp` and no server for the language. | Install the server or use `source: syntax`. |
| `E_EXTERNAL_FAILED` | `source: lsp` and the server failed. | See the message of the server. |
| `E_STALE` | A file changed after the plan, or the plan did not read a file it would change. | Run the rename again. |
| `E_ROLLED_BACK` | The rename introduced a new error; every file was restored. | Review the reported error. |
| `E_LIMIT` | More than 500 files would change, or a file exceeds `code.file_bytes_max`. | Narrow `paths` or raise the limit. |

## Related

`code.references`, `code.symbols`, `code.diagnostics`, `undo`,
`help skill: "refactoring"`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
