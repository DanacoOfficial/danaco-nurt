<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           spec/grammar.md -->
<!-- Responsibility:   Grammar of program text in EBNF; the parser of the crate `nurt-syntax` is the reference. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-05 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

<a id="grammar"></a>

# Gramatyka

Gramatyka tekstu programu w EBNF. Wzorcem jest parser modułu `nurt-syntax`;
drzewo powierzchniowe każdej produkcji znajduje się w
[`syntax-tree.md`](syntax-tree.md). Notacja: `{ x }` oznacza zero lub więcej,
`[ x ]` oznacza element opcjonalny, `( a | b )` grupuje, słowo w cudzysłowie to
terminal, `NL` to koniec wiersza kończący instrukcję, a `IDENT` to `[a-z][a-z0-9_]*`.

<a id="1-program-and-statements"></a>

## 1. Program i instrukcje

```ebnf
program     = { NL } , statement , { NL , { NL } , statement } , { NL } ;
statement   = chain | single ;
single      = let | pipeline | when | each | repeat | while
            | "break" | "continue" | steps | define | params
            | try | on_exit | on_signal | return | exit | import | with ;
chain       = operand , ( "&&" | "||" ) , operand , { ( "&&" | "||" ) , operand } ;
operand     = pipeline | "break" | "continue" | return | exit ;
let         = "let" , IDENT , "=" , pipeline ;
pipeline    = head , { "|>" , stage } ;
head        = stage | call | ref ;
ref         = "@" , IDENT , { "." , IDENT } ;
```

Koniec wiersza wewnątrz nawiasów nie kończy instrukcji, a wiersz zaczynający się
od `|>` kontynuuje potok z poprzedniego wiersza. Wewnątrz nawiasów klamrowych
bloku każdy koniec wiersza kończy instrukcję.

<a id="2-conditions"></a>

## 2. Warunki

```ebnf
when        = "when" , condition , block ,
              { "otherwise" , "when" , condition , block } ,
              [ "otherwise" , block ] ;
condition   = expression | "exists" , operand ;
block       = "{" , { NL } , statement , { NL , { NL } , statement } , { NL } , "}" ;
```

`otherwise` może następować po klamrze zamykającej w tym samym wierszu lub po
końcach wierszy. Warunek jest wyrażeniem typu `bool`: porównania, `and`, `or`,
`not`, `exists <path>`, potok odczytu w nawiasach, `exit_code` oraz pola rekordu
instrukcji `let`.

<a id="3-loops"></a>

## 3. Pętle

```ebnf
each        = "each" , expression , "as" , IDENT , { option } , block ;
repeat      = "repeat" , { option } , block ;
while       = "while" , condition , { option } , block ;
option      = IDENT , [ ":" , expression ] ;
```

Opcje: `parallel`, `atomic` i `step` dla `each`; `until`, `every`, `limit` i
`atomic` dla `repeat`, gdzie `until` jest wymagana; `limit` i `atomic` dla
`while`. `limit` jest czasem trwania lub liczbą iteracji. Opcja zapisana bez
wartości ma wartość `true`.

Źródłem `each` jest lista albo zakres z obiema zapisanymi granicami
(`each 1..10 as n`). Zakres przebiega liczby całkowite od pierwszej do ostatniej
granicy włącznie, w krokach opcji `step`, czyli dodatniej liczby całkowitej o
wartości domyślnej 1; zakres, którego pierwsza granica jest większa od ostatniej,
nie przebiega niczego. Limit pętli `loop.max_iterations` obowiązuje dla zakresu
tak jak dla każdej pętli, a `step` dla źródła niebędącego zakresem jest
odrzucane.

<a id="4-several-changes-in-one-call"></a>

## 4. Kilka zmian w jednym wywołaniu

```ebnf
steps       = "steps" , block ;
```

