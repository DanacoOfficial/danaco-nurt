---
name: sandbox
description: Trying an installer or a build in a copy-on-write layer, then committing the chosen changes through the trash or discarding them.
commands: [run, sandbox.check, sandbox.list, sandbox.show, sandbox.changes, sandbox.commit, sandbox.discard, undo]
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/guides/sandbox.md -->
<!-- Responsibility:   Guide: trying an installer or a build in a copy-on-write layer, then committing the chosen changes through the trash or discarding them. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# sandbox

## What a layer is

`run` with `sandbox: true` runs one program in a copy-on-write layer `sb<N>` over the file systems of the host. The program sees every file of the host, but every write, removal and change of attributes lands in the layer; the real files do not change until `sandbox.commit` moves the chosen changes into the system. The commit is one log entry of the trash, so one `undo` reverses it. A layer that is not wanted is removed with `sandbox.discard`, and nothing of it reaches the system.

A layer is not a security boundary. It keeps a program from changing files by accident; it does not contain a hostile program. The program runs with the rights of the account, it can read every file that the account reads, and a bug of the kernel or an open interface of a system service can still be reached from the layer. Untrusted code runs in a virtual machine.

Layers exist on Linux only. On another system every command of the group `sandbox` ends with `E_OS_ONLY`, and `run` with `sandbox` ends with `E_UNSUPPORTED` and the reason `os`.

The programs of a pipe (`run line: "a | b"`) run in the same layer, and a file that receives their output (`>`, `stdout`, `stderr`, `tee`) is a change of the layer as well. In a block of `steps` the field `sandbox` of the run names the layer for the next step: `let built = run ["make"] sandbox: true`, then `sandbox.commit @built.sandbox`.

## Checking the host

`sandbox.check` reads the host without changing it and returns the mode that a layer would use, the result of each check and the reasons of a refusal with their fixes.

```nurt
sandbox.check
```

| Mode | When | What builds the layer |
|---|---|---|
| `rootless` | an account without privileges, user name spaces allowed, kernel 5.11 or later (6.6 or later with the store in memory) | the overlay file system of the kernel in a user name space |
| `rootless_fuse` | an account without privileges whose kernel cannot mount the overlay in a user name space, with `fuse-overlayfs` installed | the program `fuse-overlayfs` |
| `identity` | the administrator, or `privilege: elevated` | the overlay file system with every identifier of the host mapped |

## Trying an installer

A first run of an unknown installer is a trial: `sandbox_exit: discard` counts the changes of the layer, reports them and removes the layer when the program ends.

```nurt
run ["sh", "./install.sh", "--prefix", "/home/user/opt"] cwd: "/home/user/src/tool" sandbox: true sandbox_exit: discard
```

The report lists the changes of the layer under the `exec` record: the paths that the program created, changed and removed, with the note `network_attempt` when the program tried to connect to an address outside the loopback interface. Nothing of it is in the system.

## Installing with a commit

Without `sandbox_exit` the layer is kept until it is applied or discarded. `sandbox.changes` lists its changes, `diff: true` adds the difference of every changed text file.

```nurt
run ["make", "install"] cwd: "/home/user/src/tool" sandbox: true
```

```nurt
sandbox.changes "sb3" diff: true
```

`sandbox.commit` moves the changes into the system. `paths` takes only the entries below the given paths, and `exclude` leaves entries pending; a directory that the layer created above a chosen entry comes with it. A file with the bit setuid or setgid is committed only with `allow_special: true`, and a special file never.

```nurt
sandbox.commit "sb3" paths: ["/home/user/opt"] exclude: ["**/.cache/**"]
```

After a partial commit the layer is `partial`, and a later `sandbox.commit` takes the rest as another log entry. `undo` reverses a commit as any other change; the entries then wait in the layer again.

## Conflicts

Before any change every chosen entry is compared with the system as it is now. A path that already holds the same content and mode counts as applied.

| Conflict | Meaning |
|---|---|
| `exists` | the layer creates a path that the system holds with other content |
| `missing` | the layer changes a path that the system no longer holds |
| `type_changed` | the path of the system is no longer of the kind that it had when the program changed it |
| `changed_in_system` | the system changed the file after the run started |
| `symlink_in_path` | a symbolic link of the system, which the layer does not replace, lies on the path |
| `content_not_kept` | the content of the file could not be copied into the layer |

`on_conflict: error` (the default) ends the commit with `E_STALE` and lists every conflict at once; `skip` leaves the conflicting entries pending with the note `sandbox_conflict`; `overwrite` applies `exists`, `type_changed` and `changed_in_system` and keeps the previous content in the trash. `missing`, `symlink_in_path` and `content_not_kept` are never applied.

```nurt
sandbox.changes "sb3" conflicts: true
```

## Several steps in one layer

