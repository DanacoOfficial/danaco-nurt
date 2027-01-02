---
command: db.sql
group: documents
summary: Change a PostgreSQL, MariaDB or MySQL database with SQL statements in one transaction, keeping a copy of the rows of the tables that they change.
since: 0.1.16
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/db.sql.md -->
<!-- Responsibility:   Documents db.sql. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-30 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# db.sql

## Synopsis

```text
db.sql <engine> <query> url_env: <text>
```

## Description

`db.sql` runs the statements of `query` on a PostgreSQL, MariaDB or MySQL server through its client program (`psql`, `mysql` or `mariadb`). The connection is not part of the program: `url_env` names an environment variable that holds the URL, such as `postgresql://user:password@host:5432/database`. Only the name of the variable is recorded. The URL, the user and the password reach neither the log nor the result, and every part of the connection is removed from the text of an error.

The statements run in one transaction, which the call begins and ends itself; `BEGIN`, `COMMIT`, `ROLLBACK`, a backslash outside a literal and the commands of the client program are refused before anything runs.

Before the statements run, the engine reads all rows of every table that an `INSERT`, `UPDATE`, `DELETE`, `REPLACE` or, on PostgreSQL, `TRUNCATE` of one table changes, under a lock on the table, for which it waits at most `sql.lock_timeout` (15 seconds), and writes them to a copy in its state directory. A copy of the whole table is exact for every type of column and needs no key; the cost is its size, limited to `sql.copy_max` (256 MiB) for a table. After the statements it reads the rows again, which gives the number of rows changed and a sample, and records the SHA-256 of the rows before and after. `undo` runs `db.restore` of the copy.

With `preview` the statements run in a transaction that is rolled back: the result gives the number of rows and a sample of the rows that would change, and nothing is committed.

A change that no copy can give back needs the approval of the call. This holds for tables with triggers, tables that other tables reference with `ON DELETE CASCADE`, `SET NULL` or `SET DEFAULT`, views, MySQL tables that are not InnoDB, and every statement that is not one of those listed (definitions of objects, `COPY`, a `WITH` that changes data, a `TRUNCATE` of MySQL, which commits at once). Without the option `approve: true` (command line `--approve`) such a call ends with `E_APPROVAL_REQUIRED`, names every reason and runs no statement; with it the statements run and the entry of the log is marked irreversible. `scope.zones = false` turns the approval off. Sequences and auto-increment counters are not restored.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `engine` | `enum(postgres\|mariadb\|mysql)` | required | Server family: postgres, or mariadb and mysql, which share one dialect for these commands. |
| `query` | `text` | required | SQL statements; the call is one transaction, so BEGIN, COMMIT, ROLLBACK and the commands of the client program are refused. |
| `url_env` | `text` | required | Name of the environment variable that holds the URL of the database. Only the name is recorded; the URL, the user and the password never reach the log or the result. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `effect`, `row` |

## Effect

| Property | Value |
|---|---|
| Category | `change` |
| Effect | `external` |
| Reversibility | `reversible_if_preserved` |
| Implementation | `system_program` |
| Reversibility conditions | Before the statements run, the engine copies all rows of every table that an INSERT, UPDATE, DELETE, REPLACE or (PostgreSQL) TRUNCATE changes and records the fingerprints before and after. undo runs db.restore of the copy, and refuses, changing nothing, when a table changed since. With preview the statements run in a transaction that is rolled back, and the result gives the number of rows and a sample. Tables with triggers, tables that others reference with ON DELETE CASCADE, SET NULL or SET DEFAULT, views, MySQL tables that are not InnoDB and every statement that is not one of those four cannot be undone, so the call needs approve: true. Sequences and auto-increment counters are not restored. |
| External use | `system_program`: `psql`, `mysql`, `mariadb`; The client program of the server runs the statements; the secret of the connection reaches it in its environment, never in its arguments. |

## Examples

Raise the balance of one account; `undo` gives the rows back.

```nurt example
db.sql postgres "UPDATE accounts SET balance = balance + 10 WHERE id = 7" url_env: "SHOP_DB"
```

Count and sample the rows that a delete would remove, without committing.

```nurt example
db.sql mariadb "DELETE FROM sessions WHERE expires < NOW()" url_env: "SHOP_DB" preview: true
```

Fill a table from a statement of several parts.

```nurt example
db.sql mysql "INSERT INTO log (msg) VALUES ('a'); INSERT INTO log (msg) VALUES ('b')" url_env: "SHOP_DB"
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_SQL` | The server refused a statement or the connection, or the text holds `BEGIN`, `COMMIT`, a backslash or a client command, or no statement changes anything. | Correct the statement; the message holds no part of the connection. |
| `E_NOT_FOUND` | The environment variable `url_env` is not set. | Set the variable to the URL of the database. |
| `E_INVALID_VALUE` | The variable does not hold a URL of the engine. | Write the URL as `postgresql://user:password@host/database` or `mysql://user:password@host/database`. |
| `E_EXTERNAL_MISSING` | The client program (`psql`, `mysql` or `mariadb`) is not installed. | Install the client of the engine. |
| `E_APPROVAL_REQUIRED` | No copy covers the change, for example `DROP TABLE` or a table with triggers; nothing was run. | Make a backup of your own if you need the data, then repeat the call with `approve: true`. |
| `E_LIMIT` | A changed table holds more rows than `sql.copy_max` (256 MiB), the limit of a copy; nothing was changed. | Raise `sql.copy_max` when the computer has the memory for the copy, or change such a table with the client program of the server, after a backup of your own. |

## Related

`db.query` reads, `db.restore` puts the rows of a copy back, `sql` works on SQLite files, `undo` reverses a change.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
