---
command: remote.run
group: remote
summary: Uruchamia program języka na innym hoście i zwraca jego rekordy.
since: 0.1.6
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/remote.run.md -->
<!-- Responsibility:   Documents remote.run.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# remote.run

<a id="synopsis"></a>

## Składnia

```text
remote.run <host> <program> [name: value]...
```

<a id="description"></a>

## Opis

`remote.run` uruchamia program języka na innym hoście i zwraca rekordy jego wyniku, tak że potok odczytuje odpowiedź innego komputera tak samo jak lokalną. Polecenie zastępuje `Invoke-Command` i `Enter-PSSession` dla programów Nurt i nie wymaga PowerShell po żadnej ze stron.

Zdalny host uruchamia `nurt serve`, serwer JSON-RPC silnika. Program trafia do niego jako ciąg znaków komunikatu JSON, więc nie dotyka go cytowanie powłoki, a odpowiedź jest odczytywana ze standardowego wyjścia serwera. `via: ssh` (domyślnie) uruchamia program `ssh` systemu z `BatchMode`: nie zadaje pytań, więc loguje klucz z agenta albo z `identity`, a klucz nieznanego hosta jest odrzucany, chyba że `accept_new_host` ma wartość true. `via: winrm` wysyła komunikaty WS-Management przez HTTPS na port 5986 hosta z systemem Windows i loguje się przez `user` i `password` za pomocą NTLM (`auth: ntlm`) albo Basic (`auth: basic`), albo biletem Kerberos zalogowanego użytkownika (`auth: kerberos`, bez `user` i `password`). Z `tls: false` komunikaty idą przez HTTP na port 5985, zaszyfrowane kluczami NTLM albo Kerberos; komunikat nigdy nie jest wysyłany bez szyfrowania.

Wynikiem są rekordy zdalnego raportu. Program, który nie daje rekordów, na przykład zmiana, daje jeden rekord z hostem, statusem, rodzajem operacji, liczbą zmian i numerem wpisu zdalnego kosza.

Zmiany zdalnego programu trafiają do lokalnego wyniku razem z różnicą ich treści: zdalny silnik odpowiada pełnym raportem, a każdy zmieniony plik ma nazwę `ssh://<host>/<ścieżka>` (`winrm://<host>/<ścieżka>` przez WinRM), więc zmiana `/etc/app.conf` na `web01` jest widoczna jako `ssh://web01/etc/app.conf` z hunkami. Te ścieżki wskazują pliki innego hosta; reguły lokalnego raportu dla plików lokalnych (cel poza projektem, katalog systemowy) ich nie dotyczą.

To, co program zmienia, zapisuje w koszu zdalny silnik. Wywołanie jest więc przed uruchomieniem nazwane nieodwracalnym, a `undo` po stronie lokalnej go nie obejmuje: zmianę cofa się na tamtym hoście przez `remote.run "host" "undo"`. Z `dry: true` zdalny silnik uruchamia program jako podgląd, niczego nie zmienia, a wywołanie nie jest oznaczane.

Z `sandbox: true` (host Linux przez ssh) zdalny silnik wykonuje `run ["<nurt>", "--format", "json", "<program>"] sandbox: true`: silnik wskazany przez `nurt` uruchamia program w warstwie kopiowania przy zapisie `sb<N>`, każdy zapis programu, także jego dziennik i kosz, zostaje w warstwie, a pliki hosta się nie zmieniają. Wynik zawiera rekord tego uruchomienia i notatki zdalnego raportu. Gdy program coś zmienił, notatka `sandbox_pending` podaje warstwę i kolejne wywołania na hoście, na przykład dla `sb3`: `sandbox.changes sb3 diff: true` pokazuje zapisy, `sandbox.commit "sb3"` je stosuje, a `sandbox.discard "sb3"` je odrzuca. `approve_remote: true` zatwierdza także krytyczne polecenia programu wewnątrz warstwy. Wywołanie nie jest oznaczane jako nieodwracalne. `sandbox` z `via: winrm` albo z `dry: true` kończy się błędem `E_PARAM_CONFLICT`, a na hoście bez `nurt` program wewnątrz warstwy uruchamia także tymczasowy silnik, gdy `nurt` jest nazwą bez katalogu.

