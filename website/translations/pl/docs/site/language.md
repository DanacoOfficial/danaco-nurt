---
title: Język
order: 4
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/site/language.md -->
<!-- Responsibility:   Documents Language. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.5, 2026-11-30 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->
# Język {#language}

Język definiuje specyfikacja: [drzewo składni](../../spec/syntax-tree.md), [katalog](../../spec/catalog.md), [rekordy](../../spec/records.md) i [etapy](../../spec/stages.md). Ta strona podsumowuje reguły, których używa dokumentacja.

## Programy i potoki {#programs-and-pipelines}

Program to ciąg instrukcji rozdzielonych podziałami wiersza. Instrukcja jest potokiem lub powiązaniem `let`. Potok to polecenie, po którym następują polecenia połączone przez `|>`. Podział wiersza przed `|>` kontynuuje potok.

```nurt example
let recent = find "/home/user/app/src" glob: "**/*.ts" |> filter modified > ago(1h)
@recent |> count
```

`let name = pipeline` zapisuje wynik pod nazwą, a `@name` go używa. W tekście nie ma zmiennych ani podstawiania `$` w wartościach.

## Wartości {#values}

| Rodzaj | Zapis | Przykład |
|---|---|---|
| Tekst | podwójne cudzysłowy, sekwencje `\n \r \t \0 \\ \" \u{…}` | `"/home/user/app"` |
| Tekst surowy | `r"…"` lub `r#"…"#` | `r#"import "fmt""#` |
| Wyrażenie regularne | między ukośnikami, flagi `i m s x` | `/oldName\(/i` |
| Liczba całkowita, liczba | cyfry, dozwolone `_` | `1_000`, `1.5` |
| Rozmiar | liczba i jednostka `b kb mb gb tb kib mib gib tib` | `10mb` |
| Czas trwania | liczby z jednostkami `ms s m h d w` | `1h30m` |
| Zakres | `5`, `1..5`, `40..`, `..9`, `all` | `10..20` |
| Lista, mapa | nawiasy kwadratowe, nawiasy klamrowe | `["a", "b"]`, `{CI: "1"}` |
| Wartość logiczna, null | `true`, `false`, `null` | `true` |

**Tekst surowy.** Tekst między `r#"` a `"#` jest brany tak, jak zapisano: cudzysłowy, ukośniki wsteczne i podziały wiersza nie wymagają sekwencji unikowych, a `\n` pozostaje dwoma znakami `\` i `n`. Używaj go dla kodu źródłowego, JSON, wyrażeń regularnych w tekście i każdej zawartości zawierającej `"`. Gdy zawartość zawiera `"#`, dodaj `#` do obu ograniczników (`r##"…"##`); `r"…"` bez `#` kończy się na pierwszym `"`.

```nurt example
write "/home/user/app/settings.json" r#"{"debug": false}"# mode: create
```

Rozmiar zapisany w jednostkach dziesiętnych (`mb`) liczy `1mb` jako 1 000 000 bajtów; jednostka binarna (`mib`) liczy 1 048 576 bajtów.

## Argumenty {#arguments}

Argumenty pozycyjne występują w kolejności pozycji w katalogu. Argumenty nazwane zapisuje się `name: value` i mogą występować w dowolnym miejscu po pozycyjnych. Parametry mają typy; wymienia je [gramatyka typów](../../spec/catalog.md).

## Wyrażenia {#expressions}

`filter`, `sort`, `select`, `assert` i `evaluate` przyjmują wyrażenia obliczane dla każdego rekordu. Operatory to `== != < <= > >= ~ !~ in and or not + - * /`. `~` dopasowuje wyrażenie regularne. Funkcje obejmują `ago(duration)`.

## Warunki {#conditions}

