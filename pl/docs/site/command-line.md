---
title: Wiersz poleceń
order: 5
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/site/command-line.md -->
<!-- Responsibility:   Documents Command line. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-05 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->
<a id="command-line"></a>

# Wiersz poleceń

<a id="synopsis"></a>

## Składnia

```text
nurt -V | --version
nurt -h | --help
nurt <program>
nurt exec [--variant a|b|c] [--preview] [--approve] [--trace] [--answer] [--json | --format F] [--limit N] [--cursor C] [--verbosity V] [--privilege P] [--as-user NAME] <program>
nurt script <file.nurt> [--preview]
nurt check <file.nurt | -e '<program>'>
nurt fmt <file.nurt> [--variant a|b|c]
nurt ast [--from a|b|c|json] [--to json|cbor|a|b|c] <program text | ->
nurt schema ast|bound|report|request|config|tool
nurt schema tool [--format <format>] [--language en|pl] [--groups core|all|<group>,<group>...]
nurt catalog [command | group]
nurt help [topic]
nurt history|undo|redo [arguments]
nurt serve --stdio
nurt mcp [--stdio | --http <address>]
nurt lsp
nurt migrate <file.sh | file.ps1 | file.bat | file.cmd> [--base DIR]
nurt service install|uninstall|status|run
nurt trash salvage <volume>
nurt ext install|update|remove|list|trust
nurt sh|bash|cmd|pwsh|node|npm|npx [arguments]
nurt doctor
nurt version
```

<a id="description"></a>

## Opis

`nurt` to powłoka i język, w którym każdą zmianę można cofnąć.

`nurt` uruchamia programy w języku Danaco Nurt i udostępnia silnik innym programom. Pierwszy argument, który nie jest podpoleceniem, jest programem: `nurt run ["go", "test"] cwd: "/home/user/app"`. `nurt exec` jest zawsze jednoznaczne.

Opcje z `--` należą do programu `nurt`. Język nie ma opcji z myślnikiem; korekty tłumaczą takie nawyki.

<a id="options"></a>

## Opcje

| Opcja | Funkcja |
|---|---|
| `-V` | wypisuje `nurt <version>` |
| `--version` | wypisuje `nurt <version> (<commit> <date>)`, wiersz z prawami autorskimi i licencję |
| `-h`, `--help` | wypisuje pomoc; pierwszy wiersz to opis programu |

Wynik `--version` ma trzy wiersze. Część w nawiasach jest pomijana, gdy plik wykonywalny zbudowano bez danych repozytorium.

```text
nurt <version> (<commit> <date>)
Copyright (c) 2026 Danaco Holding Group Sp. z o.o. All rights reserved.
License: Danaco Nurt License 1.0
```

<a id="subcommands"></a>

## Podpolecenia

| Podpolecenie | Funkcja |
|---|---|
| `exec` | uruchamia program z argumentu |
| `script` | uruchamia kolejno potoki z pliku; każdy potok jest osobną operacją |
| `repl` | sesja interaktywna z historią, uzupełnianiem nazw i parametrów oraz sterowaniem zadaniami |
| `check` | analizuje składniowo, koryguje i wiąże program, wypisuje postać kanoniczną, niczego nie zmienia |
| `fmt` | wypisuje plik w postaci kanonicznej |
| `ast` | konwertuje program między wariantami tekstowymi a formatami drzewa składni |
| `schema` | wypisuje schemat JSON albo definicję narzędzia dla platformy AI |
| `catalog` | wypisuje katalog, grupę albo jedno polecenie |
| `help` | pomoc wbudowana |
| `history`, `undo`, `redo` | skróty poleceń kosza |
| `serve` | serwer JSON-RPC `nurt-rpc/1` dla programu hosta |
| `mcp` | serwer Model Context Protocol udostępniający narzędzie `nurt` |
| `lsp` | serwer języka dla plików `.nurt` |
| `migrate` | tłumaczy skrypt powłoki na plik `.nurt` |
| `service` | zarządza usługą kosza działającą w tle |
| `trash salvage` | naprawia wpisy oznaczone jako `corrupt` |
| `ext` | zarządza rozszerzeniami |
| `sh`, `bash`, `cmd`, `pwsh`, `node`, `npm`, `npx` | uruchamiają interpreter zgodności o tej nazwie z argumentami, które po niej następują; kod wyjścia jest kodem wyjścia interpretera |
| `doctor` | raportuje właściwości systemu plików, uprawnienia, usługę, wersje i serwery języka |
| `version` | wypisuje wersję |

<a id="environment"></a>

## Środowisko

Zmienne z przedrostkiem `NURT_` ustawiają klucze konfiguracji; zobacz [Konfiguracja](configuration.md). `NURT_CONFIG` wskazuje dodatkowy plik konfiguracji.

`NURT_PERSONALITY` wybiera interpreter zgodności dla procesu: wartość równa `sh`, `bash`, `cmd`, `pwsh`, `node`, `npm` lub `npx` uruchamia ten interpreter niezależnie od nazwy pliku wykonywalnego; wartość pusta lub nieznana jest pomijana. Plik wykonywalny działa jako interpreter także wtedy, gdy został uruchomiony pod jedną z tych nazw. `NURT_PREFER_INTERNAL=1` powoduje, że `run` uruchamia interpreter Nurt nawet wtedy, gdy `PATH` ma program o tej nazwie. Szczegóły opisuje dokumentacja polecenia `nurt`.

<a id="files"></a>

## Pliki

Systemowe, użytkownika i projektu pliki konfiguracji oraz katalog stanu wymieniono w [Konfiguracja](configuration.md).

<a id="see-also"></a>

## Zobacz także

`nurt-commands(7)`, `nurt-<command>(1)`

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
