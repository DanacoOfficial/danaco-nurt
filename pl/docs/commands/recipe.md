---
command: recipe
group: core
summary: Zapisuje program pod nazwą oraz wymienia, pokazuje, uruchamia lub usuwa zapisane programy.
since: 0.1.5
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/recipe.md -->
<!-- Responsibility:   Documents recipe.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# recipe

<a id="synopsis"></a>

## Składnia

```text
recipe <action> [<name>] [name: value]...
```

<a id="description"></a>

## Opis

Receptura jest programem języka przechowywanym pod nazwą. Wywołujący, który znów
potrzebuje tego samego potoku, nie składa go ponownie: zapisuje program raz przez
`save`, a później wywołuje `run` z nazwą. Operację wybiera `action`, tak jak w
`git.stash`:

* `save` zapisuje program podany w `program` pod `name`. Program jest kompilowany,
  zanim zostanie zapisany, więc program, który się nie parsuje lub nie wiąże, jest
  odrzucany od razu, z pozycją błędu. Bez `mode: overwrite` wywołanie kończy się
  niepowodzeniem, gdy receptura istnieje, tak jak `write`. `description` jest
  wierszem tekstu, który pokazuje `list`;
* `list` zwraca jeden rekord dla każdej receptury z `name`, `scope`, `description`,
  `first_line` (pierwszy wiersz programu) i `shadowed`;
* `show` zwraca cały program jednej receptury, z jej `scope` i `file`, który ją
  zawiera;
* `run` uruchamia program jednej receptury;
* `remove` usuwa recepturę.

Receptura jest przechowywana w jednym z dwóch plików. W zakresie `project` plikiem
jest `.nurt.recipes.toml`: wywołanie bierze najbliższy plik o tej nazwie w
katalogu bazowym lub nad nim, a nowy plik jest tworzony obok pliku projektu
`.nurt.toml` albo w katalogu bazowym, gdy go nie ma. Plik jest przeznaczony dla
repozytorium. W zakresie `account` plikiem jest `recipes.toml` w katalogu
konfiguracji konta, czyli w katalogu pliku użytkownika konfiguracji. Nazwa jest
wyszukiwana najpierw w projekcie, a potem na koncie; `scope:` ogranicza każde
działanie poza `save` do jednego z nich, a z `save` wybiera plik (domyślnie
projekt). Receptura projektu jest danymi, które przychodzą z repozytorium: działa
pod tymi samymi kontrolami co program napisany przez wywołującego, a `show`
wypisuje ją, zanim zostanie uruchomiona. Tekst wyniku `save` i `remove` podaje
plik receptur ze ścieżką bezwzględną, także gdy plik leży w katalogu bazowym
wywołania; inne polecenia zapisują ścieżkę pod `base` względem niego.

Pliki są dokumentami TOML w formacie `nurt-recipes/1`, zapisywanymi w całości przez
polecenie, z recepturami w kolejności ich nazw. `save` i `remove` zmieniają jeden
plik w jednej operacji kosza, więc `undo` przywraca plik takim, jakim był;
`remove` ostatniej receptury pliku usuwa plik. Nazwa składa się z małych liter,
cyfr, `-` i `_`, zaczyna się od litery lub cyfry i ma najwyżej 64 znaki, więc nigdy
nie zawiera separatora ścieżki.

`run` zastępuje wywołanie programem receptury, zanim cokolwiek zostanie
zaplanowane. Program jest następnie korygowany, wiązany, planowany, zatwierdzany,
ograniczany, zapisywany w koszu i raportowany dokładnie tak, jakby wysłał go
wywołujący, z tymi samymi parametrami wywołania (`base`, `preview`, `script`,
`timeout`, `format` i pozostałymi); receptura nie ma własnych uprawnień ani limitów,
a program, który zmienia świat, wymaga `script: true`, gdy ma kilka potoków, które
to robią. Wynikiem jest wynik programu, z jednym wierszem pod jego pierwszym wierszem (werdyktem), który nazywa
recepturę, na przykład `recipe build (project)`; z formatem `json` raport jest
raportem programu i nie ma takiego wiersza. Receptura, która już się nie wiąże, na
przykład dlatego, że zmieniono nazwę parametru, kończy się zwykłym błędem wiązania,
który nazywa recepturę i jej plik oraz podaje pozycję w programie, który wypisuje
`show`.

