<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/architecture/library-modules.md -->
<!-- Responsibility:   Evaluates whether libnurt should load the groups git, language and JavaScript as modules on demand, after the cargo features and the library profile. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-10 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Moduły `libnurt` ładowane na żądanie: ocena {#library-modules}

Pozycja 8.6 wykazu wydania 0.1.10 proponuje trzy moduły, `libnurt-lang`, `libnurt-git` i `libnurt-js`, które biblioteka ładuje, gdy wywołanie ich potrzebuje, i które przed użyciem sprawdza sumą SHA-256 oraz wersją ABI. Pozycja wymaga oceny po cechach cargo z pozycji 8.3 i profilu z pozycji 8.5. Niniejszy dokument jest tą oceną. Wynikiem jest rekomendacja; żaden moduł nie jest implementowany w wydaniu 0.1.10.

## Stan po pozycjach 8.3 i 8.5 {#state}

- Skrzynka `nurt-core` ma cechy `language`, `code`, `directory`, `documents`, `extensions`, `git`, `log`, `network`, `remote`, `schedule` i `verify`; cecha domyślna `full` obejmuje je wszystkie. `nurt-ffi` przekazuje te same cechy, a wariant biblioteki powstaje poleceniem `cargo build --profile library -p nurt-ffi --no-default-features --features <lista>`.
- Wydanie buduje bibliotekę profilem `library` (`opt-level = "z"`, `lto = "fat"`, `codegen-units = 1`, `strip = "symbols"`). Plik wykonywalny zachowuje profil `release`.
- Rozmiaru biblioteki z nowym profilem ani rozmiaru każdego wariantu jeszcze nie zmierzono: wymaga to zbudowania całej biblioteki, co należy do cyklu mierzącego rozmiar (`tools/release/crate_sizes.py`, pozycja 8.10, wymaga `cargo-bloat`). Punktem odniesienia pozostaje wydanie 0.1.9: `libnurt.so.1` 117,7 MiB (`.text` 70 MB, `.rodata` 38 MB), `libnurt.a` celu musl 304,5 MiB, 653 pakiety w drzewie `nurt-ffi`.

## Gdzie leży ciężar {#weight}

`cargo tree -p nurt-ffi -e normal -i <pakiet>` pokazuje, które skrzynki obszaru roboczego wciągają duże zależności do biblioteki:

| Zależność | Wciągana przez | Grupa |
|---|---|---|
| `wasmtime` | `nurt-ext` (przez `nurt-core`) | `extensions` |
| `gix`, `russh` | `nurt-git`, `nurt-git-ops`, `nurt-git-transport` | `git` |
| `ldap3` | `nurt-directory` | `directory` |
| `rustls`, `ureq` | `nurt-net`, `nurt-remote`, `nurt-directory`, skrzynki Git | `network`, `remote`, `directory`, `git` |
| `tree-sitter` | `nurt-code`, `nurt-net` | `code`, `network` |
| `rquickjs` (JavaScript) | brak w drzewie `nurt-ffi` | brak |

Ciężar niosą więc grupy `extensions`, `git`, `directory`, `network` i `remote`; każda jest teraz cechą.

## Trzy proponowane moduły {#proposed-modules}

### `libnurt-git` {#libnurt-git}

Grupa `git` jest największym kandydatem po `extensions`: `gix`, `russh` i skrzynka transportu. Jej granica jest czysta na poziomie skrzynek (cecha `git` bramkuje rejestrację etapów i zapytania o repozytorium w usługach procesów). Moduł dynamiczny wymaga jednak granicy stabilnej między dwiema kompilacjami:

- Etapy grupy są obiektami cech Rusta (`StageImpl`, `StageRegistrar`), które przyjmują kontekst wykonania (`ExecCtx`), usługi, log operacji i token anulowania. Rust nie ma dla nich stabilnego ABI, więc moduł skompilowany osobno od biblioteki nie może ich przekazać; moduł musi powstać w tym samym cyklu tym samym kompilatorem albo granica musi zostać przepisana jako interfejs C przenoszący rekordy, kontekst, transakcje logu, zdarzenia i anulowanie.
- Istniejący natywny interfejs rozszerzeń (`nurt_ext_api`, `nurt_ext_run`, `nurt_ext_free`, żądania i odpowiedzi JSON, cecha `native` skrzynki `nurt-ext`) jest granicą C z wersją API, ale nie daje poleceniom usług silnika, a polecenie natywne nie może zapisywać plików; polecenia `nurt-git-ops` (`switch`, `restore`, `reset`, `merge`, `rebase`, `stash`, `pull`, `push`) zmieniają drzewo robocze przez log operacji. Nie mogą działać przez ten interfejs.
- Interfejs wymagałby kontroli skrótu obok kontroli wersji; żadna z nich nie istnieje dziś dla rozszerzeń natywnych.

### `libnurt-lang` {#libnurt-lang}

Front końcowy języka jest potrzebny każdemu wywołaniu, które przyjmuje program (`nurt_parse`, `nurt_check`, uruchomienie). Od pozycji 8.1 jest częścią silnika biblioteki, a jego własny kod jest niewielki: zależnością, którą usuwa cecha `language`, jest `nurt-bind`; `nurt-syntax`, `nurt-correct` i `nurt-help` zostają, bo silnik używa ich bez front końca. Moduł dla niego ładowałby niemal każdy host, który ładuje bibliotekę, więc nie oszczędziłby rozmiaru, a dodałby tryb awarii (brakujący lub niezgodny moduł psuje `parse`). Nie jest kandydatem.

### `libnurt-js` {#libnurt-js}

Silnik JavaScript (`nurt-js`, `rquickjs`) i interpretery zgodności są zlinkowane w pliku wykonywalnym (`nurt-cli`, cechy `sh`, `cmd`, `pwsh`, `node`), a nie w bibliotece: `rquickjs` nie występuje w drzewie `nurt-ffi`. Moduł `libnurt-js` dodałby bibliotece możliwość zamiast odjąć jej ciężar. To prośba o funkcję, a nie miara rozmiaru, i leży poza pozycją 8.

## Cel o największej wadze nie może ładować modułów {#static-target}

Biblioteka celów musl to archiwum statyczne `libnurt.a` (304,5 MiB, największa wartość punktu odniesienia). Archiwum statyczne jest zlinkowane z programem hosta; w czasie działania nie ma czego ładować. Moduły pomogłyby tylko bibliotekom współdzielonym (`libnurt.so.1`, `nurt.dll`, `libnurt.1.dylib`), których punkt odniesienia wynosi 117,7 MiB, a archiwum musl i tak potrzebowałoby wariantów z pozycji 8.3.

## Rekomendacja {#recommendation}

1. Nie implementować modułów ładowanych na żądanie w wydaniu 0.1.10. Warianty z pozycji 8.3 dają tę samą oszczędność hostowi, który nie potrzebuje grupy, bez drugiego artefaktu, kontroli skrótu, ścieżki ładowania dla każdej platformy i nowego trybu awarii, a działają także w celach musl.
2. Najpierw zmierzyć (pozycja 8.10): profil `library` względem punktu odniesienia, potem wariant bez `git`, bez `extensions` i bez obu, poleceniami `size_budget.py archives` i `crate_sizes.py`. Liczby rozstrzygną, czy wariant jest wart opublikowanego archiwum.
3. Uzgodnić z Danaco Official, czy wydanie publikuje mniejszy wariant `nurt-lib` (nazwa archiwum i zachowywane grupy są widoczne dla integratorów, więc wymagają zatwierdzenia).
4. Rozważyć moduł dla `git` dopiero wtedy, gdy pomiar pokaże, że grupa stanowi duży udział w bibliotece współdzielonej, a archiwum wariantu jest nie do przyjęcia. Projekt zaczyna się wtedy od interfejsu C dla etapów grupy oraz od kontroli wersji interfejsu i sumy SHA-256 modułu, jak stanowi pozycja.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
