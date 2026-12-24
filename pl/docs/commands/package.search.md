---
command: package.search
group: package
summary: Przeszukuje repozytoria pakietów.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/package.search.md -->
<!-- Responsibility:   Documents package.search.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# package.search

<a id="synopsis"></a>

## Składnia

```text
package.search <query> [name: value]...
```

<a id="description"></a>

## Opis

`package.search` wyszukuje pakiety w lokalnych indeksach repozytoriów menedżerów znalezionych w systemie. Rozpoczyna potok, nie przyjmuje wejścia i nie uruchamia żadnego programu. Indeksy są tymi, które menedżery przechowują po odświeżeniu; polecenie nigdy nie łączy się z repozytorium.

`query` jest dopasowywane do nazwy i opisu pakietu bez uwzględniania wielkości liter. Pakiet, który występuje w kilku repozytoriach lub architekturach, jest zgłaszany raz, z najwyższą wersją. `installed` ma wartość `true` dla pakietów, które są zainstalowane; dla nich `version` jest zainstalowaną wersją, a `available_version` jest ustawione, gdy repozytorium oferuje nowszą. Pakiet, którego nazwa jest równa `query`, występuje pierwszy, pozostałe następują w kolejności nazw.

Obsługiwane indeksy: listy apt (zwykłe, gzip, xz, bzip2, lz4 i zstd), metadane repozytoriów dnf i zypper, bazy synchronizacji pacman, pamięć podręczna API Homebrew, manifesty zasobników (bucket) Scoop oraz indeks źródła winget, którego pakiety można znaleźć także po całym słowie krótkiej nazwy lub znacznika. Chocolatey nie przechowuje lokalnego indeksu i jest zgłaszany z ostrzeżeniem `no_local_index`. Brakujące lub uszkodzone indeksy są zgłaszane jako ostrzeżenia i pomijane.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `query` | `text` | wymagany | Wyszukiwane wyrażenia. |
| `manager` | `enum(auto\|apt\|dnf\|pacman\|zypper\|brew\|winget\|choco\|scoop)` | `auto` | Menedżer pakietów; auto wybiera menedżera systemu. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Postać | Wejście | Wyjście |
|---|---|---|
| domyślna | `none` | `package` |

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `source` |
| Skutek | `read` |
| Odwracalność | `read` |
| Implementacja | `package_manager` |

<a id="examples"></a>

## Przykłady

Wyszukanie pakietu według nazwy.

```nurt example
package.search "ripgrep"
```

Przeszukanie jednego menedżera z zachowaniem pakietów, które nie są zainstalowane.

```nurt example
package.search "editor" manager: apt |> filter installed == false
```

Wyświetlenie pierwszych dziesięciu dopasowań wraz z ich repozytoriami.

```nurt example
package.search "json" |> first 10 |> select name version source
```

Odpowiedź, która pomija rekordy, zawiera `more: next` w pierwszym wierszu oraz
pole `continuation`; polecenie `next` zwraca kolejną część bez ponownego
uruchamiania polecenia.

```text
OK package.search · shown 50 of 330 · more: next
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_EXTERNAL_MISSING` | Nie znaleziono żadnego obsługiwanego menedżera pakietów albo podany nie jest zainstalowany. | Przekaż `manager` zainstalowanego menedżera. |
| `E_FORMAT` | Każdy indeks repozytorium podanego menedżera jest nieczytelny. | Odśwież indeksy za pomocą menedżera. |
| `E_LIMIT` | Dopasowania przekraczają limit rekordów. | Użyj bardziej szczegółowego zapytania. |

<a id="related"></a>

## Powiązane

`package.list`, `package.install`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
