---
title: Język
order: 4
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/site/language.md -->
<!-- Responsibility:   Summary of the rules of the Nurt language that the documentation uses: programs, pipelines and values. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-05 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->
<a id="language"></a>

# Język

Język definiuje specyfikacja: [drzewo składni](../../spec/syntax-tree.md), [katalog](../../spec/catalog.md), [rekordy](../../spec/records.md) i [etapy](../../spec/stages.md). Ta strona podsumowuje reguły, których używa dokumentacja.

<a id="programs-and-pipelines"></a>

## Programy i potoki

Program to ciąg instrukcji rozdzielonych podziałami wiersza. Instrukcja jest potokiem lub powiązaniem `let`. Potok to polecenie, po którym następują polecenia połączone przez `|>`. Podział wiersza przed `|>` kontynuuje potok.

```nurt example
let recent = find "/home/user/app/src" glob: "**/*.ts" |> filter modified > ago(1h)
@recent |> count
```

`let name = pipeline` zapisuje wynik pod nazwą, a `@name` go używa. W tekście nie ma zmiennych ani podstawiania `$` w wartościach.

Wiersz, który zaczyna się od nazwy programu systemu (pliku w `PATH`, w systemie Windows z rozszerzeniami z `PATHEXT`), a nie od nazwy polecenia, uruchamia ten program bez powłoki: `make test -j4` to `run ["make", "test", "-j4"]`. Słowa zachowują cytowanie powłoki i nigdy nie są dzielone, rozwijane ani dopasowywane do nazw plików, a argumenty `run` następują po nich (`make test cwd: "/srv/app" timeout: 10m`). Polecenie Nurt ma pierwszeństwo przed programem o tej samej nazwie; przedrostek `^` uruchamia program: `^sort -u` to `run ["sort", "-u"]`. Kolejność pierwszeństwa opisuje [gramatyka](../../spec/grammar.md). Raport pokazuje korektę `B60` i uruchomiony program, więc wiersz kosztuje jedno wywołanie, tak samo jak polecenie.

Powiązanie `let`, które przechowuje jeden rekord z jedną wartością (`let i = evaluate 0`), w wyrażeniu jest tą wartością: `@i + 1`, `(@i) < 3`, `@i == 0` i `-@i` używają liczby, natomiast `@i |> …`, `each @i as r` i `@i.0.value` używają rekordów. Powiązanie `let`, które przechowuje wiele rekordów, jest listą, a nie liczbą: `@files < 3` kończy się błędem `E_TYPE`. Nazwa zdefiniowana przez `let` wewnątrz bloku znika po bloku, z wyjątkiem nazwy, która była już zdefiniowana na zewnątrz: takie `let` zastępuje nazwę zewnętrzną, dzięki czemu licznik działa w pętli.

```nurt example
let i = evaluate 0
while @i < 3 {
    let i = evaluate @i + 1
}
@i
```

<a id="variables-and-counters"></a>

## Zmienne i liczniki

`let name = expression` zapisuje wartość: `let i = 0`, `let limit = 10mb`, `let names = ["a", "b"]`, `let next = @i + 1`. Prawa strona jest wyrażeniem, gdy zaczyna się od literału, `-`, `not`, `(`, `[`, `{` albo od odwołania, po którym następuje operator; każda inna prawa strona jest potokiem (`let n = @files |> count`). Zapisaną wartością jest wynik `evaluate expression`, a program jest drukowany w tej długiej postaci.

`name += expression` oraz postacie `-=`, `*=` i `/=` zmieniają nazwę, która jest już powiązana: `i += 1` oznacza `let i = @i + 1`. Operator i znak równości zapisuje się razem. Nazwa powiązana przed blokiem i powiązana ponownie wewnątrz niego zachowuje nową wartość po bloku, więc licznik, suma lub flaga działają w `while`, `each` i `repeat`; nazwa powiązana po raz pierwszy wewnątrz bloku znika po nim.

```nurt example
let total = 0b
each (find "/home/user/app" glob: "**/*.log") as f {
    total += f.size
}
@total
```

```nurt example
let i = 0
while @i < 3 {
    i += 1
}
@i
```

<a id="values"></a>

## Wartości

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

<a id="arguments"></a>

## Argumenty

Argumenty pozycyjne występują w kolejności pozycji w katalogu. Argumenty nazwane zapisuje się `name: value` i mogą występować w dowolnym miejscu po pozycyjnych. Parametry mają typy; wymienia je [gramatyka typów](../../spec/catalog.md).

<a id="expressions"></a>

## Wyrażenia

`filter`, `sort`, `select`, `assert` i `evaluate` przyjmują wyrażenia obliczane dla każdego rekordu. Operatory, od wiążącego najsłabiej, to `or`, `and`, `not`, `== != < <= > >= ~ !~ in`, `+ -`, `* / %`, `**` oraz jednoargumentowy `-`. `~` dopasowuje wyrażenie regularne. `%` jest resztą z dzielenia ze znakiem lewego argumentu, a `**` potęgowaniem, które jest prawostronnie łączne (`2 ** 3 ** 2` oznacza `2 ** 9`) i działa na argument zanegowany tak, jak zapisano (`-2 ** 2` oznacza `(-2) ** 2`). Żaden z tych operatorów nie ma własnego węzła w drzewie składni: `a % b` jest wywołaniem `mod(a, b)`, a `a ** b` wywołaniem `pow(a, b)`; drukarka zapisuje wywołanie. Myślnik połączony ze słowami po obu stronach za ścieżką jest częścią klucza: `headers.content-type` to klucz `content-type` w `headers`, tak samo w `select` i w `filter`, a samo `content-type` to pole o tej nazwie, gdy rekordy wejściowe je mają; w przeciwnym razie to odejmowanie. Odejmowanie zapisuje się ze spacjami (`end - start`). Klucz można też zapisać jako tekst po kropce, `headers."content-type"`, albo w nawiasach, `headers["content-type"]`.

<a id="numeric-functions"></a>

