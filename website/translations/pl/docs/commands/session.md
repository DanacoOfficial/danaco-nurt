---
command: session
group: core
summary: Pokazuje lub zmienia stan sesji: katalog bazowy, zmienne środowiskowe i środowisko wirtualne.
since: 0.1.5
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->

# session

## Składnia {#synopsis}

```text
session [name: value]...
```

## Opis {#description}

Sesja jest tożsamością, której `history` i `jobs` już używają: parametrem
wywołania `session` albo sesją konsoli. `session` przechowuje w katalogu stanu
trzy ustawienia sesji, aby późniejsze wywołania sesji ich nie powtarzały:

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
  lub `run` jest ścieżką, przed którą ten katalog jest umieszczany.

Parametry obowiązują razem i dodają się do stanu, więc `session env: {"A": "1"}`
a następnie `session env: {"B": "2"}` zachowuje obie zmienne. `reset: true` najpierw
zapomina stan. Katalog podany w `base` lub `venv` musi istnieć; względny jest
traktowany względem parametru wywołania `base`. Bez parametrów polecenie pokazuje
stan i niczego nie zmienia; z parametrami zmienia ustawienia sesji, które są
przechowywane poza dziennikiem. Widok tekstowy pokazuje `base` i `venv` w
całości, także gdy `base` jest katalogiem bazowym wywołania.

Wynikiem jest jeden rekord z sesją, `base`, `venv`, `env_keys` (nazwy zmiennych;
nazwa z początkowym `-` jest zmienną, która jest usuwana) i `changed`. Wartości
zmiennych nigdy nie są częścią wyniku, raportu, zdarzenia ani dziennika, które
zawierają tylko nazwy; plik stanu jest czytelny tylko dla konta silnika, a jego
nazwa jest skrótem identyfikatora sesji. Wynik `run` nie powtarza stanu sesji.

Stan sesji nie przechodzi na inną sesję i nie jest zapisywany w dzienniku; nie
można go cofnąć, a usuwa go `reset: true`. Wywołanie bez sesji kończy się błędem
`E_MISSING_PARAM`.

## Parametry {#parameters}

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `base` | `path` | brak | Katalog dla ścieżek względnych i dla cwd w późniejszych wywołaniach sesji, które nie podają base. |
| `env` | `map<text>` | brak | Zmienne dodawane do środowiska każdego run sesji; pusta wartość usuwa zmienną. |
| `venv` | `path` | brak | Środowisko wirtualne do aktywowania: ustawia VIRTUAL_ENV i umieszcza jego katalog bin (Scripts w systemie Windows) na początku PATH. |
| `reset` | `bool` | `false` | Zapomina stan sesji, zanim zaczną obowiązywać pozostałe parametry. |

## Wejście i wyjście {#input-and-output}

| Postać | Wejście | Wyjście |
|---|---|---|
| domyślna | `none` | `any` |

## Skutek {#effect}

| Właściwość | Wartość |
|---|---|
| Kategoria | `source` |
| Skutek | `read` |
| Odwracalność | `read` |
| Implementacja | `builtin` |
| Warunki odwracalności | Z parametrami zmienia ustawienia sesji w katalogu stanu, poza dziennikiem; reset: true albo nowe wartości je przywracają. |

## Przykłady {#examples}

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

## Błędy {#errors}

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_MISSING_PARAM` | Wywołanie nie ma sesji. | Podaj parametr wywołania `session`. |
| `E_NOT_FOUND` | `base` lub `venv` nie jest katalogiem. | Podaj istniejący katalog. |
| `E_PATH_RELATIVE` | `base` lub `venv` jest względne, a wywołanie nie ma `base`. | Podaj ścieżkę bezwzględną. |
| `E_INVALID_VALUE` | `env` wskazuje zmienną z `=` w nazwie. | Podaj nazwę bez `=`. |
| `E_CONFIG` | Silnik nie ma katalogu stanu. | Skonfiguruj katalog stanu silnika. |

## Powiązane {#related}

`run`, `jobs`, `history`.
