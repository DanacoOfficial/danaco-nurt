// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           website.src.data.home-page.pl
// Responsibility:   Content of the home page in Polish, a translation of the English content with the same structure.
// Dependencies:     website.src.data.home-page.types

import type { HomeContent } from './types';

export const homePl: HomeContent = {
  hero: {
    eyebrow: 'Powłoka poleceń i język',
    title: 'Każdą zmianę można cofnąć.',
    lead: 'Danaco Nurt to powłoka poleceń z własnym językiem do pracy z plikami, tekstem, dokumentami strukturalnymi, kodem źródłowym, kontrolą wersji, procesami i systemem operacyjnym. Programy to potoki typowanych rekordów, sprawdzane przed uruchomieniem i opisane raportem skutków. Zmiany w plikach trafiają do dziennika i można je przejrzeć oraz cofnąć.',
    note: 'Dla ludzi i agentów AI. Jedno narzędzie dla Linuksa, Windows i macOS.',
    sceneLabel: 'Znak Danaco Nurt ze szczotkowanego srebra i złota: szewron wstecz i szewron naprzód',
    sceneCaption: 'Wstecz i naprzód: zmiana i jej cofnięcie',
  },
  pillars: {
    eyebrow: 'Dlaczego Nurt',
    title: 'Powłoka, która odpowiada za to, co robi',
    cards: [
      { icon: 'undo-2', title: 'Cofanie jest częścią języka', text: 'Zmiany w plikach trafiają do dziennika. Przejrzenie operacji, jej cofnięcie i ponowienie są poleceniami języka.', path: '/product/journal-and-undo/', shell: false, program: 'history limit: 5\nundo 18' },
      { icon: 'scan-search', title: 'Sprawdzone przed uruchomieniem', text: 'Nazwy, parametry i typy są weryfikowane względem katalogu poleceń, zanim cokolwiek się zmieni. Błędy mają stabilny kod, położenie i poprawkę.', path: '/product/language/', shell: true, program: 'nurt check -e \'remove "/home/user/app/build"\'' },
      { icon: 'braces', title: 'Rekordy zamiast tekstu', text: 'Etapy wymieniają rekordy z nazwanymi polami (pliki, wiersze, dopasowania, procesy) zamiast nieustrukturyzowanego tekstu, więc potok nie zależy od formatu wyjścia narzędzia.', path: '/product/language/', shell: false, program: 'find "/home/user/app" glob: "**/*.go"\n  |> filter size > 1mb\n  |> sort size order: desc\n  |> first 5' },
      { icon: 'file-text', title: 'Raport z każdego uruchomienia', text: 'Każde uruchomienie zwraca raport skutków w postaci tekstu, JSON albo Markdown. Schemat raportu jest opublikowany w specyfikacji.', path: '/product/effect-reports/', shell: false, program: 'replace /oldName\\(/ "newName(" in: ["/home/user/app/src"] glob: "**/*.go"' },
      { icon: 'bot', title: 'Stworzony dla agentów AI', text: 'Ten sam silnik działa jako program wiersza poleceń, serwer Model Context Protocol, serwer JSON-RPC, serwer języka i biblioteka C.', path: '/product/ai-agents/', shell: true, program: 'nurt mcp --stdio\nnurt serve --stdio' },
      { icon: 'boxes', title: 'Jeden plik wykonywalny, nic do doinstalowania', text: 'Operacje na plikach, tekście, archiwach, dokumentach, kodzie, kontroli wersji, sieci i systemie są zaimplementowane w programie i nie wywołują zewnętrznych narzędzi.', path: '/product/platforms/', shell: false, program: 'git.status "/home/user/app"\narchive.list "/home/user/dl/data.zip"\nhttp.request "https://example.com/health" |> assert count: 1' },
      { icon: 'terminal', title: 'Uruchamia skrypty, które już masz', text: 'Ten sam plik wykonywalny uruchamia pliki wsadowe jako cmd, skrypty PowerShell jako pwsh, programy JavaScript jako node i pakiety npm jako npm, bez PowerShell, .NET i Node.js. Zmiany plików wsadowych, skryptów PowerShell i instalacji npm trafiają do dziennika.', path: '/product/features/', shell: true, program: 'pwsh -Command "Remove-Item /tmp/x.txt"\nnurt undo' },
    ],
  },
  statement: {
    eyebrow: 'Twórca',
    quote: 'Nie chciałem kolejnej powłoki. Chciałem języka stworzonego dla epoki AI. Języka, który daje pełną świadomość zmian przed ich wykonaniem, pełną przejrzystość po ich wykonaniu i pełną kontrolę nad cofnięciem każdej z nich. Kiedy nie znalazłem takiego rozwiązania, zaprojektowałem je od podstaw.',
    role: 'twórca Danaco Nurt',
  },
  how: {
    eyebrow: 'Jak to działa',
    title: 'Napisz potok. Przeczytaj raport. W razie potrzeby cofnij.',
    lead: 'Program to potok etapów połączonych operatorem potoku. Każdy etap przyjmuje rekordy i zwraca rekordy.',
    programTitle: 'nurt: 20 największych plików Go zmienionych w ciągu ostatniej doby',
    program: 'find "/home/user/project" glob: "**/*.go"\n  |> filter size > 1mb and modified > ago(24h)\n  |> sort size order: desc\n  |> first 20',
    sessionTitle: 'nurt 0.1.6: zmiana trzech plików i jej cofnięcie',
    sessionReplay: 'Odtwórz ponownie',
    sessionCaption: 'Z sesji nurt 0.1.6: zamiana w trzech plikach i jej cofnięcie.',
    points: [
      { title: 'Sprawdzenie', text: 'Program jest analizowany i sprawdzany względem katalogu. Błąd w nazwie, parametrze lub typie zatrzymuje program, zanim cokolwiek się zmieni.' },
      { title: 'Uruchomienie', text: 'Etapy wymieniają typowane rekordy. Operacje są zaimplementowane w programie, na wszystkich trzech systemach.' },
      { title: 'Raport', text: 'Uruchomienie zwraca ustrukturyzowany raport skutków, w postaci tekstu, JSON albo Markdown.' },
      { title: 'Cofnięcie', text: 'Zmiany w plikach są w dzienniku. Przeglądanie, cofanie i ponawianie operacji to polecenia języka.' },
    ],
  },
  numbers: {
    eyebrow: 'W liczbach',
    title: 'Danaco Nurt w liczbach',
    lead: 'Rozmiar katalogu poleceń i przestrzeni roboczej oraz wyniki testów i porównania z gitem.',
  },
  ai: {
    eyebrow: 'Dla laboratoriów AI i silników agentowych',
    title: 'Jedno narzędzie, którego model się uczy, a silnik agentowy je uruchamia',
    lead: 'Danaco Nurt daje agentowi jedno narzędzie z opublikowaną definicją, programy sprawdzane przed uruchomieniem, ustrukturyzowane raporty i dziennik, który cofa zmianę. Laboratoria modeli otrzymują pakiety treningowe i benchmark zadań.',
    action: 'Co zyskują laboratoria AI i silniki agentowe',
    cards: [
      { icon: 'bot', title: 'Dla silników agentowych', text: 'Wywołanie narzędzia, serwer Model Context Protocol, serwer JSON-RPC oraz biblioteka C z wiązaniami, z kontrolą polityki i uprawnień.', path: '/ai/agent-engines/' },
      { icon: 'cpu', title: 'Dla laboratoriów modeli', text: 'Definicja narzędzia w ośmiu formatach po angielsku i po polsku, stabilne kody błędów z poprawkami i wersjonowane interfejsy.', path: '/ai/model-labs/' },
      { icon: 'database', title: 'Pakiety treningowe', text: 'Pary zadania i programu sprawdzone przez silnik, postać czatu i wywołań narzędzia, definicje narzędzia i korpus dokumentacji.', path: '/ai/training-packages/' },
      { icon: 'gauge', title: 'Benchmark zadań', text: '720 zadań w 12 dziedzinach, które porównują Danaco Nurt z bashem i PowerShellem jako narzędzie agenta.', path: '/ai/benchmark/' },
    ],
  },
  design: {
    eyebrow: 'Design',
    title: 'Wstecz w srebrze, naprzód w złocie',
    lead: 'Znak Danaco Nurt to dwa szewrony ustawione pod kątem nurtu: zmiana i jej cofnięcie. Identyfikacja jest opublikowana razem z plikami.',
    cards: [
      { icon: 'layers', title: 'Design Nurt', text: 'Idea znaku, jego konstrukcja, kolor, krój pisma i miejsce identyfikacji w produkcie.', path: '/design/overview/' },
      { icon: 'pen-line', title: 'Znak, kolor i krój pisma', text: 'Siatka, kąt i tony znaku, paleta ze współczynnikami kontrastu, krój pisma nazwy oraz warianty na każde tło.', path: '/design/mark-and-colour/' },
      { icon: 'download', title: 'Pliki identyfikacji', text: 'Księga identyfikacji, pliki wektorowe i rastrowe, ikony, specyfikacja druku i tokeny kolorów do pobrania.', path: '/design/identity/' },
    ],
  },
  quality: {
    eyebrow: 'Jakość',
    title: 'Przetestowane, porównane i zmierzone',
    lead: 'Strony o jakości podają, co jest testowane i porównywane, jak i z jakim wynikiem.',
    cards: [
      { icon: 'flask-conical', title: 'Testy', text: 'Zestaw testów przestrzeni roboczej, platformy, na których działa, i scenariusze na czystym systemie.', path: '/quality/testing/' },
      { icon: 'scale', title: 'Zgodność', text: 'Porównanie z gitem, specyfikacja i przypadki zgodności bindingów języków.', path: '/quality/conformance/' },
      { icon: 'gauge', title: 'Wydajność', text: 'Koszty dziennika, limity uruchomienia i benchmark zadań.', path: '/quality/performance/' },
      { icon: 'shield-check', title: 'Bezpieczeństwo i łańcuch dostaw', text: 'Zgłaszanie, biuletyny, polityka zależności, podpisane commity i podpisane sumy kontrolne wydań.', path: '/quality/supply-chain/' },
    ],
  },
  docs: {
    eyebrow: 'Dokumentacja',
    title: 'Strona dla każdego polecenia',
    lead: 'Przewodnik, książka kucharska z gotowymi programami, opis każdego polecenia i specyfikacja języka.',
    cards: [
      { icon: 'rocket', title: 'Przewodnik', text: 'Instalacja, pierwsze kroki, język, wiersz poleceń, raport skutków, dziennik i konfiguracja.', path: '/docs/guide/' },
      { icon: 'book-open', title: 'Książka kucharska', text: 'Gotowe programy do typowych zadań, od edycji wielu plików po administrację.', path: '/docs/cookbook/' },
      { icon: 'terminal', title: 'Polecenia', text: 'Jedna strona opisu dla każdego polecenia katalogu.', path: '/docs/commands/' },
      { icon: 'library', title: 'Specyfikacja', text: 'Język, drzewo składni, katalog, raport, dziennik, błędy i konfiguracja.', path: '/docs/specification/' },
    ],
  },
  cta: {
    title: 'Zainstaluj, zmień plik, cofnij zmianę',
    text: 'Zainstaluj plik wykonywalny, uruchom program, przeczytaj raport i cofnij zmianę.',
    primary: 'Zainstaluj Danaco Nurt',
    secondary: 'Przeczytaj pierwsze kroki',
  },
};
