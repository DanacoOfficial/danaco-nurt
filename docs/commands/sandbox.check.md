---
command: sandbox.check
group: sandbox
summary: Report whether the host can run programs in a copy-on-write layer: the mode, the state of every check and the reasons that stop a layer, each with its fix.
since: 0.1.14
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/sandbox.check.md -->
<!-- Responsibility:   Documents sandbox.check.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->


# sandbox.check

## Synopsis

```text
sandbox.check
```

## Description

`sandbox.check` reads what the host offers to the copy-on-write layers of `run` and returns one record of the kind `map`. It reads the switches of the kernel in `/proc/sys`, the file systems in `/proc/filesystems`, the identity of the account and the programs `fuse-overlayfs`, `fusermount3` and `fusermount` in the search path; it mounts nothing and starts no process.

| Field | Meaning |
|---|---|
| `os` | operating system |
| `kernel` | release of the kernel; absent on a system other than Linux |
| `enabled` | value of `sandbox.enabled` |
| `available` | `true` when a layer can be built: the layers are turned on, a mode is possible and no reason stops it |
| `mode` | mode a layer would use: `rootless`, `identity` or `fuse`; `null` when no mode is possible |
| `userns` | user namespaces of an account without privileges: `ok`, `disabled` or `restricted` |
| `overlay` | overlay file system of the kernel: `ok` or `missing` |
| `overlay_in_userns` | overlay file system in a user namespace, from kernel 5.11: `ok` or `kernel_too_old` |
| `tmpfs_user_xattr` | attributes `user.*` on the memory file system, from kernel 6.6: `ok` or `kernel_too_old` |
| `seccomp_notify` | notifications of system calls to a supervisor: `ok` or `missing`; without them a layer runs without the record of programs and connections |
| `fuse_overlayfs` | the program `fuse-overlayfs`: `ok` or `missing` |
| `fusermount` | path of `fusermount3` or `fusermount`, when one is installed |
| `reasons` | codes of the reasons that stop a layer, in the order of the checks |
| `messages` | what the host lacks, one text per reason |
| `fix` | what removes each reason, one text per reason |

On a system other than Linux every check is `not_applicable` and the only reason is `os`. The binder refuses the command there with `E_OS_ONLY` before it runs.

The mode follows `sandbox.mode`. With `auto` the administrator uses `identity`; otherwise `rootless` when nothing stops it, otherwise `fuse` when `fuse-overlayfs` is installed. The codes of `reasons` are the values of `details.reason` with which `run` with `sandbox` ends in `E_UNSUPPORTED`:

| Reason | Meaning | Fix |
|---|---|---|
| `os` | the system is not Linux | run the program on Linux or in a Linux virtual machine |
| `disabled` | `sandbox.enabled` is `false`, the default until the layers are complete | set `sandbox.enabled = true` in the configuration of the user |
| `nested` | the call runs inside a layer (`NURT_SANDBOX` is set) | run the program in the layer that holds the call |
| `userns_disabled` | `kernel.unprivileged_userns_clone` is 0 or `user.max_user_namespaces` is 0 | set both switches, or run as the administrator |
| `apparmor_userns_restricted` | `kernel.apparmor_restrict_unprivileged_userns` is 1, the default of Ubuntu 24.04 and later | set the switch to 0, or run as the administrator |
| `overlay_missing` | the kernel has no overlay file system | load the module with `modprobe overlay` |
| `overlay_in_userns` | the kernel is older than 5.11 | update the kernel, install `fuse-overlayfs`, or run as the administrator |
| `tmpfs_xattr` | the kernel is older than 6.6 and the writes are kept in memory (`sandbox.store = "memory"`) | update the kernel, or set `sandbox.store = "disk"` |
| `identity_needs_administrator` | `sandbox.mode = "identity"` without the administrator | run with `privilege: elevated`, or set `sandbox.mode = "auto"` |
| `no_fuse` | `sandbox.mode = "fuse"` without `fuse-overlayfs` | install the package `fuse-overlayfs` |

## Parameters

`sandbox.check` has no parameters.

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `map` |

## Effect

| Property | Value |
|---|---|
| Category | `source` |
| Effect | `read` |
| Reversibility | `read` |
| Implementation | `builtin` |
| Operating systems | `linux` |

## Examples

Check whether the host can run programs in a layer:

```nurt example
sandbox.check
```

List what stops a layer and how to remove it:

```nurt example
sandbox.check |> select reasons fix
```

Show the state of the kernel features the rootless mode needs:

```nurt example
sandbox.check |> select mode userns overlay_in_userns tmpfs_user_xattr
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_OS_ONLY` | The system is not Linux. | Run the command on a Linux host through `remote.run`. |

A switch that cannot be read is not an error: the probe takes a missing switch of the kernel as allowed and a missing file as an absent feature.

## Related

`run`, `remote.run`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