Hasło jest czytane z `password` albo z `NURT_REMOTE_PASSWORD` i jest maskowane w koszu i raporcie; użytkownik jest czytany z `user` albo z `NURT_REMOTE_USER`.

Host bez `nurt` otrzymuje przez ssh albo WinRM tymczasowy silnik. Parametr `engine` wybiera silnik:

| Wartość | Zachowanie | Połączenia |
|---|---|---|
| `auto` (domyślnie, klucz `remote.engine`) | zainstalowany `nurt`; gdy host go nie ma, tymczasowy silnik | 1 z `nurt`, 3 bez niego; Windows przez ssh: 2 z `nurt`, 6 bez niego; WinRM: 1 z `nurt`, 5 bez niego |
| `installed` | wyłącznie zainstalowany `nurt`; host bez niego kończy wywołanie błędem `E_EXTERNAL_FAILED` | 1 |
| `upload` | zawsze tymczasowy silnik | 3; Windows przez ssh: 5; WinRM: 4 |

Tymczasowym silnikiem jest plik z `engine_file` (program albo archiwum wydania `.tar.gz` lub `.zip`), gdy wywołanie go wskazuje; w przeciwnym razie uruchomiony `nurt`, gdy jest statyczną kompilacją (musl) dla celu hosta albo kompilacją dla systemu macOS lub Windows (MSVC) o tym samym celu, a w dalszej kolejności archiwum wydania `nurt-<wersja>-<cel>.tar.gz` (Windows: `.zip`) z katalogu `remote.engine_dir`, sprawdzone względem jego pliku `checksums.txt`, a przy `engine_download: true` (klucz `remote.engine_download`) archiwum wydania pobrane z wydań Nurta. Gdy katalog `remote.engine_dir` zawiera `checksums.txt.asc`, a program `gpg` jest zainstalowany, podpis jest sprawdzany kluczem wydania, a nieprawidłowy podpis odrzuca archiwum; w przeciwnym razie znacznik silnika podaje `signature=unverified`. Wpis archiwum `.zip`, którego ścieżka wychodzi poza archiwum, oraz silnik będący dowiązaniem symbolicznym są odrzucane. Obsługiwane są systemy Linux na `x86_64` i `aarch64`, macOS na `x86_64` i `arm64` oraz Windows na `x86_64` i `ARM64`. Silnik trafia w postaci skompresowanej przez standardowe wejście `ssh` do nowego katalogu `nurt-rpc.*` konta z prawami 0700 w pierwszym z miejsc `TMPDIR`, `/tmp`, katalog domowy i `XDG_RUNTIME_DIR`, które pozwala na zapis, ma wolne miejsce na silnik i pozwala uruchamiać programy (bez montowania z `noexec`); host bez takiego miejsca kończy wywołanie błędem `E_EXTERNAL_FAILED` (`engine_no_place`). Host podaje jego sumę SHA-256, a silnik różny od wysłanego kończy wywołanie błędem `E_HASH_MISMATCH` i zostaje usunięty. Katalog znika po zakończeniu pracy silnika, a po błędzie lub anulowaniu usuwa go osobne połączenie; każde przesłanie usuwa też porzucone katalogi starsze niż `remote.stale_after`.

