---
command: search
group: core
summary: Search file content for text, regular expressions or syntax patterns.
since: 0.1.0
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/search.md -->
<!-- Responsibility:   Reference of the `search` command: search file content for text, regular expressions or syntax patterns. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# search

## Synopsis

```text
search <pattern> <path>... [name: value]...
entry|content|line |> search <pattern> [name: value]...
```

## Description

`search` finds a pattern in the content of files. The source form walks the
given files and directories: a directory is searched recursively, with the
filters `glob`, `exclude`, `exclude_preset`, `hidden` and `gitignore`, and
with the file types of `file_type` and `exclude_file_type`. A link given as a
path is followed to the file or directory it names; links inside a directory
are not followed. The stage form searches the files of input `entry` records
(a directory entry is walked as in the source form), the text of input
`content` records and the text of input `line` records. Without matches the
result is empty.

`glob` and `exclude` compare patterns and paths in Unicode normalization
form C (NFC). A name stored decomposed, as on macOS volumes, matches a
pattern written composed, and a decomposed pattern matches a composed name.

A pattern is text, a regular expression written as `/…/flags`, or a list of
both. With `mode: auto` text is matched literally and `/…/` is a regular
expression; `mode: literal` and `mode: regex` treat every pattern one way.
With a list of patterns every match carries `pattern`, the index of its
pattern from 0, and `output: counts` gives one count per pattern.

The groups of a match are read by number (`groups.1`) and by name
(`groups.name`, for a group `(?<name>…)`) in `select`, `filter`, `sort` and
`assert`; `groups.0` is the whole match and a group that did not match is `null`.

Regular expressions use the syntax of the Rust `regex` crate: classes such
as `[a-z]`, `\d`, `\w`, `\s`, Unicode properties `\p{Greek}`, groups `( )`,
`(?:…)`, named groups `(?<name>…)` and `(?P<name>…)`, and the flags `i`,
`m`, `s` and `x`. Classes, `\w`, `\b` and case folding follow Unicode. `^`
and `$` match at the start and end of every line. Look-ahead, look-behind
and back-references are evaluated by a backtracking engine with a step
limit; such matches report `regex_engine: backtracking`, and a line that
exceeds the step limit counts as not matching (notable
`regex_backtracking`). Compared with JavaScript regular expressions, `\d`
and `\w` also match non-ASCII digits and letters, and the flags `g`, `u`
and `y` do not exist.

Every matching line is one `match` record with the position of its first
match. `line` holds the whole matching line and `text` the matched text, the
span `start` to `end` at `column` of the line; a later `replace` or `insert`
uses `text` and the position to find the match again. The default table of a
result shows `path`, `no`, `column`, `text` and `count`; the whole line is
the field `line` of the record, which is part of the record in the format
`json`. With `only_matching` every match is one record and `line` holds the
matched text. `start` and `end` count bytes from the start of the file as
stored, also in files that are not UTF-8; `column` counts characters from 1.
With `multiline` a match may cross line breaks and reports `end_line` and
`end_column`; a literal pattern that contains a line break implies it, and so
does a regular expression that names one (`\n` or `\r`, outside a negated
character class such as `[^\n]`).

Binary files are skipped and counted (notable `binary_skipped`) unless
`binary: text` is given. Text in another encoding, such as UTF-16 or
Windows-1250, is decoded before matching. Every line of a match is given
whole by default (`max_line: 0`); a long result is cut only between whole
lines by the budget of the response. With `max_line` given, lines longer than
that many characters are shortened around the first match, with a marker of
the omitted characters (notable `truncated_lines`).

`max_per_file` limits the matches reported for one file; `0`, like leaving it
out, means no limit.

`output: matches` gives `match` records. `output: counts` gives one `match`
record per file, or per file and pattern, with `count`, the number of
matches, and the position of the first match. `output: files` and
`output: unmatched` give `entry` records of the files with and without
matches, with `match_count`.

