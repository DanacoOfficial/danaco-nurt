---
command: next
group: core
summary: Odczytuje następną część skróconego wyniku.
since: 0.1.1
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/next.md -->
<!-- Responsibility:   Documents next.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# next

<a id="synopsis"></a>

## Składnia

```text
next [<id>] [<count>] [name: value]...
```

<a id="description"></a>

## Opis

`next` zwraca następną część wyniku, który wcześniejsza odpowiedź skróciła.
Pierwsza odpowiedź polecenia pozostaje krótka; jedno kolejne wywołanie zwraca
następną część, potem następną, aż do końca.

Tekst odpowiedzi ma jeden budżet: `output.budget_chars` znaków (domyślnie
4000). Parametr wywołania `budget_chars` zastępuje go w jednym wywołaniu, a `0`
oznacza brak limitu. Tekst do wielkości budżetu jest podawany w całości, bez
wcześniejszego cięcia: wyjście `run`, wiersze tabeli, tekst `read`, `search`,
różnica, raport zmiany i błąd pokazują każdy wiersz, dopóki odpowiedź mieści się w
budżecie. Dłuższy tekst jest cięty wyłącznie na końcu wiersza: ostatniego, który
mieści się w budżecie, a w przeciwnym razie pierwszego, gdy kończy się w granicach
podwójnego budżetu. Tylko dłuższy wiersz (plik zminifikowany) jest cięty między
dwoma znakami. Lista rekordów jest cięta wyłącznie między rekordami, a jej
pierwszy wiersz podaje `shown 50 of 120`. Tekst kończy się jednym wierszem
podsumowania, który wskazuje jeden plik z pełnym tekstem i jedno wywołanie
czytające następną część:

```text
[shown 120 of 301 lines, 4000 of 10001 chars · full: /home/user/.local/state/nurt/results/continuations/c1.txt · next]
```

Plik zawiera cały tekst odpowiedzi, zapisany raz, i jest usuwany razem z
kontynuacją (`continuation.max_age`, domyślnie 1 h); konsola bez katalogu stanu
nie zapisuje pliku, a wiersz go nie podaje. `next` podaje następny budżet (4000
znaków) tego samego tekstu, bez powtórzonych i bez brakujących znaków; `next all`
podaje całą resztę. Liczba podana w wywołaniu (`next 200`) jest długością części.
Po ostatniej części `next` odpowiada, że nic nie zostało. Limit dotyczy formatów
`text`, `markdown` i `compact`; format `json` podaje raport w całości. Przy
`output.budget_chars = 0` tekst nigdy nie jest cięty. Wcześniejszy klucz
`output.first_chars` pozostaje aliasem `output.budget_chars`; gdy jest ustawiony,
zastępuje budżet.

Tekst jest podawany w całości, niezależnie od budżetu, gdy wywołanie zawiera
parametr wywołania `max_chars` (`0` oznacza brak limitu) lub `save_to`. `read` z
parametrem wywołania `limit` podaje najwyżej tyle wierszy poniżej wiersza
nagłówka, a resztę zachowuje dla `next`. Całe wyjście `run` pozostaje w pliku
buforowym, którego ścieżkę podaje wynik.

Odpowiedź, która pomija wiersze, rekordy, bajty lub końce długich wierszy,
zawiera pole `continuation`, a jej tekst kończy się wskazówką „more: next”. Gdy
tekst takiej odpowiedzi jest także cięty, `next` podaje najpierw resztę tekstu,
a potem następne wiersze lub rekordy; ostatnia część tekstu kończy się wtedy
`[end of this text; more: next]`.

| Pole `continuation` | Znaczenie |
|---|---|
| `id` | krótki identyfikator, `c1`, `c2`, … w obrębie sesji konsoli |
| `unit` | `chars`, `lines`, `records` lub `bytes` |
| `shown` | jednostki w dotychczas udzielonych odpowiedziach |
| `remaining` | jednostki jeszcze niezwrócone; `-1`, gdy nie są znane z góry |
| `cut_lines` | wiersze pokazanej części, które zostały skrócone |