Host Windows jest rozpoznawany, gdy jego powłoka logowania, `cmd.exe` albo PowerShell serwera OpenSSH dla Windows, nie znajduje `sh`. Sonda, przesłanie i sprzątanie działają tam jako skrypty PowerShell: wiersz polecenia zawiera tylko krótki skrypt startowy w `-EncodedCommand`, który obie powłoki przekazują bez zmian, a skrypt fazy trafia przez standardowe wejście. Sonda podaje `PROCESSOR_ARCHITECTURE` (`AMD64` daje `x86_64-pc-windows-msvc`, `ARM64` daje `aarch64-pc-windows-msvc`). Silnik zostaje rozpakowany do `nurt.exe` w nowym katalogu `nurt-rpc.<guid>` w `%TEMP%` albo w `%ProgramData%`, gdy ścieżka `%TEMP%` zawiera spację lub inny znak niż litery, cyfry, `.`, `_` i `-`; nowa lista dostępu bez reguł dziedziczonych pozostawia dostęp wyłącznie kontu, a silnik w katalogu z inną regułą dostępu kończy wywołanie błędem `E_PERMISSION` (`upload_mode`). Silnik jest uruchamiany przez swoją ścieżkę, a po każdym uruchomieniu osobne połączenie usuwa katalog. Katalogiem stanu jest `%LOCALAPPDATA%\Nurt`, tak jak dla zainstalowanego silnika. Host, który odmawia uruchomienia silnika (AppLocker, Windows Defender Application Control albo program antywirusowy), kończy wywołanie błędem `E_PERMISSION` (`execution_blocked`).

`engine_download: true` pobiera programem `curl` pliki `nurt-<wersja>-<cel>.<rozszerzenie>`, `checksums.txt` i `checksums.txt.asc` bieżącej wersji spod adresu `<baza>/download/v<wersja>/`; `<baza>` to zmienna `NURT_RELEASES_URL`, domyślnie `https://github.com/DanacoOfficial/danaco-nurt/releases`, i może być adresem `file://` lokalnej kopii. Program `gpg` sprawdza podpis `checksums.txt` we własnym tymczasowym katalogu domowym, który zawiera wyłącznie klucz wydania, a następnie suma SHA-256 archiwum jest porównywana z `checksums.txt`; tryb bez sprawdzenia nie istnieje. Pliki pozostają w `remote-engines/<wersja>/<cel>/` lokalnego katalogu stanu i przy następnym wywołaniu są sprawdzane ponownie zamiast pobierane. Bez parametru i klucza po stronie lokalnej nie powstaje żadne połączenie sieciowe.

Przez WinRM (`via: winrm`) hostem jest Windows. Sonda, przesłanie i sprzątanie to te same skrypty PowerShell co dla hosta Windows przez ssh, uruchamiane jako polecenia `cmd.exe`; ich wejście przechodzi przez potok, a skompresowany silnik trafia w komunikatach po 192 KiB (256 KiB w base64), poniżej domyślnej granicy 500 KiB usługi WinRM (`MaxEnvelopeSizekb`). Silnik zostaje rozpakowany do `nurt.exe` w nowym katalogu `nurt-rpc.<guid>` w `%TEMP%` z dostępem wyłącznie dla konta, jego suma SHA-256 jest porównywana z wysłanym silnikiem, silnik obsługuje sesję przez konsolę, tak jak zainstalowany silnik, a po każdym uruchomieniu osobne polecenie usuwa katalog. Komunikat zakończony błędem kończy polecenie na hoście; katalog, który może po nim pozostać, usuwa następne przesłanie po upływie `remote.stale_after`. Host, który odpowiada przez WinRM jako inny system niż Windows, kończy wywołanie błędem `E_UNSUPPORTED` (`engine_target`).

Dziennik i kosz tymczasowego silnika leżą w katalogu stanu konta na hoście (`$XDG_STATE_HOME/nurt` albo `~/.local/state/nurt`, w ostateczności `~/.nurt`), tak jak dziennik i kosz zainstalowanego silnika, dzięki czemu `remote.run "<host>" "undo <N>"` cofa jego zmiany później. Raport zawiera znacznik `remote:<host>#engine` z celem, wersją, źródłem (`engine_file`, `self`, `engine_dir` albo `engine_download`), dla archiwum wydania wynikiem sprawdzenia podpisu (`signature=verified` albo `signature=unverified`), sumą SHA-256, rozmiarem, użyciem pamięci podręcznej (`off`, `hit`, `stored`, `not_stored`, `refused:<przyczyna>`), katalogiem stanu i gotowym wywołaniem, które cofa operację na hoście.

