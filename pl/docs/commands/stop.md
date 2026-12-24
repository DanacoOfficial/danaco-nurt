---
command: stop
group: core
summary: Zatrzymuje zadania, procesy lub usługi.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/stop.md -->
<!-- Responsibility:   Documents stop.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# stop

<a id="synopsis"></a>

## Składnia

```text
job|process|service |> stop [name: value]...
```

<a id="description"></a>

## Opis

Zatrzymuje każde zadanie wejściowe: sygnał `signal` trafia do całej grupy
procesów lub obiektu zadania programu, a po upływie `grace` pozostałe procesy
są zabijane. Polecenie wraca po zakończeniu zadania i zapisaniu jego rekordu
końcowego, wykrytych zmian oraz wpisu kosza.

Zatrzymać można tylko zadania uruchomione i wstrzymane. Rekordy zadań i
procesów obsługuje ta implementacja (sygnał trafia do procesu rekordu
`process`); rekordy usług obsługują implementacje poleceń systemowych,
wybierane według rodzaju rekordu wejściowego.

`stop` bierze rekordy z poprzedniego etapu i nie może rozpoczynać programu.
`stop "j1"`, `stop 4242` i `stop "nginx"` są odrzucane kodem `E_TYPE`, a `fix`
błędu zawiera program do wysłania w zamian. Rodzaj wynika z kształtu
identyfikatora: `j` z cyframi to zadanie, liczba całkowita to proces, a każdy
inny tekst to usługa. Lista, która miesza rodzaje, dostaje po jednym programie
na identyfikator, ponieważ różne rodzaje czytają różne źródła.

| Zapis | Program w `fix` |
|---|---|
| `stop "j1"` | `jobs "j1" \|> stop` |
| `stop 4242` | `processes pid: 4242 \|> stop` |
| `stop "nginx"` | `services "nginx" \|> stop` |

`signal` jest dowolnym sygnałem systemu, podanym nazwą (`usr1`, `SIGUSR1`,
`winch`) lub numerem (`10`); `signals` je wypisuje. `signals` podaje nazwy w postaci
systemu (`TERM`, `USR1`); `stop` czyta nazwę pisaną dowolną wielkością liter, więc
`signal: TERM` zostaje poprawione na `signal: term`, a `signal: "TERM"` jest czytane
bez zmian. `terminate`, `kill`,
`interrupt` i `hangup` domyślnie kończą program. Każdy inny sygnał program może
obsłużyć, więc `stop` po jego wysłaniu czeka `grace` na zakończenie, a potem
zabija program; `signal` wysyła sygnał i pozostawia program uruchomiony.
Wstrzymany program, który zatrzymuje `terminate` lub inny sygnał niż `stop`,
jest najpierw wznawiany, aby sygnał do niego dotarł.

W systemie Windows `terminate`, `interrupt`, `hangup` i `kill` kończą program,
tak jak `TerminateProcess`, a grupa programów konsoli otrzymuje wcześniej
zdarzenie konsoli, gdy konsola jest wspólna. `quit` i `break` są przerwaniem
konsoli, a `stop`, `tstp` i `cont` wstrzymują i wznawiają każdy wątek procesu.
Każdy inny sygnał, na przykład `usr1` lub `winch`, nie ma odpowiednika w
systemie Windows i kończy się błędem `E_OS_ONLY`; poprawką jest `signals`,
które wypisuje sygnały wraz z ich odpowiednikami w systemie Windows.

**Uprawnienie.** Jednostki systemowe wymagają administratora: zapisz `privilege: elevated` na etapie. `undo` wpisu uruchamia usługi, które zatrzymało polecenie; zatrzymanie procesu lub zadania jest nieodwracalne.

```nurt
services name: "nginx" |> stop privilege: elevated
```

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `signal` | `enum(terminate\|kill\|interrupt\|hangup\|term\|int\|hup\|quit\|usr1\|usr2\|cont\|stop\|tstp\|winch\|alrm\|pipe\|chld\|abrt\|ill\|trap\|bus\|fpe\|segv\|ttin\|ttou\|urg\|xcpu\|xfsz\|vtalrm\|prof\|io\|pwr\|sys\|stkflt\|emt\|info\|break) \| int \| text` | `terminate` | Sygnał wysyłany jako pierwszy: nazwa, na przykład usr1 lub SIGUSR1, albo numer; po sygnale innym niż terminate, kill, interrupt i hangup następuje zabicie po grace, gdy program działa dalej. |
| `grace` | `duration` | `5s` | Czas oczekiwania, zanim proces zostanie zabity. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Forma | Wejście | Wyjście |
|---|---|---|
| default | `job`, `process`, `service` | `effect` |

Wejściem są rekordy `job`, `process` lub `service`. Daje jeden rekord `effect`
na każdy rekord wejściowy; dla zadania jego pole `job` zawiera końcowy rekord
zadania ze stanem `stopped`.

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `run` |
| Skutek | `external` |
| Odwracalność | `irreversible` |
| Implementacja | `builtin` |

<a id="examples"></a>

## Przykłady

Zatrzymanie zadania `j7`.

```nurt example
jobs "j7" |> stop
```

```text expected
stopped  job:j7
```

Zatrzymanie od razu wszystkich uruchomionych zadań, bez okresu karencji.

```nurt example
jobs state: running |> stop signal: kill
```

Przerwanie zadania `j3` i zabicie go po dziesięciu sekundach.

```nurt example
jobs "j3" |> stop signal: interrupt grace: 10s
```

Poproszenie procesu roboczego o zakończenie sygnałem `SIGQUIT` i zabicie go po
dwóch sekundach.

```nurt example
processes pid: 4132 |> stop signal: quit grace: 2s
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_JOB_STATE` | Zadanie już się zakończyło albo utraciło nadzorcę. | Odczytaj zadanie za pomocą `jobs "j7"`. |
| `E_UNKNOWN_JOB` | Żadne zadanie nie ma tego identyfikatora. | Użyj jednego z identyfikatorów w `candidates`. |
| `E_TIMEOUT` | Nadzorca zadania nie odpowiedział. | Odczytaj stan za pomocą `jobs "j7"`. |
| `E_INVALID_VALUE` | `signal` nie jest nazwą ani numerem sygnału tego systemu. | Wypisz sygnały poleceniem `signals`. |
| `E_OS_ONLY` | Sygnał nie ma odpowiednika w systemie Windows. | Wypisz odpowiedniki poleceniem `signals`. |

<a id="related"></a>

## Powiązane

`jobs`, `suspend`, `resume`, `remove`, `signal`, `signals`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
