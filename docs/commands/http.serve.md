---
command: http.serve
group: network
summary: Serve static files, requests answered by pipelines and WebSocket messages over HTTP or HTTPS until the server is stopped.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/http.serve.md -->
<!-- Responsibility:   Documents http.serve. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-05 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# http.serve

## Synopsis

```text
http.serve <port> [name: value]...
```

## Description

`http.serve` listens on `host` and `port` and answers HTTP/1.1 requests until
it is stopped. It is the server that a Node.js program builds with
`http.createServer` and the `ws` package, with the answers written as
pipelines.

A request is answered in this order:

1. A `GET` or `HEAD` request for a file below `root` is answered with the
   file. A request for a directory with a final slash is answered with its
   `index` file, and one without the slash with a redirect (`301`) to the path
   with it. The type of the file comes from its extension, and the answer has
   an `ETag` header and honours `If-None-Match` with `304`. A path with `..`,
   a path that leaves `root` through a link, a hidden file (a name that starts
   with a dot) and a name with a backslash or a colon are never served; such a
   request goes on to the pipeline `handler`.
2. A request for the WebSocket endpoint `ws_path` that asks to upgrade the
   connection is handed to the pipeline `websocket`.
3. Any other request is handed to the pipeline `handler`. Without `handler` the
   answer is `404`.

**The pipeline `handler`.** It runs once per request, with one input record of
kind `serve_request`:

| Field | Type | Content |
|---|---|---|
| `method` | `text` | Method in upper case. |
| `path` | `text` | Path without the query, with percent escapes decoded. |
| `target` | `text` | Request target as sent. |
| `query` | `map<text>` | Parameters of the query; a name that is repeated keeps the last value. |
| `headers` | `map<text>` | Headers by lower case name; repeated headers are joined with `, `. |
| `body` | `text` | Body as text, or `null` when it is not valid UTF-8. |
| `size` | `int` | Length of the body in bytes. |
| `json` | `any` | Body parsed as JSON when `Content-Type` names JSON and the body is valid; otherwise `null`. |
| `remote` | `text` | Address of the client. |
| `version` | `text` | Protocol version. |
| `secure` | `bool` | `true` over HTTPS. |

The first record that the pipeline returns is the response when it has one of
the fields `status`, `body`, `json`, `file`, `headers`, `content_type` or
`location`:

| Field | Meaning |
|---|---|
| `status` | Status from 200 to 599; 200 by default, 302 with `location`. |
| `body` | Text or bytes sent as they are. |
| `json` | Any value, sent as JSON with the type `application/json`. |
| `file` | Absolute path of a file, streamed with the type of its extension. |
| `headers` | Map of response headers; a value is text, a number or a `bool`. |
| `content_type` | Value of the header `Content-Type`. |
| `location` | Value of the header `Location`. |

At most one of `body`, `json` and `file` is given. Records without any of these
fields are the answer as a JSON array. A pipeline that returns no record
answers `404`, so `filter` on the path routes a request: a request that no
pipeline claims is not found. A response that cannot be formed, for example a
`status` of 99, a body above `max_response` or a `file` that cannot be opened,
is answered with `500` and the plain text `internal server error`; the reason,
which may name a local path, goes to a log event and to `last_error`, never to
the client.

**The pipeline `websocket`.** It runs for each event of a WebSocket
connection on `ws_path`, with the fields `type`, `data`, `path`, `remote` and
`connection` (the number of the connection). `type` is `open` when the
handshake is complete, `text` or `binary` for a message (`data` is the text, or
the content in base64) and `close` when the connection ends. Each record that
the pipeline returns is sent to the client: `text` sends a text message, `json`
sends a value as JSON text, `binary` sends base64 content as a binary message,
`close: true` closes the connection with `code` (1000 by default) and `reason`,
and a record with none of these fields is sent as JSON text. A pipeline that
fails closes the connection with 1011.

The pipeline runs for the event `open` as for a message: the records it
returns for `open` are the first messages the client receives, so a pipeline
that answers only messages starts with `filter type == "text"`. The records
it returns for `close` are not sent, because the connection has ended.

