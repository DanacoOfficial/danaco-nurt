<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           spec/sandbox.md -->
<!-- Responsibility:   Documents sandbox.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Copy-on-write layers of `run`

This document specifies the copy-on-write layers in which `run` executes a program (parameter `sandbox`), the probe of the host and the facts about Linux that the layers rely on. The Rust documentation of the crate `nurt-sandbox` is normative for signatures; this document is normative for the behaviour, the reasons of refusal and the requirements of the kernel.

## 1. Principles

1. Isolation of writes. A program in a layer writes into an upper layer over the real file systems. No write of the program reaches a real file; the real files change only when `sandbox.commit` moves the chosen changes through a mutation transaction of the trash, as one log entry that `undo` reverses.
2. No security boundary. A layer keeps a program from changing files by accident; it does not contain a hostile program. Sockets of system services are masked, but a kernel bug or an open interface of a service can still be reached. Untrusted code runs in a virtual machine.
3. Explicit refusal. When the host cannot build a layer, `run` with `sandbox` ends with `E_UNSUPPORTED` before the program starts, with the reason in `details.reason` and the fix in `fix`. A layer is never replaced by a run without a layer.
4. Linux only. The layers use user namespaces, mount namespaces and the overlay file system of Linux. On another system every command of the group `sandbox` ends with `E_OS_ONLY`.

## 2. Configuration

The section `[sandbox]` of the configuration holds the keys of the layers (see the specification of the configuration, section 7.17). `sandbox.enabled` is `true` by default; with `false`, `run` with `sandbox` ends with `E_UNSUPPORTED` and the reason `disabled`. A project file cannot set `sandbox.*`.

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
| `seccomp_notify` | `ok`, `missing` | the action `user_notif` is available; a missing action stops a layer whose filter reports calls (section 5.4) |
| `fuse_overlayfs` | `ok`, `missing` | the program is in the search path |

On a system other than Linux every check is `not_applicable`.

### 3.3 Mode

| `sandbox.mode` | Mode | Requirements |
|---|---|---|
| `auto` | `identity` for the administrator, otherwise `rootless` when its requirements hold (`fuse` when the working directory, or one above it, belongs to the account and to another group and `fuse-overlayfs` is installed), otherwise `fuse` when its requirements hold; without a possible mode the reasons of `rootless` | as below |
| `rootless` | `rootless` | `userns` `ok`, `overlay` `ok`, `overlay_in_userns` `ok`, and `tmpfs_user_xattr` `ok` with `sandbox.store = "memory"` |
| `identity` | `identity` | the administrator, `overlay` `ok` |
| `fuse` | `fuse`, recorded in a layer as `rootless_fuse` | `userns` `ok`, `fuse_overlayfs` `ok` |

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
| `tmpfs_xattr` | mode `rootless`, `sandbox.store = "memory"` and `tmpfs_user_xattr` is `kernel_too_old` | update the kernel, or set `sandbox.store = "disk"` |
| `seccomp_missing` | `seccomp_notify` is `missing`, and `sandbox.observe` is `all`, or `network` with `sandbox.net` other than `allow` | set `sandbox.observe = "none"`, or update the kernel to 5.5 or later |

## 4. Facts of Linux confirmed for the layers

The following facts were measured on kernel 7.0.0-38 by an account without privileges (user identifier 1001). The design of the layers depends on them; a change of any of them changes the design.

| Fact | Measurement | Consequence |
|---|---|---|
| The system calls of mounts are in `rustix` 1.1.6 | `unshare`, `unshare_unsafe`, `fsopen`, `fsconfig_create`, `fsmount`, `move_mount`, `open_tree`, `pivot_root` are present; `mount_setattr` is absent | `mount_setattr` is called through `libc::syscall` |
| The memory file system of a user namespace carries an upper layer | an overlay mount with `userxattr` over `tmpfs` succeeds; a write of a lower file sets `user.overlay.origin` in the upper layer, a directory created again after its removal gets `user.overlay.opaque` | the store of a layer is `tmpfs` by default (`sandbox.store = "memory"`) |
| A process outside the namespace reads the upper layer | a process of the same account outside the user namespace reads the upper layer through `/proc/<pid>/root` with the real owner (1001:974), the attribute `user.overlay.origin` and a removal mark as a character device 0/0 | the export of a layer runs outside the user namespace and sees the real owners |
| `pivot_root` after the view is built | `pivot_root . oldroot` in a child mount namespace over the overlay succeeds and the parent still sees the overlay | the parent builds the view and the child enters it |
| A write of a file of another account fails | a file `0666` of the administrator is seen in the layer as 65534:65534; a write ends with `EOVERFLOW` and the upper layer stays empty | a layer of the mode `rootless` whose working directory, or one above it, belongs to the account and to another group gets the note `foreign_owner:<path>`, which the report shows as `partial_isolation`; the mode `fuse` writes in such a directory, and the mode `identity` writes files of every account |
| The entry point of the helper has one thread | `main` of `nurt` reads only its arguments and variables before it dispatches | the helper is a separate process started by `exec` and recognised before anything else in `main` |
| An overlay of a user namespace refuses a lower layer with locked mounts below it | `clone_private_mount` refuses a lower directory that holds a mount of the host (every mount of the host is locked in the namespace): `lowerdir=/`, `/var` and `/data` end with `EINVAL`, `lowerdir=/etc`, `/home` and `/tmp` succeed; a locked mount cannot be unmounted, and a bind of it without its children is refused | a mount with other mounts below it gets a skeleton with an overlay over every directory without mounts (section 5.1) |
| `redirect_dir=off` is refused with `userxattr` | the mount ends with `EINVAL`; `redirect_dir=nofollow` succeeds, and the rename of a lower directory ends with `EXDEV` | the overlays use `redirect_dir=nofollow` |

