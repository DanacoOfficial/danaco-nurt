---
name: natural-language
description: Polecenia zapisane jako zdanie po polsku lub po angielsku, program, którym każde się staje, oraz wybór, który Nurt proponuje, gdy zdanie ma kilka znaczeń.
commands: [find, search, summarize, project.check, context]
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/guides/natural-language.md -->
<!-- Responsibility:   Guide: sentences in Polish and in English that Nurt turns into programs with rules and a dictionary of intents, with no language model. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-10 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

<a id="natural-language"></a>

# język naturalny

Tekst, który nie jest programem i ma postać zdania, wykonuje się jako program,
który nadają mu reguły Nurta. Reguły i słownik intencji są częścią silnika:
żaden model języka w tym nie uczestniczy, a to samo zdanie daje ten sam program
w systemach Linux, macOS i Windows. Program jest zwykłym programem, który
binder sprawdza jak każdy inny, a tekst wyniku nazywa go w wierszu `ran:`, gdy
żadna korekta go nie tłumaczy.

<a id="sentences-that-nurt-understands"></a>

## Zdania, które Nurt rozumie

```text
pokaż 10 największych plików w crates
show the 10 largest files in crates
ile plików rust w crates
how many python files in src
pokaż pliki większe niż 1mb w docs
show files changed in the last 7 days in src
ile wierszy kodu rust ma każdy katalog w crates
what failed
zbuduj i przetestuj
```

| Zdanie nazywa | Program |
|---|---|
| największe, najmniejsze, najnowsze lub najstarsze pliki, z liczbą | `find "P" type: file \|> sort size order: desc \|> first N` |
| ile plików lub katalogów | `find "P" type: file \|> count` |
| pliki większe niż rozmiar albo zmienione w ostatnich dniach lub godzinach | `filter size > 1mb`, `filter modified > ago(7d)` |
| wiersze kodu, w sumie lub w każdym katalogu | `search /^/ "P" glob: "**/*.rs" \|> summarize by: directory` |
| co się zmieniło, co się nie udało, sesja | `@changed \|> sort path`, `@failed \|> first 20`, `context` |
| ile plików zmieniono, ile wywołań się nie udało | `@changed \|> count`, `@failed \|> count` |
| zbuduj, lint lub przetestuj | `project.check steps: [build, test]` |

`P` to tekst po słowie miejsca (`w`, `in`) albo pierwsza ścieżka zdania, a bez
nich `.`. Język (`rust`, `python`, `typescript`, `javascript`, `go`, `java`)
albo nazwa pliku (`main.rs`) wybiera pliki.

<a id="the-answer-in-sentences"></a>

## Odpowiedź zdaniami

Tekst wyniku zdania zaczyna się krótką odpowiedzią w języku zdania, najwyżej 300
znaków, a szczegóły idą niżej:

```text
Liczba wyników: 10; pierwszy: /src/main.rs (41.2 KiB).
```

Parametr wywołania `answer` rozstrzyga dla każdego programu: `answer: true`
otwiera odpowiedzią także wynik zwykłego programu (w języku parametru
`language`, domyślnie po angielsku), a `answer: false` zdejmuje ją ze zdania.
Bez parametru zdanie ma odpowiedź, a żaden inny program jej nie ma.

<a id="a-sentence-with-several-meanings"></a>

## Zdanie o kilku znaczeniach

Pytanie o wiersze kodu, które nie nazywa języka, ma po jednym programie dla
`rs`, `py`, `ts` i `go`. Nurt nie wykonuje żadnego z nich: błąd wymienia
programy jako `candidates`, każdy ze zdaniem mówiącym, co robi. Parametr
wywołania `accept` z identyfikatorem kandydata, na przykład `accept: "c1"`
zamiast `program`, wykonuje wybrany.

<a id="a-sentence-that-no-rule-understands"></a>

## Zdanie, którego żadna reguła nie rozumie

Błąd analizy tekstu zostaje taki, jaki był, a zdanie nigdy nie jest zamieniane
w program, którego nie mówi.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
