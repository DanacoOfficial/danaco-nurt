<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/reference/report-output.md -->
<!-- Responsibility:   Documents Report output. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Report output

The result of a program is the report `nurt-report/1`. The crate `nurt-report`
reduces the report to the requested level of detail and renders it in one of
four formats. The response envelope `nurt-response/1` carries the reduced
report and the rendered text.

## Call options

| Option | Type | Default | Effect |
|---|---|---|---|
| `format` | `text`, `json`, `markdown`, `compact` | `text` | Format of the rendered result. |
| `verbosity` | `quiet`, `normal`, `detailed` | `normal` | Level of detail of the report. |
| `limit` | integer, 1 to 5000 | `50` | Number of changes or records per page. |
| `diff` | `none`, `stat`, `unified` | `unified` | Form of differences. |
| `diff_context` | integer | `3` | Context lines of a difference; fixed when the hunks are produced, not changed by the renderer. |
| `max_chars` | integer | `0` | Largest number of characters of one text field; `0` means no limit. |
| `budget_chars` | integer | `0` | Largest number of characters of the whole rendered text; `0` means no limit. |
| `fields` | list of names | all fields | Fields kept in the rows of a reading program. |
| `save_to` | absolute path | none | File that receives the full result; the report gives `result_file`. |

Configuration keys `report.diff_max_hunks` (default `20`) and
`report.diff_max_lines` (default `200`) bound the differences at verbosity
`normal`.

The terminal width and the colors apply to the format `text` of the command
line only. The text of a response contains no ANSI sequences and is not
shortened to a terminal width.

## Verbosity

| Level | Kept | Removed |
|---|---|---|
| `quiet` | the first line (see First line), `notable`, `irreversible`, `error`, `result_file`, records of a reading program | changes, differences, `bulk`, `timing`, `cwd` and `command` of a run, the line `targets` |
| `normal` | everything of `quiet`, changes up to `limit`, differences up to `report.diff_max_hunks` hunks and `report.diff_max_lines` lines, `bulk`, `cwd` and `command` of a run | `timing`, the line `targets`, the tests of a test run that passed |
| `detailed` | everything of `normal`, all differences, the line `targets`, every test of a test run, `timing` | none |

The number of changes left out is written as a line `… N more changes`; the
header of the differences gives the total number of hunks. A diff mode other
than `unified` removes the differences; the numbers of added and removed lines
stay in the changes. When the call names neither `diff` nor `diff_context`, the
text at the level `normal` shortens the differences: one line of context, at
most 40 lines in all, and none for `undo` and `redo`; `diff: unified` gives them
in full.

In the format `text` at the levels `quiet` and `normal`, a table of records shows the short view of its record type (for
example `pid name user cpu memory` of `process`). A line under the table names
the fields it left out and the way to show them:

```text
+2 fields hidden: threads, command (select)
```

`select threads command` or the call option `fields` shows the named fields,
and `verbosity: verbose` (the same as `detailed`) shows every field. The
format `json` always has every field. The fields `etag`, `start`, `end`,
`encoding`, `line_ending`, `file_id`, `regex_engine`, `groups` and `others`
serve later calls and programs; the line does not name them.

## Limits

- Changes beyond `limit` are counted, not listed. `targets.listed` is set to
  the number of listed changes.
- Rows of a reading program beyond `limit` are counted, not listed. The cursor
  of the next page is `next_cursor`, set by the engine. The field
  `continuation` (`id`, `unit`, `shown`, `remaining`, `cut_lines`) names the
  kept remainder and the first line of the text ends with `more: next`; the
  command `next` reads the next part from it.
- Differences are limited as given under Verbosity.

## First line

Every text result (`text`, `markdown` and `compact`) opens with one line: a
verdict, the command, the effect in short and, when there is something to do,
the next step as a ready program or a call option. The parts are separated by
` · `.