## 5. Plan of the mounts

The plan of the mounts of a layer is a pure function of the mount table of the host and of the settings of the layer; it is saved as `plan.json` in the directory of the layer. The steps go from a parent to its children and from an overlay to its views; a mount whose overlay would lie below itself, such as a subvolume at `/` whose whole file system is mounted below it, gets an overlay of its own. A mount covered by a later mount on the same mount point, and every mount below it, is left out.

| Class | File systems | Step |
|---|---|---|
| `overlay` | `ext2`, `ext3`, `ext4`, `xfs`, `btrfs`, `f2fs`, `jfs`, `tmpfs`, `ramfs`, `zfs`, `squashfs`, `erofs`, `iso9660`, `overlay`, `nfs`, `nfs4`, `vfat`, `exfat`, `ntfs3`, `bcachefs` | `overlay_at`: an overlay with the mount as its lower layer; a second mount of the same device whose root lies inside the root of the first becomes `bind_alias`, a view of the overlay of the first |
| `pseudo` | `proc`, `sysfs`, `cgroup`, `cgroup2`, `devtmpfs`, `devpts`, `mqueue` and the other kernel file systems | `kernel`: a fresh `/proc` and `/dev`, a read-only `/sys`, an empty read-only directory for the other mount points; the mounts below them are left out |
| `unsupported` | `fuse.*`, `fuseblk`, `cifs`, `smb3`, `9p`, `virtiofs`, `ecryptfs`, `ceph`, `glusterfs`, `lustre` and every unknown type | by `sandbox.unsupported_fs`: `bind_readonly` (`readonly`, the default; note `fs_readonly:<path>`), `passthrough` (`passthrough`; note `fs_passthrough:<path>`) or the refusal `E_UNSUPPORTED` with the reason `unsupported_fs` (`fail`) |

The mount table is read with the system calls `listmount` and `statmount` when the kernel gives every field of every mount: the identifiers of `/proc/self/mountinfo` (`mnt_id_old`, `mnt_parent_id_old`), the device, the root and the mount point, the attributes, the type with its subtype, the source and the options of the file system (`opt_array`, kernel 6.13 and later). The mounts come in the order of their unique identifiers, the order of their creation, so a later mount covers an earlier one on the same mount point as in the text of the kernel. Without a call or a field, the table is read from `/proc/self/mountinfo`; both ways give the same table.

The paths of `sandbox.mask` that exist become `hide` steps at the end of the plan: a directory is covered by an empty read-only `tmpfs`, a file or a socket by `/dev/null`. The same steps hide the state directory of the engine, the runtime directory of the account (`XDG_RUNTIME_DIR`) and the agent of SSH (`SSH_AUTH_SOCK`): its directory `ssh-…`, or the socket alone in another directory. Every path is taken without symbolic links, and a path that another mount of the same file system shows too is hidden there as well. A path that cannot be hidden ends the run before the program starts. A mount of the host that is read-only keeps its overlay with the note `lower_readonly:<path>`. A path that is not valid UTF-8 is written in `plan.json` as `b64:` and its bytes in base64.

### 5.1 View of a layer

The helper `nurt sandbox-init` builds the view in the memory file system of the layer, mounted on `<state>/sandbox/sb<N>/rt` with the size `sandbox_limit` (default `sandbox.max_size`). Every overlay has the options `userxattr`, `redirect_dir=nofollow`, `metacopy=off`, `index=off`, `xino=off` and `volatile`; its upper directories lie in `rt/store/upper/<k>` and its work directory in `rt/store/work/<n>`.

| Mount `overlay_at` of the host | In the view |
|---|---|
| no mount of the host lies below it | one overlay with the mount point as its lower layer |
| other mounts lie below it, such as `/` | a skeleton in `rt/skel/<k>`, bound over the mount point |
| its root is a file | the file of the host, bound read-only; note `file_readonly:<path>` |
| the account cannot reach it | left out, its mount point is shown with mode `0000`; note `mount_unreachable:<path>` |

| Entry of a mount with a skeleton | In the skeleton |
|---|---|
| a mount point of another mount | an empty directory or file, covered by the step of that mount |
| a directory that holds a mount point | a directory of the skeleton, built the same way |
| another directory | an overlay with the directory of the host as its lower layer and `rt/store/upper/<k>/<path>` as its upper layer |
| a link | the same link |
| a file, a socket, a device | the file of the host, bound read-only; a write ends with `EROFS`, a removal with `EBUSY` |

