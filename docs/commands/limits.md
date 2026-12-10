---
command: limits
group: system
summary: List the limits and the file mode creation mask that a program started by the console inherits.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/limits.md -->
<!-- Responsibility:   Reference of the `limits` command: list the limits and the file mode creation mask that a program started by the console inherits. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# limits

## Synopsis

```text
limits
```

## Description

Lists the limits of the console process, which a program started by `run`
inherits unless the call or the session sets other values: `ulimit -a` and
`umask` of a shell.

Every record has the fields `name`, `soft`, `hard` and `unit`. A limit that the
system does not set has the value `null` in `soft` and `hard`. The names are
the names of the parameters of `run` that set the limits:

| Name | Unit | Unix call | Parameter of `run` |
|---|---|---|---|
| `core_size` | bytes | `RLIMIT_CORE` | `core_dump: false` |
| `data_size` | bytes | `RLIMIT_DATA` | none |
| `max_file_size` | bytes | `RLIMIT_FSIZE` | `max_file_size` |
| `max_open_files` | files | `RLIMIT_NOFILE` | `max_open_files` |
| `max_stack` | bytes | `RLIMIT_STACK` | `max_stack` |
| `max_cpu` | seconds | `RLIMIT_CPU` | `max_cpu` |
| `max_processes` | processes | `RLIMIT_NPROC` | `max_processes` |
| `max_memory` | bytes | `RLIMIT_AS` | `max_memory` |

On Unix systems the last record is `umask`: `soft` is the mask in octal digits
as text, and `hard` is `null`. On Windows the records are the limits of the job
object that holds the console, when it is in one: `max_processes`,
`max_memory`, `process_memory` and `max_cpu`; Windows has no mask, because new
files take the default access control list of their directory, and the record
`umask` is absent. A console that is not in a job object lists nothing.

The values of the session (`session`) are not listed; they apply to the
programs of the session on top of what `limits` lists.

## Parameters

The command has no parameters.

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `any` |

## Effect

| Property | Value |
|---|---|
| Category | `source` |
| Effect | `read` |
| Reversibility | `read` |
| Implementation | `builtin` |

## Examples

List the limits and the mask.

```nurt example
limits
```

Read the limit of open files.

```nurt example
limits |> select name soft hard
```

Count the limits that are set.

```nurt example
limits |> count
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_TYPE` | The command is given input records. | Use `limits` as the first command of the program. |

## Related

`session`, `run`, `exec`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
