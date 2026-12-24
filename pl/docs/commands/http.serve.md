---
command: http.serve
group: network
summary: Udostępnia pliki statyczne, żądania obsługiwane potokami i wiadomości WebSocket przez HTTP lub HTTPS, dopóki serwer nie zostanie zatrzymany.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/http.serve.md -->
<!-- Responsibility:   Documents http.serve.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# http.serve

<a id="synopsis"></a>

## Składnia

```text
http.serve <port> [name: value]...
```

<a id="description"></a>

## Opis

`http.serve` nasłuchuje na `host` i `port` i odpowiada na żądania HTTP/1.1, dopóki
nie zostanie zatrzymane. Jest odpowiednikiem serwera, który program w Node.js
buduje przez `http.createServer` i pakiet `ws`, z odpowiedziami zapisanymi jako
potoki.

Żądanie jest obsługiwane w tej kolejności:

1. Żądanie `GET` lub `HEAD` o plik w katalogu `root` jest obsługiwane plikiem.
   Żądanie o katalog z ukośnikiem na końcu jest obsługiwane jego plikiem
   `index`, a bez ukośnika przekierowaniem (`301`) na ścieżkę z ukośnikiem.
   Typ pliku wynika z jego rozszerzenia, odpowiedź ma nagłówek `ETag` i
   respektuje `If-None-Match` przez `304`. Ścieżka z `..`, ścieżka wychodząca
   z `root` przez dowiązanie, plik ukryty (nazwa zaczynająca się od kropki) i
   nazwa z odwrotnym ukośnikiem lub dwukropkiem nigdy nie są udostępniane; takie
   żądanie trafia dalej do potoku `handler`.
2. Żądanie o punkt końcowy WebSocket `ws_path`, które prosi o przełączenie
   połączenia, trafia do potoku `websocket`.
3. Każde inne żądanie trafia do potoku `handler`. Bez `handler` odpowiedzią jest
   `404`.

**Potok `handler`.** Działa raz na żądanie, z jednym rekordem wejściowym rodzaju
`serve_request`:

| Pole | Typ | Zawartość |
|---|---|---|
| `method` | `text` | Metoda wielkimi literami. |
| `path` | `text` | Ścieżka bez zapytania, z odkodowanymi znakami procentowymi. |
| `target` | `text` | Cel żądania w postaci wysłanej. |
| `query` | `map<text>` | Parametry zapytania; powtórzona nazwa zachowuje ostatnią wartość. |
| `headers` | `map<text>` | Nagłówki według nazwy małymi literami; powtórzone nagłówki są łączone przez `, `. |
| `body` | `text` | Treść jako tekst albo `null`, gdy nie jest poprawnym UTF-8. |
| `size` | `int` | Długość treści w bajtach. |
| `json` | `any` | Treść sparsowana jako JSON, gdy `Content-Type` wskazuje JSON i treść jest poprawna; w przeciwnym razie `null`. |
| `remote` | `text` | Adres klienta. |
| `version` | `text` | Wersja protokołu. |
| `secure` | `bool` | `true` przez HTTPS. |

Pierwszy rekord zwrócony przez potok jest odpowiedzią, gdy ma jedno z pól
`status`, `body`, `json`, `file`, `headers`, `content_type` lub `location`:

| Pole | Znaczenie |
|---|---|
| `status` | Status od 200 do 599; domyślnie 200, a z `location` 302. |
| `body` | Tekst lub bajty wysyłane bez zmian. |
| `json` | Dowolna wartość wysyłana jako JSON z typem `application/json`. |
| `file` | Ścieżka bezwzględna pliku, przesyłana strumieniowo z typem wynikającym z rozszerzenia. |
| `headers` | Mapa nagłówków odpowiedzi; wartością jest tekst, liczba albo `bool`. |
| `content_type` | Wartość nagłówka `Content-Type`. |
| `location` | Wartość nagłówka `Location`. |

Co najwyżej jedno z `body`, `json` i `file` jest podane. Rekordy bez żadnego z
tych pól są odpowiedzią w postaci tablicy JSON. Potok, który nie zwraca rekordu,
odpowiada `404`, więc `filter` po ścieżce wyznacza trasę: żądanie, którego nie
przejmuje żaden potok, nie zostaje znalezione. Odpowiedź, której nie da się
utworzyć, na przykład `status` równy 99, treść większa niż `max_response` albo
`file`, którego nie da się otworzyć, kończy się odpowiedzią `500` z tekstem
`internal server error`; przyczyna, która może zawierać ścieżkę lokalną,
trafia do zdarzenia dziennika i do `last_error`, nigdy do klienta.

