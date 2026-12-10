---
name: remote
description: Running programs on other hosts through ssh or WinRM, without PowerShell remoting: records as results.
commands: [remote.run, remote.exec]
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/guides/remote.md -->
<!-- Responsibility:   Guide: running programs on other hosts through ssh or WinRM, without PowerShell remoting: records as results. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# remote

## Boundaries

The group `remote` has two commands. `remote.run` runs a program of the language on another host and returns its records; the other host needs the engine `nurt` and either an SSH server or, on Windows, the service WinRM with an HTTPS listener. `remote.exec` runs a command line of the host and returns its output and exit code; it needs no engine there. Neither needs PowerShell on any side.

## Transports

| `via` | What runs | Authentication | Needs on the host |
|---|---|---|---|
| `ssh` | the `ssh` program of the local system | a key: the agent, or `identity`; `BatchMode` forbids a question | an SSH server; for `remote.run` the program `nurt` in the path of the login |
| `winrm` | WS-Management over HTTPS to the port 5986 | `user` and `password` with NTLM (`auth: ntlm`) or Basic (`auth: basic`) | the service WinRM with an HTTPS listener and a certificate; Basic needs `AllowBasic` |

The key of an unknown ssh host is refused. A first connection can take it with `accept_new_host: true`; after that the key is in `known_hosts` and is checked. WinRM verifies the certificate of the service against the roots of the system unless `verify_tls` is false. The messages of WinRM never go over plain HTTP, because the encryption of messages that HTTP needs is not implemented; the single sign-on of Kerberos is not implemented either, so an account and a password are given. The password comes from `password` or from `NURT_REMOTE_PASSWORD`, the user from `user` or from `NURT_REMOTE_USER`; both are masked in the log and the report.

## How `remote.run` works

The command starts `nurt serve` on the host (through ssh, or as a command of WinRM) and writes three JSON-RPC messages to its standard input: `initialize`, `run` and `shutdown`. The program is a string in the message, so the quoting of the remote shell does not touch it. The answer is the report of the remote engine, and the records of the report are the records of the call. A change has no records: the call returns one record with `host`, `status`, `kind`, `changes` and `op`, the number of the entry of the remote trash.

What a remote program changes is recorded by the remote engine, and the local trash knows only that a call was made: the call is named irreversible. To undo, send the undo to that host: `remote.run "web01" "undo"`. With `dry: true` the remote engine previews the program and changes nothing.

## From PowerShell and ssh to Nurt

| Habit | Nurt |
|---|---|
| `ssh web01 uname -r` | `remote.exec "web01" "uname -r"` |
| `Invoke-Command -ComputerName win01 -ScriptBlock { hostname }` | `remote.exec "win01" "hostname" via: winrm user: "admin"` |
| `Invoke-Command -ComputerName win01 -ScriptBlock { Get-Service }` | `remote.run "win01" "services" via: winrm user: "admin"` |
| `Invoke-Command -ComputerName win01 -ScriptBlock { Get-VM }` | `remote.run "win01" "vm.list" via: winrm user: "admin"` |
| `Enter-PSSession -ComputerName win01` | one `remote.run` for each step |
| `Invoke-Command -ComputerName a,b,c -ScriptBlock { ... }` | one `remote.run` for each host |
| `winrs -r:win01 ipconfig` | `remote.exec "win01" "ipconfig" via: winrm user: "admin"` |

## Limits

- The program of a call runs in its own session on the remote host; variables do not stay between calls. A program with several steps is one call.
- The answer is read when the remote program ends. The call asks for at most as many records as a stage may hold (`max_records` of the configuration, 5000 at most); narrow the program on the remote side for more.
- A remote host is reached by a name or an address; a jump host is set in the configuration of ssh (`ProxyJump`), which `ssh` reads.
- Kerberos, message encryption over HTTP and the transfer of files are not part of this release; `remote.exec` with the tools of the host or `copy` through a share covers the transfer.

## Checking on a host

The unit tests run on every system: the messages of `nurt serve`, the command line of `ssh`, the SOAP messages and the steps of WinRM with a scripted connection, the NTLM messages, and the reading of HTTP. The scenario `tools/windows/remote-check.nurt` runs both commands against a Windows host over ssh and over WinRM and against a Linux host over ssh; it takes the names and the credentials from the variables of the environment.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
