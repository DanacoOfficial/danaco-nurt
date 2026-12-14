<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           bench/suites/README.md -->
<!-- Responsibility:   Documents the timing suites of nurt-bench. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-07 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Timing suites

The suites time command lines with several programs and compare the median
times with limits. They serve the measurement that decides the engine of the
Node layer; the procedure, with every command, is
[spec/node-engine-benchmark.md](../../spec/node-engine-benchmark.md), and the
formats of the files are in its section 6.

| File or directory | Content |
|---|---|
| `js-startup.toml` | suite `js-startup`: an empty script, one printed line, `-e 1`, core modules, an ES module, a TypeScript file |
| `js-compute.toml` | suite `js-compute`: `fib(30)`, sorting, JSON, strings, `acorn` on `typescript.js` (9.1 MB), `terser` on `lodash.js` (544 KB), `tsc --version`, `npm run build` |
| `npm-install.toml` | suite `npm-install`: `npm ci` with a cold and a warm cache, `npm install` without a lock file, `npx` of local programs |
| `gates.toml` | the gates Q-W16-1, C12 and C17; criterion C18 (size) has no limit and no gate |
| `scripts/` | the JavaScript programs of the suites |
| `projects/build-model/` | the TypeScript project of the scenario `npm-run-build` |
| `projects/install-model/` | the dependency set of the scenarios of `npm-install` |

The engine programs that are not available as released binaries are in
[`../engines/`](../engines/).

```text
nurt-bench suite run --suite bench/suites/js-startup.toml --subjects subjects.toml --work suite-work --out results
nurt-bench suite compare results --gates bench/suites/gates.toml
```

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
