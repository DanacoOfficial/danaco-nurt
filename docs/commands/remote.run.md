---
command: remote.run
group: remote
summary: Run a program of the language on another host and return its records.
since: 0.1.6
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/remote.run.md -->
<!-- Responsibility:   Documents remote.run. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# remote.run

## Synopsis

```text
remote.run <host> <program> [name: value]...
```

## Description

`remote.run` runs a program of the language on another host and returns the records of its result, so that a pipeline reads the answer of another computer as it reads a local one. It replaces `Invoke-Command` and `Enter-PSSession` for the programs of Nurt, and it needs no PowerShell on either side.

The remote host runs `nurt serve`, the JSON-RPC server of the engine. The program travels to it as a string of a JSON message, so no quoting of a shell reaches it, and the answer is read from the standard output of the server. `via: ssh` (the default) runs the `ssh` program of the system, with `BatchMode`: it asks no question, so a key from the agent or from `identity` logs in, and the key of an unknown host is refused unless `accept_new_host` is true. `via: winrm` posts WS-Management messages over HTTPS to the port 5986 of a Windows host and logs in with `user` and `password` through NTLM (`auth: ntlm`) or Basic (`auth: basic`), or with the Kerberos ticket of the signed-in user (`auth: kerberos`, without `user` and `password`). With `tls: false` the messages go over HTTP to the port 5985, encrypted with the keys of NTLM or Kerberos; a message is never sent unencrypted.

The result is the records of the remote report. A program that gives no records, such as a change, gives one record with the host, the status, the kind of the operation, the number of changes and the number of the entry of the remote trash.

The changes of the remote program join the local result with the difference of their content: the remote engine answers with its full report, and every changed file is named `ssh://<host>/<path>` (`winrm://<host>/<path>` over WinRM), so that a change of `/etc/app.conf` on `web01` shows as `ssh://web01/etc/app.conf` with its hunks. These paths name files of the other host; the rules of the local report for local files (a target outside the project, a system directory) do not apply to them.

What the program changes is kept in the trash by the remote engine. The call is therefore named irreversible before it runs, and `undo` on the local side does not reach it: undo the change on that host with `remote.run "host" "undo"`. With `dry: true` the remote engine runs the program as a preview, changes nothing, and the call is not marked.

With `sandbox: true` (a Linux host over ssh) the remote engine runs `run ["<nurt>", "--format", "json", "<program>"] sandbox: true`: the engine named by `nurt` runs the program in a copy-on-write layer `sb<N>`, every write of the program, its log and its trash included, stays in the layer, and the files of the host do not change. The result has the record of that run and the notes of the remote report. When the program changed something, the note `sandbox_pending` names the layer and the next calls on the host, for example for `sb3`: `sandbox.changes sb3 diff: true` shows the writes, `sandbox.commit "sb3"` applies them and `sandbox.discard "sb3"` drops them. `approve_remote: true` also approves the critical commands of the program inside the layer. The call is not marked irreversible. `sandbox` with `via: winrm` or with `dry: true` ends with `E_PARAM_CONFLICT`, and on a host without `nurt` the temporary engine also runs the program inside the layer, when `nurt` is a name without a directory.

A password is read from `password` or from `NURT_REMOTE_PASSWORD` and is masked in the log and the report; the user is read from `user` or from `NURT_REMOTE_USER`.

A host without `nurt` gets a temporary engine over ssh or WinRM. `engine` chooses the engine:

| Value | Behaviour | Connections |
|---|---|---|
| `auto` (default, key `remote.engine`) | the installed `nurt`; when the host has none, a temporary engine | 1 with `nurt`, 3 without; Windows over ssh: 2 with `nurt`, 6 without; WinRM: 1 with `nurt`, 5 without |
| `installed` | the installed `nurt` only; a host without it ends with `E_EXTERNAL_FAILED` | 1 |
| `upload` | always a temporary engine | 3; Windows over ssh: 5; WinRM: 4 |

