---
command: session
group: core
summary: Pokazuje lub zmienia stan sesji: katalog bazowy, zmienne środowiskowe, środowisko wirtualne i postać wyników.
since: 0.1.5
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/session.md -->
<!-- Responsibility:   Documents session.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# session

<a id="synopsis"></a>

## Składnia

```text
session [name: value]...
```

<a id="description"></a>

## Opis

Sesja jest tożsamością, której `history` i `jobs` już używają: parametrem
wywołania `session` albo sesją konsoli. `session` przechowuje w katalogu stanu
ustawienia sesji, aby późniejsze wywołania sesji ich nie powtarzały:

* `base`: katalog dla ścieżek względnych i dla `cwd` każdego wywołania sesji,
  które nie podaje własnego `base`. Kolejność pierwszeństwa jest następująca:
  parametr polecenia (`cwd`, ścieżka), parametr wywołania `base`, `base` sesji,
  bieżący katalog procesu. Konfiguracja projektu jest odczytywana dla `base`
  sesji tak jak dla podanego `base`;
* `env`: zmienne dodawane do środowiska każdego `run` sesji i uruchamianych
  przez nią zadań. Pierwszeństwo ma zmienna podana w `env` polecenia `run`.
  Pusta wartość (`""` lub `null`) usuwa zmienną z programów sesji, także gdy
  konsola ją dziedziczy;
* `venv`: środowisko wirtualne. Każdy program sesji otrzymuje `VIRTUAL_ENV`
  ustawione na jego katalog oraz katalog `bin` (`Scripts` w systemie Windows) na
  początku `PATH`, więc program jest wyszukiwany także tam. `PATH` w `env` sesji
  lub `run` jest ścieżką, przed którą ten katalog jest umieszczany;
* limity, maska i priorytet każdego programu sesji, odpowiednik `ulimit`,
  `umask` i `nice` wpisanych w powłoce: `max_open_files`, `max_processes`,
  `max_file_size`, `max_stack`, `max_cpu`, `max_memory`, `core_dump: false`,
  `umask` i `priority`. Mają znaczenie parametrów `run` o tych samych nazwach
  (zob. `run`); parametr wywołania `run` ma pierwszeństwo. W systemie Windows
  maska, limit otwartych plików, rozmiaru pliku i stosu kończą się błędem
  `E_OS_ONLY`. `limits` wypisuje to, co programy dziedziczą;
* `defaults`: postać wyników. Jej klucze `verbosity` (`quiet`, `normal`,
  `detailed`), `diff` (`none`, `stat`, `unified`) i `format` (`text`, `json`,
  `markdown`, `compact`) obowiązują w każdym późniejszym wywołaniu sesji, które
  nie podaje parametru wywołania o tej samej nazwie, więc klient nie powtarza
  ich w każdym wywołaniu. Parametr podany w wywołaniu ma pierwszeństwo: po
  `session defaults: {verbosity: "quiet"}` wywołanie z `verbosity: detailed`
  jest szczegółowe. Pusta wartość usuwa ustawienie.

Parametry obowiązują razem i dodają się do stanu, więc `session env: {"A": "1"}`
a następnie `session env: {"B": "2"}` zachowuje obie zmienne. `reset: true` najpierw
zapomina stan. Katalog podany w `base` lub `venv` musi istnieć; względny jest
traktowany względem parametru wywołania `base`. `base: null` i `venv: null` usuwają ustawienie. Bez parametrów polecenie pokazuje
stan i niczego nie zmienia; z parametrami zmienia ustawienia sesji, które są
przechowywane poza koszem. Widok tekstowy pokazuje `base` i `venv` w
całości, także gdy `base` jest katalogiem bazowym wywołania.

Wynikiem jest jeden rekord z sesją, `base`, `venv`, `env_keys` (nazwy zmiennych;
nazwa z początkowym `-` jest zmienną, która jest usuwana), `limits` (ustawione
limity jako teksty `name=value`), `verbosity`, `diff`, `format` (ustawiona
postać wyników albo null) i `changed`. Wartości
zmiennych nigdy nie są częścią wyniku, raportu, zdarzenia ani kosza, które
zawierają tylko nazwy; plik stanu jest czytelny tylko dla konta silnika, a jego
nazwa jest skrótem identyfikatora sesji. Wynik `run` nie powtarza stanu sesji.

