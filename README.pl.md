<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           README.pl.md -->
<!-- Responsibility:   Presents Danaco Nurt in Polish on the first page of the public repository. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-24 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

<p align="right"><a href="README.md">English</a> · <b>Polski</b></p>

<a href="https://nurt.danaco-group.pl/pl/">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="gallery/hero-dark.pl.webp">
    <img src="gallery/hero-light.pl.webp" alt="Danaco Nurt: więcej możliwości, pełna kontrola nad zmianami" width="100%">
  </picture>
</a>

<h1 align="center">Więcej możliwości. Pełna kontrola nad zmianami.</h1>

<p align="center">
  Danaco Nurt to powłoka poleceń i język skryptowy dla systemów Linux, Windows i macOS.<br>
  Każdy program jest walidowany przed wykonaniem, a każda zarejestrowana zmiana plików może zostać wycofana.
</p>

<p align="center">
  <a href="https://nurt.danaco-group.pl/pl/"><b>Strona</b></a> ·
  <a href="https://nurt.danaco-group.pl/pl/docs/"><b>Dokumentacja</b></a> ·
  <a href="https://github.com/DanacoOfficial/danaco-nurt/releases/latest"><b>Pobierz 0.1.18</b></a> ·
  <a href="CHANGELOG.md"><b>Rejestr zmian</b></a>
</p>

## Instalacja jednym poleceniem

Linux i macOS:

```sh
curl -fsSL https://nurt.danaco-group.pl/install.sh | sh
```

Windows (PowerShell):

```powershell
irm https://nurt.danaco-group.pl/install.ps1 | iex
```

Kreator instalacji dla systemu Windows i archiwa dla każdego systemu zawiera [najnowsze wydanie](https://github.com/DanacoOfficial/danaco-nurt/releases/latest).

## Zmiana pliku i jej wycofanie

<a href="branding/video/film-full-control.mp4"><img src="branding/video/film-full-control.webp" width="100%" alt="Film: zmiana pliku, raport, historia i wycofanie"></a>

<p align="center"><a href="branding/video/film-full-control.mp4"><b>Film z lektorem angielskim</b></a> · <a href="branding/video/animation-undo.mp4">Animacja, 15 sekund</a></p>

## Nurt zmienia sposób, w jaki wykonuje się polecenia

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="gallery/steps-dark.pl.webp">
  <img src="gallery/steps-light.pl.webp" alt="Zwykła powłoka ma trzy kroki: polecenie, wykonanie, wynik. Danaco Nurt ma siedem: polecenie, analiza, walidacja, plan, wykonanie, raport, możliwość cofnięcia" width="100%">
</picture>

Zwykła powłoka wykonuje polecenie od razu, a skutki widać dopiero potem. Nurt najpierw sprawdza, co się stanie, potem wykonuje, a na końcu pokazuje zmiany i pozwala je cofnąć.

<a href="branding/video/film-execution-model.mp4"><img src="branding/video/film-execution-model.webp" width="100%" alt="Film: nowy model wykonywania poleceń"></a>

<p align="center"><a href="branding/video/film-execution-model.mp4"><b>Film z lektorem angielskim</b></a> · <a href="branding/video/animation-seven-steps.mp4">Animacja, 15 sekund</a></p>

## Pełna kontrola nad każdą zmianą

| | |
|---|---|
| **Wycofywanie zmian** | `history` wyświetla operacje, `undo` przywraca stan sprzed wybranej z nich, a `redo` stosuje ją ponownie |
| **Walidacja przed wykonaniem** | nazwy, parametry i typy są sprawdzane przed wprowadzeniem zmian |
| **Dane strukturalne zamiast tekstu** | polecenia przekazują rekordy z nazwanymi polami, bez parsowania tekstu |
| **Raport z każdej zmiany** | pliki, rozmiary i różnice w formacie tekstowym, JSON lub Markdown |
| **Przeznaczony dla agentów AI** | Model Context Protocol, JSON-RPC, serwer języka i biblioteka C na jednym silniku |
| **Jeden plik wykonywalny, bez zależności** | wbudowana obsługa Git, archiwów, HTTP, dokumentów i administracji systemem |
| **Zgodność z istniejącymi skryptami** | wykonuje skrypty PowerShell, cmd i Node.js, a w systemach Linux i macOS także bash, bez instalacji tych programów |

```text
find "/home/user/project" glob: "**/*.go"
  |> filter size > 1mb and modified > ago(24h)
  |> sort size order: desc
  |> first 20
```

## Bezpłatny dla każdego, także we własnym produkcie

Danaco Nurt jest bezpłatny do użytku prywatnego i komercyjnego. Niezmieniony program można dołączać do własnych produktów i usług, także płatnych, na przykład do silnika agentowego. Warunki zawiera [LICENSE.pl.md](LICENSE.pl.md); kod źródłowy silnika jest zamknięty.

Na początek: [przewodnik integracji](pl/docs/integrators/README.md), [przykłady dla platform agentowych](integrations/examples/README.md) oraz biblioteki dla [.NET](bindings/dotnet/README.md), [Go](bindings/go/README.md), [Java](bindings/java/README.md), [Node.js](bindings/node/README.md) i [Python](bindings/python/README.md).

## Wszystko o produkcie

| | |
|---|---|
| [Dokumentacja](pl/docs/README.md) | poradniki, opis poleceń i książka kucharska |
| [Specyfikacja](pl/spec/README.md) | język, raporty i schematy |
| [Identyfikacja](branding/README.md) | znak, ikony, wizualizacje i zasady użycia |
| [Benchmark](bench/README.md) | zadania dla agentów AI i ocena ich wyników |
| [Pakiety treningowe](https://nurt.danaco-group.pl/pl/ai/training-packages/) | dane dla modeli tworzących programy Nurt |
| [Wydania](https://github.com/DanacoOfficial/danaco-nurt/releases) | program, instalatory i wszystkie paczki materiałów |

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="branding/render/render-hero-front.png">
  <img src="branding/render/render-light-ground.png" alt="Znak Danaco Nurt" width="100%">
</picture>

## Kontakt

| | |
|---|---|
| **Pytania i pomysły** | [Dyskusje](https://github.com/DanacoOfficial/danaco-nurt/discussions) |
| **Problemy** | [Zgłoszenia](https://github.com/DanacoOfficial/danaco-nurt/issues) |
| **Zgłoszenia bezpieczeństwa** | [Zasady bezpieczeństwa](SECURITY.md) |
| **Licencje i współpraca** | [support@danaco-group.pl](mailto:support@danaco-group.pl) |

Wydania do wersji 0.1.14 włącznie zostały udostępnione na licencji Apache License 2.0 i pozostają na tej licencji.

Copyright © 2026 Dariusz Naharnowicz @Danaco Group. Wszelkie prawa zastrzeżone.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
