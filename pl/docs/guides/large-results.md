---
name: large-results
description: Ograniczanie dużych wyników przez stronicowanie, wybór pól, zliczanie, podsumowania i zapisane wyjście.
commands: [find, filter, select, count, summarize, group, first, sort, run, search, next]
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/guides/large-results.md -->
<!-- Responsibility:   Guide: keeping large results small with paging, field selection, counting, summaries and saved output. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-11-30 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

<a id="large-results"></a>

# duże wyniki

<a id="paging"></a>

## Stronicowanie

Wynik jest ograniczony parametrem wywołania `limit`, wartością domyślną jest 50 rekordów, a dłuższy wynik kończy się polem `next_cursor`. Następną stronę odczytuje wywołanie, które podaje tylko `cursor` z tą wartością (i opcjonalnie `limit`), bez `program`: wywołanie zawiera dokładnie jedno z pól `program`, `ast`, `cursor` i `accept`. Odczyt strony nigdy nie uruchamia programu ponownie. Limit utrzymuje odpowiedź w budżecie wywołującego bez zmiany skutku programu.

<a id="continuing-a-shortened-result"></a>

## Kontynuacja skróconego wyniku

Odpowiedź, która pomija wiersze, rekordy lub końce długich wierszy, zawiera pole `continuation`, a pierwszy wiersz jej tekstu kończy się wskazówką "more: next". Wywołanie `next` zwraca kolejną część, w tym samym typie rekordu co pierwsza odpowiedź, aż `remaining` wyniesie 0; program nie jest uruchamiany ponownie, a części są spójne z pierwszą odpowiedzią.

```nurt
next
next 200
next c3 200
next all
next full
```

`next c3` kontynuuje kontynuację `c3`, gdy otwartych jest kilka wyników, `next 200` odczytuje 200 jednostek, `next all` wszystko, co zostało, a `next full` w całości wiersze ostatniej części, które zostały obcięte. Część jest wynikiem jak każdy inny: `next |> filter severity == "error"`. Zachowane wyniki wygasają po `continuation.max_age` (1 godzina), a limity `continuation.max_count` (50) i `continuation.max_size` (256 MiB) usuwają najpierw najstarsze; wygasła kontynuacja kończy się błędem `E_CONTINUATION_EXPIRED` i pierwotnym wywołaniem w `next_steps`.

<a id="fewer-fields"></a>

## Mniej pól

Parametr wywołania `fields` wymienia pola każdego rekordu do zwrócenia. `select` robi to samo wewnątrz programu i dodatkowo dodaje pola obliczane, dzięki czemu kolejne etapy i wynik zawierają tylko potrzebne pola.

```nurt
find "/srv/app" glob: "**/*.go" |> select path size
find "/srv/app" glob: "**/*.go" |> select path total: size * 2
```

<a id="counting-and-summarizing"></a>

## Zliczanie i podsumowywanie

`count` zwraca liczbę rekordów, a `summarize` oblicza liczbę, sumę, minimum, maksimum i średnią pól, opcjonalnie dla każdej grupy przez `by`. `group` zlicza rekordy dla każdej wartości pola. Te etapy odpowiadają na pytanie o duży zbiór bez zwracania samego zbioru.

```nurt
find "/srv/app" |> count
find "/srv/app" |> summarize size by: type
search "deprecated" "/srv/app/src" |> group path
```

Pytania, na które zwykle odpowiada łańcuch programów powłoki, mają postać jednego wywołania: wiersze plików drzewa według katalogu, commity gałęzi przed inną i za nią, pliki różnicy dwóch rewizji oraz wyniki testów w logu.

```nurt
search /^/ "/srv/app/src" glob: "**/*.rs" |> summarize by: directory
git.log "/srv/app" revision: "origin/main..HEAD" |> count
git.log "/srv/app" revision: "HEAD..origin/main" |> count
git.diff "/srv/app" from: "origin/main" to: "HEAD" stat: true
search /\.\.\. (ok|FAILED|ignored)$/ "/srv/app/test.log" |> group groups.1
```

`by: directory` grupuje dowolne rekordy, które mają `path`, według katalogu tej ścieżki. Przechwycenie `groups.1` trafienia to tekst pierwszej grupy wzorca.

<a id="narrowing-early"></a>

## Wczesne zawężanie

Warunek umieszczony blisko źródła zmniejsza ilość danych przetwarzanych przez kolejne etapy. `first` z `sort` zwraca największe lub najnowsze wpisy, a `search` z `output: counts` lub `output: files` zwraca liczby albo nazwy plików zamiast wierszy.

```nurt
find "/srv/app" |> sort size order: desc |> first 10
search "deprecated" "/srv/app/src" output: counts
```

<a id="saved-output"></a>

## Zapisane wyjście

Parametr wywołania `save_to` zapisuje pełny wynik do pliku i zwraca podsumowanie ze ścieżką pliku. Program, który zapisuje dużo wyjścia, może ograniczyć to, co wraca, przez `show: errors` lub `show: summary`, a `head` i `tail` zachowują pierwsze lub ostatnie wiersze.

```nurt
run ["make", "all"] cwd: "/srv/app" show: errors tail: 40
```

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
