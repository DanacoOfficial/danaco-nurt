---
name: nodejs-to-nurt
description: Formy Nurt dla tego, co skrypt Node.js robi z plikami, danymi, programami, czasem, siecią, zdarzeniami i standardowym wejściem, oraz to, co nie ma odpowiednika.
commands: [read, write, list, find, info, create, remove, copy, move, hash, set, query, run, jobs, stop, sleep, environment, host, processes, schedule.create, http.request, http.download, http.serve, ws.connect, network.resolve, watch, stdin, assert]
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/guides/nodejs-to-nurt.md -->
<!-- Responsibility:   Documents nodejs-to-nurt.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# nodejs-to-nurt

Ta ściągawka podaje dla tego, co robi skrypt Node.js, formę Nurt, która robi to samo. Ścieżki są ścieżkami hosta z Linuksem. Program Nurt jest potokiem rekordów z typami, więc forma zwraca rekordy, które czyta następny etap, a zmiana plików przechodzi przez kosz i można ją cofnąć przez `undo`.

<a id="files-and-directories"></a>

## Pliki i katalogi

Nurt czyta i zmienia pliki poleceniami, a nie funkcjami modułu. Ścieżka jest zawsze tekstem w cudzysłowie, bezwzględnym, z `/` jako separatorem, a ścieżka względna wymaga parametru wywołania `base`.

| Node.js | Nurt |
|---|---|
| `fs.readFileSync(p, 'utf8')` | `read "/home/user/a.txt"` |
| `fs.writeFileSync(p, text)` | `write "/home/user/a.txt" "text"` |
| `fs.appendFileSync(p, text)` | `write "/home/user/a.log" "line\n" mode: append` |
| `fs.readdirSync(d)`, `fs.statSync(p)` | `list "/home/user/app"`, `info "/home/user/a.txt"` |
| `fs.mkdirSync(d, { recursive: true })` | `create "/home/user/out" type: directory` |
| `fs.cpSync(a, b)`, `fs.renameSync(a, b)` | `copy "/home/user/a" to: "/home/user/b"`, `move "/home/user/a" to: "/home/user/b"` |
| `fs.rmSync(p, { recursive: true })` | `remove "/home/user/build"` |
| `glob('**/*.js')` | `find "/home/user/app" glob: "**/*.js" type: file` |
| `crypto.createHash('sha256')` nad plikiem | `hash "/home/user/a.tar.gz"` |

<a id="data-in-json-and-other-formats"></a>

## Dane w JSON i innych formatach

Pliki o strukturze czyta się po ścieżce klucza i zmienia w miejscu, z zachowaniem układu i komentarzy pliku. `query` uruchamia na dokumencie wyrażenie w składni `jq` i działa tak samo na JSON, YAML, TOML i CSV.

```nurt
read "/home/user/app/package.json" key: "scripts.test"
set "/home/user/app/package.json" key: "version" value: "1.2.0"
query ".dependencies | keys" path: "/home/user/app/package.json"
```

| Node.js | Nurt |
|---|---|
| `JSON.parse(fs.readFileSync(p))` | `read "/home/user/a.json"` |
| `obj.a.b` | `read "/home/user/a.json" key: "a.b"` |
| zapisanie zmienionego obiektu | `set "/home/user/a.json" key: "a.b" value: 1` |
| `JSON.stringify(obj)` do pliku | `write "/home/user/a.json" format: json` z rekordami potoku |

<a id="programs-and-processes"></a>

## Programy i procesy

`run` uruchamia program z listą argumentów i nigdy przez powłokę, więc żaden argument nie jest dzielony ani rozwijany. Wynikiem jest jeden rekord z kodem wyjścia i wyjściem, a niezerowy kod wyjścia jest daną; zatrzymuje wiersze po `run`, chyba że jego wiersz kończy się `|> assert exit_code: ..`.

```nurt
run ["npm", "test"] cwd: "/home/user/app" env: {"CI": "1"} timeout: 10m |> assert exit_code: 0
```

| Node.js | Nurt |
|---|---|
| `child_process.spawnSync(cmd, args)` | `run ["cmd", "arg"]` |
| `{ cwd, env, timeout }` | `cwd:`, `env:`, `timeout:` |
| `spawn(...)`, na który nie czekamy | `run [...] background: true`, potem `jobs` |
| `child.kill()` | `jobs state: running \|> stop` |
| `process.env.HOME` | `environment "HOME"` |
| `os.hostname()`, `os.platform()` | `host` |
| `ps`, `process.pid` | `processes "node"` |

<a id="concurrency-time-and-cancellation"></a>

## Współbieżność, czas i anulowanie

