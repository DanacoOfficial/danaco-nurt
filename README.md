<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           README.md -->
<!-- Responsibility:   Documents Danaco Nurt. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.13, 2026-12-07 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="branding/svg/lockup-horizontal-color-dark.svg">
  <img src="branding/svg/lockup-horizontal-color-light.svg" alt="Danaco Nurt" width="360">
</picture>

# Danaco Nurt

Danaco Nurt is a command shell and language where every change can be undone,
built for people and AI agents. One tool for Linux, Windows and macOS.

[![Version 0.1.13](https://img.shields.io/badge/version-0.1.13-blue)](https://github.com/DanacoOfficial/danaco-nurt/releases)
[![License: Apache-2.0](https://img.shields.io/badge/license-Apache--2.0-blue)](LICENSE)
[![Branch policy](https://github.com/DanacoOfficial/danaco-nurt/actions/workflows/branch-policy.yml/badge.svg?branch=main)](https://github.com/DanacoOfficial/danaco-nurt/actions/workflows/branch-policy.yml)

Maintainer: Dariusz Naharnowicz ([@DanacoGroup](https://github.com/DanacoGroup))

Website and documentation: [nurt.danaco-group.pl](https://nurt.danaco-group.pl/).

`nurt` (pronounced *NOORT*) is a command shell with its own language for
working with files, text, structured documents, source code, version control,
processes and the operating system. Programs are pipelines of typed records;
each program is checked before it runs, and each run is described by a
structured report of its effects.

<img src="branding/readme/undo.gif" width="720" alt="Terminal recording of nurt: nurt replace changes mode = production to mode = staging in app.conf and reports an operation identifier; nurt history lists the operation; nurt undo with that identifier restores mode = production, which nurt read confirms.">

The recording shows a change to a file, the operation in the history and its
undo. The script `branding/readme/record-undo-demo.py` runs the commands with
the `nurt` executable and produces the animation.

## Status

The current version is 0.1.13; the first release was 0.1.0. The language front
end, the engine, the command catalog, the undo log, the command line
program, the Model Context Protocol server, the language server, the C
interface (with the language front end from 0.1.13) and the interpreters that run batch files, PowerShell scripts,
Node.js programs and npm packages under the names `cmd`, `pwsh`, `node`, `npm`
and `npx` are implemented and work together. Release 0.1.13 provides archives
for Linux (glibc and musl, x86_64 and aarch64), Windows (MSVC, x86_64 and
aarch64) and macOS (x86_64 and aarch64). The
release is not stable: the language, the syntax tree, the command catalog, the
report format and the library interfaces may change between 0.x versions. The
changes of each release are listed in the [changelog](CHANGELOG.md).

## Design

- One executable per operating system (`nurt`, `nurt.exe`) for Linux, macOS
  and Windows, with no tools to install besides the system itself. The glibc
  build for Linux links the system libraries `libc.so.6`, `libm.so.6` and
  `libgcc_s.so.1` dynamically (the `.deb` and `.rpm` packages declare them);
  the other libraries are part of the executable;
  the musl build for Linux is linked statically.
- File, text, archive, document, code, version control and network operations
  are implemented in the program and do not invoke external tools. System
  administration on Linux (kernel parameters, mounts, kernel modules, routes,
  DNS, clock and power) uses system calls, netlink and D-Bus where the
  interface is available; accounts, groups, disks, the firewall and packages
  use the programs of the system, which are also the fallback when an
  interface is missing (the note `native_fallback`).
- Stages exchange records with named fields (files, lines, matches, processes)
  instead of unstructured text.
- Names, parameters and types are validated against the command catalog
  before any effect takes place. Errors carry a stable code, a position and a
  correction.
- Each run returns a report of its effects in text, JSON or Markdown form; the
  report schema is published in the `spec` directory.
- File changes are recorded in a trash and can be reviewed and undone.
- The engine is the Rust crate `nurt-core`, which the command line program and
  the Model Context Protocol server link directly. The C interface (`libnurt`,
  `nurt.h`) exposes the same engine to the bindings of other languages and is
  not used by the command line program or by the server. Up to 0.1.9 the
  engine of `libnurt` had no language front end in a production build, so every
  request that needs a program failed there with `E_UNSUPPORTED`; from 0.1.13
  `libnurt` carries the language front end of the executable. The process
  backend of the bindings (`nurt serve --stdio`) remains the one that keeps a
  fault of the engine out of the host.

## Example

The following program lists the 20 largest Go source files changed during the
last day:

```text
find "/home/user/project" glob: "**/*.go"
  |> filter size > 1mb and modified > ago(24h)
  |> sort size order: desc
  |> first 20
```

## Installation

The commands below are taken from the installation instructions on the website:
[Installation](https://nurt.danaco-group.pl/docs/guide/installation/) and
[Platforms and installation](https://nurt.danaco-group.pl/product/platforms/).
Release 0.1.13 provides archives for Linux, Windows and macOS (x86_64 and
aarch64); the program can also be built from source (see
[Building from source](#building-from-source)).

### Linux and macOS

```sh
curl -fsSL https://nurt.danaco-group.pl/install.sh | sh
```

The script installs `nurt` into `$HOME/.local/bin` without elevated privileges
and verifies the SHA-256 checksum of the archive against `checksums.txt`. For a
system-wide installation run it as root with `--bin-dir /usr/local/bin`.

### Windows

```powershell
irm https://nurt.danaco-group.pl/install.ps1 | iex
```

The script installs `nurt.exe` into `%LOCALAPPDATA%\Programs\Nurt\bin` for the
current user and adds the directory to the user `PATH`; administrator
privileges are not required. To install for all users, start PowerShell as
administrator and set the scope before the call:

```powershell
$env:NURT_SCOPE = 'machine'
irm https://nurt.danaco-group.pl/install.ps1 | iex
```

Every release also contains a setup wizard for each Windows architecture,
`nurt-<version>-<target>-setup.exe`. The parameter `/S` runs it without a
window.

### Package managers

| System | Command |
|---|---|
| Debian, Ubuntu | `apt install nurt` after adding the repository (below) |
| Fedora, RHEL | `dnf install nurt` |
| macOS, Linux | `brew install DanacoOfficial/tap/nurt` |
| Windows | `winget install Danaco.Nurt` |
| Windows | `scoop install nurt` |
| Windows | `choco install nurt` |

Add the apt repository before the first `apt install`:

```sh
sudo install -d /etc/apt/keyrings
sudo curl -fsSL https://nurt.danaco-group.pl/danaco-nurt.asc -o /etc/apt/keyrings/danaco-nurt.asc
sudo curl -fsSL https://raw.githubusercontent.com/DanacoOfficial/danaco-nurt/main/packaging/apt-repo/nurt.sources \
    -o /etc/apt/sources.list.d/nurt.sources
sudo apt update
sudo apt install nurt
```

### Release archives

The [GitHub releases](https://github.com/DanacoOfficial/danaco-nurt/releases)
contain the archives `nurt-<version>-<target>` (`.tar.gz` for Linux, `.zip` for
Windows) for the targets `x86_64-unknown-linux-gnu`,
`aarch64-unknown-linux-gnu`, `x86_64-unknown-linux-musl`,
`aarch64-unknown-linux-musl`, `x86_64-pc-windows-msvc` and
`aarch64-pc-windows-msvc`, together with the file `checksums.txt` (SHA-256) and
its signature `checksums.txt.asc`.

Check the installed program with:

```sh
nurt --version
```

The full instructions, including the verification of signatures, the options of
the installation scripts and the setup wizard, are on the website:
[nurt.danaco-group.pl/docs/guide/installation/](https://nurt.danaco-group.pl/docs/guide/installation/).

## Building from source

Requirements:

- Rust, installed with [rustup](https://rustup.rs). The required toolchain is
  pinned in `rust-toolchain.toml` and is installed automatically by `rustup`.
- A C compiler (bundled components such as SQLite and tree-sitter grammars are
  compiled from source).

Build:

```sh
git clone https://github.com/DanacoOfficial/danaco-nurt.git
cd danaco-nurt
cargo build --release --locked
```

The executable is written to `target/release/nurt` (`target\release\nurt.exe`
on Windows).

Run the test suite:

```sh
cargo nextest run --workspace --locked
cargo test --workspace --doc --locked
```

While you change the code, run only the crates that the change touches
(`cargo nextest run -p <crate>` or `tests/run-all.sh --scope changed`);
the full check runs once, on the pull request and in the release. See
[CONTRIBUTING.md](CONTRIBUTING.md#checks-before-a-pull-request).

## Repository layout

| Path | Content |
|---|---|
| `crates/` | Rust crates of the engine, the command line program and the libraries |
| `spec/` | Specification: language, syntax tree, schemas, reports, trash |
| `catalog/` | Command catalog (signatures and descriptions of commands) |
| `docs/` | User and integrator documentation, contribution conventions |
| `tables/` | Data tables used by the engine and its tests |
| `tools/` | Scripts for continuous integration and maintenance |

## Contributing

Contributions are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md) before
opening a pull request. All participants are expected to follow the
[Code of Conduct](CODE_OF_CONDUCT.md).

## Security

Do not report security vulnerabilities in public issues. Follow the process
described in [SECURITY.md](SECURITY.md).

## License

Danaco Nurt is licensed under the [Apache License, Version 2.0](LICENSE).
Distributions must include the [NOTICE](NOTICE) file. The License does not
grant permission to use the names "Danaco" or "Danaco Nurt" beyond the
customary description of the origin of the product; see
[docs/conventions/naming.md](docs/conventions/naming.md).

Copyright 2026 Danaco Holding Group Sp. z o.o.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
