---
command: net.udp
group: network
summary: Wysyła jeden datagram UDP i odczytuje jedną odpowiedź albo czeka na jeden datagram i odpowiada na niego.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/net.udp.md -->
<!-- Responsibility:   Documents net.udp.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# net.udp

<a id="synopsis"></a>

## Składnia

```text
net.udp [<host>] <port> [name: value]...
```

<a id="description"></a>

## Opis

`net.udp` wykonuje jedną wymianę datagramów i zwraca jeden rekord `map`.
Zastępuje `/dev/udp/HOST/PORT` basha oraz `System.Net.Sockets.UdpClient`
PowerShella, z takim samym zachowaniem w każdym systemie.

Jako klient polecenie wysyła `send` jako jeden datagram na `host` i `port` i
czeka na jeden datagram odpowiedzi. Z `listen: true` wiąże adres `host`
(`127.0.0.1`, gdy go brak) i `port`, czeka na jeden datagram i, gdy podano
`send`, odpowiada nim nadawcy; port `0` wiąże dowolny wolny port, który
wskazuje pole `local` wyniku.

`receive: none` nie czyta odpowiedzi. `all` i `line` czytają jeden datagram;
datagram dłuższy niż `max_bytes` jest obcinany, a rekord ma `truncated: true`.
Datagram, który nie nadejdzie w czasie `timeout`, nie jest błędem klienta:
rekord nie ma danych i ma `timed_out: true`, ponieważ UDP nie zgłasza utraty
datagramu. Serwer, który nie otrzyma datagramu w czasie `timeout`, kończy się
błędem `E_TIMEOUT`.

Rekord ma pola `protocol` (`udp`), `peer` i `local`, `sent` i `received`
(bajty), `data`, `utf8`, `truncated`, `timed_out` i `elapsed`, jak dla
`net.tcp`. Wysłanego datagramu nie można cofnąć, więc polecenie jest skutkiem
zewnętrznym, wymienionym wśród skutków nieodwracalnych.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `port` | `int` | wymagany | Port UDP od 1 do 65535; z listen 0 wiąże dowolny wolny port. |
| `host` | `text` | none | Nazwa hosta lub adres, na który datagram jest wysyłany; z listen lokalny adres do związania (127.0.0.1, gdy go brak). |
| `send` | `text \| path` | none | Bajty datagramu: tekst albo zawartość pliku. |
| `listen` | `bool` | `false` | Czeka na jeden datagram i odpowiada jego nadawcy za pomocą send, zamiast wysyłać pierwszy. |
| `receive` | `enum(all\|line\|none)` | `all` | Czy datagram odpowiedzi jest odczytywany: all i line czytają jeden datagram, none nie czyta niczego. |
| `max_bytes` | `size` | `1mib` | Największa liczba zachowanych bajtów datagramu; wynik jest oznaczany jako obcięty po jej przekroczeniu. |
| `timeout` | `duration` | `10s` | Czas oczekiwania na datagram; bez odpowiedzi wynik jest oznaczany jako timed_out. |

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
| Warunki odwracalności | Wysłanego datagramu nie można cofnąć; wymiana jest wymieniona wśród skutków nieodwracalnych. |

<a id="examples"></a>

## Przykłady

Zapytanie usługi czasu o jej odpowiedź:

```nurt example
net.udp "192.0.2.123" 123 send: "ping" timeout: 2s |> select received
```

Wysłanie datagramu bez oczekiwania na odpowiedź:

```nurt example
net.udp "192.0.2.50" 514 send: "<14>app: started" receive: none
```

Oczekiwanie na jeden datagram i odpowiedź na niego:

```nurt example
net.udp port: 9999 listen: true send: "ack" |> select data
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_MISSING_PARAM` | Brak `port` albo nie podano ani `host`, ani `listen: true`. | Podaj port i host. |
| `E_INVALID_VALUE` | `port` leży poza zakresem od 0 do 65535, `port` 0 użyto bez `listen` albo `receive` nie jest `all`, `line` ani `none`. | Popraw wartość. |
| `E_NETWORK` | Nie można rozwiązać nazwy, związać adresu ani wysłać datagramu. | Sprawdź adres, port i zaporę. |
| `E_TIMEOUT` | Serwer nie otrzymał datagramu w czasie `timeout`. | Zwiększ `timeout`. |
| `E_NOT_FOUND` | Nie można odczytać pliku podanego jako `send`. | Podaj istniejący plik albo tekst. |
| `E_CANCELLED` | Wykonanie zostało anulowane. | Uruchom polecenie ponownie. |

<a id="related"></a>

## Powiązane

`net.tcp`, `network.resolve`, `network.ping`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
