---
command: net.tcp
group: network
summary: Connect to a TCP port, or wait for one connection, send bytes and read the answer.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/net.tcp.md -->
<!-- Responsibility:   Documents net.tcp. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-04 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# net.tcp

## Synopsis

```text
net.tcp [<host>] <port> [name: value]...
```

## Description

`net.tcp` makes one exchange of bytes over a TCP connection and returns one
`map` record. It replaces `/dev/tcp/HOST/PORT` of bash and
`System.Net.Sockets.TcpClient` of PowerShell, with the same behaviour on every
system.

As a client the command connects to `host` and `port`, writes `send` and reads
the answer. With `listen: true` it binds `host` (`127.0.0.1` when absent) and
`port`, waits for one connection, reads what the peer sends and then writes
`send`; port `0` binds any free port, which the field `local` of the result
names.

`receive` selects what is read: `all` reads until the peer closes the
connection, the limit `max_bytes` is reached or `timeout` elapses; `line`
reads up to the first line feed; `none` reads nothing. Every wait ends at
`timeout`. A read that reaches `timeout` is not an error: the record holds the
data received so far and `timed_out: true`. Data beyond `max_bytes` is not
read and the record has `truncated: true`. The connection and the wait for a
connection that reach `timeout` fail with `E_TIMEOUT`.

The record has the fields `protocol` (`tcp`), `peer` and `local` (the
addresses of both ends), `sent` and `received` (bytes), `data` (the bytes
received as text; bytes that are not UTF-8 are replaced and `utf8` is
`false`), `truncated`, `timed_out` and `elapsed`.

The exchange sends bytes that cannot be taken back, so the command is an
external effect: it is listed among the irreversible effects, the static check
reports the host and the port as a network target, and in a pipeline only the
stages that read records may follow it.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `port` | `int` | required | TCP port, from 1 to 65535; with listen, 0 binds any free port. |
| `host` | `text` | none | Host name or address to connect to; with listen, the local address to bind (127.0.0.1 when absent). |
| `send` | `text \| path` | none | Bytes written to the peer: text, or the content of a file. |
| `listen` | `bool` | `false` | Wait for one connection, read the request and then send, instead of connecting. |
| `receive` | `enum(all\|line\|none)` | `all` | What is read from the peer: everything until it closes the connection, one line, or nothing. |
| `max_bytes` | `size` | `1mib` | Largest number of bytes read; the result is marked truncated beyond it. |
| `timeout` | `duration` | `10s` | Time limit of the connection, the wait for a connection and the reads; a read that reaches it ends with the data received so far. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `map` |

## Effect

| Property | Value |
|---|---|
| Category | `change` |
| Effect | `external` |
| Reversibility | `irreversible` |
| Implementation | `builtin` |
| Reversibility conditions | The bytes sent cannot be taken back; the exchange is listed among the irreversible effects. |

## Examples

Read the banner of a service:

```nurt example
net.tcp "mail.example.org" 25 receive: line |> select data
```

Send a request and read the first line of the answer:

```nurt example
net.tcp "127.0.0.1" 6379 send: "PING\r\n" receive: line |> select data
```

Wait for one connection on a port and answer it, as a small server:

```nurt example
net.tcp port: 8080 listen: true receive: line send: "ok\r\n" |> select data
```

Send the content of a file and keep at most 4 KiB of the answer:

```nurt example
net.tcp "192.0.2.10" 9000 send: "/home/user/payload.bin" max_bytes: 4kib
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_MISSING_PARAM` | `port` is missing, or neither `host` nor `listen: true` is given. | Give the port and the host. |
| `E_INVALID_VALUE` | `port` is outside 0 to 65535, `port` 0 is used without `listen`, or `receive` is not `all`, `line` or `none`. | Correct the value. |
| `E_NETWORK` | The name cannot be resolved, the connection is refused or reset, or the address cannot be bound. | Check the address, the port and the firewall. |
| `E_TIMEOUT` | The connection or the wait for a connection did not finish within `timeout`. | Raise `timeout`. |
| `E_NOT_FOUND` | The file given as `send` cannot be read. | Give an existing file or a text. |
| `E_CANCELLED` | The execution was cancelled. | Run the command again. |

## Related

`net.udp`, `http.request`, `network.resolve`, `network.ping`, `run`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