**Field names in the pipelines.** The input record of `handler` is of kind
`serve_request`, that of `websocket` of kind `serve_message` and that of
`on_listen` of kind `serve_listen`; the catalog names these kinds, so the
fields that a pipeline reads, their types, the command names and the
parameters are checked before the server starts. A field that the record does
not have (`filter colour == "red"`) ends the call with `E_UNKNOWN_FIELD`, and
the server does not start. A pipeline that starts with a source, such as
`evaluate`, reads no input record and is not checked against it. Only the
first segment of a path is checked: the keys of `headers`, `query` and `json`
come from the request, so `headers.authorization`, `query.page` and
`json.name` are accepted. A hyphen joined to the words around it after a
path is part of the key, in a list of fields and in an expression alike:
`select headers.content-type` and `filter headers.content-type == "x"` read
the header `content-type`. A subtraction is written with spaces
(`size - 1`). The key can also be written as a quoted text after the dot or
in brackets: `filter headers."content-type" ~ /json/` or
`filter headers["content-type"] ~ /json/`. Header names are in lower case; a
header that the request does not have gives `null`.

**The pipeline `on_listen`.** It runs once after the server is bound, with the
fields `address`, `host`, `port`, `secure` and `url`. With `port: 0` it tells
the program which port the system picked. It runs next to the server, so it may
send requests to the server itself; the records it returns are the field
`on_listen` of the result. When it fails, the server stops and the call ends
with its error; when the server stops first, the pipeline is cancelled.

**HTTPS.** `cert` and `key` name PEM files with the certificate chain and the
private key. The server speaks TLS 1.2 and 1.3 and offers `http/1.1`. A file
that holds no certificate, or a key that does not match, stops the command
before it listens.

**Limits.** The head of a request is at most 32 kilobytes and 100 headers. A
body above `max_body` is answered with `413`, a head that is too large with
`431`, a request that does not arrive within `request_timeout` with `408`, a
malformed request, including one with both `Content-Length` and
`Transfer-Encoding`, with `400`. More than `max_connections` connections at
once get `503`, and more than `rate_limit` requests of one address in a minute
get `429` with `Retry-After`. A pipeline that runs longer than
`handler_timeout` is cancelled and the request is answered with `504`. A
failure of a pipeline is answered with `500` and the plain text `internal
server error`; the message of the error goes to a log event and never to the
client. Every connection carries one request and ends with `Connection:
close`.

**One pipeline at a time.** Reading, writing and file transfer run in
parallel, but the pipelines of one call run one after the other, on the thread
of the command. A slow handler delays the others; `handler_timeout` bounds the
delay.

**Stopping.** The command runs until the execution is cancelled, `duration`
has passed or `max_requests` responses were written. It then refuses new
connections, finishes the requests in progress for at most five seconds and
closes the rest. A cancelled execution ends with `E_CANCELLED` or
`E_TIMEOUT` after the server has stopped. Otherwise the result is one record
with the counters of the run.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `port` | `int` | required | Port to listen on, from 0 to 65535; 0 lets the system pick a free port. |
| `host` | `text` | `"127.0.0.1"` | Host name or address to bind; 127.0.0.1 accepts local connections only. |
| `root` | `path` | none | Directory of static files, served for GET and HEAD requests. |
| `index` | `text` | `"index.html"` | File served for a request of a directory. |
| `handler` | `pipeline` | none | Pipeline that answers the other requests; it receives the request record and returns the response. |
| `websocket` | `pipeline` | none | Pipeline that answers the events of the WebSocket endpoint: open, text, binary and close. |
| `ws_path` | `text` | `"/ws"` | Path of the WebSocket endpoint. |
| `on_listen` | `pipeline` | none | Pipeline that runs once when the server listens; it receives the record of the address. |
| `cert` | `path` | none | Certificate chain in PEM format; together with key it switches the server to HTTPS. |
| `key` | `path` | none | Private key in PEM format. |
| `max_body` | `size` | `1mib` | Largest request body; a larger one is answered with 413. |
| `max_response` | `size` | `16mib` | Largest response body that a pipeline may return; files are streamed and not limited. |
| `max_message` | `size` | `1mib` | Largest WebSocket message. |
| `max_connections` | `int` | `256` | Connections served at the same time; further ones are answered with 503. |
| `rate_limit` | `int` | `0` | Requests of one address per minute; 0 sets no limit, requests beyond it are answered with 429. |
| `request_timeout` | `duration` | `30s` | Time in which a request must arrive and a response must be written. |
| `handler_timeout` | `duration` | `30s` | Time a pipeline may run for one request or message; a request beyond it is answered with 504. |
| `headers` | `map<text>` | none | Headers added to every response that does not set them. |
| `max_requests` | `int` | `0` | Number of responses after which the server stops; 0 sets no limit. |
| `duration` | `duration` | none | Time after which the server stops. |