| Verdict | Meaning |
|---|---|
| `OK` | the program finished; nothing waits for the caller |
| `ERROR` | the answer carries an error that asks for no decision, a run did not end with the exit code 0, a test run failed or did not run, an analysis did not pass, a project check failed or a review holds a finding of the severity `error` |
| `DECISION` | a plan (`preview: true`), a refusal that waits for an approval (`E_CONFIRM`, `E_APPROVAL_REQUIRED`, `E_LIMIT` with `approval_required`), a choice among candidates (`E_AMBIGUOUS`) or a repository with conflicts to resolve |

The three words are never translated. The JSON report has the same word in
the field `verdict`. The line also carries what the blocks `notable` and
`irreversible` and the counts of the effect state, so that none of them has to
be searched for in the text:

```text
OK replace · 2 repl · 1 file · undo 19775
OK remove · nothing matched
OK git.push · irreversible: remote_ref_updated
OK remove · 18 402 files · 3.4gib freed · warn: mass_delete · undo 19
DECISION erase · E_CONFIRM · 30 000 files · confirm: "<token>"
DECISION git.push · E_APPROVAL_REQUIRED · critical command `git.push` · next: approve: true
DECISION replace · 7 repl · 3 files · next: preview: false
ERROR git.review · 2 errors · 1 warning
OK git.commit · 4a2da36 "feat: add files" · master · 2 files · lines +6 −0 · undo 5
ERROR write · E_EXISTS · `/home/user/a.txt` already exists: add `mode: overwrite` or `mode: append` · fix: write "/home/user/a.txt" "x" mode: overwrite
ERROR run · exit_code 101 · cargo: 40 errors, 40 warnings
ERROR test.run · 2 failed · 116 passed · 12.4s · run-7
```

`warn:` lists the codes of the notes of the severity `warning` and `alert`,
`irreversible:` the reasons of the block `irreversible`, `undo <op>` the
number of the operation; a result that cannot be undone (a stopped job, a
changed remote) has none. A reading program writes `matched` and `shown`, and
the call that reads on (`more: next`, written only when a continuation exists;
the cursor of a page is a field of the JSON report). A finished job
starts with `job <id>`; a list of findings writes its counts of errors and
warnings; an analysis that did not pass without an error names the checks that
did not end with `ok`.

The first line of an `ERROR` says the code, the place in the program, the
message and the way out of the error, so that the lines below it hold only the
other facts of the error and its causes and do not repeat the code or the
message. The first line of an approval or a confirmation says the code, the
amount, the reason and the call option that gives the decision, and nothing
follows it but a sample of the paths of an `erase` and the plan; the zone, the
limits and the other details of the refusal belong to the verbosity
`detailed`, as do the details of an error that repeat the fields of a run.

What decides the next step comes directly below the line: the facts of the
error, the first errors of a known tool, the tests of a test run that did not
pass (`path:line:column test: assertion`, or `path:line:column E0308 text` for
a build that failed, the other lines of the message below), then the records,
the changes and the output of a run. A table of jobs has the columns `id`,
`state`, `exit_code`, `elapsed` and `label`, a table of processes `pid`,
`name`, `user` and `memory`, a table of disks `mount`, `total`, `free` and
`type`, a table of findings `path`, `line`, `severity`, `rule` and `message`;
the other columns belong to `detailed` or to `fields`. The cells of `parse` and
`split` are columns. The facts about the call (`corrected`, `ran`,
`defaulted`, `notable`, `irreversible`, `result file`, `timing`) come last;
`cwd`, `command`, `decoded`, `pid` and the sizes of the streams belong to the
verbosity `detailed`. The tests that passed or were skipped are in the
counters of the line; verbosity `detailed`, or a page that lists only some of
the tests, shows them all.

The block `notable` does not repeat an entry that the first line says
completely: an entry without a path, a count and a detail whose code the line
names after `warn:`, and `nothing_matched` when the line says `nothing matched`.
At `normal` the note `detection_scope` is written only when the run changed
files that were observed.

## Paths relative to `base`

When the call gives `base`, the paths of the text format that lie under it
are written relative to it, the directory itself as `.`, and the line
`under <directory>` of a table whose paths share a directory is not written
when that directory lies under `base`. A path outside `base` stays absolute.
The JSON form keeps absolute paths.

## Verdict of a run

