---
title: TypeScript in the Node host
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
# TypeScript in the Node host

The Node host of Danaco Nurt (`node`, `npx` and `npm` served by `nurt`) runs TypeScript files the way Node.js 26 does: it removes the type syntax and runs the JavaScript that remains. No type is checked, `tsconfig.json` is not read, and no source map is produced.

<a id="running"></a>

## Running TypeScript

```sh
node program.ts
node program.mts
node program.cts
node -e "const answer: number = 42; console.log(answer)"
```

Type stripping is on by default and prints no warning. Nurt replaces every removed type with spaces and keeps the line terminators, so each remaining token stays on its original line and column. Line and column numbers in stack traces match the TypeScript file without a source map.

<a id="module-system"></a>

## Module system

| Extension | Module system |
|---|---|
| `.ts` | decided as for `.js`: by the field `type` of the nearest `package.json`; without the field, the host removes the types first and then detects ES module or CommonJS syntax in the result |
| `.mts` | always an ES module, as `.mjs` |
| `.cts` | always CommonJS, as `.cjs` |
| `.tsx` | not handled as TypeScript |

The file extension is written in `import`, `import()` and `require()`: `import './module.ts'`, `require('./module.ts')`. Nurt does not convert one module system to the other.

<a id="supported-syntax"></a>

## Syntax that is removed

Type annotations, `interface` and `type` declarations, `declare`, generics (`function f<T>(value: T)`, `f<number>(1)`, `class Box<T>`), `as`, `as const`, `satisfies` and non-null (`value!`) expressions, optional markers (`name?: string`), access modifiers (`private`, `public`, `protected`), `readonly`, `override`, `abstract`, `implements`, `import type`, `export type`, inline `type` modifiers in import and export lists, and `namespace` declarations that contain only types.

A type that is imported without the keyword `type` is a value import. Write `import type { Shape } from './shape.ts'` or `import { draw, type Shape } from './shape.ts'`.

<a id="unsupported-syntax"></a>

## Syntax that needs code generation

These forms cannot be removed without generating code. They end with the error `ERR_UNSUPPORTED_TYPESCRIPT_SYNTAX`; the message names the form:

| Syntax | Message |
|---|---|
| `enum` | `TypeScript enum is not supported in strip-only mode` |
| `namespace` with runtime code | `TypeScript namespace declaration is not supported in strip-only mode` |
| parameter property (`constructor(private value: T)`) | `TypeScript parameter property is not supported in strip-only mode` |
| import alias (`import a = b.c`) | `TypeScript import equals declaration is not supported in strip-only mode` |
| `export = value` | `TypeScript export assignment is not supported in strip-only mode` |
| angle-bracket assertion (`<T>value`) | ``The angle-bracket syntax for type assertions, `<T>expr`, is not supported in type strip mode. Instead, use the 'as' syntax: `expr as T`.`` |
| the keyword `module` for a namespace | `` `module` keyword is not supported. Use `namespace` instead. `` |

Decorators are parsed and stay in the output; the engine rejects them when the program runs. A syntax error ends with `ERR_INVALID_TYPESCRIPT_SYNTAX`. Both errors are `SyntaxError` objects, and the first line of the stack names the file and the line of the problem.

Programs that need all of TypeScript (`enum`, `tsconfig.json` paths) run through a package from npm, for example `npx tsx program.ts` or `node --import=tsx program.ts`.

<a id="options"></a>

## Options

| Option | Effect |
|---|---|
| `--no-strip-types`, `--no-experimental-strip-types` | turns type stripping off; `.ts`, `.mts` and `.cts` files end with `ERR_UNKNOWN_FILE_EXTENSION` |
| `--experimental-strip-types`, `--strip-types` | turns type stripping on; this is the default, so the option changes nothing unless it follows `--no-strip-types` |
| `--experimental-strip-private-modules` | allows type stripping for files of private packages in `node_modules` |

When an option is given more than once, the last one counts. The option `--experimental-transform-types` was removed in Node.js 26 and ends with `bad option: --experimental-transform-types` and exit code 9.

<a id="node-modules"></a>

## Packages in node_modules

A TypeScript file below a `node_modules` directory ends with `ERR_UNSUPPORTED_NODE_MODULES_TYPE_STRIPPING`, so that packages are published as JavaScript. With `--experimental-strip-private-modules`, a file is stripped when every package that encloses it inside `node_modules` has `"private": true` in the `package.json` at its root. Nested `package.json` files inside a package do not count. Nurt prints the experimental warning `Type stripping in node_modules` in this case.

<a id="command-line"></a>

## Code from the command line

Type stripping applies to `--eval` and to standard input. The module system comes from `--input-type=module-typescript` or `--input-type=commonjs-typescript`, or from detection. The read-eval-print loop and `--check` accept JavaScript only.

<a id="implementation"></a>

## Implementation

The crate `nurt-node-typescript` does the stripping with `swc_ts_fast_strip` 59.0.1, the library that Node.js 26.14.0 contains in its `amaro` module, in the same strip-only mode. The output and the error messages are the same as those of Node.js. The loader caches the stripped text of a file by the hash of its content.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
