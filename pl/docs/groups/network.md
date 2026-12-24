---
group: network
summary: Żądania HTTP i serwer HTTP, WebSocket, pobieranie, rozwiązywanie nazw, ping, interfejsy sieciowe i gniazda.
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/groups/network.md -->
<!-- Responsibility:   Documents network.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Grupa network

<a id="scope"></a>

## Zakres

Grupa wysyła żądania HTTP, obsługuje HTTP, HTTPS i WebSocket jako serwer, łączy
się z serwerami WebSocket, pobiera pliki, rozwiązuje nazwy DNS, mierzy czasy
odpowiedzi, wylicza interfejsy sieciowe hosta i wymienia bajty przez gniazda TCP
i UDP. Wszystkie polecenia są częścią Danaco Nurt; żadne z nich nie uruchamia
programu.

| Zadanie | Polecenie | Grupa |
|---|---|---|
| Odczyt lub zapis pliku lokalnego | `read`, `write` | core |
| Rozpakowanie pobranego archiwum | `archive.extract` | archive |
| Cofnięcie pobrania | `undo` | core |
| Sprawdzenie, z którymi hostami łączy się program | `nurt_check` | wszystkie grupy |

Sprawdzenie programu (`nurt_check`) wylicza cele sieciowe `http.request`,
`http.download`, `http.serve`, `ws.connect`, `net.tcp` i `net.udp` przed
uruchomieniem programu, więc aplikacja osadzająca może zastosować własne reguły.

<a id="commands"></a>

## Polecenia

| Polecenie | Kategoria | Wejście i wyjście | Odwracalność | Strona |
|---|---|---|---|---|
| `http.request` | change | brak do `response` | read, według metody | [http.request](../commands/http.request.md) |
| `http.download` | change | brak do `effect` | reversible | [http.download](../commands/http.download.md) |
| `network.ping` | source | brak do `ping_result` | read | [network.ping](../commands/network.ping.md) |
| `network.resolve` | source | brak do `dns_record` | read | [network.resolve](../commands/network.resolve.md) |
| `network.interfaces` | source | brak do `network_interface` | read | [network.interfaces](../commands/network.interfaces.md) |
| `http.serve` | change | brak do `map` | irreversible | [http.serve](../commands/http.serve.md) |
| `ws.connect` | change | brak do `map` | irreversible | [ws.connect](../commands/ws.connect.md) |
| `net.tcp` | change | brak do `map` | external, irreversible | [net.tcp](../commands/net.tcp.md) |
| `net.udp` | change | brak do `map` | external, irreversible | [net.udp](../commands/net.udp.md) |

<a id="records"></a>

## Rekordy

| Rekord | Wymagane pola |
|---|---|
| `response` | `url`, `status`, `headers`, `body`, `bytes`, `elapsed`, `final_url` |
| `ping_result` | `host`, `address`, `sent`, `received`, `loss` |
| `dns_record` | `name`, `type`, `value`, `ttl` |
| `network_interface` | `name`, `addresses`, `up` |
| `effect` | `status`, `kind` |
| `map` poleceń `net.tcp` i `net.udp` | `protocol`, `peer`, `local`, `sent`, `received`, `data`, `utf8`, `truncated`, `timed_out`, `elapsed` |

Czasy odpowiedzi `ping_result` (`rtt_min`, `rtt_avg`, `rtt_max`,
`rtt_stddev`) są podawane w milisekundach. `loss` jest wartością procentową.

<a id="http-requests"></a>

## Żądania HTTP

Status odpowiedzi HTTP jest daną. Odpowiedź ze statusem 404 lub 503 jest
pomyślnym wynikiem `http.request`; status jest polem `status` rekordu, a
program sprawdza go za pomocą `filter` lub `assert`. Błędem jest tylko
niepowodzenie uzyskania odpowiedzi.

Parametr `as` wybiera postać treści: `raw` (wartość domyślna), `text` albo
`markdown` dla strony skonwertowanej z HTML. Parametr `extract` wybiera, co
jest zwracane ze strony: `content`, `headers`, `links`, `headings`, `meta`
lub `tables`. Przy kilku adresach w `url` polecenie daje jeden rekord na
adres.

Odwracalność `http.request` zależy od metody:

| Metoda | Skutek | Odwracalność |
|---|---|---|
| `get`, `head`, `options` | read | read |
| `post`, `put`, `patch`, `delete` | external | irreversible |
| dowolna, z `save` | zapisany plik | reversible, przywracany przez `undo` |

Nieodwracalne żądanie jest wymienione wśród skutków nieodwracalnych raportu
skutków.

`http.download` zapisuje treść odpowiedzi w ścieżce z `to` i wznawia
częściowe pobieranie, gdy serwer to obsługuje (`resume: true`). Z `hash`
pobrany plik jest weryfikowany względem podanego skrótu, na przykład `sha256:`
a po nim skrót. Plik z innym skrótem nie jest zachowywany, a polecenie kończy
się błędem `E_HASH_MISMATCH`. Zapis pliku przechodzi przez log operacji,
więc `undo` usuwa pobrany plik albo przywraca plik, który został zastąpiony.

