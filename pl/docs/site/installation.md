---
title: Instalacja
order: 2
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/site/installation.md -->
<!-- Responsibility:   Installation of Danaco Nurt: the executable for each operating system, the supported systems and the ways to install it. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-24 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->
<a id="installation"></a>

# Instalacja

Danaco Nurt to jeden plik wykonywalny dla każdego systemu operacyjnego: `nurt` w Linuksie i macOS, `nurt.exe` w Windows. Kompilacja musl dla Linuksa i kompilacja dla Windows nie mają zależności uruchomieniowych. Kompilacja glibc dla Linuksa dołącza dynamicznie biblioteki systemowe `libc.so.6`, `libm.so.6` i `libgcc_s.so.1`.

<a id="systems-and-archives"></a>

## Systemy i archiwa

Kod jest budowany i testowany w systemach z pierwszej tabeli. Druga tabela wymienia archiwa wydania 0.1.13.

| System | Architektury kodu | Archiwum wydania | Testy |
|---|---|---|---|
| Linux | x86_64, aarch64 | glibc i musl, każde dla x86_64 i aarch64 | ciągła integracja |
| Windows | x86_64, aarch64 | MSVC, x86_64 i aarch64 | ciągła integracja |
| macOS | x86_64, aarch64 | x86_64 i aarch64, od wersji 0.1.11 | ciągła integracja na środowiskach macOS |

| Cel archiwum | System |
|---|---|
| `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu` | Linux z glibc |
| `x86_64-unknown-linux-musl`, `aarch64-unknown-linux-musl` | Linux, statyczny plik wykonywalny |
| `x86_64-pc-windows-msvc`, `aarch64-pc-windows-msvc` | Windows 10 lub nowszy |
| `x86_64-apple-darwin`, `aarch64-apple-darwin` | macOS |

Program instalacyjny dla Windows wymaga Windows 10 w wersji 1809 (kompilacja 17763) lub nowszej i sprawdza to po uruchomieniu. `nurt.exe` jest budowany zestawem narzędzi Rusta, którego cele Windows obsługują Windows 10 i nowsze.

<a id="release-artifacts"></a>

## Artefakty wydania

| Kanał | Identyfikator | Stan |
|---|---|---|
| Wydanie GitHub | `github.com/DanacoOfficial/danaco-nurt` | archiwa i `checksums.txt` |
| Obraz kontenera | `ghcr.io/danacoofficial/nurt` | publikowany z każdym wydaniem |
| winget | `Danaco.Nurt` | zgłaszany po publikacji wydania; dostępny po przyjęciu pakietu przez Microsoft |
| apt, dnf | `nurt` | publikowane z każdym wydaniem |
| Homebrew, Scoop | `danacoofficial/nurt/nurt`, `danaco/nurt` | publikowane z każdym wydaniem |
| Chocolatey | `nurt` | zgłaszany z każdym wydaniem; wersja jest dostępna po przeglądzie |
| npm | `@danaco-nurt/nurt` | publikowany z każdym wydaniem |
| PyPI | `nurt` | publikowany z każdym wydaniem |
| NuGet (powiązanie biblioteki) | `Danaco.Nurt` | publikowane z każdym wydaniem |
| Maven (powiązanie biblioteki) | `pl.danaco-group:nurt` | publikowane z każdym wydaniem |

Każde wydanie publikuje sumy SHA-256 swoich artefaktów w pliku `checksums.txt` oraz odłączony podpis OpenPGP tego pliku w `checksums.txt.asc`. Wydania od 0.1.8 są podpisane kluczem o odcisku `F6F1 FF0D A87F DE26 E453  7B50 C54E D0C4 ED9C 0643`, a wydania od 0.1.0 do 0.1.7 kluczem o odcisku `5BEC C5F4 067A 8392 8961  8DB7 65E3 E606 1204 E0FC`. Instalatory `install.sh` i `install.ps1` weryfikują sumę, zanim umieszczą plik wykonywalny.

