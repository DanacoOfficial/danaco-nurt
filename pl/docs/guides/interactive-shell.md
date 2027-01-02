---
name: interactive-shell
description: Sesja interaktywna jako codzienna powłoka: plik startowy, aliasy, funkcje, znak zachęty, tryby edycji i przypisania klawiszy, odwołania do historii, fc oraz uzupełnianie argumentów innych programów.
commands: [run, write, read]
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/guides/interactive-shell.md -->
<!-- Responsibility:   Guide: the interactive session as the daily shell: the startup file, aliases, functions, the prompt, edit modes and key bindings, history references, fc, and the completion of the arguments of other programs. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-04 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

<a id="interactive-shell"></a>

# interactive-shell

<a id="the-startup-file"></a>

## Plik startowy

Przed pierwszym znakiem zachęty sesja interaktywna wczytuje `init.nurt` systemu, a potem konta; miejsca i zasady zaufania opisuje przewodnik `login-shell`. Plik zawiera instrukcje języka i słowa powłoki, jedna instrukcja po drugiej. Instrukcja może zajmować kilka wierszy, gdy jej nawiasy i teksty są otwarte albo wiersz kończy się znakiem `|>`; wiersz zaczynający się od `|>` kontynuuje poprzedni. Instrukcja, która kończy się błędem, jest wskazywana wraz z numerem wiersza, a wczytywanie pliku trwa dalej.

```text
# ~/.config/nurt/init.nurt
alias ll = "list view: table"
alias gs = "git.status"
prompt "{dir}{git: (|)} {code:[|]}{sigil} "
edit_mode vi
bind "ctrl-l" clear-screen

define greet(name: text) {
    write "/tmp/greeting.txt" text: "hello"
}
```

Funkcja zdefiniowana w pliku startowym albo wpisana w sesji jest dostępna w każdym późniejszym wierszu: wiersz, który ją wywołuje, jest wykonywany razem z definicjami. Plik w notacji bash albo PowerShell wczytuje się poleceniem `source`: `source ~/.bashrc` tłumaczy instrukcje konfigurujące powłokę (aliasy, `PS1`, `bind`, `set -o vi`, `complete`) na poniższe słowa i podaje, ile instrukcji nie udało się przetłumaczyć.

<a id="the-words-of-the-shell"></a>

## Słowa powłoki

| Słowo | Znaczenie |
|---|---|
| `alias NAZWA = "tekst"` | `NAZWA` oznacza `tekst` w pierwszym słowie etapu. `alias` wypisuje listę, `alias NAZWA` pokazuje jeden alias, forma `alias NAZWA='tekst'` jest również czytana. |
| `unalias NAZWA ...`, `unalias -a` | Usuwa aliasy. |
| `prompt "format"`, `prompt right "format"` | Ustawia lewy albo prawy znak zachęty; `prompt right off` usuwa prawy; `prompt` pokazuje ustawienia. |
| `prompt function`, `prompt default` | Pobiera znak zachęty z funkcji `prompt` albo wraca do `session.prompt` lub do znaku zachęty produktu. |
| `edit_mode emacs`, `edit_mode vi` | Wybiera tryb edycji; bez argumentu wypisuje tryb. |
| `bind "klawisz" akcja`, `bind normal "klawisz" akcja` | Przypisuje klawisz; `normal` oznacza stan normalny trybu vi; `bind` wypisuje przypisania i akcje. |

<a id="files-variables-directory-and-history"></a>

## Pliki, zmienne, katalog i historia

