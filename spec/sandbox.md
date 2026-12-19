<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           spec/sandbox.md -->
<!-- Responsibility:   Documents sandbox.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.13, 2026-12-19 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Copy-on-write layers of `run`

This document specifies the copy-on-write layers in which `run` executes a program (parameter `sandbox`), the probe of the host and the facts about Linux that the layers rely on. The Rust documentation of the crate `nurt-sandbox` is normative for signatures; this document is normative for the behaviour, the reasons of refusal and the requirements of the kernel.

## 1. Principles

1. Isolation of writes. A program in a layer writes into an upper layer over the real file systems. No write of the program reaches a real file; the real files change only when `sandbox.commit` moves the chosen changes through a mutation transaction of the trash, as one log entry that `undo` reverses.
2. No security boundary. A layer keeps a program from changing files by accident; it does not contain a hostile program. Sockets of system services are masked, but a kernel bug or an open interface of a service can still be reached. Untrusted code runs in a virtual machine.
3. Explicit refusal. When the host cannot build a layer, `run` with `sandbox` ends with `E_UNSUPPORTED` before the program starts, with the reason in `details.reason` and the fix in `fix`. A layer is never replaced by a run without a layer.
4. Linux only. The layers use user namespaces, mount namespaces and the overlay file system of Linux. On another system every command of the group `sandbox` ends with `E_OS_ONLY`.

## 2. Configuration

The section `[sandbox]` of the configuration holds the keys of the layers (see the specification of the configuration, section 7.17). `sandbox.enabled` is `false` until the layers are complete; with `false`, `run` with `sandbox` ends with `E_UNSUPPORTED` and the reason `disabled`. A project file cannot set `sandbox.*`.

## 3. Probe of the host

The probe reads the host without changing it and decides the mode of a layer. `sandbox.check` returns its result as one record of the kind `map`.

### 3.1 Readings

| Reading | Source | When it cannot be read |
|---|---|---|
| system | `std::env::consts::OS` | never |
| kernel release | `uname(2)`, field `release` | empty text; every kernel requirement is taken as met |
| administrator | effective user identifier 0 | never |
| `kernel.unprivileged_userns_clone` | `/proc/sys/kernel/unprivileged_userns_clone` | the switch is absent and allows the namespaces |
| `user.max_user_namespaces` | `/proc/sys/user/max_user_namespaces` | unknown, allows the namespaces |
| `kernel.apparmor_restrict_unprivileged_userns` | `/proc/sys/kernel/apparmor_restrict_unprivileged_userns` | the switch is absent and restricts nothing |
| overlay file system | line `overlay` of `/proc/filesystems` | missing |
| notifications of system calls | `user_notif` in `/proc/sys/kernel/seccomp/actions_avail` | missing |
| `fuse-overlayfs` | search path of the call | missing |
| `fusermount3`, `fusermount` | search path of the call | absent |
| call inside a layer | variable `NURT_SANDBOX` | never |

### 3.2 Checks

| Check | Values | Rule |
|---|---|---|
| `userns` | `ok`, `disabled`, `restricted` | `disabled` when `unprivileged_userns_clone` is 0 or `max_user_namespaces` is 0; otherwise `restricted` when `apparmor_restrict_unprivileged_userns` is not 0 |
| `overlay` | `ok`, `missing` | the kernel lists the file system `overlay` |
| `overlay_in_userns` | `ok`, `kernel_too_old` | kernel 5.11 or later |
| `tmpfs_user_xattr` | `ok`, `kernel_too_old` | kernel 6.6 or later |
| `seccomp_notify` | `ok`, `missing` | the action `user_notif` is available; a missing action does not stop a layer, it removes the record of programs and connections |
| `fuse_overlayfs` | `ok`, `missing` | the program is in the search path |

On a system other than Linux every check is `not_applicable`.

### 3.3 Mode

| `sandbox.mode` | Mode | Requirements |
|---|---|---|
| `auto` | `identity` for the administrator, otherwise `rootless` when its requirements hold, otherwise `fuse` when its requirements hold; without a possible mode the reasons of `rootless` | as below |
| `rootless` | `rootless` | `userns` `ok`, `overlay` `ok`, `overlay_in_userns` `ok`, `tmpfs_user_xattr` `ok` |
| `identity` | `identity` | the administrator, `overlay` `ok` |
| `fuse` | `fuse` | `userns` `ok`, `fuse_overlayfs` `ok` |