<a id="http-server-and-websocket"></a>

## Serwer HTTP i WebSocket

`http.serve` odpowiada na żądania plikami z katalogu `root` i potokami wywołania:
potok `handler` dostaje każde żądanie jako rekord `map` (`method`, `path`,
`query`, `headers`, `body`, `json`, `remote`) i zwraca odpowiedź jako rekord z
polem `status`, `body`, `json`, `file`, `headers`, `content_type` lub
`location`. Żądanie, na które nie odpowiada żaden potok, dostaje `404`, a
`filter` po `path` i `method` jest tablicą tras. Potok `websocket` obsługuje
zdarzenia jednej ścieżki WebSocket, a `cert` i `key` przełączają serwer na
HTTPS. Rozmiary, połączenia, żądania z jednego adresu na minutę oraz czas
żądania i handlera są ograniczone, a serwer kończy pracę czysto po anulowaniu
wykonania, po `duration` albo po `max_requests` odpowiedziach.

`ws.connect` jest klientem: łączy się z adresem `ws://` lub `wss://`, wysyła
wiadomości z `send`, czeka na `receive` wiadomości i zwraca każdą jako rekord.

Oba polecenia są wymienione wśród skutków nieodwracalnych, ponieważ tego, co
wysyłają, nie można cofnąć.

<a id="platform-differences"></a>

## Różnice między platformami

| Polecenie | Linux | macOS | Windows |
|---|---|---|---|
| `http.request`, `http.download` | identyczne zachowanie | identyczne zachowanie | identyczne zachowanie |
| `http.serve`, `ws.connect` | identyczne zachowanie | identyczne zachowanie | identyczne zachowanie |
| `network.ping` | echo ICMP przez system | echo ICMP przez system | echo ICMP przez API systemu |
| `network.resolve` | resolver systemu albo host w `server` | tak samo | tak samo |
| `network.interfaces` | interfejsy systemu | interfejsy systemu | adaptery systemu |
| `net.tcp`, `net.udp` | identyczne zachowanie | identyczne zachowanie | identyczne zachowanie |

Polecenia zgłaszają następujące błędy:

| Kod | Znaczenie |
|---|---|
| `E_NETWORK` | Niepowodzenie rozwiązywania nazwy, połączenia, TLS, proxy, przekierowania, uzgadniania WebSocket lub protokołu. |
| `E_IN_USE` | Adres `http.serve` jest używany przez inny program. |
| `E_HASH_MISMATCH` | Skrót pobranego pliku różni się od `hash`. |
| `E_TIMEOUT` | Upłynął `timeout` polecenia lub programu. |
| `E_CANCELLED` | Wykonanie zostało anulowane. |

Wartość domyślna `timeout` polecenia `http.download` to `300s`, dłużej niż
domyślny limit czasu programu. Gdy program nie ustawia `timeout`, jego limit
jest podnoszony do najdłuższego jawnego limitu jego poleceń.

<a id="external-programs"></a>

## Programy zewnętrzne

Żadne polecenie grupy nie uruchamia programu. Grupa nie ma znacznika [X], [P]
ani [U].

<a id="examples"></a>

## Przykłady

Wysłanie żądania i sprawdzenie, że nadeszła dokładnie jedna odpowiedź:

```nurt example
http.request "https://api.example.com/health" |> assert count: 1
```

Sprawdzenie, że status oznacza powodzenie. Status 400 lub wyższy kończy
niepowodzeniem `assert`, a nie żądanie:

```nurt example
http.request "https://example.com/health" |> assert all: status < 400
```

Odczyt strony jako Markdown:

```nurt example
http.request "https://example.com/docs" as: markdown
```

Wysłanie JSON metodą `post`:

```nurt example
http.request "https://example.com/api/items" method: post json: {name: "demo"}
```

Pobranie pliku i weryfikacja jego skrótu:

```nurt example
http.download "https://example.com/a.tar.gz" "/home/user/dl/a.tar.gz" hash: "sha256:e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
```

Pomiar trzech czasów odpowiedzi hosta:

```nurt example
network.ping "example.com" count: 3
```

Rozwiązanie serwerów poczty domeny:

```nurt example
network.resolve "example.com" type: mx
```

Wylistowanie interfejsów, które są włączone:

```nurt example
network.interfaces |> filter up |> select name addresses
```

Udostępnienie katalogu na adresie pętli zwrotnej przez dziesięć minut:

```nurt example
http.serve 8080 root: "/home/user/www" duration: 10m
```

Wysłanie wiadomości do serwera WebSocket i oczekiwanie na jedną odpowiedź:

```nurt example
ws.connect "ws://localhost:8080/ws" send: "hello" receive: 1
```

<a id="related"></a>

## Powiązane

[Grupa schedule](schedule.md) uruchamia żądania i pobierania o ustalonych
porach. [Grupa system](system.md) wylicza porty i procesy, które je
utrzymują.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