Ostatnią instrukcją bloku `steps` albo skryptu może być samodzielne `verify`,
czyli potok z jednego etapu `verify` (`verify`, `verify (check)`,
`verify allow_incomplete: true`). Nie jest ono krokiem: jest sprawdzeniem
wszystkich poprzedzających je kroków. Powiązanie wyjmuje je z bloku i wiąże jako
etap `verify` konstrukcji `steps`; skrypt złożony z kilku instrukcji, który
kończy się takim `verify`, jest wiązany jako jeden blok `steps`, po
początkowych instrukcjach `params` i `define`. Nie dodaje się żadnej produkcji:
ta postać jest istniejącym potokiem z jednego etapu. `verify` tego rodzaju w
bloku wewnątrz innej konstrukcji oraz blok zawierający wyłącznie `verify` kończą
się błędem `E_ARG`.

<a id="4a-chains-error-handling-cleanup-and-blocks-with-a-context"></a>

## 4a. Łańcuchy, obsługa błędów, sprzątanie i bloki z kontekstem

```ebnf
try         = "try" , block , [ "on_error" , [ "as" , IDENT ] , block ] ,
              [ "finally" , block ] ;
on_exit     = "on_exit" , block ;
on_signal   = "on_signal" , IDENT , block ;
return      = "return" , [ expression ] ;
exit        = "exit" , [ expression ] ;
import      = "import" , TEXT , [ "names" , ":" , list ] ;
with        = "with" , { option } , block ;
```

`&&` i `||` łączą potoki, wywołania, `break`, `continue`, `return` i `exit` w
jednej instrukcji; mają ten sam priorytet i są łączne lewostronnie, koniec wiersza
po łączniku kontynuuje instrukcję, a łącznik nigdy nie łączy konstrukcji z
blokiem (konstrukcję zapisuje się w osobnym wierszu). `on_error` i `finally`
mogą następować po klamrze zamykającej w tym samym wierszu lub po końcach
wierszy, tak jak `otherwise`; `try` ma co najmniej jedno z nich. `return` i
`exit` nie mają wartości, gdy po nich kończy się wiersz, blok, `&&` albo `||`.
Słowa `try`, `on_exit`, `on_signal`, `return`, `exit`, `import` i `with` są
zarezerwowane tylko na początku instrukcji. `with` przyjmuje opcje `cwd`, `env` i
`trace` (co najmniej jedną); sygnały `on_signal` to `interrupt`, `terminate` i `hangup`. Znaczenie
jest opisane w [`syntax-tree.md`](syntax-tree.md), sekcja 3.

<a id="5-functions"></a>

## 5. Funkcje

```ebnf
define      = "define" , IDENT , "(" , [ param , { "," , param } ] , ")" ,
              [ ":" , type ] , block ;
param       = IDENT , ":" , type , [ "=" , expression ] ;
type        = IDENT , [ "<" , type , ">" | "(" , IDENT , { "," , IDENT } , ")" ] ;
call        = IDENT , "(" , [ call_arg , { "," , call_arg } ] , ")" ;
call_arg    = [ IDENT , ":" ] , expression ;
```

Wywołanie jest zapisywane z nawiasami okrągłymi i przecinkami we wszystkich
trzech wariantach składni, dla nazwy zdefiniowanej wcześniej za pomocą `define`.
Wywołanie jest operandem wyrażenia wszędzie tam, gdzie stoi wyrażenie: w
warunku, w wartości `return` i w argumencie etapu (`evaluate fact(5) + 1`,
`write "/srv/out.txt" label(3)`). Wywołanie w argumencie etapu jest wykonywane
raz, przed rozpoczęciem etapu, a jego wartość jest wartością argumentu;
argumenty wywołania są obliczane w tym samym czasie, więc nie czytają pól
rekordów, które przetwarza etap.

Argumenty wywołania w wyrażeniu mogą być nazwane, `scale(@n, factor: 2)`, tak
jak argumenty wywołania zapisanego jako instrukcja. Argument pozycyjny nie
stoi po nazwanym (`E_SYNTAX`, problem `positional_after_named`). Binder
przekazuje każdy argument nazwany parametrowi o tej nazwie, a pominięty
parametr przyjmuje wartość domyślną; nazwa, której nie ma żaden parametr, jest
błędem `E_UNKNOWN_PARAM`, parametr podany dwa razy, pozycyjnie i z nazwy albo
dwa razy z nazwy, jest błędem `E_PARAM_CONFLICT`, a parametr bez argumentu i bez
wartości domyślnej jest błędem `E_MISSING_PARAM`. Funkcje wbudowane wyrażeń
(`lower`, `ago`, `contains`, …) przyjmują argumenty pozycyjnie, więc argument
nazwany w ich wywołaniu jest błędem `E_UNKNOWN_PARAM`. W wariancie B wywołanie z
argumentami nazwanymi, które jest całą wartością argumentu etapu, czyta się jako
potok podrzędny; zapisuje się je wewnątrz operacji albo w wariancie A.