`sort: path` keeps the order of the walk (roots in the order given, then
depth first by name) or of the input records, and produces records as files
are searched. `sort: modified` puts the most recently modified files first,
`sort: count` the files with the most matches, and `sort: rank` the files
that match the most patterns, then the most matches, then the shallowest
paths; these orders search every file first. With `adaptive: true` and a
limit on the number of records (for example `|> first 50`), files with the
most matches are shown in full while the records fit in the limit, and the
other files are given as one `match` record with `count` and
`summarized: true`.

`scope`, `enclosing` and `mode: syntax` use the code command group. `scope`
keeps the matches in code, comments or string literals; a file of a
language without a grammar counts as code only. `enclosing` adds
`container`, the qualified name, kind and lines of the innermost definition
around each match; without the code group the field is left out. With
`mode: syntax` the pattern is a code pattern of the language with
metavariables; the captured metavariables are in `named`.

| Metavariable | Matches |
|---|---|
| `$NAME` | exactly one node, captured as `NAME`; the same name twice matches equal code |
| `$$NAME` | one node or operator, captured as `NAME` |
| `$$$NAME` | any number of neighboring nodes, also none, captured as `NAME` |
| `$_`, `$$$` | the same without a capture |

Names are written in upper case. A pattern is a whole construct of the language,
so a definition includes its body: `fn $NAME($$$ARGS) { $$$BODY }`. In Python a
header that ends with a colon, `def $NAME($A, $B):`, stands for the statement
with any body. A syntax search that finds nothing notes `nothing_matched` with
these rules.

Files are searched in parallel within the thread limit of the execution;
the order of the result does not depend on the number of threads.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `pattern` | `text \| regex \| list<text \| regex>` | required | Pattern; with a list, counts are given per pattern. |
| `path` | `list<path>` | required | Files or directories to search in the source form. |
| `glob` | `glob \| list<glob>` | `"**"` | Name patterns of the files to search. |
| `mode` | `enum(auto\|literal\|regex\|syntax)` | `auto` | Pattern mode; auto treats text as literal and /…/ as a regular expression. |
| `case_sensitive` | `bool` | `true` | Match with case sensitivity. |
| `whole_word` | `bool` | `false` | Match whole words only. |
| `multiline` | `bool` | `false` | Allow matches across lines. |
| `invert` | `bool` | `false` | Produce the lines that do not match. |
| `only_matching` | `bool` | `false` | Give only the matched text instead of the whole line. |
| `trim` | `bool` | `false` | Trim leading and trailing whitespace of lines. |
| `dedupe` | `bool` | `false` | Drop repeated identical lines. |
| `scope` | `enum(any\|code\|comments\|strings)` | `any` | Part of source code in which matches count. |
| `enclosing` | `bool` | `false` | Add the enclosing code element of each match. |
| `max_line` | `int` | `0` | Maximum length of a reported line in characters; 0 gives every line whole. |
| `exclude` | `list<glob>` | `[]` | Patterns to exclude, in gitignore syntax. |
| `exclude_preset` | `list<enum(vcs\|deps\|build\|cache)>` | `[]` | Predefined exclusions: version control, dependencies, build output, caches. |
| `context` | `int` | `0` | Lines of context before and after each match. |
| `before` | `int` | none | Lines of context before each match. |
| `after` | `int` | none | Lines of context after each match. |
| `output` | `enum(matches\|files\|counts\|unmatched)` | `matches` | Matches, matching files, counts per file, or files without matches. |
| `max_per_file` | `int` | none | Maximum number of matches per file; `0` and no value mean no limit. |
| `binary` | `enum(skip\|text)` | `skip` | Skip binary files or search them as text. |
| `whitespace` | `enum(exact\|trailing\|indent\|normalize)` | `exact` | Tolerance of whitespace differences for literal patterns. |
| `hidden` | `bool` | `true` | Include hidden files. |
| `gitignore` | `bool` | `false` | Apply the rules of .gitignore files. |
| `language` | `text` | none | Programming language of syntax patterns. |
| `file_type` | `list<text>` | `[]` | File types by extension, such as go or ts; applies in every output mode. |
| `exclude_file_type` | `list<text>` | `[]` | File types by extension to leave out. |
| `sort` | `enum(path\|modified\|count\|rank)` | `path` | Sort key of the results; rank orders by relevance. |
| `adaptive` | `bool` | `false` | Fit the result to the limit: full matches for files with most matches, counts for the rest. |

