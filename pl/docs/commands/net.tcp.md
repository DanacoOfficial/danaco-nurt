---
command: net.tcp
group: network
summary: Łączy się z portem TCP albo czeka na jedno połączenie, wysyła bajty i odczytuje odpowiedź.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/net.tcp.md -->
<!-- Responsibility:   Documents net.tcp.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# net.tcp

<a id="synopsis"></a>

## Składnia

```text
net.tcp [<host>] <port> [name: value]...
```

<a id="description"></a>

## Opis

`net.tcp` wykonuje jedną wymianę bajtów przez połączenie TCP i zwraca jeden
rekord `map`. Zastępuje `/dev/tcp/HOST/PORT` basha oraz
`System.Net.Sockets.TcpClient` PowerShella, z takim samym zachowaniem w każdym
systemie.

Jako klient polecenie łączy się z `host` i `port`, zapisuje `send` i odczytuje
odpowiedź. Z `listen: true` wiąże adres `host` (`127.0.0.1`, gdy go brak) i
`port`, czeka na jedno połączenie, odczytuje to, co przesyła druga strona, a
następnie zapisuje `send`; port `0` wiąże dowolny wolny port, który wskazuje
pole `local` wyniku.

`receive` wybiera, co jest odczytywane: `all` czyta, dopóki druga strona nie
zamknie połączenia, nie zostanie osiągnięty limit `max_bytes` albo nie upłynie
`timeout`; `line` czyta do pierwszego znaku przesunięcia wiersza; `none` nie
czyta niczego. Każde oczekiwanie kończy się z upływem `timeout`. Odczyt, który
osiągnie `timeout`, nie jest błędem: rekord zawiera dotychczas otrzymane dane
i `timed_out: true`. Dane ponad `max_bytes` nie są odczytywane, a rekord ma
`truncated: true`. Połączenie i oczekiwanie na połączenie, które osiągną
`timeout`, kończą się błędem `E_TIMEOUT`.

Rekord ma pola `protocol` (`tcp`), `peer` i `local` (adresy obu końców), `sent`
i `received` (bajty), `data` (otrzymane bajty jako tekst; bajty spoza UTF-8 są
zastępowane, a `utf8` ma wartość `false`), `truncated`, `timed_out` i
`elapsed`.

Wymiana wysyła bajty, których nie można cofnąć, więc polecenie jest skutkiem
zewnętrznym: jest wymienione wśród skutków nieodwracalnych, sprawdzenie
statyczne podaje host i port jako cel sieciowy, a w potoku mogą po nim stać
tylko etapy odczytujące rekordy.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `port` | `int` | wymagany | Port TCP od 1 do 65535; z listen 0 wiąże dowolny wolny port. |
| `host` | `text` | none | Nazwa hosta lub adres, z którym następuje połączenie; z listen lokalny adres do związania (127.0.0.1, gdy go brak). |
| `send` | `text \| path` | none | Bajty zapisywane do drugiej strony: tekst albo zawartość pliku. |
| `listen` | `bool` | `false` | Czeka na jedno połączenie, odczytuje żądanie, a potem wysyła, zamiast się łączyć. |
| `receive` | `enum(all\|line\|none)` | `all` | Co jest odczytywane od drugiej strony: wszystko do zamknięcia połączenia, jeden wiersz albo nic. |
| `max_bytes` | `size` | `1mib` | Największa liczba odczytanych bajtów; wynik jest oznaczany jako obcięty po jej przekroczeniu. |
| `timeout` | `duration` | `10s` | Limit czasu połączenia, oczekiwania na połączenie i odczytów; odczyt, który go osiągnie, kończy się z dotychczas otrzymanymi danymi. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Postać | Wejście | Wyjście |
|---|---|---|
| default | `none` | `map` |

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `change` |
| Skutek | `external` |
| Odwracalność | `irreversible` |
| Implementacja | `builtin` |
| Warunki odwracalności | Wysłanych bajtów nie można cofnąć; wymiana jest wymieniona wśród skutków nieodwracalnych. |

<a id="examples"></a>

## Przykłady

Odczyt powitania usługi:

```nurt example
net.tcp "mail.example.org" 25 receive: line |> select data
```

Wysłanie żądania i odczyt pierwszego wiersza odpowiedzi:

```nurt example
net.tcp "127.0.0.1" 6379 send: "PING\r\n" receive: line |> select data
```

Oczekiwanie na jedno połączenie na porcie i odpowiedź na nie, jak w małym serwerze:

```nurt example
net.tcp port: 8080 listen: true receive: line send: "ok\r\n" |> select data
```

Wysłanie zawartości pliku i zachowanie co najwyżej 4 KiB odpowiedzi:

```nurt example
net.tcp "192.0.2.10" 9000 send: "/home/user/payload.bin" max_bytes: 4kib
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_MISSING_PARAM` | Brak `port` albo nie podano ani `host`, ani `listen: true`. | Podaj port i host. |
| `E_INVALID_VALUE` | `port` leży poza zakresem od 0 do 65535, `port` 0 użyto bez `listen` albo `receive` nie jest `all`, `line` ani `none`. | Popraw wartość. |
| `E_NETWORK` | Nie można rozwiązać nazwy, połączenie zostało odrzucone lub zerwane albo nie można związać adresu. | Sprawdź adres, port i zaporę. |
| `E_TIMEOUT` | Połączenie lub oczekiwanie na połączenie nie zakończyło się w czasie `timeout`. | Zwiększ `timeout`. |
| `E_NOT_FOUND` | Nie można odczytać pliku podanego jako `send`. | Podaj istniejący plik albo tekst. |
| `E_CANCELLED` | Wykonanie zostało anulowane. | Uruchom polecenie ponownie. |

<a id="related"></a>

## Powiązane

`net.udp`, `http.request`, `network.resolve`, `network.ping`, `run`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