`define` może stać w ciele funkcji, na poziomie jej instrukcji. Funkcja, którą
definiuje, jest domknięciem: jej ciało widzi nazwy funkcji otaczającej, jej
parametry i nazwy jej `let`, z wartościami, które miały, gdy `define` się
wykonało. Funkcje nie są wartościami. Funkcję wywołuje się po nazwie albo przez
tekst z jej nazwą, funkcją wyrażeń `call(name, argument, …)`, która pozwala
uczynić funkcję parametrem innej:
`define apply(f: text, x: int): int { return call(@f, @x) }`. Pierwszym
argumentem `call` jest nazwa; nazwa, której nie ma żadna funkcja, jest błędem
`E_UNKNOWN_NAME`. Funkcja zdefiniowana w funkcji jest widoczna dla reszty
programu po wykonaniu funkcji otaczającej i ma jeden zestaw wartości, z
ostatniego uruchomienia funkcji otaczającej.

<a id="6-script-parameters"></a>

## 6. Parametry skryptu

```ebnf
params      = "params" , "{" , { NL } , param , { param_sep , param } , { NL } , "}" ;
param_sep   = { NL } | "," , { NL } ;
```

`params` jest pierwszą instrukcją pliku. Parametry stoją po jednym w wierszu
albo w jednym wierszu, rozdzielone spacjami lub przecinkami:
`params { dir: path  days: int = 30 }`.

<a id="6a-facts-of-the-session"></a>

## 6a. Fakty sesji

```ebnf
session_ref = "@" , ( "last" | "changed" | "failed" ) , { "." , IDENT } ;   (* a `ref` *)
```

Trzy nazwy są znane każdemu programowi bez `let`; są to fakty sesji wywołania,
podane jako listy rekordów:

| Nazwa | Rekordy |
|---|---|
| `@last` | rekordy ostatniego wywołania sesji, które zwróciło rekordy, najwyżej 200 |
| `@changed` | pliki zmienione w sesji, po jednym rekordzie `path`, `action`, `call` na plik, plik zmieniony najpóźniej na końcu, najwyżej 500 |
| `@failed` | wywołania zakończone błędem, po jednym rekordzie `call`, `program`, `code`, `message`, najpóźniejsze pierwsze, najwyżej 20 |

Wywołanie bez sesji albo silnik bez katalogu stanu ma listy puste. `let` albo
parametr skryptu o tej samej nazwie ma pierwszeństwo, a ciało funkcji nie widzi
tych nazw (tak jak żadnej nazwy wywołującego). Fakty leżą w katalogu stanu, po
jednym pliku na sesję (`<stan>/context/<skrót>.json`, skrót to SHA-256
identyfikatora sesji), więc przetrwają między wywołaniami i między procesami;
utracony albo uszkodzony plik daje puste fakty i nigdy nie jest błędem
wywołania.

<a id="7-stages-and-expressions"></a>

## 7. Etapy i wyrażenia

```ebnf
stage       = command , { argument }                        (* variant A *)
            | command , "(" , [ argument , { "," , argument } ] , ")"   (* variant B *)
            | command , { IDENT , "=" , expression } ;      (* variant C *)
command     = IDENT , { "." , IDENT } ;
argument    = [ IDENT , ":" ] , expression ;
expression  = or ;
or          = and , { "or" , and } ;
and         = not , { "and" , not } ;
not         = [ "not" ] , comparison ;
comparison  = sum , [ ( "==" | "!=" | "<" | "<=" | ">" | ">=" | "~" | "!~" | "in" ) , sum ] ;
sum         = product , { ( "+" | "-" ) , product } ;
product     = power , { ( "*" | "/" | "%" ) , power } ;
power       = unary , [ "**" , power ] ;
unary       = [ "-" ] , postfix ;
postfix     = operand , { "." , ( IDENT | TEXT ) } ;
operand     = literal | ref | IDENT | call | "(" , ( expression | pipeline ) , ")" | list | map ;
```

