---
command: accounts.remove
group: administration
summary: Remove a user account.
since: 0.1.1
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/accounts.remove.md -->
<!-- Responsibility:   Documents accounts.remove. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-05 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# accounts.remove

## Synopsis

```text
accounts.remove <name> [name: value]...
```

## Description

`accounts.remove` removes an account with `userdel` on Linux, `sysadminctl` on macOS and `net user` on Windows. The home directory is not deleted by the system program: unless `keep_home` is true it is removed through the trash, so `undo` brings it back with its content. A home directory that belongs to another account, such as `/usr/sbin` of the system account `daemon`, stays and is named in a note. The account with identifier 0 is never removed. The report records the whole state of the account before the change.

Rights: the command accepts `privilege`; write `privilege: elevated` when the account that runs Nurt is not the administrator. A program that fails for lack of rights ends the command with `E_PERMISSION`, and `privilege: auto` repeats it once elevated. An elevated entry is undone by the same elevated process.

`undo` runs `accounts.create` with the recorded identifier, shell, home, groups and comment (`create_home: false`), then `accounts.modify` for a locked account; the trash restores the home directory.

On Linux the account comes back whole. Before `userdel` runs, the password hash with its dates, the primary group with its identifier and the ranges of `/etc/subuid` and `/etc/subgid` are written to `/var/lib/nurt/accounts/<name>-<uid>.json`, mode 600 in a directory with mode 700, both owned by the administrator. The log records only `kept: true`, never the hash. `undo` then adds `restore: true` to `accounts.create`, which gives the hash to the system programs through their standard input and removes the file. When the file cannot be read, the account comes back without a password and the result carries the note `semantic_fallback`. On macOS and Windows the password cannot be kept; the result lists it as irreversible.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `name` | `text` | required | Account name. |
| `keep_home` | `bool` | `false` | Keep the home directory; otherwise it is removed through the trash. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `effect` |

## Effect

| Property | Value |
|---|---|
| Category | `change` |
| Effect | `external` |
| Reversibility | `reversible_if_preserved` |
| Implementation | `system_program` |
| Reversibility conditions | Undo creates the account again with its identifier, shell, groups and comment; the home directory comes back from the trash. |
| External use | `system_program`: `userdel`, `sysadminctl`, `net`; Accounts are removed with userdel on Linux, sysadminctl on macOS and net user on Windows. |

## Examples

Remove an account and its home directory.

```nurt example
accounts.remove "olduser" privilege: elevated
```

Remove an account and keep the home directory.

```nurt example
accounts.remove "olduser" keep_home: true privilege: elevated
```

Run the removal with elevated rights; adding the call parameter `preview: true` shows the effect first.

```nurt example
accounts.remove "olduser" privilege: elevated
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_NOT_FOUND` | The account does not exist. | Check the name with `accounts`. |
| `E_INVALID_VALUE` | The account is the superuser. | The superuser cannot be removed. |
| `E_PERMISSION` | The account lacks the rights of the administrator. | Add `privilege: elevated`. |
| `E_EXTERNAL_MISSING` | The system program of the command is not installed. | Install the program named in the message. |
| `E_STAGE_FAILED` | The system program ended with an error. | Read the end of the error output in the message. |

## Related

`accounts.create`, `accounts.modify`, `accounts`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
