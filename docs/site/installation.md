---
title: Installation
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
<!-- Version:          0.1.18, 2026-12-18 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->
# Installation

Danaco Nurt is one executable for each operating system: `nurt` on Linux and macOS, `nurt.exe` on Windows. The musl build for Linux and the Windows build have no runtime dependencies. The glibc build for Linux links the system libraries `libc.so.6`, `libm.so.6` and `libgcc_s.so.1` dynamically.

## Systems and archives

The code is built and tested on the systems of the first table. The second table lists the release archives of release 0.1.18.

| System | Architectures of the code | Release archive | Tests |
|---|---|---|---|
| Linux | x86_64, aarch64 | glibc and musl, each x86_64 and aarch64 | continuous integration |
| Windows | x86_64, aarch64 | MSVC, x86_64 and aarch64 | continuous integration |
| macOS | x86_64, aarch64 | x86_64 and aarch64, since 0.1.11 | continuous integration on macOS runners |

| Target of the archive | System |
|---|---|
| `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu` | Linux with glibc |
| `x86_64-unknown-linux-musl`, `aarch64-unknown-linux-musl` | Linux, static executable |
| `x86_64-pc-windows-msvc`, `aarch64-pc-windows-msvc` | Windows 10 or later |
| `x86_64-apple-darwin`, `aarch64-apple-darwin` | macOS |

The setup program for Windows requires Windows 10 version 1809 (build 17763) or later and checks it after it starts. `nurt.exe` is built with a Rust toolchain whose Windows targets support Windows 10 and later.

## Release artifacts

| Channel | Identifier | State |
|---|---|---|
| GitHub release | `github.com/DanacoOfficial/danaco-nurt` | archives and `checksums.txt` |
| Container image | `ghcr.io/danacoofficial/nurt` | published with every release |
| winget | `Danaco.Nurt` | submitted when a release is published; available once Microsoft accepts the package |
| apt, dnf | `nurt` | published with every release |
| Homebrew, Scoop | `danacoofficial/nurt/nurt`, `danaco/nurt` | published with every release |
| Chocolatey | `nurt` | submitted with every release; a version is available after its review |
| npm | `@danaco-nurt/nurt` | published with every release |
| PyPI | `nurt` | published with every release |
| NuGet (library binding) | `Danaco.Nurt` | published with every release |
| Maven (library binding) | `pl.danaco-group:nurt` | published with every release |

Every release publishes the SHA-256 sums of its artifacts in `checksums.txt` and the detached OpenPGP signature of that file in `checksums.txt.asc`. The releases from 0.1.8 are signed with the key of the fingerprint `F6F1 FF0D A87F DE26 E453  7B50 C54E D0C4 ED9C 0643`, and the releases 0.1.0 to 0.1.7 with the key of the fingerprint `5BEC C5F4 067A 8392 8961  8DB7 65E3 E606 1204 E0FC`. The installers `install.sh` and `install.ps1` verify the sum before they place the executable.

## Install on Linux and macOS

```text
curl -fsSL https://nurt.danaco-group.pl/install.sh | sh
```

The script installs `nurt` into `$HOME/.local/bin` and needs no privileges. Next to `nurt` it creates the symbolic links `sh`, `bash`, `pwsh`, `powershell`, `node`, `npm` and `npx` to it (see the section "Run without bash, PowerShell, cmd and Node.js"); a file of one of those names that is not a link to `nurt` stays as it is. The script names the links it creates and the programs of the system that they take the place of where the installation directory comes first in `PATH`, as `/usr/local/bin` does on most systems. `--no-interpreter-links` creates no links. On Linux it takes the glibc archive, whose executable also loads builtins of bash (`enable -f`), and starts it once; a system that does not run it, and a system with musl, gets the static musl archive. `Add-Type` with C# and the .NET objects of PowerShell need a .NET SDK: when the machine has none, the script downloads the current long-term release with the installation script of Microsoft into `$HOME/.dotnet`, or into `/usr/local/share/dotnet` when it runs as root. The SDK is a part of the installation: when it cannot be downloaded, the script ends with an error and installs nothing. `--no-dotnet` leaves the SDK out. The archive also holds the OpenSSL component (see the section "The OpenSSL component"), which the script installs into `$HOME/.local/lib/nurt/openssl`, that is `lib/nurt/openssl` next to the installation directory. For a system-wide installation run the script as root with `--bin-dir /usr/local/bin`. The option `--public-key` verifies the signature of `checksums.txt` with the given public key; the fingerprints of the signing keys are in the section "Release artifacts".