Wskazówką jest „more: next”, gdy kontynuacja jest najnowsza, a w przeciwnym
razie „more: next c3”. Formy wywołania to:

| Wywołanie | Forma skrócona | Wynik |
|---|---|---|
| `next` | `next` | następna część najnowszej kontynuacji |
| `next id: c3` | `next c3` | następna część kontynuacji `c3` |
| `next count: 200` | `next 200` | część o 200 jednostkach z pola `unit`: znakach uciętego tekstu (200 znaków to około dwóch wierszy), rekordach listy albo wierszach wyjścia; wartość domyślna to rozmiar pierwszej odpowiedzi |
| `next c3 count: 200` | `next c3 200` | oba |
| `next id: c3 all: true` | `next c3 all` | wszystko, co zostało z `c3` |
| `next id: c3 full_lines: true` | `next c3 full` | skrócone wiersze `c3`, w całości |
| `next all: true` | `next all` | wszystko, co zostało |
| `next full_lines: true` | `next full` | wiersze ostatnio pokazanej części, które zostały skrócone, w całości |

Identyfikator, liczba oraz słowa `all` i `full` są pozycyjne; samo słowo `all`
lub `full` oznacza parametr o tym samym znaczeniu. Formy długie pozostają
ważne i dają ten sam wynik.

Rozmiar części bez podanej liczby. Część rekordów lub tekstu ma rozmiar pierwszej odpowiedzi: strona wywołania (`limit`, domyślnie 50) albo `output.budget_chars` znaków (domyślnie 4000). Parametr wywołania `budget_chars` podany w wywołaniu `next` ustawia rozmiar jego części tekstu; `0` podaje całą resztę. Część wierszy, czyli tego, co `run` o wyjściu większym niż 1 MiB pomija w swoim rekordzie, to `limit` podany w wywołaniu albo, w jego braku, `output.budget_chars` podzielone przez 100 wierszy (40 przy wartości domyślnej; gdy klucz ma wartość `0`, przyjmowana jest wartość domyślna klucza), nigdy mniej wierszy, niż pokazała pierwsza odpowiedź. `next` jest potrzebne tylko wtedy, gdy raport zawiera `continuation` z `remaining` różnym od `0`; odpowiedź bez `continuation` jest kompletna, a wywołanie z `max_chars` lub `save_to` otrzymuje tekst w całości.

Wynik, w którego wywołaniu nie podano `limit`, jest podawany w całości, gdy ma
do jednej strony i połowy następnej (75 rekordów lub zmian przy stronie
domyślnej): cięcie dodałoby kontynuację i jedno wywołanie więcej dla kilku
pozostałych rekordów. Wywołanie z `limit` otrzymuje dokładnie tyle rekordów.

Część ma ten sam typ rekordu co pierwsza odpowiedź polecenia odczytu oraz typ
rekordu `line` dla wyjścia `run`, więc potok może ją kontynuować:
`next |> filter severity == "error"`. Wywołanie z dalszymi etapami odczytuje
rekordy: pomija resztę tekstu i kończy się błędem `E_INVALID_VALUE`, gdy
pozostał tylko tekst. `next` nigdy nie oblicza wyniku ponownie. Odczytuje resztę ze źródła, które zachowała pierwsza odpowiedź:

| Polecenie | Źródło kontynuacji |
|---|---|
| `run` | plik wyjściowy uruchomienia (wiersze): wiersze między początkiem a końcem odpowiedzi; wybór wierszy jest kontynuowany od pierwszego wiersza pliku |
| `search`, `find`, `list`, `read`, `lines`, `diff`, `git.log`, `git.diff`, `git.blame`, `history`, `processes`, `ports`, `services`, `package.list`, `package.search`, `query`, `sql` i inne polecenia odczytu | obliczony wynik zachowany w katalogu stanu, w kolejności odpowiedzi |
| `logs` | kursor zapytania z chwili pierwszej odpowiedzi, tak aby części nie nakładały się ani nie pomijały zdarzeń, które nadejdą później |
| potok | wynik jego ostatniego etapu |

