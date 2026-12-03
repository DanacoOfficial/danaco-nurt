---
name: functions
description: Definiowanie i wywoływanie funkcji programu przez define, wyniki, return, rekurencja, wywołania w wyrażeniach i w argumentach etapów, domknięcia oraz wywołanie funkcji po nazwie.
commands: [evaluate, eval]
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->

# funkcje {#functions}

## Definiowanie i wywoływanie {#define-and-call}

`define name(parameter: type = default, …) { … }` definiuje funkcję, a `name(value, parameter: value)` ją wywołuje. Funkcję definiuje się przed jej pierwszym wywołaniem. Ciało widzi swoje parametry (`@dir`) i własne nazwy `let`, a nic z wywołującego. Parametr bez wartości domyślnej trzeba podać; błąd `E_MISSING_PARAM` wymienia sygnaturę. Nazwa, która jest poleceniem katalogu, nie może być funkcją (`E_ARG`), a funkcję definiuje się raz.

```text
define rotate_logs(dir: path, keep: int = 7) {
    find @dir glob: "*.log.*" |> sort modified order: desc |> skip @keep |> remove
}
rotate_logs("/var/log/app1")
rotate_logs("/var/log/app2", keep: 14)
```

## Wyniki i typy {#results-and-types}

Wartość ostatniej instrukcji ciała jest wynikiem albo wartością `return`, które natychmiast kończy funkcję. Typ po parametrach, `define fact(n: int): int { … }`, sprawia, że silnik sprawdza wynik, gdy funkcja się kończy (`E_TYPE`); bez niego wynikiem jest to, co dała ostatnia instrukcja, dla potoku lista rekordów. Funkcję, która zmienia świat, wywołuje się jako instrukcję; jest jednym wpisem w dzienniku i w wyrażeniu jest odrzucana.

## Wywołania w wyrażeniach {#calls-in-expressions}

Wywołanie jest operandem wyrażenia: w warunku (`when fact(5) == 120 { … }`), w wartości `return` (`return @n * fact(@n - 1)`) i w argumencie etapu (`evaluate fact(5) + 1`, `write "/srv/out.txt" label(3)`). Wywołanie w argumencie jest wykonywane raz, przed etapem, a jego argumenty nie czytają pól rekordów etapu.

## Rekurencja i limity {#recursion-and-limits}

Funkcja może wywoływać samą siebie. Głębokość kończy się błędem `E_LIMIT` przy kluczu konfiguracji `function.max_depth` (64), a błąd wskazuje funkcję.

## Domknięcia i wywołanie funkcji po nazwie {#closures-and-the-call-of-a-function-by-name}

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

## Pliki funkcji {#files-of-functions}

`import "/srv/lib/deploy.nurt"` wczytuje funkcje pliku przed powiązaniem programu. Plik zawiera wyłącznie instrukcje `define` i `import`.
