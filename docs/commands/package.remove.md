---
command: package.remove
group: package
summary: Remove installed packages.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/package.remove.md -->
<!-- Responsibility:   Documents package.remove. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-11-28 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# package.remove

## Synopsis

```text
package.remove <names>... [name: value]...
```

## Description

`package.remove` removes the named packages through the program of the package manager. The mark [P] in the catalog identifies this use of an external program. The program is started without a shell, with the arguments as a list, and with the variables of `run.env_defaults` followed by the variables of the manager that keep it non-interactive. No program is started during a preview.

Configuration files are handled by the default behaviour of the manager. Dependencies that are no longer needed stay installed.

The command needs the privilege of the manager. apt, dnf, pacman and zypper need the superuser and fail with `E_PRIVILEGE` otherwise; with `privilege: elevated` the call runs through an elevation backend (`sudo`, `doas`, `run0`, or in the same process when Nurt is the administrator), and the command itself never writes `sudo`. Homebrew refuses to run as the superuser and fails with `E_PRIVILEGE` in that case. When the lock of the package database is held, the command fails with `E_IN_USE` and lists the holding processes.

A non-zero exit code of the manager ends the command with `E_STAGE_FAILED` and the end of its error output. The effect is reported as executed in that case, because the manager may have changed packages before it failed.

**Privilege.** apt, dnf, pacman and zypper need the administrator; write `privilege: elevated` on the stage.

```nurt
package.remove ["jq"] privilege: elevated
```

`undo` of the entry installs the recorded version again, when the repository still offers it.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `names` | `list<text>` | required | Packages to remove. |
| `manager` | `enum(auto\|apt\|dnf\|pacman\|zypper\|brew\|winget\|choco\|scoop)` | `auto` | Package manager; auto selects the manager of the system. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `effect` |

The record of each package has `target` `package:<name>`, `action`, `before` (installed version, absent when the package was not installed) and `after` (version read from the package database after the run).

## Effect

| Property | Value |
|---|---|
| Category | `change` |
| Effect | `external` |
| Reversibility | `reversible_if_preserved` |
| Implementation | `package_manager` |
| Reversibility conditions | Undo runs the inverse operation: package.install of the recorded version; a version that the repository no longer offers stays irreversible. |

## Examples

Remove one package.

```nurt example
package.remove "nano"
```

Remove several packages with Homebrew.

```nurt example
package.remove "wget" "tree" manager: brew
```

Remove two packages in one call.

```nurt example
package.remove "vim" "nano"
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_EXTERNAL_MISSING` | The program of the manager is not installed. | Install the manager or pass another `manager`. |
| `E_PRIVILEGE` | The user lacks the privilege of the manager, or the manager refuses the superuser. | Run as root, or as a regular user for Homebrew. |
| `E_IN_USE` | The package database is locked by another process. | Wait for the listed processes to finish. |
| `E_UNSUPPORTED` | The manager cannot apply the request, for example a chosen version with pacman. | Omit the parameter. |
| `E_STAGE_FAILED` | The manager exited with an error. | Read the end of the error output in the message. |

## Related

`package.list`, `package.search`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
