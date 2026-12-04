---
command: iis.pool
group: iis
summary: Create or remove an IIS application pool in applicationHost.config.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/iis.pool.md -->
<!-- Responsibility:   Documents iis.pool. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.7, 2026-12-04 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# iis.pool

## Synopsis

```text
iis.pool <action> <name> [name: value]...
```

## Description

`iis.pool` creates or removes an application pool of Internet Information Services by editing `applicationHost.config`. It replaces `New-WebAppPool`, `New-IISAppPool` and `Remove-WebAppPool`.

`create` adds a pool with the runtime `runtime` (a version such as `v4.0`, or `none` for no managed code) and the pipeline `pipeline` (`integrated`, which IIS writes by omission, or `classic`). A pool with the name (case is ignored) ends with `E_EXISTS`.

`remove` deletes the pool. A pool that an application uses, or that the defaults of the sites name, is not removed: the command ends with `E_INVALID_VALUE` and names the applications.

The change is a change of the target `iis:pool:<name>`. The file goes through the journal and `undo` restores it. Without `config` the command needs Windows.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `action` | `enum(create\|remove)` | required | Create the pool or remove it. |
| `name` | `text` | required | Name of the pool. |
| `runtime` | `text` | `"v4.0"` | Version of the .NET runtime such as v4.0, or none for no managed code. |
| `pipeline` | `enum(integrated\|classic)` | `integrated` | Mode of the request pipeline. |
| `config` | `text` | none | Absolute path of the configuration file; C:/Windows/System32/inetsrv/config/applicationHost.config when omitted, which needs Windows. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `effect` |

## Effect

| Property | Value |
|---|---|
| Category | `change` |
| Effect | `local` |
| Reversibility | `reversible_if_preserved` |
| Implementation | `builtin` |
| Reversibility conditions | `undo` restores the configuration file from the journal. A pool that an application or the defaults of the sites use is not removed. |

## Examples

Create a pool for an application without managed code.

```nurt example
iis.pool create "ApiPool" runtime: "none"
```

Create a pool with the classic pipeline.

```nurt example
iis.pool create "Legacy" runtime: "v2.0" pipeline: classic
```

Remove a pool.

```nurt example
iis.pool remove "Legacy"
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_OS_ONLY` | No `config` is given and the system is not Windows. | Name the file with `config` or run the command on the host. |
| `E_EXISTS` | A pool has the name. | Choose another name. |
| `E_NOT_FOUND` | The pool or the file does not exist. | Check with `iis.list kind: pool`. |
| `E_INVALID_VALUE` | The name or the runtime is not valid, or the pool is in use. | Read the message; change the applications first. |
| `E_PERMISSION` | The user may not write the file. | Run with `privilege: elevated`. |

## Related

`iis.list kind: pool` lists pools, `iis.app` assigns a pool to an application, `iis.state` recycles a pool.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