### Funkcje liczbowe

| Funkcja | Wynik |
|---|---|
| `mod(a, b)` | reszta z dzielenia `a / b`; `int` dla liczb całkowitych; dzielenie przez zero kończy się błędem `E_INVALID_VALUE` |
| `pow(a, b)` | potęga; `int` dla liczb całkowitych i nieujemnego wykładnika, w pozostałych przypadkach `number`; wynik, który się nie mieści, kończy się błędem `E_INVALID_VALUE` z problemem `overflow` |
| `quotient(a, b)` | część całkowita `a / b`, obcięta w stronę zera |
| `bit_and(a, b)`, `bit_or(a, b)`, `bit_xor(a, b)`, `bit_not(a)` | operacje bitowe na liczbach całkowitych |
| `shift_left(a, n)`, `shift_right(a, n)` | przesunięcie o `n` miejsc, od 0 do 63; przesunięcie w lewo, które gubi bit, jest przepełnieniem |
| `choose(condition, then, otherwise)` | `then` dla `true`, `otherwise` dla `false` i `null`; obie wartości są obliczane przed wywołaniem |
| `to_int(value)`, `to_int(text, base)` | liczba całkowita z tekstu cyfr, z liczby (obciętej w stronę zera) lub z `bool`; podstawa jest od 2 do 36 |
| `to_number(value)` | liczba z tekstu lub z liczby całkowitej |

Argument `null` daje `null`, z wyjątkiem `choose`. Wynik całkowity mieści się w zakresie ±(2^53 - 1), zakresie literału całkowitego, tak jak wynik operatora: `pow(2, 53)`, `shift_left(1, 60)`, `to_int("9007199254740992")`, a także `round` i `sum` większej liczby całkowitej, kończą się błędem `E_INVALID_VALUE` z problemem `overflow`.

```nurt example
let n = 17
let remainder = @n % 5
let power = 2 ** 10
let kind = evaluate choose(@n % 2 == 0, "even", "odd")
let flags = evaluate bit_and(255, 6)
```

<a id="text-functions"></a>

### Funkcje tekstowe

Pozycje liczą znaki. Funkcja, która odwzorowuje jeden tekst na jeden tekst, zachowuje typ swojego argumentu, więc `path` pozostaje `path`. Argument `null` daje `null`, z wyjątkiem `default` i `require`. Powiązanie `let`, które przechowuje jeden rekord z jedną wartością, jest w argumencie tą wartością.

| Funkcja | Wynik |
|---|---|
| `substring(text, start)`, `substring(text, start, length)` | wycinek; ujemne `start` liczy od końca, ujemne `length` kończy wycinek tyle znaków przed końcem (`${v:0:5}` oznacza `substring(@v, 0, 5)`) |
| `strip_prefix(text, pattern)`, `strip_suffix(text, pattern)` | tekst bez najkrótszego przedrostka lub przyrostka, który pasuje do wzorca; trzeci argument `true` usuwa najdłuższy. Wzorcem jest tekst, `glob("*/")` albo wyrażenie regularne, które musi pasować do całej usuwanej części (`${v#p}`, `${v##p}`, `${v%p}`, `${v%%p}`) |
| `glob(text)` | wzorzec glob dla `strip_prefix` i `strip_suffix` |
| `replace_text(text, from, to)`, `replace_first(text, from, to)` | zamiana wszystkich wystąpień albo pierwszego (`${v//a/b}`, `${v/a/b}`) |
| `split(text)`, `split(text, separator)`, `split(text, separator, limit)` | lista tekstów; bez separatora tekst jest dzielony na białych znakach, pusty separator daje znaki, separatorem może być także wyrażenie regularne |
| `join(list)`, `join(list, separator)` | elementy zapisane jako tekst i połączone |
| `pad_left(text, width)`, `pad_left(text, width, fill)`, `pad_right(…)` | tekst dopełniony do `width` znaków wypełnieniem z jednego znaku; liczba jest wcześniej zapisywana jako tekst |
| `repeat_text(text, count)` | powtórzony tekst, do 1 MiB |
| `index_of(text, needle)`, `index_of(list, item)` | pozycja pierwszego wystąpienia albo `-1` |
| `len(text)` | liczba znaków (`${#v}`) |
| `upper(text)`, `lower(text)`, `upper_first(text)`, `lower_first(text)` | wielkość liter całego tekstu albo pierwszej litery (`${v^^}`, `${v,,}`, `${v^}`, `${v,}`) |
| `upper_ascii(text)`, `lower_ascii(text)` | wielkość samych liter od `a` do `z`, tak jak zmienia ją `tr a-z A-Z`; każda inna litera zostaje bez zmian |
| `default(value, fallback)` | wartość zastępcza dla `null`, pustego tekstu i pustej listy (`${v:-x}`) |
| `require(value, message)` | wartość albo błąd `E_INVALID_VALUE` z komunikatem, gdy wartość jest `null` lub pusta (`${v:?message}`) |
| `regex_replace(text, pattern, replacement)` | zamiana każdego dopasowania wyrażenia regularnego; `$1` i `${name}` w zamienniku są grupami dopasowania; wzorzec podany jako tekst nie ma flag |
| `regex_escape(text)` | tekst ze znakami składni wzorca zapisanymi jako one same, dla wartości wewnątrz wyrażenia regularnego |
| `to_text(value)`, `text(value)` | tekst jednej wartości; lista, mapa i rekord nie są jedną wartością (`E_TYPE`) |
| `text + number`, `number + text`, `text + bool` | `+` łączy tekst z liczbą lub wartością logiczną zapisaną jako tekst: `"n=" + 1` daje `"n=1"` |
| `format(template, argument…)` | szablon z wypełnionymi miejscami |