A run, and a finished job, whose record carries `diagnostics` (the errors of
a known tool) is written with the verdict first: the counters (`cargo: 40
errors, 40 warnings`, with `(12 distinct)` after the errors when the field
`distinct_errors` is given), up to 10 lines `file:line:col  code  message`, a
line `… N more errors` and the last 5 lines of the output with the file that holds
all of it. The output of a run is always written as the record holds it: a run
that exited with 0 and has the counters of a known tool holds the last 5 lines
of each stream, and the text writes them; a stream with lines left out has the
caption `stdout last N of M lines (full: <file>)`, and the file is named only
then; a job that still runs adds `next page: cursor <c>`, a run that ended
has no page after its end. The line `digest <text>` follows the output only when
lines are left out. `jobs "<id>"` of a finished job writes its output below
its first line and no table of its fields, which belong to `detailed`. A record without these fields is written
as before; `markdown` and `compact` write the same verdict.

At verbosity `quiet` the verdict is the first line alone, with `full: <file>`
for a run:

```text
OK run · exit_code 0 · cargo: 0 errors, 3 warnings · full: /spool/j2-stderr.txt
OK replace · 2 repl · 1 file · undo 19775
```

A run that did not succeed adds below its line the first 3 errors, or the last
5 lines of the output. At `quiet` an identical note is written once, at most 3
notes of one code are kept (the rest is one note `+N`) and the note
`exit_nonzero` is left out for a run. A failed `assert exit_code` on a run
carries the same evidence in `details.exec`, and `E_ROLLED_BACK` passes it in
`cause`.

## Character budget

`budget_chars: N` limits the whole rendered text. A longer text is cut after
the last line that fits and ends with a line
`[cut to N of M chars; full: <file>; more: next]`; without a file for the full
result the line advises to raise the budget. The format `json` is never cut.

## Field shortening

A text field longer than `max_chars` characters is cut at a character
boundary. The record that holds the field gets `truncated: true`. The rule
applies to the records `exec`, `job`, `test`, `analysis`, `git` and to the
header and rows of a reading program, including nested lists, maps and
records.

## Field selection

`fields` keeps only the named fields in each row of a reading program, in the
order of the option. Unknown names are ignored. The header record and the
other records of the report are not affected.

## Formats

### text

The first line (see First line), then one block per part of the report, in a
fixed order: the error, the block of a job, records, changes, differences,
bulk summary, the output of a run, the place of a run, corrections and `ran`,
`targets` (verbosity `detailed`), the records `test`, `analysis` (verbosity
`detailed`) and `git`, `notable`, `irreversible`, result file, timing. Counts
are grouped by a space every three digits. Sizes use binary units (`b`, `kib`,
`mib`, `gib`, `tib`).

```
OK replace · 7 repl · 3 files · lines +7 −7 · 41.2kib → 41.3kib · undo 18
  /srv/app/src/a.go    3 repl  1.1kib → 1.1kib    1a2b3c4d → 9f8e7d6c
diff (3 hunks)
  /srv/app/src/a.go:12
    - func oldName(x int) {
    + func newName(x int) {
notable
  ! many_per_file  /srv/app/src/c/d.go  2  many replacements in one file
```

A line of `notable` has the code, the target, the count and the detail of the
entry. An entry without a detail shows the standard message of its code.
At the verbosities `quiet` and `normal` every code is one line in every call:
the code, the first target, the count and the short effect (the first clause
of the detail, only the first case of a list of several cases, at most 100
characters, with the clause `next: …` kept whole). The further entries of the
same code and severity are counted on the line as `+N more`. When a line says
less than the full text, the block ends with the line
`full text: verbosity: verbose · help "<code>"`; verbosity `detailed` and the
format `json` keep every entry whole, and `help "<code>"` gives the full meaning
and the default severity of the code (for example `help "sandbox_conflict"`).

