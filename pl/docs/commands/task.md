---
command: task
group: verify
summary: Wykonuje całe zadanie w projekcie jednym wywołaniem: zmiany, plan, kroki, naprawy, sprawdzenie końcowe i commit, i zwraca jeden krótki wynik.
since: 0.1.16
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/task.md -->
<!-- Responsibility:   Documents the command task: its parameters, the flow of a whole task and the record task_run that it returns. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-31 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# task

<a id="synopsis"></a>

## Składnia

```text
task [<path>] [name: value]...
```

<a id="description"></a>

## Opis

Wykonuje całe zadanie w projekcie jednym wywołaniem. Agent, który zmienia kod,
nie instaluje już osobno zależności, nie buduje, nie testuje, nie czyta błędu,
nie naprawia, nie powtarza, nie ogląda `git status` i `git diff`, nie dodaje
plików i nie tworzy commita w osobnych wywołaniach: rozpoczyna zadanie i czyta
jeden krótki wynik.

Rozpoznanie obejmuje najwyżej 50000 katalogów, bez katalogów zainstalowanych
zależności i wyników budowy. W większym projekcie wynik podaje w polu `unread`
pierwszy nieprzeczytany katalog: części od tego miejsca nie ma w krokach, a dla
przeczytanych części działają wszystkie testy.

Zadanie przebiega w tej kolejności.

1. **Rozpoznanie.** Polecenie czyta projekt z jego plików i zapamiętuje stan
   repozytorium: commit, na którym stoi, i pliki, które są już zmienione, aby
   odróżnić zmiany użytkownika od zmian zadania.
2. **Zmiany.** Program z `changes` działa jako pierwszy i należy do tego samego
   zadania. To program języka, więc każda zmiana w nim jest operacją dziennika z
   zabezpieczeniami własnego polecenia.
3. **Plan.** Kroki, które prowadzą projekt do `goal`, są dobierane z wiedzy Nurta
   o projekcie. Dla celu `tested` testy to te, na które mogą wpłynąć pliki
   zmienione przez zadanie; gdy skutek nie jest ograniczony, działają wszystkie
   testy, a wynik podaje dlaczego. Tak jest również dla części, która ma ponad
   20000 plików źródłowych.
4. **Kroki.** Kroki działają po kolei. Nieudany krok jest diagnozowany. Naprawa,
   o której wiadomo, że jest bezpieczna (zostaje w projekcie, można ją cofnąć i
   nie zmienia znaczenia kodu ani nie osłabia sprawdzenia), jest stosowana, a
   krok działa ponownie. Ta sama naprawa nie jest stosowana w zadaniu drugi raz, a
   krok, który po naprawie zawodzi tak samo, kończy pętlę. Naprawa, o której musi
   zdecydować wywołujący, nie jest stosowana: wraca jako gotowy program.
5. **Sprawdzenie końcowe.** Po naprawie działają ponownie kroki, których wynik
   mogła zmienić. Zadanie zgłasza sukces tylko wtedy, gdy ostatnie wykonanie
   każdego kroku się powiodło i każde sprawdzenie z `until` jest prawdziwe. Krok
   pominięty nie jest krokiem, który się powiódł.
6. **Commit albo porażka.** Z `commit` pliki zadania są zatwierdzane, gdy cel
   został osiągnięty. Bez sukcesu wynik podaje przyczynę i następne polecenie, a
   przy `on_failure: undo` zmiany zadania są cofane.

Commit zawiera wyłącznie zmiany tego zadania. Plik, który był zmieniony przed
zadaniem i który zadanie zmieniło ponownie, nie jest zatwierdzany, ponieważ
wcześniejszej zmiany użytkownika nie da się odróżnić od zmiany zadania wewnątrz
jednego pliku; wynik nazywa taki plik, a commit nie powstaje.

Naprawy i kroki działają z tymi samymi blokadami, uprawnieniami i zgodami co
polecenia, które je wykonują. Polecenie niczego nie zatwierdza za użytkownika.

Gdy zadanie nie kończy się w czasie `wait`, wywołanie odpowiada rekordem
`task_run`, którego `state` to `running`, a zadanie biegnie dalej w tle w tym
samym procesie. Gdy się kończy, jego wynik jest zapisany w pliku katalogu stanu
pod `background/` razem z sesją, a następna odpowiedź sesji, obsłużona przez
dowolny proces, podaje kompletny wynik jeden raz, przed własnym wynikiem, bez
pytania o stan. Anulowane wywołanie zatrzymuje zadanie. Proces, który kończy się,
gdy zadanie biegnie, zatrzymuje je, a zadanie nie jest wznawiane.

Wywołanie odpowiada przed własnym limitem czasu: czas oczekiwania jest skracany
tak, aby kończył się dwie sekundy przed limitem wywołania. `wait: forever` czeka
do końca zadania albo do limitu wywołania. Wiersz poleceń kończy się razem ze
swoim wywołaniem, więc czeka do końca zadania i nie zostawia go w tle.

