---
name: comparisons
description: Porównanie katalogów, gałęzi, wersji pliku i dwóch przebiegów oraz sumy i rozkłady, w jednym wywołaniu, którego wynik zaczyna się od wniosku.
commands: [diff, git.diff, summarize, group, search, find, project.check]
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/guides/comparisons.md -->
<!-- Responsibility:   Guide: compare directories, branches, versions of a file and two runs, and compute statistics, with a conclusion in the first line. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-10 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

<a id="comparisons"></a>

# porównania

Porównanie albo statystyka to jedno wywołanie, a jego wynik zaczyna się od
odpowiedzi w jednym zdaniu: pierwszy wiersz tekstu kończy się wnioskiem, a po
nim idą rekordy. Wynik ucięty przez `limit` nie ma wniosku, bo suma części nie
mówi prawdy o całości.

<a id="directories-and-versions-of-a-file"></a>

## Katalogi i wersje pliku

`diff` porównuje dwa katalogi według ścieżki względnej (`added`, `deleted`,
`renamed` i zmienione pliki) oraz dwie wersje pliku wiersz po wierszu. Z
`stat: true` wynikiem jest jeden rekord na plik z liczbą dodanych i usuniętych
wierszy.

```nurt
diff "/srv/release/1.0" "/srv/release/1.1" stat: true
```

Pierwszy wiersz kończy się `3 files changed: 1 new, 2 modified, +35 −3 lines`.
Fragmenty dwóch plików kończą się `3 hunks in 2 files: +12 −3 lines`.

```nurt
diff "/srv/app/config.old.toml" "/srv/app/config.toml"
```

<a id="branches"></a>

## Gałęzie

`git.diff` porównuje dwie rewizje w tej samej postaci, plik po pliku; ze
`stat: true` podaje tylko liczby dodanych i usuniętych wierszy każdego
zmienionego pliku.

```nurt
git.diff "/home/user/repo" from: "main" to: "feature" stat: true
```

<a id="two-runs"></a>

## Dwa przebiegi

`project.check` porównuje diagnostyki przebiegu z poprzednim przebiegiem
katalogu: `new` i `fixed` dla każdego kroku oraz `unchanged since ck-4` dla
błędu, który już był. Nieudany przebieg podaje krok, pierwsze diagnostyki i
`rerun`, czyli program, który uruchamia tylko ten krok od nowa.

```nurt
project.check steps: [build, test]
```

<a id="sums-distributions-and-the-largest"></a>

## Sumy, rozkłady i największe

`summarize` podaje liczbę wartości, sumę, zakres i średnią pola, a z `by`
także grupy. Wnioskiem statystyk pola jest `size: 12 values, 3.2mib in total,
10b to 1.1mib, 270.5kib on average`, a wnioskiem grup `3 groups hold 12
records; the largest is src (7)`.

```nurt
find "/home/user/project" |> summarize size
```

```nurt
find "/home/user/project" |> summarize by: extension
```

<a id="lines-of-code-for-each-directory"></a>

## Wiersze kodu w każdym katalogu

Wiersze plików drzewa w każdym katalogu daje jedno wywołanie. Rekordy
`search` mają `path`, a `by: directory` to katalog tej ścieżki.

```nurt
search /^/ "/home/user/project/src" glob: "**/*.rs" |> summarize by: directory
```

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