At least one of `root`, `handler` and `websocket` is required. `cert` and
`key` are given together. The responses always carry `X-Content-Type-Options:
nosniff` unless `headers` or the pipeline sets another value.

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `map` |

The result is one `map` record:

| Field | Content |
|---|---|
| `url` | Address the server listened on, for example `http://127.0.0.1:8080`. |
| `address`, `port`, `secure` | The bound address, its port and whether the server spoke TLS. |
| `stopped` | Why the server stopped: `max_requests`, `duration` or `closed`. |
| `elapsed_ms` | Time the server ran, in milliseconds. |
| `requests` | Requests read, including WebSocket handshakes. |
| `static_files` | Requests answered with a file below `root`. |
| `handled` | Requests answered by the pipeline `handler`. |
| `failures` | Runs of a pipeline that failed or returned a response that cannot be formed. |
| `last_error` | Request or event, code and message of the last such failure, or `null`; the client only gets `500`, so the cause is read here. |
| `rejected` | Connections and requests refused by `max_connections` and `rate_limit`. |
| `websocket_connections`, `websocket_messages` | WebSocket connections opened and messages received. |
| `on_listen` | Records that the pipeline `on_listen` returned; present when the call has the pipeline and it ended before the server. |

Log events of the level `info` report the address and the stop, of the level
`warn` the failures of pipelines and of the level `debug` each answered
request. They go to the event stream of the call.

## Effect

| Property | Value |
|---|---|
| Category | `change` |
| Effect | `external` |
| Reversibility | `irreversible` |
| Implementation | `builtin` |
| Reversibility conditions | The responses sent cannot be taken back; the listening address is listed among the irreversible effects. |

The static check reports the address as a network target (`http` or `https`)
and `root`, `cert` and `key` as paths, and marks the command as one that
waits. Files below `root` are only read. A pipeline of the call may change
files, and those changes are recorded as the effects of the pipeline.

## Examples

Serve the files of a directory on the loopback address:

```nurt example
http.serve 8080 root: "/home/user/www"
```

Answer a health check and serve everything else from the directory:

```nurt example
http.serve 8080 root: "/home/user/www" handler: (filter path == "/health" |> select status: 200 body: "ok")
```

Answer a request with JSON and a header:

```nurt example
http.serve 8080 handler: (select status: 201 json: {created: true} headers: {server: "nurt"})
```

Redirect every other request, and stop after three responses:

```nurt example
http.serve 8080 handler: (select location: "/docs") max_requests: 3
```

Echo the text messages of a WebSocket on `/ws`:

```nurt example
http.serve 8080 websocket: (filter type == "text" |> select text: data)
```

Serve over HTTPS on all addresses, with a limit of 120 requests a minute for
each client and a header on every response:

```nurt example
http.serve 8443 host: "0.0.0.0" root: "/home/user/www" cert: "/home/user/tls/cert.pem" key: "/home/user/tls/key.pem" rate_limit: 120 headers: {server: "nurt"}
```

Let the system pick the port and serve for ten minutes:

```nurt example
http.serve 0 root: "/home/user/www" duration: 10m
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_MISSING_PARAM` | `port` is missing, none of `root`, `handler` and `websocket` is given, or only one of `cert` and `key`. | Give the missing parameter. |
| `E_INVALID_VALUE` | A size, a count or a duration is out of range, `host` or `index` is malformed, `ws_path` does not start with `/`, or a header of `headers` is not valid. | Correct the value as described in the message. |
| `E_TYPE` | A parameter has a value of another type. | Give a value of the type in the table. |
| `E_FORMAT` | `cert` or `key` holds no PEM item, or the key does not match the certificate. | Give PEM files of one certificate and its key. |
| `E_NOT_FOUND` | `root` is not a directory. | Give an existing directory. |
| `E_IN_USE` | The address is already used by another program. | Choose another port, or `0`. |
| `E_PERMISSION` | The system does not allow the address, for example a port below 1024. | Choose a higher port or run with the rights that the port needs. |
| `E_NETWORK` | The host cannot be resolved or the socket cannot be set up. | Check `host`. |
| `E_CANCELLED` | The execution was cancelled; the server has stopped. | Run the command again to serve again. |
| `E_TIMEOUT` | The time limit of the program elapsed; the server has stopped. | Raise the time limit of the program. |

## Related

`ws.connect`, `http.request`, `http.download`, `filter`, `select`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
