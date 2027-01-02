---
command: db.query
group: documents
summary: Run one SQL statement that only reads on a PostgreSQL, MariaDB or MySQL server, in a read-only transaction, and return its rows.
since: 0.1.16
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/db.query.md -->
<!-- Responsibility:   Documents db.query. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-30 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# db.query

## Synopsis

```text
db.query <engine> <query> url_env: <text>
```

## Description

`db.query` runs one statement that only reads (`SELECT`, `VALUES`, `SHOW`, `EXPLAIN` without `ANALYZE`, a `WITH` that changes no data) on a PostgreSQL, MariaDB or MySQL server and produces one `row` record per result row. The statement runs in a read-only transaction that is rolled back, so the server refuses a change even when the text hides one. The connection comes from the environment variable that `url_env` names; its value never reaches the log or the result. Every value of a row is text, or null.

A statement that changes data, several statements, a backslash outside a literal and the commands of the client program are refused before the server is reached.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `engine` | `enum(postgres\|mariadb\|mysql)` | required | Server family: postgres, or mariadb and mysql, which share one dialect for these commands. |
| `query` | `text` | required | One SQL statement that only reads. |
| `url_env` | `text` | required | Name of the environment variable that holds the URL of the database, such as postgresql://user:password@host:5432/database or mysql://user:password@host:3306/database. Only the name is recorded; the URL, the user and the password never reach the log or the result. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `row` |

## Effect

| Property | Value |
|---|---|
| Category | `source` |
| Effect | `read` |
| Reversibility | `read` |
| Implementation | `system_program` |
| Reversibility conditions | The statement runs in a read-only transaction that is rolled back; nothing is changed. The connection is read from an environment variable, so no address or password is part of the program. |
| External use | `system_program`: `psql`, `mysql`, `mariadb`; The client program of the server runs the statement; the secret of the connection reaches it in its environment, never in its arguments. |

## Examples

List the newest orders.

```nurt example
db.query postgres "SELECT id, total FROM orders ORDER BY id DESC LIMIT 5" url_env: "SHOP_DB"
```

Count the rows that a query returns.

```nurt example
db.query mariadb "SELECT id FROM customers WHERE active = 1" url_env: "SHOP_DB" |> count
```

Read the names of the tables.

```nurt example
db.query mysql "SHOW TABLES" url_env: "SHOP_DB"
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_SQL` | The statement changes data, the text holds several statements, a backslash or a client command, or the server refused it. | Use `db.sql` for a change; run one statement. |
| `E_NOT_FOUND` | The environment variable `url_env` is not set. | Set the variable to the URL of the database. |
| `E_INVALID_VALUE` | The variable does not hold a URL of the engine. | Write the URL as `postgresql://user:password@host/database` or `mysql://user:password@host/database`. |
| `E_EXTERNAL_MISSING` | The client program is not installed. | Install `psql`, `mysql` or `mariadb`. |

## Related

`db.sql` changes a database and can be undone, `sql` works on SQLite files.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
