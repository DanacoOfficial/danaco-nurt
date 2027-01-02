---
command: sql
group: documents
summary: Run SQL statements on an SQLite database file; a statement that changes anything makes the call a change, and a change creates the database file when it does not exist.
since: 0.1.0
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/sql.md -->
<!-- Responsibility:   Reference of the `sql` command: run SQL statements on an SQLite database file; a statement that changes anything makes the call a change, and a change creates the database file when it does not exist. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# sql

## Synopsis

```text
sql <path> <query> [name: value]...
```

## Description

`sql` runs the SQL statements of `query` on the SQLite database file `path`
and produces one `row` record per result row. Statements run in order;
statements without result columns produce no records. When `query` holds
several statements, the field `table` of a row names the statement that gave
it, as `statement 3`; a single statement leaves the field out.

A call whose statements only read (`SELECT`, `VALUES`, `EXPLAIN`, a `WITH`
without `INSERT`, `UPDATE` or `DELETE`, a pragma that only reads) opens the
database read-only and sets the connection to `query_only`. A call with a
statement that changes anything opens the database for writing and is an
effect; no refusal asks for `write: true`. The statements that make a call a
change are every other statement, a pragma that sets a value or acts, and a
call of `load_extension`. A query that is not a literal text is a change.
`write: true` stays as an optional explicit form. `write: false` keeps the
call read-only: a statement that changes the database then fails with
`E_SQL` (`problem`: `write_required`), and the error carries the same call
without `write: false` as `fix`. Every statement of a read is prepared and
checked before the first row is produced.

A change records the database file and its `-wal`, `-shm` and `-journal`
files before the first statement runs. The statements run in one
`BEGIN IMMEDIATE` transaction. The transaction is committed when every
statement succeeds and rolled back when one fails; nothing is changed then.
After the commit the write-ahead log of every database is checkpointed into
its file with `TRUNCATE`, so the files hold the new state.

With `preview` the statements run on a private copy of the database in the
temporary directory (`VACUUM INTO`), never on the database itself, so nothing
is committed to it. The rows of every table are read from the copy before and
after the statements: the plan gives the number of rows changed in `rows_changed`
and, as `row` records marked `-` for a row that leaves and `+` for a row that
comes, a sample of up to five rows of each table. A text with `ATTACH`,
`VACUUM INTO` or `load_extension` is not rehearsed, because the copy cannot
stand for the files and the code that it would reach; the preview then lists
the files and the effects without rows. `undo` restores the files as they were
and refuses with `E_LOG_CONFLICT`, changing nothing, when the database changed
after the operation that it undoes.

| Statement | Rule |
|---|---|
| `BEGIN`, `COMMIT`, `END` | merged with the transaction of the call; they change nothing |
| `ROLLBACK` | rolls the call back and ends it with `E_ROLLED_BACK`; the database and the trash stay as before |
| `SAVEPOINT`, `RELEASE`, `ROLLBACK TO` | run inside the transaction |
| `ATTACH` | allowed; runs outside the transaction (the transaction is committed before it and opened again for the next change). The file is computed (a literal, a parameter or any expression, evaluated with a `SELECT` first), resolved like every path argument (a relative file needs `base` or `scope.base`, otherwise `E_PATH_RELATIVE`), and recorded before the statement; a `file:` URI is read to its path and `mode=memory` or `:memory:` needs no file. SQLite then receives the resolved name, so it opens the file that the trash preserved. A new file is kept in the trash as created and `undo` removes it. When the file cannot be told (a URI with a host, an expression that gives no text), the call is marked irreversible (`external_effect`) before the change |
| `DETACH` | allowed; runs in its place, after the transaction is committed |
| `VACUUM`, `VACUUM schema` | run outside the transaction automatically, after the other statements; the database file is kept in the trash first |
| `VACUUM INTO` | allowed; runs in its place after the earlier statements are committed, so the copy holds their result. The new file is resolved and recorded as created like the file of `ATTACH`, so `undo` removes it |
| pragmas that set a value or act | run outside the transaction, in their place, so `journal_mode`, `foreign_keys` and `temp_store_directory` work; `temp_store_directory` and `data_store_directory` are allowed and change the state of the whole Nurt process (SQLite keeps them in global variables); the call reports each as an effect that is not undone, and `undo` does not reset them |
| preview | the plan lists the effects of `load_extension` and of the two pragmas as irreversible entries (`external_effect`, "from the text of the statements"); the run reports what the authorizer saw |
| `load_extension` | allowed under any spelling (quoted or in another case); the report marks the call with `external_effect`, because the effects of the extension are unknown and cannot be undone |