## Input and output

| Form | Input | Output |
|---|---|---|
| `source` | `none` | `match`, `entry` |
| `stage` | `entry`, `content`, `line` | `match`, `entry` |

`match` fields: `path`, `no`, `column`, `start`, `end`, `text`, `line`,
`etag`, and when they apply `groups` (group 0 is the whole match), `named`,
`before`, `after`, `count`, `pattern`, `container`, `regex_engine`,
`end_line`, `end_column`, `summarized`. In the stage form the offsets of a
`content` record with one or more ranges of lines, and of a `line` record
without `start`, count from the start of the record text; consecutive `line`
records of one file are counted together. The lines of a `content` record
keep their numbers in the file, also for several ranges.

The text form of the result shows the columns `path`, `no`, `column`, `text`
and, when it applies, `count`. All fields stay in the JSON form and appear in
the text with verbosity `detailed` or when the request names them in
`fields`.

## Effect

| Property | Value |
|---|---|
| Category | `source` |
| Effect | `read` |
| Reversibility | `read` |
| Implementation | `builtin` |

## Examples

Find literal text in the files of a directory.

```nurt example
search "fn main" "/home/user/app/src"
```

```text expected
/home/user/app/src/main.rs:1:1: fn main() {
```

Show the names captured by a regular expression, one record per match.

```nurt example
search /fn (?<name>\w+)/ "/home/user/app/src" only_matching: true
```

```text expected
/home/user/app/src/lib.rs:1:5: fn run
/home/user/app/src/main.rs:1:1: fn main
```

Search a log without regard to case, with one line of context.

```nurt example
search "warning" "/home/user/app/logs" case_sensitive: false context: 1
```

```text expected
/home/user/app/logs/app.log:2:1: WARNING: disk almost full
```

Count the matches of each pattern of a list per file.

```nurt example
search ["run", "main"] "/home/user/app/src" output: counts
```

List the files with matches, the files with the most matches first.

```nurt example
search /\brun\b|\bmain\b/ "/home/user/app" output: files sort: count
```

A response that leaves records out carries `more: next` in its first line and the field
`continuation`; the command `next` returns the next part without running the
command again.

```text
OK search · shown 50 of 212 · more: next
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_MISSING_PARAM` | No pattern, or no path in the source form. | Give `pattern` and `path`. |
| `E_REGEX` | The regular expression is not valid; `found` holds the pattern. | Correct the expression at the reported character. |
| `E_LIMIT` | A compiled pattern is too large, more results than `max_records` are held for `sort`, or a file above the text limit is searched with `scope`, `enclosing` or a syntax pattern. | Simplify the pattern, narrow the search, or search the file with a text pattern. |
| `E_UNKNOWN_VALUE` | A value of an enumeration or a file type is unknown. | Use one of the listed values. |
| `E_INVALID_VALUE` | A count is negative, or the pattern list is empty. | Give 0 or more, or at least one pattern. |
| `E_TYPE` | A parameter or an input record has another type. | Pass text, regular expressions, paths, or `entry`, `content` and `line` records. |
| `E_PARAM_CONFLICT` | `invert` is combined with `scope` or `mode: syntax`. | Leave out one of them. |
| `E_UNSUPPORTED` | `scope` or `mode: syntax` is used without the code command group. | Load the code group, or search with `scope: any` and a text pattern. |
| `E_PATH_RELATIVE` | A relative path is given without a base directory. | Give an absolute path or set the `base` option. |
| `E_NOT_FOUND` | A file or directory of `path` does not exist. | Check the path. |
| `E_PERMISSION` | A root cannot be read. | Check the access rights of the path. |
| `E_IO` | A root cannot be read. | Check the access rights of the path. |

## Related

`find`, `read`, `lines`, `replace`, `help skill: "text-editing"`.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
