---
command: signals
group: system
summary: Wypisuje sygnały systemu wraz z numerami, działaniami domyślnymi i odpowiednikami w systemie Windows.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/signals.md -->
<!-- Responsibility:   Documents signals.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# signals

<a id="synopsis"></a>

## Składnia

```text
signals [<signal>]
```

<a id="description"></a>

## Opis

Wypisuje sygnały systemu, w którym działa polecenie, wraz z numerami tego
systemu: `kill -l` powłoki. Numery różnią się między systemami, na przykład
`USR1` ma numer 10 w systemie Linux i 30 w systemie macOS, dlatego numer
zapisany w programie jest zawsze odczytywany według tej listy.

Każdy rekord ma pola `name` (bez przedrostka `SIG`, wielkimi literami),
`number`, `action` (co sygnał robi z programem, który go nie obsługuje ani nie
ignoruje: `terminate`, `core_dump`, `ignore`, `stop` lub `continue`),
`description` i `windows`. `windows` jest działaniem systemu, które sygnał
oznacza w systemie Windows, albo `null`, gdy Windows nie ma odpowiednika:
`ctrl_c_event`, `ctrl_break_event`, `terminate_process`, `suspend_threads` lub
`resume_threads`. W systemie Windows nazwy są standardowe, z numerami systemu
Linux, i dodany jest rekord `BREAK`.

`signals "usr1"` i `signals 10` dają rekord jednego sygnału i kończą się błędem
`E_INVALID_VALUE` dla nazwy lub numeru, których system nie ma, oraz błędem
`E_NOT_FOUND` dla numeru bez nazwy.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `signal` | `enum(terminate\|kill\|interrupt\|hangup\|term\|int\|hup\|quit\|usr1\|usr2\|cont\|stop\|tstp\|winch\|alrm\|pipe\|chld\|abrt\|ill\|trap\|bus\|fpe\|segv\|ttin\|ttou\|urg\|xcpu\|xfsz\|vtalrm\|prof\|io\|pwr\|sys\|stkflt\|emt\|info\|break) \| int \| text` | none | Tylko ten sygnał, podany nazwą lub numerem. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Forma | Wejście | Wyjście |
|---|---|---|
| default | `none` | `any` |

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `source` |
| Skutek | `read` |
| Odwracalność | `read` |
| Implementacja | `builtin` |

<a id="examples"></a>

## Przykłady

Wypisanie wszystkich sygnałów systemu.

```nurt example
signals
```

Ustalenie numeru `SIGUSR1` w tym systemie.

```nurt example
signals usr1 |> select number
```

Pokazanie, co każdy sygnał oznacza w systemie Windows.

```nurt example
signals |> select name windows
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_INVALID_VALUE` | Tekst nie jest sygnałem tego systemu. | Wypisz sygnały poleceniem `signals`. |
| `E_NOT_FOUND` | System nie ma sygnału o tym numerze. | Wypisz sygnały poleceniem `signals`. |

<a id="related"></a>

## Powiązane

`signal`, `stop`, `suspend`, `resume`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