**Potok `websocket`.** Działa dla każdego zdarzenia połączenia WebSocket na
`ws_path`, z polami `type`, `data`, `path`, `remote` i `connection` (numer
połączenia). `type` to `open`, gdy uzgadnianie jest zakończone, `text` lub
`binary` dla wiadomości (`data` to tekst albo zawartość w base64) i `close`, gdy
połączenie się kończy. Każdy rekord zwrócony przez potok jest wysyłany do
klienta: `text` wysyła wiadomość tekstową, `json` wysyła wartość jako tekst JSON,
`binary` wysyła zawartość base64 jako wiadomość binarną, `close: true` zamyka
połączenie z kodem `code` (domyślnie 1000) i powodem `reason`, a rekord bez
żadnego z tych pól jest wysyłany jako tekst JSON. Potok, który kończy się
błędem, zamyka połączenie kodem 1011.

Potok działa dla zdarzenia `open` tak samo jak dla wiadomości: rekordy zwrócone
dla `open` są pierwszymi wiadomościami, które otrzymuje klient, więc potok
odpowiadający tylko na wiadomości zaczyna się od `filter type == "text"`.
Rekordy zwrócone dla `close` nie są wysyłane, ponieważ połączenie jest już
zakończone.

**Nazwy pól w potokach.** Rekord wejściowy potoku `handler` jest rodzaju
`serve_request`, potoku `websocket` rodzaju `serve_message`, a potoku
`on_listen` rodzaju `serve_listen`; katalog wskazuje te rodzaje, więc pola
odczytywane przez potok, ich typy, nazwy poleceń i parametry są sprawdzane
przed startem serwera. Pole, którego rekord nie ma (`filter colour == "red"`),
kończy wywołanie błędem `E_UNKNOWN_FIELD`, a serwer nie startuje. Potok, który
zaczyna się od źródła, takiego jak `evaluate`, nie odczytuje rekordu
wejściowego i nie jest względem niego sprawdzany. Sprawdzany jest tylko
pierwszy segment ścieżki: klucze `headers`, `query` i `json` pochodzą
z żądania, więc `headers.authorization`, `query.page` i `json.name` są
przyjmowane. Myślnik połączony ze słowami po obu stronach za ścieżką jest
częścią klucza, tak samo na liście pól i w wyrażeniu:
`select headers.content-type` i `filter headers.content-type == "x"`
odczytują nagłówek `content-type`. Odejmowanie zapisuje się ze spacjami
(`size - 1`). Klucz można też zapisać po kropce jako tekst w cudzysłowie albo
w nawiasach kwadratowych: `filter headers."content-type" ~ /json/` lub
`filter headers["content-type"] ~ /json/`. Nazwy nagłówków są zapisane małymi
literami; nagłówek, którego żądanie nie ma, daje `null`.

**Potok `on_listen`.** Działa raz po związaniu adresu, z polami `address`,
`host`, `port`, `secure` i `url`. Z `port: 0` mówi programowi, jaki port wybrał
system. Działa obok serwera,
więc może wysyłać żądania do samego serwera; zwrócone rekordy są polem
`on_listen` wyniku. Gdy potok zawiedzie, serwer się zatrzymuje, a wywołanie kończy
się jego błędem; gdy serwer zatrzyma się pierwszy, potok zostaje anulowany.

**HTTPS.** `cert` i `key` wskazują pliki PEM z łańcuchem certyfikatów i kluczem
prywatnym. Serwer obsługuje TLS 1.2 i 1.3 oraz oferuje `http/1.1`. Plik bez
certyfikatu albo klucz, który do niego nie pasuje, zatrzymuje polecenie przed
rozpoczęciem nasłuchu.

**Limity.** Nagłówek żądania ma co najwyżej 32 kilobajty i 100 nagłówków. Treść
większa niż `max_body` dostaje `413`, zbyt duży nagłówek `431`, żądanie, które
nie nadeszło w `request_timeout`, `408`, a żądanie nieprawidłowe, także z
jednoczesnym `Content-Length` i `Transfer-Encoding`, `400`. Więcej niż
`max_connections` połączeń naraz dostaje `503`, a więcej niż `rate_limit`
żądań z jednego adresu w ciągu minuty dostaje `429` z `Retry-After`. Potok,
który działa dłużej niż `handler_timeout`, jest anulowany, a żądanie dostaje
`504`. Błąd potoku kończy się odpowiedzią `500` z tekstem `internal server
error`; komunikat błędu trafia do zdarzenia dziennika, nigdy do klienta.
Każde połączenie obsługuje jedno żądanie i kończy się nagłówkiem `Connection:
close`.

