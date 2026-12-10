---
command: vm.create
group: hyperv
summary: Define a virtual machine or create a virtual hard disk.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/vm.create.md -->
<!-- Responsibility:   Documents vm.create. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-04 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# vm.create

## Synopsis

```text
vm.create <kind> [<name>] [name: value]...
```

## Description

`vm.create` defines a Hyper-V virtual machine or creates a virtual hard disk. It replaces `New-VM` and `New-VHD`.

`kind: machine` defines an empty machine of generation 1 or 2 with the startup memory `memory` and `processors` virtual processors. The machine has no disk and no network adapter; it stays off. The change is a change of the target `vm:<name>` from absent to `off`, and `undo` runs `vm.remove` on it. A machine with the name exists already ends the command with `E_EXISTS`. `memory` is a whole number of mebibytes of at least 32, such as `2gib` or `512mib`.

`kind: disk` creates the file `path` (`.vhd` or `.vhdx`, an absolute path; a slash is read as a backslash) of the maximum `size`, dynamically expanding unless `dynamic` is false. The change is a change of the target `vhd:<path>`, and `undo` removes the file. A file that exists already ends the command with `E_EXISTS`.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `kind` | `enum(machine\|disk)` | required | What to create. |
| `name` | `text` | none | Name of the new machine; required for a machine. |
| `generation` | `int` | `2` | Generation of the machine: 1 or 2. |
| `memory` | `size` | none | Startup memory of the machine in whole mebibytes; 1gib when omitted. |
| `processors` | `int` | `1` | Number of virtual processors. |
| `path` | `text` | none | Full path of the virtual hard disk, ending in .vhd or .vhdx; required for a disk. |
| `size` | `size` | none | Maximum size of the virtual hard disk; required for a disk. |
| `dynamic` | `bool` | `true` | Create a dynamically expanding disk; a fixed disk when false. |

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
| Reversibility conditions | `undo` removes the machine that was defined, or the file of the disk that was created. |
| Operating systems | `windows` |

## Examples

Define a machine of generation 2.

```nurt example
vm.create machine "web02" memory: 2gib processors: 2
```

Create a dynamically expanding disk of 40 GiB.

```nurt example
vm.create disk path: "D:/vm/web02.vhdx" size: 40gib
```

Create a fixed disk.

```nurt example
vm.create disk path: "D:/vm/data.vhdx" size: 100gib dynamic: false
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_OS_ONLY` | The system is not Windows. | Run the command on the host through `remote.run` or `remote.exec`. |
| `E_MISSING_PARAM` | `name` of a machine, or `path` or `size` of a disk, is missing. | Give the parameter. |
| `E_INVALID_VALUE` | The name, the generation, the memory, the processors or the path is not valid. | Read the message; the limits are listed there. |
| `E_EXISTS` | The machine or the file exists already. | Choose another name or path. |
| `E_STAGE_FAILED` | The provider or its job failed. | Read the meaning in the message. |
| `E_PERMISSION` | The user may not manage virtual machines. | Run elevated or join Hyper-V Administrators. |

## Related

`vm.modify` changes the memory and the processors, `vm.remove` destroys a machine, `vm.list kind: disk` lists the disks of a machine.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
