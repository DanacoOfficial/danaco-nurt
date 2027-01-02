---
name: session-context
description: Co sesja pamięta (ostatni wynik, zmienione pliki, nieudane wywołania) i parametr, który uzupełnia w wywołaniu, które go pomija.
commands: [context, session.changes, session.summary, info, read, find, summarize]
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/guides/session-context.md -->
<!-- Responsibility:   Guide: the facts of a session, the conclusions Nurt draws from them and the answer in sentences of a natural-language command. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-10 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

<a id="session-context"></a>

# kontekst sesji

Sesja, która ma katalog stanu, pamięta, co wytworzyły jej wywołania. Fakty leżą
w `<stan>/context`, po jednym pliku na sesję, i przetrwają między wywołaniami i
między procesami.

<a id="the-facts"></a>

## Fakty

| Odwołanie | Rekordy |
|---|---|
| `@last` | rekordy ostatniego wywołania, które zwróciło rekordy, najwyżej 200 |
| `@changed` | pliki zmienione w sesji, najpóźniej zmieniony na końcu, najwyżej 500; tylko zmiany, które zaszły: podgląd, zmiana czekająca na `approve`, błąd przed skutkiem i wycofanie niczego nie dodają |
| `@failed` | wywołania zakończone błędem, najpóźniejsze pierwsze, najwyżej 20 |

Każdy program czyta je bez `let`, na przykład pliki zmienione w sesji,
posortowane według ścieżki:

```nurt
@changed |> sort path
```

<a id="the-summary-of-a-session"></a>

## Podsumowanie sesji

`context` podsumowuje fakty w jednym rekordzie: liczba wywołań, ostatni wynik,
liczby zmienionych plików i nieudanych wywołań, ostatni błąd i działające
zadania.

```nurt
context
```

<a id="a-parameter-that-the-session-fills"></a>

## Parametr, który uzupełnia sesja

Wywołanie jednego etapu, które tylko czyta i w którym brakuje tylko parametru
`path`, wykonuje się z plikiem zmienionym w sesji jako ostatni, a tekst wyniku
zaczyna się wierszem `ran: info path: "/src/a.rs"`, więc uzupełniona wartość
nigdy nie jest ukryta (pole `ran` raportu zostaje dla korekt). Wywołanie, które
zmienia pliki albo uruchamia program (`remove`, `rename`, `write`, `run` i inne
zmiany), nigdy nie wykonuje się ze ścieżką, której nie podało: zachowuje błąd
`E_MISSING_PARAM`, a program z plikiem zmienionym jako ostatni jest jego
następnym krokiem do wysłania po sprawdzeniu. Wywołanie bez sesji albo sesja
bez zmienionego pliku zachowuje błąd `E_MISSING_PARAM` bez następnego kroku.
Katalogiem bazowym sesji jest ten, który ustawiło `session`.

<a id="conclusions-from-the-facts"></a>

## Wnioski z faktów

Wywołanie łączy swój wynik z faktami, które sesja zachowała przed nim, według
reguł i bez modelu języka:

- Nieudane wywołanie wskazuje ten sam błąd co wcześniejsze wywołanie
  (`@failed |> first 5`), plik z błędu zmieniony w sesji (`session.changes
  path: "…" diff: true`) oraz, dla `run`, przebiegu testów i kontroli, zmianę
  poprzedzającą niepowodzenie. Plikami błędu są pliki w jego tekście i pliki,
  które znane narzędzie podaje w `exec.diagnostics.first[].file`, więc test,
  który padł, jest powiązany z plikiem zmienionym w sesji w wywołaniu N.
  Zdania są szczegółem `conclusions` błędu, a programy jego `next_steps`.
- `run`, przebieg testów albo kontrola, które trwały co najmniej o 50% dłużej niż
  wcześniejsze tego samego rodzaju w sesji i co najmniej 2 s, dostają wpis
  `session_conclusion` w `notable`: `detail` to zdanie, a po `; next: ` program
  następnego kroku, `session.changes diff: true`, gdy między przebiegami
  zmieniły się pliki, albo `context`. Fakty trzymają czasy 20 ostatnich
  przebiegów (`timings`).

<a id="the-base-of-the-session"></a>

## Katalog bazowy sesji

Sesja, która nie podała `base` i w trzech kolejnych wywołaniach pisała
bezwzględne ścieżki pod jednym katalogiem, dostaje ten katalog jako
propozycję, raz, we wpisie `session_conclusion` w `notable`: `detail` to zdanie,
a po `; next: ` program `session base: "/srv/app/api"`. Propozycja dotyczy
katalogu o co najmniej trzech składnikach, więc `/srv` ani `/home/user` nigdy
nie jest proponowany, i jest składana raz na sesję. Po tym programie dalsze
wywołania sesji piszą ścieżki względem katalogu bazowego, a wyniki pokazują
ścieżki względem niego.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
