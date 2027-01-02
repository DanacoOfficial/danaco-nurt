---
title: Danaco Nurt
order: 1
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/site/index.md -->
<!-- Responsibility:   Documents Danaco Nurt. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-05 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->
# Danaco Nurt

Danaco Nurt (`nurt`) is a command shell and language where every change can be undone.

The language works with files, text, structured documents, source code, version control, processes and the operating system. A program is a pipeline of typed records. Each program is checked before it runs, and each run returns a report of its effects.

The command line program `nurt` runs programs in a terminal and in scripts. Other programs call the same engine as a tool through the Model Context Protocol, a JSON-RPC server or a library.

## Documentation

| Part | Content |
|---|---|
| [Installation](installation.md) | Obtaining and verifying the executable |
| [First steps](first-steps.md) | Running a program, reading a result, undoing a change |
| [Language](language.md) | Syntax, values, pipelines and corrections |
| [Command line](command-line.md) | The `nurt` program and its subcommands |
| [Effect report](effect-report.md) | Fields of the report of a run |
| [Trash and undo](trash.md) | Recording, undoing and redoing changes |
| [Configuration](configuration.md) | Files, levels and keys |
| [Integration](integration.md) | Tool definitions, MCP and libraries |
| [Commands](../commands/README.md) | One page for each of the 242 commands |
| [Cookbook](../cookbook/README.md) | Programs for common tasks |
| [Cheat sheets](../cheatsheets/nurt-for-bash-users.md) | Habits of bash and PowerShell and their forms in Nurt |
| [Node.js to Nurt](../guides/nodejs-to-nurt.md) | What a Node.js script does and the form of Nurt that does the same |
| [Specification](../../spec/catalog.md) | Language, catalog, report, trash and configuration |
| [Shell scripts](shell-scripts.md) | Scripts that run unchanged through `nurt bash` and `nurt sh`: result, method, undo and known differences |
| [npm packages](npm-compatibility.md) | Packages and projects that run unchanged in `nurt node` and `nurt npm`: result, method and known differences |
| [Compatibility](compatibility.md) | Names and the Danaco Nurt Compatible program |
| [Versioning and support](versioning.md) | Versions, deprecation and supported systems |
| [Security](security.md) | Reporting vulnerabilities and the security model |

## Commands

The catalog has 242 commands. The 38 core commands cover files, text, records, programs, the log, the trash and help. The other commands belong to 22 optional groups such as `git`, `code`, `archive` and `network`.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