Szablon `format` zawiera `{}` dla następnego argumentu, `{n}` dla argumentu `n` liczonego od 0 oraz `{:layout}` lub `{n:layout}` dla układu. `{{` i `}}` są samymi nawiasami. Układ to w tej kolejności: opcjonalny znak wypełnienia i wyrównanie (`<`, `>`, `^`), `0` dopełniające liczbę zerami, szerokość, `.` i precyzja oraz typ. Precyzja jest liczbą cyfr ułamkowych liczby i największą długością tekstu; typy `x`, `X`, `o` i `b` zapisują liczbę całkowitą w systemie szesnastkowym, ósemkowym i dwójkowym. `null` jest zapisywane jako pusty tekst, a lista z więcej niż jedną wartością kończy się błędem `E_TYPE`.

<a id="lists-time-and-urls"></a>

### Listy, czas i adresy URL

Polecenia `sort` i `summarize` działają na rekordach; te funkcje działają na liście, którą trzyma wyrażenie. Argument `null` daje `null`.

| Funkcja | Wynik |
|---|---|
| `sum(list)` | suma liczb całkowitych (`int`) lub liczb (`number`); `0` dla pustej listy; przepełnienie to `E_INVALID_VALUE` |
| `sort(list)`, `sort(list, "desc")` | elementy w porządku rosnącym lub malejącym; elementy z różnych rodzin typów to `E_TYPE` |
| `reverse(list)` | elementy w odwrotnej kolejności |
| `at(list, index)`, `list[index]` | element na pozycji liczonej od 0, od końca dla liczby ujemnej, `null` poza listą; `@xs[0]` zapisane tuż po wartości to `at(@xs, 0)` |
| `at(map, key)`, `map[key]` | wartość pod kluczem tekstowym mapy albo pole rekordu, `null` przy braku; `headers["content-type"]` odczytuje klucz, który nie jest nazwą |
| `format_time(instant, layout)`, `format_time(instant, layout, zone)` | chwila zapisana układem `strftime`, na przykład `%Y-%m-%d %H:%M`; strefa to nazwa IANA, na przykład `"Europe/Warsaw"`, bez niej UTC |
| `time_parts(instant)`, `time_parts(instant, zone)` | mapa z polami `year`, `month`, `day`, `hour`, `minute`, `second`, `weekday` (1 to poniedziałek), `day_of_year` i `unix` |
| `tz()` | nazwa IANA strefy czasowej obliczenia, `"UTC"`, chyba że środowisko wskazuje inną |
| `url_encode(text)` | tekst jako część adresu URL: każdy bajt poza literą, cyfrą, `-`, `_`, `.` i `~` to `%` i dwie cyfry szesnastkowe |

<a id="facts-of-the-running-program"></a>

### Fakty o działającym programie

| Funkcja | Wynik |
|---|---|
| `pid()` | identyfikator procesu silnika (`$$`, `$PID`) |
| `parent_pid()` | identyfikator jego rodzica (`$PPID`); znany tylko w Linuksie, gdzie indziej `E_UNSUPPORTED`, a polecenie `processes` go podaje |
| `hostname()` | nazwa hosta (`$HOSTNAME`, `$env:COMPUTERNAME`) |
| `elapsed()` | `duration` od uruchomienia programu; wywołanie w argumencie jest obliczane dla każdego rekordu |
| `env(name)` | wartość zmiennej środowiska procesu silnika albo `null`; `default(env("X"), "y")` to `${X:-y}`. Zmienna ustawiona przez `session env:` trafia do programów `run` i nie jest czytana przez `env` |
| `random(0..32767)` | `$RANDOM` powłoki bash |

Funkcje kończą się błędem `E_UNSUPPORTED` w obliczeniu bez działającego programu, na przykład przy sprawdzaniu tekstu poza silnikiem.

<a id="values-in-text"></a>

### Wartości w tekście

Tekst w cudzysłowach może zawierać miejsca na wartości: `"{@dir}/file"` i `"{@f.name}.bak"`. Miejscem jest `{@name}` albo `{@name.field}`; tekst jest wywołaniem `format("{}/file", @dir)`, które zapisuje drukarka. Wartość jest wstawiana jako jeden kawałek tekstu. Nie jest dzielona na słowa, nie jest czytana jako wzorzec i nie jest rozwijana, więc wartość ze spacjami, `*` lub `$` pozostaje taka, jaka jest.

- Miejsce otwiera wyłącznie `{@`. Znak `{`, po którym nie następuje `@`, jest sobą samym, a `{{@` oznacza znaki `{@`. Miejsce, które nie jest odwołaniem i znakiem `}` (`"{@}"`, `"{@A}"`, `"{@a"`), kończy się błędem `E_SYNTAX`.
- Tekst surowy (`r#"…"#`) nie zawiera miejsc.
- Wartość musi być jedna: lista z jednym rekordem z jednym polem jest tym polem, każda inna lista kończy się błędem `E_TYPE`. `null` jest pustym tekstem.
- Miejsca są odrzucane tam, gdzie tekst jest czytany jako kod, ponieważ wartość mogłaby zmienić kod: instrukcje `sql` (użyj `params: [@id]`), jeden tekst wiersza powłoki w `run` (użyj `run ["program", @argument]`) oraz wyrażenie regularne (zapisz `format("^{}$", regex_escape(@name))`; `regex_escape(text)` zapisuje każdy znak składni wzorca jako on sam).

```nurt example
let dir = "/home/user/app"
let log = evaluate "{@dir}/build.log"
find "{@dir}/src" glob: "*.rs" |> count
```

```nurt example
let name = "report.final.txt"
let stem = evaluate strip_suffix(@name, glob(".*"), true)
let parts = evaluate split("a,b,c", ",")
let row = evaluate format("{:>8} | {:05} | {:.2}", "total", 42, 3.14159)
```

<a id="output-of-a-program-as-a-value"></a>

### Wynik programu jako wartość

