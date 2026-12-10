---
command: ws.connect
group: network
summary: Connect to a WebSocket server, send messages and return the messages it sends back.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/ws.connect.md -->
<!-- Responsibility:   Documents ws.connect. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-04 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# ws.connect

## Synopsis

```text
ws.connect <url> [name: value]...
```

## Description

`ws.connect` is a WebSocket client (RFC 6455). It connects to `url`, performs
the handshake, sends the messages of `send` in order, waits for `receive`
messages of the server, closes the connection with the code 1000 and returns
each message it received as a record. It is the exchange that a Node.js
program makes with `new WebSocket(url)` or the `ws` package.

`url` has the scheme `ws` or `wss`; the default ports are 80 and 443. `wss`
verifies the certificate of the server against the system roots and, when
`ca` is given, against the certificates of that PEM file as well. An address
with a user name or a password is refused: credentials go in `headers`, for
example `{authorization: "Bearer ..."}`.

`send` is one message or a list of messages. Text is sent as a text frame, bytes
as a binary frame. `receive` is the number of messages to wait for after
everything is sent; with `0` the command only sends. Ping frames of the server
are answered and pong frames are skipped; neither counts as a message. Messages
split into fragments are assembled, and a message above `max_message` ends the
exchange with an error.

The whole exchange, from the connection to the last message, is bound by
`timeout`. When fewer than `receive` messages arrive in that time, the command
ends with `E_TIMEOUT` and the message says how many arrived. When the server
closes the connection first, the result ends with a record of type `close` and
the command succeeds with the messages that arrived before it.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `url` | `text` | required | Address of the server, ws:// or wss://. |
| `send` | `text \| bytes \| list<text>` | none | Message or messages to send: text as a text frame, bytes as a binary frame. |
| `receive` | `int` | `1` | Number of messages to wait for after sending; 0 only sends. |
| `timeout` | `duration` | `10s` | Time limit of the whole exchange. |
| `headers` | `map<text>` | none | Request headers of the handshake, for example Authorization. |
| `protocol` | `text` | none | Subprotocol to ask for. |
| `max_message` | `size` | `1mib` | Largest message that is received. |
| `ca` | `path` | none | PEM file with certificates to trust in addition to the system roots; used by wss only. |

`headers` cannot set `Host`, `Upgrade`, `Connection` or the `Sec-WebSocket-*`
headers, which the handshake sets itself. The values of `headers` are secret:
the report does not show them.

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `map` |

One `map` record per message received:

| Field | Content |
|---|---|
| `index` | Number of the message, from 1. |
| `type` | `text`, `binary` or `close`. |
| `data` | The text of a text message, the content of a binary message in base64, or the reason of a close. |
| `code` | Only with `close`: the status code of the server, 1005 when it sent none. |
| `url` | The address as the command used it. |

## Effect

| Property | Value |
|---|---|
| Category | `change` |
| Effect | `external` |
| Reversibility | `irreversible` |
| Implementation | `builtin` |
| Reversibility conditions | The messages sent cannot be taken back; the connection is listed among the irreversible effects. |

The static check reports the address as a network target (`ws` or `wss`) and
marks the command as one that waits.

## Examples

Send one message and read the answer:

```nurt example
ws.connect "ws://localhost:8080/ws" send: "hello"
```

Send two messages and keep the two answers:

```nurt example
ws.connect "ws://localhost:8080/ws" send: ["subscribe", "ping"] receive: 2 timeout: 5s
```

Only send, and do not wait for an answer:

```nurt example
ws.connect "wss://example.org/events" send: "start" receive: 0
```

Authenticate with a header and ask for a subprotocol:

```nurt example
ws.connect "wss://example.org/stream" headers: {authorization: "Bearer token"} protocol: "json" receive: 3
```

Read the data of the messages only:

```nurt example
ws.connect "ws://localhost:8080/ws" send: "list" receive: 5 |> select data
```

Trust the certificate authority of a private server:

```nurt example
ws.connect "wss://intranet.example.org/ws" ca: "/home/user/tls/ca.pem" send: "status"
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_MISSING_PARAM` | `url` is missing. | Give the address. |
| `E_INVALID_VALUE` | `url` is not a `ws` or `wss` address, has credentials, or has no host; `receive` or `max_message` is out of range; `timeout` is zero; `headers` sets a header of the handshake or an invalid header; `protocol` is not a name. | Correct the value as described in the message. |
| `E_TYPE` | A parameter has a value of another type. | Give a value of the type in the table. |
| `E_FORMAT` | `ca` holds no PEM certificate. | Give a PEM file with at least one certificate. |
| `E_NETWORK` | The host cannot be resolved or reached, the TLS handshake fails, the server does not accept the upgrade (the message names its answer), or the server breaks the protocol. | Check the address, the certificate and the server. |
| `E_TIMEOUT` | The exchange did not finish within `timeout`; the message names how many messages arrived. | Raise `timeout` or ask for fewer messages. |
| `E_CANCELLED` | The execution was cancelled. | Run the command again. |

## Related

`http.serve`, `http.request`, `select`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