The block of corrections is the line `corrected: N`, one line per correction
(`C1 L01  1:1  remvoe → remove`) and the line `ran: <program>` with the
program that ran. Below verbosity `detailed` the corrections that changed only
the form of the program (quotes `L07` `L21` `L25`, separators
`L13` `L15` `L16`, letter case and naming style `L03` `L04`, white space
`L17`) are left out, and so is `ran` when there is no other correction, because
the program that ran means what was written. A correction of a path, of the name
of a command or of a parameter keeps its own line, and `ran` is written. A correction that resolves a relative path against the call
parameter `base` (rule `L23`) is what the caller asked for: at verbosity
`normal` its line is not written, and `ran` is not written when the program
has no other correction. The records and the targets of a change name
absolute paths in every case, and a tree is relative to the directory that the
caller named. The formats `compact` and `markdown` write one sentence for all
these paths, `paths resolved against base <directory>`, and leave `ran` out when
the program has no other correction; they show every other correction and `ran`.
Verbosity `detailed` and the format `json` show every correction and `ran`.

A changing program that does not give a parameter whose default decides the
effect gets the line `defaulted <name>=<value>` (`defaulted mode=auto` for
`write` without `mode`, `defaulted cwd=/srv/app` for `run` without `cwd`).
The catalog marks such parameters with `report_default`. The line is written
at verbosity `normal` and `detailed`, not at `quiet`, and never for a program
that only reads. The JSON report lists them in `defaulted` as objects with
`command`, `param` and `value`.

A reading program writes the first line `OK <kind> · matched N · shown N ·
more: next` when a continuation exists, and a table of the rows. The table of the records `operation` (`history`),
`match` (`search`) and `response` (`http.request`) has the essential columns
only; verbosity `detailed` or the option `fields` shows the others, and the
JSON form always holds all fields. The table of `content` (`read` of several
files) has the columns `path`, `text`, `lines` and `size`, the table of `line`
(`lines`) `path`, `no` and `text`, and the table of `item` (a document key)
`path`, `key`, `value`, `value_type` and `line`, under the same rule. One
record `content` with a text (`read` of one file) is written as the lines of
that text, without a table: a content that does not end with a line ending is
followed by the line `[no line ending at the end]`, a content of no characters
is the line `[empty]`, and the line `path  <path>` stands above the content
when the source of the program is not `read`. A path that all
rows share is written once above the table as `path  <path>`. Columns are
aligned up to 32 characters of width; a longer cell is written whole. One
record with more than eight fields to show, such as the result of `info` for
one file, is written as one line per field, `<name>  <value>`, so that the
first part of a shortened response holds values and not the row of names. A
result that is one text value, such as the answer of `help`, is written as
the lines of that text. A failed program writes below its first line the line
`error <code>` with the message and the facts of the error; the fix or the next
step that the first line gives is not repeated. A report with status `ok` and
an error (failure after the effect) writes the error block with the line
`effect applied` below the first line and the effect after it.

The line `result file <path>` appears when the result was written to a file.

The headings and labels of the formats `text`, `markdown` and `compact` are
keywords and stay English whatever the call parameter `language` is; `language`
changes the messages that the producer of the report puts into its data.

A control character in a line of a difference, such as the carriage return of
a file with CRLF line endings, is written as an escape sequence (`\r`) in the
formats `text` and `compact`; the tab stays as it is.

### json

The reduced report as one line of JSON that validates against
`nurt-report/1`. The order of fields is fixed. The response of a program of one
pipeline has no `rendered` member for this format, because the report is the
result. For a program of several pipelines, whose records are in `reports`,
`rendered.text` is the JSON document with `nurt`, `report` and `reports`; the
command line prints the document once.

### markdown

The first line of the format `text`, then pipe tables and fenced blocks for
differences and trees. The parts are the same as in the format `text`. The result file is written as
``result file `<path>` ``.

### compact

One record per line, without headings. The first line is the verdict line of
the format `text`; the second is `report kind=<kind> status=<status>` with `op`
and `ran` when present. The following lines start with the name of the part:
`correction`, `targets`,
`summary`, a change line, `diff <path>:<line> <text>`, `bulk`, `notable`,
`irreversible`, `error`, `next cursor=<cursor>`, `result file=<path>`,
`timing`. A value is written as `key=value`; a value that is empty or contains
a space, a quote or `=` is written as a JSON string.

