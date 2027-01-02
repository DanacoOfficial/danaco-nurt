---
command: remote.exec
group: remote
summary: Run a command line on another host and return its output and exit code.
since: 0.1.6
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/remote.exec.md -->
<!-- Responsibility:   Documents remote.exec. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-05 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# remote.exec

## Synopsis

```text
remote.exec <host> <command> [name: value]...
```

## Description

`remote.exec` runs a command line on another host and returns one record with `host`, `stdout`, `stderr` and `exit_code`. It replaces `ssh host command`, `Invoke-Command -ScriptBlock` and `winrs`, and it works on a host where no engine of Nurt is installed.

The command line is given to the shell of the remote login when the transport is ssh, and to `cmd.exe /c` when it is WinRM. The quoting of that shell applies; `remote.run` avoids it, because it sends the program as data. The transport, the credentials and the limits are the same as in `remote.run`: `via`, `user`, `password`, `domain`, `auth`, `port`, `identity`, `tls`, `verify_tls`, `accept_new_host` and `wait`.

Nurt does not know what the command changes on the remote host, so the call is named irreversible before it runs and `undo` does not reach it. A command that ends with a code other than 0 is not an error of the call: the record carries the code, and the program decides.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `host` | `text` | required | Name or address of the host. |
| `command` | `text` | required | Command line for the shell of the remote host. |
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
| `wait` | `duration` | `2m` | Time to wait for the command. |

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
| Reversibility conditions | Irreversible: Nurt does not know what the command changes on the remote host. |
| External use | `system_program`: `ssh`; Through ssh the command line is run by the shell of the remote login; through WinRM by cmd.exe. |

## Examples

Read the kernel of a server.

```nurt example
remote.exec "web01" "uname -r" user: "deploy"
```

Run a command on a Windows host through WinRM.

```nurt example
remote.exec "win01" "ipconfig /all" via: winrm user: "admin" domain: "CORP"
```

Run a command on a host of the domain with the Kerberos ticket of the signed-in user.

```nurt example
remote.exec "win01.corp.example" "ipconfig /all" via: winrm auth: kerberos tls: false
```

Take the output of the command as text.

```nurt example
remote.exec "web01" "hostname" |> select stdout
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_MISSING_PARAM` | `host` or `command` is missing, or WinRM with NTLM or Basic has no user or password. | Give the parameter or set the variable. |
| `E_INVALID_VALUE` | The host, the user, the port or the transport is not valid, an account is given together with `auth: kerberos`, or `auth: basic` together with `tls: false`. | Read the message. |
| `E_EXTERNAL_MISSING` | `ssh` is not installed. | Install the OpenSSH client or use `via: winrm`. |
| `E_PERMISSION` | The host refused the login, or Kerberos has no ticket for the host. | Use a key (`identity`), check `user`, `password` and `domain`, or get a ticket with `kinit` and name the host as the domain does. |
| `E_NETWORK` | The host cannot be reached, the key of the host is not known, or the TLS handshake failed. | Check the host and the port; see `accept_new_host` and `verify_tls`. |
| `E_TIMEOUT` | The command did not end within `wait`. | Raise `wait`. |

## Related

`remote.run` runs a program of the language on the host and returns records.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