**Jeden potok naraz.** Odczyt, zapis i przesyłanie plików działają równolegle,
ale potoki jednego wywołania działają jeden po drugim, w wątku polecenia.
Wolny handler opóźnia pozostałe; `handler_timeout` ogranicza to opóźnienie.

**Zatrzymanie.** Polecenie działa, dopóki wykonanie nie zostanie anulowane,
nie minie `duration` albo nie zostanie zapisanych `max_requests` odpowiedzi.
Następnie odmawia nowych połączeń, kończy żądania w toku przez najwyżej pięć
sekund i zamyka resztę. Anulowane wykonanie kończy się `E_CANCELLED` lub
`E_TIMEOUT` po zatrzymaniu serwera. W przeciwnym razie wynikiem jest jeden
rekord z licznikami przebiegu.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `port` | `int` | wymagany | Port nasłuchu, od 0 do 65535; 0 pozwala systemowi wybrać wolny port. |
| `host` | `text` | `"127.0.0.1"` | Nazwa hosta lub adres do związania; 127.0.0.1 przyjmuje tylko połączenia lokalne. |
| `root` | `path` | brak | Katalog plików statycznych, udostępnianych dla żądań GET i HEAD. |
| `index` | `text` | `"index.html"` | Plik udostępniany dla żądania o katalog. |
| `handler` | `pipeline` | brak | Potok odpowiadający na pozostałe żądania; dostaje rekord żądania i zwraca odpowiedź. |
| `websocket` | `pipeline` | brak | Potok odpowiadający na zdarzenia punktu końcowego WebSocket: open, text, binary i close. |
| `ws_path` | `text` | `"/ws"` | Ścieżka punktu końcowego WebSocket. |
| `on_listen` | `pipeline` | brak | Potok uruchamiany raz, gdy serwer nasłuchuje; dostaje rekord adresu. |
| `cert` | `path` | brak | Łańcuch certyfikatów w formacie PEM; razem z key przełącza serwer na HTTPS. |
| `key` | `path` | brak | Klucz prywatny w formacie PEM. |
| `max_body` | `size` | `1mib` | Największa treść żądania; większa dostaje 413. |
| `max_response` | `size` | `16mib` | Największa treść odpowiedzi, jaką może zwrócić potok; pliki są przesyłane strumieniowo i nie podlegają limitowi. |
| `max_message` | `size` | `1mib` | Największa wiadomość WebSocket. |
| `max_connections` | `int` | `256` | Połączenia obsługiwane jednocześnie; kolejne dostają 503. |
| `rate_limit` | `int` | `0` | Żądania jednego adresu na minutę; 0 oznacza brak limitu, żądania ponad limit dostają 429. |
| `request_timeout` | `duration` | `30s` | Czas, w którym żądanie musi nadejść, a odpowiedź musi zostać zapisana. |
| `handler_timeout` | `duration` | `30s` | Czas, przez jaki potok może działać dla jednego żądania lub wiadomości; żądanie ponad ten czas dostaje 504. |
| `headers` | `map<text>` | brak | Nagłówki dodawane do każdej odpowiedzi, która ich nie ustawia. |
| `max_requests` | `int` | `0` | Liczba odpowiedzi, po której serwer się zatrzymuje; 0 oznacza brak limitu. |
| `duration` | `duration` | brak | Czas, po którym serwer się zatrzymuje. |

Wymagane jest co najmniej jedno z `root`, `handler` i `websocket`. `cert` i
`key` podaje się razem. Odpowiedzi zawsze mają `X-Content-Type-Options:
nosniff`, chyba że `headers` lub potok ustawia inną wartość.

<a id="input-and-output"></a>

## Wejście i wyjście

| Postać | Wejście | Wyjście |
|---|---|---|
| domyślna | `none` | `map` |

Wynikiem jest jeden rekord `map`:

| Pole | Zawartość |
|---|---|
| `url` | Adres, na którym serwer nasłuchiwał, na przykład `http://127.0.0.1:8080`. |
| `address`, `port`, `secure` | Związany adres, jego port i informacja, czy serwer używał TLS. |
| `stopped` | Powód zatrzymania: `max_requests`, `duration` lub `closed`. |
| `elapsed_ms` | Czas działania serwera w milisekundach. |
| `requests` | Odczytane żądania, razem z uzgadnianiem WebSocket. |
| `static_files` | Żądania obsłużone plikiem z `root`. |
| `handled` | Żądania obsłużone potokiem `handler`. |
| `failures` | Uruchomienia potoku zakończone błędem albo odpowiedzią, której nie da się utworzyć. |
| `last_error` | Żądanie lub zdarzenie, kod i komunikat ostatniego takiego błędu albo `null`; klient dostaje tylko `500`, więc przyczynę czyta się tutaj. |
| `rejected` | Połączenia i żądania odrzucone przez `max_connections` i `rate_limit`. |
| `websocket_connections`, `websocket_messages` | Otwarte połączenia WebSocket i odebrane wiadomości. |
| `on_listen` | Rekordy zwrócone przez potok `on_listen`; jest obecne, gdy wywołanie ma ten potok i skończył się on przed serwerem. |

