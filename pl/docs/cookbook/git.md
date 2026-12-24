---
category: git
title: Git
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/cookbook/git.md -->
<!-- Responsibility:   Cookbook recipes for git: status, history, branches and commits with the `git.*` commands. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-11-30 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->
<a id="git"></a>

# Git

<a id="show-the-status-of-a-repository"></a>

## Wyświetlanie stanu repozytorium

Pokaż zmienione i nieśledzone pliki repozytorium.

```nurt example
git.status "/home/user/app"
```

```text expected
/home/user/app
```

```bash
git status --short
```

<a id="show-the-staged-changes"></a>

## Wyświetlanie zmian w poczekalni

Pokaż różnice zmian w poczekalni wraz z ich statystykami.

```nurt example
git.diff "/home/user/app" staged: true stat: true
```

```text expected
files
```

<a id="show-the-history-of-a-file"></a>

## Wyświetlanie historii pliku

Pokaż ostatnie dziesięć rewizji, które zmieniły plik.

```nurt example
git.log "/home/user/app" count: 10 path: ["/home/user/app/src/main.go"]
```

```text expected
commit
```

<a id="show-one-commit"></a>

## Wyświetlanie jednej rewizji

Pokaż zmiany jednej rewizji.

```nurt example
git.show "/home/user/app" "HEAD"
```

```text expected
HEAD
```

<a id="find-who-changed-a-line"></a>

## Ustalenie, kto zmienił wiersz

Pokaż autora każdego wiersza z zakresu pliku.

```nurt example
git.blame "/home/user/app/src/main.go" lines: 10..20
```

```text expected
main.go
```

<a id="stage-files-and-commit"></a>

## Dodanie plików do poczekalni i rewizja

Zatwierdź wybrane pliki z komunikatem.

```nurt example
git.commit "/home/user/app" message: "fix: parser" paths: ["/home/user/app/a.go"]
```

```text expected
fix: parser
```

```bash
git add a.go && git commit -m "fix: parser"
```

<a id="commit-with-a-trailer"></a>

## Rewizja ze stopką

Dodaj wiersz stopki do komunikatu rewizji.

```nurt example
git.commit "/home/user/app" message: "fix: parser" trailers: ["Co-Authored-By: Name <name@example.com>"] staged: true
```

```text expected
fix: parser
```

<a id="create-and-switch-to-a-branch"></a>

## Tworzenie gałęzi i przełączenie się na nią

Utwórz gałąź i przełącz się na nią.

```nurt example
git.switch "/home/user/app" branch: "feature/x" create: true
```

```text expected
feature/x
```

<a id="save-a-checkpoint-before-a-risky-change"></a>

## Zapis punktu kontrolnego przed ryzykowną zmianą

Zapisz stan drzewa roboczego, aby można go było przywrócić.

```nurt example
git.checkpoint "/home/user/app" action: create label: "before refactoring"
```

```text expected
before refactoring
```

<a id="restore-a-checkpoint"></a>

## Przywrócenie punktu kontrolnego

Przywróć drzewo robocze z punktu kontrolnego.

```nurt example
git.checkpoint "/home/user/app" action: restore checkpoint_id: "before refactoring"
```

```text expected
before refactoring
```

<a id="stash-the-changes"></a>

## Odłożenie zmian do schowka

Odłóż zmiany do schowka, łącznie z plikami nieśledzonymi.

```nurt example
git.stash "/home/user/app" action: push include_untracked: true
```

```text expected
stash
```

<a id="review-the-changes-before-a-commit"></a>

## Przegląd zmian przed rewizją

Sprawdź drzewo robocze pod kątem znaczników konfliktów, dużych plików i sekretów.

```nurt example
git.review "/home/user/app" scope: working checks: [conflict_markers, secrets]
```

```text expected
finding
```

<a id="fetch-from-the-remote"></a>

## Pobranie zmian z repozytorium zdalnego

Pobierz gałęzie i usuń odwołania do usuniętych.

```nurt example
git.fetch "/home/user/app" prune: true
```

```text expected
origin
```

