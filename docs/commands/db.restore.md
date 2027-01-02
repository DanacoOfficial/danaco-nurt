---
command: db.restore
group: documents
summary: Put the rows of a copy that db.sql or db.restore kept back into their tables, only while the tables hold the rows that the change left.
since: 0.1.16
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/db.restore.md -->
<!-- Responsibility:   Documents db.restore. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-30 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# db.restore

## Synopsis

```text
db.restore <id>
```

## Description

`db.restore` is the inverse that `undo` runs for `db.sql`. It reads the copy `id` from the state directory (its manifest names the engine and the environment variable that gives the connection), locks the tables, reads their rows and compares the SHA-256 of the rows with the one that the change left. Only when every table holds exactly those rows does it empty the tables and fill them with the rows of the copy, in one transaction. When a table changed since, the call fails with `E_LOG_CONFLICT`, names the table and the numbers of rows, and overwrites nothing.

A restore keeps a copy of the rows that it replaces, so `undo` of it, or `redo`, puts the later rows back. With `preview` the transaction is rolled back and the result gives the number of rows and a sample.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `id` | `text` | required | Identifier of the copy, as it appears in the changes of the entry (db:<id>:<table>). |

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
| Reversibility conditions | The restore is a change with a copy of its own, so undo of it (or redo) puts the later rows back. When a table changed since the operation, the call fails with E_LOG_CONFLICT, names the table and the numbers of rows, and overwrites nothing. |
| External use | `system_program`: `psql`, `mysql`, `mariadb`; The client program of the server puts the rows back; the secret of the connection reaches it in its environment, never in its arguments. |

## Examples

Restore the tables of a copy.

```nurt example
db.restore "17f3a-9be2c41d7a0f3c55"
```

Show the rows that the restore would change.

```nurt example
db.restore "17f3a-9be2c41d7a0f3c55" preview: true
```

Count the records that the restore returns.

```nurt example
db.restore "17f3a-9be2c41d7a0f3c55" |> count
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_LOG_CONFLICT` | A table changed after the operation, or already holds the rows from before it. | Read the numbers of rows in the message; undo the later changes first. |
| `E_NOT_FOUND` | The copy is gone from the state directory, or the environment variable of the connection is not set. | Set the variable that the manifest names; a removed copy cannot be restored. |
| `E_SQL` | The server refused the restore. | Read the message; it holds no part of the connection. |
| `E_IO` | The copy is damaged. | Restore from a backup of the database. |

## Related

`db.sql` makes the copy, `undo` and `redo` run this command.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
