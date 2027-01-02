<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           README.md -->
<!-- Responsibility:   Presents Danaco Nurt on the first page of the public repository. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-24 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

<p align="right"><b>English</b> · <a href="README.pl.md">Polski</a></p>

<a href="https://nurt.danaco-group.pl/">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="gallery/hero-dark.webp">
    <img src="gallery/hero-light.webp" alt="Danaco Nurt: more possibilities, full control over changes" width="100%">
  </picture>
</a>

<h1 align="center">More possibilities. Full control over changes.</h1>

<p align="center">
  Danaco Nurt is a command shell and scripting language for Linux, Windows and macOS.<br>
  Every program is validated before it runs, and every recorded file change can be rolled back.
</p>

<p align="center">
  <a href="https://nurt.danaco-group.pl/"><b>Website</b></a> ·
  <a href="https://nurt.danaco-group.pl/docs/"><b>Documentation</b></a> ·
  <a href="https://github.com/DanacoOfficial/danaco-nurt/releases/latest"><b>Download 0.1.18</b></a> ·
  <a href="CHANGELOG.md"><b>Changelog</b></a>
</p>

## Install in one line

Linux and macOS:

```sh
curl -fsSL https://nurt.danaco-group.pl/install.sh | sh
```

Windows (PowerShell):

```powershell
irm https://nurt.danaco-group.pl/install.ps1 | iex
```

A setup wizard for Windows and the archives of every system are in the [latest release](https://github.com/DanacoOfficial/danaco-nurt/releases/latest).

## Change a file. Undo the change.

<a href="branding/video/film-full-control.mp4"><img src="branding/video/film-full-control.webp" width="100%" alt="Film: a change of a file, its report, the history and the undo"></a>

<p align="center"><a href="branding/video/film-full-control.mp4"><b>Film with narration</b></a> · <a href="branding/video/animation-undo.mp4">Animation, 15 seconds</a></p>

## Nurt changes the way commands are run

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="gallery/steps-dark.webp">
  <img src="gallery/steps-light.webp" alt="A usual shell has three steps: command, execution, result. Danaco Nurt has seven: command, analysis, validation, plan, execution, report, undo available" width="100%">
</picture>

A usual shell runs a command at once, and its effects are seen only afterwards. Nurt first checks what will happen, then runs it, and at the end shows the changes and lets you undo them.

<a href="branding/video/film-execution-model.mp4"><img src="branding/video/film-execution-model.webp" width="100%" alt="Film: a new model of running commands"></a>

<p align="center"><a href="branding/video/film-execution-model.mp4"><b>Film with narration</b></a> · <a href="branding/video/animation-seven-steps.mp4">Animation, 15 seconds</a></p>

## Full control over every change

| | |
|---|---|
| **Rollback of changes** | `history` lists the operations, `undo` restores the state before one of them, `redo` applies it again |
| **Validation before execution** | names, parameters and types are checked before any change is made |
| **Structured data instead of text** | commands pass records with named fields, with no text parsing |
| **A report of every change** | files, sizes and differences as text, JSON or Markdown |
| **Built for AI agents** | Model Context Protocol, JSON-RPC, a language server and a C library on one engine |
| **One executable, no dependencies** | Git, archives, HTTP, documents and system administration are built in |
| **Compatible with existing scripts** | runs PowerShell, cmd and Node.js scripts, and on Linux and macOS bash scripts, without those programs installed |

```text
find "/home/user/project" glob: "**/*.go"
  |> filter size > 1mb and modified > ago(24h)
  |> sort size order: desc
  |> first 20
```

## Free for everyone, also inside your product

Danaco Nurt is free of charge for private and commercial use. You may include the unmodified program in your own products and services, also paid ones, for example in an agent engine. The terms are in [LICENSE](LICENSE); the source code of the engine is closed.

Start with the [integration guide](docs/integrators/README.md), the [examples for agent platforms](integrations/examples/README.md) and the libraries for [.NET](bindings/dotnet/README.md), [Go](bindings/go/README.md), [Java](bindings/java/README.md), [Node.js](bindings/node/README.md) and [Python](bindings/python/README.md).

## Everything about the product

| | |
|---|---|
| [Documentation](docs/README.md) | guides, the reference of the commands, the cookbook; [Polish version](pl/docs/README.md) |
| [Specification](spec/README.md) | the language, the reports and the schemas |
| [Identity](branding/README.md) | the mark, icons, renders and the rules of use |
| [Benchmark](bench/README.md) | tasks for AI agents and the evaluation of their results |
| [Training packages](https://nurt.danaco-group.pl/ai/training-packages/) | data for models that write Nurt programs |
| [Releases](https://github.com/DanacoOfficial/danaco-nurt/releases) | the program, the installers and every package of the materials |

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="branding/render/render-hero-front.png">
  <img src="branding/render/render-light-ground.png" alt="The mark of Danaco Nurt" width="100%">
</picture>

## Contact

| | |
|---|---|
| **Questions and ideas** | [Discussions](https://github.com/DanacoOfficial/danaco-nurt/discussions) |
| **Problems** | [Issues](https://github.com/DanacoOfficial/danaco-nurt/issues) |
| **Security reports** | [Security policy](SECURITY.md) |
| **Licences and cooperation** | [support@danaco-group.pl](mailto:support@danaco-group.pl) |

The releases up to 0.1.14 were published under the Apache License 2.0 and stay under it.

Copyright © 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