<a id="install-on-linux-and-macos"></a>

## Instalacja w Linuksie i macOS

```text
curl -fsSL https://nurt.danaco-group.pl/install.sh | sh
```

Skrypt instaluje `nurt` w `$HOME/.local/bin` i nie wymaga uprawnień. Obok `nurt` tworzy dowiązania symboliczne `sh`, `bash`, `pwsh`, `powershell`, `node`, `npm` i `npx` do niego (zob. sekcja „Praca bez bash, PowerShell, cmd i Node.js”); plik o jednej z tych nazw, który nie jest dowiązaniem do `nurt`, pozostaje bez zmian. Skrypt wymienia utworzone dowiązania i programy systemowe, które one zastępują, gdy katalog instalacji stoi w `PATH` przed nimi, jak zwykle `/usr/local/bin`. `--no-interpreter-links` nie tworzy dowiązań. W Linuksie pobiera archiwum glibc, którego plik wykonywalny ładuje także polecenia wbudowane bash (`enable -f`), i uruchamia go raz na próbę; system, który go nie uruchamia, oraz system z musl dostaje statyczne archiwum musl. `Add-Type` z kodem C# i obiekty .NET w PowerShell wymagają .NET SDK: gdy komputer go nie ma, skrypt pobiera bieżące wydanie o długim wsparciu skryptem instalacyjnym firmy Microsoft do `$HOME/.dotnet`, a uruchomiony jako root do `/usr/local/share/dotnet`. SDK jest częścią instalacji: gdy nie można go pobrać, skrypt kończy się błędem i niczego nie instaluje. `--no-dotnet` pomija SDK. Archiwum zawiera także składnik OpenSSL (zob. sekcja „Składnik OpenSSL”), który skrypt instaluje w `$HOME/.local/lib/nurt/openssl`, czyli w `lib/nurt/openssl` obok katalogu instalacji. Aby zainstalować w całym systemie, uruchom skrypt jako root z `--bin-dir /usr/local/bin`. Opcja `--public-key` weryfikuje podpis `checksums.txt` podanym kluczem publicznym; odciski kluczy podpisu podaje sekcja „Artefakty”.

<a id="install-on-windows"></a>

## Instalacja w Windows

```text
irm https://nurt.danaco-group.pl/install.ps1 | iex
```

Domyślnie skrypt instaluje program dla bieżącego użytkownika. `nurt.exe` trafia do `%LOCALAPPDATA%\Programs\Nurt\bin`, dokumentacja do `%LOCALAPPDATA%\Programs\Nurt\doc`, a katalog pliku wykonywalnego jest dodawany do `PATH` użytkownika. Uprawnienia administratora nie są potrzebne. `Add-Type` z kodem C# i obiekty .NET w PowerShell korzystają z zainstalowanego .NET SDK albo z .NET Framework, który zawiera Windows; gdy komputer nie ma żadnego z nich, skrypt pobiera .NET SDK skryptem instalacyjnym firmy Microsoft, a gdy pobieranie się nie powiedzie, niczego nie instaluje. `NURT_DOTNET=0` pomija SDK. Składnik OpenSSL trafia do folderu `openssl` obok `nurt.exe`.

Aby zainstalować dla wszystkich użytkowników, uruchom PowerShell przez „Uruchom jako administrator” i ustaw zakres przed wywołaniem:

```text
$env:NURT_SCOPE = 'machine'
irm https://nurt.danaco-group.pl/install.ps1 | iex
```

Zakres `machine` instaluje w `%ProgramFiles%\Nurt` i zmienia `PATH` komputera. Zmienna `NURT_INSTALL_DIR` wybiera inny katalog dla pliku wykonywalnego.

<a id="windows-setup"></a>

### Instalator systemu Windows