Potok w nawiasach, zapisany tam, gdzie argument przyjmuje tekst lub ścieżkę, jest wartością tego argumentu, tak jak `$(…)` w powłoce: `run ["git", "tag", "v1", (run ["git", "rev-parse", "HEAD"])]`, `lines (run ["git", "rev-parse", "--show-toplevel"])` oraz `run ["echo", format("{}/bin", (run ["git", "rev-parse", "--show-toplevel"]))]`. Wartością `run` jest jego standardowe wyjście bez znaków końca wiersza na końcu; jest jednym słowem polecenia zewnętrznego i nigdy nie jest dzielone na spacjach. Program kończący się kodem innym niż 0 kończy podstawienie błędem `E_STAGE_FAILED`, a etap zewnętrzny nie startuje. Potok odczytu (`find`, `git.branch`, …) daje jedyne pole jedynego rekordu. Potok zmieniający pliki to `E_TYPE`. W warunku `when`, `while` i `verify` wartościami są tylko potoki odczytu. Szczegóły opisuje strona `run`.

<a id="conditions"></a>

## Warunki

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

<a id="loops"></a>

## Pętle

`each <records> as name { … }` uruchamia blok raz dla każdego rekordu, po kolei; `name` jest rekordem, a `name.path` polem. Lista wartości daje te wartości, a zakres z obiema granicami daje swoje liczby całkowite: `each 1..10 as n { … }` uruchamia blok dziesięć razy, a `n` jest liczbą całkowitą (`for n in {1..10}`); `step: 2` przebiega co drugą z nich, a zakres, którego pierwsza granica jest większa od ostatniej, nie przebiega niczego. Zakres zapisany w `each`, dłuższy niż `loop.max_iterations`, kończy się `E_LIMIT`; zakres zapisany w wartości, mający więcej niż 100 000 elementów, oraz zakres bez jednej z granic kończy się błędem `E_INVALID_VALUE`. `repeat until: <bool> every: <duration> limit: <duration or number> { … }` uruchamia blok, a następnie sprawdza warunek; `while <bool> limit: <duration or number> { … }` sprawdza warunek przed każdym przebiegiem. Bez `limit` pętla kończy się przy `loop.max_iterations` (10 000) lub `loop.max_time` (10 minut): `repeat` kończy się wtedy `E_LIMIT`, `while` kończy się normalnie, a raport mówi, że zakończył ją limit. `repeat`, który zmienia świat, jest przy limicie wycofywany i kończy się błędem `E_ROLLED_BACK` z przyczyną `E_LIMIT`; z `atomic: false` zachowuje swoje iteracje i kończy się błędem `E_LIMIT`. Z `limit` pętla ignoruje skonfigurowane wartości domyślne: liczba iteracji nie jest wtedy ograniczona czasem, a czas trwania nie jest ograniczony liczbą iteracji. `preview` planuje jedną iterację `repeat` lub `while`, ponieważ liczba iteracji jest znana dopiero po uruchomieniu; `each` planuje każdą iterację. `and` i `or` obliczają oba operandy, więc potok w prawym operandzie również się uruchamia, gdy rozstrzyga lewy. `break` i `continue` działają wewnątrz pętli, zwykle po `when`. `each` przyjmuje `parallel: N`; każda pętla przyjmuje `atomic: false`, które zachowuje iteracje ukończone przed niepowodzeniem w jednym wpisie pętli, przywraca tylko zmiany iteracji, która się nie powiodła, i ją wskazuje; nic po pętli w obejmującej ją konstrukcji się wtedy nie wykonuje. Wynikiem `each`, który tylko czyta, są rekordy wszystkich jego iteracji, po kolei, do limitu rekordów wyniku; `each`, który zmienia świat, zgłasza skutki swoich iteracji, a `parallel` nie zbiera rekordów. Po programie, który został uruchomiony, także własną instrukcją, `exit_code` w warunku jest kodem wyjścia ostatniego uruchomionego programu.

```nurt example
each (find "/srv/app" glob: "**/*.log") as f {
    lines f.path |> filter text ~ /ERROR/ |> write "/srv/reports/" + f.name + ".err" mode: overwrite
}
```

<a id="programs-that-exchange-bytes"></a>

## Programy wymieniające bajty

`run`, które następuje po `run` i podaje `input: stdin`, jest następnym programem potoku: bajty standardowego wyjścia pierwszego płyną na standardowe wejście drugiego, gdy oba działają, bez pliku i bez powłoki, a wynik wymienia kod zakończenia każdego programu w `pipe_status`. `run [["a"], ["b"]]` jest tym samym potokiem zapisanym jako lista. `stdout:`, `stderr:`, `mode:` i `tee:` kierują wyjście do plików, które kosz potrafi przywrócić. Po `run` etap `lines` odczytuje wyjście programu jako rekordy.

```nurt example
run ["gzip", "-dc", "/srv/backup/app.tar.gz"] cwd: "/srv" |> run ["tar", "-t"] input: stdin |> select pipe_status
run ["make"] cwd: "/srv/app" stdout: "/srv/app/build.log" stderr: stdout mode: append
run ["git", "rev-parse", "HEAD"] cwd: "/srv/app" |> lines |> first 1
```

<a id="several-changes-in-one-call"></a>

## Kilka zmian w jednym wywołaniu

`steps { … }` zawiera potoki, z których każdy coś zmienia; `let` przekazuje wyniki do dalszych kroków.

```nurt example
steps {
    find "/srv/app/old" glob: "*.conf" |> move to: "/srv/app/conf"
    replace /old\/path/ "conf/path" in: "/srv/app/app.toml" expect: 3
}
```

<a id="change-check-undo-in-one-call"></a>

### Zmiana, sprawdzenie, cofnięcie w jednym wywołaniu

`verify`, które kończy blok, sprawdza wszystkie kroki: zmień wiele plików, sprawdź wynik i wycofaj wszystko, gdy sprawdzenie zawiedzie, w jednym wywołaniu i jednym wpisie kosza. Bez `check` sprawdzeniem jest `project.check` projektu zmienionych plików. Sprawdzenie `incomplete`, w którym brakuje narzędzia albo nie uruchomiono testów, nie jest zaliczeniem i wycofuje zmianę; `allow_incomplete: true` je przyjmuje.

