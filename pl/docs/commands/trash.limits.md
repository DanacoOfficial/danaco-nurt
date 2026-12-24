---
command: trash.limits
group: trash
summary: Pokazuje aktywne limity wygasania albo je zmienia i raportuje, ile wpisów wygaśnie.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/trash.limits.md -->
<!-- Responsibility:   Documents trash.limits.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# trash.limits

<a id="synopsis"></a>

## Składnia

```text
trash.limits [name: value]...
```

<a id="description"></a>

## Opis

`trash.limits` pokazuje limity, które decydują, jak długo kosz przechowuje
wpisy, albo je zmienia. Bez `steps`, `age` i `size` polecenie tylko odczytuje:
raportuje obowiązujące limity każdego woluminu albo woluminu, który zawiera
`volume`, wraz z poziomem konfiguracji, który ustawił każdy z nich.

Wpis wygasa, gdy przekroczony zostanie dowolny z trzech limitów:

| Limit | Klucz | Znaczenie |
|---|---|---|
| `steps` | `nurt-log.max_ops` | wpis `n` wygasa, gdy liczba późniejszych operacji zmieniających osiągnie limit; operacja zbiorcza, cofnięcie i ponowienie liczą się jako jedna operacja każde |
| `age` | `nurt-trash.max_age` | wpis wygasa, gdy jego wiek osiągnie limit; wiek jest mierzony przez `nurt-trash.age_clock` |
| `size` | `nurt-trash.max_size` | gdy bajty przechowywane na woluminie przekroczą budżet, najstarsze wpisy wygasają, aż przechowywane bajty się zmieszczą; domyślnie `10%` pojemności, co najmniej `2gib` i najwyżej `50gib` |

`unlimited` wyłącza limit. Wolne miejsce dla użytkownika jest w każdym
przypadku chronione: kosz nigdy nie przechowuje danych poniżej rezerwy
miejsca woluminu.

Limit kroków i limit wieku nie powodują wygasania najnowszych wpisów sesji,
która się nie zakończyła: sesja się zakończyła, gdy przez
`nurt-log.session_idle` (domyślnie 4 godziny) nie wykonała żadnej operacji, a do
tego czasu jej najnowsze wpisy w liczbie `nurt-log.session_max_ops` (domyślnie
500) pozostają możliwe do cofnięcia niezależnie od liczby i wieku, także po
obniżeniu `steps` lub `age`. Jej starsze wpisy wygasają według limitów. Budżet rozmiaru i potrzeba wolnego miejsca dotyczą każdego
wpisu, więc brak miejsca nadal zwalnia zawartość, nigdy nie odrzuca operacji i
jest zgłaszany zwykłym znacznikiem `irreversible`. Wpisy bez sesji,
które tworzy wiersz poleceń, liczą się razem jako jedna sesja konta.

Każdy limit jest rozstrzygany osobno z siedmiu poziomów, w rosnącej kolejności
pierwszeństwa: wartości domyślne wbudowane, plik systemowy, plik użytkownika,
plik projektu `.nurt.toml` (tylko dla zaufanego projektu), plik wskazany przez
`NURT_CONFIG`, zmienne środowiskowe `NURT_TRASH_*` i `NURT_LOG_MAX_OPS` oraz ustawienia czasu
wykonania wprowadzone tym poleceniem. `nurt-trash.volume."<mount>".*` ma
pierwszeństwo przed kluczem ogólnym tego samego poziomu.

Dolny próg ochrony, `nurt-log.floor.max_ops` i `nurt-trash.floor.max_age`, ustawia
administrator w pliku systemowym albo aplikacja osadzająca. Niższa wartość z
dowolnego poziomu, w tym z tego polecenia, jest podnoszona do progu i
raportowana jako `raised_to_floor`. Wartości z pliku projektu są podnoszone do
co najmniej 10 kroków i 5 minut.

Obniżenie limitu działa natychmiast: wpisy ponad nowy limit wygasają w trakcie
wywołania, od najstarszych. Podniesienie limitu nigdy nie przywraca wpisów, które
już wygasły. Ze wspólnym parametrem `preview: true` polecenie raportuje
obowiązujące limity i wpisy, które by wygasły, i niczego nie zmienia.

