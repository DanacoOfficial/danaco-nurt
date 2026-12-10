---
command: unmount
group: administration
summary: Unmount a mount point.
since: 0.1.1
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/unmount.md -->
<!-- Responsibility:   Reference of the `unmount` command: unmount a mount point. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# unmount

## Synopsis

```text
unmount <target> [name: value]...
```

## Description

`unmount` unmounts a mount point with `umount2(2)` on Linux (the program `umount` when the call is not available, with the note `native_fallback`), with `umount` on macOS and with `mountvol /D` on Windows. The mount is read from `/proc/self/mountinfo` on Linux. The device, the type and the options are read first. With `persistent: true` on Linux the line of the mount point is removed from `/etc/fstab` through the trash.

Rights: the command accepts `privilege`; write `privilege: elevated` when the account that runs Nurt is not the administrator. A program that fails for lack of rights ends the command with `E_PERMISSION`, and `privilege: auto` repeats it once elevated. An elevated entry is undone by the same elevated process.

`undo` runs `mount` with the recorded device, type and options.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `target` | `text` | required | Mount point. |
| `persistent` | `bool` | `false` | Also remove the mount from /etc/fstab (Linux); the file is kept in the trash. |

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
| Reversibility conditions | Undo mounts the recorded device with its type and options. |
| External use | `system_program`: `umount`, `mountvol`; On Linux unmounts go through umount2(2), with umount as the fallback; macOS uses umount and Windows mountvol. |

## Examples

Unmount a directory.

```nurt example
unmount "/srv/data" privilege: elevated
```

Unmount and remove the line of `/etc/fstab`.

```nurt example
unmount "/srv/data" persistent: true privilege: elevated
```

Run the unmount with elevated rights; adding the call parameter `preview: true` shows the effect first.

```nurt example
unmount "/srv/data" privilege: elevated
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_NOT_FOUND` | Nothing is mounted at the mount point. | Check the mount point with `disks`. |
| `E_IN_USE` | A process uses the mount. | Stop the processes listed by `open_files`. |
| `E_PERMISSION` | The account lacks the rights of the administrator. | Add `privilege: elevated`. |
| `E_EXTERNAL_MISSING` | The system program of the command is not installed. | Install the program named in the message. |
| `E_STAGE_FAILED` | The system program ended with an error. | Read the end of the error output in the message. |

## Related

`mount`, `disks`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
