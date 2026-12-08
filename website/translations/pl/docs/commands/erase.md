---
command: erase
group: core
summary: Trwale usuwa pliki i drzewa katalogów bez zachowywania ich w koszu, po podglądzie i potwierdzeniu.
since: 0.1.5
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/erase.md -->
<!-- Responsibility:   Documents erase.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.8, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# erase

## Składnia {#synopsis}

```text
erase <path>... [name: value]...
entry |> erase [name: value]...
```

## Opis {#description}

`erase` usuwa pliki, dowiązania symboliczne i drzewa katalogów trwale. Nie
zachowuje tego, co usuwa: nic nie jest przenoszone do kosza i nic nie jest
kopiowane, więc miejsce na dysku jest zwalniane od razu, a drzewo złożone z
setek tysięcy plików jest usuwane z szybkością systemu plików. Użyj go do
opróżnienia zapełnionego dysku. Użyj `remove` dla wszystkiego, co ma pozostać
możliwe do odzyskania; `remove` zachowuje swoje cele w koszu, `undo`
przywraca je, a `erase` nie zmienia `remove`.

Ponieważ niczego nie można przywrócić, wywołanie ma dwa kroki, a silnik nie
przechowuje stanu między nimi.

1. **Podgląd.** Wywołanie bez `confirm` i każde wywołanie w trybie podglądu
   skanuje cele, wykonuje kontrole i niczego nie usuwa. Wywołanie bez `confirm`
   kończy się błędem `E_CONFIRM`, który zawiera liczby plików, katalogów i
   dowiązań, łączny rozmiar, największe wpisy, próbkę ścieżek, token, a w `fix`
   pełne wywołanie z `confirm`. `fix` wymienia cele pojedynczo, także dla
   programu, który otrzymuje je z `find`, dopóki jest ich co najwyżej 100; token
   jest ten sam, więc powtórzonym programem może być oryginał z dodanym
   `confirm`.
2. **Usunięcie.** Wywołanie z `confirm: "<token>"` skanuje cele ponownie i
   ponownie oblicza token. Token to pierwsze 16 cyfr szesnastkowych SHA-256
   kanonicznej listy celów, liczb plików, katalogów i dowiązań, łącznego
   rozmiaru, liczby wpisów w innych systemach plików i najnowszego znalezionego
   czasu modyfikacji. Gdy token się zgadza, cele są usuwane. Gdy zbiór zmienił
   się w międzyczasie, w liczbie, rozmiarze, najnowszym czasie modyfikacji albo
   celach, wywołanie ponownie kończy się błędem `E_CONFIRM`, niczego nie
   usuwa i podaje nowy token. Skanowanie jest powtarzane jeszcze raz
   bezpośrednio przed pierwszym usunięciem.

Brakujący cel jest liczony jako `missing` z `on_missing: skip`, a z
`on_missing: error` kończy się błędem `E_NOT_FOUND`. Gdy żaden cel nie zawiera
niczego do usunięcia, wywołanie nie wymaga potwierdzenia i zgłasza
`nothing_matched`.

### Kontrole

Te cele są odrzucane błędem `E_INVALID_VALUE` i nigdy nie są po cichu pomijane;
`problem` błędu wskazuje kontrolę, a nic nie jest usuwane.

| Problem | Odrzucany cel |
|---|---|
| `root` | korzeń systemu plików |
| `mount_point` | punkt montowania |
| `home` | katalog domowy konta i każdy katalog, który go zawiera |
| `system_path` | katalog systemowy i wszystko pod nim, tak jak definiuje je `system_path` raportu |
| `journal` | katalog stanu produktu, katalog, który go zawiera, ścieżka w katalogu o nazwie `.nurt`, `.nurt.trash`, `nurt.log`, `nurt.trash` lub `.nurt-rescue` oraz drzewo, które zawiera taki katalog |
| `relative_path` | ścieżka względna; kończy się błędem `E_PATH_RELATIVE` |

Dowiązania symboliczne i punkty połączenia nie są śledzone: dowiązanie jest
usuwane jako dowiązanie, a jego cel pozostaje. Z `one_filesystem: true`,
wartością domyślną, wpis pod celem, który leży w innym systemie plików, nie
jest usuwany; wywołanie zlicza takie wpisy w liczniku `other_filesystem` i
zgłasza je w jednej notatce `ignored`. Katalog, który zawiera taki wpis,
pozostaje wraz ze ścieżką prowadzącą do niego, a wszystko inne w nim jest
usuwane. Z `one_filesystem: false` drzewa są usuwane ponad granicami systemów
plików.

Usuwanie nie czyta zawartości plików i nie oblicza skrótów. Każde drzewo
katalogów jest jednym celem. Wpis, którego nie można usunąć albo którego z
braku uprawnień nie można odczytać, nie zatrzymuje pozostałych: reszta jest
usuwana, wpis i katalogi, które go zawierają, pozostają, a wywołanie zgłasza
`not_erased` w `summary` oraz notatkę `permission_denied_skipped` z liczbą i
próbką wpisów oraz przyczyn. Wpis, którego nie można odczytać, jest liczony jako
`unreadable` już w podglądzie, a token go obejmuje.

### Różnice względem `remove`

| | `remove` | `erase` |
|---|---|---|
| Zawartość | zachowana w koszu | niezachowana |
| `undo` | przywraca ją | kończy się błędem `E_LOG_NOOP` |
| Miejsce na dysku | niezwolnione do czyszczenia kosza | zwolnione od razu |
| Potwierdzenie | brak | podgląd i token |
| Chronione cele | zgłaszane jako godne uwagi skutki | odrzucane |
| Rekordy | `entry`, `line`, `match`, `item`, `node`, `job`, rejestr | `entry` |

