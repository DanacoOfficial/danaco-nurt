---
command: environment.unset
group: system
summary: Usuwa trwałą zmienną środowiska konta lub komputera.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/environment.unset.md -->
<!-- Responsibility:   Documents environment.unset.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# environment.unset

<a id="synopsis"></a>

## Składnia

```text
environment.unset <name> [name: value]...
```

<a id="description"></a>

## Opis

`environment.unset` usuwa trwałą zmienną środowiska, którą ustawiło `environment.set` albo system: wartość rejestru w systemie Windows, każdy wiersz zmiennej w `~/.profile` (`~/.zshenv` w systemie macOS) albo w `/etc/environment` w systemie Linux. Zmienna, która nie jest ustawiona, niczego nie zmienia, a raport niesie notę `unchanged`. Zmienną działającej sesji usuwa się przez `session env: {"NAME": null}`.

Zmiana jest jednym celem kosza, więc `undo` ustawia zmienną ponownie. Programy, które już działają, zachowują swoje środowisko.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `name` | `text` | wymagany | Nazwa zmiennej. |
| `scope` | `enum(user\|machine)` | `user` | Konto albo komputer; zob. environment.set. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Postać | Wejście | Wyjście |
|---|---|---|
| domyślna | `none` | `effect` |

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `change` |
| Skutek | `local` |
| Odwracalność | `reversible` |
| Implementacja | `builtin` |
| Warunki odwracalności | `undo` przywraca poprzednią treść pliku albo poprzednią wartość rejestru. |

<a id="examples"></a>

## Przykłady

Usunięcie zmiennej konta:

```nurt example
environment.unset "EDITOR"
```

Usunięcie zmiennej komputera:

```nurt example
environment.unset "JAVA_HOME" scope: machine privilege: elevated
```

Pokaż zmianę bez jej wykonania:

```nurt example
environment.unset "HTTP_PROXY" preview: true
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_INVALID_VALUE` | `scope` to `process` albo nazwa nie jest nazwą zmiennej. | Dla działającej sesji użyj poprawki `fix`, czyli `session env:`. |
| `E_OS_ONLY` | `scope: machine` w systemie macOS. | Użyj `scope: user`. |
| `E_PERMISSION` | Plik albo klucz rejestru nie może być zapisany. | Dla komputera powtórz wywołanie z `privilege: elevated`. |

<a id="related"></a>

## Powiązane

`environment`, `environment.set`, `session`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