<a id="push-a-branch"></a>

## Wypchnięcie gałęzi

Wypchnij gałąź i ustaw jej gałąź nadrzędną (upstream).

```nurt example
git.push "/home/user/app" branch: "feature/x" set_upstream: true
```

```text expected
feature/x
```

<a id="clone-a-repository"></a>

## Klonowanie repozytorium

Sklonuj repozytorium do katalogu.

```nurt example
git.clone "https://example.com/team/app.git" "/home/user/src/app" depth: 1
```

```text expected
/home/user/src/app
```

<a id="show-the-untracked-files"></a>

## Wyświetlanie plików nieśledzonych

Pokaż każdy plik nieśledzony, a nie tylko zwinięte katalogi, wraz z liczbą zmienionych wierszy.

```nurt example
git.status "/home/user/app" untracked: all stat: true
```

```text expected
/home/user/app
```

```bash
git status --short --untracked-files=all
```

<a id="compare-two-revisions"></a>

## Porównanie dwóch rewizji

Pokaż zmiany ścieżki między dwiema rewizjami.

```nurt example
git.diff "/home/user/app" from: "v1.0.0" to: "HEAD" path: ["/home/user/app/src"] stat: true
```

```text expected
files
```

```bash
git diff --stat v1.0.0 HEAD -- src
```

<a id="show-a-word-level-diff"></a>

## Wyświetlanie różnic na poziomie słów

Pokaż zmiany drzewa roboczego na poziomie słów i zignoruj zmiany białych znaków.

```nurt example
git.diff "/home/user/app" word_diff: true ignore_whitespace: true
```

```text expected
hunk
```

<a id="show-the-commits-of-an-author"></a>

## Wyświetlanie rewizji autora

Pokaż rewizje jednego autora od podanej daty.

```nurt example
git.log "/home/user/app" author: "ann" since: "2026-10-01T00:00:00Z" count: 50
```

```text expected
commit
```

```bash
git log --author=ann --since=2026-10-01 -n 50
```

<a id="find-the-commit-that-introduced-a-text"></a>

## Wyszukiwanie rewizji, która wprowadziła tekst

Znajdź rewizje, które dodały lub usunęły podany tekst.

```nurt example
git.log "/home/user/app" pickaxe: "retryLimit" path: ["/home/user/app/src"]
```

```text expected
commit
```

```bash
git log -S retryLimit -- src
```

<a id="group-the-commits-by-type"></a>

## Grupowanie rewizji według typu

Pogrupuj ostatnie 100 rewizji według ich typu konwencjonalnego.

```nurt example
git.log "/home/user/app" count: 100 group_by: type
```

```text expected
group
```

<a id="show-a-file-in-a-revision"></a>

## Wyświetlanie pliku w rewizji

Pokaż zmiany jednego pliku w rewizji wraz z jego statystykami.

```nurt example
git.show "/home/user/app" "HEAD~2" file: "/home/user/app/src/main.go" stat: true
```

```text expected
main.go
```

```bash
git show --stat HEAD~2 -- src/main.go
```

<a id="list-the-branches"></a>

## Wyświetlanie gałęzi

Wyświetl lokalne gałęzie repozytorium.

```nurt example
git.branch "/home/user/app"
```

```text expected
main
```

```bash
git branch
```

<a id="create-a-branch-from-a-revision"></a>

## Tworzenie gałęzi z rewizji

Utwórz gałąź zaczynającą się od znacznika i zachowaj bieżącą gałąź.

```nurt example
git.branch "/home/user/app" create: "hotfix/1.0.1" from: "v1.0.0"
```

```text expected
hotfix/1.0.1
```

```bash
git branch hotfix/1.0.1 v1.0.0
```

<a id="delete-a-merged-branch"></a>

## Usunięcie scalonej gałęzi

Usuń gałąź; repozytorium zachowuje ją w koszu, aby można ją było przywrócić.

```nurt example
git.branch "/home/user/app" delete: "feature/x" trash: true
```

```text expected
feature/x
```

<a id="stage-the-changes-of-a-path"></a>