| Słowo | Znaczenie |
|---|---|
| `source "plik"` | Wykonuje instrukcje pliku; plik inny niż `.nurt` jest tłumaczony. |
| `export NAZWA=wartość ...`, `export`, `unset NAZWA ...` | Ustawia, wypisuje i usuwa zmienne, które otrzymują programy uruchamiane przez powłokę bez silnika. W wywołaniu `nurt -c` z nazwą sesji są zachowywane dla następnego wywołania. |
| `cd [katalog]`, `cd -`, `pwd` | Ustawia katalog jako katalog bazowy sesji; `~` oznacza katalog domowy, a `cd -` wraca do katalogu sprzed ostatniego `cd`. Bez katalogu `cd` wypisuje katalog bazowy, tak jak `pwd`. Wywołanie `nurt -c` z nazwą sesji zachowuje go dla następnego wywołania. |
| `shell_history [liczba]` | Wypisuje wiersze sesji wraz z numerami. |
| `fc [-e edytor] [-lnr] [pierwszy [ostatni]]`, `fc -s [stary=nowy] [wiersz]` | Wypisuje wiersze, edytuje je w edytorze i wykonuje wynik albo wykonuje wiersz ponownie. |
| `complete ...` | Deklaruje, importuje, wypisuje albo usuwa uzupełnianie argumentów innych programów. |

Alias jest rozwijany w pierwszym słowie każdego etapu wiersza, jeden raz w łańcuchu, więc `alias list = "list view: table"` jest bezpieczny. Funkcja ma postać `define nazwa(parametr: typ = domyślna) { … }`; funkcja `prompt` może dostarczać znak zachęty.

<a id="the-prompt"></a>

## Znak zachęty

Znak zachęty produktu pokazuje katalog bazowy, gałąź jego repozytorium git, a po wierszu zakończonym błędem także kod wyjścia w nawiasach: `Nurt /srv/app (main) [1]>`. `session.prompt` w konfiguracji i `prompt "format"` ustawiają format lewego znaku zachęty. Format jest tekstem z symbolami zastępczymi w nawiasach klamrowych; `{{` i `}}` zapisują same nawiasy.

| Symbol zastępczy | Wartość |
|---|---|
| `{dir}`, `{dirname}` | Katalog bazowy z katalogiem domowym zapisanym jako `~` oraz jego ostatni segment. |
| `{git}`, `{git: (\|)}` | Gałąź repozytorium zawierającego katalog bazowy albo tekst wokół `\|` zapisany wokół gałęzi; nic poza repozytorium. |
| `{code}`, `{code:[\|]}` | Kod wyjścia ostatniego programu; druga forma zapisuje go tylko wtedy, gdy jest różny od 0. |
| `{time}`, `{time:+02:00}` | Czas dnia `GG:MM:SS` w UTC albo ze stałym przesunięciem. |
| `{user}`, `{host}`, `{jobs}`, `{sigil}`, `{shell}`, `{nl}` | Konto, host, liczba zadań w tle, `$` albo `#` dla administratora, `Nurt`, podział wiersza. |
| `{red}`, `{green}`, `{yellow}`, `{blue}`, `{magenta}`, `{cyan}`, `{white}`, `{black}`, `{gray}`, `{gold}`, `{silver}`, `{bold}`, `{dim}`, `{reset}` | Kolory i grubość pisma; nic, gdy wyjście nie ma kolorów. |

<a id="a-prompt-from-a-function"></a>

## Znak zachęty z funkcji

Funkcja dostarcza znak zachęty, gdy nazywa się `prompt`, jest zdefiniowana w sesji albo w pliku startowym i nie wydano polecenia `prompt "format"`. Otrzymuje fakty, które deklaruje jako parametry (`code`, `dir`, `git`, `jobs`, `time`, `user`, `host`), a zwrócony przez nią tekst jest znakiem zachęty:

```text
define prompt(code: int) {
    evaluate "Nurt> "
}
```

Funkcja, która kończy się błędem, jest zgłaszana jeden raz i wraca domyślny znak zachęty.

<a id="editing-a-line"></a>

## Edycja wiersza

Tryb edycji to `emacs` (domyślny) albo `vi`. Instrukcja jest kompletna, gdy jej nawiasy, teksty i znak `|>` na końcu wiersza są domknięte; Enter przed tym wstawia podział wiersza, więc instrukcja wielowierszowa jest edytowana jako całość. Ctrl-R przeszukuje historię wstecz; historią jest plik `history.txt` katalogu stanu. `Ctrl-_` cofa ostatnią edycję wiersza. W trybie emacs `Alt-e` otwiera wiersz w edytorze wskazanym przez `VISUAL` albo `EDITOR` (`vi`, a w systemie Windows `notepad`).

