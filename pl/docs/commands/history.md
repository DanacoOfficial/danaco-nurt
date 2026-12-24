---
command: history
group: core
summary: Wyświetla operacje kosza.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/history.md -->
<!-- Responsibility:   Documents history.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# history

<a id="synopsis"></a>

## Składnia

```text
history [<id>] [name: value]...
```

<a id="description"></a>

## Opis

`history` wyświetla operacje zapisane w koszu konta, które należą do
bieżącej sesji, od najnowszej: kolejność wynika z numeru operacji (`id`,
malejąco), a nigdy z zegara ściennego, więc pozostaje monotoniczna, nawet gdy
zegar systemowy cofnie się. Odczyty, podglądy i nieudane operacje wycofane,
zanim zaczęły działać, nie mają wpisu i nie są wyświetlane.

Każda operacja ma stan:

| Stan | Znaczenie |
|---|---|
| `available` | operację można cofnąć |
| `partial` | można cofnąć tylko niektóre elementy: pozostałe zostały zwolnione, aby odzyskać miejsce na dysku, albo cofnięte pojedynczo |
| `undone` | operację cofnięto |
| `expired` | operacji nie można już cofnąć; jej metryki pozostają na liście |

Operacje wciąż zapisywane lub wycofywane nie są wyświetlane. Operacja, która nie
przeszła kontroli integralności, jest wyświetlana jako `expired`. Operacja poza
systemem plików, którą `undo` cofnęło programami odwrotnymi (`unmount`, `stop`,
`disable`, `sysctl.set`), jest wyświetlana jako `undone`, a operacja
nieodwracalna, która nie zostawiła niczego do przywrócenia (`restart`,
`disks.format`, `erase`), jako `expired` z `expired_by: irreversible`. Te stany są
nadawane przed filtrem `state` i przed kolejnymi etapami, więc `state: undone`
oraz `filter state == "undone"` wyświetlają taką operację, a `state: available`
jej nie wyświetla. `undo` bez numeru pomija oba rodzaje. Dziennik zapisuje te
stany we wpisie w chwili, gdy powstają; operacja zapisana przez wcześniejszą
wersję otrzymuje je z pliku operacji odwrotnych w katalogu stanu.

Filtry łączą się ze sobą. `path` wybiera operacje, które zmieniły plik,
porównując ścieżki tak, jak robi to wolumin (wielkość liter i normalizacja
Unicode na woluminach niewrażliwych na wielkość liter); operacje wygasłe nie
przechowują listy elementów i nigdy nie pasują do `path` ani `deleted`. Bez
`limit` wyświetlanych jest najwyżej 20 operacji.

Kosz jest wspólny dla wszystkich sesji konta. Bez `agent` i `all_sessions`
`history` wyświetla tylko operacje sesji, która wykonuje wywołanie.
`all_sessions: true` wyświetla operacje każdej sesji. `agent` wybiera operacje
jednej wskazanej sesji; sesja identyfikuje agenta, więc model może zapytać, co
zmienił dany agent, także po kompakcji lub utracie sesji. `agent`
i `all_sessions` wzajemnie się wykluczają; podanie obu kończy się błędem
`E_INVALID_VALUE`.

Dwa przypadki wyświetlają bez filtra sesji: wywołanie z `id` opisuje tę
operację niezależnie od jej sesji (jawne `agent` nadal obowiązuje), a żądanie,
które nie niesie identyfikatora sesji, wyświetla każdą sesję, tak jak robiło to
`history` przed wprowadzeniem domyślnej bieżącej sesji. Pole `session` każdego
rekordu pokazuje sesję, która zapisała operację; operacje zapisane bez sesji
są wyświetlane wyłącznie z `all_sessions: true`.

Przy `details: true` i `id` operacja, której nie ma w koszu albo która jest
wciąż zapisywana, kończy się błędem `E_LOG_NOOP` zamiast pustego wyniku.
Przy `details: true` każdy wyświetlany rekord zawiera także `items`, czyli cele
operacji; lista jest pusta dla operacji `expired`, a bez `details` pole jest
nieobecne.

