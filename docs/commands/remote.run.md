---
command: remote.run
group: remote
summary: Run a program of the language on another host and return its records.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/remote.run.md -->
<!-- Responsibility:   Documents remote.run. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.13, 2026-12-05 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# remote.run

## Synopsis

```text
remote.run <host> <program> [name: value]...
```

## Description

`remote.run` runs a program of the language on another host and returns the records of its result, so that a pipeline reads the answer of another computer as it reads a local one. It replaces `Invoke-Command` and `Enter-PSSession` for the programs of Nurt, and it needs no PowerShell on either side.

The remote host runs `nurt serve`, the JSON-RPC server of the engine. The program travels to it as a string of a JSON message, so no quoting of a shell reaches it, and the answer is read from the standard output of the server. `via: ssh` (the default) runs the `ssh` program of the system, with `BatchMode`: it asks no question, so a key from the agent or from `identity` logs in, and the key of an unknown host is refused unless `accept_new_host` is true. `via: winrm` posts WS-Management messages over HTTPS to the port 5986 of a Windows host and logs in with `user` and `password` through NTLM (`auth: ntlm`) or Basic (`auth: basic`); the messages are never sent over plain HTTP.

The result is the records of the remote report. A program that gives no records, such as a change, gives one record with the host, the status, the kind of the operation, the number of changes and the number of the entry of the remote trash.

What the program changes is kept in the trash by the remote engine. The call is therefore named irreversible before it runs, and `undo` on the local side does not reach it: undo the change on that host with `remote.run "host" "undo"`. With `dry: true` the remote engine runs the program as a preview, changes nothing, and the call is not marked.

A password is read from `password` or from `NURT_REMOTE_PASSWORD` and is masked in the log and the report; the user is read from `user` or from `NURT_REMOTE_USER`.

A host without `nurt` gets a temporary engine over ssh. `engine` chooses the engine:

| Value | Behaviour | Connections |
|---|---|---|
| `auto` (default, key `remote.engine`) | the installed `nurt`; when the host has none, a temporary engine | 1 with `nurt`, 3 without |
| `installed` | the installed `nurt` only; a host without it ends with `E_EXTERNAL_FAILED` | 1 |
| `upload` | always a temporary engine | 3 |

The temporary engine is the file of `engine_file` (a program or a release archive `.tar.gz`) when the call names one, otherwise the running `nurt` when it is a static build (musl) of the target of the host or a macOS build of the same target, otherwise the release archive `nurt-<version>-<target>.tar.gz` of the directory `remote.engine_dir`, checked against its `checksums.txt`. Linux on `x86_64` and `aarch64` and macOS on `x86_64` and `arm64` are served. The engine travels compressed over the standard input of `ssh` into a new directory `nurt-rpc.*` of the account with mode 0700 in `XDG_RUNTIME_DIR` or `TMPDIR`; the host reports its SHA-256, and an engine that differs from the one sent ends with `E_HASH_MISMATCH` and is removed. The directory goes when the engine ends, and after an error or a cancellation a separate connection removes it; an upload also removes the abandoned directories older than `remote.stale_after`.

The log and the trash of a temporary engine lie in the state directory of the account on the host (`$XDG_STATE_HOME/nurt` or `~/.local/state/nurt`, otherwise `~/.nurt`), as those of an installed engine, so that `remote.run "<host>" "undo <N>"` reverses its changes later. The report has the marker `remote:<host>#engine` with the target, the version, the source, the SHA-256, the size, the state directory and the ready call that undoes the operation on the host.

