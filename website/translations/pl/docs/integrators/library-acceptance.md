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

# Odbiór backendu bibliotecznego {#library-acceptance}

Wydanie może oferować backend biblioteczny wiązań (`libnurt`, zob. [Backendy wiązań](README.md#backends-of-the-bindings)) jako równy backendowi procesowemu tylko wtedy, gdy spełnia każdy z poniższych warunków. Warunki sprawdza `tests/run-all.sh`; warunek, którego krok jeszcze nie sprawdza, jest oznaczony.

## Warunki {#conditions}

1. **Przypadki wiązań.** Wszystkie przypadki z `conformance/bindings` (`api.json`, 23 przypadki w 0.1.9, każdy obowiązkowy i bez warunku `requires` ani ograniczenia `backends`) przechodzą na `libnurt` z frontendem języka w wiązaniach Python, Node.js, Go, Java i .NET, na Linuksie x86_64, Windows x86_64 i macOS arm64. Przypadek, który wiązanie pomija, liczy się jako niezaliczony.
2. **Test .NET bez pominięcia.** Test `CasesPassOnTheLibraryBackend` w `bindings/dotnet` uruchamia przypadki i nie kończy się wynikiem nieokreślonym. Przy `NURT_REQUIRE_LIBRARY_CASES=1` krok `bindings-dotnet` z `tests/run-all.sh` kończy się błędem, gdy biblioteki brakuje, jest atrapą (cecha `stub`) albo nie ma frontendu języka, zamiast kończyć test jako nieokreślony. Biblioteka zawiera frontend od 0.1.10, więc test uruchamia tam przypadki. Zmienna pozostaje 0 w `run-all.sh`, dopóki krok nie uruchomi przypadków na backendzie bibliotecznym na maszynie z .NET SDK (serwer budowy go nie ma); commit, który zapisze ten przebieg, ustawia ją na 1.
3. **Testy ABI obu postaci.** Testy `abi_rust`, `abi_c`, `abi_python`, `abi_node` i `engine_rust` z `crates/nurt-ffi` przechodzą na postaci dynamicznej (`libnurt.so.1`, `nurt.dll`, `libnurt.dylib`) i statycznej (`libnurt.a` celów musl). Przykład w C `examples/c/hello.c` linkuje się z archiwum `nurt-lib` każdego celu linuksowego i działa, tak jak robi to `build-release.sh`.
4. **Rozmiar.** Archiwa i pliki biblioteki mieszczą się w budżecie z [tools/release/size-budget.json](../../tools/release/size-budget.json).

## Co kroki pomijają w 0.1.9 {#what-the-steps-skip}

| Krok | Przypadki, które działają | Przypadki, które nie działają |
|---|---|---|
| `bindings-node` (9 s) | 23 z 23 na `nurt-conformance` (backend procesowy); plik testu jest pomijany w całości tylko wtedy, gdy `NURT_CONFORMANCE_EXECUTABLE` i `NURT_EXECUTABLE` nie są ustawione, a krok ustawia pierwszą | brak; żaden przypadek z `api.json` nie wskazuje cechy ani warunku, więc kontrola cech nie pomija żadnego. Backend biblioteczny (dodatek `nurt.node`) nie uruchamia przypadków |
| `bindings-dotnet` (12 s), backend procesowy | 23 z 23 na `nurt-conformance` | brak |
| `bindings-dotnet`, backend biblioteczny | brak | od 0.1.10 biblioteka kompilacji debug zawiera frontend języka, więc test `CasesPassOnTheLibraryBackend` uruchamia przypadki; krok jeszcze go nie uruchomił, bo serwer budowy nie ma .NET SDK; to warunek 2 |
| `bindings-go` | 23 z 23 (`TestConformanceBindings`) na backendzie procesowym | brak; backend biblioteczny wymaga znacznika budowy `nurt_cgo` i nie jest uruchamiany |
| `bindings-java` | przypadki `BindingConformanceTest` na backendzie procesowym i wywołania na bibliotece-atrapie | przypadki na backendzie bibliotecznym z silnikiem |
| `bindings-python-test` | przypadki `test_conformance.py` na backendzie procesowym i wywołania na bibliotece próbnej | przypadki na backendzie bibliotecznym: runner go nie ma |

Krótki czas `bindings-node` i `bindings-dotnet` wynika z liczby przypadków (23) i z serwera-atrapy, a nie z pominiętych przypadków; backend biblioteczny z silnikiem to to, czego nie uruchamia żaden krok.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
