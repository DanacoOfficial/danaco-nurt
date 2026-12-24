---
command: git.merge
group: git
summary: Scala gałąź z bieżącą gałęzią albo kontynuuje lub przerywa scalanie.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/git.merge.md -->
<!-- Responsibility:   Documents git.merge.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# git.merge

<a id="synopsis"></a>

## Składnia

```text
git.merge <repo> [name: value]...
```

<a id="description"></a>

## Opis

Z `action: start` (wartość domyślna) rewizja wskazana przez `branch` jest
scalana z bieżącą gałęzią. Gdy bieżąca rewizja jest przodkiem scalanej rewizji,
gałąź jest przesuwana w trybie fast-forward: drzewo robocze, indeks i gałąź
przechodzą na scalaną rewizję, a żadna rewizja nie jest tworzona. Gdy scalana
rewizja jest już zawarta w bieżącej gałęzi, nic się nie zmienia, a stan to
`up_to_date`. W przeciwnym razie obliczane jest scalanie trójstronne względem
najlepszego wspólnego przodka; kilku najlepszych przodków jest najpierw
scalanych w wirtualnego przodka. Tekst jest scalany wiersz po wierszu
algorytmem histogram, zmiany nazw są śledzone zgodnie z `merge.renames` i
`merge.renameLimit`, a atrybuty `merge` i `conflict-marker-size` są
respektowane.

Czyste scalanie trójstronne tworzy rewizję scalającą, której rodzicami są
bieżąca rewizja i scalana rewizja. Jej komunikat to `Merge branch '<name>'`,
`Merge remote-tracking branch '<name>'`, `Merge tag '<name>'` albo
`Merge commit '<revision>'`, a po nim ` into <branch>`, chyba że bieżąca gałąź
pasuje do `merge.suppressDest` (domyślnie `main` i `master`).

Rewizja scalająca, także rewizja z `action: continue`, jest podpisywana tak jak
w `git.commit`: z `sign: true` albo z `sign: auto` (domyślnie), gdy ustawiono
`commit.gpgSign`; `sign: false` pozostawia ją niepodpisaną. Przewinięcie do
przodu nie tworzy rewizji, więc nic nie jest podpisywane. Podpis powstaje
podczas planowania scalenia, więc brak klucza lub programu odrzuca scalenie z
błędem `E_GIT_SIGN` przed jakimkolwiek zapisem; podgląd nie uruchamia żadnego
programu i zaznacza, że rewizja zostałaby podpisana.

Gdy scalanie ma konflikty albo gdy `no_commit` ma wartość true, scalanie
zatrzymuje się: drzewo robocze zawiera scalone pliki ze znacznikami
konfliktów, indeks zawiera etapy 1, 2 i 3 każdej ścieżki w konflikcie, a pliki
stanu `MERGE_HEAD`, `MERGE_MSG`, `MERGE_MODE`, `AUTO_MERGE` i `ORIG_HEAD` są
zapisywane w formacie Git, więc Git również może zakończyć scalanie.
Wywołanie kończy się wówczas błędem `E_GIT_CONFLICT` i `effect_applied: true`;
rekord `effect.git` wymienia konflikty. Raport jest `DECISION`, a nie `ERROR`:
jego pierwszy wiersz to
`DECISION git.merge · E_GIT_CONFLICT · 2 conflicts · next: git.resolve "<repo>" action: list`,
a pliki następują po nim raz, każdy z liczbą fragmentów (`f.txt (1 hunk)`).
Powodzenie `action: continue` to `OK git.merge · merged <short>`.

Zatrzymane scalanie jest rozstrzygane w trzech krokach. `git.resolve action: list`
odczytuje konflikty: dla każdego pliku fragmenty między znacznikami wraz z
wierszami znaczników i tekstem stron `ours`, `theirs` i `base`.
`git.resolve action: resolve` zachowuje jedną stronę dla fragmentu, jedną stronę
dla całego pliku albo własny tekst i dodaje plik do poczekalni, gdy nie zostaje
żaden fragment; jedno `undo` cofa rozstrzygnięcie. Raport ostatniego
rozstrzygnięcia podaje liczbę pozostałych konfliktów i następne wywołanie:
`git.merge action: continue`, gdy żaden nie zostaje. Ręczna edycja znaczników i
dodanie pliku do poczekalni przez `git.stage` prowadzi do tego samego stanu.

`action: continue` kończy zatrzymane scalanie rewizją z indeksu. Wymaga, aby
każdy konflikt został rozwiązany i dodany do poczekalni. Komunikatem jest
przygotowany `MERGE_MSG` bez wierszy komentarza albo `message`, gdy podano.

`action: abort` przywraca indeks i drzewo robocze do `HEAD` dla każdej
ścieżki, którą zmieniło scalanie, i usuwa pliki stanu scalania. Zmiany lokalne
ścieżek, których scalanie nie dotknęło, są zachowywane.

Każde sprawdzenie, które może odrzucić scalanie, jest wykonywane przed pierwszą
zmianą: trwająca operacja, nierozwiązane ścieżki, zmiany w poczekalni (dla
scalania trójstronnego), zmiany lokalne i pliki nieśledzone stojące na drodze
wyniku. Skonfigurowane sterowniki scalania (`merge.<name>.driver`) nie są
uruchamiane. Wbudowany sterownik tekstu scala plik, a ścieżka jest zgłaszana
jako `filter_not_applied`.

