---
title: Bezpieczeństwo
order: 12
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/site/security.md -->
<!-- Responsibility:   Security of Danaco Nurt: how to report a vulnerability and the guarantees of the console. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->
<a id="security"></a>

# Bezpieczeństwo

<a id="reporting-a-vulnerability"></a>

## Zgłaszanie podatności

Podejrzenia podatności zgłasza się e-mailem na adres `support@danaco-group.pl`, z tematem zaczynającym się od `[security] nurt`, a nie w publicznym zgłoszeniu. Politykę, zakres i czasy obsługi opisuje [SECURITY.md](https://github.com/DanacoOfficial/danaco-nurt/blob/main/SECURITY.md).

<a id="properties-of-the-shell"></a>

## Właściwości powłoki

| Właściwość | Opis |
|---|---|
| Sprawdzenie przed skutkiem | Nazwy, parametry i typy są walidowane względem katalogu, zanim nastąpi jakikolwiek skutek |
| Brak powłoki | Programy nie przechodzą przez powłokę; ścieżka jest jedną wartością i nie jest dzielona ani rozwijana |
| Jeden skutek na potok | Potok z więcej niż jednym etapem zmieniającym lub uruchamiającym jest odrzucany z `E_ONE_EFFECT`; każdy wiersz programu jest osobną operacją, a parametr wywołania `script: false` dopuszcza jedną |
| Raport | Każde uruchomienie zgłasza swoje cele, nietypowe skutki i skutki nieodwracalne |
| Kosz | Zmiany plików są zapisywane i można je cofnąć w granicach limitów retencji |
| Sekrety | Parametry oznaczone w katalogu jako `secret` są maskowane w koszu, raporcie i wypisywanych drzewach |
| Pliki projektu | Plik projektu nie może nadać sobie zaufania; klucze rozszerzające zaufanie są w `.nurt.toml` ignorowane |

<a id="privilege-elevation"></a>

## Podniesienie uprawnień

Wywołanie może zażądać uprawnień administratora parametrem wywołania `privilege` (`account`, `elevated`, `auto`) oraz innego konta przez `as_user`. Nurt nie stosuje własnej polityki: decyzja należy do silnika osadzającego, który ustawia `privilege.allowed = false`, aby odrzucić `elevated` i `auto` z `E_PRIVILEGE` i przyczyną `disabled_by_configuration`. Plik projektu nie może ustawiać `privilege.*`.

| Backend | Sposób działania |
|---|---|
| `self` | proces już jest administratorem; operacja działa w tym samym procesie |
| `sudo`, `doas`, `run0` | `nurt elevated-exec` jest uruchamiany z uprawnieniami administratora i odczytuje jedno żądanie w formacie żądania protokołu ze standardowego wejścia; nie jest budowany żaden tekst powłoki i nie jest pytane o hasło (`-n`, `nopass`, `--no-ask-password`) |
| `broker` | usługa podnoszenia uprawnień systemu Windows, `NurtElevation`, którą administrator instaluje dla wskazanych kont; uruchamia `nurt elevated-exec` z podniesionym tokenem konta, które o to poprosiło, bez pytania Kontroli konta użytkownika; w innych systemach jest zgłaszana jako `not_installed` |

Kolejność i zestaw backendów pochodzą z `privilege.backends`. Kontrola dostępu jest tą z systemu operacyjnego: konto, które może uruchamiać `nurt` przez `sudo`, `doas` lub `run0`, jest równoważne administratorowi, tak jak w przypadku tych programów. Podniesiony proces odmawia działania, jeśli jego tożsamość nie jest administratorem (lub kontem wskazanym przez `as_user`), zapisuje swój wpis kosza w koszu konta, które o to poprosiło, z uprawnieniami tego konta (w Linuksie przez tożsamość systemu plików wątku, w macOS przez deskryptory, które są sprawdzane i przekazywane kontu przez `fchown` przed zapisem czegokolwiek; w Windows jest to to samo konto), i zwraca raport, który zawiera `elevated: true` oraz `backend`.

<a id="the-elevation-service-of-windows"></a>

### Usługa podnoszenia uprawnień systemu Windows

Konsola administratora bez podniesionych uprawnień działa z tokenem ograniczonym. Polecenie `nurt service install --elevation`, wykonane raz w konsoli z podniesionymi uprawnieniami, instaluje usługę, która wykonuje pojedyncze żądania Nurt z pełnym tokenem tego samego konta. Instalacja jest taką samą decyzją jak reguła `NOPASSWD` programu `sudo`: każdy program działający jako wskazane konto może potem zlecić wykonanie żądania Nurt z prawami administratora. Dlatego instalatory Nurt nigdy nie instalują tej usługi, a konto, które ma być pytane za każdym razem, używa konsoli z podniesionymi uprawnieniami.

| Ograniczenie | Sposób zachowania |
|---|---|
| Kto może prosić | tylko konta wskazane podczas instalacji i tylko z tego komputera: stanowią listę dostępu potoku `\\.\pipe\nurt-elevation` i część konfiguracji usługi, którą zmienia wyłącznie administrator |
| Co otrzymuje konto | podniesiony token własnego logowania; konto, które nie jest administratorem komputera, jest odrzucane, a żadne żądanie nie działa jako `SYSTEM` |
| Które procesy mogą prosić | żaden proces o niskim poziomie integralności, z tokenem zastrzeżonym ani w kontenerze aplikacji |
| Co uruchamia usługa | własną kopię programu w katalogu programów, gdzie zapisuje wyłącznie administrator, z jednym argumentem `elevated-exec` |
| Komu ufa wywołujący | potokowi, którego właścicielem jest `SYSTEM`; potok innego programu pod tą samą nazwą jest odrzucany |

Żądanie nadal wymaga zgody w wywołaniu (`approve`), jest zapisywane w dzienniku konta z `elevated: true` i `backend: broker` oraz cofane poleceniem `undo` przez tę samą usługę.

Właściwości istotne dla polityki uprawnień programu hosta zwraca `nurt check`; zobacz [Integracja](integration.md).

<a id="copy-on-write-layers"></a>

## Warstwy kopiowania przy zapisie

`run` z `sandbox: true` uruchamia program w warstwie kopiowania przy zapisie w systemie Linux: jego zapisy trafiają do warstwy, a prawdziwe pliki zmieniają się dopiero wtedy, gdy `sandbox.commit` przeniesie wybrane zmiany przez kosz. Warstwa nie jest piaskownicą bezpieczeństwa. Chroni przed przypadkową zmianą plików przez program; nie zamyka wrogiego programu.

| Warstwa zapewnia | Warstwa nie zapewnia |
|---|---|
| zapisy, usunięcia i zmiany atrybutów trzymane z dala od prawdziwych plików do czasu zatwierdzenia | ochrony plików, które konto może czytać |
| własne przestrzenie nazw montowań, procesów oraz, przy `sandbox_net: block`, sieci | ochrony przed błędem jądra, osiągalnym z przestrzeni nazw użytkownika |
| ukryty katalog stanu Nurt, katalog uruchomieniowy konta, agent SSH i ścieżki z `sandbox.mask` | ochrony przed gniazdem usługi systemowej, które nie jest zamaskowane |
| filtr seccomp odmawiający ładowania modułów jądra, `bpf`, `io_uring` i nowych przestrzeni nazw | ochrony sieci przy `sandbox_net: log` lub `allow` |

Niezaufany kod uruchamia się w maszynie wirtualnej. Ucieczka z warstwy, która zmienia prawdziwy plik bez zatwierdzenia, jest zgłaszana jako podatność.

<a id="native-code-and-foreign-function-calls"></a>

## Kod natywny i wywołania funkcji obcych

Język nie ma polecenia, które ładuje bibliotekę i wywołuje jej funkcję, ani parametru, który wskazuje bibliotekę w programie. Powody wynikają z właściwości powłoki opisanych wyżej:

| Właściwość | Co zrobiłoby wywołanie dowolnej funkcji C |
|---|---|
| Sprawdzenie przed skutkiem | Katalog typuje każdy parametr, ale nic nie może sprawdzić sygnatury funkcji C względem jej biblioteki: błędny argument jest błędem pamięci silnika, a nie kodem błędu. |
| Raport | Skutek wywołania obcego jest nieznany silnikowi, więc raport nie mógłby wskazać jego celów. |
| Kosz | Funkcja obca zapisuje do pamięci, plików i urządzeń, których kosz nie widzi, więc nic nie dałoby się cofnąć. |
| Pliki projektu | Program albo plik projektu wybierałby kod uruchamiany w procesie silnika, a to uprawnienie, którego plik projektu nie może sam sobie nadać. |
| Brak powłoki | Proces silnika, który trzyma kosz i sesję, uruchamiałby kod, którego nie może ograniczyć. |

Najbliższe formy zachowujące te właściwości, od najbezpieczniejszej:

| Forma | Izolacja | Zgłaszane jako |
|---|---|---|
| Rozszerzenie WebAssembly | Piaskownica środowiska uruchomieniowego WebAssembly, nie warstwa kopiowania przy zapisie `run`; pliki wyłącznie przez wywołania hosta, w granicach `permissions`; zapisy przez kosz. | Polecenia rozszerzenia z planowanymi zmianami. |
| `run` z programem opakowującym bibliotekę | Osobny proces z limitami (`timeout`, `max_memory`) i wykrywaniem zmienianych plików. | Rekord `exec` i znalezione zmiany. |
| Biblioteka rozszerzenia natywnego ze stałym punktem wejścia `nurt_ext_run` | Proces silnika; dozwolone tylko z `ext.native = true`. | Polecenia rozszerzenia; polecenia z `writes` są odrzucane. |
| Rozszerzenie natywne z zadeklarowanym wiązaniem funkcji (`[stage.call]`) | Proces silnika; dozwolone tylko z `ext.native = true` i w kompilacji z funkcją `native`. | Polecenie będące skutkiem zewnętrznym, którego nie można cofnąć: raport wymienia je wśród skutków nieodwracalnych; zatwierdzenia wymaga tylko wtedy, gdy działa z podniesionymi uprawnieniami. |

Wiązanie deklaruje konto, które instaluje rozszerzenie, w manifeście `nurt-ext.toml`, i obejmuje stały zestaw typów: liczby całkowite, `bool`, `f64`, tekst przekazywany jako `const char *` albo jako wskaźnik i długość oraz wynik będący jednym z nich albo tekstem należącym do biblioteki. Nie ma struktur, funkcji zwrotnych, funkcji o zmiennej liczbie argumentów ani buforów wyjściowych. Sygnatura jest deklaracją konta: funkcja, która jej nie ma, jest wadą rozszerzenia, jak w każdym rozszerzeniu natywnym, dlatego forma jest domyślnie wyłączona, a każde wywołanie jest zgłaszane jako skutek nieodwracalny. Reguły wiązania opisuje [Rozszerzenia](../reference/extensions.md).

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
