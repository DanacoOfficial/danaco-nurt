---
title: Command line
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
# Command line

## Synopsis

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

## Description

`nurt` is a command shell and language where every change can be undone.

`nurt` runs programs of the Danaco Nurt language and serves the engine to other programs. A first argument that is not a subcommand is a program: `nurt run ["go", "test"] cwd: "/home/user/app"`. `nurt exec` is always unambiguous.

The options with `--` belong to the program `nurt`. The language has no options with a hyphen; the corrections translate such habits.

## Options

| Option | Function |
|---|---|
| `-V` | prints `nurt <version>` |
| `--version` | prints `nurt <version> (<commit> <date>)`, the copyright line and the license |
| `-h`, `--help` | prints the help; the first line is the description of the program |

The output of `--version` has three lines. The part in parentheses is omitted when the executable is built without repository data.

```text
nurt <version> (<commit> <date>)
Copyright (c) 2026 Danaco Holding Group Sp. z o.o. All rights reserved.
License: Danaco Nurt License 1.0
```

## Subcommands

| Subcommand | Function |
|---|---|
| `exec` | runs a program from the argument |
| `script` | runs the pipelines of a file one after another; each pipeline is a separate operation |
| `repl` | interactive session with history, completion of names and parameters, and job control |
| `check` | parses, corrects and binds a program, prints the canonical form, changes nothing |
| `fmt` | prints a file in canonical form |
| `ast` | converts a program between the text variants and the syntax tree formats |
| `schema` | prints a JSON schema, or the definition of the tool for an AI platform |
| `catalog` | prints the catalog, a group or one command |
| `help` | built-in help |
| `history`, `undo`, `redo` | shortcuts for the trash commands |
| `serve` | JSON-RPC server `nurt-rpc/1` for a host program |
| `mcp` | Model Context Protocol server that provides the tool `nurt` |
| `lsp` | language server for `.nurt` files |
| `migrate` | translates a shell script into a `.nurt` file |
| `service` | manages the background service of the trash |
| `trash salvage` | repairs entries marked `corrupt` |
| `ext` | manages extensions |
| `sh`, `bash`, `cmd`, `pwsh`, `node`, `npm`, `npx` | run the compatibility interpreter of that name with the arguments that follow; the exit code is the exit code of the interpreter |
| `doctor` | reports file system properties, permissions, the service, versions and language servers |
| `version` | prints the version |

## Environment

Variables with the prefix `NURT_` set configuration keys; see [Configuration](configuration.md). `NURT_CONFIG` names an additional configuration file.

`NURT_PERSONALITY` selects the compatibility interpreter for the process: a value equal to `sh`, `bash`, `cmd`, `pwsh`, `node`, `npm` or `npx` runs that interpreter whatever the name of the executable is; an empty or unknown value is ignored. The executable also runs as an interpreter when it is started under one of those names. `NURT_PREFER_INTERNAL=1` makes `run` start the interpreter of Nurt even when `PATH` has a program of that name. The details are in the reference of `nurt`.

## Files

The system, user and project configuration files and the state directory are listed in [Configuration](configuration.md).

## See also

`nurt-commands(7)`, `nurt-<command>(1)`

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