`scope: session` zachowuje limity do końca sesji żądania albo do upływu
`session.ttl` bez wywołań sesji. `scope: user` zapisuje sekcje `[nurt-log]` (limit kroków) i `[nurt-trash]` (limit wieku, budżet rozmiaru) pliku
konfiguracji użytkownika, albo tabelę `[nurt-trash.volume."<mount>"]` z `volume`,
zachowując jego komentarze i układ. Brakujące katalogi pliku są tworzone. Zmiana
jest zapisywana jako wpis kosza rodzaju `trash.limits`, który nie liczy
się jako krok; `undo` tego wpisu przywraca poprzednią zawartość pliku.
`scope: user` wymaga skonfigurowania lokalizacji pliku konfiguracji
użytkownika dla kosza; w przeciwnym razie wywołanie, które ustawia limit,
kończy się błędem `E_UNSUPPORTED`, a wywołanie bez `steps`, `age` i `size` tylko
raportuje.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `steps` | `int \| enum(unlimited)` | brak | Maksymalna liczba przechowywanych wpisów. |
| `age` | `duration \| enum(unlimited)` | brak | Maksymalny wiek przechowywanych wpisów. |
| `size` | `size \| percent \| enum(unlimited)` | brak | Maksymalny rozmiar kosza jako rozmiar, taki jak 20gib, udział woluminu, taki jak "10%", albo udział wolnego miejsca, taki jak "50%free". |
| `scope` | `enum(session\|user)` | `session` | Zmienia limity dla tej sesji albo trwale dla konta. |
| `volume` | `path` | brak | Tylko kosz woluminu, który zawiera tę ścieżkę. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Postać | Wejście | Wyjście |
|---|---|---|
| domyślna | `none` | `log_state`, `effect`, `row` |

Bez `steps`, `age` i `size` wyjściem jest jeden rekord `log_state` na
wybrany wolumin, jak z `log.status`. W przeciwnym razie wyjściem jest jeden
rekord `effect` rodzaju `trash.limits`: `after.applied` podaje, czy nowe
limity zostały ustawione, `after.expiring` wymienia wpisy, które wygasają (albo
wygasłyby z `preview`), `after.expiring_bytes` podaje ich rozmiar logiczny, a
`after.volumes` wymienia obowiązujące limity każdego wybranego woluminu wraz z
ich źródłami. Po nim następuje rekord `row` z limitami, które podało wywołanie
(`steps`, `age` i `size`, zapisane tak, jak zapisuje je konfiguracja), `scope`,
liczbą wpisów, które wygasają (`expiring`), i informacją, czy limity zostały
ustawione (`applied`).
Pierwszy wiersz tekstu powstaje z rekordu `row` (`OK trash.limits · age 2h ·
scope session`, a `· 3 entries expiring`, gdy wpisy wygasają) i nie mówi, że nic nie
dopasowano, ponieważ polecenie nie wybiera celów.

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `log` |
| Skutek | `local` |
| Odwracalność | `reversible` |
| Implementacja | `builtin` |
| Warunki odwracalności | Przywrócenie poprzednich limitów nie przywraca wpisów, które wygasły przy nowych limitach; bez parametrów polecenie tylko odczytuje. |

Limity cofa się, ustawiając je ponownie. Wpisów, które wygasły przy nowych
limitach, nie można przywrócić; wynik zawiera wtedy znacznik nieodwracalności
`trash_entries_expired`. Bez parametrów polecenie tylko odczytuje.

<a id="examples"></a>

## Przykłady

Pokaż limity każdego woluminu i poziomy, które je ustawiły:

```nurt example
trash.limits
```

Zachowaj ostatnie 10 operacji przez pięć minut w tej sesji:

```nurt example
trash.limits steps: 10 age: 5m
```

Zachowaj ostatnie 100 operacji przez jedną dobę w tej sesji:

```nurt example
trash.limits steps: 100 age: 24h
```

Ogranicz kosz na woluminie projektu do jednej dziesiątej jego pojemności,
trwale dla konta:

```nurt example
trash.limits size: "10%" scope: user volume: "/home/user/project"
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_INVALID_VALUE` | wartość jest poza zakresem albo `scope: session` jest użyte przez żądanie bez sesji | użyj wartości z zakresu; ustaw opcję żądania `session` albo użyj `scope: user` |
| `E_NOT_FOUND` | żaden wolumin kosza nie zawiera `volume` | pomiń `volume` albo wskaż ścieżkę na woluminie z koszem |
| `E_CONFIG` | plik konfiguracji użytkownika nie jest prawidłowym TOML ani UTF-8 | popraw plik, a następnie powtórz wywołanie |
| `E_UNSUPPORTED` | `scope: user` i żaden plik konfiguracji użytkownika nie jest skonfigurowany dla kosza | skonfiguruj lokalizację pliku konfiguracji użytkownika albo użyj `scope: session` |
| `E_IO` | nie można zapisać pliku kosza ani konfiguracji | sprawdź uprawnienia katalogu stanu |

<a id="related"></a>

## Powiązane

`log.status`, `trash.purge`, `trash.pin`, `trash.space`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
