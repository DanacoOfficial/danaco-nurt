<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/integrators/README.md -->
<!-- Responsibility:   Documents Integrator guide. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-05 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

<a id="integrator-guide"></a>

# Przewodnik integratora

Opis dla hostów, które udostępniają agentowi AI narzędzie `nurt`: środowisk uruchomieniowych agentów, integracji z SDK, edytorów i usług uruchamiających Danaco Nurt w imieniu modelu.

| Strona | Zawartość |
|---|---|
| [Interfejsy](#interfaces) | `nurt serve`, ABI C i serwer MCP |
| [Definicja narzędzia](tool-definition.md) | `nurt schema tool`, formaty, reguły dla poszczególnych platform, grupy poleceń ładowane na żądanie |
| [Wywołania narzędzia](tool-calls.md) | argumenty i żądania, poprawki i `accept`, strony i kursory |
| [Polityka](policy.md) | polityka hosta z `check` i `preview`: zabronione polecenia, dozwolone katalogi, cele HTTP |
| [Zdalne instancje i zdarzenia](remote-and-events.md) | wysyłanie drzew składni na inne urządzenie, zdarzenia zadań w tle |
| [Wersje i zgodność](versioning.md) | wersje formatów, negocjacja protokołu, reguły zgodności |

Przykłady dla SDK modeli i frameworków agentów: `integrations/examples/`.

<a id="interfaces"></a>

## Interfejsy

| Interfejs | Transport | Zastosowanie | Zdarzenia | Izolacja |
|---|---|---|---|---|
| `nurt serve --stdio` | JSON-RPC 2.0 (`nurt-rpc/1`) przez standardowe wejście i wyjście procesu potomnego | środowiska uruchomieniowe agentów i usługi; jeden proces na sesję lub przestrzeń roboczą | powiadomienia `nurt/event` w tym samym strumieniu | osobny proces; awaria konsoli nie zatrzymuje hosta |
| `nurt serve --socket <path>` | JSON-RPC 2.0 (`nurt-rpc/1`) przez gniazdo domeny Unix albo, w systemie Windows, potok nazwany | wielu klientów jednego konta, którzy współdzielą działający proces; jedna sesja na połączenie | powiadomienia `nurt/event` w połączeniu sesji | osobny proces; połączyć może się tylko konto |
| `libnurt` (`nurt.h`) | ABI C w procesie hosta | krótkie wywołania bez skutków: `nurt_check`, `nurt_describe`, `nurt_correct`; hosty bez procesów potomnych | funkcja zwrotna `nurt_event_cb` | brak; błąd w bibliotece zatrzymuje hosta |
| `nurt mcp --stdio` | Model Context Protocol przez standardowe wejście i wyjście | klienci MCP: asystenci desktopowi i edytorowi, frameworki z obsługą MCP | powiadomienia MCP | osobny proces |
| `nurt mcp --http <address>` | Model Context Protocol, strumieniowy HTTP | serwer współdzielony przez sieć | powiadomienia MCP | osobny proces |

Podpolecenie `nurt mcp` jest obecne w kompilacjach z funkcją `mcp`; kompilacja bez niej zgłasza to podpolecenie jako niedostępne. `nurt serve` jest obecne w każdej kompilacji. Ramkowanie, metody, cykl życia, zdarzenia i kody błędów `nurt serve` są zdefiniowane w [`docs/reference/serve-protocol.md`](../reference/serve-protocol.md); ten przewodnik ich nie powtarza.

Wybór:

1. Host, który uruchamia własną pętlę agenta, używa `nurt serve --stdio`. Nadzoruje proces potomny: restartuje go po zakończeniu i kończy trwające żądania błędem wywołania. Kosz jest na dysku, więc zrestartowana konsola odzyskuje ukończone operacje.
2. Host, który tylko analizuje programy (polityka, podświetlanie, poprawki), może wywoływać `libnurt` w procesie.
3. Host, który już obsługuje MCP, uruchamia `nurt mcp`; kod nie jest potrzebny.

Wiązania językowe (`bindings/`) opakowują `nurt serve` i `libnurt` tym samym API w Pythonie, TypeScripcie, Go, Javie i .NET.

Każdy interfejs przyjmuje kopertę żądania `nurt-request/1` i zwraca odpowiedź `nurt-response/1` z raportem skutków `nurt-report/1`. Błędy języka (nieznane polecenie, nieudana asercja) są częścią raportu; błędy wywołania (nieprawidłowy JSON, nieznana metoda, zatrzymany proces) są błędami interfejsu.

<a id="backends-of-the-bindings"></a>

## Backendy wiązań

Każde wiązanie (Python, Node.js, Go, Java i .NET) sięga do silnika jednym z dwóch backendów. Backend procesowy uruchamia `nurt serve --stdio` jako proces potomny i mówi z nim protokołem `nurt-rpc/1`; wykonuje każde polecenie konsoli, z izolacją osobnego procesu, i jest obecny we wszystkich pięciu wiązaniach. Backend biblioteczny wywołuje `libnurt` w procesie hosta przez ABI C; nie ma procesu potomnego ani czasu startu, a błąd w bibliotece zatrzymuje hosta.

Warianty biblioteki. Wydania dostarczają wariant `full`: frontend języka i każdą grupę poleceń konsoli. Mniejszy wariant buduje na życzenie Danaco Official; zachowuje on wybrane cechy: `language` (parsowanie, wiązanie i wykonywanie programów) oraz grupami `code`, `directory`, `documents`, `extensions`, `git`, `log`, `network`, `remote`, `schedule` i `verify`. Polecenie grupy, której wariant nie ma, zostaje w katalogu i zgłasza, że nie ma zarejestrowanej implementacji; wariant bez `language` odpowiada `E_UNSUPPORTED` na każde żądanie, które wymaga programu. Interfejs biblioteki (`nurt.h`) jest taki sam w każdym wariancie.

| Wiązanie | Domyślnie | Backend procesowy | Backend biblioteczny |
|---|---|---|---|
| Python | `auto`: biblioteka, gdy jest obecna i zgodna, w przeciwnym razie proces | `Nurt(backend="process")` | `Nurt(backend="library")` przez `ctypes`; pakiety platformowe zawierają bibliotekę |
| Node.js | `auto`: biblioteka, gdy dodatek zostanie znaleziony i się załaduje, w przeciwnym razie proces | `backend: "process"` | `backend: "library"`: dodatek Node-API `nurt.node` pakietu platformowego |
| Go | `process` | czysty Go, dowolny cel | `library` ze znacznikiem budowy `nurt_cgo` i `libnurt` zarejestrowaną w `pkg-config` |
| Java | `AUTO`: biblioteka, gdy `nurt-ffm` jest obecny i zgodny, w przeciwnym razie proces | `BackendKind.PROCESS` | `BackendKind.LIBRARY` z artefaktem `pl.danaco-group:nurt-ffm` (Java 22 lub nowsza) |
| .NET | `Auto`: biblioteka, gdy `libnurt` zostanie znaleziona i implementuje wersję interfejsu 1.x, w przeciwnym razie proces | `Backend = Process` | `Backend = Library` |

Jak wybrać backend:

1. Host, który uruchamia polecenia zmieniające pliki lub uruchamiające programy, używa backendu procesowego. Do 0.1.9 biblioteka silnika nie miała w kompilacji produkcyjnej frontendu języka, więc polecenie wymagające programu kończyło się tam błędem `E_UNSUPPORTED`; od 0.1.10 `libnurt` zawiera frontend programu wykonywalnego, a backend procesowy pozostaje tym, który trzyma błąd silnika poza hostem.
2. Host, który tylko analizuje programy (`check`, `parse`, `correct`, `describe`, `print`) i nie może uruchomić procesu potomnego, używa backendu bibliotecznego. Oba backendy zgłaszają błędy języka tak samo, a przypadki wiązań z `conformance/bindings` działają na obu.
3. Przy `auto` wiązanie bierze bibliotekę, gdy da się jej użyć, więc host, który potrzebuje pełnego silnika, ustawia backend procesowy jawnie.
4. Biblioteki szuka się w `NURT_LIBRARY` i w pakiecie platformowym; programu wykonywalnego w `NURT_EXECUTABLE`, w pakiecie platformowym i w `PATH`.

Warunki, pod którymi wydanie oferuje backend biblioteczny jako równy procesowemu, oraz przypadki, które kroki wiązań uruchamiają dziś, opisuje [library-acceptance.md](library-acceptance.md).

<a id="calls-to-nurt-serve"></a>

## Wywołania `nurt serve`

Żądanie jest komunikatem JSON-RPC 2.0 w wersji `nurt-rpc/1`; `check` przyjmuje te same parametry co `run`. Metody, parametry i wyniki są wymienione w [opisie protokołu](../reference/serve-protocol.md):

<!-- schema: rpc -->
```json
{"jsonrpc": "2.0", "id": 1, "method": "check", "params": {"nurt": "1.0", "program": "list \"/home/user/app\""}}
```

Błąd wywołania zastępuje wynik obiektem `error`; kody i ich odwzorowanie na statusy ABI C (`-32000` minus status) są zdefiniowane w opisie protokołu:

<!-- schema: rpc -->
```json
{"jsonrpc": "2.0", "id": 2, "error": {"code": -32002, "message": "the call was cancelled", "data": {"status": "NURT_E_CANCELLED"}}}
```

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
