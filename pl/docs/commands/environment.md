---
command: environment
group: system
summary: Wyświetla zmienne środowiskowe wraz z ich wartościami.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/environment.md -->
<!-- Responsibility:   Documents environment.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# environment

<a id="synopsis"></a>

## Składnia

```text
environment [<name>] [name: value]...
```

<a id="description"></a>

## Opis

`environment` wyświetla zmienne środowiskowe jako rekordy
`environment_variable` z polami `name`, `value` i `scope`. Wartości są
wyświetlane bez zmian i nigdy nie są maskowane.

`name` wybiera zmienne. Tekst wybiera jedną zmienną według jej nazwy,
porównywanej z uwzględnieniem wielkości liter w systemach Linux i macOS oraz
bez jej uwzględniania w systemie Windows. Wzorzec wybiera każdą zmienną, której
nazwa do niego pasuje.

| `scope` | Zmienne | Systemy |
|---|---|---|
| `process` | środowisko procesu konsoli | wszystkie |
| `user` | trwałe zmienne konta, `registry:/HKCU/Environment` | Windows |
| `machine` | trwałe zmienne komputera, `registry:/HKLM/SYSTEM/CurrentControlSet/Control/Session Manager/Environment` | Windows |

Trwałe zmienne typu `REG_EXPAND_SZ` są wyświetlane bez rozwijania odwołań, takich
jak `%USERPROFILE%`. Wartość, która nie jest poprawnym UTF-8, jest wyświetlana
z nieprawidłowymi bajtami zastąpionymi znakiem U+FFFD; raport zawiera jedną
uwagę `encoding_changed` dla każdej takiej zmiennej.

Zakres `process` obejmuje środowisko procesu, w którym działa silnik. Pod
`nurt serve` (także `nurt serve --stdio`) jest to proces serwera, odziedziczony
po programie, który go uruchomił, a nie środowisko klienta: protokół
`nurt-rpc/1` nie przenosi zmiennych klienta, a wywołanie `run` nie ma pola
`env`. Zmienna widoczna dla `environment` pod `serve` musi więc istnieć w
środowisku procesu serwera w chwili jego uruchomienia; klient ustawia ją w
środowisku uruchamianego procesu `nurt serve`. Zmiana środowiska klienta po
uruchomieniu serwera nie jest widoczna. Parametr `env:` polecenia `run` dotyczy
wyłącznie uruchamianego programu i nie zmienia wyniku `environment`.

Systemy Linux i macOS nie mają trwałych zmiennych poza plikami profilu, więc
`scope: user` i `scope: machine` kończą się tam błędem `E_OS_ONLY`. Trwałe
zmienne zmienia się poleceniami `environment.set` i `environment.unset`: w
systemie Windows wartość rejestru, co dodatkowo powiadamia działające programy
za pomocą `WM_SETTINGCHANGE`; w systemach Linux i macOS wiersz pliku profilu,
takiego jak `~/.profile` lub `~/.zshenv`, albo pliku `/etc/environment`.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `name` | `text \| regex` | brak | Nazwa zmiennej lub wzorzec. |
| `scope` | `enum(process\|user\|machine)` | `process` | Zmienne tego procesu albo trwałe zmienne użytkownika lub komputera w systemie Windows. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Postać | Wejście | Wyjście |
|---|---|---|
| domyślna | `none` | `environment_variable` |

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

Wyświetlenie ścieżki wyszukiwania procesu konsoli:

```nurt example
environment "PATH"
```

```text expected
name: PATH
scope: process
```

Wyświetlenie zmiennych, których nazwy zaczynają się od `CARGO_`:

```nurt example
environment /^CARGO_/
```

Wyświetlenie trwałych zmiennych konta w systemie Windows:

```nurt example
environment scope: user
```

Ustawienie trwałej zmiennej konta:

```nurt example
environment.set "EDITOR" "code"
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_OS_ONLY` | `scope: user` lub `scope: machine` poza systemem Windows. | Użyj `scope: process` albo zmień zmienną poleceniem `environment.set`. |
| `E_REGEX` | `name` jest nieprawidłowym wzorcem. | Popraw wzorzec. |
| `E_TYPE` | `name` nie jest ani tekstem, ani wzorcem, albo `scope` nie jest wymienioną wartością. | Przekaż nazwę, wzorzec lub jeden z wymienionych zakresów. |
| `E_PRIVILEGE` | Nie można odczytać klucza rejestru dla tego zakresu. | Uruchom konsolę na koncie, które może odczytać ten klucz. |
| `E_IO` | Nie można odczytać klucza rejestru dla tego zakresu z innej przyczyny. | Sprawdź klucz poleceniem `list "registry:/HKCU/Environment"`. |

<a id="related"></a>

## Powiązane

`host`, `environment.set`, `environment.unset`, `session`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