A call that changes the database turns the defensive mode of SQLite off, as
the language allows `load_extension`; the schema stays untrusted. A call
with `write: false` keeps the defensive mode and refuses `ATTACH`, `DETACH`, the directory pragmas
(`problem`: `attach`, `pragma`) and `load_extension` (`problem`:
`extension`).

`path` must name an existing file. An empty file is an empty database, as in
SQLite. A file that does not start with the SQLite header, such as an
encrypted database, fails with `E_DOC_PARSE`.

Parameter values bind to the placeholders of the statements. `params` is
either a list or a map.

A list binds in statement order: each statement takes as many values as it
has parameters. Positional (`?`), numbered (`?2`) and named (`:id`, `@id`,
`$id`) placeholders take their value by their parameter index; a named
placeholder has the index of its first occurrence. The number of values must
equal the number of parameters of all statements.

A map binds named placeholders by name. A key is written with or without the
placeholder prefix, so `id` and `:id` both bind `:id`. Every named placeholder
needs an entry and every entry must be used by a placeholder. A positional
placeholder (`?`, `?2`) cannot be bound from a map. A violation fails with
`E_SQL` and the problem `parameter_name`.

| Value type | SQLite value |
|---|---|
| `null` | `NULL` |
| `bool` | `INTEGER` 0 or 1 |
| `int`, `size` (bytes), `duration` (milliseconds) | `INTEGER` |
| `number` | `REAL` |
| `text`, `path`, `glob`, `key`, `enum`, `decimal`, `date` | `TEXT` |
| `instant` | `TEXT` in ISO 8601 form |
| `bytes` | `BLOB` |

| SQLite value | Cell type |
|---|---|
| `INTEGER` | `int` |
| `REAL` | `number`; an infinity is the text `Inf` or `-Inf` |
| `TEXT` | `text`; text that is not UTF-8 is `bytes` |
| `BLOB` | `bytes` |
| `NULL` | `null` |

A read of a database in write-ahead log mode creates the files `-wal` and
`-shm` when they are missing and the directory is writable, as every SQLite
reader does; the database file itself is not changed.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `path` | `path` | required | SQLite database file. |
| `query` | `text` | required | SQL statements. |
| `params` | `list<any> \| map<any>` | `[]` | Values bound to the placeholders of the statements: a list for positional placeholders, a map from names to values for named placeholders. |
| `write` | `bool` | none | Optional: a statement that changes the database opens it for writing without it. write: false keeps the call read-only. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `row` |

Fields of `row`: one per result column, under the name of the column. The
metadata `path`, the database file, and `no`, the number of the row, are read by
the same names in `filter`, `select` and `sort`; a result column named `path` or
`no` takes precedence over them.

Rows are produced while the query runs. A pipeline that uses only the first
rows, or a cancelled execution, interrupts the running statement.

## Effect

| Property | Value |
|---|---|
| Category | `change` |
| Effect | `local` |
| Reversibility | `reversible_if_preserved` |
| Implementation | `builtin` |
| Reversibility conditions | A call that changes the database copies the database file and its journal files first, and undo restores them; the files of ATTACH and VACUUM INTO, and the database file that the call creates, are preserved or removed the same way. Without space for the copy, and for the effects of load_extension, the change is irreversible. |

| Action | Effect | Reversibility | Note |
|---|---|---|---|
| `write` | `local` | `reversible_if_preserved` | Applies when write is true, and without write when a statement changes anything. |

With a change the operation log preserves the database file and the
files `-wal`, `-shm` and `-journal` next to it before the first statement
runs. `undo` restores the database and these files to their previous bytes
and removes journal files created by the change. Without space for the copy
the change is made and reported as irreversible with `no_space_for_copy`.
The change record of the database file reports the number of rows inserted,
updated or deleted, triggers included, in `rows_changed`.