`preview: true` pokazuje plan, kroki i program zmian, i niczego nie zmienia.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `path` | `path` | brak | Katalog projektu. |
| `goal` | `enum(installed\|built\|tested\|checked)` | `tested` | Stan do osiągnięcia: installed (zależności), built (projekt się buduje), tested (przechodzą testy, na które mogą wpłynąć zmiany), checked (przechodzą formatowanie, budowanie, analiza i każdy test). |
| `changes` | `text` | brak | Program języka, który wprowadza zmiany; działa jako pierwszy i należy do tego samego zadania. |
| `commit` | `text` | brak | Treść commita, tworzonego tylko po osiągnięciu celu i tylko ze zmian tego zadania, nie z wcześniejszych zmian użytkownika. |
| `until` | `list<text>` | brak | Dodatkowe sprawdzenia, każde jako program języka, który kończy się powodzeniem albo zawodzi na asercji, na przykład find i po nim assert count: 1; na końcu każde musi się powieść. |
| `rounds` | `int` | `5` | Największa liczba napraw stosowanych w zadaniu. |
| `timeout` | `duration` | `30m` | Limit czasu każdego kroku. |
| `wait` | `duration \| enum(forever)` | `120s` | Czas oczekiwania, zanim zadanie pobiegnie dalej w tle; odpowiedź mówi wtedy, że zadanie biegnie, a wynik wraca w całości z następną odpowiedzią sesji, także po zakończeniu procesu; forever czeka do końca zadania. |
| `on_failure` | `enum(keep\|undo)` | `keep` | keep zostawia zmiany zadania, gdy cel nie został osiągnięty; undo cofa je i wymienia to, czego cofnąć się nie dało. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Postać | Wejście | Wyjście |
|---|---|---|
| domyślna | `none` | `task_run` |

Polecenie nie przyjmuje wejścia. Daje jeden rekord `task_run`; jego `state` to
`running`, gdy zadanie jest kontynuowane w tle.

`task_run` zawiera `reached`, `state` (`reached`, `failed`, `undone`, `planned`
lub `running`), `goal`, `steps` w jednym wierszu, liczbę `rounds`, zastosowane
`remedies`, `files`, które zadanie zmieniło, z liczbą dodanych i usuniętych
wierszy, oraz `commit`. Dla zadania, które nie osiągnęło celu, zawiera `failure`
(krok, przyczynę w jednym zdaniu, plik i wiersz oraz wiersze wyjścia, które ją
pokazują), `decisions` (naprawy, o których decyduje wywołujący, każda ze swoim
programem), `next` (jedno gotowe polecenie) i `not_undone` (to, czego
`on_failure: undo` nie zdołało cofnąć, z przyczyną). `unread` wskazuje pierwszy
katalog, którego rozpoznanie nie przeczytało. Pełne wyjście kroków nigdy
nie jest w rekordzie: `output_files` wskazuje pliki, które je zawierają, a `undo` to
jedno polecenie, które cofa każdą zmianę zadania. Postać tekstowa zadania, które osiągnęło cel, ma mniej niż 1500 znaków.

```text
OK task reached  tested  /home/user/app  42.1s
install ok · build ok · test ok 118 passed
remedies: install-lockfile
files: src/a.ts +4 -1 · src/b.ts +2 -0
commit: 3f9a1c2 fix: keep the order of rows
undo: undo 57 && undo 55
```

```text
ERROR task failed  tested  /home/user/app  9.4s
install ok · build ok · test failed
failed at test: an assertion of the test failed  src/a.test.ts:18
  expected 3 but got 2
decision: update-snapshot  rewrite the snapshot  run ["npm", "test", "--", "-u"] cwd: "/home/user/app"
full: /state/task/tk-3-1.txt
next: run ["npm", "test", "--", "-u"] cwd: "/home/user/app"
```

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `run` |
| Skutek | `process` |
| Odwracalność | `reversible_if_preserved` |
| Implementacja | `user_program` |
| Warunki odwracalności | Zmiany zadania i pliki zapisane przez jego kroki są odwracalne, gdy ich poprzednia zawartość została zachowana; każda operacja zadania, także commit, jest cofana przez `undo` ze swoim numerem, a `on_failure: undo` robi to dla zadania, które nie osiągnęło celu; skutki poza systemem plików są nieodwracalne. |

<a id="examples"></a>

## Przykłady

Doprowadzenie projektu do stanu, w którym przechodzi wszystko.

```nurt example
task "/home/user/app" goal: checked
```

Zmiana pliku, uruchomienie testów, na które zmiana może wpłynąć, i commit, gdy przechodzą.

```nurt example
task "/home/user/app" goal: tested changes: r#"replace /oldName/ "newName" in: ["/home/user/app/src/main.go"]"# commit: "refactor: rename oldName to newName"
```

Pokazanie planu bez uruchamiania czegokolwiek.

```nurt example
task "/home/user/app" goal: built preview: true
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_UNSUPPORTED` | Ta wersja nie ma wiedzy o projektach albo katalog nie zawiera projektu, który Nurt zna. | Użyj `project.check` z `commands:`. |
| `E_MISSING_PARAM` | Ani `path`, ani `base` nie wskazuje projektu. | Podaj `path`. |
| `E_UNKNOWN_VALUE` | Wartość `goal` lub `on_failure` jest nieznana. | Użyj wartości z tabeli parametrów. |
| `E_INVALID_VALUE` | `rounds` jest poza zakresem od 0 do 50. | Podaj liczbę z zakresu. |

<a id="related"></a>

## Powiązane

`project.check`, `test.run`, `git.commit`, `undo`.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