Podczas pisania za kursorem stoi na szaro dalszy ciąg ostatniego wiersza historii o takim samym początku; strzałka w prawo go przyjmuje. Pierwsze słowo etapu pokazuje, czy coś uruchamia: polecenie Nurta jest złote i pogrubione, słowo innej powłoki, alias, funkcja i program z `PATH` są złote, a słowo, które niczego nie uruchamia, jest czerwone. Gdy wiersz z takim słowem zakończy się błędem, sesja podaje słowo, o które prawdopodobnie chodziło:

```text
Nurt /srv/app> cta notes.txt
nurt: `cta` is not a command or a program; did you mean `cat`?
```

<a id="completion-and-keys"></a>

## Uzupełnianie i klawisze

`Tab` od razu uzupełnia słowo, gdy pozostaje jeden wybór, uzupełnia wspólny początek kilku wyborów i pokazuje je w menu wraz z opisem. Pierwsze słowo jest uzupełniane do poleceń, słów sesji, aliasów, funkcji i programów, a dalsze słowo polecenia do jego parametrów albo do ścieżki w cudzysłowie. Ścieżka ze spacją jest ujmowana w cudzysłów. Wynik programu, który jest jednym tekstem, na przykład wynik `echo`, jest wypisywany bez tabeli.

`bind "klawisz" akcja` przyjmuje klawisz zapisany jako `ctrl-x`, `alt-f`, `shift-tab`, `f5`, `up`, `ctrl-right` (zamiast `-` można użyć `+`) oraz jedną z akcji: `accept`, `newline`, `clear-line`, `clear-screen`, `complete`, `history-search`, `history-previous`, `history-next`, `hint-accept`, `left`, `right`, `line-start`, `line-end`, `word-left`, `word-right`, `delete-word-left`, `delete-word-right`, `kill-line`, `kill-line-start`, `kill-word-left`, `kill-word-right`, `yank`, `undo`, `redo`, `edit-in-editor`, `cancel`, `eof` i `none`, albo `insert "tekst"`.

<a id="history-references"></a>

## Odwołania do historii

Wiersz sesji interaktywnej może odwoływać się do wcześniejszego wiersza; rozwinięty wiersz jest wypisywany przed wykonaniem.

| Forma | Znaczenie |
|---|---|
| `!!` | Ostatni wiersz. |
| `!$`, `!^`, `!*` | Ostatnie słowo, pierwszy argument i wszystkie argumenty ostatniego wiersza. |
| `!n`, `!-n` | Wiersz o numerze `n` oraz `n`-ty wiersz wstecz. |
| `!prefiks`, `!?tekst?` | Ostatni wiersz zaczynający się od `prefiks` albo zawierający `tekst`. |
| `!-2:1`, `!!:2-3`, `!!:$` | Słowa zdarzenia: `:n`, `:n-m`, `:n-`, `:^`, `:$`, `:*`. |
| `^stary^nowy` | Ostatni wiersz z pierwszym `stary` zastąpionym przez `nowy`. |

Odwołania są czytane poza tekstami i komentarzami; `\!` zachowuje znak. Odwołanie do nieistniejącego wiersza kończy wiersz błędem i niczego nie wykonuje.

<a id="completion-of-the-arguments-of-other-programs"></a>

## Uzupełnianie argumentów innych programów

Polecenia języka są uzupełniane z katalogu poleceń. Dla innych programów powłoka uzupełnia z reguł. Powłoka ma własne reguły dla programów `git` (podpolecenia, gałęzie, tagi i repozytoria zdalne), `cargo`, `npm`, `docker`, `podman`, `systemctl`, `ssh`, `scp`, `sftp`, `man`, `which`, `sudo`, `mkdir` i `rmdir`; zadeklarowana reguła, która podaje słowo dla tego samego miejsca, zastępuje je.

```text
complete git words: "status commit checkout"
complete git for: checkout args: git-branches
complete git flag: "--version" description: "Print the version"
complete ssh args: ssh-hosts
complete import "/usr/share/fish/vendor_completions.d/git.fish"
complete learn rg
complete list args: git-branches prefix: "ma"
```

