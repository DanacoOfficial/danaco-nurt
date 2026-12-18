<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           packaging/README.md -->
<!-- Responsibility:   Overview of the package definitions and installers of Danaco Nurt and how to build and install each of them. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.13, 2026-12-18 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Packaging

Danaco Nurt is a command shell and language where every change can be undone. This directory holds its package definitions and installers.

## Installation

| System | Command |
|---|---|
| Debian, Ubuntu | `apt install nurt` (repository setup below) |
| Fedora, RHEL | `dnf install nurt` |
| macOS, Linux | `brew install DanacoOfficial/tap/nurt` |
| Windows | `nurt-<version>-<target>-setup.exe` (setup wizard, section "Windows setup wizard" below) |
| Windows | `winget install Danaco.Nurt` |
| Windows | `scoop install nurt` |
| Windows | `choco install nurt` |
| Linux, macOS | `curl -fsSL https://nurt.danaco-group.pl/install.sh \| sh` |
| Windows | `irm https://nurt.danaco-group.pl/install.ps1 \| iex` |

The installed program is checked with `nurt version`; the first output line has the form `nurt <version>`.

### apt repository

Install the public signing key and the source definition, then install the package:

```sh
sudo install -d /etc/apt/keyrings
sudo curl -fsSL https://nurt.danaco-group.pl/danaco-nurt.asc -o /etc/apt/keyrings/danaco-nurt.asc
sudo curl -fsSL https://raw.githubusercontent.com/DanacoOfficial/danaco-nurt/main/packaging/apt-repo/nurt.sources \
    -o /etc/apt/sources.list.d/nurt.sources
sudo apt update
sudo apt install nurt
```

The `Signed-By` field of `nurt.sources` restricts the key to this repository.

### Installation scripts

`install.sh` installs `nurt` to `$HOME/.local/bin` without elevated privileges. It verifies the SHA-256 digest of the archive against `checksums.txt` of the release. When a public key is given and `gpg` is installed, it also verifies `checksums.txt.asc`.

| Option | Environment variable | Default |
|---|---|---|
| `--version VERSION` | `NURT_VERSION` | latest release |
| `--bin-dir DIR` | `NURT_INSTALL_DIR` | `$HOME/.local/bin` |
| `--public-key FILE\|URL` | `NURT_PUBLIC_KEY` | none |
| `--no-interpreter-links` | `NURT_INTERPRETER_LINKS=0` | links are created |
| | `NURT_RELEASES_URL` | `https://github.com/DanacoOfficial/danaco-nurt/releases` |

Next to `nurt`, `install.sh` creates the symbolic links `sh`, `bash`, `pwsh`, `powershell`, `node`, `npm` and `npx` to it: the executable runs the compatibility interpreter of the name it is started under, so those programs can be removed from the machine. A file of one of those names that is not a link to `nurt` stays as it is, and the script says so.

`install.ps1` takes `NURT_VERSION`, `NURT_INSTALL_DIR` (default `%LOCALAPPDATA%\Programs\Nurt\bin`), `NURT_NO_PATH_UPDATE` and `NURT_RELEASES_URL` from the environment, verifies the SHA-256 digest and adds the directory to the user `PATH`.

## Release archives

The release job publishes the archives of every target and `checksums.txt` in the format of `sha256sum`. `pack.py` assembles them: the program archive `nurt-<version>-<target>` and, when `--library` is given, the library archive `nurt-lib-<version>-<target>`. `checksums.txt` lists both kinds, and `checksums.txt.asc` signs both. The macOS archives are built by the job `macos` of `release.yml` (both targets on an Apple silicon runner; the library is `libnurt.1.dylib` with the install name `@rpath/libnurt.1.dylib`); the release command `tools/release/release.sh` downloads them, adds them to the archives that `build-release.sh` builds on the server and to `checksums.txt`, and then signs the file.

| Target | Archive | Used by |
|---|---|---|
| `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu` | `nurt-<version>-<target>.tar.gz`, `nurt-lib-<version>-<target>.tar.gz` | deb, rpm, Homebrew on Linux, `install.sh` when the release has no musl archive |
| `x86_64-unknown-linux-musl`, `aarch64-unknown-linux-musl` | `nurt-<version>-<target>.tar.gz` | `install.sh` (preferred), the container images, the GitHub Action `setup-nurt` and the dev container feature; optional, a release without them is installed from the glibc archives by `install.sh` only |
| `x86_64-apple-darwin`, `aarch64-apple-darwin` | `nurt-<version>-<target>.tar.gz`, `nurt-lib-<version>-<target>.tar.gz` | `install.sh`, Homebrew |
| `x86_64-pc-windows-msvc`, `aarch64-pc-windows-msvc` | `nurt-<version>-<target>.zip`, `nurt-lib-<version>-<target>.zip` | winget, Scoop, Chocolatey, `install.ps1` |
| `x86_64-pc-windows-msvc`, `aarch64-pc-windows-msvc` | `nurt-<version>-<target>-setup.exe` | direct download; embeds the program archive of the same target |
| source | `nurt-<version>-source.tar.gz` | Homebrew core formula |

