// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           website/src/data/home-page/pl.ts
// Responsibility:   Content of the home page in Polish, a translation of the English content with the same structure.
// Dependencies:     website.src.data.facts, website.src.data.home-page.types
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-19
// License:          see the LICENSE file or https://www.danaco-group.pl

import { commandCount } from '../facts';
import type { HomeContent } from './types';

export const homePl: HomeContent = {
  hero: {
    eyebrow: 'Powłoka poleceń i język',
    title: 'Każdą zmianę można cofnąć.',
    lead: `Danaco Nurt to powłoka poleceń i język skryptowy dla systemów Linux, Windows i macOS. Udostępnia ${commandCount} poleceń do operacji na plikach, tekście, danych strukturalnych, kodzie źródłowym, repozytoriach Git, procesach i konfiguracji systemu. Każdy program jest walidowany przed wykonaniem, a każda zmiana w systemie plików jest rejestrowana w dzienniku i może zostać wycofana.`,
    note: 'Dla administratorów, programistów i agentów AI: w terminalu, przez Model Context Protocol i jako biblioteka.',
    sceneLabel: 'Znak Danaco Nurt ze szczotkowanego srebra i złota: szewron wstecz i szewron naprzód',
    sceneCaption: 'Wstecz i naprzód: zmiana i jej cofnięcie',
  },
  pillars: {
    eyebrow: 'Dlaczego Nurt',
    title: 'Pełna kontrola nad każdą zmianą',
    cards: [
      { icon: 'undo-2', title: 'Wycofywanie zmian', text: 'Każda modyfikacja plików jest rejestrowana w dzienniku operacji. Polecenie history wyświetla wykonane operacje, undo przywraca stan sprzed wybranej operacji, a redo ponownie ją stosuje.', path: '/product/trash-and-undo/', shell: false, program: 'history limit: 5\nundo 18' },
      { icon: 'scan-search', title: 'Walidacja przed wykonaniem', text: 'Nurt weryfikuje nazwy poleceń, parametry i typy wartości przed wprowadzeniem jakichkolwiek zmian. Komunikat błędu zawiera kod, lokalizację w programie i proponowaną poprawkę.', path: '/product/language/', shell: true, program: 'nurt check -e \'remove "/home/user/app/build"\'' },
      { icon: 'braces', title: 'Dane strukturalne zamiast tekstu', text: 'Polecenia przekazują wyniki jako rekordy z nazwanymi polami, na przykład path, size i modified. Filtrowanie i sortowanie odwołują się do pól po nazwie, bez parsowania tekstu.', path: '/product/language/', shell: false, program: 'find "/home/user/app" glob: "**/*.go"\n  |> filter size > 1mb\n  |> sort size order: desc\n  |> first 5' },
      { icon: 'file-text', title: 'Raport z każdej zmiany', text: 'Po każdym wykonaniu Nurt zwraca raport: zmienione pliki, liczbę modyfikacji, rozmiary przed zmianą i po niej oraz różnice. Raport jest dostępny w formacie tekstowym, JSON i Markdown, a jego schemat jest opublikowany.', path: '/product/effect-reports/', shell: false, program: 'replace /oldName\\(/ "newName(" in: ["/home/user/app/src"] glob: "**/*.go"' },
      { icon: 'bot', title: 'Przeznaczony dla agentów AI', text: 'Ten sam silnik działa jako program wiersza poleceń, serwer Model Context Protocol, serwer JSON-RPC, serwer języka (LSP) i biblioteka C. Agent korzysta z tej samej walidacji, tego samego raportu i tego samego dziennika operacji co użytkownik terminala.', path: '/product/ai-agents/', shell: true, program: 'nurt mcp --stdio\nnurt serve --stdio' },
      { icon: 'boxes', title: 'Jeden plik wykonywalny, bez zależności', text: 'Obsługa Git, archiwów, HTTP, dokumentów i administracji systemem jest wbudowana w program. Nurt nie wymaga instalacji git, curl, unzip ani innych narzędzi zewnętrznych.', path: '/product/platforms/', shell: false, program: 'git.status "/home/user/app"\narchive.list "/home/user/dl/data.zip"\nhttp.request "https://example.com/health" |> assert count: 1' },
      { icon: 'terminal', title: 'Zgodność z istniejącymi skryptami', text: 'Nurt wykonuje pliki wsadowe cmd, skrypty PowerShell, programy JavaScript i instalacje npm bez instalowania PowerShell, .NET i Node.js. Zmiany plików wprowadzone przez te skrypty są rejestrowane w dzienniku i mogą zostać wycofane.', path: '/product/features/', shell: true, program: 'pwsh -Command "Remove-Item /tmp/x.txt"\nnurt undo' },
    ],
  },
  statement: {
    eyebrow: 'Twórca',
    quote: 'Nie chciałem kolejnej powłoki. Chciałem języka stworzonego dla epoki AI. Języka, który daje pełną świadomość zmian przed ich wykonaniem, pełną przejrzystość po ich wykonaniu i pełną kontrolę nad cofnięciem każdej z nich. Kiedy nie znalazłem takiego rozwiązania, zaprojektowałem je od podstaw.',
    role: 'twórca Danaco Nurt',
  },
  how: {
    eyebrow: 'Zasada działania',
    title: 'Program, raport i wycofanie zmian w razie potrzeby',
    lead: 'Program Nurt to ciąg poleceń połączonych operatorem |>. Każde polecenie przetwarza rekordy zwrócone przez poprzednie i przekazuje wynik dalej.',
    programTitle: 'nurt: 20 największych plików Go zmienionych w ciągu ostatniej doby',
    program: 'find "/home/user/project" glob: "**/*.go"\n  |> filter size > 1mb and modified > ago(24h)\n  |> sort size order: desc\n  |> first 20',
    sessionTitle: 'nurt 0.1.8: zmiana trzech plików i jej cofnięcie',
    sessionReplay: 'Odtwórz ponownie',
    sessionCaption: 'Z sesji nurt 0.1.8: zamiana w trzech plikach i jej cofnięcie.',
    points: [
      { title: 'Walidacja', text: 'Nurt analizuje program i porównuje go z definicjami poleceń. Błędna nazwa, parametr lub typ wartości przerywa wykonanie przed wprowadzeniem jakiejkolwiek zmiany.' },
      { title: 'Wykonanie', text: 'Polecenia przekazują sobie rekordy z nazwanymi polami. Wszystkie operacje są wbudowane w program i działają jednakowo w systemach Linux, Windows i macOS.' },
      { title: 'Raport', text: 'Wykonanie kończy się raportem zmian w formacie tekstowym, JSON lub Markdown.' },
      { title: 'Wycofanie', text: 'Zmiany plików są zapisywane w dzienniku operacji i w koszu: history wyświetla operacje, undo je wycofuje, a redo stosuje ponownie.' },
    ],
  },
  numbers: {
    eyebrow: 'W liczbach',
    title: 'Danaco Nurt w liczbach',
    lead: 'Liczba poleceń, wielkość kodu źródłowego oraz wyniki testów i porównań z Git; przy każdej wartości podano wersję i źródło pomiaru.',
  },
  ai: {
    eyebrow: 'Dla laboratoriów AI i silników agentowych',
    title: 'Jedno narzędzie dla modeli i agentów AI',
    lead: 'Agent AI otrzymuje jedno narzędzie z opublikowaną definicją: program jest walidowany przed wykonaniem, wynik wraca jako ustrukturyzowany raport, a błędną zmianę można wycofać. Laboratoria AI otrzymują pakiety treningowe i benchmark 720 zadań.',
    action: 'Zasoby dla laboratoriów AI i silników agentowych',
    cards: [
      { icon: 'bot', title: 'Dla silników agentowych', text: 'Integracja przez wywołanie programu, serwer Model Context Protocol, serwer JSON-RPC lub bibliotekę C. Przed wykonaniem host otrzymuje listę ścieżek, adresów sieciowych i programów, których dotyczy program agenta.', path: '/ai/agent-engines/' },
      { icon: 'cpu', title: 'Dla laboratoriów modeli', text: 'Definicja narzędzia w ośmiu formatach, w języku angielskim i polskim, niezmienne kody błędów z proponowanymi poprawkami oraz wersjonowane interfejsy.', path: '/ai/model-labs/' },
      { icon: 'database', title: 'Pakiety treningowe', text: 'Pary zadanie–program zweryfikowane przez Nurt, w formacie czatu i wywołań narzędzi, wraz z definicjami narzędzia i korpusem dokumentacji.', path: '/ai/training-packages/' },
      { icon: 'gauge', title: 'Benchmark zadań', text: '720 zadań w 12 dziedzinach, które porównują Danaco Nurt z bash i PowerShell jako narzędziem agenta.', path: '/ai/benchmark/' },
    ],
  },
  design: {
    eyebrow: 'Design',
    title: 'Wstecz w srebrze, naprzód w złocie',
    lead: 'Znak Danaco Nurt tworzą dwa szewrony: srebrny wskazuje wstecz, złoty naprzód, czyli wycofanie i zmianę. Księga znaku i pliki identyfikacji są dostępne do pobrania.',
    cards: [
      { icon: 'layers', title: 'Design Nurt', text: 'Koncepcja znaku, jego konstrukcja, kolorystyka, typografia i zastosowanie identyfikacji w produkcie.', path: '/design/overview/' },
      { icon: 'pen-line', title: 'Znak, kolor i krój pisma', text: 'Siatka, kąt i tony znaku, paleta ze współczynnikami kontrastu, krój pisma nazwy oraz warianty na każde tło.', path: '/design/mark-and-colour/' },
      { icon: 'download', title: 'Pliki identyfikacji', text: 'Księga identyfikacji, pliki wektorowe i rastrowe, ikony, specyfikacja druku i tokeny kolorów do pobrania.', path: '/design/identity/' },
    ],
  },
  quality: {
    eyebrow: 'Jakość',
    title: 'Testy, porównania i pomiary',
    lead: 'Wyniki testów, porównań z Git i pomiarów wydajności dla bieżącego wydania, wraz z opisem metod.',
    cards: [
      { icon: 'flask-conical', title: 'Testy', text: 'Testy jednostkowe i integracyjne, obsługiwane platformy oraz scenariusze na czystej instalacji systemu.', path: '/quality/testing/' },
      { icon: 'scale', title: 'Zgodność', text: 'Porównanie poleceń git.* z Git w 778 scenariuszach, specyfikacja języka i testy zgodności bibliotek.', path: '/quality/conformance/' },
      { icon: 'gauge', title: 'Wydajność', text: 'Koszt zachowywania poprzedniej zawartości w koszu, limity wykonania i wyniki benchmarku zadań.', path: '/quality/performance/' },
      { icon: 'shield-check', title: 'Bezpieczeństwo i łańcuch dostaw', text: 'Zgłaszanie podatności, biuletyny bezpieczeństwa, polityka zależności oraz podpisy commitów i wydań.', path: '/quality/supply-chain/' },
    ],
  },
  docs: {
    eyebrow: 'Dokumentacja',
    title: 'Strona dla każdego polecenia',
    lead: 'Przewodnik, książka kucharska z gotowymi programami, opis każdego polecenia i specyfikacja języka.',
    cards: [
      { icon: 'rocket', title: 'Przewodnik', text: 'Instalacja, pierwsze kroki, język, wiersz poleceń, raport zmian, dziennik i konfiguracja.', path: '/docs/guide/' },
      { icon: 'book-open', title: 'Książka kucharska', text: 'Gotowe programy do typowych zadań, od edycji wielu plików po administrację.', path: '/docs/cookbook/' },
      { icon: 'terminal', title: 'Polecenia', text: `Osobna strona dla każdego z ${commandCount} poleceń: parametry, wartości domyślne i przykłady.`, path: '/docs/commands/' },
      { icon: 'library', title: 'Specyfikacja', text: 'Język, drzewo składni, katalog, raport, dziennik, błędy i konfiguracja.', path: '/docs/specification/' },
    ],
  },
  cta: {
    title: 'Instalacja, pierwsza zmiana i jej cofnięcie',
    text: 'Instrukcja instalacji Nurt, wprowadzenia pierwszej zmiany, sprawdzenia raportu i wycofania zmiany jednym poleceniem.',
    primary: 'Zainstaluj Danaco Nurt',
    secondary: 'Przeczytaj pierwsze kroki',
  },
};

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
