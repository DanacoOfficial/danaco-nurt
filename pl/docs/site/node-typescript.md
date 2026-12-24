---
title: TypeScript w hoście Node
order: 13
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/site/node-typescript.md -->
<!-- Responsibility:   Documents TypeScript in the Node host. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-04 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->
# TypeScript w hoście Node

Host Node programu Danaco Nurt (`node`, `npx` i `npm` obsługiwane przez `nurt`) uruchamia pliki TypeScript tak jak Node.js 26: usuwa składnię typów i uruchamia pozostały kod JavaScript. Żaden typ nie jest sprawdzany, plik `tsconfig.json` nie jest czytany i nie powstaje mapa źródeł.

<a id="running"></a>

## Uruchamianie TypeScript

```sh
node program.ts
node program.mts
node program.cts
node -e "const answer: number = 42; console.log(answer)"
```

Usuwanie typów jest domyślnie włączone i nie wypisuje ostrzeżenia. Nurt zastępuje każdy usunięty typ spacjami i zachowuje znaki końca wiersza, więc każdy pozostały token zostaje w swoim wierszu i w swojej kolumnie. Numery wierszy i kolumn w śladach stosu zgadzają się z plikiem TypeScript bez mapy źródeł.

<a id="module-system"></a>

## System modułów

| Rozszerzenie | System modułów |
|---|---|
| `.ts` | ustalany jak dla `.js`: według pola `type` najbliższego pliku `package.json`; bez tego pola host najpierw usuwa typy, a potem wykrywa w wyniku składnię modułu ES albo CommonJS |
| `.mts` | zawsze moduł ES, jak `.mjs` |
| `.cts` | zawsze CommonJS, jak `.cjs` |
| `.tsx` | nie jest obsługiwane jako TypeScript |

Rozszerzenie pliku zapisuje się w `import`, `import()` i `require()`: `import './module.ts'`, `require('./module.ts')`. Nurt nie zamienia jednego systemu modułów na drugi.

<a id="supported-syntax"></a>

## Składnia, która jest usuwana

Adnotacje typów, deklaracje `interface` i `type`, `declare`, typy ogólne (`function f<T>(value: T)`, `f<number>(1)`, `class Box<T>`), wyrażenia `as`, `as const`, `satisfies` i asercja niepustości (`value!`), znaczniki opcjonalności (`name?: string`), modyfikatory dostępu (`private`, `public`, `protected`), `readonly`, `override`, `abstract`, `implements`, `import type`, `export type`, modyfikatory `type` w listach importu i eksportu oraz deklaracje `namespace`, które zawierają wyłącznie typy.

Typ zaimportowany bez słowa kluczowego `type` jest importem wartości. Należy zapisać `import type { Shape } from './shape.ts'` albo `import { draw, type Shape } from './shape.ts'`.

<a id="unsupported-syntax"></a>

## Składnia wymagająca generowania kodu

Tych form nie da się usunąć bez generowania kodu. Kończą się błędem `ERR_UNSUPPORTED_TYPESCRIPT_SYNTAX`; komunikat nazywa formę:

| Składnia | Komunikat |
|---|---|
| `enum` | `TypeScript enum is not supported in strip-only mode` |
| `namespace` z kodem wykonywalnym | `TypeScript namespace declaration is not supported in strip-only mode` |
| właściwość parametru (`constructor(private value: T)`) | `TypeScript parameter property is not supported in strip-only mode` |
| alias importu (`import a = b.c`) | `TypeScript import equals declaration is not supported in strip-only mode` |
| `export = value` | `TypeScript export assignment is not supported in strip-only mode` |
| asercja w nawiasach ostrych (`<T>value`) | ``The angle-bracket syntax for type assertions, `<T>expr`, is not supported in type strip mode. Instead, use the 'as' syntax: `expr as T`.`` |
| słowo kluczowe `module` dla przestrzeni nazw | `` `module` keyword is not supported. Use `namespace` instead. `` |

Dekoratory są analizowane i zostają w wyniku; silnik odrzuca je podczas działania programu. Błąd składni kończy się kodem `ERR_INVALID_TYPESCRIPT_SYNTAX`. Oba błędy są obiektami `SyntaxError`, a pierwszy wiersz stosu wskazuje plik i wiersz problemu.

Programy, które potrzebują całego TypeScript (`enum`, ścieżki z `tsconfig.json`), działają przez pakiet z npm, na przykład `npx tsx program.ts` albo `node --import=tsx program.ts`.

<a id="options"></a>

## Opcje

| Opcja | Skutek |
|---|---|
| `--no-strip-types`, `--no-experimental-strip-types` | wyłącza usuwanie typów; pliki `.ts`, `.mts` i `.cts` kończą się błędem `ERR_UNKNOWN_FILE_EXTENSION` |
| `--experimental-strip-types`, `--strip-types` | włącza usuwanie typów; jest to ustawienie domyślne, więc opcja niczego nie zmienia, chyba że występuje po `--no-strip-types` |
| `--experimental-strip-private-modules` | zezwala na usuwanie typów w plikach pakietów prywatnych w `node_modules` |

Gdy opcja występuje więcej niż raz, obowiązuje ostatnia. Opcja `--experimental-transform-types` została usunięta w Node.js 26 i kończy się komunikatem `bad option: --experimental-transform-types` oraz kodem wyjścia 9.

<a id="node-modules"></a>

## Pakiety w node_modules

Plik TypeScript w katalogu `node_modules` kończy się błędem `ERR_UNSUPPORTED_NODE_MODULES_TYPE_STRIPPING`, aby pakiety były publikowane jako JavaScript. Z opcją `--experimental-strip-private-modules` plik jest przetwarzany, gdy każdy pakiet, który go obejmuje wewnątrz `node_modules`, ma `"private": true` w pliku `package.json` w swoim katalogu głównym. Zagnieżdżone pliki `package.json` wewnątrz pakietu nie są brane pod uwagę. W tym przypadku Nurt wypisuje ostrzeżenie eksperymentalne `Type stripping in node_modules`.

<a id="command-line"></a>

## Kod z wiersza poleceń

Usuwanie typów dotyczy `--eval` i standardowego wejścia. System modułów wynika z `--input-type=module-typescript` albo `--input-type=commonjs-typescript` lub z wykrywania. Pętla odczyt-wykonanie-wypisanie oraz `--check` przyjmują wyłącznie JavaScript.

<a id="implementation"></a>

## Implementacja

Crate `nurt-node-typescript` usuwa typy za pomocą `swc_ts_fast_strip` 59.0.1, czyli biblioteki, którą Node.js 26.14.0 zawiera w module `amaro`, w tym samym trybie usuwania bez generowania kodu. Wynik i komunikaty błędów są takie same jak w Node.js. Ładowarka zapamiętuje przetworzony tekst pliku według skrótu jego zawartości.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
