---
command: code.languages
group: code
summary: Wyświetla obsługiwane języki wraz z rozszerzeniami plików, wersjami gramatyk i stanem serwera języka.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/code.languages.md -->
<!-- Responsibility:   Documents code.languages.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# code.languages

<a id="synopsis"></a>

## Składnia

```text
code.languages
```

<a id="description"></a>

## Opis

Wyświetla jeden rekord `language` dla każdego języka z wbudowaną gramatyką,
w kolejności rejestru gramatyk, a następnie języki, które mają wyłącznie
skonfigurowany serwer języka, w kolejności alfabetycznej.

Pola serwera pochodzą z puli serwerów języka. Polecenie nie uruchamia serwerów
i nie czeka na żądania w toku, więc odpowiada, gdy inne polecenia korzystają
z serwerów. Serwer jest zgłaszany jako znaleziony, gdy jego program znajduje
się w `PATH`, a `code.servers_allow` na niego zezwala. Bez puli serwerów pole
`server` podaje skonfigurowany program, a `server_found` ma wartość `false`.
`server` to program, który Nurt uruchamia; `server_name` to nazwa, którą
działający serwer podaje w odpowiedzi na `initialize`, na przykład `Pyright`
dla programu `pyright-langserver` albo `basedpyright` dla
`basedpyright-langserver`. Serwer, który nie działa albo nie podaje nazwy, nie
ma pola `server_name`.

Nurt kończy uruchomione przez siebie serwery języka, gdy są nieużywane przez
`code.server_idle` (domyślnie `10m`), gdy katalog główny projektu serwera
przestaje istnieć oraz gdy proces Nurt się kończy. Serwer otrzymuje `shutdown`
i `exit`; serwer, który się nie zakończy, jest następnie zatrzymywany
sygnałem.

<a id="parameters"></a>

## Parametry

Polecenie nie ma parametrów.

<a id="input-and-output"></a>

## Wejście i wyjście

| Postać | Wejście | Wyjście |
|---|---|---|
| domyślna | `none` | `language` |

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `source` |
| Skutek | `read` |
| Odwracalność | `read` |
| Implementacja | `builtin` |

<a id="examples"></a>

## Przykłady

Wyświetlenie każdego języka.

```nurt example
code.languages
```

Wyświetlenie języków, których serwer jest zainstalowany.

```nurt example
code.languages |> filter server_found
```

Pokazanie działających serwerów wraz z ich katalogami głównymi.

```nurt example
code.languages |> filter server_running |> select language server server_name server_pid server_root
```

<a id="errors"></a>

## Błędy

Polecenie nie zgłasza własnych błędów.

<a id="related"></a>

## Powiązane

`code.diagnostics`, `code.rename`, klucze konfiguracji `code.servers`,
`code.servers_allow`, `code.max_servers`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