```nurt example
steps {
    replace /oldName\(/ "newName(" in: ["/home/user/app/src/main.go", "/home/user/app/src/util.go"]
    write "/home/user/app/VERSION" text: "1.4.0" mode: overwrite
    verify
}
```

Gdy sprawdzenie przechodzi, wynikiem jest jeden wiersz z liczbą plików i zmian, skrótem sprawdzenia i `op`, numerem jedynego wpisu kosza. `undo <op>` odwraca wtedy wszystkie pliki bloku. Gdy sprawdzenie zawodzi, żaden plik nie jest zmieniony, a błąd `E_ROLLED_BACK` niesie przyczynę (diagnostyki sprawdzenia jako `file:line:column  code  message`, nieudane testy) i różnicę wycofanych zmian, więc zmiany nie trzeba odtwarzać. Błąd w kroku wycofuje wykonane już kroki i wskazuje krok. Krok `run` jest czekany do końca programu, choć trwa dłużej niż domyślne `wait`; kod zakończenia różny od zera nie jest błędem kroku, chyba że krok ma `|> assert exit_code: 0`. Pliki zmienione przez program należą do tego samego wpisu, więc `undo <op>` przywraca je razem z pozostałymi. Podgląd planuje każdy krok, nie uruchamia sprawdzenia i niczego nie zapisuje. Skrypt z kilku potoków, który kończy się `verify`, jest tym samym blokiem, bez `steps`.

```nurt example
write "/home/user/app/a.txt" text: "alpha" mode: overwrite
write "/home/user/app/b.txt" text: "beta" mode: overwrite
verify (lines "/home/user/app/b.txt" |> assert contains: "beta")
```

<a id="functions"></a>

## Funkcje

`define name(parameter: type = default, …) { … }` definiuje funkcję; wywołanie zapisuje się `name(value, parameter: value)`. Ciało widzi swoje parametry (`@dir`) i własne `let`, nic z wywołującego. Wartość ostatniej instrukcji jest wynikiem albo wartością `return`, które natychmiast kończy funkcję: `return @n * 2`. Typ wyniku po parametrach, `define fact(n: int): int { … }`, sprawia, że silnik sprawdza wartość, którą funkcja daje (`E_TYPE`). Funkcja może wywoływać samą siebie, a wywołanie może stać w wyrażeniu konstrukcji, w warunku albo w wartości `return`: `return @n * fact(@n - 1)`; funkcję, która zmienia świat, wywołuje się jako instrukcję. Argumenty wywołania w wyrażeniu mogą być też nazwane, po pozycyjnych: `when scale(3, n: 2) == 6 { … }`; nieznana nazwa jest błędem `E_UNKNOWN_PARAM`, parametr podany dwa razy `E_PARAM_CONFLICT`, a funkcje wbudowane (`lower`, `ago`, …) przyjmują tylko argumenty pozycyjne. Wywołanie może też stać w argumencie etapu, takim jak `evaluate fact(5) + 1` albo `write "/srv/out.txt" label(3)`: jest wykonywane raz, przed etapem, a jego argumenty nie czytają pól rekordów etapu. Rekurencja kończy się `E_LIMIT` przy `function.max_depth` (64). `define` w ciele funkcji jest domknięciem: jego ciało widzi także parametry i nazwy `let` funkcji otaczającej, z wartościami, które miały, gdy `define` się wykonało. Funkcje nie są wartościami; `call("name", argument, …)` wywołuje funkcję, którą nazywa tekst, więc funkcja może być parametrem innej (`define apply(f: text, x: int): int { return call(@f, @x) }`), a `call` odrzuca funkcję, która zmienia świat. Funkcja zdefiniowana w funkcji jest widoczna dla reszty programu po wykonaniu funkcji otaczającej, z wartościami jej ostatniego uruchomienia.

```nurt example
define rotate_logs(dir: path, keep: int = 7) {
    find @dir glob: "*.log.*" |> sort modified order: desc |> skip @keep |> remove
}
rotate_logs("/var/log/app1")
rotate_logs("/var/log/app2", keep: 14)
```

<a id="chains"></a>

## Łańcuchy

`A && B` uruchamia `B`, gdy `A` zakończyło się powodzeniem, a `A || B` uruchamia `B`, gdy `A` zakończyło się niepowodzeniem; łączniki mają ten sam priorytet i są łączne lewostronnie, więc `A && B || C` to `(A && B) || C`. Instrukcja kończy się powodzeniem, gdy kończy się bez błędu, a dla uruchomienia programu z kodem wyjścia 0; instrukcja pominięta zostawia wynik poprzedniej. Składnikami są potoki, wywołania funkcji, `break`, `continue`, `return` i `exit`; konstrukcję zapisuje się w osobnym wierszu. Instrukcja, która zakończyła się błędem, jest wycofywana, zanim wykona się następna, a anulowanie i limit czasu kończą łańcuch. Łańcuch, który kończy się błędem, jest wycofywany w całości, tak jak każda konstrukcja.

```nurt
run ["make"] cwd: "/srv/app" && write "/srv/app/.built" "1\n" mode: overwrite
remove "/srv/app/cache" || write "/srv/app/cache.failed" "1\n" mode: overwrite
run ["make", "test"] cwd: "/srv/app" || exit 2
```

<a id="errors-cleanup-and-exit"></a>

## Błędy, sprzątanie i wyjście

`try { … } on_error as e { … } finally { … }` obejmuje blok. Gdy instrukcja bloku kończy się niepowodzeniem, zmiany bloku są najpierw przywracane; potem wykonuje się procedura obsługi z `e` związanym z rekordem tekstów: `e.code` (`E_NOT_FOUND`), `e.message` i `e.step` (krok przetwarzania, który zgłosił błąd); na końcu wykonuje się `finally`, cokolwiek się stało. `try` ma `on_error`, `finally` albo oba; nazwa po `as` jest opcjonalna. Procedura obsługi nie wykonuje się przy anulowaniu ani przy limicie czasu. Błąd procedury obsługi kończy konstrukcję po wykonaniu `finally`, a konstrukcja jest jednym wpisem kosza jak każda inna.

