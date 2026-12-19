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

## 5. Plan of the mounts

The plan of the mounts of a layer is a pure function of the mount table of the host (`/proc/self/mountinfo`) and of the settings of the layer; it is saved as `plan.json` in the directory of the layer. The steps go from a parent to its children; a mount covered by a later mount on the same mount point, and every mount below it, is left out.

| Class | File systems | Step |
|---|---|---|
| `overlay` | `ext2`, `ext3`, `ext4`, `xfs`, `btrfs`, `f2fs`, `jfs`, `tmpfs`, `ramfs`, `zfs`, `squashfs`, `erofs`, `iso9660`, `overlay`, `nfs`, `nfs4`, `vfat`, `exfat`, `ntfs3`, `bcachefs` | `overlay_at`: an overlay with the mount as its lower layer; a second mount of the same device whose root lies inside the root of the first becomes `bind_alias`, a view of the overlay of the first |
| `pseudo` | `proc`, `sysfs`, `cgroup`, `cgroup2`, `devtmpfs`, `devpts`, `mqueue` and the other kernel file systems | `kernel`: a fresh `/proc` and `/dev`, a read-only `/sys`, an empty read-only directory for the other mount points; the mounts below them are left out |
| `unsupported` | `fuse.*`, `fuseblk`, `cifs`, `smb3`, `9p`, `virtiofs`, `ecryptfs`, `ceph`, `glusterfs`, `lustre` and every unknown type | by `sandbox.unsupported_fs`: `bind_readonly` (`readonly`, the default; note `fs_readonly:<path>`), `passthrough` (`passthrough`; note `fs_passthrough:<path>`) or the refusal `E_UNSUPPORTED` with the reason `unsupported_fs` (`fail`) |

The paths of `sandbox.mask` that exist become `hide` steps at the end of the plan: a directory is covered by an empty read-only `tmpfs`, a file or a socket by `/dev/null`. A mount of the host that is read-only keeps its overlay with the note `lower_readonly:<path>`. A path that is not valid UTF-8 is written in `plan.json` as `b64:` and its bytes in base64.

## 6. Store of the layers

The layers are kept in the state directory of the account, in `<state>/sandbox/`, with the mode `0700`; every file of the store has the mode `0600`.

| Path | Content |
|---|---|
| `sequence`, `sequence.lock` | the last number of a layer and the lock of the numbering; a number is never given twice, also after a removal |
| `sb<N>/layer.json` | the record of the layer in the format `nurt-sandbox/1`, no larger than 4 MiB |
| `sb<N>/layer.lock` | the lock that the process running or exporting the layer holds |
| `sb<N>/plan.json` | the plan of the mounts (section 5) |

A layer is created in `sb<N>.partial/` and renamed when its record is complete; a record is replaced through a temporary file and a rename. The program of a layer could reach its store, so every value read from it is checked: a record that does not parse, has another format or names another layer ends with `E_SANDBOX_CORRUPT`.

| State | Meaning | Next states |
|---|---|---|
| `creating` | the store of the layer is being prepared | `running`, `failed`, `discarded` |
| `running` | the program runs in the layer | `exporting`, `failed`, `lost` |
| `exporting` | the changes of the layer are being exported | `pending`, `failed`, `lost` |
| `pending` | the changes wait for a commit or a discard | `running`, `partial`, `committed`, `discarded` |
| `partial` | a part of the changes is committed | `partial`, `committed`, `discarded` |
| `committed` | every change is committed | none |
| `discarded` | the layer was discarded | none |
| `failed` | the layer could not run or export | `discarded` |
| `lost` | the process that held the layer ended while it ran or exported | `discarded` |

A layer in the state `creating`, `running` or `exporting` whose lock no process holds is reported as `lost`.

The retention removes layers that no process holds, in this order: `committed`, `discarded`, `failed` and `lost` layers whose last run ended longer than `sandbox.retention` ago; `pending` and `partial` layers created longer than `sandbox.pending_max_age` ago; then the oldest ended layers while the store holds more than `sandbox.max_layers` layers or more than `sandbox.store_max_size` bytes. A damaged layer stays for `sandbox.discard`. The retention runs before every `sandbox.list`. Before the removal of a layer the rights `u+rwx` are given to every directory of the layer, because the work directory of an overlay has the mode `0000`.

## 7. Commands of the layers

| Command | Result |
|---|---|
| `sandbox.list` | one record `sandbox` per layer of the session in the order of the numbers; `state` selects one state, `all_sessions` adds the layers of the other sessions, `limit` keeps the last layers; a damaged layer is left out |
| `sandbox.show` | the record `sandbox` of one layer (`part: summary`), the steps of its plan of mounts as records `map` with the fields `layer`, `no`, `step` and the fields of the step (`part: mounts`), or both (`part: all`) |
| `sandbox.discard` | removes one layer, also a damaged one, or with `older_than` every layer of the account that no process holds and whose last run ended longer ago; one record `effect` per layer with the target `sandbox:sb<N>` and the counter `bytes`; the effect is irreversible with the reason `purged`, the files of the system are not changed |

The record `sandbox` lists the ready lines of the next steps in `next`: `sandbox.show sb<N>` and `sandbox.discard sb<N>` for a `pending` or `partial` layer, `sandbox.show sb<N> part: mounts` and `sandbox.discard sb<N>` for a `failed` or `lost` layer.

## 8. Errors

| Code | When |
|---|---|
| `E_UNSUPPORTED` | the host cannot build a layer; `details.reason` holds a reason of section 3.4 and `fix` its fix; the stage is `bind` for a reason known from the call and `plan` for a reason of the kernel |
| `E_OS_ONLY` | a command of the group `sandbox` on a system other than Linux |
| `E_SANDBOX_CORRUPT` | the store of a layer is damaged or was replaced: a manifest does not parse, an entry is missing or the owner of the store changed; the layer is kept for inspection and nothing is committed |
| `E_NOT_FOUND` | a layer named by a call does not exist; `problem = "sandbox"` |
| `E_IN_USE` | a layer named by a call is running or being exported |
| `E_INVALID_VALUE` | an identifier of a layer is not `sb` followed by a number without a leading zero |
| `E_CONFIG` | the engine has no state directory, so there is no store of the layers |
| `E_MISSING_PARAM` | `sandbox.discard` names neither a layer nor `older_than` |
| `E_PARAM_CONFLICT` | `sandbox.discard` names both a layer and `older_than` |

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
