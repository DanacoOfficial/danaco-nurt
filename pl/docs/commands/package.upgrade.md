---
command: package.upgrade
group: package
summary: Aktualizuje zainstalowane pakiety do ich najnowszych wersji.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/package.upgrade.md -->
<!-- Responsibility:   Documents package.upgrade.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# package.upgrade

<a id="synopsis"></a>

## Składnia

```text
package.upgrade <names>... [name: value]...
```

<a id="description"></a>

## Opis

`package.upgrade` aktualizuje wskazane pakiety albo wszystkie zainstalowane pakiety, gdy nie podano żadnej nazwy, za pomocą programu menedżera pakietów. Znak [P] w katalogu oznacza to użycie programu zewnętrznego. Program jest uruchamiany bez powłoki, z argumentami w postaci listy oraz ze zmiennymi `run.env_defaults`, po których następują zmienne menedżera zapewniające brak interakcji. Podczas podglądu żaden program nie jest uruchamiany.

Gdy nie podano nazwy, rekordy wymieniają pakiety, które lokalne indeksy wskazują jako przestarzałe. pacman aktualizuje wskazane pakiety bez reszty systemu, co jest aktualizacją częściową; polecenie zgłasza w takim przypadku ostrzeżenie. Bez nazwy pacman wykonuje pełną aktualizację systemu.

Polecenie wymaga uprawnienia menedżera. apt, dnf, pacman i zypper wymagają superużytkownika i w przeciwnym razie kończą się błędem `E_PRIVILEGE`; z `privilege: elevated` wywołanie jest uruchamiane przez mechanizm podniesienia uprawnień (`sudo`, `doas`, `run0` albo w tym samym procesie, gdy Nurt działa jako administrator), a samo polecenie nigdy nie zapisuje `sudo`. Homebrew odmawia uruchomienia jako superużytkownik i w takim przypadku kończy się błędem `E_PRIVILEGE`. Gdy blokada bazy pakietów jest utrzymywana, polecenie kończy się błędem `E_IN_USE` i wymienia procesy, które ją trzymają.

Niezerowy kod wyjścia menedżera kończy polecenie błędem `E_STAGE_FAILED` wraz z końcem jego wyjścia błędów. Skutek jest w takim przypadku zgłaszany jako wykonany, ponieważ menedżer mógł zmienić pakiety, zanim zawiódł.

**Uprawnienia.** apt, dnf, pacman i zypper wymagają administratora; wpisz `privilege: elevated` na etapie.

```nurt
package.upgrade ["jq"] privilege: elevated
```

Cofnięcie (`undo`) wpisu ponownie instaluje zapisane wersje, o ile repozytorium nadal je oferuje.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `names` | `list<text>` | brak | Pakiety do aktualizacji; wszystkie zainstalowane pakiety, gdy pominięte. |
| `manager` | `enum(auto\|apt\|dnf\|pacman\|zypper\|brew\|winget\|choco\|scoop)` | `auto` | Menedżer pakietów; auto wybiera menedżera systemu. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Postać | Wejście | Wyjście |
|---|---|---|
| domyślna | `none` | `effect` |

Rekord każdego pakietu ma `target` `package:<name>`, `action`, `before` (zainstalowana wersja, nieobecne, gdy pakiet nie był zainstalowany) i `after` (wersja odczytana z bazy pakietów po uruchomieniu).

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `change` |
| Skutek | `external` |
| Odwracalność | `reversible_if_preserved` |
| Implementacja | `package_manager` |
| Warunki odwracalności | Cofnięcie uruchamia operację odwrotną: package.install zapisanych wersji; wersja, której repozytorium już nie oferuje, pozostaje nieodwracalna. |

<a id="examples"></a>

## Przykłady

Aktualizacja wszystkich pakietów.

```nurt example
package.upgrade
```

Aktualizacja dwóch pakietów.

```nurt example
package.upgrade "openssl" "curl"
```

Aktualizacja wszystkich pakietów Scoop.

```nurt example
package.upgrade manager: scoop
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_EXTERNAL_MISSING` | Program menedżera nie jest zainstalowany. | Zainstaluj menedżera albo przekaż inny `manager`. |
| `E_PRIVILEGE` | Użytkownik nie ma uprawnienia menedżera albo menedżer odmawia superużytkownika. | Uruchom jako root, a dla Homebrew jako zwykły użytkownik. |
| `E_IN_USE` | Baza pakietów jest zablokowana przez inny proces. | Poczekaj na zakończenie wymienionych procesów. |
| `E_UNSUPPORTED` | Menedżer nie może zastosować żądania, na przykład wybranej wersji w pacman. | Pomiń parametr. |
| `E_STAGE_FAILED` | Menedżer zakończył działanie błędem. | Przeczytaj koniec wyjścia błędów w komunikacie. |

<a id="related"></a>

## Powiązane

`package.list`, `package.search`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
