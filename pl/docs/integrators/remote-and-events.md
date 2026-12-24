<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/integrators/remote-and-events.md -->
<!-- Responsibility:   Documents Remote instances and events. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-05 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

<a id="remote-instances-and-events"></a>

# Zdalne instancje i zdarzenia

<a id="syntax-trees-for-another-device"></a>

## Drzewa składni dla innego urządzenia

Host, który uruchamia programy na innej maszynie (serwerze, kontenerze, urządzeniu), parsuje program lokalnie i wysyła drzewo składni:

1. `parse` na lokalnej konsoli zwraca po poprawkach drzewo `nurt-ast/1`.
2. Host stosuje swoją politykę przez `check` dla tego samego programu.
3. Host wysyła żądanie z `ast` do zdalnej instancji własnym transportem (SSH, gniazdo, kolejka komunikatów) do działającego tam `nurt serve`:

<!-- schema: request -->
```json
{
  "nurt": "1.0",
  "ast": {
    "nurt": "1.0",
    "program": {
      "statements": [
        {
          "t": "pipeline",
          "head": {
            "t": "stage",
            "name": "list",
            "args": [{"value": {"t": "text", "v": "/srv/app"}}]
          },
          "stages": []
        }
      ]
    }
  },
  "options": {"base": "/srv/app", "session": "s-17"}
}
```

Zdalna instancja nie poprawia drzewa ponownie, więc uruchamiany jest program sprawdzony przez politykę. Drzewo w nowszej wersji, niż instancja obsługuje, jest odrzucane z `E_AST_VERSION`, który wymienia nieznane węzły. Połączenie, uwierzytelnianie i wybór urządzenia należą do hosta.

<a id="events"></a>

## Zdarzenia

`nurt serve` wysyła powiadomienia `nurt/event` bez `id`; parametrami jest dokument `nurt-event/1`, który `libnurt` przekazuje także do `nurt_event_cb`. Każde zdarzenie ma `t` (typ), `seq` (od 1, w obrębie wykonania), `time` oraz, gdy żądanie ma identyfikator, `request`.

| Typ | Zawartość |
|---|---|
| `exec.started` | `ast_hash`, `effect` |
| `exec.finished` | `status`, `error` |
| `progress` | `command`, `phase`, `done`, `total`, `bytes`, `message` |
| `job.started` | `id`, `label`, `command` (lista łańcuchów), `cwd`, `pid`, `started` |
| `job.output` | `id`, `stream` (`stdout`, `stderr`), `cursor`, `lines`, `bytes` |
| `job.progress` | `id`, `percent`, `line` |
| `job.finished` | `id`, `state` (`exited`, `failed`, `stopped`, `timed_out`), `exit_code`, `signal`, `elapsed`, `output_file`, `changes`, `summary`, `stdout_tail`, `stderr_tail`, `op` |
| `log` | `level`, `message`, `source` |

`summary` zdarzenia `job.finished` jest opcjonalne i zawiera werdykt zadania w jednym wierszu: identyfikator, końcowy stan zadania (`exited`, `failed`, `stopped`, `timed_out`, `stalled`, `limit` lub `lost`), kod zakończenia (`exit 101`) albo, dla zadania zakończonego sygnałem, sygnał (`signal kill`) oraz, gdy znaleziono wyjście rozpoznanego narzędzia, narzędzie z liczbami błędów i ostrzeżeń. Części są oddzielone ` · `, na przykład `j3 failed · exit 101 · cargo 3 errors, 1 warnings` lub `j4 exited · exit 0`. Klient, który pokazuje koniec zadania w tle, pokazuje ten wiersz zamiast odczytywać zadanie; `id` i `output_file` wskazują zadanie i jego plik wyjściowy. Pola nie ma w zdarzeniach wcześniejszych wersji, więc klient musi przyjmować zdarzenia bez niego.

`stdout_tail` i `stderr_tail` zdarzenia `job.finished` zawierają ostatnie wiersze standardowego wyjścia i standardowego wyjścia błędów zadania (najwyżej 20 wierszy każde, najwyżej 8192 bajty tekstu łącznie); `op` jest numerem operacji dziennika, która zawiera zmiany plików zadania i którą przyjmuje `undo`. Trzech pól nie ma, gdy są puste, więc klient musi przyjmować zdarzenia bez nich.

<a id="notifications-about-jobs-in-the-mcp-server"></a>

### Powiadomienia o zadaniach w serwerze MCP

