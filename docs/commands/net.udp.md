---
command: net.udp
group: network
summary: Send one UDP datagram and read one reply, or wait for one datagram and answer it.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/net.udp.md -->
<!-- Responsibility:   Documents net.udp. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-04 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# net.udp

## Synopsis

```text
net.udp [<host>] <port> [name: value]...
```

## Description

`net.udp` makes one exchange of datagrams and returns one `map` record. It
replaces `/dev/udp/HOST/PORT` of bash and `System.Net.Sockets.UdpClient` of
PowerShell, with the same behaviour on every system.

As a client the command sends `send` as one datagram to `host` and `port` and
waits for one reply datagram. With `listen: true` it binds `host`
(`127.0.0.1` when absent) and `port`, waits for one datagram, and answers its
sender with `send` when `send` is given; port `0` binds any free port, which
the field `local` of the result names.

`receive: none` reads no reply. `all` and `line` read one datagram; a datagram
longer than `max_bytes` is cut and the record has `truncated: true`. A
datagram that does not arrive within `timeout` is not an error for a client:
the record has no data and `timed_out: true`, because UDP does not report a
lost datagram. A server that receives no datagram within `timeout` fails with
`E_TIMEOUT`.

The record has the fields `protocol` (`udp`), `peer` and `local`, `sent` and
`received` (bytes), `data`, `utf8`, `truncated`, `timed_out` and `elapsed`, as
for `net.tcp`. The datagram sent cannot be taken back, so the command is an
external effect, listed among the irreversible effects.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `port` | `int` | required | UDP port, from 1 to 65535; with listen, 0 binds any free port. |
| `host` | `text` | none | Host name or address to send to; with listen, the local address to bind (127.0.0.1 when absent). |
| `send` | `text \| path` | none | Bytes of the datagram: text, or the content of a file. |
| `listen` | `bool` | `false` | Wait for one datagram and answer its sender with send, instead of sending first. |
| `receive` | `enum(all\|line\|none)` | `all` | Whether a reply datagram is read: all and line read one datagram, none reads nothing. |
| `max_bytes` | `size` | `1mib` | Largest number of bytes kept of a datagram; the result is marked truncated beyond it. |
| `timeout` | `duration` | `10s` | Time to wait for a datagram; without a reply the result is marked timed_out. |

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
| Reversibility conditions | The datagram sent cannot be taken back; the exchange is listed among the irreversible effects. |

## Examples

Ask a time service for its answer:

```nurt example
net.udp "192.0.2.123" 123 send: "ping" timeout: 2s |> select received
```

Send a datagram and do not wait for a reply:

```nurt example
net.udp "192.0.2.50" 514 send: "<14>app: started" receive: none
```

Wait for one datagram and answer it:

```nurt example
net.udp port: 9999 listen: true send: "ack" |> select data
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_MISSING_PARAM` | `port` is missing, or neither `host` nor `listen: true` is given. | Give the port and the host. |
| `E_INVALID_VALUE` | `port` is outside 0 to 65535, `port` 0 is used without `listen`, or `receive` is not `all`, `line` or `none`. | Correct the value. |
| `E_NETWORK` | The name cannot be resolved, the address cannot be bound or the datagram cannot be sent. | Check the address, the port and the firewall. |
| `E_TIMEOUT` | A server received no datagram within `timeout`. | Raise `timeout`. |
| `E_NOT_FOUND` | The file given as `send` cannot be read. | Give an existing file or a text. |
| `E_CANCELLED` | The execution was cancelled. | Run the command again. |

## Related

`net.tcp`, `network.resolve`, `network.ping`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