```nurt
try {
    run ["make", "test"] cwd: "/srv/app" |> assert exit_code: 0
} on_error as e {
    write "/srv/app/failure.txt" e.message mode: overwrite
} finally {
    remove "/srv/app/.lock" on_missing: skip
}
```

`on_exit { … }` i `on_signal interrupt { … }` rejestrują sprzątanie na początku programu; tam, gdzie stoją, niczego nie wykonują. Sprzątania wykonują się po ostatniej instrukcji, po błędzie, po `exit` i po anulowaniu, ostatnio zarejestrowane jako pierwsze, każde jako osobny wpis kosza i w wykonaniu, które nie jest anulowane, więc `remove` pliku blokady wykonuje się także po Ctrl-C. `on_signal` przyjmuje `interrupt`, `terminate` albo `hangup` i wykonuje się tylko wtedy, gdy program zakończył ten sygnał; `on_exit` wykonuje się zawsze. Niepowodzenie programu jest wycofywane, zanim wykonają się sprzątania, a niepowodzenie sprzątania nie zastępuje błędu programu.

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

<a id="blocks-with-a-directory-and-an-environment"></a>

## Bloki z katalogiem i środowiskiem

`with cwd: "/srv/app" env: {"CI": "1"} { … }` uruchamia blok, którego programy i polecenia startują w `cwd` i otrzymują zmienne z `env`: opcje są przekazywane każdemu etapowi bloku, który przyjmuje parametr `cwd` lub `env` i go nie podaje. Etap, który podaje własne `env`, zachowuje swoje wpisy ponad wpisami bloku. Nic nie jest widoczne po bloku, a ścieżki względne innych parametrów są nadal liczone od parametru wywołania `base`.

```nurt
with cwd: "/srv/app" env: {"CI": "1"} {
    run ["npm", "ci"]
    run ["npm", "test"]
}
```

<a id="trace-of-the-execution"></a>

## Ślad wykonania

`nurt --trace <program>` (opcja wywołania `trace: true`) oraz blok `with trace: true { … }` zapisują ślad wykonania w składniku raportu `trace`; jest to odpowiednik `set -x` powłoki i `Set-PSDebug -Trace 1`. Wiersz składa się z `+`, jeszcze jednego `+` dla każdego obejmującego bloku, `L` i numeru wiersza instrukcji w programie oraz instrukcji tak, jak została zapisana; decyzja `when` (`when: branch 2`, `when: otherwise`) i każda iteracja pętli (`iteration 3`) mają własny wiersz, a `let` zapisuje wartość, którą nadał. Blok `with trace: false { … }` wyłącza ślad wewnątrz bloku. Ślad pokazuje, co się wykonało; błąd pozostaje w składniku `error`.

```nurt
each 1..2 as n {
    write "/srv/app/out.txt" "x" mode: overwrite
}
```

Przy `--trace` wynik tego programu kończy się wierszami `+ L1  each 1..2 as n {`, `+ L1  iteration 1`, `++ L2  write "/srv/app/out.txt" "x" mode: overwrite`, `+ L1  iteration 2` oraz wierszem drugiego zapisu.

<a id="running-text-as-a-program"></a>

## Uruchamianie tekstu jako programu

`eval "<program>"` uruchamia tekst jako program Nurt i zwraca jego rekordy, tak jak `eval` powłoki i `Invoke-Expression` dla tekstu polecenia; tekst przechodzi przez ten sam parser, binder, planer i wykonawcę co każdy program, więc ma te same kontrole i limity. `eval` uruchamia tylko program, który czyta: tekst zmieniający świat oraz tekst wywołujący `eval` jest odrzucany błędem `E_ARG`, a zmianę wykonuje się osobnym wywołaniem, z własnym wpisem w koszu. Tekst nie widzi nazw programu wokół siebie; wartość trafia do niego przez dołączenie jej znakiem `+`.

```nurt
eval "evaluate 6 * 7"
```

<a id="asking-the-user"></a>

## Pytanie do użytkownika

`ask "<pytanie>"` czyta jeden wiersz od użytkownika przy terminalu i zwraca go jako rekord `value`, tak jak `read -p` powłoki i `Read-Host`; `choices: ["a", "b"]` zmienia pytanie w menu, jak `select`, a `default: "x"` jest odpowiedzią pustego wiersza. Wywołanie bez terminala dla użytkownika (agent, skrypt uruchomiony z potoku) kończy się błędem `E_INTERACTIVE`, którego `fix` jest postacią działającą w takim wywołaniu: odpowiedź jest parametrem skryptu, zadeklarowanym przez `params` i podanym w wierszu poleceń.

```nurt
let name = ask "Name: "
```

<a id="importing-functions"></a>

## Import funkcji

`import "/srv/lib/deploy.nurt"` wczytuje funkcje pliku skryptu przed powiązaniem programu; `names: ["rotate"]` wczytuje tylko wskazane funkcje. Plik zawiera wyłącznie instrukcje `define` i `import`, więc jego wczytanie niczego nie uruchamia, a program, który jest wiązany, haszowany i zapisywany w koszu, zawiera kod, który się wykonuje. Ścieżka względna jest liczona od katalogu pliku importującego, a dla samego programu od parametru wywołania `base`. Cykl, plik zawierający inną instrukcję, plik, który nie jest zwykłym plikiem, plik innego konta oraz plik, który mogą zapisywać jego grupa lub inni, są odrzucane. Funkcja o dwukrotnie podanej nazwie kończy się `E_ARG`.

```nurt
import "/srv/lib/deploy.nurt"
rotate_logs("/var/log/app1", keep: 14)
```

<a id="script-parameters"></a>

## Parametry skryptu