In the mode `rootless` a directory of the skeleton and the upper directory of an overlay belong to the account. A directory of the host that belongs to another account is shown without the write right of its account (mode `0755` shown as `0555`), so that the program cannot create entries where the host would refuse them; a directory that the account cannot read is shown with mode `0000`. In the mode `identity` such a directory takes the account, the group and the mode of the directory of the host (section 5.5). A program may create entries in a directory of a skeleton that it may write; they are exported like the entries of an overlay.

The view gets a fresh `/proc` of the process namespace of the layer (`proc_fallback` and the `/proc` of the host when the kernel refuses it), a `/sys` that is read-only with every mount below it, and a fresh `/dev` with the devices `null`, `zero`, `full`, `random`, `urandom` and `tty` of the host, its own `devpts` instance, `shm` and the links `fd`, `stdin`, `stdout`, `stderr` and `ptmx`. With `sandbox_net: block` the layer has its own network namespace with the interface `lo` up; with `log` and `allow` the program uses the network of the host, the layer gets the note `net:log` or `net:allow`, and the report marks the run irreversible with the reason `network`.

The programs of a byte pipe are children of one process that already has the identity, the filter of the system calls and the working directory of the layer; the bytes between them pass through pipes of the system. That process opens the files of `stdout`, `stderr` and `tee` in the view, so a redirection is a change of the layer, passes the signals of stopping to the programs and ends as the last program ended, or with `pipefail` as the last program that failed. The record of the run keeps the statuses in `pipe_status` and the bytes written to the files of `stdout` and `stderr` in `redirected_bytes`.

### 5.2 Export

When the program ends, the supervisor reads every upper directory and every directory of a skeleton through `/proc/<chamber>/root` and writes one line of `entries.jsonl` per changed entry: `k` (the mount), `path` (the path of the host), `action` (`create`, `modify`, `delete`, `attributes`), `kind` (`file`, `directory`, `link`, `special`), and as they apply `size`, `mode`, `link_target` and `content`, the copy of a written file in `files/m<k>/<path>` with mode `0600` (`files/raw/<n>` for a path that is not UTF-8). An entry of another kind than the path of the host has `replaces`, the kind of the host. An entry below a directory that takes the place of a symbolic link of the host has `below_link`, the path of the link, and the action `create`: the same path of the host leads through the link to another directory. An entry that changes or deletes a path of the host has `state`, the digest of the state that the program saw (`content:<hash>` for a file whose content the layer changes, `times:<hash>` for every other path); it is missing when the host changed the path during the run, and a run that continues the layer keeps the digest of the earlier list while the path still has that state. In the mode `identity` an entry also has `uid` and `gid`, the account and the group of the entry. A file copied up without a change of its content and mode is no change; in the mode `identity` a directory or a file of the same content with another account or group is an `attributes` entry. A removal mark (character device 0/0) is `delete`; a directory with `user.overlay.opaque = y`, which the program removed and created again, is compared with the directory of the host name by name at every depth: a file written again with the same content and mode is no change, and a name that was not written again is `delete`. The entries of a skeleton are compared with the list of the entries that it had when the program started (`rt/prepared.<k>`), so an entry that another process of the host creates or removes meanwhile is no change of the layer. Free space of the store below 64 KiB gives the note `sandbox_limit`. In the mode `rootless_fuse` the export also reads the marks of `fuse-overlayfs` (section 5.8).

### 5.3 Changes in the report

Every line of `entries.jsonl` is one `change` record with `store: layer`, built by `sandbox.changes` and by the report of the run. The record is a change of the layer, never of the system: it is not in the log, `undo` does not reach it, and it is not listed in `changes` of a report or in `@changed`.

| Entry | `action` | Flags |
|---|---|---|
| `create` | `create` | `directory`, `symlink`, or `special` and `not_committable`, by the kind |
| `modify` | `modify` | `symlink` for a link |
| `delete` | `delete` | `whiteout`; `directory` for a directory |
| `attributes` | `attributes` | `mode_only` |

The bits `04000` and `02000` of the mode of a file give the flags `setuid` and `setgid`. A file has `size_before` and `hash_before` (`sha256:`) of the path of the host now, and `size_after` and `hash_after` of the copy in `files/`. With a difference asked for, a file of at most `sandbox.diff_max_bytes` bytes whose two versions are text in an encoding that the detection names (UTF-8, UTF-16, windows-1250 and the others), without a null character, gets its hunks (3 lines of context, at most `report.diff_max_hunks`) and `added` and `removed`; a path that matches a pattern of `sandbox.diff_exclude` (`**` any sequence, `*` any sequence without `/`, `?` one character) gets `diff_omitted_secret`, a larger file `too_large_to_compare` and other content `binary`. Every entry is compared with the path of the host now: `conflict:exists` for a created path that exists, `conflict:missing` for a changed or deleted path that is gone, `conflict:type_changed` for a path of another kind than at the export, and `conflict:content_not_kept` for a file whose content could not be copied into the layer.

