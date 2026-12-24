---
command: stdin
group: system
summary: Odczytuje standardowe wejście procesu jako wiersze, tekst, JSON lub bajty.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/stdin.md -->
<!-- Responsibility:   Documents stdin.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# stdin

<a id="synopsis"></a>

## Składnia

```text
stdin [name: value]...
```

<a id="description"></a>

## Opis

`stdin` odczytuje to, co program otrzymuje na standardowym wejściu procesu, i
zwraca to jako rekordy. To samo dają skryptowi Node.js `process.stdin` i
`fs.readFileSync(0)`, skryptowi powłoki `cat` i `read`, a skryptowi PowerShell
`$input`, dzięki czemu program języka może być filtrem:
`echo data | nurt run program.nurt`.

Postać `as` wybiera rekordy:

| `as` | Rekordy |
|---|---|
| `lines` (domyślna) | Jeden rekord `map` na wiersz, z polami `no` (od 1) i `text` bez zakończenia wiersza (`\n` lub `\r\n`); ostatni wiersz może nie mieć zakończenia, a puste wejście nie daje rekordu. |
| `text` | Jeden rekord z `text`, całym wejściem, i jego rozmiarem `size` w bajtach. |
| `json` | Elementy dokumentu JSON: jeden rekord na element tablicy i jeden rekord dla obiektu; element, który nie jest obiektem, jest polem `value` swojego rekordu. |
| `bytes` | Jeden rekord z `bytes` i jego rozmiarem `size`, dla wejścia, które nie jest tekstem. |

Odczyt kończy się z końcem wejścia. Ogranicza go `max_bytes`, które kończy
polecenie błędem `E_LIMIT`, gdy wejście jest dłuższe, oraz `timeout`, które
kończy je błędem `E_TIMEOUT`, gdy nadawca nie zamknie wejścia na czas;
anulowane wykonanie kończy oczekiwanie od razu. Wejście, które nie jest tekstem
UTF-8, jest odrzucane błędem `E_BINARY` dla `lines`, `text` i `json`, a
nieprawidłowy JSON błędem `E_DOC_PARSE`.

**Terminal.** Gdy standardowe wejście jest terminalem, `stdin` kończy się błędem
`E_INTERACTIVE`, ponieważ program, który czeka na klawiaturę, o której nie
uprzedził, zawiesiłby się. `terminal: true` odczytuje z terminala do końca
wejścia (Ctrl-D w systemach Unix, Ctrl-Z i Enter w Windows).

**Protokół.** W `nurt serve`, `nurt mcp` i `nurt lsp` standardowe wejście niesie
protokół, a `stdin` kończy się błędem `E_UNSUPPORTED` zamiast odczytywać bajty,
które nie są dla programu.

Wejście jest zużywane: drugie wywołanie zastaje koniec wejścia, więc program
odczytuje standardowe wejście raz i zachowuje rekordy przez `let`.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `as` | `enum(lines\|text\|json\|bytes)` | `lines` | Postać rekordów: jeden rekord na wiersz, jeden rekord z tekstem, elementy dokumentu JSON albo jeden rekord z bajtami. |
| `max_bytes` | `size` | `16mib` | Największe wejście; dłuższe kończy polecenie błędem E_LIMIT. |
| `timeout` | `duration` | `30s` | Czas, w którym wejście musi się zakończyć. |
| `terminal` | `bool` | `false` | Odczyt z terminala do końca jego wejścia; bez tego terminal jest odrzucany. |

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
statyczne zgłasza, że czeka, i podnosi limit czasu programu do `timeout`, tak jak
`sleep`.

<a id="examples"></a>

## Przykłady

Policzenie wierszy, które napływają na standardowe wejście:

```nurt example
stdin |> count
```

Zachowanie wierszy zawierających błąd:

```nurt example
stdin |> filter text ~ /error/i |> select no text
```

Odczyt tablicy JSON z potoku i zachowanie elementów, które się nie powiodły:

```nurt example
stdin as: json |> filter status != "ok" |> select id status
```

Zapisanie całego wejścia do pliku:

```nurt example
stdin as: text |> select text |> write "/home/user/input.txt" mode: overwrite
```

Odczyt najwyżej 1 MiB i oczekiwanie na nadawcę najwyżej pięć sekund:

```nurt example
stdin as: lines max_bytes: 1mib timeout: 5s |> first 10
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_INVALID_VALUE` | `as` nie jest jedną z czterech postaci, `max_bytes` jest ujemne albo `timeout` nie jest dłuższy niż zero. | Popraw wartość zgodnie z opisem w komunikacie. |
| `E_TYPE` | Parametr ma wartość innego typu. | Podaj wartość typu z tabeli. |
| `E_INTERACTIVE` | Standardowe wejście jest terminalem. | Przekaż dane potokiem albo podaj `terminal: true`. |
| `E_UNSUPPORTED` | Standardowe wejście niesie protokół `serve`, `mcp` lub `lsp`. | Przekaż dane jako parametr albo w pliku. |
| `E_LIMIT` | Wejście jest dłuższe niż `max_bytes`. | Podnieś `max_bytes`. |
| `E_TIMEOUT` | Wejście nie zakończyło się w ramach `timeout`. | Zamknij wejście u nadawcy albo podnieś `timeout`. |
| `E_BINARY` | Wejście nie jest tekstem UTF-8. | Odczytaj je z `as: bytes`. |
| `E_DOC_PARSE` | `as: json`, a wejście nie jest prawidłowym JSON. | Sprawdź nadawcę. |
| `E_IO` | Odczyt standardowego wejścia się nie powiódł. | Uruchom program ponownie. |
| `E_CANCELLED` | Wykonanie zostało anulowane. | Uruchom polecenie ponownie. |

<a id="related"></a>

## Powiązane

`lines`, `read`, `watch`, `filter`, `select`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