`engine_cache: user` (klucz `remote.engine_cache`) zachowuje tymczasowy silnik w pamięci podręcznej konta na hoście, `$HOME/.cache/nurt-remote/<wersja>-<cel>/nurt` (macOS: `$HOME/Library/Caches/nurt-remote`; Windows: `%LOCALAPPDATA%\nurt-remote\<wersja>-<cel>\nurt.exe`, z dostępem wyłącznie dla konta). Katalog pamięci podręcznej, wpis i plik należą do konta, mają tryb 0700 i nie są dowiązaniami symbolicznymi. Przed każdym użyciem host porównuje sumę SHA-256 zapisanego pliku z silnikiem wywołania i kopiuje go do nowego katalogu `nurt-rpc.*`, więc nic nie jest przesyłane; wpis o innej sumie jest usuwany, a silnik zostaje przesłany i zapisany ponownie. Pamięć podręczna będąca dowiązaniem symbolicznym albo o innym trybie nie jest używana ani zapisywana (`cache=refused:link` albo `cache=refused:mode`). Po zapisie pamięć podręczna zachowuje dwa ostatnio używane wpisy i usuwa wpisy nieużywane dłużej niż 30 dni. Pamięć podręczna nie jest instalacją: nie zmienia `PATH` i nie tworzy usług. Z pamięcią podręczną wywołanie wobec hosta bez `nurt` wymaga czterech połączeń, gdy zapisuje silnik, i trzech, gdy go znajduje.

`remote_session` nazywa sesję na hoście: silnik otwiera ją w `initialize`, dzięki czemu `undo` i `history` na hoście obejmują wyłącznie operacje tej sesji.