Każde wydanie zawiera kreator instalacji dla każdej architektury Windows, `nurt-<version>-<target>-setup.exe`, z celem `x86_64-pc-windows-msvc` lub `aarch64-pc-windows-msvc`. Plik zawiera archiwum programu z tego samego wydania, więc nie wymaga sieci. Kreator działa w systemie Windows 10 w wersji 1809 lub nowszej oraz w Windows 11; jego interfejs jest w języku angielskim i nie wymaga środowiska webowego.

1. Pobierz plik dla architektury komputera i sprawdź jego sumę względem `checksums.txt` wydania.
2. Uruchom plik. Odtwarzana jest krótka animacja; klawisz lub kliknięcie ją pomija.
3. Powitanie: kreator sprawdza wersję Windows, architekturę i wolne miejsce.
4. Licencja: tekst `LICENSE` i `NOTICE`; licencja nie wymaga akceptacji, a przycisk Next jest zawsze włączony.
5. Lokalizacja: wybierz „Only for me” (`%LOCALAPPDATA%\Programs\Nurt`, bez uprawnień administratora) lub „For all users of this PC” (`%ProgramFiles%\Nurt`; Windows prosi o zatwierdzenie administratora po rozpoczęciu instalacji) oraz folder `nurt.exe`.
6. Opcje: dodaj folder do `PATH`, zainstaluj dokumentację, utwórz skróty w menu Start, na pulpicie i na pasku szybkiego uruchamiania, dodaj profil Windows Terminal (opcjonalnie jako profil domyślny), dodaj uzupełnianie klawiszem Tab do PowerShell, zapisz pierwszy `nurt.toml` oraz „Use nurt in place of cmd, PowerShell and Node.js” (domyślnie wyłączone; `cmd`, `powershell`, `node` oraz pliki `.bat` i `.ps1` uruchamiają Nurt zamiast tych programów; przeznaczone dla komputera bez nich) z podopcją „Zastąp cmd.exe wszędzie” (domyślnie wyłączona, tylko dla wszystkich użytkowników).
7. Przegląd, następnie Install: kreator weryfikuje sumę SHA-256 osadzonego archiwum, kopiuje pliki i wprowadza zmiany. Błąd lub Cancel cofa wszystkie dotychczas wprowadzone zmiany.
8. Zakończenie: wybierz, czy otworzyć terminal i uruchomić `nurt` oraz czy pokazać dokumentację, a następnie zamknij kreator.

Każda zmiana jest zapisywana w dzienniku `setup-log.jsonl` w folderze instalacji (format `nurt-setup-log/1`). Program jest wymieniony w „Zainstalowane aplikacje”; jego wpis, skrót „Uninstall Danaco Nurt” i `uninstall.exe` w folderze instalacji odwracają dziennik i usuwają program, jego skróty, jego wpis w `PATH` i jego profil Windows Terminal. `nurt.toml` pozostaje, chyba że podano `--remove-config`. Ponowne uruchomienie instalatora na komputerze z zainstalowanym programem oferuje Repair (lub Update, gdy instalator zawiera inną wersję), Restore (gdy wcześniejsza aktualizacja zachowała poprzednią wersję) i Undo.