`sandbox: "sb<N>"` runs a further program in a layer of the session that waits for a commit. The program sees the writes of the earlier runs, so a configuration, a build and an installation build one layer and one commit.

```nurt
run ["./configure", "--prefix=/home/user/opt"] cwd: "/home/user/src/tool" sandbox: true
```

```nurt
run ["make", "install"] cwd: "/home/user/src/tool" sandbox: "sb3"
```

A further run keeps the mode and the identity of the layer: a layer built with `privilege: elevated` takes further runs only with `privilege: elevated`, and another `sandbox_identity` ends with `E_PARAM_CONFLICT`.

## Network

| `sandbox_net` | The program gets |
|---|---|
| `block` (default `sandbox.net`) | a network of its own with the loopback interface only |
| `log` | the network of the host; every attempt to connect is recorded as a `sandbox_net` record |
| `allow` | the network of the host without records |

A layer keeps the files of the host unchanged; it does not undo what a program sent over the network. A download that the installer needs works with `log` or `allow`; the layer then gets the note `net:log` or `net:allow`, and the report marks the run irreversible. `sandbox.show "sb3" part: network` lists the recorded attempts, `part: processes` the started programs.

## Administrator and elevated layers

A run with `privilege: elevated`, or by the administrator, builds the layer in the mode `identity`: every identifier of the host is mapped, so the program writes in `/usr` and `/etc` and gives files to other accounts inside the layer. `sandbox_identity: user` runs the program as the account, `root` as the administrator. Every later call on that layer (`sandbox.show`, `sandbox.changes`, `sandbox.commit`, `sandbox.discard` and a further run) goes to the same elevated backend.

```nurt
run ["dpkg", "-i", "/home/user/tool.deb"] cwd: "/" sandbox: true privilege: elevated
```

## Where the writes are kept

| `sandbox.store` | Writes of a running program | Limit |
|---|---|---|
| `memory` (default) | a memory file system of the layer | `sandbox_limit`, default `sandbox.max_size` (2 GiB); above it the program gets `ENOSPC` |
| `disk` | the directory `<sandbox.store_dir>/sb<N>`, or the directory of the layer when `sandbox.store_dir` is empty | the same limit, counted after the run |

The store on the disk serves builds larger than memory and kernels older than 6.6, whose memory file system carries no attributes of the overlay. The directory must lie where the overlays can keep it out of their lower layers; otherwise `run` ends with `E_UNSUPPORTED` and the reason `store_dir`.

## What a layer does not protect

| Not protected | Why |
|---|---|
| reading of private files | the program reads every file that the account reads |
| the network | with `log` and `allow` the program reaches the real network |
| system services | a socket of a service that is not masked can change the system outside the layer |
| the kernel | a bug of the kernel is reachable from a user name space |

The state directory of Nurt, the runtime directory of the account, the directory of the agent of SSH and the paths of `sandbox.mask` are hidden in the layer.

## When the host refuses a layer

| `details.reason` | Fix on Ubuntu | Fix on Debian | Fix in a container |
|---|---|---|---|
| `userns_disabled` | `sysctl kernel.unprivileged_userns_clone=1` and `user.max_user_namespaces` above 0 | the same | start the container with user name spaces allowed, or run as the administrator |
| `apparmor_userns_restricted` | `sysctl kernel.apparmor_restrict_unprivileged_userns=0` | not applicable | not applicable |
| `overlay_missing` | `modprobe overlay` | `modprobe overlay` | load the module on the host of the container |
| `overlay_in_userns` | update the kernel to 5.11 or later, or install `fuse-overlayfs` | the same | install `fuse-overlayfs` in the container |
| `tmpfs_xattr` | update the kernel to 6.6 or later, or set `sandbox.store = "disk"` | the same | set `sandbox.store = "disk"` |
| `no_fuse` | `apt install fuse-overlayfs` | `apt install fuse-overlayfs` | install `fuse-overlayfs` and give the container `/dev/fuse` |
| `seccomp_missing` | set `sandbox.observe = "none"` | the same | the same |
| `store_dir` | set `sandbox.store_dir` to a directory on a file system of its own, or leave it empty | the same | the same |
| `nested` | run the program in the layer that holds the call | the same | the same |
| `disabled` | set `sandbox.enabled = true` in the configuration of the user | the same | the same |

## Housekeeping

`sandbox.list` lists the layers of the session with their state and notes (`all_sessions: true` adds the other sessions of the account), `sandbox.show "sb3"` one layer, and `sandbox.discard "sb3"` removes a layer whose program does not run; `sandbox.discard older_than: 7d` removes every layer of the account whose last run ended longer ago. The store keeps at most `sandbox.max_layers` layers and `sandbox.store_max_size` bytes; above them a new layer ends with `E_LIMIT`.

```nurt
sandbox.discard "sb3"
```

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