Plik zaczyna się od `params { … }`; każdy wiersz to nazwa, typ i opcjonalna wartość domyślna. `nurt run cleanup.nurt dir: "/srv/app" days: 7 dry` przekazuje wartości, `nurt run cleanup.nurt --help` wypisuje deklarację, a silnik pobiera wartości z elementu `params` żądania. Host, który wywołuje narzędzie `nurt` (MCP) albo metodę `run`, podaje je w argumencie `params`, który należy do koperty, a nie do opcji wywołania: `{"program": "params { dir: path }\nlist @dir", "params": {"dir": "/srv/app"}}`. Brakująca wartość, nieznana nazwa (z najbliższą nazwą) lub wartość niewłaściwego typu są zgłaszane, zanim cokolwiek się uruchomi.

```nurt example
params {
    dir: path
    days: int = 30
    dry: bool = false
}
find @dir glob: "**/*.log" |> filter modified < ago(@days * 1d) |> remove preview: @dry
```

<a id="saved-programs"></a>

## Zapisane programy

Program, który jest pisany wielokrotnie, jest przechowywany pod nazwą przez `recipe save "name" program: "…"` i uruchamiany przez `recipe run "name"`. Receptura projektu jest przechowywana w pliku `.nurt.recipes.toml` projektu, przeznaczonym dla repozytorium, a receptura konta w `recipes.toml` w katalogu konfiguracji konta; projekt jest przeszukiwany najpierw. Receptura jest całym programem wywołania: jest korygowana, wiązana, planowana, zatwierdzana, zapisywana w koszu i ograniczana dokładnie tak jak program, który zawiera, a wynik ma przed sobą jeden wiersz nazywający recepturę. Receptura, która zaczyna się od `params { … }`, przyjmuje wartości z `with: {name: value}`; wartości są wiązane z zadeklarowanymi typami i nigdy nie są dołączane do tekstu programu. Receptura, która uruchamia samą siebie, bezpośrednio lub przez inne receptury, jest odrzucana. Polecenie jest opisane na swojej [stronie](../commands/recipe.md), a pliki w [specyfikacji](../../spec/recipes.md).

<a id="rules-of-every-construct"></a>

## Reguły każdej konstrukcji

Konstrukcja jest jednym wpisem kosza: jedno `undo` odwraca ją w całości. Działa na zasadzie wszystko albo nic: gdy część się nie powiedzie, dotychczas wprowadzone zmiany są wycofywane, a części, których nie można wycofać (uruchomienie programu, restart), są wymieniane przed zmianą i wskazywane w błędzie. `preview` oblicza wybraną gałąź, iteracje i każdy skutek bez zmiany. Krok jest planowany na plikach w stanie, w jakim zostawiłyby je kroki wcześniejsze, więc `write "/d/a" "x"`, a potem `copy "/d/a" "/d/b"` pokazuje oba pliki. Tego, co zostawi program, baza danych, archiwum lub repozytorium, nie wiadomo przed ich uruchomieniem: późniejszy krok, który nie znajduje potrzebnych mu danych, jest wtedy pokazywany jako zaplanowany, z uwagą `source_unavailable` i bieżącą przyczyną. Krok, który po krokach wcześniejszych nie może się powieść, na przykład kopia pliku, którego żaden z nich nie tworzy, jest błędem podglądu. Typy, nazwy i liczba argumentów są sprawdzane przed jakimkolwiek skutkiem, a konstrukcje są częścią drzewa składni: żaden tekst nie jest obliczany.

<a id="boolean-shorthand"></a>

## Skrót dla wartości logicznych

Parametr typu `bool` zapisany bez wartości ma wartość `true`: `remove "/tmp/x" preview`, `nurt run cleanup.nurt dry`. `false` zawsze zapisuje się jawnie (`preview: false`). Parametr, który nie jest `bool`, zapisany bez wartości daje `E_MISSING_PARAM` z oczekiwanym typem.

<a id="corrections"></a>

## Korekty

Nurt akceptuje nawyki z innych powłok i formy z drobnymi błędami. Korekta zmienia formę programu i nigdy jego znaczenie. Korekty dotykające celu zmiany są zgłaszane z uszeregowanymi kandydatami zamiast być stosowane. Nawyki bash i PowerShell oraz postać każdego z nich w Nurt wymieniają ściągawki dla [bash](../cheatsheets/nurt-for-bash-users.md) i [PowerShell](../cheatsheets/nurt-for-powershell-users.md).

Nawyk z innej powłoki z flagą, która nie ma odpowiednika w Nurt, nie jest błędem, gdy system ma ten program: program jest uruchamiany tak, jak zapisano, bez powłoki, a raport oznacza korektę `B61` i założenie `fallback: run` (program zewnętrzny, nieprzetłumaczony). Błąd pozostaje dla programu, którego nie zainstalowano.

Słowo bez cudzysłowu w miejscu, gdzie powinien stać tekst, jest odczytywane jako ten tekst w programie, który tylko czyta: `help run` jest wykonywane jako `help "run"`, a raport nazywa korektę. Program, który coś zmienia, nie jest wykonywany; odpowiedzią jest `E_AMBIGUOUS` ze skorygowanym programem. Klucz `correction.auto_accept` ustawiony na `case_only` wykonuje bez `accept` program, którego jedyny kandydat różni się od zapisanego programu wyłącznie wielkością liter nazw poleceń; wartością domyślną jest `none`.

Liczba zapisana bez jednostki tam, gdzie powinien stać `size` lub `duration`, jest błędem `E_TYPE` z programem zastępczym w `fix`: `sleep 5` daje `sleep 5s` (sekundy), a `size: 3000` daje `size: 3kb` (bajty). Wartość będąca całym wierszem (`5`, `"text"`, `10mb`, `true`) nie jest poleceniem; `fix` dopisuje przed nią `evaluate`.

<a id="errors"></a>

## Błędy

Błąd ma stały kod, taki jak `E_UNKNOWN_PARAM`, komunikat oraz, gdy są znane, etap, pozycję i program zastępczy. [Kody błędów](../../spec/errors.md) wymieniają kody.

