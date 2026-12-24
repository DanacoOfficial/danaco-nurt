<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           spec/recipes.md -->
<!-- Responsibility:   Documents Recipes `nurt-recipes/1`. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-05 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

<a id="recipes-nurt-recipes1"></a>

# Receptury `nurt-recipes/1`

Receptura jest programem języka przechowywanym pod nazwą, aby wywołujący nie
składał tego samego potoku od nowa dla każdego zadania. Polecenie `recipe`
(`catalog/core.toml`) zapisuje, wymienia, pokazuje, uruchamia i usuwa receptury.
Ten dokument definiuje pliki, w których receptury są przechowywane, reguły nazw i
wyszukiwania oraz znaczenie `recipe` z `action: run`.

<a id="1-files"></a>

## 1. Pliki

Plik receptur jest dokumentem TOML. Jest zapisywany w całości przez polecenie
`recipe`; tekst, który człowiek pisze poza tabelami receptur, nie jest
zachowywany.

| Zakres | Plik | Znaczenie |
|---|---|---|
| `project` | `.nurt.recipes.toml` | receptury jednego projektu; przeznaczone do zatwierdzania razem z nim |
| `account` | `recipes.toml` w katalogu pliku użytkownika konfiguracji (sekcja 1 w `configuration.md`) | receptury konta |

Plikiem projektu, który dotyczy wywołania, jest najbliższy plik o tej nazwie w
katalogu bazowym wywołania lub w jednym z jego katalogów nadrzędnych. Wywołanie,
które nie ma takiego pliku i zapisuje w projekcie, tworzy plik obok pliku projektu
`.nurt.toml`, który dotyczy wywołania, albo w katalogu bazowym, gdy go nie ma.
Wywołanie bez katalogu bazowego nie ma projektu: `save` z `scope: project` kończy
się błędem `E_MISSING_PARAM`, a pozostałe działania czytają tylko konto. Silnik,
który nie czyta żadnego pliku użytkownika konfiguracji, nie ma pliku konta; `save`
z `scope: account` kończy się wtedy błędem `E_CONFIG`.

Plik ma taką postać:

```toml
format = "nurt-recipes/1"

[recipe.modified-files]
description = "Paths of the files changed in the working tree."
program = '''
git.status "/home/user/repo"
  |> select path
'''
```

| Klucz | Typ | Wymagany | Znaczenie |
|---|---|---|---|
| `format` | tekst | tak | zawsze `nurt-recipes/1`; inna wartość to `E_FORMAT` |
| `recipe.<name>` | tabela | nie | jedna receptura |
| `recipe.<name>.program` | tekst | tak | program, w dowolnym wariancie notacji, który silnik czyta |
| `recipe.<name>.description` | tekst | nie | jeden wiersz o długości najwyżej 200 znaków |

Klucz, którego format nie definiuje, to `E_FORMAT`; błąd nazywa plik. Zapisujący
umieszcza receptury w kolejności ich nazw, program z kilku wierszy zapisuje jako
wielowierszowy literał tekstowy i kończy plik przesunięciem wiersza. Plik większy
niż 4 MiB nie jest czytany (`E_LIMIT`).

<a id="2-names-and-limits"></a>

## 2. Nazwy i limity

Nazwa ma od 1 do 64 znaków: małe litery ASCII, cyfry, `-` i `_`, pierwszy znak to
litera lub cyfra. Nazwa nigdy nie zawiera separatora ścieżek, kropki ani spacji.
Program ma najwyżej 65536 bajtów i nie jest pusty.

<a id="3-lookup"></a>

## 3. Wyszukiwanie

Nazwa jest wyszukiwana w pliku projektu, a potem w pliku konta. Z podanym `scope`
przeszukiwany jest tylko ten plik. Receptura konta, którą ukrywa receptura projektu
o tej samej nazwie, jest wymieniana z `shadowed: true` i osiągana przez
`scope: account`. `E_NOT_FOUND` wymienia istniejące nazwy.

<a id="4-trash"></a>

## 4. Kosz

`save` i `remove` są operacjami kosza na jednym pliku: `save` tworzy plik (wraz
z brakującymi katalogami) lub zastępuje jego zawartość, `remove` zastępuje
zawartość albo, gdy nie zostaje żadna receptura, usuwa plik. `undo` przywraca plik
takim, jakim był. `list`, `show` i `run` jako takie niczego nie zmieniają.

<a id="5-running-a-recipe"></a>

## 5. Uruchamianie receptury

`recipe` z `action: run` musi być całym programem wywołania. Silnik kompiluje
wywołanie, znajduje recepturę, kompiluje program receptury z konfiguracją i
parametrami wywołania tego wywołania oraz uruchamia ten program w miejsce
wywołania. Poprawianie, wiązanie, planowanie, zatwierdzanie, limity, kosz i
werdykt są takie jak dla programu podanego bezpośrednio. Wywołanie, które zawiera
`recipe run` jako jeden etap większego programu, wewnątrz konstrukcji sterującej
albo w argumencie innego etapu, to `E_UNSUPPORTED` z `problem: recipe_run_position`,
a nic się nie uruchamia.

Program receptury, który sam jest `recipe run`, jest z kolei uruchamiany. Łańcuch
jest ograniczony dwiema regułami, obie to `E_INVALID_VALUE` przed uruchomieniem
czegokolwiek:

| Reguła | Problem |
|---|---|
| receptura nie jest uruchamiana, gdy już jest w łańcuchu | `recipe_cycle` |
| łańcuch ma najwyżej 8 receptur | `recipe_depth` |

Błąd kompilacji programu receptury jest błędem wiązania lub parsera, bez zmian,
poza tym, że jego komunikat zaczyna się od `recipe <name> (<scope>, <file>):`, a
jego szczegóły zawierają `recipe` (`name`, `scope`, `file`); pozycja jest pozycją w
programie receptury.

Tekstem zachowywanym dla stron i kontynuacji wyniku jest tekst, który wysłał
wywołujący, więc `next` uruchamia recepturę ponownie.

<a id="51-parameters"></a>

### 5.1 Parametry

`with` jest mapą literałów. Jest przekazywane programowi receptury jako wartości
jego deklaracji `params { … }`, tak jak składnik `params` żądania (sekcja 9 w
`report.md`): nazwy, typy i brakujące wartości są sprawdzane względem deklaracji,
zanim cokolwiek się uruchomi. Wartości docierają do wiązania jako typowany JSON, a
nigdy jako tekst programu. Rozmiar jest przekazywany jako `<bytes>b`, a czas
trwania jako `<milliseconds>ms`, które czyta każdy typ rozmiaru i czasu trwania.
Program bez `params` nie deklaruje parametrów, więc wartość w `with` to
`E_UNKNOWN_PARAM`. Gdy `with` jest nieobecne, składnik `params` żądania dotyczy
pierwszej receptury łańcucha, a późniejsze receptury łańcucha przyjmują `with`
wywołania, które je uruchamia.

<a id="52-result"></a>

### 5.2 Wynik

Wynikiem jest wynik programu receptury. Pierwszy wiersz wyrenderowanego tekstu
(formaty `text`, `markdown` i `compact`) jest werdyktem tego programu, a drugi wiersz
nazywa receptury, które zostały uruchomione, od najbardziej zewnętrznej:

```text
recipe build (project)
recipe build (project) > lint (account)
```

Raport formatu `json` jest raportem programu i nie ma takiego wiersza. Tekst
kontynuacji odczytanej przez `next` nie ma nagłówka.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