The temporary engine is the file of `engine_file` (a program or a release archive `.tar.gz` or `.zip`) when the call names one, otherwise the running `nurt` when it is a static build (musl) of the target of the host or a macOS or Windows (MSVC) build of the same target, otherwise the release archive `nurt-<version>-<target>.tar.gz` (Windows: `.zip`) of the directory `remote.engine_dir`, checked against its `checksums.txt`, otherwise, with `engine_download: true` (key `remote.engine_download`), the release archive downloaded from the releases of Nurt. When the directory of `remote.engine_dir` holds `checksums.txt.asc` and `gpg` is installed, the signature is checked with the release key and a signature that is not valid refuses the archive; otherwise the marker of the engine says `signature=unverified`. An entry of a `.zip` archive whose path leaves the archive, and an engine that is a symbolic link, are refused. Linux on `x86_64` and `aarch64`, macOS on `x86_64` and `arm64` and Windows on `x86_64` and `ARM64` are served. The engine travels compressed over the standard input of `ssh` into a new directory `nurt-rpc.*` of the account with mode 0700 in the first of `TMPDIR`, `/tmp`, the home directory and `XDG_RUNTIME_DIR` that is writable, has the free space for the engine and runs programs (no mount with `noexec`); a host without such a place ends with `E_EXTERNAL_FAILED` (`engine_no_place`). The host reports its SHA-256, and an engine that differs from the one sent ends with `E_HASH_MISMATCH` and is removed. The directory goes when the engine ends, and after an error or a cancellation a separate connection removes it; an upload also removes the abandoned directories older than `remote.stale_after`.

A Windows host is recognised when its login shell, `cmd.exe` or PowerShell of OpenSSH for Windows, does not find `sh`. Its probe, upload and cleanup run as PowerShell scripts: the command line holds only a short start script in `-EncodedCommand`, which both shells pass unchanged, and the script of the phase goes through the standard input. The probe reports `PROCESSOR_ARCHITECTURE` (`AMD64` gives `x86_64-pc-windows-msvc`, `ARM64` gives `aarch64-pc-windows-msvc`). The engine is unpacked to `nurt.exe` in a new directory `nurt-rpc.<guid>` of `%TEMP%`, or of `%ProgramData%` when the path of `%TEMP%` holds a space or another character than letters, digits, `.`, `_` and `-`; a new access list without inherited rules leaves the account as the only one with access, and an engine whose directory has another access rule ends with `E_PERMISSION` (`upload_mode`). The engine runs by its path; a separate connection removes the directory after every run. The state directory is `%LOCALAPPDATA%\Nurt`, as of an installed engine. A host that refuses to start the engine (AppLocker, Windows Defender Application Control or an antivirus program) ends with `E_PERMISSION` (`execution_blocked`).

`engine_download: true` downloads `nurt-<version>-<target>.<ext>`, `checksums.txt` and `checksums.txt.asc` of the running version from `<base>/download/v<version>/` with the program `curl`; `<base>` is the variable `NURT_RELEASES_URL`, by default `https://github.com/DanacoOfficial/danaco-nurt/releases`, and may be a `file://` address of a local copy. The program `gpg` checks the signature of `checksums.txt` in a temporary home of its own that holds the release key only, and the SHA-256 of the archive is then compared with `checksums.txt`; there is no mode without the check. The files stay in `remote-engines/<version>/<target>/` of the local state directory and are checked again, not downloaded, at the next call. Without the parameter and the key, no local connection to the network is made.

Over WinRM (`via: winrm`) the host is Windows. The probe, the upload and the cleanup are the PowerShell scripts of the Windows host over ssh, started as commands of `cmd.exe`; their input goes through a pipe, and the compressed engine goes in messages of 192 KiB (256 KiB in base64), below the default limit of 500 KiB of the WinRM service (`MaxEnvelopeSizekb`). The engine is unpacked to `nurt.exe` in a new directory `nurt-rpc.<guid>` of `%TEMP%` with the account as the only one with access, its SHA-256 is compared with the engine sent, the engine serves the session through a console as an installed engine does, and a separate command removes the directory after every run. A message that fails ends the command on the host; the directory that it may leave goes with the next upload after `remote.stale_after`. A host that answers WinRM as another system than Windows ends with `E_UNSUPPORTED` (`engine_target`).