The placeholder `@SHA256:lib-<target>@` of `render.py` reads the digest of the library archive of a target.

The program archive of Linux and macOS contains the directory `nurt-<version>-<target>/` with:

| Path | Content | Required |
|---|---|---|
| `nurt` | executable | yes |
| `sh`, `bash`, `pwsh`, `node`, `npm`, `npx` | symbolic links to `nurt`, the names of the compatibility interpreters | yes |
| `LICENSE`, `NOTICE`, `README.md`, `CHANGELOG.md`, `SECURITY.md` | texts | yes |
| `THIRD-PARTY-NOTICES` | the third-party crates of the program with their license texts, written by `tools/release/third_party_notices.py` (`--third-party` of `pack.py`) | yes in a release |
| `branding/` | the images that `README.md` shows, under the paths of the repository | yes |
| `man/man1/*.1` | manual pages | no |
| `completions/nurt.bash`, `completions/_nurt`, `completions/nurt.fish` | shell completions | no |
| `doc/` | the documentation site | no |
| `service/` | unit files of the service mode | no |

The library archive contains the directory `nurt-lib-<version>-<target>/` with:

| Path | Content | Required |
|---|---|---|
| `libnurt.so.1` | shared library (glibc Linux); `libnurt.1.dylib` on macOS | yes |
| `nurt.h`, `nurt.pc` | C header and pkg-config file; `nurt.pc` defines `prefix`, `libdir` and `includedir` on separate lines | yes |
| `LICENSE`, `NOTICE` | license texts | yes |
| `THIRD-PARTY-NOTICES` | the third-party crates of the library with their license texts (`--library-third-party` of `pack.py`) | yes in a release |

On musl targets (`x86_64-unknown-linux-musl`, `aarch64-unknown-linux-musl`) the library archive holds the static library instead: `--library` points to `libnurt_ffi.a`, which `pack.py` packs as `libnurt.a` next to `nurt.h`, `nurt.pc`, `LICENSE` and `NOTICE`. In `nurt.pc` of a musl archive `Libs:` is `-L${libdir} -lnurt` and `Libs.private:` lists the system libraries of a static link, so that `pkg-config --static --libs nurt` is enough to link a C program (`examples/c/hello.c` is the example; `tools/release/build-release.sh` builds and runs it). On musl the library is static (`libnurt.a`) and must not be linked into one program with another static library written in Rust.

The musl archive is built with the target `x86_64-unknown-linux-musl` (`rustup target add x86_64-unknown-linux-musl`) and `zig cc` as the C compiler of the target. The job `musl` of the workflow `release.yml` (the copy `packaging/ci/release.yml`) does exactly this and uploads the archive as the artifact `musl-archive`. The C compiler and the linker are set apart: the compiler is the script `packaging/release/zig-cc-musl.sh`, which runs `zig cc -target x86_64-linux-musl` (the executable of zig is taken from `ZIG`, `zig` by default) and drops the option `--target=...` that the `cc` crate adds; the linker is the default `cc`:

```sh
rustup target add x86_64-unknown-linux-musl
export CC_x86_64_unknown_linux_musl="$PWD/packaging/release/zig-cc-musl.sh"
export CFLAGS_x86_64_unknown_linux_musl="-fno-sanitize=undefined"
cargo build --release --target x86_64-unknown-linux-musl -p nurt-cli
python3 -I packaging/release/pack.py --root . --version <version> --target x86_64-unknown-linux-musl \
    --binary target/x86_64-unknown-linux-musl/release/nurt --output archives --completions <dir> --site <dir>
```

The linker stays the default `cc`: `zig cc` as the linker adds a second C runtime start file to the one of the Rust target and the link fails with a duplicate `_start`. `-fno-sanitize=undefined` is needed because `zig cc` enables the undefined behavior sanitizer by default and `aws-lc-sys` then leaves `__ubsan_handle_type_mismatch_v1` undefined. The result is a static-pie executable with no `NEEDED` entries; `release.yml` checks it with `check-dependencies.sh`.

`build-deb.sh` takes the library archive with `--lib-artifact`; `nurt.spec.in` lists it as `Source1`.