Ścieżka względna w programie receptury jest rozwiązywana względem parametru
wywołania `base` wywołania, które jej używa: `save` kompiluje program z `base`
własnego wywołania i odrzuca ścieżkę względną, gdy wywołanie go nie ma
(`E_PATH_RELATIVE`), a `run` rozwiązuje ścieżkę względem `base` wywołania
`run`. `base` jest opcją wywołania, a nie parametrem `recipe`: zapisane w
programie jako `base: "/srv/app"` daje `E_UNKNOWN_PARAM`; podaj je wywołaniu.

`run` jest całym programem swojego wywołania. Nie stoi po innych etapach ani przed
nimi i nie stoi wewnątrz `when`, `each` ani `steps`; etapów receptury używa się w
samej recepturze. Programem receptury może być `run` innej receptury. Receptura,
która uruchamia samą siebie, bezpośrednio lub przez inne, jest odrzucana, podobnie
jak łańcuch dłuższy niż 8 receptur.

Wartości `with` są parametrami programu. Program, który zaczyna się od
`params { days: int = 30 }`, przyjmuje `with: {days: 7}`; wartości są wiązane z
zadeklarowanymi typami przez wiązanie, a tekst programu nigdy nie jest z nich
budowany. Nazwa, której program nie deklaruje, to `E_UNKNOWN_PARAM`, brakujący
parametr bez wartości domyślnej to `E_MISSING_PARAM`, a wartość innego typu to
`E_TYPE`. Wartość jest zapisywana jako literał: tekst, liczba, wartość logiczna,
rozmiar, czas trwania, lista lub mapa.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `action` | `enum(save\|list\|show\|run\|remove)` | wymagany | Operacja: save zapisuje program pod nazwą, list wymienia receptury, show wypisuje jeden program, run go uruchamia, a remove go usuwa. |
| `name` | `text` | brak | Nazwa receptury: małe litery, cyfry, - i _, najwyżej 64 znaki; potrzebna każdemu działaniu poza list. |
| `program` | `text` | brak | Z save: program receptury jako tekst; program z cudzysłowami zapisuje się jako tekst surowy r#"..."#, a program, który deklaruje params { ... }, przyjmuje wartości w run. |
| `description` | `text` | brak | Z save: jeden wiersz, który mówi, co robi receptura; pokazuje go list. |
| `scope` | `enum(project\|account)` | z save projekt; z pozostałymi działaniami projekt, a potem konto | Gdzie receptura jest przechowywana: w pliku .nurt.recipes.toml projektu albo w katalogu konfiguracji konta; nazwa jest wyszukiwana najpierw w projekcie. |
| `mode` | `enum(create\|overwrite)` | `create` | Z save: create kończy się błędem, gdy receptura istnieje, więc wywołanie bez mode nigdy nie zastępuje receptury. |
| `with` | `map<any>` | brak | Z run: wartości parametrów, które program deklaruje przez params; są wiązane z zadeklarowanymi typami. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Postać | Wejście | Wyjście |
|---|---|---|
| domyślna | `none` | `effect`, `any` |

`save` i `remove` dają jeden rekord `effect` z `kind: recipe`, `target:
recipe:<name>`, `action` (`save`, `replace` lub `remove`), `before` (poprzedni
program) i `after` z `scope` i `file`. `list` i `show` dają rekordy z polami
wymienionymi wyżej. `run` daje to, co daje program receptury.

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `change` |
| Skutek | `local` |
| Odwracalność | `reversible` |
| Implementacja | `builtin` |
| Warunki odwracalności | Zapis i usunięcie zmieniają jeden plik receptur, który kosz przechowuje. Uruchomienie ma skutki i odwracalność programu receptury. |