`when` uruchamia jedną gałąź. Warunek jest wyrażeniem `bool`: porównania, `and`, `or`, `not`, `exists <path>`, potok odczytujący w nawiasach (`(processes name: "nginx" |> count) > 0`), `exit_code` oraz pola rekordu przechowywanego przez `let`. `otherwise when` się powtarza, a `otherwise` jest opcjonalne. Warunek jest obliczany raz, przed swoją gałęzią; raport podaje jego wartość i numer gałęzi. Warunek, który nie jest `bool`, daje `E_TYPE` przed jakimkolwiek skutkiem, gdy jego typ jest znany przy wiązaniu: porównanie, goły potok, `exit_code` oraz pole rekordu pętli, którego typ deklaruje rekord wyjściowy polecenia źródłowego. To samo dotyczy każdego użycia takiego pola, którego nie może spełnić żadna wartość jego typu: `f.size ~ "x"`, `f.name < 3`, `f.name == 3`, `not f.name`, `f.path - 1`, `1 in f.size`. Jedynym wyjątkiem jest pole typu `any` lub `json`, którego typ zależy od danych: jest ono sprawdzane przy obliczaniu warunku, a niepowodzenie przywraca wtedy konstrukcję. Potok w warunku tylko odczytuje: etap, który może zmienić świat i bierze swoją akcję z wartości niebędącej literałem (`http.request … method: @m`, `git.branch delete: @a`), daje `E_TYPE` przy wiązaniu.

```nurt example
when (read "/etc/app.toml" key: "mode") == "prod" {
    replace /debug = true/ "debug = false" in: "/etc/app.toml" expect: 1
} otherwise when exists "/srv/app/.staging" {
    write "/srv/app/.ready" "staging\n" mode: overwrite
} otherwise {
    write "/srv/app/.dev" "1\n" mode: overwrite
}
```

## Pętle {#loops}

`each <records> as name { … }` uruchamia blok raz dla każdego rekordu, po kolei; `name` jest rekordem, a `name.path` polem. `repeat until: <bool> every: <duration> limit: <duration or number> { … }` uruchamia blok, a następnie sprawdza warunek; `while <bool> limit: <duration or number> { … }` sprawdza warunek przed każdym przebiegiem. Bez `limit` pętla kończy się przy `loop.max_iterations` (10 000) lub `loop.max_time` (10 minut): `repeat` kończy się wtedy `E_LIMIT`, `while` kończy się normalnie, a raport mówi, że zakończył ją limit. Z `limit` pętla ignoruje skonfigurowane wartości domyślne: liczba iteracji nie jest wtedy ograniczona czasem, a czas trwania nie jest ograniczony liczbą iteracji. `preview` planuje jedną iterację `repeat` lub `while`, ponieważ liczba iteracji jest znana dopiero po uruchomieniu; `each` planuje każdą iterację. `and` i `or` obliczają oba operandy, więc potok w prawym operandzie również się uruchamia, gdy rozstrzyga lewy. `break` i `continue` działają wewnątrz pętli, zwykle po `when`. `each` przyjmuje `parallel: N`; każda pętla przyjmuje `atomic: false`, które zachowuje iteracje ukończone przed niepowodzeniem i wskazuje tę, która się nie powiodła. Źródłem `each` może być zakres z obiema granicami: `each 1..10 as n { … }` przebiega liczby całkowite od 1 do 10, a `step: 2` co drugą z nich; zakres, którego pierwsza granica jest większa od ostatniej, nie przebiega niczego, a zakres dłuższy niż `loop.max_iterations` kończy się `E_LIMIT`. Wynikiem `each`, który tylko czyta, są rekordy wszystkich jego iteracji, po kolei, do limitu rekordów wyniku; `each`, który zmienia świat, zgłasza skutki swoich iteracji, a `parallel` nie zbiera rekordów. Po programie, który został uruchomiony, także własną instrukcją, `exit_code` w warunku jest kodem wyjścia ostatniego uruchomionego programu.

```nurt example
each (find "/srv/app" glob: "**/*.log") as f {
    lines f.path |> filter text ~ /ERROR/ |> write "/srv/reports/" + f.name + ".err" mode: overwrite
}
```

## Kilka zmian w jednym wywołaniu {#several-changes-in-one-call}

`steps { … }` zawiera potoki, z których każdy coś zmienia; `let` przekazuje wyniki do dalszych kroków.

```nurt example
steps {
    find "/srv/app/old" glob: "*.conf" |> move to: "/srv/app/conf"
    replace /old\/path/ "conf/path" in: "/srv/app/app.toml" expect: 3
}
```

### Zmiana, sprawdzenie, cofnięcie w jednym wywołaniu {#change-check-undo-in-one-call}

