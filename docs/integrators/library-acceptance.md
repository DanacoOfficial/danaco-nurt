<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/integrators/library-acceptance.md -->
<!-- Responsibility:   States the conditions under which a release offers the library backend of the bindings and the cases that the steps of the bindings run. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-10 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Acceptance of the library backend

A release may offer the library backend of the bindings (`libnurt`, see [Backends of the bindings](README.md#backends-of-the-bindings)) as equal to the process backend only when every condition below holds. The conditions are checked by `tests/run-all.sh`; a condition that the step does not check yet is marked.

## Conditions

1. **Binding cases.** All cases of `conformance/bindings` (`api.json`, 23 cases in 0.1.9, every one mandatory and without a condition `requires` or a limit `backends`) pass on `libnurt` with the language front end in the bindings of Python, Node.js, Go, Java and .NET, on Linux x86_64, Windows x86_64 and macOS arm64. A case that the binding skips counts as not passed.
2. **.NET test without a skip.** The test `CasesPassOnTheLibraryBackend` of `bindings/dotnet` runs the cases and is not inconclusive. With `NURT_REQUIRE_LIBRARY_CASES=1` the step `bindings-dotnet` of `tests/run-all.sh` fails when the library is missing, is the stub (feature `stub`) or has no language front end, instead of ending the test as inconclusive. The library carries the front end from 0.1.10, so the test runs the cases there. The variable stays 0 in `run-all.sh` until the step has run the cases on the library backend once, on a machine with the .NET SDK (the build server has none); the commit that records that run sets it to 1.
3. **ABI tests of both forms.** The tests `abi_rust`, `abi_c`, `abi_python`, `abi_node` and `engine_rust` of `crates/nurt-ffi` pass on the dynamic form (`libnurt.so.1`, `nurt.dll`, `libnurt.dylib`) and on the static form (`libnurt.a` of the musl targets). The C example `examples/c/hello.c` links against the archive of `nurt-lib` of every Linux target and runs, as `build-release.sh` does.
4. **Size.** The archives and the files of the library stay inside the budget of [tools/release/size-budget.json](../../tools/release/size-budget.json).

## What the steps skip in 0.1.9

| Step | Cases that run | Cases that do not run |
|---|---|---|
| `bindings-node` (9 s) | 23 of 23 on `nurt-conformance` (process backend); the test file is skipped as a whole only when `NURT_CONFORMANCE_EXECUTABLE` and `NURT_EXECUTABLE` are unset, and the step sets the first | none; no case of `api.json` names a feature or a condition, so the feature check of the test skips none. The library backend (the addon `nurt.node`) is not run on the cases |
| `bindings-dotnet` (12 s), process backend | 23 of 23 on `nurt-conformance` | none |
| `bindings-dotnet`, library backend | none | from 0.1.10 the library of the debug build carries the language front end, so the test `CasesPassOnTheLibraryBackend` runs the cases; the step has not run it yet, because the build server has no .NET SDK; this is condition 2 |
| `bindings-go` | 23 of 23 (`TestConformanceBindings`) on the process backend | none; the library backend needs the build tag `nurt_cgo` and is not run |
| `bindings-java` | the cases of `BindingConformanceTest` on the process backend and the calls on the stub library | the cases on the library backend with the engine |
| `bindings-python-test` | the cases of `test_conformance.py` on the process backend and the calls on the mock library | the cases on the library backend: the runner has none |

The short time of `bindings-node` and `bindings-dotnet` comes from the number of the cases (23) and from the stub server, not from skipped cases; the library backend with the engine is what no step runs.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