Windows archives hold their files at the top level: the program archive `nurt.exe`, `LICENSE`, `NOTICE`, `THIRD-PARTY-NOTICES`, `README.md`, `CHANGELOG.md`, `SECURITY.md`, `completions/` and `doc/`; the library archive `nurt.dll`, `nurt.h`, `LICENSE`, `NOTICE` and `THIRD-PARTY-NOTICES`.

`tools/release/third_party_notices.py --root <repository> --target <target> --output <file> [--package nurt-ffi]` writes `THIRD-PARTY-NOTICES`: the crates that `cargo metadata --filter-platform <target>` resolves as normal dependencies of `nurt-cli` (or of `nurt-ffi`), without procedural macros, build and development dependencies and the packages of the repository, except the copies under `crates/third_party/`. Each crate is listed with its version, license expression and repository, and with the license files that it distributes (`LICENSE*`, `LICENCE*`, `COPYING*`, `COPYRIGHT*`, `NOTICE*`); a text shared by several crates is written once. A crate of the registry without a license file gets the standard text of its license from `packaging/release/license-texts/` (MIT, BSD-3-Clause, Zlib, the LLVM exception; Apache-2.0 is the file `LICENSE`) with the authors of its manifest; a copy under `crates/third_party/` without a license file points to `NOTICE`. A crate with neither a license expression nor a license file stops the release (exit code 1). `tools/release/build-release.sh` and the job of macOS of `release.yml` run it for every target before `pack.py`. The packages only deliver the service files; `nurt service install` installs the service.

### Windows setup wizard

`nurt-<version>-<target>-setup.exe` is built by `tools/release/build-release.sh` after the Windows program archive of the same target is packed. The wizard (`windows-installer/`) embeds that archive and its SHA-256 sum: the script passes the archive in `NURT_SETUP_PAYLOAD` and the sum computed by `sha256sum` in `NURT_SETUP_PAYLOAD_SHA256`, and the build stops when the file and the sum differ. A first build of the wizard without the archive is the uninstaller; the script signs it and passes it in `NURT_SETUP_UNINSTALLER`, and the setup writes it as `uninstall.exe` instead of a copy of itself. The version of the package `nurt-setup` in `windows-installer/Cargo.toml` must equal the version of the release.

The release directory then holds, for each Windows target:

| File | Content | Listed in `checksums.txt` |
|---|---|---|
| `nurt-<version>-<target>.zip` | program archive (the same bytes that the wizard embeds) | yes |
| `nurt-lib-<version>-<target>.zip` | library archive | yes |
| `nurt-<version>-<target>-setup.exe` | setup wizard | yes |

`checksums.txt` is written after every file exists, so the sums of the archives and of the setup files describe the files as they are published, and `checksums.txt.asc` signs all of them. With `--codesign` the script signs `nurt.exe` with Authenticode before the archive is packed and the setup file after it is built; the archive is never modified after its sum is computed. The manifests of winget, Scoop and Chocolatey keep the program archive (`.zip`) as their installer; `install.ps1` takes the same archive. The description of the steps, the switches, the installation log and the signing is in `windows-installer/README.md`.

## Dependency check

`tools/ci/check-dependencies.sh [--format elf|pe] FILE...` reads the dynamic section of every file (`readelf -d`, entries `NEEDED`) and fails when a file names a shared library outside the permitted list: `libc.so.6`, `libm.so.6`, `libgcc_s.so.1`, `ld-linux-x86-64.so.2`, `ld-linux-aarch64.so.1` and `linux-vdso.so.1`. A statically linked file passes. The format is taken from the first bytes of the file when `--format` is omitted. The environment variable `READELF` replaces the `readelf` program. The workflow `release.yml` runs the script on `nurt` and `libnurt.so.1` of both glibc archives before it signs the checksums. The check of Windows files (`check_pe`, list `WINDOWS_ALLOWED_DLLS`) is reserved in the script and not implemented. The tests are in `tests/test_check_dependencies.py`.

## Directories