Serwer MCP modułu `nurt-mcp` wysyła zdarzenia zadania do klienta, który je uruchomił, aby agent, który uruchomił zadanie w tle, dowiedział się o jego zakończeniu bez odpytywania. Włącza je ustawienie `mcp.notify_jobs` (wartość logiczna, domyślnie `true`, nie jest kluczem pliku projektu); `false` je wyłącza. Z włączonym ustawieniem:

- `job.started` i `job.finished` zadania, które nadal działa w chwili powrotu wywołania, które je uruchomiło, są wysyłane jako `notifications/message` z rejestratorem `nurt.job` i poziomem `notice`, także po zakończeniu wywołania. Zadanie, które kończy się przed powrotem swojego wywołania, jest częścią wyniku wywołania i nie jest ogłaszane.
- `data` zdarzeń `job.started` i `job.finished` jest obiektem o jednym kształcie. Pola wspólne to `text` (jeden wiersz o długości najwyżej 200 znaków: dla początku `<id> started`, z ` · <label>`, gdy program ma etykietę; dla końca werdykt, czyli `summary` zdarzenia `job.finished`, na przykład `j3 failed · exit 101 · cargo 3 errors, 1 warnings`, albo, gdy zdarzenie go nie ma, identyfikator, końcowy stan i kod zakończenia lub sygnał), `job` (identyfikator zadania Nurt, na przykład `j3`), `state` (`running` dla początku; `exited`, `failed`, `stopped`, `timed_out` lub `ended` dla końca), `program` (nazwa programu bez katalogu i argumentów), `label` (`null` bez etykiety) i `started` (czas początku). Koniec dodaje wynik zadania, tak aby agent nie potrzebował kolejnego wywołania: `elapsed_ms`, `exit_code`, `signal`, `stdout_tail` i `stderr_tail` (ostatnie wiersze strumieni: najwyżej 20 wierszy każdy i najwyżej 300 znaków w wierszu; dłuższy wiersz kończy się znakiem `…`), `changes` (liczba wykrytych zmian plików), `op` (numer operacji, który przyjmuje `undo`; `null`, gdy przebieg nie zapisał zmian) i `output_file`. `jobs "j3" view: result` zwraca pełny wynik.
- Połączenie otrzymuje tylko zadania uruchomione przez nie: jedno połączenie stdio albo jedną sesję HTTP. W transporcie HTTP powiadomienia są wysyłane w strumieniu otwartym przez `GET /mcp`; sesja bez tego strumienia ich nie otrzymuje.
- Powiadomienia są wysyłane do chwili, gdy klient wybierze poziom przez `logging/setLevel`; poziom wyższy niż `notice` je wtedy zatrzymuje. Zadanie, które kończy się po rozłączeniu klienta albo zamknięciu sesji, nie powoduje błędu ani opóźnienia.
- Powiadomienie jest kolejkowane bez oczekiwania: klient, który nie czyta swoich powiadomień, traci nadmiarowe, nigdy wyniku wywołania.

To, czy powiadomienie dociera do modelu, zależy od klienta MCP: wielu klientów zapisuje `notifications/message` w dzienniku dla użytkownika i nie dodaje go do kontekstu modelu. Przepływ, który nie może zależeć od klienta, odczytuje zadanie przez `jobs`.

Powiadomienie w strumieniu `nurt serve`:

<!-- schema: rpc -->
```json
{
  "jsonrpc": "2.0",
  "method": "nurt/event",
  "params": {
    "seq": 3,
    "time": "2026-11-22T10:15:02Z",
    "request": "7",
    "t": "job.output",
    "id": "j-4",
    "stream": "stdout",
    "cursor": "o-120",
    "lines": ["compiling", "linking"],
    "bytes": 17
  }
}
```

To samo zdarzenie jako parametr `nurt_event_cb`:

<!-- schema: event -->
```json
{"seq": 4, "time": "2026-11-22T10:15:09Z", "request": "7", "t": "exec.finished", "status": "ok", "error": null}
```

Program uruchomiony przez `run ... background: true` od razu zwraca rekord `job`. Host śledzi zadanie przez zdarzenia lub odczytuje jego wyjście przyrostowo przez `jobs <id> since: <cursor>`; `stop`, `retry` i `remove` działają na zadaniu. Subskrypcje, filtrowanie wierszy wyjścia i dostarczanie zdarzeń do kontekstu modelu należą do hosta.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
