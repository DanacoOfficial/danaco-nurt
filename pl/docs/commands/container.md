---
command: container
group: administration
summary: Uruchamia, zatrzymuje, tworzy i usuwa kontenery, wolumeny i obrazy Dockera lub Podmana oraz oddaje usunięte.
since: 0.1.16
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/container.md -->
<!-- Responsibility:   Documents container. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-30 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# container

<a id="synopsis"></a>

## Składnia

```text
container action: <enum(start|stop|run|remove|volume_remove|image_remove|restore)> [name: value]...
```

<a id="description"></a>

## Opis

`container` steruje Dockerem lub Podmanem bez powłoki: `runtime: auto` wybiera Dockera, gdy jest zainstalowany, w przeciwnym razie Podmana. `start` i `stop` zmieniają stan kontenera, `run` tworzy i uruchamia kontener z obrazu (`options` trafiają przed obraz, a `command` po nim, po jednym argumencie), a `remove`, `volume_remove` i `image_remove` usuwają kontener, wolumen albo obraz. Usunięcie działającego kontenera wymaga `force: true`.

Usunięcie zachowuje kopię w `container-undo/<id>` katalogu stanu, czytelną tylko dla konta, zanim cokolwiek usunie. Dla kontenera jest to wynik `inspect`, który `restore` zamienia z powrotem na opcje `create`, oraz prywatny obraz zrobiony przez `commit`, który zawiera jego warstwę zapisu. Dla wolumenu jest to archiwum tar zawartości z właścicielami i trybami; gdy konto nie może odczytać katalogu wolumenu, jak przy Dockerze bez uprawnień administratora, archiwum daje sam Docker przez kontener, który jest tworzony i nigdy nie uruchamiany; dla obrazu wynik `save` ze znacznikami. `undo` uruchamia `restore` kopii, który tworzy obiekt na nowo i uruchamia kontener, który działał; odmawia, gdy obiekt o tej nazwie znów istnieje. `redo` usuwa go ponownie z nową kopią. `undo` polecenia `start` to `stop` i odwrotnie, a `undo` polecenia `run` usuwa kontener.

To, czego kopia nie przywróci, jest nazywane przed wykonaniem, w podglądzie, i zapisywane jako nieodwracalne. Dla kontenera są to urządzenia, limity, ulimity, sysctl, sprawdzenia kondycji, linki, opcje bezpieczeństwa i kilka sieci; dla wolumenu sterownik inny niż `local`, zawartość powyżej `container.volume_copy_max` (1 GiB) i zawartość nieczytelna dla konta, gdy przekracza `container.volume_stream_max` (256 MiB) albo nie ma żadnego lokalnego obrazu (spróbuj `privilege: elevated`); dla obrazu rozmiar powyżej `container.image_copy_max` (2 GiB); a dla wszystkich przypadek, w którym silnik nie ma katalogu stanu. Usunięcie mimo to się wykonuje, bo o nie poproszono. Odtworzony kontener jest nowy: jego procesy, pamięć i otwarte połączenia nie wracają, a startuje z prywatnego obrazu, który zawiera warstwę zapisu.

Wynik `inspect` kontenera może zawierać hasła w jego środowisku. Pozostaje w katalogu stanu z trybem 0600 i nigdy nie jest pokazywany, zapisywany w dzienniku ani zwracany.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `action` | `enum(start\|stop\|run\|remove\|volume_remove\|image_remove\|restore)` | wymagany | Zmiana do wykonania: uruchomienie lub zatrzymanie kontenera, uruchomienie nowego z obrazu, usunięcie kontenera, wolumenu albo obrazu, albo przywrócenie tego, co takie usunięcie zachowało. |
| `name` | `text` | brak | Nazwa kontenera, wolumenu albo obrazu do zmiany; dla run nazwa nowego kontenera. Nieużywana przez restore. |
| `runtime` | `enum(auto\|docker\|podman)` | `auto` | Program uruchamiający kontenery; auto wybiera docker, gdy jest zainstalowany, w przeciwnym razie podman. |
| `image` | `text` | brak | Obraz kontenera do uruchomienia. |
| `options` | `list<text>` | brak | Opcje uruchomienia, przed obrazem, na przykład ["--publish", "8080:80"]; każdy element to jeden argument i żadna powłoka ich nie czyta. Są częścią tekstu programu, więc nie podawaj tu hasła. |
| `command` | `list<text>` | brak | Polecenie i argumenty kontenera do uruchomienia, po obrazie. |
| `force` | `bool` | `false` | Z remove: najpierw zatrzymuje działający kontener i oddaje go działającym. |
| `id` | `text` | brak | Identyfikator kopii do przywrócenia, jak w stanie wpisu (copy=<id>). |

