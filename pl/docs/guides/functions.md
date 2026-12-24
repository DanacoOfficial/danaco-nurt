---
name: functions
description: Definiowanie i wywoływanie funkcji programu przez define, wyniki, return, rekurencja, wywołania w wyrażeniach i w argumentach etapów, domknięcia oraz wywołanie funkcji po nazwie.
commands: [evaluate, eval]
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/guides/functions.md -->
<!-- Responsibility:   Documents functions.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

<a id="functions"></a>

# funkcje

<a id="define-and-call"></a>

## Definiowanie i wywoływanie

`define name(parameter: type = default, …) { … }` definiuje funkcję, a `name(value, parameter: value)` ją wywołuje. Funkcję definiuje się przed jej pierwszym wywołaniem. Ciało widzi swoje parametry (`@dir`) i własne nazwy `let`, a nic z wywołującego. Parametr bez wartości domyślnej trzeba podać; błąd `E_MISSING_PARAM` wymienia sygnaturę. Nazwa, która jest poleceniem katalogu, nie może być funkcją (`E_ARG`), a funkcję definiuje się raz.

```text
define rotate_logs(dir: path, keep: int = 7) {
    find @dir glob: "*.log.*" |> sort modified order: desc |> skip @keep |> remove
}
rotate_logs("/var/log/app1")
rotate_logs("/var/log/app2", keep: 14)
```

<a id="results-and-types"></a>

## Wyniki i typy

Wartość ostatniej instrukcji ciała jest wynikiem albo wartością `return`, które natychmiast kończy funkcję. Typ po parametrach, `define fact(n: int): int { … }`, sprawia, że silnik sprawdza wynik, gdy funkcja się kończy (`E_TYPE`); bez niego wynikiem jest to, co dała ostatnia instrukcja, dla potoku lista rekordów. Funkcję, która zmienia świat, wywołuje się jako instrukcję; jest jednym wpisem w koszu i w wyrażeniu jest odrzucana.

<a id="calls-in-expressions"></a>

## Wywołania w wyrażeniach

Wywołanie jest operandem wyrażenia: w warunku (`when fact(5) == 120 { … }`), w wartości `return` (`return @n * fact(@n - 1)`) i w argumencie etapu (`evaluate fact(5) + 1`, `write "/srv/out.txt" label(3)`). Wywołanie w argumencie jest wykonywane raz, przed etapem, a jego argumenty nie czytają pól rekordów etapu.

Argumenty wywołania w wyrażeniu mogą być nazwane, jak w wywołaniu zapisanym jako instrukcja: `when scale(3, n: 2) == 6 { … }`, `return f(@x, m: 5)`. Argumenty nazwane stoją na końcu. Każdy trafia do parametru o swojej nazwie, w dowolnej kolejności, a pominięty parametr przyjmuje wartość domyślną. Nazwa, której nie ma żaden parametr, jest błędem `E_UNKNOWN_PARAM`, parametr podany dwa razy (pozycyjnie i z nazwy albo dwa razy z nazwy) jest błędem `E_PARAM_CONFLICT`, parametr bez argumentu i bez wartości domyślnej jest błędem `E_MISSING_PARAM`, a argument pozycyjny po nazwanym jest błędem `E_SYNTAX`. Funkcje wbudowane wyrażeń (`lower`, `ago`, `contains`, `len`, …) przyjmują argumenty pozycyjnie; argument nazwany w ich wywołaniu jest błędem `E_UNKNOWN_PARAM`. W wariancie składni B wywołanie z argumentami nazwanymi, które jest całą wartością argumentu etapu, czyta się jako potok podrzędny, więc zapisuje się je wewnątrz operacji albo w wariancie A.

<a id="recursion-and-limits"></a>

## Rekurencja i limity

Funkcja może wywoływać samą siebie. Głębokość kończy się błędem `E_LIMIT` przy kluczu konfiguracji `function.max_depth` (64), a błąd wskazuje funkcję.

<a id="closures-and-the-call-of-a-function-by-name"></a>

## Domknięcia i wywołanie funkcji po nazwie

`define` w ciele funkcji jest domknięciem: jego ciało widzi także parametry i nazwy `let` funkcji otaczającej, z wartościami, które miały, gdy `define` się wykonało. Funkcje nie są wartościami. `call("name", argument, …)` wywołuje funkcję, którą nazywa tekst, więc funkcja może być parametrem innej:

```text
define double(x: int): int {
    return @x * 2
}
define apply(f: text, x: int): int {
    return call(@f, @x)
}
when apply("double", 21) == 42 {
    write "/srv/out.txt" "42" mode: overwrite
}
```

`call` odrzuca funkcję, która zmienia świat, a nazwa, której nie ma żadna funkcja, jest błędem `E_UNKNOWN_NAME`.

<a id="files-of-functions"></a>

## Pliki funkcji

`import "/srv/lib/deploy.nurt"` wczytuje funkcje pliku przed powiązaniem programu. Plik zawiera wyłącznie instrukcje `define` i `import`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