`verify`, które kończy blok, sprawdza wszystkie kroki: zmień wiele plików, sprawdź wynik i wycofaj wszystko, gdy sprawdzenie zawiedzie, w jednym wywołaniu i jednym wpisie dziennika. Bez `check` sprawdzeniem jest `project.check` projektu zmienionych plików. Sprawdzenie `incomplete`, w którym brakuje narzędzia albo nie uruchomiono testów, nie jest zaliczeniem i wycofuje zmianę; `allow_incomplete: true` je przyjmuje.

```nurt example
steps {
    replace /oldName\(/ "newName(" in: ["/home/user/app/src/main.go", "/home/user/app/src/util.go"]
    write "/home/user/app/VERSION" text: "1.4.0" mode: overwrite
    verify
}
```

Gdy sprawdzenie przechodzi, wynikiem jest jeden wiersz z liczbą plików i zmian, skrótem sprawdzenia i `op`, numerem jedynego wpisu dziennika. `undo <op>` odwraca wtedy wszystkie pliki bloku. Gdy sprawdzenie zawodzi, żaden plik nie jest zmieniony, a błąd `E_ROLLED_BACK` niesie przyczynę (diagnostyki sprawdzenia jako `file:line:column  code  message`, nieudane testy) i różnicę wycofanych zmian, więc zmiany nie trzeba odtwarzać. Błąd w kroku wycofuje wykonane już kroki i wskazuje krok. Podgląd planuje każdy krok, nie uruchamia sprawdzenia i niczego nie zapisuje. Skrypt z kilku potoków, który kończy się `verify`, jest tym samym blokiem, bez `steps`.

```nurt example
write "/home/user/app/a.txt" text: "alpha" mode: overwrite
write "/home/user/app/b.txt" text: "beta" mode: overwrite
verify (lines "/home/user/app/b.txt" |> assert contains: "beta")
```

## Funkcje {#functions}

`define name(parameter: type = default, …) { … }` definiuje funkcję; wywołanie zapisuje się `name(value, parameter: value)`. Ciało widzi swoje parametry (`@dir`) i własne `let`, nic z wywołującego. Wartość ostatniej instrukcji jest wynikiem albo wartością `return`, które natychmiast kończy funkcję: `return @n * 2`. Typ wyniku po parametrach, `define fact(n: int): int { … }`, sprawia, że silnik sprawdza wartość, którą funkcja daje (`E_TYPE`). Funkcja może wywoływać samą siebie, a wywołanie może stać w wyrażeniu konstrukcji, w warunku albo w wartości `return`: `return @n * fact(@n - 1)`; funkcję, która zmienia świat, wywołuje się jako instrukcję. Wywołanie może też stać w argumencie etapu, takim jak `evaluate fact(5) + 1` albo `write "/srv/out.txt" label(3)`: jest wykonywane raz, przed etapem, a jego argumenty nie czytają pól rekordów etapu. Rekurencja kończy się `E_LIMIT` przy `function.max_depth` (64). `define` w ciele funkcji jest domknięciem: jego ciało widzi także parametry i nazwy `let` funkcji otaczającej, z wartościami, które miały, gdy `define` się wykonało. Funkcje nie są wartościami; `call("name", argument, …)` wywołuje funkcję, którą nazywa tekst, więc funkcja może być parametrem innej (`define apply(f: text, x: int): int { return call(@f, @x) }`), a `call` odrzuca funkcję, która zmienia świat. Funkcja zdefiniowana w funkcji jest widoczna dla reszty programu po wykonaniu funkcji otaczającej, z wartościami jej ostatniego uruchomienia.

```nurt example
define rotate_logs(dir: path, keep: int = 7) {
    find @dir glob: "*.log.*" |> sort modified order: desc |> skip @keep |> remove
}
rotate_logs("/var/log/app1")
rotate_logs("/var/log/app2", keep: 14)
```

## Łańcuchy {#chains}

`A && B` uruchamia `B`, gdy `A` zakończyło się powodzeniem, a `A || B` uruchamia `B`, gdy `A` zakończyło się niepowodzeniem; łączniki mają ten sam priorytet i są łączne lewostronnie, więc `A && B || C` to `(A && B) || C`. Instrukcja kończy się powodzeniem, gdy kończy się bez błędu, a dla uruchomienia programu z kodem wyjścia 0; instrukcja pominięta zostawia wynik poprzedniej. Składnikami są potoki, wywołania funkcji, `break`, `continue`, `return` i `exit`; konstrukcję zapisuje się w osobnym wierszu. Instrukcja, która zakończyła się błędem, jest wycofywana, zanim wykona się następna, a anulowanie i limit czasu kończą łańcuch. Łańcuch, który kończy się błędem, jest wycofywany w całości, tak jak każda konstrukcja.