Pole, którego nazwa nie jest `IDENT` (zawiera myślnik albo wielką literę), zapisuje
się jako tekst po kropce: `headers."content-type"`. Przed tekstem nie ma spacji,
a tekst jest nazwą pola. W wyrażeniu `a-b` pozostaje odejmowaniem pól `a` i `b`.
W miejscu typu `field` (pola `select` i `sort`, `by` w `group`) wyrazy połączone
myślnikami bez spacji wokół nich są nazwą jednego pola: `select headers.content-type`
odczytuje pole `content-type` z `headers`, a wydrukowany program zachowuje nazwę
w zapisanej postaci. `a - b` ze spacjami także tam pozostaje odejmowaniem.

Potok w nawiasach jest wartością: w warunku lub źródle jest wykonywany i daje
jedyne pole jedynego rekordu, jedyny rekord albo listę rekordów. Potok postaci
`((a …) |> b)` jest potokiem `a … |> b`.

<a id="8-values-and-assignment"></a>

## 8. Wartości i przypisanie

```ebnf
let         = "let" , IDENT , "=" , ( pipeline | value_expression ) ;
statement   = … | assignment ;
assignment  = IDENT , ( "+=" | "-=" | "*=" | "/=" ) , expression ;
value_expression = literal | "-" , postfix | "not" , comparison
                 | "(" , expression , ")" | list | map
                 | ref , binary_operator , expression ;
```

Prawa strona `let` jest wyrażeniem, gdy zaczyna się od literału, `-`, `not`, `(`,
`[`, `{` lub `..` albo od odwołania, po którym następuje operator dwuargumentowy.
Każda inna prawa strona jest potokiem, więc `let b = @a`, `let b = @a |> count`
i `let n = f(1)` zachowują dotychczasowe znaczenie. Drzewo powierzchniowe nie ma
węzła dla postaci wyrażenia: `let i = @i + 1` jest instrukcją `let` potoku
`evaluate @i + 1`, a drukarka zapisuje tę długą postać.

`name op= expression` jest instrukcją `let` o tej samej nazwie, której wartością
jest `@name op expression`: `i += 1` oznacza `let i = evaluate @i + 1`. Operator
i znak równości zapisuje się razem; instrukcja jest przypisaniem złożonym tylko
wtedy, gdy po identyfikatorze na początku instrukcji następuje jeden z czterech
operatorów i `=` bez odstępu między nimi.

Nazwa powiązana przed blokiem i powiązana ponownie wewnątrz niego zachowuje
nową wartość po bloku, więc licznik lub suma działają w `while`, `each` i
`repeat`. Nazwa powiązana po raz pierwszy wewnątrz bloku znika po nim.

`%` i `**` wiążą tak, jak zapisano w sekcji 7: `%` razem z `*` i `/`, `**` silniej
i prawostronnie łącznie, jednoargumentowy `-` silniej niż `**`. Nie mają węzła w
drzewie: `a % b` jest wywołaniem `mod(a, b)`, a `a ** b` wywołaniem `pow(a, b)`.
`name %= expression` i `name **= expression` są przypisaniami takimi jak cztery z
produkcji `assignment`.

<a id="9-values-in-text"></a>

## 9. Wartości w tekście

```ebnf
text        = '"' , { character | place | "{{@" } , '"' ;
place       = "{@" , IDENT , { "." , IDENT } , "}" ;
```

Miejsce wstawia wartość odwołania do tekstu w cudzysłowach. Parser czyta tekst
`"a{@x}b"` jako wywołanie `format("a{}b", @x)`, więc drzewo nie ma węzła dla
miejsca; pozostałe `{` i każde `}` tekstu są w szablonie podwojone. Miejsce
otwiera wyłącznie `{@`: `{` z innym znakiem po nim jest sobą samym, a `{{@` to dwa
znaki `{@`. `{@`, po którym nie następuje nazwa, opcjonalne pola i `}`, jest
błędem `E_SYNTAX`. Tekst surowy nie zawiera miejsc. Drukarka zapisuje wywołanie
`format` i zapisuje `{@` w tekście jako `{{@`.