Zdarzenia kosza poziomu `info` zgłaszają adres i zatrzymanie, poziomu `warn`
błędy potoków, a poziomu `debug` każde obsłużone żądanie. Trafiają do strumienia
zdarzeń wywołania.

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `change` |
| Skutek | `external` |
| Odwracalność | `irreversible` |
| Implementacja | `builtin` |
| Warunki odwracalności | Wysłanych odpowiedzi nie można cofnąć; adres nasłuchu jest wymieniony wśród skutków nieodwracalnych. |

Sprawdzenie statyczne zgłasza adres jako cel sieciowy (`http` lub `https`),
`root`, `cert` i `key` jako ścieżki oraz oznacza polecenie jako czekające. Pliki
w `root` są tylko odczytywane. Potok wywołania może zmieniać pliki, a te zmiany
trafiają do kosza jako skutki potoku.

<a id="examples"></a>

## Przykłady

Udostępnienie plików katalogu na adresie pętli zwrotnej:

```nurt example
http.serve 8080 root: "/home/user/www"
```

Odpowiedź na sprawdzenie stanu i udostępnienie reszty z katalogu:

```nurt example
http.serve 8080 root: "/home/user/www" handler: (filter path == "/health" |> select status: 200 body: "ok")
```

Odpowiedź JSON z nagłówkiem:

```nurt example
http.serve 8080 handler: (select status: 201 json: {created: true} headers: {server: "nurt"})
```

Przekierowanie każdego innego żądania i zatrzymanie po trzech odpowiedziach:

```nurt example
http.serve 8080 handler: (select location: "/docs") max_requests: 3
```

Odesłanie wiadomości tekstowych WebSocket na `/ws`:

```nurt example
http.serve 8080 websocket: (filter type == "text" |> select text: data)
```

Obsługa przez HTTPS na wszystkich adresach, z limitem 120 żądań na minutę dla
każdego klienta i nagłówkiem w każdej odpowiedzi:

```nurt example
http.serve 8443 host: "0.0.0.0" root: "/home/user/www" cert: "/home/user/tls/cert.pem" key: "/home/user/tls/key.pem" rate_limit: 120 headers: {server: "nurt"}
```

Wybór portu przez system i obsługa przez dziesięć minut:

```nurt example
http.serve 0 root: "/home/user/www" duration: 10m
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_MISSING_PARAM` | Brakuje `port`, nie podano żadnego z `root`, `handler` i `websocket` albo podano tylko jedno z `cert` i `key`. | Podaj brakujący parametr. |
| `E_INVALID_VALUE` | Rozmiar, liczba lub czas jest poza zakresem, `host` lub `index` jest nieprawidłowy, `ws_path` nie zaczyna się od `/` albo nagłówek z `headers` jest nieprawidłowy. | Popraw wartość zgodnie z opisem w komunikacie. |
| `E_TYPE` | Parametr ma wartość innego typu. | Podaj wartość typu z tabeli. |
| `E_FORMAT` | `cert` lub `key` nie zawiera elementu PEM albo klucz nie pasuje do certyfikatu. | Podaj pliki PEM jednego certyfikatu i jego klucza. |
| `E_NOT_FOUND` | `root` nie jest katalogiem. | Podaj istniejący katalog. |
| `E_IN_USE` | Adres jest już używany przez inny program. | Wybierz inny port albo `0`. |
| `E_PERMISSION` | System nie zezwala na adres, na przykład port poniżej 1024. | Wybierz wyższy port albo uruchom z uprawnieniami, których port wymaga. |
| `E_NETWORK` | Nie można rozwiązać nazwy hosta albo przygotować gniazda. | Sprawdź `host`. |
| `E_CANCELLED` | Wykonanie zostało anulowane; serwer się zatrzymał. | Uruchom polecenie ponownie, aby znów obsługiwać. |
| `E_TIMEOUT` | Upłynął limit czasu programu; serwer się zatrzymał. | Zwiększ limit czasu programu. |

<a id="related"></a>

## Powiązane

`ws.connect`, `http.request`, `http.download`, `filter`, `select`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