Zmiany nazw katalogów są stosowane tak jak z `merge.directoryRenames=true`:
ścieżka dodana po jednej stronie w katalogu, którego nazwę zmieniła druga
strona, jest przenoszona do katalogu o nowej nazwie, a scalanie pozostaje
czyste. Git z domyślnym `merge.directoryRenames=conflict` wykonuje to samo
przeniesienie i dodatkowo zgłasza konflikt `file location`, pozostawiając
przeniesioną ścieżkę na etapie 3 lub 2. Ustawienie `merge.directoryRenames` nie
jest odczytywane.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `repo` | `path` | wymagany | Repozytorium lub ścieżka wewnątrz niego. |
| `branch` | `text` | brak | Gałąź do scalenia; wymagana, gdy action ma wartość start. |
| `action` | `enum(start\|continue\|abort)` | `start` | Rozpoczyna scalanie, kontynuuje je po rozwiązaniu konfliktów albo je przerywa. |
| `fast_forward` | `enum(auto\|only\|never)` | `auto` | Fast-forward, gdy to możliwe, tylko fast-forward albo zawsze tworzenie rewizji scalającej. |
| `message` | `text` | brak | Komunikat rewizji scalającej. |
| `no_commit` | `bool` | `false` | Zatrzymuje przed utworzeniem rewizji scalającej. |
| `sign` | `bool \| enum(auto)` | `auto` | Podpisuje rewizję scalającą: auto stosuje się do commit.gpgSign, true podpisuje, false nie podpisuje. Przewinięcie do przodu nie tworzy rewizji. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Postać | Wejście | Wyjście |
|---|---|---|
| domyślna | `none` | `effect`, `git_conflict` |

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `change` |
| Skutek | `local` |
| Odwracalność | `reversible` |
| Implementacja | `builtin` |
| Warunki odwracalności | Poprzednie odwołania i dokładna poprzednia zawartość każdego zmienionego pliku są zachowane w koszu. |
| External use | `user_program`: `gpg`, `gpgsm`, `ssh-keygen`; Uruchamia program formatu podpisu, gdy rewizja scalająca jest podpisywana, niezależnie od tego, czy podano sign, czy ustawiono commit.gpgSign: gpg dla OpenPGP, gpgsm dla X.509, ssh-keygen, gdy dla SSH ustawiono gpg.ssh.program lub gpg.ssh.defaultKeyCommand. |

<a id="examples"></a>

## Przykłady

Scalenie gałęzi `topic` z bieżącą gałęzią.

```nurt example
git.merge "/home/user/project" branch: "topic"
```

```text expected
effect.git state: completed branch: main
```

Utworzenie rewizji scalającej z własnym komunikatem, nawet gdy gałąź dałoby się
przesunąć w trybie fast-forward.

```nurt example
git.merge "/home/user/project" branch: "release/1.4" fast_forward: never message: "Merge release 1.4"
```

Zakończenie scalania po rozwiązaniu konfliktów i dodaniu ich do poczekalni.

```nurt example
git.stage "/home/user/project" action: add paths: ["/home/user/project/src/main.rs"]
git.merge "/home/user/project" action: continue
```

Rozstrzygnięcie konfliktów zatrzymanego scalania bez edycji znaczników: odczytanie
fragmentów, zachowanie bieżącej strony pierwszego fragmentu i drugiej strony
drugiego fragmentu, a następnie zakończenie scalania.

```nurt example
git.resolve "/home/user/project" action: list
git.resolve "/home/user/project" action: resolve path: "/home/user/project/src/main.rs" hunks: {"1": ours, "2": theirs}
git.merge "/home/user/project" action: continue
```

Przerwanie scalania, które zatrzymało się z konfliktami.

```nurt example
git.merge "/home/user/project" action: abort
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_GIT_CONFLICT` | Scalanie zatrzymało się z konfliktami (`effect_applied: true`) albo indeks ma nierozwiązane ścieżki (`unmerged_paths`). | Wyświetl konflikty przez `git.resolve "<repo>" action: list`, rozwiąż pliki przez `git.resolve` (albo dodaj je do poczekalni) i uruchom `action: continue`; albo uruchom `action: abort`. |
| `E_GIT_DIRTY` | Na drodze stoją zmiany w poczekalni (`staged_changes`), zmiany lokalne (`local_changes`) lub pliki nieśledzone. | Zapisz zmiany w rewizji lub odłóż je do schowka: `git.stash "<repo>" action: push`. |
| `E_GIT_IN_PROGRESS` | Trwa inna operacja albo żadne scalanie nie jest zatrzymane dla `continue` i `abort` (`no_merge_in_progress`). | Zakończ lub przerwij trwającą operację. |
| `E_GIT_NON_FAST_FORWARD` | `fast_forward: only`, a historie się rozeszły (`not_possible`), albo historie są niepowiązane (`unrelated_histories`). | Scal z `fast_forward: auto` albo wykonaj rebase na gałąź. |
| `E_GIT_REVISION` | `branch` nie wskazuje rewizji. | Podaj istniejącą gałąź, tag lub rewizję. |
| `E_GIT_SIGN` | Nie można podpisać rewizji scalającej (`no_key`, `agent_unavailable`, `key_locked`, `program_unavailable`, `program_failed`, `unsupported_format`). | Skonfiguruj `user.signingKey` albo uruchom agenta kluczy, albo podaj `sign: false`. |
| `E_GIT_LOCKED` | Istnieje `index.lock` lub blokada odwołania. | Poczekaj na inny proces Git albo usuń plik blokady. |
| `E_MISSING_PARAM` | `action: start` bez `branch`. | Podaj `branch: "<name>"`. |

<a id="related"></a>

## Powiązane

`git.status`, `git.resolve`, `git.stage`, `git.commit`, `git.rebase`,
`git.pull`, `git.stash`, `undo`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