<a id="input-and-output"></a>

## Wejście i wyjście

| Forma | Wejście | Wyjście |
|---|---|---|
| default | `none` | `effect` |

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `change` |
| Skutek | `external` |
| Odwracalność | `reversible_if_preserved` |
| Implementacja | `system_program` |
| Warunki odwracalności | start i stop są cofane akcją przeciwną, a run usunięciem kontenera. Usunięcie zachowuje kopię w katalogu stanu, zanim cokolwiek usunie: konfigurację i warstwę zapisu kontenera, zawartość wolumenu, zapisany obraz ze znacznikami; undo tworzy obiekt na nowo z kopii i odmawia, gdy obiekt o tej nazwie znów istnieje. To, czego żadna kopia nie przywróci, jest nazywane w podglądzie i zapisywane jako nieodwracalne przed wykonaniem: urządzenia, limity, sprawdzenia kondycji i kilka sieci kontenera, wolumen ze sterownikiem innym niż local albo nieczytelny dla konta, obraz powyżej 2 GiB i uruchomienie bez katalogu stanu. Odtworzony kontener jest nowy: procesy, pamięć i połączenia nie wracają, a startuje z prywatnego obrazu, który zawiera warstwę zapisu. Konfiguracja kontenera może zawierać hasła w jego środowisku: pozostaje w katalogu stanu z trybem 0600 i nigdy nie jest pokazywana ani zapisywana w dzienniku. |
| External use | `system_program`: `docker`, `podman`; Środowisko kontenerów jest programem, który zmienia kontenery, wolumeny i obrazy. |

<a id="examples"></a>

## Przykłady

Uruchom kontener z obrazu i opublikuj port.

```nurt example
container action: run name: "web" image: "docker.io/library/nginx" options: ["--publish", "8080:80"]
```

Zatrzymaj kontener; `undo` uruchamia go ponownie.

```nurt example
container action: stop name: "web" runtime: podman
```

Usuń kontener, zachowując jego warstwę zapisu; `undo` tworzy go na nowo.

```nurt example
container action: remove name: "web" force: true
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_EXTERNAL_MISSING` | Nie jest zainstalowany ani Docker, ani Podman. | Zainstaluj środowisko kontenerów. |
| `E_NOT_FOUND` | Nie ma takiego kontenera do uruchomienia lub zatrzymania albo kopii do przywrócenia. | Sprawdź nazwę przez `docker ps -a`. |
| `E_IN_USE` | Kontener działa, a `force` nie jest ustawione. | Najpierw go zatrzymaj albo podaj `force: true`. |
| `E_EXISTS` | Kontener o tej nazwie istnieje. | Wybierz inną nazwę. |
| `E_LOG_CONFLICT` | Przywracanie trafia na obiekt o tej samej nazwie. | Usuń go lub zmień jego nazwę, potem przywróć. |
| `E_EXTERNAL_FAILED` | Środowisko odrzuciło polecenie; pokazana jest pierwsza część jego komunikatu. | Przeczytaj komunikat. |

<a id="related"></a>

## Powiązane

`start`, `stop` i `restart` obsługują usługi systemu, `undo` i `redo` cofają zmianę.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