The report of `run … sandbox: true` has the field `sandbox`: the record `sandbox` of the layer with its first 20 changes in the field `changes`, followed in the text by the line `next` with the steps of the layer. The report adds the notes `sandbox_pending` (a pending layer with changes), `sandbox_limit` (the note `sandbox_limit` of the store, or the note `events_limit` of the events), `network_attempt` (attempts to connect to an address outside `127.0.0.0/8`, `::1`, `0.0.0.0` and `::`, with their number and the first five addresses with their verdicts), `partial_isolation` (the notes `mount_unreachable`, `alias_skipped:`, `readonly_skipped:`, `passthrough_skipped:`, `fs_readonly:`, `fs_passthrough:`, `proc_fallback`, `foreign_owner:`, `net:log` and `net:allow`) and `special_permission` (entries with `setuid`, `setgid` or `special`).

### 5.4 Filter of the system calls and events

The program installs a seccomp filter after `PR_SET_NO_NEW_PRIVS`, as the last step before `execve`; every process it starts inherits it. The filter is built for the architecture of the executable (`x86_64` or `aarch64`) and checks in this order:

| Step | Condition | Action |
|---|---|---|
| 1 | another architecture, or a call of the ABI `x32` | the process is killed |
| 2 | a call of the profile `sandbox.hardening` | `EPERM` |
| 3 | `clone3`, except with `relaxed` | `ENOSYS`, so that the C library uses `clone` |
| 4 | `clone` with a flag of a new namespace, except with `relaxed` | `EPERM` |
| 5 | with `strict`: `personality` other than 0 or the query `0xffffffff`, `memfd_create` with `MFD_EXEC` | `EPERM` |
| 6 | `execve`, `execveat`, when `sandbox.observe` is `all` | a notification to the supervisor |
| 7 | `connect`, and `sendto` with an address, when `sandbox.observe` is not `none` and the network is `block` or `log` | a notification to the supervisor |
| 8 | any other call | allowed |

| `sandbox.hardening` | Denied calls |
|---|---|
| `default` | `kexec_load`, `kexec_file_load`, `init_module`, `finit_module`, `delete_module`, `bpf`, `perf_event_open`, `userfaultfd`, `keyctl`, `add_key`, `request_key`, `open_by_handle_at`, `io_uring_setup`, `io_uring_enter`, `io_uring_register`, `swapon`, `swapoff`, `reboot`, `settimeofday`, `clock_settime`, `acct`, `quotactl`; `mount`, `umount2`, `pivot_root`, `move_mount`, `fsopen`, `fsconfig`, `fsmount`, `fspick`, `open_tree`, `mount_setattr`, `setns`, `unshare` |
| `strict` | `default` and `ptrace`, `process_vm_readv`, `process_vm_writev` |
| `relaxed` | `default` without the calls of mounts, `setns` and `unshare` |

The filter passes the descriptor of its notifications to the supervisor through a Unix socket. A notified call waits until the supervisor answers. The supervisor reads the arguments from `/proc/<pid>/mem`: the path and at most 64 arguments of at most 4096 bytes in all of a start, or at most 128 bytes of the address of a connection. It reads the parent, the process identifier inside the layer (`NSpid`) and the user from `/proc/<pid>/status`, the working directory from `/proc/<pid>/cwd`, and the type of the socket from a copy of its descriptor (`pidfd_getfd`, `SO_TYPE`). After a check that the call still waits (`SECCOMP_IOCTL_NOTIF_ID_VALID`), it records the call and answers:

| Call | Network | Verdict | Answer |
|---|---|---|---|
| `execve`, `execveat` | any | none | the call continues |
| `connect`, `sendto` to `127.0.0.0/8`, `::1`, `0.0.0.0` or `::` | `block` | `allowed` | the call continues in the network namespace of the layer |
| `connect`, `sendto` to another internet address | `block` | `blocked` | the call continues; the namespace has no route and the kernel refuses it |
| `connect`, `sendto` to a socket path | `block` | `blocked` | `EACCES` |
| `connect`, `sendto` to an abstract socket or another family | `block` | `allowed` | the call continues |
| `connect`, `sendto` | `log` | `observed` | the call continues |

The answer is not a guard: another thread of the program can change the address after the supervisor read it. The guards are the network namespace and the masks of the view. Not recorded: `sendmsg` and `sendmmsg` with an address, and the abstract sockets of the host with `log` and `allow`.

The arguments of a start are written without secrets: the value after `--password`, `--passwd`, `--pass`, `--token`, `--secret`, `--api-key`, `--apikey`, `--access-key`, `--secret-key` and `--private-key` (also in the form `--option=value`), the value after `-p` of `mysql`, `mysqldump`, `mariadb`, `mysqladmin` and `sshpass`, the password of `user:password` after `-u`, `--user`, `-U` and `--proxy-user` of `curl`, the value of a header `Authorization`, `Proxy-Authorization`, `Cookie`, `Set-Cookie` or one whose name holds a part named below, the value of `NAME=value` whose name holds `TOKEN`, `SECRET`, `PASSWORD`, `PASSWD` or `KEY`, and the password of an address `scheme://user:password@host` become `***`.