A record `job` holds `id`, `state`, `exit_code`, `elapsed`, `label`, the reason of
an abnormal end and the output; `stdout_file` and `stderr_file` are written when
the record holds only a part of the stream. The line
`hidden fields=<count> more="verbosity: verbose"` counts the fields left out
(`command`, `cwd`, `pid`, `program`, the times, the counters and the files).
Verbosity `detailed`, `select` and the option `fields` show them. The format
`markdown` writes the same fields, with the output of a single job in a fenced
block below the table.

## Tree view

Rows of kind `entry` that all carry an integer `depth` are drawn as a tree in
the formats `text` and `markdown`. A row of depth 0 is a root. A row of depth
`d` is a child of the nearest preceding row of depth `d - 1`. The connectors
are `|-- `, `` `-- `` and `|   `. A directory is written with a trailing `/`,
a file with its size. A directory above a row that is not in the list, as
when `find` returns only the matches, is derived from the `path` of the row
and drawn at its depth; a value with a line break is written on one line with
the break as `\n`. Rows whose files are in an order that the tree would change,
as when `find` is followed by `sort size` over several directories, are written
as a table, so that the order of `sort` stays visible and `shown` counts only
the rows.

```
src/
|-- a.go  1.1kib
`-- b.go  8.0kib
```

The formats `json` and `compact` keep the flat list of rows with their
`depth`.

## Line breaks and control characters

A report is shown line by line, so a value that comes from outside the report
(a file name, a path, a cell of a record, a message) is written on one line in
the formats `text`, `markdown` and `compact`. A line feed is written as `\n`, a
carriage return as `\r`, a tab as `\t` and any other control character as a
Rust escape such as `\u{1}`. A backslash is not doubled, so a name with the two
characters `\n` and a name with a line feed look alike; the format `json` tells
them apart.

| Place | Rule |
|---|---|
| table cell of the format `text` | escaped as above |
| tree view | the label of a row is escaped; a directory derived from a `path` is escaped the same way |
| table cell of the format `markdown` | escaped as above, then `\|` for a pipe |
| inline code and list item of the format `markdown` | escaped as above; the code delimiter is longer than every run of backticks in the text |
| value of the format `compact` | a value with a space, a control character, a quote or `=` is written as a JSON string |
| path of a `diff` line of the format `compact` | escaped as above |

The text of a file shown by `read` is one value like any other: in a table it
is written on one line with `\n` for each line break, and the format `json`
keeps the lines. The format `text` writes the content of one file as its
lines, with the tab kept and every other control character escaped.

## Paths that are not valid Unicode

A path or a name with bytes that are not valid Unicode (on Linux, for example,
the byte `0xFF`) is shown in every format with the invalid bytes replaced by
U+FFFD. The format `json` adds the raw form next to the display form: a field
`raw_<field>` of type `bytes` (standard base64) that holds the native bytes of
the path, for example `raw_path` next to `path` in a `change`, a `hunk`, an
`entry`, a `match` and an entry of `notable` or `irreversible`, `raw_directory`
in the directories of a bulk summary and `raw_sample_head` and
`raw_sample_tail` in its sample. The raw field is absent when the path is
valid Unicode. The raw form is also what the commands read from the records
they receive, so `find ... |> remove` acts on the entry that `find` listed. The
trash keeps the raw form of every target, so `undo` restores the entry under
its name. In the formats `text`, `markdown` and `compact` a record shows the
raw field as the number of its bytes, `<N bytes>`.

## Response envelope

| Member | Type | Value |
|---|---|---|
| `nurt` | string | `nurt-response/1` |
| `report` | object | the report after reduction |
| `rendered` | object | `format` and `text` of the rendered report; for the format `json` present only for a program of several pipelines, with the document `{nurt, report, reports}` as its text |

`report.next_cursor` is the cursor of the next page.

## Errors

The error of a report is written with the fields `code`, `at`, `fix`, `help`,
`expected`, `actual`, `sample`, `candidates`, `next_steps` and `cause`. Every
code of the error enumeration produces a report that validates against
`nurt-report/1` and renders in all four formats.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
