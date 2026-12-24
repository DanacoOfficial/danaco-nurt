---
command: session.mark
group: session
summary: Nazywa bieżący punkt logu sesji, tak aby operacje po nim tworzyły zadanie, albo wymienia lub usuwa znaczniki.
since: 0.1.5
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/session.mark.md -->
<!-- Responsibility:   Documents session.mark.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# session.mark

<a id="synopsis"></a>

## Składnia

```text
session.mark [<name>] [name: value]...
```

<a id="description"></a>

## Opis

`session.mark` nadaje nazwę bieżącemu punktowi logu sesji. Operacje o numerze
większym niż najnowsza operacja w tej chwili tworzą zadanie, które otwiera
znacznik. `session.changes since: "name"`, `session.summary since: "name"` i
`undo since: "name"` działają wtedy na operacjach sesji po znaczniku, więc
zadanie można wymienić, podsumować i cofnąć jako całość bez zapamiętywania numeru.

Znacznik nie zajmuje numeru operacji, nie jest wpisem kosza i nie liczy się
jako krok. Jest przechowywany w małym pliku w katalogu stanu konta, po jednym
pliku na sesję, i przetrwa koniec procesu. Plik znaczników, który nie zmienił się
przez `session.ttl` (domyślnie 24 godziny), jest usuwany, gdy ustawiany jest
kolejny znacznik. Znaczniki należą do sesji: inna sesja ich nie widzi.

Znacznik ustawiony pod istniejącą nazwą przesuwa się do bieżącego punktu. Nazwa
ma do 64 znaków, nie zawiera znaków sterujących i nie jest liczbą, ponieważ
liczba podana w `since` jest numerem operacji. Sesja ma najwyżej 64 znaczniki.
`remove: true` usuwa znacznik i kończy się błędem `E_NOT_FOUND`, gdy go nie ma.
Bez `name` polecenie niczego nie zmienia i wymienia znaczniki sesji.

Wynikiem jest jeden rekord `effect`, którego pole `after` wymienia znaczniki sesji
po wywołaniu, każdy z `name`, `op` (najnowsza operacja w chwili ustawienia
znacznika) i `time`, a ustawiony znacznik w `mark`. Rekord `effect` nie podaje liczby celów, ponieważ znacznik nie jest wyborem
celów, więc tekst nie mówi, że nic nie dopasowano. Następujące po nim rekordy `row`
zawierają znacznik, który wywołanie ustawiło (`state` to `set`) lub usunęło (`state`
to `removed`), albo znaczniki sesji, gdy wywołanie nie podaje nazwy, każdy z `name`,
`op` i `time`. Pierwszy wiersz tekstu nazywa znacznik i operację, po której następuje
(`OK session.mark · refactor-config · after op 22101`). Wywołanie bez sesji kończy się
błędem `E_INVALID_VALUE`.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `name` | `text` | brak; wywołanie tylko wymienia znaczniki | Nazwa znacznika; nazwa niebędąca liczbą, do 64 znaków. |
| `remove` | `bool` | `false` | Usuwa znacznik zamiast go ustawiać. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Postać | Wejście | Wyjście |
|---|---|---|
| domyślna | `none` | `effect`, `row` |

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `log` |
| Skutek | `local` |
| Odwracalność | `reversible` |
| Implementacja | `builtin` |
| Warunki odwracalności | Znacznik jest usuwany przez remove; ponowne ustawienie znacznika pod tą samą nazwą przesuwa go. |

<a id="examples"></a>

## Przykłady

Oznaczenie początku zadania:

```nurt example
session.mark "refactor-config"
```

Wymienienie znaczników sesji:

```nurt example
session.mark
```

Usunięcie znacznika:

```nurt example
session.mark "refactor-config" remove: true
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_INVALID_VALUE` | wywołanie nie ma sesji, nazwa jest pusta, za długa, zawiera znaki sterujące lub jest liczbą albo sesja ma 64 znaczniki | ustaw opcję żądania `session` i podaj krótką nazwę, która nie jest liczbą |
| `E_NOT_FOUND` | `remove` wskazuje znacznik, którego sesja nie ma | wymień znaczniki za pomocą `session.mark` |
| `E_MISSING_PARAM` | `remove` ustawiono bez nazwy | podaj nazwę znacznika |
| `E_IO` | pliku znaczników nie można odczytać ani zapisać | sprawdź katalog stanu za pomocą `log.status` |

<a id="related"></a>

## Powiązane

`session.changes`, `session.summary`, `undo`, `history`, `trash.pin`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
