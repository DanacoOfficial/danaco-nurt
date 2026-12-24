---
command: package.install
group: package
summary: Instaluje pakiety.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/package.install.md -->
<!-- Responsibility:   Documents package.install.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# package.install

<a id="synopsis"></a>

## Składnia

```text
package.install <names>... [name: value]...
```

<a id="description"></a>

## Opis

`package.install` instaluje wskazane pakiety za pomocą programu menedżera pakietów. Znak [P] w katalogu oznacza to użycie programu zewnętrznego. Program jest uruchamiany bez powłoki, z argumentami w postaci listy oraz ze zmiennymi `run.env_defaults`, po których następują zmienne menedżera zapewniające brak interakcji. Podczas podglądu żaden program nie jest uruchamiany.

Z `version` każdy wskazany pakiet jest instalowany w tej wersji: `name=version` dla apt i zypper, `name-version` dla dnf, `name@version` dla Homebrew i Scoop oraz `--version` dla Chocolatey i winget. pacman instaluje tylko wersję z repozytorium i odrzuca `version` błędem `E_UNSUPPORTED`. Zainstalowany pakiet jest pozostawiany przez pacman (`--needed`).

`before` pochodzi z bazy pakietów odczytanej przed uruchomieniem, a `after` z bazy odczytanej ponownie po nim. Silnik zachowuje stan sprzed zmiany, a cofnięcie (`undo`) wpisu go przywraca (zob. Uprawnienia).

Polecenie wymaga uprawnienia menedżera. apt, dnf, pacman i zypper wymagają superużytkownika i w przeciwnym razie kończą się błędem `E_PRIVILEGE`; z `privilege: elevated` wywołanie jest uruchamiane przez mechanizm podniesienia uprawnień (`sudo`, `doas`, `run0` albo w tym samym procesie, gdy Nurt działa jako administrator), a samo polecenie nigdy nie zapisuje `sudo`. Homebrew odmawia uruchomienia jako superużytkownik i w takim przypadku kończy się błędem `E_PRIVILEGE`. Gdy blokada bazy pakietów jest utrzymywana, polecenie kończy się błędem `E_IN_USE` i wymienia procesy, które ją trzymają.

Niezerowy kod wyjścia menedżera kończy polecenie błędem `E_STAGE_FAILED` wraz z końcem jego wyjścia błędów. Skutek jest w takim przypadku zgłaszany jako wykonany, ponieważ menedżer mógł zmienić pakiety, zanim zawiódł.

**Uprawnienia.** apt, dnf, pacman i zypper wymagają administratora. Wpisz `privilege: elevated` na etapie, aby uruchomić polecenie przez mechanizm podniesienia uprawnień; bez tego polecenie kończy się błędem `E_PRIVILEGE`.

```nurt
package.install ["jq"] privilege: elevated
```

Cofnięcie (`undo`) wpisu uruchamia `package.remove` dla pakietu, który nie był wcześniej zainstalowany, i ponownie instaluje zapisaną wersję dla pakietu, którego wersję zmieniło polecenie.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `names` | `list<text>` | wymagany | Pakiety do zainstalowania. |
| `version` | `text` | brak | Wersja do zainstalowania. |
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
| Warunki odwracalności | Cofnięcie uruchamia operację odwrotną: package.remove dla pakietu, który nie był wcześniej zainstalowany, albo instalację zapisanej wersji dla pakietu, którego wersję zmieniło polecenie; wersja, której repozytorium już nie oferuje, pozostaje nieodwracalna. |

<a id="examples"></a>

## Przykłady

Zainstalowanie jednego pakietu.

```nurt example
package.install "ripgrep"
```

Zainstalowanie dwóch pakietów menedżerem apt.

```nurt example
package.install "curl" "jq" manager: apt
```

Zainstalowanie wybranej wersji pakietu.

```nurt example
package.install "nginx" version: "1.24.0-2" manager: apt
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