A lock held by another connection is awaited for `sql.busy_timeout` (5
seconds by default) and then fails with `E_IN_USE`.

## Examples

Create a table in an empty database file and return the inserted row:

```nurt example
sql "/home/user/app.db" "create table users(id integer primary key, name text); insert into users(name) values (?) returning id, name" params: ["ada"]
```

```json fs-before
{ "format": "nurt-fs-snapshot/1", "entries": [
  { "path": "/home/user/app.db", "type": "file", "content_utf8": "" }
] }
```

List the tables of a database:

```nurt example
sql "/home/user/app.db" "select name from sqlite_master where type = 'table' order by name"
```

```json fs-before
{ "format": "nurt-fs-snapshot/1", "entries": [
  { "path": "/home/user/app.db", "type": "file", "content_utf8": "" }
] }
```

Bind named parameters from a map:

```nurt example
sql "/home/user/app.db" "select :low as low, :high as high" params: {"low": 1, "high": 9}
```

```json fs-before
{ "format": "nurt-fs-snapshot/1", "entries": [
  { "path": "/home/user/app.db", "type": "file", "content_utf8": "" }
] }
```

Compute values from bound parameters with numbered placeholders:

```nurt example
sql "/home/user/app.db" "select ?2 - ?1 as span, upper(?3) as label" params: [5, 12, "week"]
```

```json fs-before
{ "format": "nurt-fs-snapshot/1", "entries": [
  { "path": "/home/user/app.db", "type": "file", "content_utf8": "" }
] }
```

A response that leaves records out carries `more: next` in its first line and the field
`continuation`; the command `next` returns the next part without running the
command again.

```text
OK sql · shown 50 of 5000 · more: next
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_SQL` | a statement cannot be prepared or executed, changes the database with `write: false`, is refused with `write: false` (`problem`: `attach`, `extension`, `pragma`), holds no statement (`problem`: `empty_query`), or `params` does not match the statements (`problem`: `parameter_count`, `parameter_name`, `parameter_type`, `parameter_range`); the problem `write_required` marks a statement that changes the database with `write: false`, `VACUUM INTO` included; `details` holds `statement` and `sqlite_code` | correct the statement, remove `write: false`, or pass one value per parameter or one entry per named placeholder |
| `E_ROLLED_BACK` | a statement `ROLLBACK` ended the call; `details.statement` holds its number; the message and `details.irreversible` name effects that were reported earlier and cannot be undone | remove the `ROLLBACK` statement to keep the changes |
| `E_MISSING_PARAM` | `path` or `query` is not given | pass both |
| `E_TYPE` | `path`, `query`, `params` or `write` has another type | pass `params` as a list or a map |
| `E_DOC_PARSE` | the file is not an SQLite database, is encrypted or damaged; `details.format` is `sqlite`, `details.sqlite_code` holds the SQLite code when SQLite reported it | pass an SQLite database file |
| `E_NOT_FOUND` | a read of a database file that does not exist, or the directory of the file that a change would create does not exist (`parent_missing`) | check the path, create the directory; an empty file is an empty database |
| `E_PATH_RELATIVE` | the file of `ATTACH` or `VACUUM INTO` is relative and the call has no `base` | give an absolute file or set `base` |
| `E_IN_USE` | another connection holds a lock longer than `sql.busy_timeout` | retry later or raise `sql.busy_timeout` |
| `E_IO` | the file cannot be read or written for another reason | see the message |
| `E_PERMISSION` | the file or its directory cannot be read or written | check the permissions |
| `E_NO_SPACE` | the volume is full during the change | free space and run the call again |
| `E_LIMIT` | the statements of a change return more rows than one execution may hold | return fewer rows from `RETURNING` or `SELECT` |
| `E_CANCELLED` | the execution was cancelled or its time limit passed; a change is rolled back | run the call again |
| `E_TIMEOUT` | the execution was cancelled or its time limit passed; a change is rolled back | run the call again |

## Related

`query` for JSON and other structured documents, `set` for values at key
paths, `undo` for reverting a change.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