## Install on Windows

```text
irm https://nurt.danaco-group.pl/install.ps1 | iex
```

By default the script installs for the current user. `nurt.exe` goes to `%LOCALAPPDATA%\Programs\Nurt\bin`, the documentation to `%LOCALAPPDATA%\Programs\Nurt\doc`, and the directory of the executable is added to the `PATH` of the user. No administrator privileges are needed. `Add-Type` with C# and the .NET objects of PowerShell use an installed .NET SDK or the .NET Framework that Windows contains; when the machine has neither, the script downloads the .NET SDK with the installation script of Microsoft, and installs nothing when the download fails. `NURT_DOTNET=0` leaves the SDK out. The OpenSSL component goes to the folder `openssl` next to `nurt.exe`.

To install for all users, start PowerShell with "Run as administrator" and set the scope before the call:

```text
$env:NURT_SCOPE = 'machine'
irm https://nurt.danaco-group.pl/install.ps1 | iex
```

The scope `machine` installs into `%ProgramFiles%\Nurt` and changes the `PATH` of the machine. The variable `NURT_INSTALL_DIR` selects another directory for the executable.

### Windows setup

Every release carries a setup wizard for each Windows architecture, `nurt-<version>-<target>-setup.exe` with the target `x86_64-pc-windows-msvc` or `aarch64-pc-windows-msvc`. The file contains the program archive of the same release, so it needs no network. The wizard runs on Windows 10 version 1809 or later and on Windows 11; its interface is in English and it needs no web runtime.

1. Download the file for the architecture of the computer and check its sum against `checksums.txt` of the release.
2. Start the file. A short animation plays; a key or a click skips it.
3. Welcome: the wizard checks the Windows version, the architecture and the free space.
4. Licence: the text of `LICENSE` and `NOTICE`; the licence needs no acceptance, and Next is always enabled.
5. Location: choose "Only for me" (`%LOCALAPPDATA%\Programs\Nurt`, no administrator rights) or "For all users of this PC" (`%ProgramFiles%\Nurt`; Windows asks for administrator approval when the installation starts), and the folder of `nurt.exe`.
6. Options: add the folder to `PATH`, install the documentation, create Start menu, desktop and Quick Launch shortcuts, add a Windows Terminal profile (optionally as the default profile), add tab completion to PowerShell, write a first `nurt.toml`, and "Use nurt in place of cmd, PowerShell and Node.js" (off by default; `cmd`, `powershell`, `node` and `.bat` and `.ps1` files start Nurt instead of those programs, meant for a computer without them) with its sub-option "Replace cmd.exe everywhere" (off by default, for all users only).
7. Review, then Install: the wizard verifies the SHA-256 sum of the embedded archive, copies the files and makes the changes. An error or Cancel undoes every change made so far.
8. Finish: choose whether to open a terminal and start `nurt` and whether to show the documentation, then close the wizard.

Every change is recorded in the log `setup-log.jsonl` in the installation folder (format `nurt-setup-log/1`). The program is listed in "Installed apps"; its entry, the shortcut "Uninstall Danaco Nurt" and `uninstall.exe` in the installation folder reverse the installation log and remove the program, its shortcuts, its `PATH` entry and its Windows Terminal profile. `nurt.toml` stays unless `--remove-config` is given. Starting the setup again on an installed computer offers Repair (or Update, when the setup carries another version), Restore (when an earlier update kept the previous version) and Undo.