<a id="9a-bytes-literal"></a>

### 9a. Literał bajtów

```ebnf
bytes       = "b" , '"' , { ascii-character | byte-escape } , '"' ;
byte-escape = "\\" , ( "\\" | '"' | "n" | "r" | "t" | "0" | "x" , HEX , HEX ) ;
```

Literał bajtów jest wartością typu `bytes`: `b"MZ\x90\x00"` to cztery bajty
`4D 5A 90 00`. Litera `b` otwiera literał tylko wtedy, gdy cudzysłów następuje
tuż po niej, a żadne słowo nie poprzedza jej bez odstępu (`ab"x"` nie jest
literałem). Znaki między cudzysłowami to drukowalne znaki ASCII albo jedna z
powyższych sekwencji; każda sekwencja to jeden bajt, a `\xNN` przyjmuje dwie cyfry
szesnastkowe. Znak spoza ASCII jest błędem `E_SYNTAX` z problemem
`non_ascii_in_bytes` i `fix`, który zapisuje jego bajty UTF-8 jako `\xNN`;
nieznana sekwencja jest błędem `E_SYNTAX` z problemem `unknown_escape`. Literał
bajtów nie zawiera miejsc. Parametr `data` polecenia `write` przyjmuje literał
bajtów; tekst podany w jego miejscu to `E_TYPE`, a jego `fix` to ten sam tekst
zapisany jako `b"…"`. Drukarka zapisuje jako sekwencję każdy bajt spoza
drukowalnego ASCII, cudzysłów i ukośnik odwrotny.

<a id="10-program-lines"></a>

## 10. Wiersze programów

```ebnf
program-line = [ "^" ] , NAME , { word } , { IDENT , ":" , expression } ;
NAME         = ( letter | digit ) , { letter | digit | "." | "_" | "+" | "-" } ;
```