Szczegóły części. `next` po ostatnich wierszach wyniku, który skracał wiersze,
odczytuje skrócone wiersze w całości, tak jak `next full`; `next full` dla
wyniku bez skróconych wierszy daje pustą część, a dla kontynuacji zapytania z
kursorem (`logs`) kończy się błędem `E_INVALID_VALUE`. Wynik pokazujący wybór
wierszy (`show: errors`) jest kontynuowany od pierwszego wiersza pliku, więc
jego części powtarzają wiersze już pokazane. `run`, którego `stdout` i
`stderr` są oba skrócone, kontynuuje jeden strumień po drugim. Gdy jeden
program ma kilka etapów skracających wyjście (na przykład dwa `run`),
kontynuowany jest pierwszy z nich w kolejności programu; pozostałe są dostępne
przez własne pliki wyjściowe. `next` uruchamia zapytanie z kursorem (`logs`)
ponownie z opcjami pierwszego wywołania (`session`, `base`, `timeout`).
Kontynuacja należy do sesji, która ją utworzyła: inna sesja otrzymuje
`E_CONTINUATION_EXPIRED`. Wynik większy niż `continuation.max_size` nie jest
zachowywany; odpowiedź nie ma `continuation`, a uwaga wyjaśnia powód.

`next` jest poleceniem odczytu: niczego nie zmienia, nie zapisuje wpisu
kosza i nie kosztuje skutku w `E_ONE_EFFECT`. Odpowiedź zawiera własne
`continuation` z tym samym `id`, dopóki coś pozostaje; ostatnia część ma
`remaining: 0` i nie ma wskazówki. Czas życia i miejsce zachowanych wyników
ustalają `continuation.max_age` (1 godzina), `continuation.max_count` (50) i
`continuation.max_size` (256 MiB); najstarsza kontynuacja jest usuwana
najpierw, a wyniki są usuwane po zakończeniu sesji konsoli.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `id` | `int \| field \| text` | najnowsza kontynuacja | Kontynuacja do odczytu, `c3`; także długość (`next 2000`, znaki tekstu) lub słowa `all` i `full`. |
| `count` | `int \| field \| text` | rozmiar pierwszej odpowiedzi | Długość części w jednostce kontynuacji: znaki tekstu, rekordy listy, wiersze wyjścia. |
| `all` | `bool` | `false` | Odczytuje wszystko, co zostało. |
| `full_lines` | `bool` | `false` | Odczytuje w całości wiersze ostatnio pokazanej części, które zostały skrócone. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Postać | Wejście | Wyjście |
|---|---|---|
| domyślna | `none` | `any` |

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

Odczyt następnej części najnowszego skróconego wyniku; bez zachowanego wyniku
wywołanie kończy się błędem `E_CONTINUATION_EXPIRED`:

```nurt example
next
```

```text expected
E_CONTINUATION_EXPIRED
```

Odczyt 200 jednostek kontynuacji `c3`:

```nurt example
next c3 200
```

Odczyt wszystkiego, co zostało z najnowszej kontynuacji, i policzenie tego:

```nurt example
next all |> count
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_CONTINUATION_EXPIRED` | kontynuacja jest starsza niż `continuation.max_age`, została usunięta przez `continuation.max_count` lub `continuation.max_size` albo żadna nie jest zachowana; `next_steps` zawiera wywołanie, które ją utworzyło | uruchom ponownie wywołanie z `next_steps` |
| `E_INVALID_VALUE` | `count` jest mniejsze niż 1 albo identyfikator nie ma postaci `cN` | podaj liczbę co najmniej 1 i identyfikator, taki jak `c3` |

<a id="related"></a>

## Powiązane

`run`, `search`, `find`, `list`, `logs`, `help skill: "large-results"`.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