## Dodanie zmian ścieżki do poczekalni

Dodaj do poczekalni zmiany katalogu.

```nurt example
git.stage "/home/user/app" action: add paths: ["/home/user/app/src"]
```

```text expected
src
```

```bash
git add src
```

<a id="unstage-a-file"></a>

## Usunięcie pliku z poczekalni

Usuń plik z indeksu i zachowaj jego zmiany.

```nurt example
git.stage "/home/user/app" action: unstage paths: ["/home/user/app/a.go"]
```

```text expected
a.go
```

```bash
git restore --staged a.go
```

<a id="restore-a-file-from-a-revision"></a>

## Przywrócenie pliku z rewizji

Przywróć plik do stanu z ostatniej rewizji i najpierw zapisz punkt kontrolny.

```nurt example
git.restore "/home/user/app" paths: ["/home/user/app/a.go"] source: "HEAD" checkpoint: true
```

```text expected
a.go
```

```bash
git restore --source=HEAD a.go
```

<a id="amend-the-last-commit"></a>

## Poprawienie ostatniej rewizji

Zastąp komunikat ostatniej rewizji.

```nurt example
git.commit "/home/user/app" message: "fix: parser error" amend: true
```

```text expected
fix: parser error
```

```bash
git commit --amend -m "fix: parser error"
```

<a id="create-an-annotated-tag"></a>

## Tworzenie znacznika z adnotacją

Utwórz znacznik z adnotacją dla wydania.

```nurt example
git.tag "/home/user/app" name: "v1.2.0" message: "release 1.2.0"
```

```text expected
v1.2.0
```

```bash
git tag -a v1.2.0 -m "release 1.2.0"
```

<a id="merge-a-branch"></a>

## Scalenie gałęzi

Scal gałąź i odrzuć scalenie, które nie jest typu fast-forward.

```nurt example
git.merge "/home/user/app" branch: "feature/x" fast_forward: only
```

```text expected
feature/x
```

<a id="abort-a-merge"></a>

## Przerwanie scalenia

Przerwij scalenie, które zatrzymało się na konflikcie.

```nurt example
git.merge "/home/user/app" action: abort
```

```text expected
effect
```

```bash
git merge --abort
```

<a id="rebase-onto-a-branch"></a>

## Przebazowanie na gałąź

Przebazuj bieżącą gałąź na gałąź główną.

```nurt example
git.rebase "/home/user/app" onto: "main"
```

```text expected
main
```

<a id="pull-with-a-rebase"></a>

## Pobranie zmian z przebazowaniem

Pobierz gałąź nadrzędną i przebazuj na nią lokalne rewizje.

```nurt example
git.pull "/home/user/app" mode: rebase
```

```text expected
origin
```

```bash
git pull --rebase
```

<a id="apply-and-drop-a-stash"></a>

## Zastosowanie schowka i jego usunięcie

Zastosuj najnowszy schowek i usuń go z listy schowków.

```nurt example
git.stash "/home/user/app" action: pop
```

```text expected
stash
```

<a id="add-a-worktree-for-a-branch"></a>

## Dodanie drzewa roboczego dla gałęzi

Wyewidencjonuj gałąź w drugim katalogu.

```nurt example
git.worktree "/home/user/app" action: add path: "/home/user/app-hotfix" branch: "hotfix/1.0.1"
```

```text expected
/home/user/app-hotfix
```

```bash
git worktree add /home/user/app-hotfix hotfix/1.0.1
```

<a id="push-the-tags"></a>

## Wypchnięcie znaczników

Wypchnij gałąź razem ze znacznikami.

```nurt example
git.push "/home/user/app" branch: "main" tags: true
```

```text expected
main
```

<a id="push-with-a-lease"></a>

## Wypchnięcie z dzierżawą (lease)

Zastąp gałąź zdalną tylko wtedy, gdy nie zmieniła się od czasu jej pobrania.

```nurt example
git.push "/home/user/app" branch: "feature/x" force: lease
```

```text expected
feature/x
```

```bash
git push --force-with-lease origin feature/x
```

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