### Kosz

Kosz zapisuje tylko operację: polecenie `erase`, cele, liczniki, rozmiar i
sesję. Wpis zawiera znacznik nieodwracalności `previous_content_not_kept` dla
każdego celu, z pełnym opisem, że zawartość celowo nie została zachowana.
Raport JSON i szczegółowość `detailed` zawierają te same znaczniki, po jednym
dla każdego celu; tekst pokazuje jeden wiersz z liczbą plików oraz
podsumowanie usuniętych plików i zwolnionych bajtów. `undo` tego wpisu
kończy się błędem `E_LOG_NOOP` z `problem` równym `not_kept_on_request`; nie
zgłasza powodzenia.

| Godny uwagi kod | Znaczenie |
|---|---|
| `ignored` | wpisy w innym systemie plików nie zostały usunięte z powodu `one_filesystem: true`; `count` podaje ich liczbę |
| `permission_denied_skipped` | wpisy, których nie można było usunąć; `detail` wymienia próbkę |
| `nothing_matched` | nie znaleziono niczego do usunięcia |

## Parametry {#parameters}

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `path` | `list<path>` | wymagany | Ścieżki bezwzględne do usunięcia w postaci źródłowej; katalogi są usuwane rekurencyjnie, a dowiązania jako dowiązania. |
| `confirm` | `text` | brak | Token potwierdzenia z podglądu tych samych celów; bez niego nic nie jest usuwane, a wywołanie zwraca E_CONFIRM z tokenem. |
| `one_filesystem` | `bool` | `true` | Nie przechodzi do innego systemu plików pod celem; wpisy w nim są pomijane i zliczane. |
| `on_missing` | `enum(skip\|error)` | `skip` | Zachowanie, gdy ścieżka nie istnieje. |

## Wejście i wyjście {#input-and-output}

| Postać | Wejście | Wyjście |
|---|---|---|
| `source` | `none` | `effect` |
| `stage` | `entry` | `effect` |

Rekord `effect` ma jedną zmianę `change` z akcją `delete` dla każdej usuniętej
jednostki; katalog usunięty wraz z zawartością ma flagę `recursive`. Podsumowanie
`summary` zlicza `erased` (jednostki), `files`, `directories`, `links`, `bytes`
(zwolnione), `missing`, `not_erased` i `other_filesystem`.

## Skutek {#effect}

| Właściwość | Wartość |
|---|---|
| Kategoria | `change` |
| Skutek | `local` |
| Odwracalność | `irreversible` |
| Implementacja | `builtin` |
| Warunki odwracalności | Usunięte pliki i katalogi nie są nigdzie zachowywane, a `undo` nie może ich przywrócić; kosz zapisuje tylko operację. |

## Przykłady {#examples}

Krok 1, podgląd. Nic nie jest usuwane; wywołanie kończy się błędem `E_CONFIRM`,
który zawiera liczby, największe wpisy, token oraz w `fix` wywołanie do
powtórzenia:

```nurt example
erase "/home/user/build-cache"
```

```text
DECISION erase · E_CONFIRM · 12 400 files · 310 dirs · 2.1gib · confirm: "3f9c1a7e52b04d68"
  sample (3) /home/user/build-cache/a.o · /home/user/build-cache/b.o · /home/user/build-cache/c.o
```

Pierwszy wiersz podaje liczby i token; komunikat błędu, wywołanie do powtórzenia
(`erase "/home/user/build-cache" confirm: "3f9c1a7e52b04d68"`) i największe wpisy są
polami błędu, które dają szczegółowość `detailed` i format `json`.

Krok 2, usunięcie, z tokenem z podglądu. Gdy zbiór się zmienił, wywołanie
ponownie kończy się błędem `E_CONFIRM` i podaje nowy token; nic nie jest
usuwane:

```nurt example
erase "/home/user/build-cache" confirm: "3f9c1a7e52b04d68"
```

Usunięcie plików wybranych przez `find`; token jest tym, który ten sam program
`find` podał bez `confirm`:

```nurt example
find "/home/user/scratch" glob: "*.tmp" |> erase confirm: "9a01c4d2e87b3f56"
```

Usunięcie drzewa ponad granicami systemów plików, z niepowodzeniem, gdy ścieżka
nie istnieje:

```nurt example
erase "/home/user/build-cache" one_filesystem: false on_missing: error confirm: "b7720de914ac05f1"
```

## Błędy {#errors}

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_CONFIRM` | brak `confirm` albo token nie zgadza się z celami w ich bieżącym stanie; nic nie zostało usunięte | powtórz wywołanie z tokenem z błędu, po przeczytaniu liczb |
| `E_INVALID_VALUE` | cel jest korzeniem, punktem montowania, katalogiem domowym, ścieżką systemową lub katalogiem kosza; `problem` wskazuje kontrolę | wskaż węższy cel |
| `E_PATH_RELATIVE` | ścieżka względna | podaj ścieżkę bezwzględną |
| `E_NOT_FOUND` | ścieżka nie istnieje przy `on_missing: error` | sprawdź ścieżkę lub użyj `on_missing: skip` |
| `E_MISSING_PARAM` | postać źródłowa nie ma ścieżki | podaj `path` |
| `E_TYPE` | rekord wejściowy, który nie jest `entry` | przekaż rekordy `list`, `find` lub `info` |
| `E_IO` | skanowanie katalogu nie powiodło się z przyczyny innej niż uprawnienia; nic nie zostało usunięte | sprawdź system plików i powtórz podgląd |
| `E_LOG_NOOP` | `undo` wpisu `erase`; `problem` to `not_kept_on_request` | przywróć z kopii zapasowej |

## Powiązane {#related}

`remove`, `undo`, `find`, `list`, `info`, `trash.purge`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