`approve_remote: true` zatwierdza polecenia krytyczne programu na hoście, na przykład `erase`; zatwierdzenie lokalnego wywołania nie jest przekazywane.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `host` | `text` | wymagany | Nazwa lub adres hosta. |
| `program` | `text` | wymagany | Program języka, który zdalny silnik uruchamia, jako tekst. |
| `dry` | `bool` | `false` | Zdalny silnik wykonuje podgląd programu zamiast jego uruchomienia. |
| `sandbox` | `bool` | `false` | Uruchamia program w warstwie kopiowania przy zapisie sb<N> hosta Linux przez ssh: jego zapisy czekają w warstwie do sandbox.commit na tamtym hoście. |
| `via` | `enum(ssh\|winrm)` | `ssh` | Transport: program ssh systemu albo WinRM. |
| `user` | `text` | brak | Konto na hoście; NURT_REMOTE_USER, gdy pominięte; dla ssh konto logowania, gdy pominięto oba. |
| `password` | `text` | brak | Hasło dla WinRM; maskowane w koszu i raporcie; NURT_REMOTE_PASSWORD, gdy pominięte. ssh nie pyta o hasło: użyj klucza. |
| `domain` | `text` | brak | Domena konta dla WinRM; pusta dla konta lokalnego. |
| `auth` | `enum(ntlm\|kerberos\|basic)` | `ntlm` | Uwierzytelnienie WinRM: NTLM, bilet Kerberos zalogowanego użytkownika bez nazwy i hasła albo Basic, gdy usługa na to pozwala. |
| `port` | `int` | brak | Port; gdy pominięty: 22 dla ssh, 5986 dla WinRM i 5985 dla WinRM z tls: false. |
| `identity` | `text` | brak | Plik klucza prywatnego dla ssh; klucze agenta i użytkownika, gdy pominięty. |
| `tls` | `bool` | `true` | Łączy z WinRM przez HTTPS; false używa HTTP z komunikatami szyfrowanymi kluczami NTLM albo Kerberos i jest odrzucane dla Basic. |
| `verify_tls` | `bool` | `true` | Weryfikuje certyfikat usługi WinRM. |
| `accept_new_host` | `bool` | `false` | Przy pierwszym połączeniu wpisuje klucz nieznanego hosta ssh do known_hosts. |
| `nurt` | `text` | `"nurt"` | Program silnika na zdalnym hoście. |
| `engine` | `enum(auto\|installed\|upload)` | brak | Silnik na hoście: zainstalowany nurt, a przy jego braku przesłany tymczasowy silnik (auto); wyłącznie zainstalowany nurt; zawsze tymczasowy silnik (upload). Klucz remote.engine, gdy pominięty; domyślnie auto. |
| `engine_file` | `path` | brak | Lokalny plik tymczasowego silnika: program albo archiwum wydania .tar.gz lub .zip; uruchomiony nurt, archiwa z remote.engine_dir albo pobranie przez engine_download, gdy pominięty. |
| `engine_download` | `bool` | brak | Pobiera programem curl archiwum wydania bieżącej wersji dla hosta spod NURT_RELEASES_URL, sprawdza programem gpg podpis checksums.txt kluczem wydania i przesyła silnik; nigdy bez prawidłowego podpisu. Klucz remote.engine_download, gdy pominięty; domyślnie false. |
| `transfer_wait` | `duration` | `5m` | Czas na sondę hosta i przesłanie tymczasowego silnika. |
| `approve_remote` | `bool` | `false` | Zatwierdza polecenia krytyczne programu na hoście; zatwierdzenie lokalnego wywołania nie jest przekazywane. |
| `engine_cache` | `enum(none\|user)` | brak | Zachowuje tymczasowy silnik w pamięci podręcznej konta na hoście i używa go ponownie po sprawdzeniu sumy SHA-256 (user) albo przesyła go przy każdym wywołaniu (none). Klucz remote.engine_cache, gdy pominięty; domyślnie none. |
| `remote_session` | `text` | brak | Nazwa sesji na hoście, dzięki której undo i history na hoście obejmują wyłącznie operacje tej sesji; najwyżej 128 liter, cyfr oraz znaków ., _, - i :. |
| `wait` | `duration` | `2m` | Czas oczekiwania na zdalny program. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Forma | Wejście | Wyjście |
|---|---|---|
| default | `none` | `any` |

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `change` |
| Skutek | `external` |
| Odwracalność | `irreversible` |
| Implementacja | `builtin` |
| Warunki odwracalności | Zdalny silnik zapisuje własne zmiany w koszu: cofnij je na tamtym hoście przez remote.run i undo. Z dry zdalny silnik tylko robi podgląd programu i niczego nie zmienia. |
| External use | `system_program`: `ssh`; Przez ssh albo WinRM program uruchamia `nurt serve` na zdalnym hoście, zainstalowany albo tymczasowy silnik przesłany na czas wywołania; engine_download wymaga programów curl i gpg. |

<a id="examples"></a>

## Przykłady

Odczyt dysków serwera z systemem Linux.

```nurt example
remote.run "web01" "disks" user: "deploy"
```

Podgląd zmiany na serwerze przed jej wykonaniem.

```nurt example
remote.run "web01" "sysctl.set \"vm.swappiness\" \"10\"" dry: true
```

Odczyt usług hosta z systemem Windows przez WinRM.

```nurt example
remote.run "win01" "services" via: winrm user: "admin" domain: "CORP"
```

Cofnięcie ostatniej zmiany na hoście.

```nurt example
remote.run "web01" "undo"
```

Uruchomienie programu na hoście bez `nurt` z tymczasowym silnikiem z archiwum wydania.

```nurt example
remote.run "edge01" "disks" engine: upload engine_file: "/srv/releases/nurt-0.1.14-aarch64-unknown-linux-musl.tar.gz"
```

Zachowanie tymczasowego silnika na hoście, aby kolejne wywołania niczego nie przesyłały.

```nurt example
remote.run "edge01" "disks" engine: upload engine_cache: user
```

Uruchomienie programu przez ssh na hoście Windows bez `nurt` z silnikiem z archiwum wydania.