`approve_remote: true` approves the critical commands of the program on the host, such as `erase`; the approval of the local call is not passed on.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `host` | `text` | required | Name or address of the host. |
| `program` | `text` | required | Program of the language that the remote engine runs, as text. |
| `dry` | `bool` | `false` | Let the remote engine preview the program instead of running it. |
| `via` | `enum(ssh\|winrm)` | `ssh` | Transport: the ssh program of the system, or WinRM over HTTPS. |
| `user` | `text` | none | Account on the host; NURT_REMOTE_USER when omitted; for ssh the account of the login when both are omitted. |
| `password` | `text` | none | Password for WinRM; masked in the log and the report; NURT_REMOTE_PASSWORD when omitted. ssh asks for no password: use a key. |
| `domain` | `text` | none | Domain of the account for WinRM; empty for a local account. |
| `auth` | `enum(ntlm\|basic)` | `ntlm` | Authentication of WinRM: NTLM, or Basic when the service allows it. |
| `port` | `int` | none | Port; 22 for ssh and 5986 for WinRM when omitted. |
| `identity` | `text` | none | File of the private key for ssh; the keys of the agent and of the user when omitted. |
| `verify_tls` | `bool` | `true` | Verify the certificate of the WinRM service. |
| `accept_new_host` | `bool` | `false` | Take the key of an unknown ssh host into known_hosts at the first connection. |
| `nurt` | `text` | `"nurt"` | Program of the engine on the remote host. |
| `engine` | `enum(auto\|installed\|upload)` | none | Engine on the host: the installed nurt, or a temporary engine uploaded when it is missing (auto); the installed nurt only; always a temporary engine (upload). The key remote.engine when omitted, auto by default. |
| `engine_file` | `path` | none | Local file of the temporary engine: a program or a release archive .tar.gz; the running nurt or the archives of remote.engine_dir when omitted. |
| `transfer_wait` | `duration` | `5m` | Time for the probe of the host and the upload of a temporary engine. |
| `approve_remote` | `bool` | `false` | Approve the critical commands of the program on the host; the approval of the local call is not passed on. |
| `wait` | `duration` | `2m` | Time to wait for the remote program. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `any` |

## Effect

| Property | Value |
|---|---|
| Category | `change` |
| Effect | `external` |
| Reversibility | `irreversible` |
| Implementation | `builtin` |
| Reversibility conditions | The remote engine keeps its own changes in its own trash: undo them on that host with remote.run and undo. With dry the remote engine only previews the program and changes nothing. |
| External use | `system_program`: `ssh`; Through ssh the program runs `nurt serve` on the remote host; WinRM over HTTPS needs no program. |

## Examples

Read the disks of a Linux server.

```nurt example
remote.run "web01" "disks" user: "deploy"
```

Preview a change on a server before it is made.

```nurt example
remote.run "web01" "sysctl.set \"vm.swappiness\" \"10\"" dry: true
```

Read the services of a Windows host through WinRM.

```nurt example
remote.run "win01" "services" via: winrm user: "admin" domain: "CORP"
```

Undo the last change on the host.

```nurt example
remote.run "web01" "undo"
```

Run a program on a host without `nurt` with a temporary engine from a release archive.

```nurt example
remote.run "edge01" "disks" engine: upload engine_file: "/srv/releases/nurt-0.1.14-aarch64-unknown-linux-musl.tar.gz"
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_MISSING_PARAM` | `host` or `program` is missing, or WinRM has no user or password. | Give the parameter or set the variable. |
| `E_INVALID_VALUE` | The host, the user, the port or the transport is not valid. | Read the message. |
| `E_EXTERNAL_MISSING` | `ssh` is not installed; no temporary engine is at hand for the target of the host (`engine_not_available`); the host lacks a program of the upload (`remote_tool_missing`). | Install the OpenSSH client or use `via: winrm`; give `engine_file` or `remote.engine_dir`, or install `nurt` on the host. |
| `E_UNSUPPORTED` | No build of the engine runs on the host (`engine_target`), or `engine: upload` was asked over WinRM (`engine_via_winrm`). | Install `nurt` on the host, or use `via: ssh`. |
| `E_HASH_MISMATCH` | The engine on the host or the release archive differs from the one expected (`upload_corrupted`). | Repeat the call; check the archive and `checksums.txt`. |
| `E_PERMISSION` | The host refused the login; the uploaded engine lacks mode 0700 (`upload_mode`); the account has no writable home directory for the log and the trash (`remote_state_dir_unwritable`). | Use a key (`identity`), or check `user`, `password` and `domain`; give the account a writable home directory. |
| `E_NETWORK` | The host cannot be reached, the key of the host is not known, or the TLS handshake failed. | Check the host and the port; see `accept_new_host` and `verify_tls`. |
| `E_TIMEOUT` | The remote program did not end within `wait`. | Raise `wait`. |
| `E_EXTERNAL_FAILED` | The remote engine is missing, refused the conversation, or the program failed there; the message carries the remote error code. | Install `nurt` on the host, or fix the program. |

## Related

`remote.exec` runs a command line of the host and works where no engine is installed; the commands of the groups `hyperv` and `iis` run on a Windows host through `remote.run`, for example `remote.run "win01" "vm.list" via: winrm user: "admin"`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