```nurt
run ["make"] cwd: "/srv/app" && write "/srv/app/.built" "1\n" mode: overwrite
remove "/srv/app/cache" || write "/srv/app/cache.failed" "1\n" mode: overwrite
run ["make", "test"] cwd: "/srv/app" || exit 2
```

## Błędy, sprzątanie i wyjście {#errors-cleanup-and-exit}

`try { … } on_error as e { … } finally { … }` obejmuje blok. Gdy instrukcja bloku kończy się niepowodzeniem, zmiany bloku są najpierw przywracane; potem wykonuje się procedura obsługi z `e` związanym z rekordem tekstów: `e.code` (`E_NOT_FOUND`), `e.message` i `e.step` (krok przetwarzania, który zgłosił błąd); na końcu wykonuje się `finally`, cokolwiek się stało. `try` ma `on_error`, `finally` albo oba; nazwa po `as` jest opcjonalna. Procedura obsługi nie wykonuje się przy anulowaniu ani przy limicie czasu. Błąd procedury obsługi kończy konstrukcję po wykonaniu `finally`, a konstrukcja jest jednym wpisem dziennika jak każda inna.

```nurt
try {
    run ["make", "test"] cwd: "/srv/app" |> assert exit_code: 0
} on_error as e {
    write "/srv/app/failure.txt" e.message mode: overwrite
} finally {
    remove "/srv/app/.lock" on_missing: skip
}
```

`on_exit { … }` i `on_signal interrupt { … }` rejestrują sprzątanie na początku programu; tam, gdzie stoją, niczego nie wykonują. Sprzątania wykonują się po ostatniej instrukcji, po błędzie, po `exit` i po anulowaniu, ostatnio zarejestrowane jako pierwsze, każde jako osobny wpis dziennika i w wykonaniu, które nie jest anulowane, więc `remove` pliku blokady wykonuje się także po Ctrl-C. `on_signal` przyjmuje `interrupt`, `terminate` albo `hangup` i wykonuje się tylko wtedy, gdy program zakończył ten sygnał; `on_exit` wykonuje się zawsze. Niepowodzenie programu jest wycofywane, zanim wykonają się sprzątania, a niepowodzenie sprzątania nie zastępuje błędu programu.

```nurt
on_exit {
    remove "/srv/app/.lock" on_missing: skip
}
on_signal interrupt {
    write "/srv/app/interrupted" "1\n" mode: overwrite
}
run ["make"] cwd: "/srv/app"
```

`exit N` kończy program z kodem wyjścia `N` procesu `nurt`, liczbą całkowitą od 0 do 255; samo `exit` to `exit 0`, a raport ma składnik `exit`. Program, który kończy się uruchomieniem programu o kodzie wyjścia innym niż 0, kończy się tym kodem, tak jak powłoka. `exit` wewnątrz funkcji jest odrzucane; funkcję kończy `return`.

## Bloki z katalogiem i środowiskiem {#blocks-with-a-directory-and-an-environment}

`with cwd: "/srv/app" env: {"CI": "1"} { … }` uruchamia blok, którego programy i polecenia startują w `cwd` i otrzymują zmienne z `env`: opcje są przekazywane każdemu etapowi bloku, który przyjmuje parametr `cwd` lub `env` i go nie podaje. Etap, który podaje własne `env`, zachowuje swoje wpisy ponad wpisami bloku. Nic nie jest widoczne po bloku, a ścieżki względne innych parametrów są nadal liczone od parametru wywołania `base`.

```nurt
with cwd: "/srv/app" env: {"CI": "1"} {
    run ["npm", "ci"]
    run ["npm", "test"]
}
```

## Ślad wykonania {#trace-of-the-execution}

`nurt --trace <program>` (opcja wywołania `trace: true`) oraz blok `with trace: true { … }` zapisują ślad wykonania w składniku raportu `trace`; jest to odpowiednik `set -x` powłoki i `Set-PSDebug -Trace 1`. Wiersz składa się z `+`, jeszcze jednego `+` dla każdego obejmującego bloku, `L` i numeru wiersza instrukcji w programie oraz instrukcji tak, jak została zapisana; decyzja `when` (`when: branch 2`, `when: otherwise`) i każda iteracja pętli (`iteration 3`) mają własny wiersz, a `let` zapisuje wartość, którą nadał. Blok `with trace: false { … }` wyłącza ślad wewnątrz bloku. Ślad pokazuje, co się wykonało; błąd pozostaje w składniku `error`.