When the program ends, the supervisor writes `processes.jsonl`, one line per start in their order (`no`, `pid`, `ns_pid`, `ppid_no`, `argv`, `exe`, `cwd`, `uid`, `started_ms`, `depth`), and `network.jsonl`, one line per family, address, port, protocol and verdict (`no`, `pid`, `process_no`, `call`, `family`, `address`, `port`, `proto`, `verdict`, `errno`, `count`, `first_ms`, `last_ms`). At most `sandbox.max_events` lines are kept together; the events above the limit are only counted and the layer gets the note `events_limit`. The counters `processes` and `net_attempts` of the layer count every event.

### 5.5 Mode `identity`

The administrator (effective user identifier 0) builds the mode `identity` (section 3.3). The supervisor maps every identifier of the host on itself: `uid_map` and `gid_map` hold `0 0 4294967295`, and `setgroups` stays allowed. The program sees the real accounts and groups of the files; `chown`, the bits `04000` and `02000` and the creation of files of other accounts work inside the layer, and the rights of the administrator reach only the namespaces of the layer.

| `sandbox_identity` | Program in the mode `identity` |
|---|---|
| `root` | user and group 0 |
| `user` (the default) | the account and the group that own the state directory of the engine, with no other group; an elevated call keeps the state directory of the account, so the program runs as the account |

A layer of an elevated call has `elevated: true` and the backend of the call in `backend` of its record (`self`, `sudo`, `doas`, `run0`). The state directory stays the directory of the account, and the elevated process gives the files of the layer to the account when it ends.

| Comparison | Mode `rootless` | Mode `identity` |
|---|---|---|
| Map of the identifiers | one identifier, `setgroups` denied | every identifier on itself |
| Accounts of the files seen by the program | only the account; other files as 65534 | every account |
| A write in `/usr` or `/etc` | refused as without a layer | written in the layer |
| Accounts of the created directories of the view | the account | the account and the group of the host |
| Commit | the account that commits | the administrator, through the backend of the layer (section 7.2) |

### 5.6 Continuation of a layer

`run … sandbox: "sb<N>"` runs the program in the existing layer `sb<N>`, so that several steps (`./configure`, `make`, `make install`) build one layer. The layer must belong to the session of the call and wait for a commit (`pending`, `partial`); the mode and the elevated rights of the call must be those that created the layer, and a commit of the layer must not wait for its log entry.

The run takes the plan of the mounts of the layer (`plan.json`), its identity and, unless the call names them, its network (`sandbox_net`) and its limit (`sandbox_limit`); `sandbox_identity` other than the identity of the layer ends with `E_PARAM_CONFLICT`. The supervisor reads the state and the committed entries of the layer again under its lock, writes the state into `continued_from` of the record, moves `files/`, `commit.json` and `entries.jsonl` into `sb<N>/previous/`, and the first process of the layer writes every entry again into the view before the program starts: a removal is removed, a file gets the copy of its content, a link its target, and every entry its mode (in the mode `identity` first its account and group). An entry that a commit already moved into the system (`sandbox.commit` of a `partial` layer) is left out, because the system shows it. A special entry is left out with the note `replay_skipped:<path>`.

The export after the program compares the view with the system again: the newer state of an entry wins, and an entry created and then removed is no change. The run adds a record to `runs` of the layer, leaves the layer `pending` without `continued_from` and removes `previous/` with the earlier `commit.json` (the numbers of the committed entries named the earlier list). A run that fails before its export ends gives the layer its earlier list, its copies, its committed entries and its state back, with the note `continue_failed: <message>`. When the supervisor itself ends before that, `continued_from` stays in the record: the layer has that state again, and the next command on the layer or `sandbox.list` gives the rest back.

### 5.7 Store on the disk

With `sandbox.store = "disk"` the upper and work directories of the overlays lie on the disk, so a run may write more than the memory holds. The writes of a run lie in `<sandbox.store_dir>/sb<N>`, or in the directory `disk` of the layer when `sandbox.store_dir` is empty; the supervisor creates the directory with mode `0700` before the program starts and removes it when the export ended, so the layer keeps only `entries.jsonl` and `files/`. The memory file system on `rt/` stays and holds the skeletons; the directory of the writes is bound on `rt/store`.

