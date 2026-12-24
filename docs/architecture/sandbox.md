<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/architecture/sandbox.md -->
<!-- Responsibility:   Documents the architecture of the copy-on-write layers: processes, plan of the mounts, store, filter of the system calls and commit. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Copy-on-write layers

The crate `nurt-sandbox` runs one program of `run … sandbox: true` in a copy-on-write layer over the file systems of a Linux host. It builds the layer from user, mount, process and network namespaces and the overlay file system, records the changes of the layer when the program ends and moves the chosen changes into the system through a transaction of the trash. The layer is not a security boundary: it keeps a program from changing files by accident and does not contain a hostile program.

## Processes

| Process | Runs in | Task |
|---|---|---|
| engine | the namespaces of the host | probes the host, plans the mounts, creates the layer in the store, starts the helper and builds the report |
| helper `nurt sandbox-init` | the namespaces of the host | the supervisor: writes the maps of the identifiers, answers the notifications of the filter, exports the changes through `/proc/<first process>/root` and writes the record of the layer |
| first process of the layer | new user, mount, process and, with `sandbox_net: block`, network namespaces | builds the view of the layer, enters it with `pivot_root`, starts the program and waits for every process of the layer; in the mode `rootless_fuse` also starts one `fuse-overlayfs` per overlay |
| program | the view of the layer | runs with the seccomp filter of the layer, installed after `PR_SET_NO_NEW_PRIVS` as the last step before `execve` |

The helper is the same executable `nurt`, recognised in `main` before anything else, so that the process that calls `unshare` has one thread. It reads the description of the run from `sb<N>/<pid>-<time>-spec.json` and removes the file when it has read it.

## Plan of the mounts

The plan is a pure function of the mount table of the host and of the settings of the layer, saved as `sb<N>/plan.json`. The table comes from the system calls `listmount` and `statmount` when the kernel gives every field of every mount (kernel 6.13 and later), otherwise from `/proc/self/mountinfo`; both ways give the same table.

| Class of a mount | Step of the plan | In the view |
|---|---|---|
| a disk, memory or network file system | `overlay_at`, or `bind_alias` for a second mount of the same device | an overlay with the mount as its lower layer; a mount with other mounts below it gets a skeleton with an overlay over every directory without mounts |
| a kernel file system | `kernel` | a fresh `/proc` and `/dev`, a read-only `/sys`, an empty read-only directory for the others |
| FUSE, CIFS, 9p and the other file systems without overlay support | `bind_readonly`, `passthrough` or a refusal, by `sandbox.unsupported_fs` | a read-only view, the real file system, or `E_UNSUPPORTED` |
| a path of `sandbox.mask` and the hidden directories | `hide` | an empty read-only `tmpfs` over a directory, `/dev/null` over a file |

A user namespace locks every mount of the host, and the kernel refuses an overlay whose lower directory holds a locked mount. The skeleton is the answer: the directories of the mount are rebuilt in the memory file system of the layer, every directory without mounts below it gets its own overlay, and every mount point is covered by the step of its mount.

## Store

| Place | Content | Lifetime |
|---|---|---|
| `<state>/sandbox/sb<N>/` | `layer.json`, `plan.json`, `entries.jsonl`, `files/`, `processes.jsonl`, `network.jsonl`, `commit.json` | until a discard or the retention |
| `sb<N>/rt/` | the memory file system of a running layer: skeletons, upper and work directories | while the program runs |
| `<sandbox.store_dir>/sb<N>` or `sb<N>/disk/` | the upper and work directories with `sandbox.store = "disk"`, bound on `rt/store` | while the program runs and its changes are exported |

The store has the mode `0700`, its files `0600`. The program of a layer could reach the store, so every value read from it is checked; a record that does not parse, has another format or names another layer ends with `E_SANDBOX_CORRUPT`. A layer moves through the states `creating`, `running`, `exporting`, `pending`, `partial`, `committed`, `discarded`, `failed` and `lost`; a running layer whose lock no process holds is `lost`, or has its earlier state and changes again when a further run continued it.

## Export

When the program ends, the supervisor reads every upper directory and every directory of a skeleton through `/proc/<first process>/root` and writes one line of `entries.jsonl` per changed entry, with a copy of every written file in `files/`. A removal mark of the overlay (a character device 0/0) is a removal, a directory with `user.overlay.opaque`, which the program removed and created again, is compared with the directory of the host name by name, so only its differences are entries; in the mode `rootless_fuse` the marks `.wh.<name>`, `.wh..wh..opq` and `user.fuseoverlayfs.opaque` of `fuse-overlayfs` mean the same. The export runs outside the user namespace and sees the real owners of the files.

## Filter of the system calls

| Calls | Answer |
|---|---|
| another architecture, the ABI `x32` | the process is killed |
| the profile `sandbox.hardening` (by default the loading of kernel modules, `bpf`, `io_uring`, the calls of mounts, `setns` and `unshare`) | `EPERM` |
| `clone3`, except with `relaxed` | `ENOSYS`, so that the C library uses `clone` |
| `clone` with a flag of a new namespace, except with `relaxed` | `EPERM` |
| `execve`, `execveat` with `sandbox.observe = "all"` | a notification: the supervisor records the start in `processes.jsonl` |
| `connect`, `sendto` with an address, when `sandbox.observe` is not `none` and the network is `block` or `log` | a notification: the supervisor records the attempt in `network.jsonl` |

A notification is a record, not a guard: another thread of the program can change an argument after the supervisor read it. The guards are the namespaces and the masks of the view.

## Commit

`sandbox.commit` chooses the pending entries, compares each of them with the system as it is now and builds one file operation per target: the created directories, parents first; the created files; the changed files and links; the created links; the changes of the mode; the removals, one per removed tree. The operations run as one transaction of the trash, which keeps the previous content of every target, so the commit is one log entry of the kind `sandbox.commit` that `undo` reverses. The layer records in `commit.json` the intent of the commit with the number of its log entry, and every later command on the layer agrees the intent with the log: a log entry that was undone leaves its entries pending again.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