```nurt
each 1..2 as n {
    write "/srv/app/out.txt" "x" mode: overwrite
}
```

Przy `--trace` wynik tego programu kończy się wierszami `+ L1  each 1..2 as n {`, `+ L1  iteration 1`, `++ L2  write "/srv/app/out.txt" "x" mode: overwrite`, `+ L1  iteration 2` oraz wierszem drugiego zapisu.

## Uruchamianie tekstu jako programu {#running-text-as-a-program}

`eval "<program>"` uruchamia tekst jako program Nurt i zwraca jego rekordy, tak jak `eval` powłoki i `Invoke-Expression` dla tekstu polecenia; tekst przechodzi przez ten sam parser, binder, planer i wykonawcę co każdy program, więc ma te same kontrole i limity. `eval` uruchamia tylko program, który czyta: tekst zmieniający świat oraz tekst wywołujący `eval` jest odrzucany błędem `E_ARG`, a zmianę wykonuje się osobnym wywołaniem, z własnym wpisem w dzienniku. Tekst nie widzi nazw programu wokół siebie; wartość trafia do niego przez dołączenie jej znakiem `+`.

```nurt
eval "evaluate 6 * 7"
```

## Pytanie do użytkownika {#asking-the-user}

`ask "<pytanie>"` czyta jeden wiersz od użytkownika przy terminalu i zwraca go jako rekord `value`, tak jak `read -p` powłoki i `Read-Host`; `choices: ["a", "b"]` zmienia pytanie w menu, jak `select`, a `default: "x"` jest odpowiedzią pustego wiersza. Wywołanie bez terminala dla użytkownika (agent, skrypt uruchomiony z potoku) kończy się błędem `E_INTERACTIVE`, którego `fix` jest postacią działającą w takim wywołaniu: odpowiedź jest parametrem skryptu, zadeklarowanym przez `params` i podanym w wierszu poleceń.

```nurt
let name = ask "Name: "
```

## Import funkcji {#importing-functions}

`import "/srv/lib/deploy.nurt"` wczytuje funkcje pliku skryptu przed powiązaniem programu; `names: ["rotate"]` wczytuje tylko wskazane funkcje. Plik zawiera wyłącznie instrukcje `define` i `import`, więc jego wczytanie niczego nie uruchamia, a program, który jest wiązany, haszowany i zapisywany w dzienniku, zawiera kod, który się wykonuje. Ścieżka względna jest liczona od katalogu pliku importującego, a dla samego programu od parametru wywołania `base`. Cykl, plik zawierający inną instrukcję, plik, który nie jest zwykłym plikiem, plik innego konta oraz plik, który mogą zapisywać jego grupa lub inni, są odrzucane. Funkcja o dwukrotnie podanej nazwie kończy się `E_ARG`.

```nurt
import "/srv/lib/deploy.nurt"
rotate_logs("/var/log/app1", keep: 14)
```

## Parametry skryptu {#script-parameters}

Plik zaczyna się od `params { … }`; każdy wiersz to nazwa, typ i opcjonalna wartość domyślna. `nurt run cleanup.nurt dir: "/srv/app" days: 7 dry` przekazuje wartości, `nurt run cleanup.nurt --help` wypisuje deklarację, a silnik pobiera wartości z elementu `params` żądania. Brakująca wartość, nieznana nazwa (z najbliższą nazwą) lub wartość niewłaściwego typu są zgłaszane, zanim cokolwiek się uruchomi.

```nurt example
params {
    dir: path
    days: int = 30
    dry: bool = false
}
find @dir glob: "**/*.log" |> filter modified < ago(@days * 1d) |> remove preview: @dry
```

## Zapisane programy {#saved-programs}

