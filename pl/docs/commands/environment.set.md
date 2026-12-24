---
command: environment.set
group: system
summary: Ustawia trwałą zmienną środowiska konta lub komputera.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/environment.set.md -->
<!-- Responsibility:   Documents environment.set.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# environment.set

<a id="synopsis"></a>

## Składnia

```text
environment.set <name> <value> [name: value]...
```

<a id="description"></a>

## Opis

`environment.set` ustawia trwałą zmienną środowiska, czyli taką, którą dostają programy uruchamiane później. Zmienną działającej sesji, którą dostają tylko programy jej wywołań `run`, ustawia się przez `session env:`.

| System | `scope: user` | `scope: machine` |
|---|---|---|
| Windows | wartość `HKCU\Environment\NAME` | wartość `HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Environment\NAME` |
| Linux | wiersz `export NAME='value'` pliku `~/.profile` | wiersz `NAME="value"` pliku `/etc/environment` |
| macOS | wiersz `export NAME='value'` pliku `~/.zshenv` | niedostępne |

W systemie Windows dostawca rejestru powiadamia działające programy komunikatem `WM_SETTINGCHANGE`, a `expand: true` zapisuje wartość jako `REG_EXPAND_SZ`, więc odwołania takie jak `%USERPROFILE%` pozostają nierozwinięte. W pliku pierwszy wiersz zmiennej staje się nowym wierszem, pozostałe wiersze zmiennej są usuwane, a nowa zmienna jest dopisywana na końcu. Wartość, którą zmienna już ma, niczego nie zmienia, a raport niesie notę `unchanged`.

Zmiana jest jednym celem kosza, wartością rejestru albo plikiem, więc `undo` przywraca poprzednią wartość albo poprzednią treść pliku. Programy, które już działają, zachowują swoje środowisko.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `name` | `text` | wymagany | Nazwa zmiennej; w systemach Linux i macOS litery, cyfry i `_`, bez cyfry na początku. |
| `value` | `text` | wymagany | Wartość zmiennej. |
| `scope` | `enum(user\|machine)` | `user` | Konto (wartość rejestru systemu Windows, plik profilu systemów Linux i macOS) albo komputer (wartość rejestru systemu Windows, /etc/environment systemu Linux). |
| `expand` | `bool` | `false` | Windows: zapisuje wartość z odwołaniami do innych zmiennych, jako REG_EXPAND_SZ. |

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

Ustawienie zmiennej konta:

```nurt example
environment.set "EDITOR" "vim"
```

Ustawienie zmiennej komputera:

```nurt example
environment.set "JAVA_HOME" "/usr/lib/jvm/default" scope: machine privilege: elevated
```

Zapisanie wartości z odwołaniem w systemie Windows:

```nurt example
environment.set "TOOLS" "%USERPROFILE%\\tools" expand: true
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_INVALID_VALUE` | `scope` to `process`, nazwa nie jest nazwą zmiennej albo wartości nie da się zapisać w pliku komputera (cudzysłów, ukośnik odwrotny lub koniec wiersza). | Dla działającej sesji użyj poprawki `fix`, czyli `session env:`; nazwę i wartość zapisz tak, jak dopuszcza system. |
| `E_OS_ONLY` | `scope: machine` w systemie macOS. | Użyj `scope: user`. |
| `E_PERMISSION` | Plik albo klucz rejestru nie może być zapisany. | Dla komputera powtórz wywołanie z `privilege: elevated`. |

<a id="related"></a>

## Powiązane

`environment`, `environment.unset`, `session`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