| Directory | Content |
|---|---|
| `release/` | `render.py`, the generator of versions and digests |
| `deb/` | `build-deb.sh`, DEP-5 `copyright`, `postinst` and `postrm` that list and unlist `/usr/bin/nurt` in `/etc/shells`; `build-shell-deb.sh`, `shell-postinst` and `shell-postrm` for the package `nurt-shell` that links `sh`, `bash`, `rbash` and `dash` to `nurt` and replaces the packages `bash` and `dash` |
| `rpm/` | `nurt.spec.in` for `nurt`, `nurt-shell`, `libnurt`, `libnurt-devel`; its `%post` and `%postun` list and unlist `/usr/bin/nurt` in `/etc/shells`, and those of `nurt-shell` list and unlist `/bin/sh`, `/bin/bash` and `/bin/rbash` |
| `apt-repo/` | `mkrepo.py`, `nurt.sources` |
| `homebrew/` | `nurt.rb.in` (release archives), `core/nurt.rb.in` (source build) |
| `windows-installer/` | the Windows setup wizard (Rust, egui), own `Cargo.lock`, outside the workspace |
| `winget/` | manifests, schema version 1.6.0 |
| `scoop/` | `nurt.json.in` with `checkver` and `autoupdate` |
| `chocolatey/` | `nurt.nuspec.in`, `tools/chocolateyinstall.ps1.in` |
| `install/` | `install.sh`, `install.ps1` |
| `tests/` | tests and the container installation check |
| `ci/` | workflows for packaging checks and publication |

## Generating manifests

Files with the suffix `.in` are templates. `render.py` writes them without the suffix to an output directory, using the digests of `checksums.txt`.

```sh
python3 packaging/release/render.py --checksums checksums.txt --output rendered [--version VERSION] [--epoch SECONDS]
```

The version is taken from the archive names when `--version` is omitted. The date placeholders use `--epoch` or `SOURCE_DATE_EPOCH`. The command fails when a placeholder cannot be resolved.

| Placeholder | Value |
|---|---|
| `@VERSION@` | release version |
| `@DEB_VERSION@`, `@RPM_VERSION@`, `@RPM_RELEASE@`, `@CHOCO_VERSION@` | version in the notation of the package format |
| `@DATE@`, `@RPM_DATE@` | release date |
| `@SHA256:<target>@` | digest of the archive of the target; `source` names the source archive |

## Building packages

```sh
SOURCE_DATE_EPOCH=<seconds> sh packaging/deb/build-deb.sh \
    --artifact nurt-<version>-x86_64-unknown-linux-gnu.tar.gz \
    --version <version> --arch amd64 --output debs
```

The script produces `nurt`, `libnurt1` and `libnurt-dev`. The same inputs and `SOURCE_DATE_EPOCH` give identical files. RPM packages are built from the rendered `rpm/nurt.spec` with `rpmbuild -bb`.

The apt repository is generated by `apt-repo/mkrepo.py`:

```sh
python3 packaging/apt-repo/mkrepo.py --packages debs --output apt --suite stable --sign-key <key>
```

The key is a key identifier known to the `gpg` keyring at release time. Without `--sign-key` the repository is not signed.

## Tests

```sh
python3 -I -m unittest discover -s packaging/tests -p 'test_*.py'
```

The tests build the packages and run the scripts against a mock release archive. The checks that require `shellcheck`, `gpg` or `dpkg-deb` are skipped when the program is missing. `tests/container-install.sh` installs the packages in a clean container and checks that `/usr/bin/nurt` is listed in `/etc/shells`; the workflow `ci/packaging.yml` runs it on Debian, Ubuntu and Fedora. `tests/login-shell-scenarios.sh` holds the scenarios of the acceptance check of `nurt` as the login shell of an account (`su -`, `ssh`, `scp`, `rsync`, `git clone` over `ssh`, a script with `#!`, the standard input, the return to bash); it runs as root on a clean Debian 13 machine and is not part of the unit tests.

## Publication workflow

The workflows in `ci/` are installed as `.github/workflows/packaging.yml` and `.github/workflows/release.yml`. `release.yml` builds only the macOS archives and reads no secret; the release command signs on the server. The secrets of the publication channels:

| Secret | Use |
|---|---|
| `RELEASE_SIGNING_KEY` | private key that signs `checksums.txt` and the apt repository |
| `APT_DEPLOY_KEY`, `APT_DEPLOY_TARGET`, `APT_DEPLOY_KNOWN_HOSTS` | upload of the apt repository |
| `TAP_PUSH_TOKEN` | push access to `DanacoOfficial/homebrew-tap` and `DanacoOfficial/scoop-bucket` |
| `WINGET_PUBLISH_TOKEN` | pull requests to `microsoft/winget-pkgs` from the fork `DanacoGroup/winget-pkgs`, read by `packaging-winget.yml` (section "Publication in winget") |
| `CHOCOLATEY_API_KEY` | push to the Chocolatey community repository |

## Workflows of the bindings and integrations on a release

Six workflows other than `release.yml` start when a GitHub release is published (`release: published`). The table gives the state of each publication job and the repository variable that enables a disabled job. A variable that is not set counts as not `true`, so a disabled job is skipped and the run of the release shows no failed job.

