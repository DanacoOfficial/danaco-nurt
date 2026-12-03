---
command: exec
group: system
summary: Zastępuje proces konsoli programem po zakończeniu programu wywołania.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->

# exec

## Składnia {#synopsis}

```text
exec <command> [name: value]...
```

## Opis {#description}

Zastępuje proces wiersza poleceń programem, tak jak robi to `exec` powłoki.
Służy do plików programów i wywołań wiersza poleceń, które kończą się
przekazaniem procesu innemu programowi: skryptu uruchamiającego serwer, punktu
wejścia kontenera.

`exec` nie uruchamia programu od razu. Rozwiązuje program i sprawdza jego limity
tak jak `run`, a następnie zachowuje żądanie. Zastąpienie następuje po
zakończeniu programu, który zawiera `exec`, po zapisaniu jego wpisu dziennika i
wypisaniu jego raportu, i tylko wtedy, gdy program zakończył się powodzeniem;
po niepowodzeniu konsola informuje w strumieniu błędów, że zastąpienie
pominięto, i kończy się kodem niepowodzenia. Zapisuj `exec` jako ostatnią
instrukcję programu: instrukcje po nim wykonują się przed zastąpieniem, a drugie
`exec` kończy się błędem `E_INVALID_VALUE`.

**Systemy uniksowe.** Obraz procesu jest zastępowany (`execvp`): program zachowuje
identyfikator procesu, rodzica, sesję, standardowe strumienie i dyspozycje
sygnałów konsoli, a kod zakończenia procesu jest kodem zakończenia programu.
`priority`, `max_cpu`, `max_memory`, `umask` i pozostałe limity stosują się do
programu, tak jak `nice`, `ulimit` i `umask` przed `exec` w powłoce.

**Windows.** Obrazu procesu nie można tam zastąpić, więc program rozpoczyna
się w nowym procesie, konsola na niego czeka i kończy się jego kodem
zakończenia; `priority` stosuje się jako klasa priorytetu. Limity czasu
procesora, pamięci i procesów kończą się błędem `E_OS_ONLY`, ponieważ egzekwuje
je tylko obiekt zadania; poprawką jest `run`, który uruchamia program w takim
obiekcie. `umask`, `max_open_files`, `max_file_size` i `max_stack` kończą się
tak samo, ponieważ Windows nie ma ich odpowiedników.

**Dziennik i raport.** Wpis programu, który zawiera `exec`, jest kompletny przed
zastąpieniem i zapisuje zastąpienie jako skutek nieodwracalny (`process
replaced by <program>`); `undo` wpisu go nie cofa. Raport jest wypisywany przed
uruchomieniem programu, a program pisze potem do strumieni konsoli. Zmiany
wykonane przez program nie są wykrywane ani zapisywane w dzienniku, ponieważ
konsoli już nie ma, aby je wykryć: użyj `run`, gdy zmiany mają zostać zapisane.

Zastąpić można tylko proces wiersza poleceń: program podany jako argumenty
(`nurt exec ...`, `nurt <program>`), plik programu i skrypt. Sesja
interaktywna, serwery (`nurt serve`, `nurt mcp`) i interfejs C obsługują wiele
programów i kończą się błędem `E_UNSUPPORTED` z poprawką `run`.

## Parametry {#parameters}

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `command` | `list<text>` | wymagany | Program i argumenty; pierwszy element to program. |
| `cwd` | `path` | parametr wywołania base, w przeciwnym razie bieżący katalog procesu | Katalog roboczy programu. |
| `env` | `map<text>` | none | Zmienne środowiskowe do ustawienia. |
| `inherit_env` | `enum(all\|none)` | `all` | Dziedziczy środowisko konsoli albo zaczyna od pustego. |
| `max_cpu` | `duration` | none | Limit czasu procesora (ulimit -t); nie w systemie Windows. |
| `max_memory` | `size` | none | Limit pamięci (ulimit -v); nie w systemie Windows. |
| `priority` | `enum(low\|normal\|high) \| int` | `normal` | Priorytet szeregowania: low, normal, high albo wartość nice od -20 do 19, jak podaje ją nice -n. |
| `umask` | `text \| int` | none | Maska tworzenia plików programu w cyfrach ósemkowych, 022 lub "022"; tylko systemy uniksowe. |
| `max_open_files` | `int` | none | Limit otwartych plików programu (ulimit -n); tylko systemy uniksowe. |
| `max_processes` | `int` | none | Limit procesów konta (ulimit -u); tylko systemy uniksowe. |
| `max_file_size` | `size` | none | Limit rozmiaru pliku zapisywanego przez program (ulimit -f); tylko systemy uniksowe. |
| `max_stack` | `size` | none | Limit stosu programu (ulimit -s); tylko systemy uniksowe. |
| `core_dump` | `bool` | none | false zabrania plików core (ulimit -c 0). |
| `io_priority` | `enum(idle\|low\|normal\|high)` | none | Priorytet wejścia i wyjścia dysku programu (ionice); tylko Linux. |

## Wejście i wyjście {#input-and-output}

| Forma | Wejście | Wyjście |
|---|---|---|
| default | `none` | `effect` |

Daje jeden rekord `effect`: `action` to `replace`, `target` to proces konsoli,
a `after` to program.

## Skutek {#effect}

| Właściwość | Wartość |
|---|---|
| Kategoria | `run` |
| Skutek | `process` |
| Odwracalność | `irreversible` |
| Implementacja | `builtin` |
| Warunki odwracalności | Zastąpienia nie można cofnąć. Zmiany programu zastępującego nie są wykrywane. |

## Przykłady {#examples}

Przekazanie procesu serwerowi, jako ostatni wiersz pliku uruchamiającego.

```nurt example
exec ["/usr/local/bin/server", "--port", "8080"] cwd: "/srv/app"
```

Przekazanie procesu programowi z czystym środowiskiem i niższym priorytetem.

```nurt example
exec ["/usr/bin/env"] cwd: "/srv/app" inherit_env: none env: {"LANG": "C"} priority: 10
```

Ograniczenie liczby plików, które program może otworzyć, i zakaz plików core,
tak jak robi to `ulimit -n 1024; ulimit -c 0; exec ...`.

```nurt example
exec ["/usr/bin/make", "test"] cwd: "/srv/app" max_open_files: 1024 core_dump: false umask: "027"
```

## Błędy {#errors}

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_UNSUPPORTED` | Proces obsługuje inne programy i nie można go zastąpić. | Użyj `run`. |
| `E_PROGRAM_NOT_FOUND` | Programu nie ma w `PATH`. | Podaj program wraz z katalogiem. |
| `E_OS_ONLY` | Limit, którego Windows nie ma. | Użyj `run` dla limitów czasu procesora, pamięci i procesów. |
| `E_INVALID_VALUE` | Maska, limit lub wartość nice jest poza zakresem albo program już zastępuje proces. | Popraw wartość; zapisz jedno `exec`. |
| `E_SPAWN` | Programu nie można uruchomić w chwili zastąpienia. | Sprawdź uprawnienia pliku. |

## Powiązane {#related}

`run`, `limits`, `session`.