The log and the trash of a temporary engine lie in the state directory of the account on the host (`$XDG_STATE_HOME/nurt` or `~/.local/state/nurt`, otherwise `~/.nurt`), as those of an installed engine, so that `remote.run "<host>" "undo <N>"` reverses its changes later. The report has the marker `remote:<host>#engine` with the target, the version, the source (`engine_file`, `self`, `engine_dir` or `engine_download`), for a release archive the check of its signature (`signature=verified` or `signature=unverified`), the SHA-256, the size, the use of the cache (`off`, `hit`, `stored`, `not_stored`, `refused:<reason>`), the state directory and the ready call that undoes the operation on the host.

`engine_cache: user` (key `remote.engine_cache`) keeps the temporary engine in the cache of the account on the host, `$HOME/.cache/nurt-remote/<version>-<target>/nurt` (macOS: `$HOME/Library/Caches/nurt-remote`; Windows: `%LOCALAPPDATA%\nurt-remote\<version>-<target>\nurt.exe`, with the account as the only one with access). The cache directory, the entry and the file belong to the account, have mode 0700 and are no symbolic links. Before every use the host compares the SHA-256 of the cached file with the engine of the call and copies it into a new directory `nurt-rpc.*`, so nothing is uploaded; an entry that differs is removed and the engine is uploaded and stored again. A cache that is a symbolic link or has another mode is not used and not written (`cache=refused:link` or `cache=refused:mode`). After a store the cache keeps the two entries used last and removes the entries not used for more than 30 days. The cache is no installation: it does not change `PATH` and creates no services. With the cache, a call over a host without `nurt` takes four connections when it stores the engine and three when it finds it.

`remote_session` names the session on the host: the engine opens it in `initialize`, so that `undo` and `history` there keep to the operations of that session.

