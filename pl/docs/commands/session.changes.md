---
command: session.changes
group: session
summary: Wymienia pliki zmienione w sesji wraz z liczbą operacji, dodanymi i usuniętymi wierszami oraz jedną różnicą na plik.
since: 0.1.5
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/session.changes.md -->
<!-- Responsibility:   Documents session.changes.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# session.changes

<a id="synopsis"></a>

## Składnia

```text
session.changes [name: value]...
```

<a id="description"></a>

## Opis

`session.changes` odpowiada w jednym wywołaniu na pytanie „co zmieniła ta sesja”.
Czyta wpisy logu sesji i wymienia każdy plik, który sesja zmieniła, raz, w
kolejności ścieżek: zmianę netto od stanu, jaki plik miał przed pierwszą operacją
sesji, do stanu, jaki ma teraz. Plik, który zmieniono i zmieniono z powrotem, nie
jest wymieniany. Nic nie jest zmieniane, żaden numer operacji nie jest zużywany, a
żaden model nie musi śledzić operacji.

Każdy plik jest jednym rekordem `change` z tymi polami:

| Pole | Znaczenie |
|---|---|
| `path`, `action` | plik i jego zmiana netto: `create`, `modify`, `delete` lub `rename` |
| `from`, `to` | źródło i miejsce docelowe przeniesionego pliku |
| `operations` | liczba operacji sesji, które dotknęły pliku |
| `added`, `removed` | wiersze dodane i usunięte między pierwszą a bieżącą zawartością; nieobecne dla zawartości binarnej, dla pliku większego niż 4 MiB i gdy kosz nie zachował poprzedniej zawartości |
| `size_before`, `size_after`, `hash_before`, `hash_after` | rozmiar i skrót zawartości przed pierwszą operacją i teraz |
| `flags` | uwagi o zmianie, wymienione niżej |
| `diff` | z `diff: true` jedna różnica unified na plik |

`diff` pliku jest jedną różnicą między jego zawartością sprzed pierwszej operacji
zakresu a jego bieżącą zawartością; nie jest ciągiem różnic operacji. Plik
utworzony ma różnicę względem pustej zawartości, a plik usunięty względem swojej
ostatniej zawartości.

Flagi to `changed_outside_nurt` (bieżąca zawartość różni się od zawartości
pozostawionej przez ostatnią operację sesji, więc program lub człowiek zmienił
plik po sesji: liczniki i różnica opisują bieżącą zawartość), `binary`,
`too_large_to_compare`, `previous_content_not_kept` (kosz nie mógł zachować
poprzedniej zawartości, więc liczniki nie są podawane) oraz `directory`.

Pierwszy rekord strumienia opisuje cały wynik: `summary` zlicza operacje, pliki,
katalogi, jedne i drugie według działania, pliki zmienione poza koszem oraz operacje zakresu,
które wygasły, a `after` nazywa sesję, pierwszą i ostatnią operację oraz wygasłe
operacje. Pliki, które zmieniły wygasłe operacje, nie występują na liście, co ten
rekord uwidacznia; dopóki sesja jest aktywna (`nurt-log.session_idle`), jej
najnowsze operacje (`nurt-log.session_max_ops`, domyślnie 500) nie wygasają przez
limity kroków i wieku.

Operacje są porządkowane według numeru, nigdy według czasu, więc wynik nie zależy od
zegara systemu.

Tekst jest zwięzły. Pierwszy wiersz zlicza wynik (`OK session.changes · 3 files ·
3 created · +9 −0 · ops 22101–22104`: pliki i ile z nich utworzono, zmieniono,
usunięto i przemianowano, dodane i usunięte wiersze, pliki zmienione poza koszem
i operacje, które wygasły, gdy takie są, oraz pierwsza i ostatnia operacja). Następuje
tabela z kolumnami `path`, `action`, `size`, `added`, `removed` i `operations` oraz
`flags` i `from`, gdy plik je ma; rozmiar jest rozmiarem po zmianie, a dla pliku
usuniętego rozmiarem przed nią. Skrót zawartości nie jest pokazywany, tekst
szczegółowy (`verbosity: detailed`) dodaje jego pierwsze osiem cyfr, a rekordy, a więc
i JSON, zachowują pełny skrót i pierwszy rekord, który opisuje wynik.

`since` ogranicza zakres do operacji po numerze operacji, po znaczniku
ustawionym przez `session.mark` albo zatwierdzonych po czasie (`ago(10m)` lub
czas bezwzględny); nieznany znacznik kończy się błędem `E_NOT_FOUND`.
`path` zachowuje pliki w ścieżce lub poniżej niej. `glob` zachowuje pliki, których
ścieżka pasuje do wzorca; wzorzec bez separatora, taki jak `*.rs`, pasuje do nazw
plików na dowolnej głębokości. `agent` wybiera sesję innego agenta; bez niego jest
używana sesja wywołania, jak w `history`. Wywołanie bez sesji i bez `agent` kończy
się błędem `E_MISSING_PARAM`.

Cele, które nie są plikami (wartości rejestru, odwołania repozytorium), nie są
wymieniane. Polecenie czyta pliki, które sesja zmieniła; plik, którego nie można
odczytać, kończy wywołanie błędem `E_IO`.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `since` | `int \| instant \| text` | pierwsza operacja sesji | Tylko operacje po tym numerze operacji, po tym znaczniku sesji albo zatwierdzone po tym czasie (`ago(10m)` lub czas bezwzględny). |
| `path` | `path` | brak | Tylko ten plik albo pliki pod tym katalogiem. |
| `glob` | `glob` | brak | Tylko pliki, których ścieżka pasuje do wzorca; wzorzec bez separatora pasuje do nazw plików na dowolnej głębokości. |
| `diff` | `bool` | `false` | Dodaje jedną różnicę na plik, od jego zawartości przed pierwszą operacją do jego bieżącej zawartości. |
| `agent` | `text` | bieżąca sesja | Wymienia zmiany zapisane przez tę sesję; sesja identyfikuje agenta. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Postać | Wejście | Wyjście |
|---|---|---|
| domyślna | `none` | `change` |

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `log` |
| Skutek | `read` |
| Odwracalność | `read` |
| Implementacja | `builtin` |

<a id="examples"></a>

## Przykłady

Wymienienie tego, co zmieniła bieżąca sesja:

```nurt example
session.changes
```

Wymienienie zmian z jedną różnicą na plik:

```nurt example
session.changes diff: true
```

Wymienienie zmian wykonanych od ustawienia znacznika `build`:

```nurt example
session.changes since: "build"
```

Wymienienie plików Rust, które sesja zmieniła pod jednym katalogiem:

```nurt example
session.changes path: "/home/user/app/src" glob: "*.rs"
```

Wymienienie tego, co zmienił inny agent:

```nurt example
session.changes agent: "agent-a"
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_MISSING_PARAM` | wywołanie nie ma sesji ani `agent` | ustaw opcję żądania `session` albo podaj `agent` |
| `E_INVALID_VALUE` | wzorzec jest nieprawidłowy albo `since` jest puste | podaj prawidłowy wzorzec albo niepuste `since` |
| `E_NOT_FOUND` | sesja nie ma znacznika o tej nazwie | wymień znaczniki za pomocą `session.mark` |
| `E_IO` | pliku albo zawartości przechowywanej przez kosz nie można odczytać | sprawdź plik i `log.status` |

<a id="related"></a>

## Powiązane

`session.mark`, `session.summary`, `history`, `undo`, `log.status`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
