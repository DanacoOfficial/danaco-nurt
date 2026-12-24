---
command: watch
group: system
summary: Zgłasza zmiany plików i katalogów w chwili, gdy zachodzą.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/watch.md -->
<!-- Responsibility:   Documents watch.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# watch

<a id="synopsis"></a>

## Składnia

```text
watch <path> [name: value]...
```

<a id="description"></a>

## Opis

`watch` obserwuje pliki i katalogi przez mechanizm systemu (inotify w Linuksie,
FSEvents w macOS, `ReadDirectoryChangesW` w Windows) i zwraca jeden rekord `map`
dla każdej zmiany. Jest odpowiednikiem `fs.watch` i `chokidar` z Node.js,
`inotifywait` i `fswatch` oraz `System.IO.FileSystemWatcher` z PowerShell.

Strumień jest leniwy: etap po `watch` widzi każdy rekord w chwili zmiany, a
polecenie kończy się po `count` rekordach, po `duration` albo po anulowaniu
wykonania. Bez `count` i `duration` działa do anulowania, które kończy strumień
błędem `E_CANCELLED`; obowiązuje je limit czasu programu jak każde polecenie,
które czeka, a `duration` podnosi ten limit tak jak `sleep`.

Rekord ma następujące pola:

| Pole | Zawartość |
|---|---|
| `event` | `create`, `modify`, `remove` lub `rename`. |
| `path` | Ścieżka, która się zmieniła; przy zmianie nazwy nowa ścieżka. |
| `type` | `file`, `directory` lub `unknown` (usunięty wpis, którego rodzaju system nie podaje). |
| `from` | Tylko przy zmianie nazwy zgłoszonej przez system jako para: stara ścieżka. |
| `at` | Chwila, w której zmiana została zgłoszona. |

Przeniesienie z obserwowanego katalogu jest zgłaszane jako `remove`, a
przeniesienie do niego jako `create`, ponieważ drugi koniec nie jest
obserwowany. Plik zapisany przez zapis pliku tymczasowego i jego przemianowanie na cel (zapis Nurta, którego plik tymczasowy to `.nurt-tmp-<operacja>-<indeks>`, oraz edytory, których pliki tymczasowe nazywają się `<nazwa>.tmp`, `<nazwa>.swp`, `<nazwa>~` lub `.goutputstream-<id>`) jest zgłaszany jako jedno `create` celu, gdy cel nie istniał w chwili rozpoczęcia obserwacji ani później, a jako jedno `modify`, gdy istniał; plik tymczasowy Nurta nie daje własnego rekordu. Powtórzone modyfikacje jednej ścieżki w czasie `debounce` są
zgłaszane raz, więc edytor albo program, który zapisuje plik w kilku krokach,
daje jeden rekord; pozostałe zdarzenia nigdy nie są łączone. `glob` zachowuje
ścieżki, których pełna ścieżka lub nazwa pasuje do wzorca, a `events` rodzaje
zmian, na których zależy wywołaniu. Odczyty plików nie są nigdy zgłaszane.

System może gubić zdarzenia, gdy napływa ich wiele naraz; polecenie zgłasza to,
co otrzyma, i nie czyta katalogów ponownie. Nieistniejąca ścieżka kończy
polecenie błędem `E_NOT_FOUND`, zanim zacznie czekać. Katalog jest obserwowany
razem z katalogami poniżej, chyba że `recursive: false`.
Dowiązanie symboliczne poniżej katalogu jest obserwowane jako wpis, bez wchodzenia
do celu; dowiązanie podane jako ścieżka prowadzi do celu.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `path` | `list<path>` | wymagany | Pliki i katalogi do obserwowania. |
| `events` | `list<enum(create\|modify\|remove\|rename)>` | `[create, modify, remove, rename]` | Rodzaje zmian do zgłaszania. |
| `recursive` | `bool` | `true` | Obserwuje także katalogi poniżej katalogu. |
| `glob` | `glob` | brak | Zgłasza tylko ścieżki, których pełna ścieżka lub nazwa pasuje do wzorca. |
| `count` | `int` | `0` | Kończy po tylu rekordach; 0 oznacza brak limitu. |
| `duration` | `duration` | brak | Kończy po tym czasie; bez niego polecenie działa do anulowania wykonania. |
| `debounce` | `duration` | `100ms` | Zgłasza raz powtórzone modyfikacje jednej ścieżki w tym czasie. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Postać | Wejście | Wyjście |
|---|---|---|
| domyślna | `none` | `map` |

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `source` |
| Skutek | `read` |
| Odwracalność | `read` |
| Implementacja | `builtin` |
| Oczekiwanie | zawsze blokuje wywołanie |

Polecenie tylko odczytuje. Nie otwiera operacji kosza, a jego sprawdzenie
statyczne zgłasza obserwowane ścieżki i to, że polecenie czeka.

<a id="examples"></a>

## Przykłady

Oczekiwanie na pierwszą zmianę pliku konfiguracji, najdłużej dziesięć minut:

```nurt example
watch "/home/user/app/config.toml" count: 1 duration: 10m
```

Zgłaszanie nowych plików katalogu, z rodzajem każdego:

```nurt example
watch "/home/user/incoming" events: [create] duration: 1h |> select path type
```

Zgłaszanie zmian plików Rust w drzewie, bez katalogów:

```nurt example
watch "/home/user/app/src" glob: "*.rs" events: [create, modify] duration: 30m |> filter type == "file"
```

Obserwowanie jednego katalogu bez podkatalogów, z łączeniem zapisów, które
następują w ciągu sekundy:

```nurt example
watch "/home/user/logs" recursive: false debounce: 1s duration: 5m
```

Oczekiwanie na nowe archiwum i wypisanie go:

```nurt example
watch "/home/user/incoming" glob: "*.zip" events: [create] count: 1 duration: 1h |> select path
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_MISSING_PARAM` | Brakuje `path`. | Podaj pliki lub katalogi do obserwowania. |
| `E_INVALID_VALUE` | `path` lub `events` jest puste, zdarzenie nie jest jednym z czterech, `count` lub czas jest ujemny albo `glob` nie jest wzorcem. | Popraw wartość zgodnie z opisem w komunikacie. |
| `E_TYPE` | Parametr ma wartość innego typu. | Podaj wartość typu z tabeli. |
| `E_NOT_FOUND` | Obserwowana ścieżka nie istnieje. | Utwórz ścieżkę albo obserwuj jej katalog. |
| `E_PERMISSION` | System odmawia obserwowania ścieżki. | Sprawdź uprawnienia ścieżki. |
| `E_LIMIT` | System nie ma więcej obserwacji, na przykład wyczerpał się limit obserwacji inotify. | Obserwuj mniej katalogów z `recursive: false` albo podnieś limit systemu. |
| `E_IO` | Mechanizm systemu zawiódł, gdy polecenie czekało. | Uruchom polecenie ponownie. |
| `E_CANCELLED` | Wykonanie zostało anulowane. | Uruchom polecenie ponownie. |
| `E_TIMEOUT` | Upłynął limit czasu programu. | Podaj `duration` albo podnieś limit. |

<a id="related"></a>

## Powiązane

`sleep`, `find`, `filter`, `select`, `http.serve`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