`approve_remote: true` approves the critical commands of the program on the host, such as `erase`; the approval of the local call is not passed on.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `host` | `text` | required | Name or address of the host. |
| `program` | `text` | required | Program of the language that the remote engine runs, as text. |
| `dry` | `bool` | `false` | Let the remote engine preview the program instead of running it. |
| `sandbox` | `bool` | `false` | Run the program in a copy-on-write layer sb<N> of a Linux host over ssh: its writes wait in the layer until sandbox.commit on that host. |
| `via` | `enum(ssh\|winrm)` | `ssh` | Transport: the ssh program of the system, or WinRM. |
| `user` | `text` | none | Account on the host; NURT_REMOTE_USER when omitted; for ssh the account of the login when both are omitted. |
| `password` | `text` | none | Password for WinRM; masked in the log and the report; NURT_REMOTE_PASSWORD when omitted. ssh asks for no password: use a key. |
| `domain` | `text` | none | Domain of the account for WinRM; empty for a local account. |
| `auth` | `enum(ntlm\|kerberos\|basic)` | `ntlm` | Authentication of WinRM: NTLM, the Kerberos ticket of the signed-in user without user and password, or Basic when the service allows it. |
| `port` | `int` | none | Port; when omitted 22 for ssh, 5986 for WinRM and 5985 for WinRM with tls: false. |
| `identity` | `text` | none | File of the private key for ssh; the keys of the agent and of the user when omitted. |
| `tls` | `bool` | `true` | Connect to WinRM over HTTPS; false uses HTTP with messages that the keys of NTLM or Kerberos encrypt, and is refused for Basic. |
| `verify_tls` | `bool` | `true` | Verify the certificate of the WinRM service. |
| `accept_new_host` | `bool` | `false` | Take the key of an unknown ssh host into known_hosts at the first connection. |
| `nurt` | `text` | `"nurt"` | Program of the engine on the remote host. |
| `engine` | `enum(auto\|installed\|upload)` | none | Engine on the host: the installed nurt, or a temporary engine uploaded when it is missing (auto); the installed nurt only; always a temporary engine (upload). The key remote.engine when omitted, auto by default. |
| `engine_file` | `path` | none | Local file of the temporary engine: a program or a release archive .tar.gz or .zip; the running nurt, the archives of remote.engine_dir or the download of engine_download when omitted. |
| `engine_download` | `bool` | none | Download the release archive of the running version for the host from NURT_RELEASES_URL with curl, check the signature of checksums.txt with gpg and the release key, and upload the engine; never without a valid signature. The key remote.engine_download when omitted, false by default. |
| `transfer_wait` | `duration` | `5m` | Time for the probe of the host and the upload of a temporary engine. |
| `approve_remote` | `bool` | `false` | Approve the critical commands of the program on the host; the approval of the local call is not passed on. |
| `engine_cache` | `enum(none\|user)` | none | Keep the temporary engine in the cache of the account on the host and use it again after checking its SHA-256 (user), or upload it at every call (none). The key remote.engine_cache when omitted, none by default. |
| `remote_session` | `text` | none | Name of the session on the host, so that undo and history there keep to the operations of that session; at most 128 letters, digits, ., _, - and :. |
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
| External use | `system_program`: `ssh`; Through ssh or WinRM the program runs `nurt serve` on the remote host, the installed one or a temporary engine uploaded for the call; engine_download needs the programs curl and gpg. |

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
remote.run "edge01" "disks" engine: upload engine_file: "/srv/releases/nurt-0.1.18-aarch64-unknown-linux-musl.tar.gz"
```

Keep the temporary engine on the host, so that the next calls upload nothing.

```nurt example
remote.run "edge01" "disks" engine: upload engine_cache: user
```

Run a program over ssh on a Windows host without `nurt`, with the engine from a release archive.

```nurt example
remote.run "win01" "services" engine: upload engine_file: "/srv/releases/nurt-0.1.18-x86_64-pc-windows-msvc.zip"
```

Download the signed release archive for a host without `nurt` and upload it.

```nurt example
remote.run "edge02" "disks" engine: upload engine_download: true
```

Run a program over WinRM on a Windows host without `nurt` with a temporary engine.

```nurt example
remote.run "win02" "services" via: winrm user: "admin" engine: upload engine_file: "/srv/releases/nurt-0.1.18-x86_64-pc-windows-msvc.zip"
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_MISSING_PARAM` | `host` or `program` is missing, or WinRM has no user or password. | Give the parameter or set the variable. |
| `E_INVALID_VALUE` | The host, the user, the port, the transport or the name of the remote session is not valid. | Read the message. |
| `E_EXTERNAL_MISSING` | `ssh` is not installed; no temporary engine is at hand for the target of the host (`engine_not_available`); the host lacks a program of the upload (`remote_tool_missing`); `engine_download` needs `curl` (`curl_missing`) or `gpg` (`gpg_missing`). | Install the OpenSSH client or use `via: winrm`; give `engine_file`, `remote.engine_dir` or `engine_download: true`, or install `nurt` on the host; install `curl` and `gpg`. |
| `E_UNSUPPORTED` | No build of the engine runs on the host, or a host reached over WinRM is no Windows host (`engine_target`). | Install `nurt` on the host, or use `via: ssh`. |
| `E_HASH_MISMATCH` | The engine on the host or the release archive differs from the one expected (`upload_corrupted`), or the signature of `checksums.txt` is not a valid signature of the release key (`signature_invalid`). | Repeat the call; check the archive, `checksums.txt` and `checksums.txt.asc`. |
| `E_PERMISSION` | The host refused the login; the uploaded engine lacks mode 0700 or, on Windows, its directory has another access rule than that of the account (`upload_mode`); the account has no writable home directory for the log and the trash (`remote_state_dir_unwritable`); Windows refused to start the engine (`execution_blocked`). | Use a key (`identity`), or check `user`, `password` and `domain`; give the account a writable home directory; allow the engine in the policy of AppLocker, Application Control or the antivirus program, or install `nurt` on the host. |
| `E_NETWORK` | The host cannot be reached, the key of the host is not known, the TLS handshake failed, or a file of the release cannot be downloaded (`download_failed`, detail `url`). | Check the host and the port; see `accept_new_host` and `verify_tls`; check `NURT_RELEASES_URL`. |
| `E_TIMEOUT` | The remote program did not end within `wait`. | Raise `wait`. |
| `E_EXTERNAL_FAILED` | The remote engine is missing, refused the conversation, or the program failed there; the message carries the remote error code. The host has no place for a temporary engine (`engine_no_place`). | Install `nurt` on the host, free space there, or fix the program. |

## Related

`remote.exec` runs a command line of the host and works where no engine is installed; the commands of the groups `hyperv` and `iis` run on a Windows host through `remote.run`, for example `remote.run "win01" "vm.list" via: winrm user: "admin"`.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
