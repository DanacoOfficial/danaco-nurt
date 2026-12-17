---
command: trash.purge
group: trash
summary: Zwalnia wpisy kosza i miejsce, które zajmują.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/trash.purge.md -->
<!-- Responsibility:   Documents trash.purge.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.12, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# trash.purge

## Składnia {#synopsis}

```text
trash.purge [name: value]...
```

## Opis {#description}

`trash.purge` natychmiast zwalnia wpisy kosza wraz z miejscem, które
zajmują ich dane. Bez `up_to` i `id` zwalniany jest każdy wpis wybranych
woluminów; `up_to` zwalnia wpisy do podanego numeru operacji włącznie; `id`
zwalnia dokładnie wymienione wpisy i zachowuje starsze.

Przypięte wpisy są zwalniane również: przypięcie chroni wpis przed wygaśnięciem
z powodu kroków, wieku i rozmiaru, a nie przed jawnym zwolnieniem. Operacja
obejmująca kilka woluminów jest zwalniana na wszystkich, aby żaden wpis nie
pozostał częściowo możliwy do cofnięcia.

Kosz woluminu jest wspólny dla kont i sesji, które do niego zapisują, a wybór
domyślny obejmuje każdy wpis wybranych woluminów, tak jak dotąd; zakres domyślny
jest zachowany, aby udokumentowane działanie polecenia się nie zmieniło. Podgląd
pokazuje, czyje wpisy obejmowałoby wywołanie (zob. niżej), więc czyszczenie wpisów
innych sesji jest widoczne przed jego wykonaniem. Zwolnienie obejmuje wpisy
wybrane w jego planie, więc wpis zatwierdzony między planem a zwolnieniem nie
jest zwalniany.

Zwolniony wpis przyjmuje stan `expired` z przyczyną `purge`; dla `history`
pozostaje znacznik usunięcia z jego metrykami. Zwalniane są wpisy zatwierdzone,
częściowe i cofnięte; wpisy już wygasłe, odzyskiwane lub uszkodzone nie są
zmieniane. Zwolnienie jest zapisywane w koszu audytu konta; nie tworzy wpisu
kosza i nie zużywa kroku.

Wywołanie usuwa też pliki blokad (`lock/<N>.lock`) wybranych woluminów, które nie
należą do żadnego wpisu i których żaden proces nie trzyma. Plik blokady młodszy niż
dziesięć minut jest zachowywany. Takie pliki nie zawierają danych; nie są wpisami,
nie są liczone w wyniku i nie mają znacznika. Przebieg wygasania, który działa na
początku programu, usuwa je również, najwyżej 512 na wolumin w jednym przebiegu.

## Parametry {#parameters}

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `volume` | `path \| enum(all)` | `all` | Wolumin, którego kosz jest czyszczony, albo wszystkie woluminy. |
| `up_to` | `int` | brak | Zwalnia wszystkie wpisy do tego numeru operacji włącznie. |
| `id` | `list<int>` | brak | Zwalnia tylko te wpisy, zachowując starsze. |

## Wejście i wyjście {#input-and-output}

| Postać | Wejście | Wyjście |
|---|---|---|
| domyślna | `none` | `effect` |

Rekord `effect` rodzaju `trash.purge` wymienia numery zwolnionych wpisów w
`after.released` i ich rozmiar logiczny w `after.bytes`; `summary.released`
zlicza je, a `irreversible` zawiera `purged`, gdy zwolniono co najmniej jeden
wpis.

Podgląd (`preview: true`) niczego nie zwalnia i zwraca plan w polu `after` rekordu
ze statusem `planned`, z tymi samymi licznikami, które wynik zawiera po zwolnieniu:

| Pole `after` | Zawartość |
|---|---|
| `entries` | Liczba wpisów, które wywołanie by zwolniło. |
| `first_op`, `last_op` | Zakres numerów operacji. |
| `oldest`, `newest` | Daty najstarszego i najnowszego wpisu. |
| `bytes` | Rozmiar logiczny, który zwolnienie uwalnia. |
| `pinned` | Ile z wpisów jest przypiętych. |
| `by_owner` | `entries` i `bytes` dla `own_session` (sesja wywołania), `other_sessions` (to samo konto, inna sesja lub brak zapisanej sesji) i `other_accounts` (inne konta współdzielące kosz woluminu). |
| `by_session`, `by_account` | `entries` i `bytes` dla każdej sesji i każdego konta. |
| `oldest_entries`, `largest_entries` | Do pięciu wpisów każdy, z `op`, `time`, `files`, `bytes`, `owner`, `session` i `pinned`. |
| `cannot_be_undone` | Numery operacji (co najwyżej 200), których po zwolnieniu nie można już cofnąć. |

`targets` rekordu jest liczbą wpisów. Znacznik `purged` w `irreversible` zawiera tę
samą liczbę i `detail`, który wskazuje zakres operacji i podział według właściciela
oraz stwierdza, że wpisy są usuwane na zawsze, a operacji nie można już cofnąć.
Wybór, który nie zawiera żadnego wpisu, daje `targets: 0` i brak znacznika.

## Skutek {#effect}

| Właściwość | Wartość |
|---|---|
| Kategoria | `log` |
| Skutek | `local` |
| Odwracalność | `irreversible` |
| Implementacja | `builtin` |

Zwolnionych wpisów nie można już cofnąć; wynik zawiera znacznik
nieodwracalności `purged`.

## Przykłady {#examples}

Zwolnij każdy wpis każdego woluminu:

```nurt example
trash.purge
```

Zwolnij wpisy do operacji 120 na woluminie projektu:

```nurt example
trash.purge volume: "/home/user/project" up_to: 120
```

Zwolnij dwa duże wpisy i zachowaj resztę:

```nurt example
trash.purge id: [131, 134]
```

## Błędy {#errors}

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_NOT_FOUND` | żaden wolumin kosza nie zawiera `volume` | pomiń `volume` albo wskaż ścieżkę na woluminie z koszem |
| `E_INVALID_VALUE` | podano jednocześnie `up_to` i `id` albo `id` nie wymienia żadnego wpisu | podaj jeden z nich |
| `E_IO` | nie można zmienić katalogu kosza | sprawdź uprawnienia katalogu kosza |

## Powiązane {#related}

`log.status`, `trash.limits`, `trash.pin`, `history`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