### 3.4 Reasons

The reasons are listed in this order: the system, the switch `sandbox.enabled`, a call inside a layer, and the reasons of the mode in the order of the checks. Each code is a value of `details.reason` of `E_UNSUPPORTED`.

| Reason | Condition | Fix |
|---|---|---|
| `os` | the system is not Linux | run the program on Linux or in a Linux virtual machine |
| `disabled` | `sandbox.enabled = false` | set `sandbox.enabled = true` in the configuration of the user |
| `nested` | `NURT_SANDBOX` is set | run the program in the layer that holds the call |
| `identity_needs_administrator` | `sandbox.mode = "identity"` without the administrator | run with `privilege: elevated`, or set `sandbox.mode = "auto"` |
| `userns_disabled` | `userns` is `disabled` | set `kernel.unprivileged_userns_clone=1` and `user.max_user_namespaces` above 0, or run as the administrator |
| `apparmor_userns_restricted` | `userns` is `restricted` | set `kernel.apparmor_restrict_unprivileged_userns=0`, or run as the administrator |
| `no_fuse` | mode `fuse` without `fuse-overlayfs` | install the package `fuse-overlayfs` |
| `overlay_missing` | `overlay` is `missing` | load the module with `modprobe overlay` |
| `overlay_in_userns` | mode `rootless` and `overlay_in_userns` is `kernel_too_old` | update the kernel, install `fuse-overlayfs`, or run as the administrator |
| `tmpfs_xattr` | mode `rootless` and `tmpfs_user_xattr` is `kernel_too_old` | update the kernel, or set `sandbox.store = "disk"` |

## 4. Facts of Linux confirmed for the layers

The following facts were measured on kernel 7.0.0-38 by an account without privileges (user identifier 1001). The design of the layers depends on them; a change of any of them changes the design.

| Fact | Measurement | Consequence |
|---|---|---|
| The system calls of mounts are in `rustix` 1.1.6 | `unshare`, `unshare_unsafe`, `fsopen`, `fsconfig_create`, `fsmount`, `move_mount`, `open_tree`, `pivot_root` are present; `mount_setattr` is absent | `mount_setattr` is called through `libc::syscall` |
| The memory file system of a user namespace carries an upper layer | an overlay mount with `userxattr` over `tmpfs` succeeds; a write of a lower file sets `user.overlay.origin` in the upper layer, a directory created again after its removal gets `user.overlay.opaque` | the store of a layer is `tmpfs` by default (`sandbox.store = "memory"`) |
| A process outside the namespace reads the upper layer | a process of the same account outside the user namespace reads the upper layer through `/proc/<pid>/root` with the real owner (1001:974), the attribute `user.overlay.origin` and a removal mark as a character device 0/0 | the export of a layer runs outside the user namespace and sees the real owners |
| `pivot_root` after the view is built | `pivot_root . oldroot` in a child mount namespace over the overlay succeeds and the parent still sees the overlay | the parent builds the view and the child enters it |
| A write of a file of another account fails | a file `0666` of the administrator is seen in the layer as 65534:65534; a write ends with `EOVERFLOW` and the upper layer stays empty | the report names such a write with the note `partial_isolation` and the reason `foreign_owner`; the mode `identity` writes such files |
| The entry point of the helper has one thread | `main` of `nurt` reads only its arguments and variables before it dispatches | the helper is a separate process started by `exec` and recognised before anything else in `main` |

## 5. Errors

| Code | When |
|---|---|
| `E_UNSUPPORTED` | the host cannot build a layer; `details.reason` holds a reason of section 3.4 and `fix` its fix; the stage is `bind` for a reason known from the call and `plan` for a reason of the kernel |
| `E_OS_ONLY` | a command of the group `sandbox` on a system other than Linux |
| `E_SANDBOX_CORRUPT` | the store of a layer is damaged or was replaced: a manifest does not parse, an entry is missing or the owner of the store changed; the layer is kept for inspection and nothing is committed |
| `E_NOT_FOUND` | a layer named by a call does not exist; `problem = "sandbox"` |
| `E_IN_USE` | a layer named by a call is running or being exported |

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