Stan sesji nie przechodzi na inną sesję i nie jest zapisywany w koszu; nie
można go cofnąć, a usuwa go `reset: true`. Wywołanie bez sesji kończy się błędem
`E_MISSING_PARAM`.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `base` | `path` | brak | Katalog dla ścieżek względnych i dla cwd w późniejszych wywołaniach sesji, które nie podają base. |
| `env` | `map<text>` | brak | Zmienne dodawane do środowiska każdego run sesji; pusta wartość usuwa zmienną. |
| `venv` | `path` | brak | Środowisko wirtualne do aktywowania: ustawia VIRTUAL_ENV i umieszcza jego katalog bin (Scripts w systemie Windows) na początku PATH. |
| `umask` | `text \| int` | brak | Maska tworzenia plików programów sesji w cyfrach ósemkowych, 022 lub "022"; tylko systemy uniksowe. |
| `max_open_files` | `int` | brak | Limit otwartych plików programów sesji (ulimit -n); tylko systemy uniksowe. |
| `max_processes` | `int` | brak | Limit procesów programów sesji (ulimit -u). |
| `max_file_size` | `size` | brak | Limit rozmiaru pliku zapisywanego przez programy sesji (ulimit -f); tylko systemy uniksowe. |
| `max_stack` | `size` | brak | Limit stosu programów sesji (ulimit -s); tylko systemy uniksowe. |
| `max_cpu` | `duration` | brak | Limit czasu procesora programów sesji (ulimit -t). |
| `max_memory` | `size` | brak | Limit pamięci programów sesji (ulimit -v). |
| `core_dump` | `bool` | brak | false zabrania plików core programów sesji (ulimit -c 0). |
| `priority` | `enum(low\|normal\|high) \| int` | brak | Priorytet szeregowania programów sesji: low, normal, high albo wartość nice od -20 do 19. |
| `defaults` | `map<text>` | brak | Parametry wywołania verbosity, diff i format późniejszych wywołań sesji, które ich nie podają, na przykład {verbosity: "quiet", diff: "stat"}; pusta wartość usuwa ustawienie. |
| `reset` | `bool` | `false` | Zapomina stan sesji, zanim zaczną obowiązywać pozostałe parametry. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Postać | Wejście | Wyjście |
|---|---|---|
| domyślna | `none` | `any` |

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `source` |
| Skutek | `read` |
| Odwracalność | `read` |
| Implementacja | `builtin` |
| Warunki odwracalności | Z parametrami zmienia ustawienia sesji w katalogu stanu, poza koszem; reset: true albo nowe wartości je przywracają. |

<a id="examples"></a>

## Przykłady

Praca w katalogu projektu z tokenem w środowisku:

```nurt example
session base: "/home/user/app" env: {"API_TOKEN": "token-value"}
```

Aktywacja środowiska wirtualnego Pythona dla późniejszych uruchomień:

```nurt example
session venv: "/home/user/app/.venv"
```

Pokazanie stanu sesji:

```nurt example
session
```

Usunięcie zmiennej z programów sesji i zapomnienie wszystkiego innego:

```nurt example
session reset: true env: {"HTTP_PROXY": ""}
```

Ograniczenie liczby otwartych plików późniejszych uruchomień i zakaz plików core,
tak jak robi to `ulimit -n 4096; ulimit -c 0`:

```nurt example
session max_open_files: 4096 core_dump: false
```

Krótkie wyniki późniejszych wywołań sesji: mniej szczegółów, statystyka
różnic zamiast ich wierszy, postać zwięzła:

```nurt example
session defaults: {verbosity: "quiet", diff: "stat", format: "compact"}
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_MISSING_PARAM` | Wywołanie nie ma sesji. | Podaj parametr wywołania `session`. |
| `E_NOT_FOUND` | `base` lub `venv` nie jest katalogiem. | Podaj istniejący katalog. |
| `E_PATH_RELATIVE` | `base` lub `venv` jest względne, a wywołanie nie ma `base`. | Podaj ścieżkę bezwzględną. |
| `E_INVALID_VALUE` | `env` wskazuje zmienną z `=` w nazwie albo limit, maska lub wartość nice jest poza zakresem. | Podaj nazwę bez `=`; maskę w cyfrach ósemkowych od 000 do 777; wartość nice od -20 do 19. |
| `E_OS_ONLY` | W systemie Windows ustawiono maskę, limit otwartych plików, rozmiaru pliku lub stosu. | Ustaw `max_processes`, `max_cpu` lub `max_memory`, które Windows ma. |
| `E_CONFIG` | Silnik nie ma katalogu stanu. | Skonfiguruj katalog stanu silnika. |

<a id="related"></a>

## Powiązane

`run`, `jobs`, `history`, `limits`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
