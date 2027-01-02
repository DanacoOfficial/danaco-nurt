---
name: whole-tasks
description: Wykonywanie całego zadania w projekcie jednym wywołaniem task: zmiany, kroki, naprawy, sprawdzenie końcowe i commit.
commands: [task, project.check, git.commit, undo]
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/guides/whole-tasks.md -->
<!-- Responsibility:   Guide: carrying a whole task of a project in one call with task and reading its short result. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-31 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

<a id="whole-tasks"></a>

# całe zadania jednym wywołaniem

<a id="one-call-instead-of-ten"></a>

## Jedno wywołanie zamiast dziesięciu

Po zmianie kodu agent instalował zależności, budował, testował, czytał błąd, naprawiał, powtarzał, oglądał `git status` i `git diff`, dodawał pliki i tworzył commit, każde w osobnym wywołaniu. `task` robi to wszystko jednym wywołaniem i zwraca jeden krótki wynik. Agent rozpoczyna zadanie i czyta wynik; Nurt wykonuje wszystko pomiędzy.

```nurt
task "/home/user/app" goal: checked
```

Cel to stan, który projekt ma osiągnąć: `installed`, `built`, `tested` (domyślny) albo `checked`. Dla `tested` Nurt uruchamia testy, na które mogą wpłynąć zmienione pliki, a gdy nie potrafi tego ustalić, każdy test; wynik mówi, które z dwóch to było.

<a id="changes-and-commit-in-the-same-task"></a>

## Zmiany i commit w tym samym zadaniu

`changes` to program języka, który działa jako pierwszy i należy do zadania. `commit` to treść commita, tworzonego tylko po osiągnięciu celu.

```nurt
task "/home/user/app" goal: tested changes: r#"replace /oldName/ "newName" in: ["/home/user/app/src/main.go"]"# commit: "refactor: rename oldName to newName"
```

Commit zawiera wyłącznie pliki, które zmieniło zadanie. Plik, który był zmieniony przed zadaniem i który zadanie zmieniło ponownie, nie jest zatwierdzany, ponieważ obu zmian nie da się odróżnić w jednym pliku; wynik nazywa ten plik. Commit jest też odrzucany, gdy indeks zawiera plik, który nie jest plikiem zadania.

<a id="repairs"></a>

## Naprawy

Nieudany krok jest diagnozowany. Naprawa, o której wiadomo, że jest bezpieczna, jest stosowana, a krok działa ponownie: zostaje w projekcie, można ją cofnąć i nie zmienia znaczenia kodu ani nie osłabia sprawdzenia. Ta sama naprawa nie jest stosowana w zadaniu dwa razy, awaria, która wraca bez zmian po naprawie, kończy pętlę, a `rounds` ogranicza liczbę napraw. Naprawa, o której musi zdecydować wywołujący, na przykład przepisanie migawki, nie jest nigdy stosowana: wraca jako gotowy program w `decisions`, a `next` zawiera pierwszy z nich.

Po naprawie kroki, których wynik mogła zmienić, działają ponownie, a zadanie zgłasza sukces tylko wtedy, gdy ostatnie wykonanie każdego kroku się powiodło. Krok, który nie działał, nie jest sukcesem.

<a id="when-the-goal-is-not-reached"></a>

## Gdy cel nie został osiągnięty

Wynik mówi, który krok zawiódł, dlaczego, w którym pliku i wierszu oraz które wiersze wyjścia to pokazują. Pełne wyjście jest w plikach, które wskazuje `output_files`. `on_failure: undo` cofa operacje zadania, od najnowszej, i wymienia to, czego cofnąć się nie dało.

```text
task failed at test  tested  /home/user/app  9.4s
install ok · build ok · test failed
cause: an assertion of the test failed  src/a.test.ts:18
  expected 3 but got 2
decision: update-snapshot  run ["npm", "test", "--", "-u"] cwd: "/home/user/app"
full: /state/task/tk-3-1.txt   next: run ["npm", "test", "--", "-u"] cwd: "/home/user/app"
```

<a id="long-tasks"></a>

## Długie zadania

Gdy zadanie nie kończy się w czasie `wait`, odpowiedź mówi, że zadanie biegnie, a ono samo biegnie dalej w tle. Jego kompletny wynik jest zapisany w pliku katalogu stanu i podany jeden raz przez następną odpowiedź sesji, obsłużoną przez dowolny proces; agent nie pyta o stan. Proces, który kończy się, gdy zadanie biegnie, zatrzymuje je.

<a id="undoing"></a>

## Cofanie

Każda zmiana zadania jest operacją dziennika: program zmian, formatery i naprawy oraz commit. Każdą cofa `undo` z jej własnym numerem.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
