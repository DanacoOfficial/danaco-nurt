<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/roadmap.md -->
<!-- Responsibility:   Documents the public development plan of Danaco Nurt. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.13, 2026-12-15 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Danaco Nurt roadmap

This document states the planned direction of Danaco Nurt from the current
0.1 series to the first stable release, 1.0.0. It lists goals and their order,
not delivery dates. The content of each release is fixed by its release
branch and recorded in the [changelog](../CHANGELOG.md).

## Principles

- Every change of state stays reviewable and reversible. A feature that cannot
  report its effects or record them for undo is not merged.
- Behaviour is validated before it has an effect. Names, parameters and types
  are checked against the command catalog before a program runs.
- One executable per operating system. File, text, archive, document, code,
  version control and network operations stay inside the program.
- Compatibility is defined by the specification in the `spec` directory. The
  language, the syntax tree, the command catalog, the report format and the C
  interface carry their own version numbers.

## Status of the plan

| Stage | Version | State |
|---|---|---|
| Release quality and distribution | 0.1.13 | in progress on `release-0.1.13` |
| Platform coverage and packages | 0.2 | planned |
| Integrations and ecosystem | 0.3 | planned |
| Stabilisation | 0.9 | planned |
| Stable interfaces | 1.0.0 | planned |

A stage starts when the previous one is released. Items move between stages
when the discussion of an item shows a different order to be necessary; such a
move is recorded in this file by a pull request.

## 0.1.13: release quality and distribution

- The full release check passes on Linux, Windows and macOS runners: the golden
  hashes of the language tests are regenerated and the remaining failures of
  the bash conformance suite are fixed.
- `libnurt` runs language programs with a controlled binary size
  ([#473](https://github.com/DanacoOfficial/danaco-nurt/issues/473)).
- Every release is submitted to the Windows Package Manager by the workflow
  `packaging-winget.yml`. The first submission, `Danaco.Nurt` 0.1.9, is under
  review in `microsoft/winget-pkgs`.

## 0.2: platform coverage and packages

- Release archives for macOS (`x86_64-apple-darwin` and
  `aarch64-apple-darwin`), signed and notarised. Up to 0.1.13 macOS is built
  from source.
- The package channels documented in
  [packaging/README.md](../packaging/README.md) are published and updated by the
  release workflow: the Homebrew tap, the APT and DNF repositories, Scoop and
  Chocolatey.
- Windows code signing with a certificate issued by a public certification
  authority, so that the executable and the setup wizard are trusted without
  an internal root certificate.
- Compatibility interpreters: the remaining gaps that end in
  `ERR_METHOD_NOT_IMPLEMENTED` or `E_PSRP_UNSUPPORTED` are closed or documented
  as permanent, including handles over the IPC channel on Windows and the
  PowerShell remoting protocol over plain HTTP.

## 0.3: integrations and ecosystem

- The language bindings in the `bindings` directory (.NET, Go, Java, Node.js,
  Python) are published to NuGet, the Go module proxy, Maven Central, npm and
  PyPI, with the version of the C interface they require.
- The Visual Studio Code extension (`integrations/vscode`) is published to the
  Visual Studio Marketplace and Open VSX; the grammar in
  `editors/tree-sitter-nurt` is offered to the editors that use Tree-sitter.
- The GitHub Action `integrations/setup-nurt` is published to the GitHub
  Marketplace, and the container images of `integrations/containers` are
  published with each release.
- A cookbook of migrations from bash and PowerShell scripts, kept as tested
  examples in `docs/cookbook`.

## 0.9: stabilisation

- Freeze of the language grammar, the syntax tree, the command catalog, the
  report schema and the C interface. After the freeze, a change of these
  interfaces requires a deprecation in one release and a removal in a later
  one.
- Published performance budgets for start-up time, memory use and the
  throughput of the common commands, checked by the benchmarks in `bench`.
- An external security review of the engine, the undo log, the trash and the
  Model Context Protocol server, with the findings and their fixes published
  under [SECURITY.md](../SECURITY.md).

## 1.0.0: stable interfaces

- The interfaces frozen in 0.9 follow Semantic Versioning 2.0.0: a breaking
  change requires a new major version.
- A long-term support policy states how long each minor version receives
  security fixes.

## Outside the plan

The following are not planned: a graphical user interface, a plugin format
that runs native code inside the engine, and telemetry. A proposal to add
one of them is discussed under the category "Ideas" before any code is
written.

## Participation

- Proposals and questions about the plan: the category "Ideas" of
  [GitHub Discussions](https://github.com/DanacoOfficial/danaco-nurt/discussions).
- Defects and accepted work items: [issues](https://github.com/DanacoOfficial/danaco-nurt/issues),
  with the version of the stage in the milestone field.
- Contributions follow [CONTRIBUTING.md](../CONTRIBUTING.md), including the
  Developer Certificate of Origin sign-off.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
