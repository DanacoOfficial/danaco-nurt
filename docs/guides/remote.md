---
name: remote
description: Running programs on other hosts through ssh or WinRM, without PowerShell remoting: records as results.
commands: [remote.run, remote.exec]
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/guides/remote.md -->
<!-- Responsibility:   Guide: running programs on other hosts through ssh or WinRM, without PowerShell remoting: records as results. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# remote

## Boundaries

The group `remote` has two commands. `remote.run` runs a program of the language on another host and returns its records; the other host needs either an SSH server or, on Windows, the service WinRM, and gets a temporary engine for the call when it has no `nurt`. `remote.exec` runs a command line of the host and returns its output and exit code; it needs no engine there. Neither needs PowerShell on any side.

## Transports

| `via` | What runs | Authentication | Needs on the host |
|---|---|---|---|
| `ssh` | the `ssh` program of the local system | a key: the agent, or `identity`; `BatchMode` forbids a question | an SSH server; for `remote.run` the program `nurt` in the path of the login, or a temporary engine that the call uploads (`engine`) to Linux, macOS or Windows |
| `winrm` | WS-Management over HTTPS to the port 5986, or with `tls: false` over HTTP to the port 5985 with encrypted messages | `user` and `password` with NTLM (`auth: ntlm`) or Basic (`auth: basic`, HTTPS only), or the Kerberos ticket of the signed-in user (`auth: kerberos`) | the service WinRM; for HTTPS a listener with a certificate; Basic needs `AllowBasic`; Kerberos needs a host of the domain, named as the domain does; for `remote.run` the program `nurt` in the path, or a temporary engine that the call uploads (`engine`) in messages of 192 KiB |

## Keys, encryption and passwords

The key of an unknown ssh host is refused. A first connection can take it with `accept_new_host: true`; after that the key is in `known_hosts` and is checked. WinRM verifies the certificate of the service against the roots of the system unless `verify_tls` is false. Over HTTP every message of WinRM is encrypted with the keys of NTLM or Kerberos, as the service requires by default; Basic has no such keys and is refused without TLS. Kerberos takes the ticket of the logon on Windows and of `kinit` on Linux and macOS, proves the identity of the host as well, and does not pass the ticket on. On Linux it needs the library `libgssapi_krb5.so.2` (package `libgssapi-krb5-2` or `krb5-libs`); the static build for musl cannot open it and logs in through the program `curl`, over HTTPS only. For NTLM and Basic the password comes from `password` or from `NURT_REMOTE_PASSWORD`, the user from `user` or from `NURT_REMOTE_USER`; both are masked in the log and the report.

## How `remote.run` works

The command starts `nurt serve` on the host (through ssh, or as a command of WinRM) and writes three JSON-RPC messages to its standard input: `initialize`, `run` and `shutdown`. The program is a string in the message, so the quoting of the remote shell does not touch it. The answer is the report of the remote engine, and the records of the report are the records of the call. A change has no records: the call returns one record with `host`, `status`, `kind`, `changes` and `op`, the number of the entry of the remote trash.

What a remote program changes is recorded by the remote engine, and the local trash knows only that a call was made: the call is named irreversible. To undo, send the undo to that host: `remote.run "web01" "undo"`. With `dry: true` the remote engine previews the program and changes nothing.

## Where the temporary engine comes from

| Source | When | Check |
|---|---|---|
| `engine_file` | the call names a program or a release archive | the header of the program; for an archive, the program `nurt` or `nurt.exe` in it |
| the running `nurt` | a static Linux build (musl), or a macOS or Windows build of the target of the host | none: the program is the running one |
| `remote.engine_dir` | a local directory with the release archives and `checksums.txt` | SHA-256 against `checksums.txt`; the signature `checksums.txt.asc` with the release key when it lies there and `gpg` is installed, otherwise `signature=unverified` in the report |
| `engine_download: true` | the call or the key `remote.engine_download` allows the download | `curl` downloads the archive, `checksums.txt` and `checksums.txt.asc` from `NURT_RELEASES_URL`; `gpg` checks the signature with the release key, then SHA-256; no mode without the check |

## From PowerShell and ssh to Nurt

| Habit | Nurt |
|---|---|
| `ssh web01 uname -r` | `remote.exec "web01" "uname -r"` |
| `Invoke-Command -ComputerName win01 -ScriptBlock { hostname }` | `remote.exec "win01" "hostname" via: winrm user: "admin"` |
| `Invoke-Command -ComputerName win01.corp.example -ScriptBlock { hostname }` with the account of the logon | `remote.exec "win01.corp.example" "hostname" via: winrm auth: kerberos tls: false` |
| `Invoke-Command -ComputerName win01 -ScriptBlock { Get-Service }` | `remote.run "win01" "services" via: winrm user: "admin"` |
| `Invoke-Command -ComputerName win01 -ScriptBlock { Get-VM }` | `remote.run "win01" "vm.list" via: winrm user: "admin"` |
| `Copy-Item -ToSession` of a tool, then `Invoke-Command` | `remote.run "win01" "disks" via: winrm user: "admin" engine: upload engine_download: true` |
| `Enter-PSSession -ComputerName win01` | one `remote.run` for each step |
| `Invoke-Command -ComputerName a,b,c -ScriptBlock { ... }` | one `remote.run` for each host |
| `winrs -r:win01 ipconfig` | `remote.exec "win01" "ipconfig" via: winrm user: "admin"` |

## Limits

- The program of a call runs in its own session on the remote host; variables do not stay between calls. A program with several steps is one call.
- The answer is read when the remote program ends. The call asks for at most as many records as a stage may hold (`max_records` of the configuration, 5000 at most); narrow the program on the remote side for more.
- A remote host is reached by a name or an address; a jump host is set in the configuration of ssh (`ProxyJump`), which `ssh` reads.
- Files are transferred with `remote.exec` and the tools of the host or with `copy` through a share.

## Checking on a host

The unit tests run on every system: the messages of `nurt serve`, the command line of `ssh`, the SOAP messages and the steps of WinRM with a scripted connection, the upload of a temporary engine over a scripted WinRM service of a Windows host (the portions, the pipe, the sum, the cleanup and a transfer that breaks), the download of a release signed with a key of the test through `curl` and `gpg` (a valid, a broken and a foreign signature, a changed archive), the NTLM messages, and the reading of HTTP. The phases of a temporary engine run for real in the tests: on Linux through the local `sh`, on Windows through the local `cmd.exe /c`, as the login shell of OpenSSH for Windows runs them, with the PowerShell scripts of the probe, the upload, the cache and the cleanup. The scenario `tools/windows/remote-check.nurt` runs both commands against a Windows host over ssh and over WinRM and against a Linux host over ssh, and a temporary engine against Windows, Linux and macOS; the names of the hosts and of the release archives are written into it, the credentials come from the variables of the environment.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
