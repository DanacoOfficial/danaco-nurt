---
command: ask
group: text
summary: Zadaje użytkownikowi pytanie w terminalu i zwraca odpowiedź.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/ask.md -->
<!-- Responsibility:   Documents ask.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# ask

<a id="synopsis"></a>

## Składnia

```text
ask <prompt> [name: value]...
```

<a id="description"></a>

## Opis

`ask` zapisuje pytanie na standardowe wyjście błędów procesu i czyta jeden
wiersz z jego standardowego wejścia. Jest postacią Nurt poleceń `read -p` i
`select` powłoki oraz `Read-Host`. Wynikiem jest jeden rekord `value` z
odpowiedzią jako tekstem, który zachowuje `let` (`let name = ask "Name: "`,
a potem `@name.value`).

Z `choices` pytanie jest menu. Wybory są wypisane z numerami od 1, a
odpowiedzią jest numer albo tekst wyboru; wynikiem jest tekst wyboru.
Odpowiedź, która nie jest wyborem, jest pytana ponownie, a trzecia taka
odpowiedź kończy pytanie błędem `E_INVALID_VALUE`. Z `default` pusty wiersz
jest odpowiedzią `default`; bez niego pusty wiersz pytania swobodnego jest
pustym tekstem.

`ask` potrzebuje użytkownika przy terminalu: proces działa w sesji
interaktywnej (`nurt repl` albo wiersz poleceń uruchomiony z terminala), a jego
standardowe wejście i standardowe wyjście są terminalami. Wywołanie bez
terminala, takie jak agent, skrypt uruchomiony z potoku albo usługa, nie ma kogo
zapytać, więc `ask` kończy się błędem `E_INTERACTIVE`, zanim cokolwiek
przeczyta. Jego `fix` jest postacią, która działa bez terminala: odpowiedź jest
parametrem skryptu, zadeklarowanym przez `params` i podanym w wierszu poleceń
(`nurt run script.nurt answer: "value"`), a menu jest parametrem typu
`enum(a, b, c)`. Wejście, które kończy się przed odpowiedzią, także jest
błędem `E_INTERACTIVE`.

Odpowiedź nie jest ukrywana podczas pisania, więc `ask` nie jest postacią dla
hasła; program, który o nie pyta, uruchamia się przez `run … terminal: true`.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `prompt` | `text` | wymagany | Pytanie. |
| `choices` | `list<text>` | brak | Zmień pytanie w menu: odpowiedzią jest numer albo tekst jednego z wyborów. |
| `default` | `text` | pusta odpowiedź to pusty tekst | Odpowiedź pustego wiersza. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Postać | Wejście | Wyjście |
|---|---|---|
| domyślna | `none` | `value` |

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

Zapytanie o imię i zachowanie odpowiedzi.

```nurt example
let name = ask "Name: "
```

Poproszenie użytkownika o wybór jednej z trzech wartości.

```nurt example
ask "Colour? " choices: ["red", "green", "blue"]
```

Odpowiedź dla pustego wiersza.

```nurt example
ask "Port? " default: "8080"
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_INTERACTIVE` | wywołanie nie ma terminala dla użytkownika albo wejście się skończyło | zadeklaruj odpowiedź jako parametr skryptu przez `params` i podaj ją w wierszu poleceń |
| `E_INVALID_VALUE` | trzy odpowiedzi z rzędu nie były żadnym z wyborów | odpowiedz numerem albo tekstem wyboru |
| `E_TYPE` | pytanie albo wartość domyślna nie jest tekstem, albo wybory nie są listą tekstów | podaj tekst, a dla `choices` listę tekstów |
| `E_MISSING_PARAM` | brakuje pytania | podaj pytanie jako pierwszy argument |

<a id="related"></a>

## Powiązane

`run`, `evaluate`, `eval`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