An update to another version moves the whole earlier installation to `backup\` in the installation folder before the new version is placed, so that the folder then holds exactly the files of the new version and nothing of the earlier one stays behind. One previous version is kept. Restore in the wizard, or `--restore-previous`, swaps the two versions: the previous one comes back and the newer one waits in `backup\`, so that a second Restore returns to it. Undo removes `backup\` together with the program. A folder that the program shares with other programs keeps no previous version; there the update replaces the files one by one.

The installation folder holds `bin\nurt.exe` with the interpreter names, the texts of the product `README.md`, `CHANGELOG.md` and `SECURITY.md`, the license texts `LICENSE`, `NOTICE` and `THIRD-PARTY-NOTICES` (the third-party crates of the program with their licenses), `uninstall.exe`, `nurt.ico`, `setup-log.jsonl` and, when the documentation was chosen, `doc\` with this documentation. A folder not named `bin` that the program shares with other programs gets `nurt.exe` and the license texts only.

The silent mode installs without a window:

```text
nurt-0.1.18-x86_64-pc-windows-msvc-setup.exe /S
nurt-0.1.18-x86_64-pc-windows-msvc-setup.exe /S --scope machine --terminal-profile --completions
nurt-0.1.18-x86_64-pc-windows-msvc-setup.exe /S --dir=D:\Tools\Nurt\bin --no-path
nurt-0.1.18-x86_64-pc-windows-msvc-setup.exe /S --undo
```

| Switch | Effect |
|---|---|
| `/S`, `--silent` | No window; the exit code reports the result. |
| `--scope user\|machine` | For the current user (default) or for all users. |
| `--dir <path>`, `/D=<path>` | Folder of `nurt.exe`. |
| `--no-path`, `--no-docs`, `--no-start-menu`, `--no-config` | Leave out `PATH`, the documentation, the Start menu shortcuts or `nurt.toml`. |
| `--desktop`, `--quick-launch` | Create the desktop or the Quick Launch shortcut. |
| `--interpreters`, `--no-interpreters`, `--replace-cmd` | Use Nurt in place of cmd, PowerShell and Node.js (the interpreter names, `ComSpec` and the file types; off by default); leave them out; replace `cmd.exe` everywhere through Image File Execution Options (all users only; implies `--interpreters`). |
| `--terminal-profile`, `--terminal-default`, `--completions` | Add the Windows Terminal profile, make it the default profile, add tab completion to PowerShell. |
| `--version <X.Y.Z>` | Fail unless the setup carries this version. |
| `--repair`, `--restore-previous`, `--undo`, `--remove-config` | Install again over an installation, put back the previous version kept in `backup\`, reverse the log, also remove `nurt.toml`. |
| `--no-animation`, `--log <file>`, `-h` | Open the window without the animation, name the log file, print the usage. |

Exit codes: 0 done, 1 failed and rolled back, 2 invalid arguments, 3 requirements not met, 4 administrator approval declined.

The release signs `nurt.exe` and the setup files with Authenticode. Since 0.1.6 the signer is `CN=Danaco Holding Group Sp. z o.o.` (`packaging/release/danaco-nurt-codesign.pem`), and its certificate is issued by the certification authority of the company, `CN=Danaco Holding Group Root CA` (`packaging/release/danaco-root-ca.pem`, valid to 2046-12-03, SHA-256 `72:A6:A4:F3:70:53:47:0E:03:37:0D:1C:D7:E5:FA:E2:48:35:9A:65:44:56:82:A7:23:30:82:41:C2:D2:E6:D0`). Windows trusts the signature only after the authority is installed. Compare the SHA-256 value with the output of `certutil -hashfile danaco-root-ca.pem SHA256`, then run as administrator `copy danaco-root-ca.pem danaco-root-ca.cer` and `certutil -addstore Root danaco-root-ca.cer`, or import the file into "Trusted Root Certification Authorities" (`certmgr.msc`). `Get-AuthenticodeSignature .\nurt.exe` then reports `Status` `Valid` and the signer `CN=Danaco Holding Group Sp. z o.o.`; on Linux and macOS `osslsigncode verify -CAfile packaging/release/danaco-root-ca.pem -in nurt.exe` reports `Signature verification: ok`. The releases 0.1.1 to 0.1.5 are signed with the self-signed certificate `CN=Danaco Nurt` (`packaging/release/danaco-nurt-codesign-0.1.1-0.1.5.pem`); verify them with that file as `-CAfile`. The setup cannot pin `nurt` to the taskbar, because Windows has no supported interface for it; pin the Start menu shortcut by hand. The full description of the files, the log and the build is in `packaging/windows-installer/README.md` of the repository.

### Administrator rights

`nurt.exe` does not ask for elevation. Its manifest declares the execution level `asInvoker`, so the program runs with the rights of the terminal that starts it. Operations that need administrator rights, such as `nurt service install`, changes in the machine part of the registry and writes to system directories, work in a terminal that runs as administrator. The manifest also declares long path support and UTF-8 as the code page of the process.

## The OpenSSL component

The modules `tls` and `https` of the Node.js programs that `nurt` runs use OpenSSL 3.5.9, as Node.js does. OpenSSL is a separate library and a required part of the installation: every channel places it with the program, and an archive that lacks it is not installed. `nurt` is not linked to it, loads it only for such a program and never uses the OpenSSL of the system. All other parts of `nurt` use the built-in TLS engine rustls.

| Installation | Folder of the component |
|---|---|
| `install.sh` | `lib/nurt/openssl` next to the installation directory |
| `install.ps1`, the setup wizard, Scoop, Chocolatey and winget | `openssl` next to `nurt.exe` |
| `.deb` and `.rpm` | `/usr/lib/nurt/openssl` |
| Homebrew | `lib/nurt/openssl` of the formula |

Two builds have no component: the static musl executable, which loads no libraries, and Windows on aarch64. There `tls` and `https` use rustls, which has no TLS 1.0 and 1.1, no PSK and no renegotiation. When you copy the program by hand from an archive, copy the folder `openssl` with it. The variable `NURT_OPENSSL` names another file of the component; the value `0` switches it off. The component is built from the unmodified sources by `packaging/openssl/build-openssl.sh` and is licensed under the Apache License 2.0.

## The .NET SDK in the packages

`Add-Type` with C# and the .NET objects of PowerShell run on .NET, which every channel brings with Nurt when the machine has none:

| Channel | How .NET is installed |
|---|---|
| `install.sh` | the script downloads the SDK before it installs `nurt`; without the SDK it installs nothing |
| `.deb` | `postinst` downloads the SDK into `/usr/lib/nurt/dotnet`; without it the configuration of the package fails and `apt-get install -f` repeats it. Removing the package removes that directory |
| `.rpm` | the package requires `dotnet-sdk-10.0` or `dotnet-sdk-8.0`, which `dnf` installs with it |
| Homebrew | the formula depends on the formula `dotnet` |
| Windows, every channel | Windows 10 and 11 contain .NET Framework 4 with its C# compiler; `install.ps1` downloads the SDK where that compiler is absent |
| Container images `nurt-ci` and `nurt-devcontainer` | the images contain the SDK |

The container image `nurt` holds only the static executable and has no .NET.

## Interpreter names in the packages

The executable `nurt` runs as `pwsh` (`powershell`), `node`, `npm` and `npx`, on Linux and macOS also as `sh` and `bash`, and on Windows also as `cmd`, when it is started under that name. The packages register the names in a way that never takes the place of a real program, so that they do not conflict with the packages `bash`, `nodejs` and `powershell`, and after those are removed the names reach Nurt.

| Package | Where the names are | How they are registered |
|---|---|---|
| `.deb` | links to `/usr/bin/nurt` in `/usr/lib/nurt/compat/bin` | `postinst` runs `/usr/lib/nurt/nurt-compat register`: a name that the system manages with `update-alternatives` becomes an alternative with priority 10, a name that is absent becomes a link in `/usr/bin`, a real program is left as it is. `prerm` removes what was registered. |
| `.rpm` | the same directory | `%post` and `%preun` run the same script, with `alternatives`. |
| Homebrew | `$(brew --prefix)/opt/nurt/libexec/compat` | the formula installs the links; the caveats name the directory to add at the end of `PATH`. Removing the formula removes them. |
| Scoop, Chocolatey | folder `compat` next to `nurt.exe` | `nurt-compat.ps1 register` makes `cmd.exe`, `pwsh.exe`, `powershell.exe`, `node.exe`, `npm.exe` and `npx.exe` as hard links (copies where the volume cannot link) and appends the folder to the end of `PATH` (Chocolatey: of the machine; Scoop: of the user). Removing the package runs `nurt-compat.ps1 unregister`. |
| `install.ps1` | the same folder | the same script; `NURT_NO_COMPAT=1` skips it. |
| winget | none | the portable package installs `nurt.exe` only; run `nurt-compat.ps1 register` from the installation folder to make the names. |

The folder is at the end of `PATH` on Windows, so `cmd.exe` of the system and an installed `node.exe` keep precedence; the names reach Nurt where no such program exists. On Linux the priority of the alternative is 10, below the priorities of the packages of the distribution. The names of the setup wizard (at the start of `PATH`, with `ComSpec`) are a separate, stronger registration. `/bin/sh` of a distribution is `dash` or `bash`, which no package of Nurt replaces.

## Contents of the archives

| Archive | Files |
|---|---|
| Program, Linux and macOS, directory `nurt-<version>-<target>/` | `nurt`, the symbolic links `sh`, `bash`, `pwsh`, `powershell`, `node`, `npm` and `npx` to it, `LICENSE`, `NOTICE`, `THIRD-PARTY-NOTICES`, `README.md`, `CHANGELOG.md`, `SECURITY.md`, `man/`, `completions/`, `doc/` |
| Program, Windows, files at the top level | `nurt.exe`, `LICENSE`, `NOTICE`, `THIRD-PARTY-NOTICES`, `README.md`, `CHANGELOG.md`, `SECURITY.md`, `completions/`, `doc/` |
| Setup wizard, Windows, one file `nurt-<version>-<target>-setup.exe` | the Windows program archive and the wizard that installs it |
| C library, Linux and macOS, directory `nurt-lib-<version>-<target>/` | `libnurt.so.1` or `libnurt.1.dylib`, `nurt.h`, `nurt.pc`, `LICENSE`, `NOTICE`, `THIRD-PARTY-NOTICES` |
| C library, Linux musl, directory `nurt-lib-<version>-<target>/` | `libnurt.a` (static), `nurt.h`, `nurt.pc`, `LICENSE`, `NOTICE`, `THIRD-PARTY-NOTICES` |
| C library, Windows, files at the top level | `nurt.dll`, `nurt.h`, `LICENSE`, `NOTICE`, `THIRD-PARTY-NOTICES` |

The C library archives are published for the targets that have a library; the installers `install.sh` and `install.ps1` install the program archive only.

The directory `doc/` holds this documentation as a site that works offline; open `doc/index.html`. The directory `completions/` holds the completion scripts for Bash, Zsh, Fish, PowerShell and Elvish.

## Run without bash, PowerShell, cmd and Node.js

The executable `nurt` is also the interpreter of `cmd`, `pwsh` (`powershell`), `node`, `npm` and `npx`, and on Linux and macOS of `sh` and `bash`: it runs the scripts and the commands written for them, and the programs of the machine that call those names find Nurt. After the installation the programs can be removed; the installation does not depend on them.

The interpreter of `sh` and `bash` is a part of the Linux and macOS builds only. On Windows `nurt sh` and `nurt bash` end with a message that says so, no package makes `sh.exe` or `bash.exe`, and a bash that is installed there (Git for Windows, WSL) stays as it is; `nurt migrate` translates bash scripts on every system.

| System | What the installation registers |
|---|---|
| Linux and macOS | The links `sh`, `bash`, `pwsh`, `powershell`, `node`, `npm` and `npx` to `nurt` in the installation folder (`$HOME/.local/bin`, or the `--bin-dir` folder). A program that starts `/bin/sh` or `/bin/bash` by its full path reaches the program of the system until `/bin/sh` or `/bin/bash` itself names `nurt`. |
| Windows | With the option "Use nurt in place of cmd, PowerShell and Node.js" of the setup (off by default; `--interpreters`), in the folder of `nurt.exe`: `cmd.exe`, `pwsh.exe`, `powershell.exe`, `node.exe`, `npm.exe` and `npx.exe`, made as hard links to `nurt.exe` (copies when the folder is on a volume that cannot link). The folder goes to the start of `PATH`, `ComSpec` names its `cmd.exe`, and the commands that open `.bat`, `.cmd` and `.ps1` files start Nurt (`cmd /S /C`, and `pwsh -File` for the verb "Run with PowerShell"). The option "Replace cmd.exe everywhere" also sets the `Debugger` value of Image File Execution Options for `cmd.exe`, so that Windows starts Nurt in place of every `cmd.exe`, also when a program names `C:\Windows\System32\cmd.exe`. |

For all users the folder goes to the `PATH` of the machine, which Windows reads before the `PATH` of the user; with the installation for the current user the names of `System32` stay first in the search, and `ComSpec` of the user is the part that takes effect. Every change is recorded in the log of the setup and reversed by the undo; a value that somebody changed after the setup wrote it is left as it is.

To run a machine without the programs:

1. Install Nurt (on Windows with the option "Use nurt in place of cmd, PowerShell and Node.js") and check that the names answer: `node --version`, `pwsh -Command 1+1`, on Linux and macOS `bash -c "echo ok"` and on Windows `cmd /C ver` print the answers of Nurt. `nurt doctor` lists a subcommand that the build does not contain.
2. Remove the programs with the tool that installed them: `apt remove nodejs npm`, `brew uninstall node`, `winget uninstall OpenJS.NodeJS` for Node.js; `winget uninstall Microsoft.PowerShell` or `apt remove powershell` for PowerShell 7. Windows PowerShell 5.1 and `cmd.exe` are parts of Windows: their files stay on the disk, and with the installation for all users and the option "Replace cmd.exe everywhere" no start of them takes place. `bash` and `sh` of a Linux distribution are required by its own packages; remove them only on a system whose packages do not need them.
3. Programs that run a batch file or a shell line through `run` need no program of the system either: `run ["cmd", "/C", "..."]` and, on Linux and macOS, `run ["bash", "-c", "..."]` start the interpreter of Nurt when `PATH` has no such program; `bash`, `sh`, `dash` and `ash` run only when `run.denied_shells` does not name them (by default it names them).

`install.ps1`, winget, Scoop and Chocolatey install `nurt.exe` only; the names, `ComSpec` and the file types are made by the setup wizard (or its silent mode).

## Build from source

The build needs a Rust toolchain installed with rustup and a C compiler. The toolchain version is pinned in `rust-toolchain.toml`.

```text
git clone https://github.com/DanacoOfficial/danaco-nurt.git
cd danaco-nurt
cargo build --release --locked
```

The executable is written to `target/release/nurt` (`target\release\nurt.exe` on Windows).

## Verification

```text
nurt --version
```

The command prints the version, the copyright line and the license; the format is described in [Command line](command-line.md). `nurt doctor` reports the properties of the file system, the permissions, the service and the language servers that it found.

## License

The program is free of charge for private and commercial use under the Danaco Nurt License 1.0. Distributions include the files `LICENSE`, `NOTICE` and `THIRD-PARTY-NOTICES`. See [Compatibility](compatibility.md) for the use of the name.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
