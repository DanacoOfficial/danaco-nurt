---
command: signal
group: system
summary: Wysyła sygnał, podany nazwą lub numerem, do zadań lub procesów.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/signal.md -->
<!-- Responsibility:   Documents signal.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# signal

<a id="synopsis"></a>

## Składnia

```text
job|process |> signal <signal> [name: value]...
```

<a id="description"></a>

## Opis

Wysyła `signal` do każdego zadania lub procesu wejściowego i pozostawia je
uruchomione, chyba że program kończy się z powodu sygnału. Jest to `kill
-SIGNAL` powłoki i `process.kill` Node.js. Polecenie `stop` kończy program:
wysyła sygnał i po upływie `grace` zabija program.

`signal` jest nazwą (`usr1`, `SIGUSR1`, `USR1`, `terminate`) albo numerem.
Numer jest odczytywany według tabeli systemu, w którym działa polecenie, tak
jak odczytuje go `kill`, ponieważ numery `USR1`, `USR2`, `CHLD`, `CONT` i `STOP`
różnią się między systemami Linux i macOS. `signals` wypisuje nazwy i numery.
Numer `0` niczego nie wysyła i kończy się błędem, gdy celu nie można
zasygnalizować, tak jak `kill -0`.

Zadanie otrzymuje sygnał w całej swojej grupie procesów, więc sygnał trafia do
każdego procesu zadania. Rekord procesu jest sygnalizowany osobno, po
porównaniu czasu uruchomienia procesu z czasem uruchomienia zapisanym w
rekordzie, dzięki czemu proces, który otrzymał identyfikator po zakończeniu
wylistowanego, nigdy nie zostaje zasygnalizowany. `group: true` wysyła sygnał
do całej grupy procesów danego procesu; grupa samej konsoli jest odrzucana
błędem `E_INVALID_VALUE`. Sygnały `stop` i `cont` wysłane do zadania przechodzą
przez `suspend` i `resume`, więc stan zadania i czas wstrzymania pozostają
prawdziwe.

W systemie Windows, który nie ma sygnałów, nazwy oznaczają działania systemu,
wypisane w kolumnie `windows` polecenia `signals`:

| Sygnał | Windows |
|---|---|
| `int` | `CTRL_C_EVENT` do grupy procesów programu |
| `quit`, `break` | `CTRL_BREAK_EVENT` do grupy procesów programu |
| `term`, `hup`, `abrt`, `kill` | `TerminateProcess` albo zakończenie obiektu zadania |
| `stop`, `tstp` | wstrzymanie każdego wątku procesu |
| `cont` | wznowienie każdego wątku procesu |

Zdarzenie konsoli dociera tylko do programu, który dzieli konsolę i ma własną
grupę procesów; dla innego programu polecenie kończy się błędem
`E_UNSUPPORTED`, a poprawką jest `stop`. Każdy inny sygnał, na przykład `usr1`,
`usr2`, `winch` lub `alrm`, nie ma odpowiednika i kończy się błędem
`E_OS_ONLY` z poprawką `signals`; polecenie nie udaje, że go wysłało.

**Odbiór.** Program wiersza poleceń odbiera sygnały, które go kończą, i
uruchamia procedury `on_signal interrupt`, `on_signal terminate` i
`on_signal hangup`, następnie porządki `on_exit`, a wpis, który się wykonywał,
wycofuje:

| Unix | Windows | Procedura |
|---|---|---|
| `SIGINT` | Ctrl-C, Ctrl-Break | `interrupt` |
| `SIGTERM` | wylogowanie, zamknięcie systemu | `terminate` (uruchamia też `hangup`) |
| `SIGHUP` | zamknięcie konsoli | `hangup` |

Drugi sygnał kończy proces natychmiast, dla programu, który nie reaguje na
pierwszy. W systemie Windows system kończy zamykaną konsolę po około pięciu
sekundach, więc procedury mają 4,5 sekundy. Sygnały odbiera proces wiersza
poleceń (`nurt exec`, `nurt <program>`, skrypt i plik programu); serwery
obsługują wiele programów i kończą je anulowaniem.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `signal` | `enum(terminate\|kill\|interrupt\|hangup\|term\|int\|hup\|quit\|usr1\|usr2\|cont\|stop\|tstp\|winch\|alrm\|pipe\|chld\|abrt\|ill\|trap\|bus\|fpe\|segv\|ttin\|ttou\|urg\|xcpu\|xfsz\|vtalrm\|prof\|io\|pwr\|sys\|stkflt\|emt\|info\|break) \| int \| text` | wymagany | Nazwa, na przykład usr1, SIGHUP lub terminate, albo numer systemu; 0 tylko sprawdza, czy cel można zasygnalizować. |
| `group` | `bool` | `false` | Wysyła sygnał do całej grupy procesów danego procesu; zadanie zawsze otrzymuje go jako grupa. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Forma | Wejście | Wyjście |
|---|---|---|
| default | `job`, `process` | `effect` |

Wejściem są rekordy `job` lub `process`. Daje jeden rekord `effect` na każdy
rekord wejściowy; `action` zawiera `signal` i nazwę sygnału, `before` jest
stanem celu w chwili wysłania sygnału, a dla zadania pole `job` zawiera rekord
zadania po sygnale.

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

Polecenie serwerowi, aby wczytał konfigurację ponownie.

```nurt example
processes name: "nginx" |> signal hup
```

Wysłanie `SIGUSR1` do zadania `j7`, tak jak robi to `kill -USR1`.

```nurt example
jobs "j7" |> signal usr1
```

Sprawdzenie, czy proces można zasygnalizować, bez wysyłania czegokolwiek.

```nurt example
processes pid: 4132 |> signal 0
```

Powiadomienie wszystkich procesów grupy, że terminal zmienił rozmiar.

```nurt example
processes pid: 4132 |> signal winch group: true
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_INVALID_VALUE` | Tekst nie jest sygnałem tego systemu albo grupa jest grupą konsoli. | Wypisz sygnały poleceniem `signals`. |
| `E_OS_ONLY` | Sygnał nie ma odpowiednika w systemie Windows. | Wypisz odpowiedniki poleceniem `signals`. |
| `E_UNSUPPORTED` | Zdarzenie konsoli nie dociera do programu z własną konsolą. | Zakończ program poleceniem `stop`. |
| `E_JOB_STATE` | Zadanie już się zakończyło albo utraciło nadzorcę. | Odczytaj zadanie za pomocą `jobs "j7"`. |
| `E_NOT_FOUND` | Proces już się zakończył albo jego identyfikator należy teraz do innego procesu. | Wypisz procesy ponownie. |
| `E_PERMISSION` | Konto nie może zasygnalizować procesu. | Uruchom polecenie z uprawnieniem właściciela procesu. |

<a id="related"></a>

## Powiązane

`signals`, `stop`, `suspend`, `resume`, `jobs`, `processes`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