| Workflow | Job | State | Enabled by | Cause of the earlier failure |
|---|---|---|---|---|
| `integrations-containers.yml` | `publish` | enabled | none | the check of `checksums.txt` also listed the `nurt-lib-*` musl archives, which the job does not download; the check now takes the lines of `nurt-<version>-*` only |
| `integrations-devcontainer.yml` | `publish` | enabled | none | none since 0.1.2 |
| `bindings-python.yml` | `wheels` | enabled; builds wheels as a workflow artifact and does not upload them to a package index | none | the version check read the first quoted text of `_version.py`, which is its docstring, and compared it with the tag; it now reads `__version__` |
| `bindings-dotnet.yml` | `pack` | disabled for a release | `NURT_NATIVE_BINDINGS` is `true` | the package needs `nurt` and `libnurt` for each of its runtime identifiers; a release carries the macOS archives only after the job `macos` of `release.yml` has run for it, and the `linux-musl-x64` library archive holds only a static library (`libnurt_ffi.a`), which the job does not accept as a shared library |
| `bindings-java.yml` | `package` | disabled | `NURT_NATIVE_BINDINGS` is `true` | the bundle needs the archives of `x86_64-apple-darwin` and `aarch64-apple-darwin`, which a release carries after the job `macos` of `release.yml` has run for it |
| `integrations-vscode.yml` | `publish` | disabled | `VSCODE_PUBLISH` is `true` | `vsce` ended with "Personal Access Token verification has failed" in 0.1.1, 0.1.2 and 0.1.3; the secrets `VSCE_PAT` and `OVSX_PAT` need renewal |

The tests, the `package` job of the VS Code extension and the `pack` job of the .NET binding for a push or a manual run are not affected. Set `NURT_NATIVE_BINDINGS` after a release carries the macOS archives (the job `macos` of `release.yml` provides them) and a shared library for every runtime identifier of the .NET package; the variable stays unset while the `linux-musl-x64` library archive holds only a static library; set `VSCODE_PUBLISH` after the two tokens are valid. The workflow `bindings-dotnet.yml` also runs on `workflow_dispatch` with a tag, which ignores the variable.

## Publication in winget

The workflow `.github/workflows/packaging-winget.yml` starts when a GitHub release is published (`release: published`); a pre-release is skipped. Its jobs:

| Job | Runner | Work |
|---|---|---|
| `render` | `ubuntu-latest` | downloads `checksums.txt`, `checksums.txt.asc` and the two Windows program archives of the release, verifies the signature with `packaging/release/danaco-nurt.asc` and the archive sums with `sha256sum --check`, renders the three winget manifests with `render.py` (the release date is the publication time of the release) and uploads them as the artifact `winget-manifests` |
| `validate` | `windows-latest` | `winget validate --manifest` on the rendered manifests |
| `submit` | `ubuntu-latest`, environment `release` | `packaging/winget/submit.sh <version> <manifest-directory>` with the secret `WINGET_PUBLISH_TOKEN` |

`submit.sh` replaces the producer header of each manifest with the line `# Created by Danaco Official from packaging/winget of github.com/DanacoOfficial/danaco-nurt`, brings the branch `master` of `DanacoGroup/winget-pkgs` level with `microsoft/winget-pkgs` (`merge-upstream`), creates the branch `Danaco.Nurt-<version>` in the fork through the GitHub API with the directory `manifests/d/Danaco/Nurt/<version>/`, and opens the pull request into `microsoft/winget-pkgs:master`. The title is `New package: Danaco.Nurt version <version>` while winget-pkgs has no `manifests/d/Danaco/Nurt`, and `New version: Danaco.Nurt version <version>` afterwards. The script ends with code 0 and no change when winget-pkgs already has the version or the fork has an open pull request for it, so a repeated run is safe. `DRY_RUN=1` prints the manifests without contacting GitHub; the job `render` runs it as a check.

`WINGET_PUBLISH_TOKEN` is a classic personal access token of the account `DanacoGroup` with the scopes `public_repo` (branch in the fork, pull request) and `workflow` (`merge-upstream` of a fork whose upstream changes workflow files). Without the secret the job `submit` fails with the message `GH_TOKEN is empty`. The Microsoft Contributor License Agreement is signed once for the account `DanacoGroup` (in the pull request of 0.1.9) and covers the later pull requests.

A run by hand (`workflow_dispatch` with the input `version`) is started from the tag of the release ("Use workflow from: v<version>"): the templates are those of the release, and the environment `release` admits only the tags `v*`. A release older than the workflow is submitted by hand.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