The kernel refuses an overlay whose upper directory lies in its lower layer. The overlays therefore keep a path out of their lower layers: the outermost hidden directory of the plan that holds the directory of the writes (the state directory of the engine for the default place, `sandbox.store_dir` otherwise, both hidden in the view), or the directory of the writes itself. The mount that holds that path gets a skeleton (section 5.1) with an empty directory at the path, which the step `hide` covers. A path that lies at a mount point, under a `bind_alias`, under a mount without an overlay or under a kernel file system cannot be kept out, and `run` ends with `E_UNSUPPORTED` and the reason `store_dir` before a layer exists; so does a `sandbox.store_dir` with `,`, `:` or `\`. A relative `sandbox.store_dir` ends with `E_CONFIG`.

The mode `rootless` with the store on the disk does not need `tmpfs_user_xattr` (section 3.3). The limit `sandbox_limit` does not bound the writes on the disk while the program runs; when the directory of the writes holds the limit or more after the export, the layer gets the note `sandbox_limit`. A layer whose directory of the writes lies outside its own directory records it in `store_path` of its record, and the removal of the layer removes it too; a record whose `store_path` is not an absolute path ending in `sb<N>` ends with `E_SANDBOX_CORRUPT`.

### 5.8 Mode `rootless_fuse`

A host whose kernel does not mount the overlay file system in a user namespace builds layers with `fuse-overlayfs` (`sandbox.mode = "fuse"`, or `auto` when the mode `rootless` is not possible; section 3.3). The layer records the mode `rootless_fuse`. The first process of the layer starts `fuse-overlayfs -f -o lowerdir=…,upperdir=…,workdir=… <path>` for every overlay of the plan, in place of the overlay of the kernel, and waits up to 10 s until the file system of the program (FUSE, magic number `0x65735546`) is mounted there; a program that ends or a mount that does not appear leaves the mount out with the note `mount_unreachable:<path>` and the last message of the program, at `/` it stops the layer. The search path of the call names the program. The program runs under the identifier of the layer, which in the mode `rootless` is not 0 and would lose `CAP_SYS_ADMIN` at `exec`; the first process gives it this capability as an ambient capability, so that it mounts in the mount namespace of the layer, and `CAP_DAC_OVERRIDE`, so that it writes below the upper directories that are shown without the write right. Its messages go to `rt/fuse.log`.

The mode `rootless` maps one account and one group, and `fuse-overlayfs` gives the copy of a directory or a file its owner and group before the first change in it. The option `squash_to_gid=<group>` shows every entry with the group of the account and lets the copy keep the account and the group of the layer, so a program also changes a directory of another group. The option `noacl` keeps the kernel from reading an access control list that names an identifier outside the user namespace, which it refuses with `EINVAL`; the permission bits decide in the layer. A directory that refuses its group what it allows to others (`0705`) is therefore closed to the program. The copy of a directory loses the set-group-ID bit; the export takes the bit from the directory of the host. A change that the host refuses to the account fails at `sandbox.commit`. The mode `identity` maps every identifier and does not need the option.

The processes of `fuse-overlayfs` are children of the first process of the layer and serve the view as long as another process of the layer runs; then the first process ends them with `SIGTERM`. With `sandbox.kill_on_exit = true` they end with every other process when the program ends.

`fuse-overlayfs` marks a hidden entry with a character device 0/0 like the kernel when the kernel allows it, and otherwise with a file `.wh.<name>`; a directory that hides the directory of the host gets the attribute `user.fuseoverlayfs.opaque = y` or the file `.wh..wh..opq`. The export reads both forms: `.wh.<name>` is the entry `delete` of `<name>`, and the marked directory is compared with the directory of the host name by name (section 5.2).

## 6. Store of the layers

The layers are kept in the state directory of the account, in `<state>/sandbox/`, with the mode `0700`; every file of the store has the mode `0600`.

| Path | Content |
|---|---|
| `sequence`, `sequence.lock` | the last number of a layer and the lock of the numbering; a number is never given twice, also after a removal |
| `sb<N>/layer.json` | the record of the layer in the format `nurt-sandbox/1`, no larger than 4 MiB |
| `sb<N>/layer.lock` | the lock that the process running or exporting the layer holds |
| `sb<N>/plan.json` | the plan of the mounts (section 5) |
| `sb<N>/<pid>-<time>-spec.json` | the description of a run for the helper, mode `0600`; the helper removes it when it has read it |
| `sb<N>/rt/` | the mount point of the memory file system of a running layer; empty on the disk |
| `sb<N>/entries.jsonl`, `sb<N>/files/` | the changed entries and the copies of the written files (section 5.2) |
| `sb<N>/processes.jsonl`, `sb<N>/network.jsonl` | the started programs and the attempts to connect (section 5.4) |
| `sb<N>/commit.json` | the committed entries and the intent of the last commit (section 7.1) |
| `sb<N>/previous/` | the list, the copies and the committed entries of the earlier runs while a continuation runs (section 5.6) |
| `sb<N>/disk/` | the writes of a running layer with `sandbox.store = "disk"` and an empty `sandbox.store_dir` (section 5.7) |

A layer is created in `sb<N>.partial/` and renamed when its record is complete; a record is replaced through a temporary file and a rename. The program of a layer could reach its store, so every value read from it is checked: a record that does not parse, has another format or names another layer ends with `E_SANDBOX_CORRUPT`.

| State | Meaning | Next states |
|---|---|---|
| `creating` | the store of the layer is being prepared | `running`, `failed`, `discarded` |
| `running` | the program runs in the layer | `exporting`, `failed`, `lost`; a continued layer also its earlier state |
| `exporting` | the changes of the layer are being exported | `pending`, `discarded`, `failed`, `lost`; a continued layer also its earlier state |
| `pending` | the changes wait for a commit or a discard | `running`, `partial`, `committed`, `discarded` |
| `partial` | a part of the changes is committed | `running`, `pending`, `partial`, `committed`, `discarded` |
| `committed` | every change is committed | `pending`, `partial` after the commit is undone, `discarded` |
| `discarded` | the layer was discarded | none |
| `failed` | the layer could not run or export | `discarded` |
| `lost` | the process that held the layer ended while it ran or exported | `discarded` |

A layer in the state `creating`, `running` or `exporting` whose lock no process holds is reported as `lost`, or with the state in `continued_from` when a further run continued it.

The retention removes layers that no process holds, in this order: `committed`, `discarded`, `failed` and `lost` layers whose last run ended longer than `sandbox.retention` ago; `pending` and `partial` layers created longer than `sandbox.pending_max_age` ago; then the oldest ended layers while the store holds more than `sandbox.max_layers` layers or more than `sandbox.store_max_size` bytes. A damaged layer stays for `sandbox.discard`, and a layer that cannot be removed stays for the next call without keeping the others. The retention runs before every `sandbox.list`. Before the removal of a layer the rights `u+rwx` are given to every directory of the layer, because the work directory of an overlay has the mode `0000`.

## 7. Commands of the layers

| Command | Result |
|---|---|
| `sandbox.list` | one record `sandbox` per layer of the session in the order of the numbers; `state` selects one state, `all_sessions` adds the layers of the other sessions, `limit` keeps the last layers; a damaged layer is left out |
| `sandbox.show` | the record `sandbox` of one layer (`part: summary`), the steps of its plan of mounts as records `map` with the fields `layer`, `no`, `step` and the fields of the step (`part: mounts`), the started programs as records `sandbox_process` (`part: processes`), the attempts to connect as records `sandbox_net` (`part: network`), or all of them (`part: all`) |
| `sandbox.commit` | moves the chosen pending entries of a layer into the system through one transaction of the trash (section 7.1); one record `effect` with the target `sandbox:sb<N>`, the number of the log entry in `op`, the applied changes in `changes` and the counters `entries`, `already_applied`, `skipped` and `special` |
| `sandbox.discard` | removes one layer, also a damaged one, or with `older_than` every layer of the account that no process holds and whose last run ended longer ago; one record `effect` per layer with the target `sandbox:sb<N>` and the counter `bytes`; the effect is irreversible with the reason `purged`, the files of the system are not changed |

The record `sandbox` lists the ready lines of the next steps in `next`: `sandbox.changes sb<N> diff: true`, `sandbox.commit "sb<N>"`, `sandbox.show sb<N>` and `sandbox.discard "sb<N>"` for a `pending` or `partial` layer, `sandbox.show sb<N> part: mounts` and `sandbox.discard "sb<N>"` for a `failed` or `lost` layer. The commands that change something name the layer in quotes, because the correction of a word into a text at the target of a change needs a confirmation.

### 7.1 Commit

`sandbox.commit` takes the layer `id`; without it, the only `pending` or `partial` layer of the session (`E_NOT_FOUND` with `problem = "sandbox"` when there is none, `E_MISSING_PARAM` with the candidates in `details.candidates` and one fix per layer when there are several). A layer in another state is refused: `E_IN_USE` while it runs or exports, `E_NOT_FOUND` with `problem = "sandbox"` when it is `committed`, `discarded`, `failed` or `lost`.

Choice. Every pending entry is chosen when the call has no `paths`. A text of `paths` or `exclude` without `*`, `?` or `[` names its path and every path below it; with them it is a glob, and a glob without a leading `/` matches at any depth. An entry named by `exclude` stays pending. A directory that the layer creates and that is an ancestor of a chosen entry is committed with it and has the flag `implied`. A special file is never committed; a file with the bit `04000` or `02000` only with `allow_special: true`; both stay pending and are named in the note `special_permission`. A directory with these bits is an ordinary entry. Without the account and group of the mode `identity`, a changed file keeps its group, and a new file below a directory with the bit `02000` gets the group of that directory, when the account may give it.

Comparison. Every chosen entry is compared with the system as it is now. A path whose inode changed (`ctime`) before the start of the first run is unchanged. For a later time the comparison takes the field `state` of the entry, the digest that the export recorded of the kind, the permission bits, the owner and the content of a file that the layer changes, or of the size and the modification time of every file of a path that it deletes; the path changed when the digests differ, or when the entry has none because the system changed the path during the run. A directory that the layer changes is compared by its kind only, because a commit of a part of the layer changes its entries.

| Entry | System now | Outcome |
|---|---|---|
| every entry | an ancestor of the path is a symbolic link, other than `below_link` | `conflict:symlink_in_path` |
| `create`, `modify` of a file without `content` | any | `conflict:content_not_kept` |
| an entry with `replaces` | a path of that kind, unchanged since the run at every depth | applied, the path is replaced as a whole |
| an entry with `replaces` | a path of that kind, changed since the run | `conflict:changed_in_system` |
| an entry with `replaces` | the entry itself | `already_applied` |
| an entry with `replaces` | another path | `conflict:type_changed` |
| `create` | missing | applied |
| `create` | the same kind, mode, content and target of a link | `already_applied`: no operation, the entry is final |
| `create` | another entry | `conflict:exists` |
| `modify`, `attributes` | missing | `conflict:missing` |
| `modify`, `attributes` | another kind | `conflict:type_changed` |
| `modify`, `attributes` of a file or a link | changed since the run | `conflict:changed_in_system` |
| `delete` | missing | `already_applied` |
| `delete` | the path or one of at most `sandbox.max_entries` entries below it changed since the run, or more entries below it | `conflict:changed_in_system` |

`on_conflict: error` (the default) ends the call with `E_STALE`, `problem = "sandbox_conflict"`, every conflicting path in `details.paths` and its reason in `details.reasons`, `details.override` true when `overwrite` settles all of them, and the fixes `… on_conflict: skip` and, when it settles them, `… on_conflict: overwrite`. `skip` leaves the conflicting entries and the entries below them pending and adds the note `sandbox_conflict`. `overwrite` applies `exists`, `type_changed` and `changed_in_system` and keeps the previous content in the trash; `missing`, `symlink_in_path`, `content_not_kept` and a change of attributes of a path of another kind end the call with `E_STALE`.

Operations. One file operation per target, in this order: the created directories and the directories that become writable for their account, parents first; the created files, copied from the layer with the mode of the entry; the changed files and links; the created symbolic links; the removals, one per removed tree; the other changes of the mode, the deepest first. A created directory whose mode the umask of the process or the system reduced gets the mode of its entry after the other operations. A changed file of another mode, a link, and an entry of another kind are replaced as a whole. The transaction inspects an entry below a replaced one after the replacement, so that its path no longer leads through a replaced link. A directory of the account whose mode refuses the change of its entries (`0555`) is opened for each change below it and gets its mode back; `undo`, the rollback and the recovery do the same. The plan shows every target with its difference; `preview: true` stops there. An entry with `uid` and `gid` (mode `identity`) gives a created or changed file, a created directory and a change of attributes that account and group when the administrator commits; another account commits the file as its own.

Record. The transaction is one log entry of the kind `sandbox.commit`, and `undo` reverses it. The commit writes `sb<N>/commit.json`: the entries already in the system, and the intent with the number of the log entry and the entries it moved. Every later `sandbox.commit`, `sandbox.list`, `sandbox.show` and `sandbox.changes` agrees the intent with the log: an entry `available`, `partial` or `expired` makes the entries committed with that number (`committed_op` of the layer), an entry that is `undone`, no longer in the log or damaged drops the intent and leaves them pending, and an entry in progress keeps the intent. A commit and a run in the layer first recover a log entry that an ended process left in progress; while the intent stays, they end with `E_IN_USE`. When the log entry of committed entries is undone later, they are pending again. The layer is `committed` when every entry is committed or already applied, otherwise `partial`; a later commit takes the remaining entries as a new log entry.

### 7.2 Layers of an elevated call

A call on a layer whose record has `elevated: true` runs with the rights of the administrator, through the backend named in `backend` of the record and no other: `sandbox.show`, `sandbox.changes`, `sandbox.commit` and `sandbox.discard` with the `id` of such a layer, `sandbox.commit` without `id` when the only waiting layer of the session is such a layer, and `run … sandbox: "sb<N>"`. The report has `elevated: true`, the backend and `elevation_reason: "elevated_layer"`. With `privilege.allowed = false` the call ends with `E_PRIVILEGE`; a backend that `privilege.backends` does not allow is named in `details.backend`.

## 8. Errors

| Code | When |
|---|---|
| `E_UNSUPPORTED` | the host cannot build a layer; `details.reason` holds a reason of section 3.4 and `fix` its fix; the stage is `bind` for a reason known from the call and `plan` for a reason of the kernel; the reason `mode` also when a run continues a layer built in another mode or with other rights |
| `E_OS_ONLY` | a command of the group `sandbox` on a system other than Linux |
| `E_SANDBOX_CORRUPT` | the store of a layer is damaged or was replaced: a manifest does not parse, an entry is missing or the owner of the store changed; the layer is kept for inspection and nothing is committed |
| `E_NOT_FOUND` | a layer named by a call does not exist, no layer of the session waits for `sandbox.commit`, the layer to commit or to continue is `committed`, `discarded`, `failed` or `lost`, or the layer to continue belongs to another session; `problem = "sandbox"` |
| `E_IN_USE` | a layer named by a call is running or being exported, or the commit of the layer to continue waits for its log entry |
| `E_STALE` | `sandbox.commit` found entries that conflict with the system and `on_conflict` does not settle them; `problem = "sandbox_conflict"`, `details.paths`, `details.reasons`, `details.override` (section 7.1) |
| `E_INVALID_VALUE` | an identifier of a layer is not `sb` followed by a number without a leading zero |
| `E_CONFIG` | the engine has no state directory, so there is no store of the layers |
| `E_MISSING_PARAM` | `sandbox.discard` names neither a layer nor `older_than`; `sandbox.commit` names no layer and several layers of the session wait for a commit |
| `E_PARAM_CONFLICT` | `sandbox.discard` names both a layer and `older_than`; `run … sandbox: "sb<N>"` names a `sandbox_identity` other than the identity of the layer |
| `E_PRIVILEGE` | a call on a layer of an elevated call when `privilege.allowed = false`, or when its backend is not allowed (section 7.2) |

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