Etap, którego nazwa nie jest poleceniem, jest wierszem programu, gdy `NAME` jest
programem systemu: plikiem znalezionym we wpisach `PATH` (w systemie Windows także
z rozszerzeniami z `PATHEXT`), który można uruchomić. Wiersz jest wywołaniem
`run ["NAME", word, …]`; argumenty nazwane po słowach są argumentami `run`. Słowa
zachowują cytowanie powłok POSIX (`"…"`, `'…'` i znak ucieczki `\`) i nic poza
tym się z nimi nie dzieje: słowo nigdy nie jest dzielone, rozwijane ani
dopasowywane do nazw plików. Niecytowane `*`, `?` lub `[…]` to
`E_UNCORRECTABLE`: słowo należy ująć w cudzysłów, aby przekazać je bez zmian, albo
wybrać pliki poleceniem `find`. Nazwa, po której następuje `(`, jest wywołaniem,
a nie wierszem programu.

Przedrostek `^` wymusza program: `^find /a -name x` to
`run ["find", "/a", "-name", "x"]` niezależnie od tego, czy Nurt ma polecenie o tej
nazwie. Kolejność pierwszeństwa, od pierwszej reguły, która ma zastosowanie:

1. przedrostek `^` (program);
2. polecenie katalogu, jego warianty pisowni i synonimy (polecenie);
3. słowo nawyku innej powłoki, który korektor tłumaczy (tłumaczenie);
4. program znaleziony w `PATH` (wiersz programu);
5. w pozostałych przypadkach korekta nazwy albo `E_UNKNOWN_COMMAND`.

Słowa języka instrukcji (`let`, `when`, `each`, `repeat`, `while`, `steps`,
`define`, `params`, `exists`, `as`, `and`, `or`, `not`, `in`) nigdy nie są nazwami
programów.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->

<a id="programs-written-as-text"></a>

## 10. Programy zapisane jako tekst

Parametr `line` polecenia `run` jest tekstem, który Nurt czyta jako programy, potoki i przekierowania, bez powłoki. Jego gramatyka, na znakach tekstu:

```text
line        = ws , program , { ws , "|" , ws , program } , { ws , redirect } , ws ;
program     = word , { ws , word } ;
redirect    = ( ">" | ">>" | "2>" | "<" ) , ws , word | "2>&1" ;
word        = piece , { piece } ;
piece       = char | "'" , { any - "'" } , "'"
            | '"' , { any - '"' - "\" - "$" - "`" | "\" , ( '"' | "\" ) } , '"'
            | "\" , any ;
char        = any - ws - "|" - ">" - "<" - "$" - "`" - ";" - "&" - "(" - ")"
              - "*" - "?" - "[" - "]" - "{" - "}" - "~" ;
```

`#` na początku słowa również nie jest `char`. Przekierowania opisują cały potok: `>`, `>>` i `2>` to `stdout`, `stderr` i `mode`, `2>&1` to `merge_stderr`, a `<` to `stdin_file` pierwszego programu; przekierowanie wejścia po `|` jest błędem. Wiersz jest tekstem parametru, a nie składnią języka: drzewo powierzchniowe zawiera `run` z argumentem `line: "…"`, a wykonawca zamienia go na `command` i przekierowania przed zaplanowaniem programu. Wiersz jest najkrótszą formą potoku programów; zmierzone rozmiary są w `docs/commands/run.md`.

<a id="11-sentences-in-natural-language"></a>

## 11. Zdania w języku naturalnym

Tekst, który się nie kompiluje i ma postać zdania po polsku lub po angielsku,
czytają reguły intencji silnika. Żaden model języka w tym nie uczestniczy:
reguły i słownik intencji (rdzenie słów obu języków, sprowadzone do małych liter
bez polskich znaków diakrytycznych) dają ten sam program dla tego samego zdania
w każdym systemie.

Tekst jest zdaniem, gdy ma co najmniej dwa słowa, żadnego ze znaków programu
(`|>`, `{`, `}`, `=`, `[`, `]`, `(`, `)`, `@`, `$`, słowa zakończonego `:`,
`#` ani cudzysłowu na początku), a jego kompilacja kończy się błędem składni,
leksykalnym, nazwy albo formy. Reguły czytają, co zdanie mówi, a nie kolejność
jego słów:

| Zdanie nazywa | Program |
|---|---|
| największe, najmniejsze, najnowsze lub najstarsze pliki, z liczbą | `find "P" type: file \|> sort size order: desc \|> first N` (`sort modified` dla najnowszych i najstarszych; `N` to 10 bez liczby) |
| ile plików lub katalogów | `find "P" type: file \|> count` |
| pliki większe niż rozmiar, pliki zmienione w ciągu liczby dni lub godzin | `filter size > 1mb`, `filter modified > ago(7d)` po `find` |
| wiersze kodu, w każdym katalogu lub w sumie, danego języka | `search /^/ "P" glob: "**/*.rs" \|> summarize by: directory`, `… \|> count` |
| zbuduj, lint, przetestuj lub sprawdź, w zdaniu | `project.check steps: [build, test]` (`project.check` bez `steps` dla sprawdzenia; ścieżka po słowie miejsca to projekt) |
| ile plików zmieniono, ile wywołań się nie udało | `@changed \|> count`, `@failed \|> count` |
| co się zmieniło, co się nie udało, podsumowanie sesji | `@changed \|> sort path`, `@failed \|> first 20`, `context` |

`P` to tekst po słowie miejsca (`w`, `in`) albo pierwsza ścieżka zdania, a bez
nich `.`. Nazwa języka (`rust`, `python`, `typescript`, `javascript`, `go`,
`java`) lub pliku (`main.rs`) jest wzorcem glob plików.

Zdanie z jednym programem, który się kompiluje, wykonuje się jako ten program,
a `ran` raportu jest tym programem. Zdanie z kilkoma programami, które się
kompilują (wiersze kodu bez języka mają po jednym dla `rs`, `py`, `ts` i `go`),
jest błędem, którego `candidates` to te programy, każdy ze zdaniem mówiącym, co
robi; `accept` wykonuje wybrany. Zdanie, którego żadna reguła nie rozumie,
zachowuje błąd swojej analizy.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