Każda odmowa zawiera `fix`, czyli kompletny program do ponownego wysłania, albo listę `expected` przyjmowanych wartości, aby nie było potrzebne drugie wywołanie, by dowiedzieć się, jak kontynuować. Cel, który istnieje, otrzymuje program z `mode: overwrite`, a `expected` wymienia drugą przyjmowaną wartość (`append`); brakujący katalog nadrzędny otrzymuje `parents: true`; brakująca nazwa otrzymuje najbliższą nazwę z jej katalogu, z zamiennikiem nazwanym w `found` (`B.txt, nearest b.txt`), a brakująca nazwa bez bliskiego wpisu otrzymuje `expected` z wpisami jej katalogu; brakująca wartość wyliczenia otrzymuje wartość najbezpieczniejszą; opcja wywołania zapisana wewnątrz programu (`limit:`, `save_to:`) otrzymuje program bez niej; a pole, które ma tylko inna postać rekordów (`subject` w `git.show`), otrzymuje program z parametrem wybierającym tę postać (`hunks: false`). Ścieżki, które program zapisał względem bazy, pozostają w `fix` względne, a `fix` jednego potoku jest jednym wierszem. Tekst wyniku pokazuje `fix` dłuższy niż 300 znaków jako `accept: c1` z tekstem, który ten program zmienia, a parametr wywołania `accept` z tym odwołaniem go uruchamia, więc długiego programu nie wysyła się dwa razy; postać JSON zachowuje cały program.

Pozostałe odmowy stosują tę samą regułę: nieaktualny plik otrzymuje program z `if_match`, który plik ma teraz; `replace`, którego `expect` był błędny, otrzymuje program z znalezioną liczbą; operacja, która potrzebuje więcej uprawnień, otrzymuje `privilege: elevated`; katalog, który nie jest repozytorium, otrzymuje `run ["git", "init"] cwd: …` albo repozytorium nad nim lub pod nim; program, którego nie ma w ścieżce, otrzymuje najbliższy program; program z dwoma etapami zmieniającymi otrzymuje swoje pierwsze wywołanie, a `next_steps` zawiera wywołania, które po nim następują; nieznane zadanie otrzymuje `jobs`; operacja, której nie ma w koszu, otrzymuje `history`; podpis, którego nie można wykonać, otrzymuje program z `sign: false`; zakres zapisany w odwrotnej kolejności otrzymuje zakres we właściwej kolejności; a katalog podany zamiast pliku otrzymuje `list` tego katalogu. Wartość wyliczenia jest gołym słowem: tekst taki jak `"ours"` na jej miejscu to `E_TYPE`, którego `fix` zapisuje go jako `ours`, także wewnątrz mapy takiej jak `hunks: {"1": ours}`. Gdy żaden program nie jest pewny, odmowa wymienia `expected` i pozostawia wybór wywołującemu.

Program zmieniający, który pozostawia wartości domyślnej parametr decydujący o skutku, zgłasza to w tekście jako `defaulted mode=auto`.

<a id="choosing-a-construct"></a>

## Wybór konstrukcji

| Zadanie | Zapis | Kosz i niepowodzenie |
|---|---|---|
| jedna zmiana | potok z jednym etapem zmieniającym na końcu | jeden wpis |
| całe zadanie: odczyt, zapis, zmiana, uruchomienie testów | po jednym potoku w każdym wierszu programu | jeden wpis na wiersz; wiersz zakończony błędem, także `run` z kodem wyjścia innym niż 0 albo `test.run`, `project.check` lub `task` bez powodzenia, zatrzymuje następne; `\|> assert exit_code: ..` na jego końcu pozwala im się wykonać |
| kilka zmian, które stoją lub upadają razem | `steps { … }` | jeden wpis, wszystko albo nic |
| kilka zmian sprawdzanych jako całość | `steps { … verify … }` albo skrypt kończący się `verify` | jeden wpis; nieudane sprawdzenie lub nieudany krok wycofuje wszystko |
| zmiana zależna od znalezionego stanu | `when … otherwise …` | jeden wpis z wybraną gałęzią |
| ta sama zmiana dla wielu rekordów | `each … as name { … }` | jeden wpis; `atomic: false` zachowuje ukończone iteracje |
| oczekiwanie na stan lub powtarzanie do limitu | `repeat until:` lub `while`, z `limit` | jeden wpis; limit kończy się `E_LIMIT` w `repeat` |
| zmiana używana kilka razy w pliku | `define name(…) { … }` | część wpisu wywołującego |
| plik przyjmujący wartości | `params { … }`, następnie `nurt run file.nurt name: value` | sprawdzane przed jakimkolwiek skutkiem |

Pojedynczy potok z więcej niż jednym etapem zmieniającym daje `E_ONE_EFFECT`; korekta jako pierwszego kandydata proponuje te same potoki wewnątrz `steps`. Program z kilku wierszy nie potrzebuje bloku: każdy wiersz jest operacją z własnym wpisem kosza. Parametr wywołania `script: false` dopuszcza tylko jeden potok zmieniający.

<a id="where-the-other-features-are-described"></a>

## Gdzie opisano pozostałe funkcje

- `sql` zmienia bazę danych bez `write: true`, akceptuje `BEGIN`, `COMMIT`, `ROLLBACK`, `ATTACH`, `VACUUM` i `VACUUM INTO` oraz zapisuje w koszu każdy plik bazy danych, który zmienia: zobacz [polecenie](../commands/sql.md).
- `create` tworzy potoki nazwane (`type: fifo`) i węzły urządzeń (`type: device`): zobacz [przewodnik dla Linuksa i macOS](../guides/unix.md).
- Konta, grupy, zamontowania, parametry jądra, zapora sieciowa, sieć, zegar, zasilanie i dyski oraz praca z podwyższonymi uprawnieniami przez `privilege` i `as_user`: zobacz [przewodnik administracji](../guides/administration.md).
- Nawyki bash i PowerShell oraz ich postać w Nurt: zobacz przewodniki dla [bash](../guides/bash-migration.md) i [PowerShell](../guides/powershell-migration.md).

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
