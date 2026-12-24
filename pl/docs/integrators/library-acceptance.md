<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/integrators/library-acceptance.md -->
<!-- Responsibility:   States the conditions under which a release offers the library backend of the bindings and the cases that the steps of the bindings run. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-10 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

<a id="library-acceptance"></a>

# Odbiór backendu bibliotecznego

Wydanie może oferować backend biblioteczny wiązań (`libnurt`, zob. [Backendy wiązań](README.md#backends-of-the-bindings)) jako równy backendowi procesowemu tylko wtedy, gdy spełnia każdy z poniższych warunków. Warunki sprawdza `tests/run-all.sh`; warunek, którego krok jeszcze nie sprawdza, jest oznaczony.

<a id="conditions"></a>

## Warunki

1. **Przypadki wiązań.** Wszystkie przypadki z `conformance/bindings` (`api.json`, 23 przypadki w 0.1.9, każdy obowiązkowy i bez warunku `requires` ani ograniczenia `backends`) przechodzą na `libnurt` z frontendem języka w wiązaniach Python, Node.js, Go, Java i .NET, na Linuksie x86_64, Windows x86_64 i macOS arm64. Przypadek, który wiązanie pomija, liczy się jako niezaliczony.
2. **Test .NET bez pominięcia.** Test `CasesPassOnTheLibraryBackend` w `bindings/dotnet` uruchamia przypadki i nie kończy się wynikiem nieokreślonym. Przy `NURT_REQUIRE_LIBRARY_CASES=1` krok `bindings-dotnet` z `tests/run-all.sh` kończy się błędem, gdy biblioteki brakuje, jest atrapą (cecha `stub`) albo nie ma frontendu języka, zamiast kończyć test jako nieokreślony. Biblioteka zawiera frontend od 0.1.10, więc test uruchamia tam przypadki. Zmienna pozostaje 0 w `run-all.sh`, dopóki krok nie uruchomi przypadków na backendzie bibliotecznym na maszynie z .NET SDK (serwer budowy go nie ma); commit, który zapisze ten przebieg, ustawia ją na 1.
3. **Testy ABI obu postaci.** Testy `abi_rust`, `abi_c`, `abi_python`, `abi_node` i `engine_rust` biblioteki przechodzą na postaci dynamicznej (`libnurt.so.1`, `nurt.dll`, `libnurt.dylib`) i statycznej (`libnurt.a` celów musl). Przykład w C `examples/c/hello.c` linkuje się z archiwum `nurt-lib` każdego celu linuksowego i działa, tak jak robi to `build-release.sh`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