<a id="forms-of-complete"></a>

## Postacie polecenia complete

| Forma | Znaczenie |
|---|---|
| `complete`, `complete PROGRAM` | Wypisuje programy mające reguły albo reguły jednego programu jako deklaracje. |
| `complete PROGRAM [for: PODPOLECENIE] [flag: F] [words: "a b"] [args: ŹRÓDŁO] [description: TEKST] [save: true]` | Deklaruje reguły. `for:` ogranicza je do miejsca po podpoleceniu; `words:` bez `for:` to słowa miejsca podpolecenia; `save: true` dopisuje deklarację do `init.nurt`. |
| `complete import ŚCIEŻKA` | Wczytuje plik uzupełnień fish (`complete -c …`) albo każdy plik `.fish` katalogu. Instrukcja, która uruchamia polecenie, ma warunek inny niż `__fish_use_subcommand` i `__fish_seen_subcommand_from` albo kasuje, jest liczona jako pominięta; nic nie jest uruchamiane. |
| `complete learn PROGRAM`, `complete learn on\|off` | Wczytuje opcje programu z `PROGRAM --help` teraz albo zezwala na czytanie `--help` podczas uzupełniania, albo tego zabrania. |
| `complete remove PROGRAM` | Usuwa reguły programu. |
| `complete list [words: "a b"] [args: ŹRÓDŁO] [prefix: TEKST]` | Wypisuje słowa, które źródła dają dla prefiksu. |

<a id="sources-of-arguments-and-the-help-of-programs"></a>

## Źródła argumentów i pomoc programów

Źródła `args:` to `files`, `directories`, `commands` (programy z `PATH`), `git-branches`, `git-tags`, `git-remotes` (repozytorium zawierającego katalog bazowy), `ssh-hosts` (`~/.ssh/config` i `~/.ssh/known_hosts`) oraz `variables`. Słowo zaczynające się od `$` jest uzupełniane do nazw zmiennych, a tekst programu do ścieżek. Argument programu bez reguł jest uzupełniany do plików katalogu.

Gdy słowo jest opcją, a program nie ma reguł, powłoka uruchamia raz `PROGRAM --help` dla programu będącego plikiem w katalogu z `PATH`, bez terminala i bez wejścia, przez najwyżej dwie sekundy, czyta najwyżej 256 KiB wyjścia i zachowuje znalezione opcje. `complete learn off` wyłącza to działanie.

<a id="comparison-with-fish-and-nushell"></a>

## Porównanie z fish i nushell

`tests/system/interactive-terminal/terminal_compare.py` wpisuje te same klawisze do każdej powłoki w emulowanym terminalu o 100 kolumnach i odczytuje ekran. Każda powłoka startuje bez ustawień użytkownika. Pomiar z 30 grudnia 2026 r. na Debianie 13 z fish 4.0.2 i nushell 0.118.0; przypadki wybrali autorzy Nurta.

| Wynik | Nurt | fish | nushell |
|---|---|---|---|
| Zaliczone przypadki z 26 | 25 | 25 | 21 |
| Od startu do pierwszego klawisza, mediana | 44 ms | 31 ms | 12 ms |
| Od klawisza do jego obrazu, mediana | 0,5 ms | 0,4 ms | 1,5 ms |

<a id="cases-of-the-comparison"></a>

## Przypadki porównania

Przypadki obejmują podpowiedzi z historii, `Tab`, kolory, przeszukiwanie historii, wiersze niedokończone i wklejone, Ctrl+C i Ctrl+Z, programy pełnoekranowe, zmianę rozmiaru okna, szerokie znaki, słowa, cofnięcie edycji, zachętę i `cd`. Różnią się te przypadki:

| Przypadek | Nurt | fish | nushell |
|---|---|---|---|
| `Tab` uzupełnia podpolecenia programu git | tak | tak | nie |
| `Tab` uzupełnia gałęzie repozytorium | tak | tak | nie |
| Znane i nieznane polecenie mają podczas pisania różne kolory | tak | tak | nie |
| Odpowiedź na literówkę w poleceniu podaje właściwą nazwę | tak | nie | nie |

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
