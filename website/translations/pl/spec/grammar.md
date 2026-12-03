<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           spec/grammar.md -->
<!-- Responsibility:   Documents Grammar. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.6, 2026-12-03 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Gramatyka {#grammar}

Gramatyka tekstu programu w EBNF. Wzorcem jest parser skrzynki `nurt-syntax`;
drzewo powierzchniowe każdej produkcji znajduje się w
[`syntax-tree.md`](syntax-tree.md). Notacja: `{ x }` oznacza zero lub więcej,
`[ x ]` oznacza element opcjonalny, `( a | b )` grupuje, słowo w cudzysłowie to
terminal, `NL` to koniec wiersza kończący instrukcję, a `IDENT` to `[a-z][a-z0-9_]*`.

## 1. Program i instrukcje {#1-program-and-statements}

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

## 2. Warunki {#2-conditions}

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

## 3. Pętle {#3-loops}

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

## 4. Kilka zmian w jednym wywołaniu {#4-several-changes-in-one-call}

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

## 4a. Łańcuchy, obsługa błędów, sprzątanie i bloki z kontekstem {#4a-chains-error-handling-cleanup-and-blocks-with-a-context}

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

## 5. Funkcje {#5-functions}

```ebnf
define      = "define" , IDENT , "(" , [ param , { "," , param } ] , ")" ,
              [ ":" , type ] , block ;
param       = IDENT , ":" , type , [ "=" , expression ] ;
type        = IDENT , [ "<" , type , ">" | "(" , IDENT , { "," , IDENT } , ")" ] ;
call        = IDENT , "(" , [ argument , { "," , argument } ] , ")" ;
```

Wywołanie jest zapisywane z nawiasami okrągłymi i przecinkami we wszystkich
trzech wariantach składni, dla nazwy zdefiniowanej wcześniej za pomocą `define`.
Wywołanie jest operandem wyrażenia wszędzie tam, gdzie stoi wyrażenie: w
warunku, w wartości `return` i w argumencie etapu (`evaluate fact(5) + 1`,
`write "/srv/out.txt" label(3)`). Wywołanie w argumencie etapu jest wykonywane
raz, przed rozpoczęciem etapu, a jego wartość jest wartością argumentu;
argumenty wywołania są obliczane w tym samym czasie, więc nie czytają pól
rekordów, które przetwarza etap.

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

## 6. Parametry skryptu {#6-script-parameters}

```ebnf
params      = "params" , "{" , { NL } , param , { NL , { NL } , param } , { NL } , "}" ;
```

`params` jest pierwszą instrukcją pliku.

## 7. Etapy i wyrażenia {#7-stages-and-expressions}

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
product     = unary , { ( "*" | "/" ) , unary } ;
unary       = [ "-" ] , postfix ;
postfix     = operand , { "." , IDENT } ;
operand     = literal | ref | IDENT | call | "(" , ( expression | pipeline ) , ")" | list | map ;
```

Potok w nawiasach jest wartością: w warunku lub źródle jest wykonywany i daje
jedyne pole jedynego rekordu, jedyny rekord albo listę rekordów. Potok postaci
`((a …) |> b)` jest potokiem `a … |> b`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
