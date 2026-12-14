---
command: iis.state
group: iis
summary: Start or stop an IIS site or application pool, or recycle a pool.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/iis.state.md -->
<!-- Responsibility:   Documents iis.state. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-04 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# iis.state

## Synopsis

```text
iis.state <action> <name> [name: value]...
```

## Description

`iis.state` starts or stops a site or an application pool of Internet Information Services, or recycles a pool, through `appcmd.exe` of IIS. It replaces `Start-Website`, `Stop-Website`, `Start-WebAppPool`, `Stop-WebAppPool` and `Restart-WebAppPool`.

The state of a site or a pool lives in the service and not in the configuration file, so the command reads the state first (`appcmd list`), plans the change and runs `appcmd start`, `stop` or `recycle`. A site or a pool that has the requested state is left alone: the report states `unchanged`. A site or a pool that does not exist ends with `E_NOT_FOUND`. Only a started pool is recycled, and only a pool: `kind: pool` is required for `recycle`.

The change is a change of the target `iis:site:<name>` or `iis:pool:<name>` from `started` to `stopped` or back. `undo` makes the opposite change. A recycle ends the worker processes of the pool and discards their memory, so it cannot be undone; the catalog marks the action `recycle` as irreversible and the preview names it.

The command runs only on Windows and ends with `E_OS_ONLY` elsewhere; the program is checked on every system.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `action` | `enum(start\|stop\|recycle)` | required | Start, stop or recycle. |
| `name` | `text` | required | Name of the site or the pool. |
| `kind` | `enum(site\|pool)` | `site` | A site or an application pool; only a pool is recycled. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `effect` |

## Effect

| Property | Value |
|---|---|
| Category | `change` |
| Effect | `external` |
| Reversibility | `reversible` |
| Implementation | `builtin` |
| Reversibility conditions | `undo` makes the opposite change: stop after start and start after stop. A recycle ends the worker processes of the pool and cannot be undone. |
| Operating systems | `windows` |
| External use | `system_program`: `appcmd`; The state is read and changed through appcmd.exe of IIS. |
| Action | Effect | Reversibility | Note |
|---|---|---|---|
| `recycle` | `external` | `irreversible` | Applies when action is recycle. |

| Action | Effect | Reversibility | Note |
|---|---|---|---|
| `recycle` | `external` | `irreversible` | Applies when action is recycle. |

## Examples

Stop a site for maintenance.

```nurt example
iis.state stop "shop"
```

Start it again.

```nurt example
iis.state start "shop"
```

Recycle an application pool.

```nurt example
iis.state recycle "ApiPool" kind: pool
```

Stop an application pool.

```nurt example
iis.state stop "ApiPool" kind: pool
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_OS_ONLY` | The system is not Windows. | Run the command on the host through `remote.run` or `remote.exec`. |
| `E_NOT_FOUND` | No site or pool has the name. | Check with `iis.list`. |
| `E_INVALID_VALUE` | A site is to be recycled, or the pool to recycle is not started. | Use `kind: pool`; start the pool first. |
| `E_PERMISSION` | The user may not manage IIS. | Run with `privilege: elevated`. |
| `E_EXTERNAL_MISSING` | `appcmd.exe` is not installed; the role Web-Server or its management tools are missing. | Install the management tools of IIS. |

## Related

`iis.list` with `state: true` shows the state, `iis.site` and `iis.pool` change the configuration.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
