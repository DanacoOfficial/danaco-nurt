---
command: ws.connect
group: network
summary: Łączy się z serwerem WebSocket, wysyła wiadomości i zwraca wiadomości, które serwer odsyła.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/ws.connect.md -->
<!-- Responsibility:   Documents ws.connect.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# ws.connect

<a id="synopsis"></a>

## Składnia

```text
ws.connect <url> [name: value]...
```

<a id="description"></a>

## Opis

`ws.connect` jest klientem WebSocket (RFC 6455). Łączy się z `url`, wykonuje
uzgadnianie, wysyła wiadomości z `send` po kolei, czeka na `receive` wiadomości
serwera, zamyka połączenie kodem 1000 i zwraca każdą odebraną wiadomość jako
rekord. Jest to wymiana, którą program w Node.js wykonuje przez
`new WebSocket(url)` albo pakiet `ws`.

`url` ma schemat `ws` lub `wss`; domyślne porty to 80 i 443. `wss` weryfikuje
certyfikat serwera względem głównych certyfikatów systemu, a gdy podano `ca`,
także względem certyfikatów z tego pliku PEM. Adres z nazwą użytkownika lub
hasłem jest odrzucany: poświadczenia podaje się w `headers`, na przykład
`{authorization: "Bearer ..."}`.

`send` to jedna wiadomość albo lista wiadomości. Tekst jest wysyłany jako ramka
tekstowa, bajty jako ramka binarna. `receive` to liczba wiadomości, na które
polecenie czeka po wysłaniu wszystkiego; z `0` tylko wysyła. Ramki ping serwera
są potwierdzane, a ramki pong pomijane; żadne nie liczy się jako wiadomość.
Wiadomości podzielone na fragmenty są składane, a wiadomość większa niż
`max_message` kończy wymianę błędem.

Cała wymiana, od połączenia do ostatniej wiadomości, jest ograniczona przez
`timeout`. Gdy w tym czasie nadejdzie mniej niż `receive` wiadomości, polecenie
kończy się `E_TIMEOUT`, a komunikat podaje, ile ich nadeszło. Gdy serwer zamknie
połączenie pierwszy, wynik kończy się rekordem typu `close`, a polecenie kończy
się powodzeniem z wiadomościami, które nadeszły wcześniej.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `url` | `text` | wymagany | Adres serwera, ws:// lub wss://. |
| `send` | `text \| bytes \| list<text>` | brak | Wiadomość lub wiadomości do wysłania: tekst jako ramka tekstowa, bajty jako ramka binarna. |
| `receive` | `int` | `1` | Liczba wiadomości, na które polecenie czeka po wysłaniu; 0 tylko wysyła. |
| `timeout` | `duration` | `10s` | Limit czasu całej wymiany. |
| `headers` | `map<text>` | brak | Nagłówki żądania uzgadniania, na przykład Authorization. |
| `protocol` | `text` | brak | Podprotokół, o który polecenie prosi. |
| `max_message` | `size` | `1mib` | Największa odbierana wiadomość. |
| `ca` | `path` | brak | Plik PEM z certyfikatami, którym ufa się oprócz głównych certyfikatów systemu; tylko dla wss. |

`headers` nie może ustawiać `Host`, `Upgrade`, `Connection` ani nagłówków
`Sec-WebSocket-*`, które ustawia samo uzgadnianie. Wartości `headers` są
tajne: raport ich nie pokazuje.

<a id="input-and-output"></a>

## Wejście i wyjście

| Postać | Wejście | Wyjście |
|---|---|---|
| domyślna | `none` | `map` |

Jeden rekord `map` na odebraną wiadomość:

| Pole | Zawartość |
|---|---|
| `index` | Numer wiadomości, od 1. |
| `type` | `text`, `binary` lub `close`. |
| `data` | Tekst wiadomości tekstowej, zawartość wiadomości binarnej w base64 albo powód zamknięcia. |
| `code` | Tylko z `close`: kod statusu serwera, 1005, gdy nie wysłał żadnego. |
| `url` | Adres w postaci użytej przez polecenie. |

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `change` |
| Skutek | `external` |
| Odwracalność | `irreversible` |
| Implementacja | `builtin` |
| Warunki odwracalności | Wysłanych wiadomości nie można cofnąć; połączenie jest wymienione wśród skutków nieodwracalnych. |

Sprawdzenie statyczne zgłasza adres jako cel sieciowy (`ws` lub `wss`) i
oznacza polecenie jako czekające.

<a id="examples"></a>

## Przykłady

Wysłanie jednej wiadomości i odczyt odpowiedzi:

```nurt example
ws.connect "ws://localhost:8080/ws" send: "hello"
```

Wysłanie dwóch wiadomości i zachowanie dwóch odpowiedzi:

```nurt example
ws.connect "ws://localhost:8080/ws" send: ["subscribe", "ping"] receive: 2 timeout: 5s
```

Tylko wysłanie, bez czekania na odpowiedź:

```nurt example
ws.connect "wss://example.org/events" send: "start" receive: 0
```

Uwierzytelnienie nagłówkiem i prośba o podprotokół:

```nurt example
ws.connect "wss://example.org/stream" headers: {authorization: "Bearer token"} protocol: "json" receive: 3
```

Odczyt samych danych wiadomości:

```nurt example
ws.connect "ws://localhost:8080/ws" send: "list" receive: 5 |> select data
```

Zaufanie urzędowi certyfikacji prywatnego serwera:

```nurt example
ws.connect "wss://intranet.example.org/ws" ca: "/home/user/tls/ca.pem" send: "status"
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_MISSING_PARAM` | Brakuje `url`. | Podaj adres. |
| `E_INVALID_VALUE` | `url` nie jest adresem `ws` ani `wss`, ma poświadczenia albo nie ma hosta; `receive` lub `max_message` jest poza zakresem; `timeout` wynosi zero; `headers` ustawia nagłówek uzgadniania albo nieprawidłowy nagłówek; `protocol` nie jest nazwą. | Popraw wartość zgodnie z opisem w komunikacie. |
| `E_TYPE` | Parametr ma wartość innego typu. | Podaj wartość typu z tabeli. |
| `E_FORMAT` | `ca` nie zawiera certyfikatu PEM. | Podaj plik PEM z co najmniej jednym certyfikatem. |
| `E_NETWORK` | Nie można rozwiązać nazwy hosta ani się połączyć, uzgadnianie TLS się nie powiodło, serwer nie przyjmuje przełączenia (komunikat podaje jego odpowiedź) albo serwer łamie protokół. | Sprawdź adres, certyfikat i serwer. |
| `E_TIMEOUT` | Wymiana nie zakończyła się w ramach `timeout`; komunikat podaje, ile wiadomości nadeszło. | Zwiększ `timeout` albo poproś o mniej wiadomości. |
| `E_CANCELLED` | Wykonanie zostało anulowane. | Uruchom polecenie ponownie. |

<a id="related"></a>

## Powiązane

`http.serve`, `http.request`, `select`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