Nie ma `async` ani `await`: zadaniem jest program w tle, a jeden potok wykonuje swoje etapy po kolei. `jobs` zbiera wyniki kilku zadań w jednym kroku, a `each ... parallel:` uruchamia blok dla kilku rekordów naraz. Cała tabela jest w przewodniku `parallel-tasks`.

| Node.js | Nurt |
|---|---|
| `await Promise.all(tasks)` | `jobs ["j1", "j2"] until: all_finished wait: 10m` |
| `Promise.race(tasks)` | `jobs ["j1", "j2"] until: any_finished wait: 10m` |
| `setTimeout(f, 5000)` | `sleep 5s` |
| `setInterval(f, 60000)` | `schedule.create "tick" every: 1m action: (...)` |
| `AbortSignal.timeout(ms)` | `timeout:` w `run`, `wait:` w `jobs` |

<a id="http-websocket-and-names"></a>

## HTTP, WebSocket i nazwy

Klient i serwer są poleceniami grupy `network`. Status 404 lub 500 jest rekordem, a nie błędem. Serwer odpowiada plikami katalogu i potokami, które dostają każde żądanie jako rekord.

```nurt
http.request "https://api.example.com/items" method: post json: {name: "demo"}
http.serve 8080 root: "/home/user/www" handler: (filter path == "/health" |> select status: 200 body: "ok")
ws.connect "ws://localhost:8080/ws" send: "hello" receive: 1
```

| Node.js | Nurt |
|---|---|
| `fetch(url)` | `http.request "https://example.com"` |
| `fetch(url).then(save)` | `http.download "https://example.com/a.zip" "/home/user/a.zip"` |
| `http.createServer(handler)` | `http.serve 8080 handler: (...)` |
| `new WebSocket(url)` | `ws.connect "wss://example.com/ws"` |
| `dns.resolve(name)` | `network.resolve "example.com"` |

<a id="events-and-the-standard-input"></a>

## Zdarzenia i standardowe wejście

Zmieniający się plik jest zdarzeniem, które Nurt czyta z `watch`, a dane, które potok przesyła do programu, są rekordami `stdin`. Oba są leniwymi strumieniami: etap po nich widzi każdy rekord w chwili nadejścia, a `count`, `duration` i `timeout` ograniczają oczekiwanie.

```nurt
watch "/home/user/incoming" events: [create] glob: "*.csv" count: 1 duration: 1h |> select path
stdin as: json |> filter status != "ok" |> select id status
```

| Node.js | Nurt |
|---|---|
| `fs.watch(dir)`, `chokidar.watch(dir)` | `watch "/home/user/dir"` |
| `process.stdin` czytane do końca | `stdin as: text` |
| `readline` nad `process.stdin` | `stdin` (jeden rekord na wiersz) |
| `process.stdin` jako tablica JSON | `stdin as: json` |

<a id="packages-tests-and-native-code"></a>

## Pakiety, testy i kod natywny

Pakietem Nurt jest rozszerzenie: katalog, archiwum, adres albo wpis rejestru, weryfikowane skrótem i podpisem oraz zapisane w pliku blokady. Testem jest funkcja, której nazwa zaczyna się od `test_`, w pliku `NAME.test.nurt`. Funkcję biblioteki natywnej deklaruje się w manifeście rozszerzenia, a każde jej wywołanie jest zgłaszane jako nieodwracalny skutek zewnętrzny.

| Node.js | Nurt |
|---|---|
| `npm install pkg` | `nurt ext install NAME` |
| `npm ci` | `nurt ext install` z plikiem blokady |
| `npm update` | `nurt ext update` |
| `node --test` | `nurt test` |
| `ffi-napi`, dodatek natywny | rozszerzenie natywne z `[stage.call]` |

<a id="what-has-no-counterpart"></a>

## Co nie ma odpowiednika

Nurt nie jest językiem ogólnego przeznaczenia dla programów dowolnej wielkości, a poniższe formy nie istnieją. Gdy potrzebny jest JavaScript, program języka uruchamia go jako program przez `run ["node", "script.js"]`.

| Node.js | W Nurt |
|---|---|
| `async`, `await`, `Promise`, pętla zdarzeń | zadania w tle i `jobs`; pętla `http.serve` uruchamia jeden potok naraz |
| `EventEmitter`, strumienie bajtów | rekordy i etapy; `watch` i `stdin` są źródłami zdarzeń i wejścia |
| moduły npm w programie | rozszerzenia; pakiety npm działają jako programy przez `run` |
| obiekty z metodami, klasy | rekordy i funkcje `define` |
| `require`, `import` kodu JavaScript | `run` programu albo przepis |

Każdy przykład powyżej jest formą katalogu, a `nurt migrate` i korekta wiersza poleceń tłumaczą formy bash i PowerShell, a nie JavaScript.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
