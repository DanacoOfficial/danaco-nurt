---
title: Zgodność z pakietami npm
order: 17
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/site/npm-compatibility.md -->
<!-- Responsibility:   Documents the measured compatibility of Nurt with npm packages and projects. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-30 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->
# Zgodność z pakietami npm

Istniejący projekt Node.js powinien działać w Nurcie bez zmian: `nurt node`, `nurt npm` i `nurt npx` (albo program uruchomiony pod nazwami `node`, `npm`, `npx`) zajmują miejsce Node.js i npm. Strona podaje, ile prawdziwych pakietów i projektów tak działa, jak mierzy się tę liczbę i czym Nurt jeszcze się różni.

<a id="result"></a>

## Wynik

Pomiar z 30 grudnia 2026 r. objął 361 pakietów i 26 projektów. Po wykluczeniach opisanych niżej porównanie obejmuje 350 pakietów i 24 projekty.

| Co jest porównywane | Pakiety | Projekty |
|---|---|---|
| Wszystko równe: kody wyjścia, wynik, zainstalowane drzewo i plik blokady | **341/350 (97,4%)** | **23/24 (95,8%)** |
| Równe kody wyjścia i wynik | 344/350 (98,3%) | 23/24 (95,8%) |
| Równe zainstalowane drzewo | 345/350 (98,6%) | 24/24 (100%) |
| Równy plik blokady | 347/350 (99,1%) | 24/24 (100%) |

Pierwszy wiersz to miara ścisła. `node-gyp` i `lerna` jej nie spełniają, bo `encoding` 0.1.15 pojawił się w rejestrze między przebiegiem npm a przebiegiem Nurta, więc zainstalowane zostały różne wersje. Powtórzony zaraz po npm `node-gyp` jest równy; tabela podaje wynik pełnego przebiegu.

<a id="method"></a>

## Metoda

Zestaw leży w `tests/compat/npm`. Jego lista `packages.tsv` zawiera pakiety pomiaru z dokładnymi wersjami: biblioteki, narzędzia wiersza poleceń (kompilatory, lintery, bundlery, uruchamiacze testów), serwery, frameworki, klienty baz danych, pakiety z modułami natywnymi i pakiety ze skryptami instalacji. Dla każdego pakietu program próbny wywołuje jego główną funkcję, a dla narzędzia uruchamia prawdziwe polecenie na małym projekcie. Drugi zbiór to całe projekty, które są instalowane, budowane i testowane.

Każdy przypadek działa dwa razy w jednakowych pustych katalogach na maszynie wirtualnej z Linuksem: raz z Node.js 26.14.0 i jego npm, raz z Nurtem. Przypadek działa bez zmian, gdy równe są wszystkie poniższe elementy:

- kod wyjścia każdego kroku;
- standardowe wyjście każdego kroku, po usunięciu kolorów, czasów trwania, godzin zegarowych i bezwzględnego katalogu;
- zainstalowane drzewo: każdy pakiet `node_modules` z wersją, liczbą i nazwami plików oraz plikami wykonywalnymi `.bin`;
- podstawowe pola `package-lock.json` (`version`, `resolved`, `integrity`, `dev`, `optional`, `peer`, `link`).

Przypadek wypada z mianownika, z powodem w raporcie, gdy ten sam krok kończy się niepowodzeniem w Node.js, bo wyniku nie da się porównać z porażką oryginału: pakiet, który nie działa w tej wersji Node.js, polecenie, które wymaga usługi lub zasobu sieciowego, jakich maszyna nie ma, albo wyjście zmieniające się między dwoma przebiegami Node.js.

<a id="repeat"></a>

## Powtórzenie pomiaru

Na jednorazowej maszynie z Linuksem (pakiety uruchamiają swoje skrypty instalacji):

```text
tests/compat/npm/run.sh all
```

Polecenie pobiera Node.js, buduje `nurt` w trybie release, uruchamia każdy przypadek po obu stronach, porównuje je i mierzy czasy. Zapisuje `result.json`, `result.md`, `bench.json` i `bench.md` w `~/compat-out`. Kroki `setup`, `pin`, `suite` i `bench` działają osobno. `tests/compat/npm/selftest.py` sprawdza sam zestaw.

<a id="times"></a>

## Czasy

Mediany 5 przebiegów w sekundach, npm / Nurt, na tej samej maszynie wirtualnej z Linuksem. Audyt i komunikaty o finansowaniu w npm są wyłączone, a wszystkie przebiegi npm poprzedzają przebiegi Nurta:

| Pakiet | Pusta pamięć podręczna | Pełna pamięć, bez pliku blokady | Pełna pamięć, `ci` z pliku blokady |
|---|---|---|---|
| `lodash` | 0,39 / 0,20 | 0,35 / 0,14 | 0,33 / 0,13 |
| `express` | 0,93 / 0,59 | 0,50 / 0,13 | 0,39 / 0,12 |
| `typescript` | 0,64 / 0,33 | 0,39 / 0,17 | 0,34 / 0,12 |
| `eslint` | 1,38 / 0,71 | 0,78 / 0,22 | 0,54 / 0,20 |
| `vite` | 1,46 / 1,28 | 0,60 / 0,28 | 0,31 / 0,20 |
| `jest` | 3,81 / 2,52 | 1,96 / 0,70 | 1,25 / 0,45 |

Start programu nie zawsze jest szybszy: pusty program uruchamia się w Nurcie w 8 ms, a w Node.js w 19 ms, ale program wywołujący `console.log` potrzebuje 26 ms wobec 19 ms, a wczytujący cztery moduły wbudowane 29 ms wobec 22 ms.

<a id="differences"></a>

## Znane różnice

- **Moduły natywne zbudowane bezpośrednio na V8**: Nurt ma własny silnik JavaScript i udostępnia funkcje V8, które takie moduły wywołują. `re2` 1.28.0 wczytuje się i daje wyniki takie jak Node.js w systemie Linux x64. Moduł, który potrzebuje innej funkcji V8, nie wczytuje się, a w systemie Windows nie wczytuje się żaden z tych modułów. Moduły zbudowane na Node-API wczytują się w każdym systemie.
- **Moduły natywne zbudowane bezpośrednio na libuv**: Nurt udostępnia uchwyty, zegary, kolejkę prac, blokady i wątki libuv, które takie moduły wywołują. `sqlite3` 6.0.1 i `sodium-native` wczytują się i dają wyniki takie jak Node.js w systemie Linux x64. Moduł, który uruchamia własną pętlę (`uv_run`, `uv_loop_init`), dostaje błąd.
- **Raporty `next build`, `c8` i `webpack-cli`** różnią się w części wierszy: rozmiarami skompresowanych plików, pokryciem gałęzi i ścieżką programu.
- **`lerna`**: w powtórce npm zainstalował obok pakietu `nx` dla glibc także pakiet dla musl; Nurt instaluje tylko ten, który pasuje do maszyny.
- **`serialport`** jest w obu przypadkach budowany ze źródeł, ale katalog budowy zawiera więcej plików pośrednich.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