```nurt example
remote.run "win01" "services" engine: upload engine_file: "/srv/releases/nurt-0.1.14-x86_64-pc-windows-msvc.zip"
```

Pobranie podpisanego archiwum wydania dla hosta bez `nurt` i przesłanie go.

```nurt example
remote.run "edge02" "disks" engine: upload engine_download: true
```

Uruchomienie programu przez WinRM na hoście Windows bez `nurt` z tymczasowym silnikiem.

```nurt example
remote.run "win02" "services" via: winrm user: "admin" engine: upload engine_file: "/srv/releases/nurt-0.1.14-x86_64-pc-windows-msvc.zip"
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_MISSING_PARAM` | Brakuje `host` lub `program` albo WinRM nie ma użytkownika lub hasła. | Podaj parametr lub ustaw zmienną. |
| `E_INVALID_VALUE` | Host, użytkownik, port, transport lub nazwa sesji zdalnej jest nieprawidłowa. | Odczytaj komunikat. |
| `E_EXTERNAL_MISSING` | `ssh` nie jest zainstalowany; brak tymczasowego silnika dla celu hosta (`engine_not_available`); hostowi brakuje programu potrzebnego do przesłania (`remote_tool_missing`); `engine_download` wymaga programu `curl` (`curl_missing`) albo `gpg` (`gpg_missing`). | Zainstaluj klienta OpenSSH albo użyj `via: winrm`; podaj `engine_file`, `remote.engine_dir` albo `engine_download: true` lub zainstaluj `nurt` na hoście; zainstaluj `curl` i `gpg`. |
| `E_UNSUPPORTED` | Żadna kompilacja silnika nie działa na hoście albo host osiągnięty przez WinRM nie jest hostem Windows (`engine_target`). | Zainstaluj `nurt` na hoście albo użyj `via: ssh`. |
| `E_HASH_MISMATCH` | Silnik na hoście albo archiwum wydania różni się od oczekiwanego (`upload_corrupted`) albo podpis `checksums.txt` nie jest prawidłowym podpisem klucza wydania (`signature_invalid`). | Powtórz wywołanie; sprawdź archiwum, `checksums.txt` i `checksums.txt.asc`. |
| `E_PERMISSION` | Host odrzucił logowanie; przesłany silnik nie ma praw 0700 albo, w systemie Windows, jego katalog ma inną regułę dostępu niż reguła konta (`upload_mode`); konto nie ma zapisywalnego katalogu domowego na dziennik i kosz (`remote_state_dir_unwritable`); Windows odmówił uruchomienia silnika (`execution_blocked`). | Użyj klucza (`identity`) albo sprawdź `user`, `password` i `domain`; zapewnij kontu zapisywalny katalog domowy; dopuść silnik w zasadach AppLocker, Application Control lub programu antywirusowego albo zainstaluj `nurt` na hoście. |
| `E_NETWORK` | Host jest nieosiągalny, klucz hosta jest nieznany, uzgadnianie TLS się nie powiodło albo pliku wydania nie da się pobrać (`download_failed`, szczegół `url`). | Sprawdź host i port; zobacz `accept_new_host` i `verify_tls`; sprawdź `NURT_RELEASES_URL`. |
| `E_TIMEOUT` | Zdalny program nie zakończył się w czasie `wait`. | Zwiększ `wait`. |
| `E_EXTERNAL_FAILED` | Zdalnego silnika brak, odrzucił rozmowę albo program tam się nie powiódł; komunikat podaje zdalny kod błędu. Host nie ma miejsca na tymczasowy silnik (`engine_no_place`). | Zainstaluj `nurt` na hoście, zwolnij tam miejsce albo popraw program. |

<a id="related"></a>

## Powiązane

`remote.exec` uruchamia wiersz poleceń hosta i działa tam, gdzie nie zainstalowano silnika; polecenia grup `hyperv` i `iis` uruchamia się na hoście z systemem Windows przez `remote.run`, na przykład `remote.run "win01" "vm.list" via: winrm user: "admin"`.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