Operacja `available` albo `partial`, która nie jest przypięta, pokazuje
`expires`, czyli najwcześniejszy czas, w którym limit wieku
(`nurt-trash.max_age`) spowoduje jej wygaśnięcie, tak że `undo` przestanie
działać; limit kroków, budżet rozmiaru i potrzeba miejsca mogą spowodować
wygaśnięcie wcześniej. Najnowsze operacje sesji, która się nie zakończyła
(`nurt-log.session_max_ops`, domyślnie 500), nie wygasają przez limity kroków i
wieku przed końcem sesji, czyli przed upływem `nurt-log.session_idle` od jej
najnowszej operacji: `expires` pokazuje późniejszy z dwóch czasów, limit wieku
albo koniec sesji. Przy limitach domyślnych (`24h` i `4h`) jest to czas limitu
wieku, 24 godziny po operacji, a każda kolejna operacja sesji może go tylko
przesunąć na później. Operacja `expired` pokazuje `expired_by`: `ops` (limit
kroków), `time` (limit wieku), `size` (budżet rozmiaru), `space` (wolne miejsce
dla innych programów), `purge` (`trash.purge`) albo `irreversible` (operacja
nieodwracalna, która nie zostawiła niczego do przywrócenia). Limity
przechowywania i stan
kosza raportuje `log.status`.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `id` | `int` | brak | Operacja do opisania. |
| `limit` | `int` | `20` | Liczba wyświetlanych operacji. |
| `state` | `enum(any\|available\|partial\|expired\|undone)` | `any` | Stan operacji do wyświetlenia. |
| `before` | `int` | brak | Wyświetla tylko operacje starsze od tej. |
| `since` | `int` | brak | Wyświetla tylko operacje nowsze od tej. |
| `path` | `path` | brak | Wyświetla tylko operacje, które dotknęły tego pliku. |
| `deleted` | `bool` | `false` | Wyświetla tylko operacje, które usunęły pliki. |
| `details` | `bool` | `false` | Dołącza zmiany i różnice każdej operacji. |
| `agent` | `text` | brak | Wyświetla tylko operacje zapisane przez tę sesję; sesja identyfikuje agenta. |
| `all_sessions` | `bool` | `false` | Wyświetla operacje każdej sesji; domyślnie wyświetlana jest tylko bieżąca sesja. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Postać | Wejście | Wyjście |
|---|---|---|
| domyślna | `none` | `operation` |

Każdy element `items` ma pola `path`, `action` (działanie na celu, na przykład
`create`, `modify` lub `rename`), `mode` (sposób przechowywania poprzedniej
zawartości, na przykład `clone` lub `none`), `before_hash` i `after_hash`
(nieobecne, gdy nie było zawartości), `undone` i `released`.

Postać tekstowa wyniku pokazuje kolumny `id`, `time`, `kind`, `state`, `files`,
`bytes` i `summary` oraz `items` przy `details: true`. Pozostałe pola operacji
(`action`, `irreversible`, `bulk`, `session`, `undo_of`, `redo_of`,
`undo_scope`, `ast_hash`, `manifest_sha256`, `chain` i `pinned`) pozostają w
postaci JSON i pojawiają się w tekście przy szczegółowości `detailed` albo gdy
żądanie wymienia je w `fields`.

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `log` |
| Skutek | `read` |
| Odwracalność | `read` |
| Implementacja | `builtin` |

<a id="examples"></a>

## Przykłady

Wyświetl najnowsze operacje bieżącej sesji:

```nurt example
history
```

Wyświetl najnowsze operacje każdej sesji:

```nurt example
history all_sessions: true
```

Wyświetl operacje jednej wskazanej sesji:

```nurt example
history agent: "agent-a"
```

Wyświetl operacje, które zmieniły jeden plik:

```nurt example
history path: "/home/user/app/main.go"
```

Opisz operację 18; wywołanie kończy się błędem, gdy operacji nie ma w koszu:

```nurt example
history 18 details: true
```

Wyświetl operacje, które usunęły pliki i nadal można je cofnąć:

```nurt example
history deleted: true state: available
```

Odpowiedź, która pomija rekordy, zawiera `more: next` w pierwszym wierszu oraz pole
`continuation`; polecenie `next` zwraca kolejną część bez ponownego uruchamiania
polecenia.

```text
OK history · shown 20 of 90 · more: next
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_LOG_NOOP` | przy `details: true` operacji `id` nie ma w koszu albo jest wciąż zapisywana | wyświetl operacje bez `id` |
| `E_INVALID_VALUE` | `limit` lub numer operacji jest mniejszy niż 1 | podaj liczbę co najmniej 1 |
| `E_INVALID_VALUE` | podano jednocześnie `agent` i `all_sessions` | podaj tylko jeden z nich |
| `E_IO` | nie można odczytać indeksu kosza | sprawdź katalog stanu konta |

<a id="related"></a>

## Powiązane

`undo`, `redo`, `log.status`, `trash.pin`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
