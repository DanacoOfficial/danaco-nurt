---
name: encodings
description: Wykrywanie, zachowywanie i konwersja kodowań tekstu oraz zakończeń wierszy.
commands: [info, read, write, convert, find, filter, select]
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/guides/encodings.md -->
<!-- Responsibility:   Guide: detecting, preserving and converting text encodings and line endings. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-05 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

<a id="encodings"></a>

# kodowania

<a id="detection"></a>

## Wykrywanie

Pliki tekstowe są odczytywane w kodowaniu, które Nurt wykrywa: na podstawie znacznika kolejności bajtów, poprawnego UTF-8 lub strony kodowej. Rekord `entry` polecenia `info` i `find` zawiera pola `encoding`, `line_ending` i `binary`, więc zbiór plików można sprawdzić przed jakąkolwiek zmianą.

```nurt
find "/srv/app" glob: "**/*.txt" |> select path encoding line_ending
```

<a id="preservation"></a>

## Zachowywanie

Zmiana pliku tekstowego zachowuje jego kodowanie, zakończenia wierszy i znacznik kolejności bajtów. Wynik poleceń jest zawsze w UTF-8. `read` z parametrem `encoding` wymusza kodowanie, gdy wykrywanie jest błędne, a `write` z parametrami `encoding`, `line_ending` i `bom` ustawia je dla nowego pliku.

```nurt
read "/srv/legacy/readme.txt" encoding: "windows-1250"
write "/srv/app/notes.txt" "first\nsecond\n" mode: create line_ending: crlf bom: true
```

<a id="conversion"></a>

## Konwersja

`convert` zmienia kodowanie, zakończenia wierszy lub znacznik kolejności bajtów plików. Parametr, który nie został podany, pozostawia daną właściwość bez zmian, a `line_ending: keep` stwierdza to jawnie. Konwersja jest rejestrowana w koszu i można ją cofnąć.

```nurt
convert "/srv/legacy/readme.txt" encoding: "utf-8" line_ending: lf
find "/srv/app" glob: "**/*.txt" |> filter line_ending == "crlf" |> convert line_ending: lf
```

<a id="mixed-content"></a>

## Zawartość mieszana

Plik o mieszanych zakończeniach wierszy zachowuje każde zakończenie, dopóki nie zostanie zastosowane `convert`: wiersze, które zmiana zastępuje, przejmują zakończenie zastępowanego wiersza, ostatni nowy wiersz zakończenie ostatniego zastąpionego wiersza, więc koniec wiersza po zastąpionym tekście pozostaje taki, jaki był, a różnica w raporcie powstaje z tekstu, który faktycznie jest zapisywany. Polecenia dokumentów (`set`, `remove`) zachowują kodowanie pliku INI, środowiska lub rozdzielanego w jednobajtowej stronie kodowej tak jak `replace`.

<a id="invalid-content"></a>

## Zawartość niepoprawna

Sekwencja bajtów niepoprawna w danym kodowaniu kończy się błędem `E_ENCODING` z pozycją pierwszego niepoprawnego bajtu. Plik, który ma poprawne wielobajtowe sekwencje UTF-8 oraz niepoprawne bajty, jest rozpoznawany jako UTF-8, gdy poprawnych znaków wielobajtowych jest co najmniej tyle, ile niepoprawnych sekwencji: `replace`, `edit`, `convert` i pozostałe polecenia zmieniające tekst odmawiają zmiany błędem `E_ENCODING` i nie ruszają pliku, więc plik nigdy nie trafia do dwóch kodowań. Napraw niepoprawne bajty albo odczytaj plik z parametrem `encoding:` ustawionym na jego rzeczywiste kodowanie. Zawartość bez żadnej poprawnej wielobajtowej sekwencji UTF-8 oraz zawartość, w której niepoprawnych sekwencji jest więcej niż poprawnych znaków wielobajtowych, jest rozpoznawana jako `windows-1250`, `ibm852`, `iso-8859-2` lub `windows-1252`: dwie litery kodowania jednobajtowego mogą przypadkiem utworzyć poprawną sekwencję UTF-8 (litery ĘŚ w `windows-1250` to bajty `ca 8c`), a taka para nie czyni tekstu tekstem UTF-8. Plik zawierający dane binarne jest pomijany przez `search` i `replace`, chyba że podano `binary: text`.

<a id="errors"></a>

## Błędy

`E_ENCODING` zgłasza niepoprawną sekwencję lub nieobsługiwaną nazwę kodowania. `E_BINARY` zgłasza, że polecenie tekstowe napotkało zawartość binarną. `E_UNSUPPORTED` zgłasza kodowanie, którego Nurt nie konwertuje.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