Aktualizacja do innej wersji przenosi całą wcześniejszą instalację do `backup\` w folderze instalacji, zanim umieści nową wersję, dzięki czemu folder zawiera potem dokładnie pliki nowej wersji i nic z wcześniejszej w nim nie zostaje. Zachowywana jest jedna poprzednia wersja. Restore w kreatorze albo `--restore-previous` zamienia obie wersje: poprzednia wraca, a nowsza czeka w `backup\`, więc drugie Restore do niej wraca. Undo usuwa `backup\` razem z programem. Folder, który program dzieli z innymi programami, nie zachowuje poprzedniej wersji; aktualizacja zastępuje tam pliki jeden po drugim.

Folder instalacji zawiera `bin\nurt.exe` z nazwami interpreterów, teksty produktu `README.md`, `CHANGELOG.md` i `SECURITY.md`, teksty licencji `LICENSE`, `NOTICE` i `THIRD-PARTY-NOTICES` (biblioteki zewnętrzne programu z ich licencjami), `uninstall.exe`, `nurt.ico`, `setup-log.jsonl` oraz, gdy wybrano dokumentację, `doc\` z tą dokumentacją. Folder o nazwie innej niż `bin`, który program dzieli z innymi programami, dostaje tylko `nurt.exe` i teksty licencji.

Tryb cichy instaluje bez okna:

```text
nurt-0.1.13-x86_64-pc-windows-msvc-setup.exe /S
nurt-0.1.13-x86_64-pc-windows-msvc-setup.exe /S --scope machine --terminal-profile --completions
nurt-0.1.13-x86_64-pc-windows-msvc-setup.exe /S --dir=D:\Tools\Nurt\bin --no-path
nurt-0.1.13-x86_64-pc-windows-msvc-setup.exe /S --undo
```

| Przełącznik | Skutek |
|---|---|
| `/S`, `--silent` | Bez okna; kod wyjścia zgłasza wynik. |
| `--scope user\|machine` | Dla bieżącego użytkownika (wartość domyślna) lub dla wszystkich użytkowników. |
| `--dir <path>`, `/D=<path>` | Folder `nurt.exe`. |
| `--no-path`, `--no-docs`, `--no-start-menu`, `--no-config` | Pomiń `PATH`, dokumentację, skróty menu Start lub `nurt.toml`. |
| `--desktop`, `--quick-launch` | Utwórz skrót na pulpicie lub na pasku szybkiego uruchamiania. |
| `--interpreters`, `--no-interpreters`, `--replace-cmd` | Używaj Nurt zamiast cmd, PowerShell i Node.js (nazwy interpreterów, `ComSpec` i typy plików; domyślnie wyłączone); pomiń je; zastąp `cmd.exe` wszędzie przez Image File Execution Options (tylko dla wszystkich użytkowników; włącza `--interpreters`). |
| `--terminal-profile`, `--terminal-default`, `--completions` | Dodaj profil Windows Terminal, ustaw go jako profil domyślny, dodaj uzupełnianie klawiszem Tab do PowerShell. |
| `--version <X.Y.Z>` | Zakończ niepowodzeniem, jeśli instalator nie zawiera tej wersji. |
| `--repair`, `--restore-previous`, `--undo`, `--remove-config` | Zainstaluj ponownie na istniejącej instalacji, przywróć poprzednią wersję zachowaną w `backup\`, odwróć dziennik, usuń także `nurt.toml`. |
| `--no-animation`, `--log <file>`, `-h` | Otwórz okno bez animacji, nazwij plik dziennika, wypisz sposób użycia. |

Kody wyjścia: 0 wykonano, 1 niepowodzenie i wycofanie zmian, 2 nieprawidłowe argumenty, 3 niespełnione wymagania, 4 odrzucone zatwierdzenie administratora.

Wydanie podpisuje `nurt.exe` i pliki instalatora podpisem Authenticode. Od wersji 0.1.6 podpisującym jest `CN=Danaco Holding Group Sp. z o.o.` (`packaging/release/danaco-nurt-codesign.pem`), a jego certyfikat wystawił urząd certyfikacji spółki, `CN=Danaco Holding Group Root CA` (`packaging/release/danaco-root-ca.pem`, ważny do 2046-12-03, SHA-256 `72:A6:A4:F3:70:53:47:0E:03:37:0D:1C:D7:E5:FA:E2:48:35:9A:65:44:56:82:A7:23:30:82:41:C2:D2:E6:D0`). Windows uzna podpis za zaufany dopiero po zainstalowaniu urzędu. Porównaj wartość SHA-256 z wynikiem `certutil -hashfile danaco-root-ca.pem SHA256`, a następnie jako administrator uruchom `copy danaco-root-ca.pem danaco-root-ca.cer` i `certutil -addstore Root danaco-root-ca.cer` albo zaimportuj plik do magazynu „Zaufane główne urzędy certyfikacji” (`certmgr.msc`). `Get-AuthenticodeSignature .\nurt.exe` zgłasza wtedy `Status` `Valid` i podpisującego `CN=Danaco Holding Group Sp. z o.o.`; w Linuksie i macOS `osslsigncode verify -CAfile packaging/release/danaco-root-ca.pem -in nurt.exe` zgłasza `Signature verification: ok`. Wydania od 0.1.1 do 0.1.5 są podpisane certyfikatem samopodpisanym `CN=Danaco Nurt` (`packaging/release/danaco-nurt-codesign-0.1.1-0.1.5.pem`); sprawdzaj je z tym plikiem jako `-CAfile`. Instalator nie może przypiąć `nurt` do paska zadań, ponieważ Windows nie ma do tego obsługiwanego interfejsu; przypnij skrót menu Start ręcznie. Pełny opis plików, dziennika i budowania znajduje się w `packaging/windows-installer/README.md` w repozytorium.

<a id="administrator-rights"></a>

### Uprawnienia administratora

`nurt.exe` nie żąda podniesienia uprawnień. Jego manifest deklaruje poziom wykonania `asInvoker`, więc program działa z uprawnieniami terminala, który go uruchamia. Operacje wymagające uprawnień administratora, takie jak `nurt service install`, zmiany w części komputerowej rejestru i zapisy do katalogów systemowych, działają w terminalu uruchomionym jako administrator. Manifest deklaruje także obsługę długich ścieżek i UTF-8 jako stronę kodową procesu.

<a id="the-openssl-component"></a>

## Składnik OpenSSL

Moduły `tls` i `https` programów Node.js, które wykonuje `nurt`, korzystają z OpenSSL 3.5.9, tak jak Node.js. OpenSSL jest osobną biblioteką i wymaganą częścią instalacji: każdy kanał umieszcza ją razem z programem, a archiwum bez niej nie zostanie zainstalowane. `nurt` nie jest z nią zlinkowany, ładuje ją tylko dla takiego programu i nigdy nie używa OpenSSL z systemu. Wszystkie pozostałe części `nurt` korzystają z wbudowanego silnika TLS rustls.

| Instalacja | Folder składnika |
|---|---|
| `install.sh` | `lib/nurt/openssl` obok katalogu instalacji |
| `install.ps1`, instalator, Scoop, Chocolatey i winget | `openssl` obok `nurt.exe` |
| `.deb` i `.rpm` | `/usr/lib/nurt/openssl` |
| Homebrew | `lib/nurt/openssl` formuły |

Dwie kompilacje nie mają składnika: statyczny plik wykonywalny musl, który nie ładuje bibliotek, oraz Windows na aarch64. Tam `tls` i `https` korzystają z rustls, który nie ma TLS 1.0 i 1.1, PSK ani renegocjacji. Kopiując program ręcznie z archiwum, skopiuj razem z nim folder `openssl`. Zmienna `NURT_OPENSSL` wskazuje inny plik składnika; wartość `0` go wyłącza. Składnik jest budowany z niezmienionych źródeł przez `packaging/openssl/build-openssl.sh` i podlega licencji Apache License 2.0.

<a id="the-net-sdk-in-the-packages"></a>

## .NET SDK w pakietach

`Add-Type` z kodem C# i obiekty .NET w PowerShell działają na .NET. Każdy kanał instaluje go razem z Nurt, gdy komputer go nie ma:

| Kanał | Sposób instalacji .NET |
|---|---|
| `install.sh` | skrypt pobiera SDK przed instalacją `nurt`; bez SDK niczego nie instaluje |
| `.deb` | `postinst` pobiera SDK do `/usr/lib/nurt/dotnet`; bez niego konfiguracja pakietu kończy się niepowodzeniem, a `apt-get install -f` ją powtarza. Usunięcie pakietu usuwa ten katalog |
| `.rpm` | pakiet wymaga `dotnet-sdk-10.0` albo `dotnet-sdk-8.0`, który `dnf` instaluje razem z nim |
| Homebrew | formuła zależy od formuły `dotnet` |
| Windows, każdy kanał | Windows 10 i 11 zawierają .NET Framework 4 z kompilatorem C#; `install.ps1` pobiera SDK, gdy tego kompilatora nie ma |
| Obrazy kontenerów `nurt-ci` i `nurt-devcontainer` | obrazy zawierają SDK |

Obraz kontenera `nurt` zawiera tylko statyczny plik wykonywalny i nie ma .NET.

<a id="interpreter-names-in-the-packages"></a>

## Nazwy interpreterów w pakietach

Plik wykonywalny `nurt` działa jako `pwsh` (`powershell`), `node`, `npm` i `npx`, w systemach Linux i macOS także jako `sh` i `bash`, a w systemie Windows także jako `cmd`, gdy jest uruchomiony pod tą nazwą. Pakiety rejestrują nazwy w sposób, który nigdy nie zastępuje prawdziwego programu, więc nie ma konfliktu z pakietami `bash`, `nodejs` i `powershell`, a po ich usunięciu nazwy wskazują na Nurt.

| Pakiet | Gdzie są nazwy | Jak są rejestrowane |
|---|---|---|
| `.deb` | dowiązania do `/usr/bin/nurt` w `/usr/lib/nurt/compat/bin` | `postinst` uruchamia `/usr/lib/nurt/nurt-compat register`: nazwa zarządzana przez system przez `update-alternatives` staje się alternatywą o priorytecie 10, nazwa nieobecna staje się dowiązaniem w `/usr/bin`, prawdziwy program pozostaje bez zmian. `prerm` usuwa to, co zarejestrowano. |
| `.rpm` | ten sam katalog | `%post` i `%preun` uruchamiają ten sam skrypt, z `alternatives`. |
| Homebrew | `$(brew --prefix)/opt/nurt/libexec/compat` | formuła instaluje dowiązania; uwagi wskazują katalog do dopisania na końcu `PATH`. Usunięcie formuły usuwa je. |
| Scoop, Chocolatey | folder `compat` obok `nurt.exe` | `nurt-compat.ps1 register` tworzy `cmd.exe`, `pwsh.exe`, `powershell.exe`, `node.exe`, `npm.exe` i `npx.exe` jako dowiązania twarde (kopie, gdy wolumin nie obsługuje dowiązań) i dopisuje folder na koniec `PATH` (Chocolatey: maszyny; Scoop: użytkownika). Usunięcie pakietu uruchamia `nurt-compat.ps1 unregister`. |
| `install.ps1` | ten sam folder | ten sam skrypt; `NURT_NO_COMPAT=1` go pomija. |
| winget | brak | pakiet przenośny instaluje tylko `nurt.exe`; aby utworzyć nazwy, uruchom `nurt-compat.ps1 register` z folderu instalacji. |

W systemie Windows folder jest na końcu `PATH`, więc `cmd.exe` systemu i zainstalowany `node.exe` mają pierwszeństwo; nazwy trafiają na Nurt tam, gdzie nie ma takiego programu. W Linuksie priorytet alternatywy wynosi 10, poniżej priorytetów pakietów dystrybucji. Nazwy kreatora instalacji (na początku `PATH`, z `ComSpec`) są osobną, silniejszą rejestracją. `/bin/sh` dystrybucji to `dash` lub `bash`, których żaden pakiet Nurt nie zastępuje.

<a id="contents-of-the-archives"></a>

## Zawartość archiwów

| Archiwum | Pliki |
|---|---|
| Program, Linux i macOS, katalog `nurt-<version>-<target>/` | `nurt`, dowiązania symboliczne `sh`, `bash`, `pwsh`, `powershell`, `node`, `npm` i `npx` do niego, `LICENSE`, `NOTICE`, `THIRD-PARTY-NOTICES`, `README.md`, `CHANGELOG.md`, `SECURITY.md`, `man/`, `completions/`, `doc/` |
| Program, Windows, pliki na najwyższym poziomie | `nurt.exe`, `LICENSE`, `NOTICE`, `THIRD-PARTY-NOTICES`, `README.md`, `CHANGELOG.md`, `SECURITY.md`, `completions/`, `doc/` |
| Kreator instalacji, Windows, jeden plik `nurt-<version>-<target>-setup.exe` | archiwum programu dla Windows i kreator, który je instaluje |
| Biblioteka C, Linux i macOS, katalog `nurt-lib-<version>-<target>/` | `libnurt.so.1` lub `libnurt.1.dylib`, `nurt.h`, `nurt.pc`, `LICENSE`, `NOTICE`, `THIRD-PARTY-NOTICES` |
| Biblioteka C, Linux musl, katalog `nurt-lib-<version>-<target>/` | `libnurt.a` (statyczna), `nurt.h`, `nurt.pc`, `LICENSE`, `NOTICE`, `THIRD-PARTY-NOTICES` |
| Biblioteka C, Windows, pliki na najwyższym poziomie | `nurt.dll`, `nurt.h`, `LICENSE`, `NOTICE`, `THIRD-PARTY-NOTICES` |

Archiwa biblioteki C są publikowane dla celów, które mają bibliotekę; instalatory `install.sh` i `install.ps1` instalują wyłącznie archiwum programu.

Katalog `doc/` zawiera tę dokumentację jako witrynę działającą bez sieci; otwórz `doc/index.html`. Katalog `completions/` zawiera skrypty uzupełniania dla Bash, Zsh, Fish, PowerShell i Elvish.

<a id="run-without-bash-powershell-cmd-and-nodejs"></a>

## Praca bez bash, PowerShell, cmd i Node.js

Plik wykonywalny `nurt` jest także interpreterem dla `cmd`, `pwsh` (`powershell`), `node`, `npm` i `npx`, a w systemach Linux i macOS dla `sh` i `bash`: wykonuje skrypty i polecenia napisane dla nich, a programy maszyny, które wywołują te nazwy, trafiają na Nurt. Po instalacji te programy można usunąć; instalacja nie zależy od nich.

Interpreter `sh` i `bash` zawierają tylko kompilacje dla systemów Linux i macOS. W systemie Windows `nurt sh` i `nurt bash` kończą się komunikatem, który o tym informuje, żaden pakiet nie tworzy `sh.exe` ani `bash.exe`, a zainstalowany tam bash (Git for Windows, WSL) pozostaje bez zmian; `nurt migrate` tłumaczy skrypty bash w każdym systemie.

| System | Co rejestruje instalacja |
|---|---|
| Linux i macOS | Dowiązania `sh`, `bash`, `pwsh`, `powershell`, `node`, `npm` i `npx` do `nurt` w folderze instalacji (`$HOME/.local/bin` albo folder z `--bin-dir`). Program, który uruchamia `/bin/sh` lub `/bin/bash` pełną ścieżką, trafia na program systemu, dopóki sam `/bin/sh` lub `/bin/bash` nie wskazuje na `nurt`. |
| Windows | Z opcją instalatora „Use nurt in place of cmd, PowerShell and Node.js” (domyślnie wyłączoną; `--interpreters`), w folderze `nurt.exe`: `cmd.exe`, `pwsh.exe`, `powershell.exe`, `node.exe`, `npm.exe` i `npx.exe`, utworzone jako dowiązania twarde do `nurt.exe` (kopie, gdy folder leży na woluminie, który nie obsługuje dowiązań). Folder trafia na początek `PATH`, `ComSpec` wskazuje jego `cmd.exe`, a polecenia otwierające pliki `.bat`, `.cmd` i `.ps1` uruchamiają Nurt (`cmd /S /C` oraz `pwsh -File` dla czynności „Uruchom przy użyciu programu PowerShell”). Opcja „Zastąp cmd.exe wszędzie” ustawia dodatkowo wartość `Debugger` w Image File Execution Options dla `cmd.exe`, więc Windows uruchamia Nurt zamiast każdego `cmd.exe`, także gdy program podaje `C:\Windows\System32\cmd.exe`. |

Dla wszystkich użytkowników folder trafia do `PATH` maszyny, który Windows czyta przed `PATH` użytkownika; przy instalacji dla bieżącego użytkownika nazwy z `System32` pozostają pierwsze w wyszukiwaniu, a działa `ComSpec` użytkownika. Każda zmiana jest zapisana w dzienniku instalatora i cofana przez Undo; wartość, którą ktoś zmienił po zapisie przez instalator, pozostaje bez zmian.

Aby używać maszyny bez tych programów:

1. Zainstaluj Nurt (w Windows z opcją „Use nurt in place of cmd, PowerShell and Node.js”) i sprawdź, czy nazwy odpowiadają: `node --version`, `pwsh -Command 1+1`, w systemach Linux i macOS `bash -c "echo ok"`, a w systemie Windows `cmd /C ver` wypisują odpowiedzi Nurt. `nurt doctor` wymienia podpolecenie, którego kompilacja nie zawiera.
2. Usuń programy narzędziem, którym je zainstalowano: `apt remove nodejs npm`, `brew uninstall node`, `winget uninstall OpenJS.NodeJS` dla Node.js; `winget uninstall Microsoft.PowerShell` lub `apt remove powershell` dla PowerShell 7. Windows PowerShell 5.1 i `cmd.exe` są częściami Windows: ich pliki pozostają na dysku, a przy instalacji dla wszystkich użytkowników i opcji „Zastąp cmd.exe wszędzie” żadne ich uruchomienie nie następuje. `bash` i `sh` dystrybucji Linuksa są wymagane przez jej własne pakiety; usuwaj je tylko w systemie, którego pakiety ich nie potrzebują.
3. Programy, które uruchamiają plik wsadowy lub wiersz powłoki przez `run`, także nie potrzebują programu systemu: `run ["cmd", "/C", "..."]`, a w systemach Linux i macOS `run ["bash", "-c", "..."]` uruchamiają interpreter Nurt, gdy `PATH` nie ma takiego programu; `bash`, `sh`, `dash` i `ash` działają tylko wtedy, gdy `run.denied_shells` ich nie wymienia (domyślnie wymienia).

`install.ps1`, winget, Scoop i Chocolatey instalują tylko `nurt.exe`; nazwy, `ComSpec` i typy plików tworzy kreator instalacji (lub jego tryb cichy).

<a id="build-from-source"></a>

## Budowanie ze źródeł

Budowanie wymaga łańcucha narzędzi Rust zainstalowanego przez rustup oraz kompilatora C. Wersja łańcucha narzędzi jest przypięta w `rust-toolchain.toml`.

```text
git clone https://github.com/DanacoOfficial/danaco-nurt.git
cd danaco-nurt
cargo build --release --locked
```

Plik wykonywalny jest zapisywany w `target/release/nurt` (`target\release\nurt.exe` w Windows).

<a id="verification"></a>

## Weryfikacja

```text
nurt --version
```

Polecenie wypisuje wersję, wiersz z prawami autorskimi i licencję; format opisuje [Wiersz poleceń](command-line.md). `nurt doctor` raportuje właściwości systemu plików, uprawnienia, usługę i serwery języka, które znalazł.

<a id="license"></a>

## Licencja

Program jest bezpłatny do użytku prywatnego i komercyjnego na licencji Danaco Nurt License 1.0. Dystrybucje zawierają pliki `LICENSE`, `NOTICE` i `THIRD-PARTY-NOTICES`. Zasady używania nazwy opisuje [Zgodność](compatibility.md).

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