Program, który jest pisany wielokrotnie, jest przechowywany pod nazwą przez `recipe save "name" program: "…"` i uruchamiany przez `recipe run "name"`. Receptura projektu jest przechowywana w pliku `.nurt.recipes.toml` projektu, przeznaczonym dla repozytorium, a receptura konta w `recipes.toml` w katalogu konfiguracji konta; projekt jest przeszukiwany najpierw. Receptura jest całym programem wywołania: jest korygowana, wiązana, planowana, zatwierdzana, zapisywana w dzienniku i ograniczana dokładnie tak jak program, który zawiera, a wynik ma przed sobą jeden wiersz nazywający recepturę. Receptura, która zaczyna się od `params { … }`, przyjmuje wartości z `with: {name: value}`; wartości są wiązane z zadeklarowanymi typami i nigdy nie są dołączane do tekstu programu. Receptura, która uruchamia samą siebie, bezpośrednio lub przez inne receptury, jest odrzucana. Polecenie jest opisane na swojej [stronie](../commands/recipe.md), a pliki w [specyfikacji](../../spec/recipes.md).

## Reguły każdej konstrukcji {#rules-of-every-construct}

Konstrukcja jest jednym wpisem dziennika: jedno `undo` odwraca ją w całości. Działa na zasadzie wszystko albo nic: gdy część się nie powiedzie, dotychczas wprowadzone zmiany są wycofywane, a części, których nie można wycofać (uruchomienie programu, restart), są wymieniane przed zmianą i wskazywane w błędzie. `preview` oblicza wybraną gałąź, iteracje i każdy skutek bez zmiany. Typy, nazwy i liczba argumentów są sprawdzane przed jakimkolwiek skutkiem, a konstrukcje są częścią drzewa składni: żaden tekst nie jest obliczany.

## Skrót dla wartości logicznych {#boolean-shorthand}

Parametr typu `bool` zapisany bez wartości ma wartość `true`: `remove "/tmp/x" preview`, `nurt run cleanup.nurt dry`. `false` zawsze zapisuje się jawnie (`preview: false`). Parametr, który nie jest `bool`, zapisany bez wartości daje `E_MISSING_PARAM` z oczekiwanym typem.

## Korekty {#corrections}

Nurt akceptuje nawyki z innych powłok i formy z drobnymi błędami. Korekta zmienia formę programu i nigdy jego znaczenie. Korekty dotykające celu zmiany są zgłaszane z uszeregowanymi kandydatami zamiast być stosowane. Nawyki bash i PowerShell oraz postać każdego z nich w Nurt wymieniają ściągawki dla [bash](../cheatsheets/nurt-for-bash-users.md) i [PowerShell](../cheatsheets/nurt-for-powershell-users.md).

Słowo bez cudzysłowu w miejscu, gdzie powinien stać tekst, jest odczytywane jako ten tekst w programie, który tylko czyta: `help run` jest wykonywane jako `help "run"`, a raport nazywa korektę. Program, który coś zmienia, nie jest wykonywany; odpowiedzią jest `E_AMBIGUOUS` ze skorygowanym programem. Klucz `correction.auto_accept` ustawiony na `case_only` wykonuje bez `accept` program, którego jedyny kandydat różni się od zapisanego programu wyłącznie wielkością liter nazw poleceń; wartością domyślną jest `none`.

## Błędy {#errors}

Błąd ma stały kod, taki jak `E_UNKNOWN_PARAM`, komunikat oraz, gdy są znane, etap, pozycję i program zastępczy. [Kody błędów](../../spec/errors.md) wymieniają kody.

Każda odmowa zawiera `fix`, czyli kompletny program do ponownego wysłania, albo listę `expected` przyjmowanych wartości, aby nie było potrzebne drugie wywołanie, by dowiedzieć się, jak kontynuować. Cel, który istnieje, otrzymuje program z `mode: overwrite`, a `expected` wymienia drugą przyjmowaną wartość (`append`); brakujący katalog nadrzędny otrzymuje `parents: true`; brakująca nazwa otrzymuje najbliższą nazwę z jej katalogu, z zamiennikiem nazwanym w `found` (`B.txt, nearest b.txt`), a brakująca nazwa bez bliskiego wpisu otrzymuje `expected` z wpisami jej katalogu; brakująca wartość wyliczenia otrzymuje wartość najbezpieczniejszą; opcja wywołania zapisana wewnątrz programu (`limit:`, `save_to:`) otrzymuje program bez niej; a pole, które ma tylko inna postać rekordów (`subject` w `git.show`), otrzymuje program z parametrem wybierającym tę postać (`hunks: false`). Ścieżki, które program zapisał względem bazy, pozostają w `fix` względne, a `fix` jednego potoku jest jednym wierszem.