| Działanie | Skutek | Odwracalność | Uwaga |
|---|---|---|---|
| `list` | `read` | `read` |  |
| `show` | `read` | `read` |  |
| `run` | `process` | `reversible_if_preserved` | Program receptury zastępuje wywołanie i ma własne skutki. |

<a id="examples"></a>

## Przykłady

Zapisanie potoku, który jest często pisany. Program z cudzysłowami jest tekstem
surowym.

```nurt example
recipe save "modified-files" description: "Paths of the files changed in the working tree." program: r#"git.status "/home/user/repo" |> select path"#
```

Pokazanie tego, co zapisało konto i projekt.

```nurt example
recipe list
```

Wypisanie programu jednej receptury przed jej uruchomieniem.

```nurt example
recipe show "modified-files"
```

Uruchomienie receptury. Program działa tak, jakby został napisany tutaj.

```nurt example
recipe run "modified-files"
```

Uruchomienie programu, który deklaruje `params { days: int = 30 }`, z wartością.

```nurt example
recipe run "old-logs" with: {days: 7}
```

Zachowanie receptury dla każdego projektu konta i późniejsze jej zastąpienie.

```nurt example
recipe save "disk-use" scope: account mode: overwrite program: "disks |> filter free < 10gib"
```

Usunięcie receptury z konta.

```nurt example
recipe remove "disk-use" scope: account
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_MISSING_PARAM` | Brakuje `name`, brakuje `program` dla `save` wywołanie nie ma katalogu bazowego dla zakresu `project` albo `with` pomija parametr, któremu deklaracja `params` programu nie nadaje wartości domyślnej. | Podaj parametr albo zapisz na koncie przez `scope: account`. |
| `E_INVALID_VALUE` | Nazwa lub program jest nieprawidłowy, receptura uruchamia samą siebie albo łańcuch jest głębszy niż 8 receptur (`problem` to `recipe_cycle` lub `recipe_depth`). | Użyj nazwy z małych liter, cyfr, `-` i `_`; usuń pętlę, korzystając z `recipe show`. |
| `E_EXISTS` | `save` nazwy, która istnieje, bez `mode: overwrite`. | Podaj `mode: overwrite` albo inną nazwę. |
| `E_NOT_FOUND` | Żadna receptura nie ma tej nazwy; `expected` wymienia istniejące nazwy. | `recipe list` pokazuje receptury. |
| `E_UNSUPPORTED` | `run` stoi w większym programie. | Uczyń wywołanie całym programem. |
| `E_FORMAT` | Plik receptur jest nieprawidłowy; komunikat nazywa plik. | Popraw plik albo przywróć go przez `undo`. |
| `E_CONFIG` | Silnik nie ma katalogu konfiguracji konta. | Zapisz w projekcie przez `scope: project`. |
| `E_UNKNOWN_PARAM` | `with` wskazuje parametr, którego deklaracja `params` programu nie ma; błąd wymienia deklarację. | Podaj zadeklarowane nazwy. |
| `E_TYPE` | Wartość `with` nie ma typu swojego parametru z deklaracji `params`. | Podaj wartość zadeklarowanego typu. |
| `E_SYNTAX` | Program receptury się nie parsuje; komunikat nazywa recepturę i jej plik. | Popraw program i zapisz go z `mode: overwrite`. |
| `E_UNKNOWN_COMMAND` | Program receptury wskazuje polecenie, którego katalog nie ma; pozostałe błędy wiązania są zgłaszane w ten sam sposób, z recepturą i jej plikiem. | Popraw program i zapisz go z `mode: overwrite`. |

<a id="related"></a>

## Powiązane

`write` zapisuje tekst do pliku, a `read` go odczytuje. `schedule.create`
uruchamia potok o ustalonych porach, a `next` odczytuje resztę skróconego wyniku.
Strona języka w dokumentacji opisuje `params`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