Pozostałe odmowy stosują tę samą regułę: nieaktualny plik otrzymuje program z `if_match`, który plik ma teraz; `replace`, którego `expect` był błędny, otrzymuje program z znalezioną liczbą; operacja, która potrzebuje więcej uprawnień, otrzymuje `privilege: elevated`; katalog, który nie jest repozytorium, otrzymuje `run ["git", "init"] cwd: …` albo repozytorium nad nim lub pod nim; program, którego nie ma w ścieżce, otrzymuje najbliższy program; program z dwoma etapami zmieniającymi otrzymuje swoje pierwsze wywołanie, a `next_steps` zawiera wywołania, które po nim następują; nieznane zadanie otrzymuje `jobs`; operacja, której nie ma w dzienniku, otrzymuje `history`; podpis, którego nie można wykonać, otrzymuje program z `sign: false`; zakres zapisany w odwrotnej kolejności otrzymuje zakres we właściwej kolejności; a katalog podany zamiast pliku otrzymuje `list` tego katalogu. Wartość wyliczenia jest gołym słowem: tekst taki jak `"ours"` na jej miejscu to `E_TYPE`, którego `fix` zapisuje go jako `ours`, także wewnątrz mapy takiej jak `hunks: {"1": ours}`. Gdy żaden program nie jest pewny, odmowa wymienia `expected` i pozostawia wybór wywołującemu.

Program zmieniający, który pozostawia wartości domyślnej parametr decydujący o skutku, zgłasza to w tekście jako `defaulted mode=auto`.

## Wybór konstrukcji {#choosing-a-construct}

| Zadanie | Zapis | Dziennik i niepowodzenie |
|---|---|---|
| jedna zmiana | potok z jednym etapem zmieniającym na końcu | jeden wpis |
| kilka zmian, które stoją lub upadają razem | `steps { … }` | jeden wpis, wszystko albo nic |
| kilka zmian sprawdzanych jako całość | `steps { … verify … }` albo skrypt kończący się `verify` | jeden wpis; nieudane sprawdzenie lub nieudany krok wycofuje wszystko |
| zmiana zależna od znalezionego stanu | `when … otherwise …` | jeden wpis z wybraną gałęzią |
| ta sama zmiana dla wielu rekordów | `each … as name { … }` | jeden wpis; `atomic: false` zachowuje ukończone iteracje |
| oczekiwanie na stan lub powtarzanie do limitu | `repeat until:` lub `while`, z `limit` | jeden wpis; limit kończy się `E_LIMIT` w `repeat` |
| zmiana używana kilka razy w pliku | `define name(…) { … }` | część wpisu wywołującego |
| plik przyjmujący wartości | `params { … }`, następnie `nurt run file.nurt name: value` | sprawdzane przed jakimkolwiek skutkiem |

Pojedynczy potok z więcej niż jednym etapem zmieniającym daje `E_ONE_EFFECT`; korekta jako pierwszego kandydata proponuje te same potoki wewnątrz `steps`. Tryb `script: true` pozostaje dla skryptów, które chcą osobnego wpisu dziennika dla każdego potoku.

## Gdzie opisano pozostałe funkcje {#where-the-other-features-are-described}

- `sql` zmienia bazę danych bez `write: true`, akceptuje `BEGIN`, `COMMIT`, `ROLLBACK`, `ATTACH`, `VACUUM` i `VACUUM INTO` oraz zapisuje w dzienniku każdy plik bazy danych, który zmienia: zobacz [polecenie](../commands/sql.md).
- `create` tworzy potoki nazwane (`type: fifo`) i węzły urządzeń (`type: device`): zobacz [przewodnik dla Linuksa i macOS](../guides/unix.md).
- Konta, grupy, zamontowania, parametry jądra, zapora sieciowa, sieć, zegar, zasilanie i dyski oraz praca z podwyższonymi uprawnieniami przez `privilege` i `as_user`: zobacz [przewodnik administracji](../guides/administration.md).
- Nawyki bash i PowerShell oraz ich postać w Nurt: zobacz przewodniki dla [bash](../guides/bash-migration.md) i [PowerShell](../guides/powershell-migration.md).

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
