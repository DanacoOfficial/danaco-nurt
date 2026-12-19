<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           tools/release/README.md -->
<!-- Responsibility:   Documents Release scripts. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.13, 2026-12-18 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Release scripts

Scripts that build, check and verify a release. They run from any directory and locate the repository from their own path.

The order of a release, the branches and the rule that `main` equals the current release are described in [docs/conventions/branches-and-releases.md](../../docs/conventions/branches-and-releases.md). A release is checked on GitHub Actions from the head of the branch `release-X.Y.Z`: the workflow `release-check.yml` runs the full check and posts the commit status `nurt/release-check`, and the branch is merged into `main` only after the full check is green. The archives of a release are built from the tag `v<version>`: the six Linux and Windows targets and the setup wizards on the server of the project (`build-release.sh --release`, signed with the keys of the signing configuration of the account), the two macOS targets on the macOS runner of GitHub (workflow `release.yml`) at the same time. The release command joins them, signs `checksums.txt` on the server and publishes every file under the one tag.

| Script | Purpose |
|---|---|
| `release.sh <version> [--publish]` | The release command: preflight, version, the pull request into `main` and the release check on GitHub Actions, and with `--publish` the signed tag, the build and signature of the Linux and Windows archives on the machine that runs it, the macOS archives of the workflow `release.yml`, `checksums.txt` with its signature, the GitHub Release and the merge into `main`. |
| `release_ready.py <version> [--root <dir>]` | Checks that the work of a release is complete before its full check: the versions of the components, the dated section of the changelog, the version, the date and the revision of the website and the first entry of its release pages; `release.sh` and the job `Pending status` of `release-check.yml` run it. |
| `after-publish.sh <version> [--work <dir>]` | The steps after the publication of a release; `release.sh --publish` runs it, and it repeats them alone for a published release (see [after-publish.sh](#after-publishsh)). |
| `full-check.sh [<branch>]`, `full-check.sh --local [options of danaco-git-test]` | The full check of a release branch: the workflow `release-check.yml` on GitHub Actions, which posts the commit status `nurt/release-check`; with `--local` the earlier check on the machine that runs it, one call of `danaco-git-test` with the scope `release`. |
| `tests/run-all.sh [--out <dir>] [--base <ref>] [--only <steps>] [--skip <steps>] [--scope full\|changed] [--allow-dirty] [--keep-logs] [--no-cache] [--list]` | Runs every check of the continuous integration workflow `ci.yml` and of the binding workflows on the head of a release branch, with a log per step, a summary and an exit code. |
| `scenarios.sh <nurt> <results-dir>` | Repeats the functional scenarios T01–T21 and 2.11 against a built executable. |
| `build-release.sh <version> <output-dir> [--sign <gnupg-home> <key-id>] [--codesign <p12-file> <password-file>] [--release] [--no-windows] [--no-setup] [--keep-output]` | Builds, packs, checksums and optionally signs the release archives and the Windows setup wizards. |
| `measure_cycle.py [--out <file>] [--steps <steps>]` | Measures the time and the disk use of the compile, test and release build steps. |
| `clean-linux-check.sh <archive.tar.gz>` | Runs a Linux archive in a container of a minimal image. |
| `scenario_table.py <results-file>` | Renders the result lines of `scenarios.sh` as a table; used by `scenarios.sh`. |

## release.sh

```sh
tools/release/release.sh 0.1.10            # prepares: version, check, build; publishes nothing
tools/release/release.sh 0.1.10 --publish  # and publishes
```

One command takes the branch `release-<version>` from the end of the work with the code to the published release, without a question. The release check and the build of the macOS archives run on GitHub Actions; the Linux and Windows archives are built and signed on the machine that runs the command, in its temporary directory, which is removed at the end. It runs on the branch `release-<version>` with a clean work tree whose head equals the head of the branch on GitHub, in this order:

1. **Preflight**: `gh` and its login, the programs of the steps after the publication (`jq`, `osslsigncode`, `unzip`, `sha256sum`, `gpg`), the section of the version in `CHANGELOG.md`, the head of the branch on GitHub, the state of the workflows `release-check.yml` and `release.yml` (active), the secret `WINGET_PUBLISH_TOKEN` of the environment `release`, and the toolchain, the tools and the keys of the local build (`build-release.sh <version> <dir> --release --preflight`). Every problem is in one message, before anything changes.
2. **Version**, when the version of `Cargo.toml` is not the version of the release: the workflow `release-prepare.yml` runs `bump_version.py` and regenerates the patterns that record the version (the five commands of the step `patterns`) and gives the change as the artifact `release-version-patch`; the command applies it, makes one signed commit `chore(release): prepare release <version>` on the work branch `build/release-<version>-version`, and merges it into the release branch by a pull request, which deletes the work branch.
3. **Readiness**: the command stops unless the work of the release is complete. No pull request into the release branch may be open, and `release_ready.py <version>` checks that the version of the workspace and of every component that follows it is the version of the release (`bump_version.py --components`), that `CHANGELOG.md` has the dated section of the version with an entry, that `website/config/site.ts` names the version, the date of that section and the revision `v<version>`, and that the first entry of the release pages of the website (`website/src/content/pages/en/project/releases.mdx` and the Polish one) is the version, marked as current. The job `Pending status` of `release-check.yml` runs the same checks, so a full check started on request without the command stops there within minutes.
4. **Pull request** `release-<version>` → `main`: the command opens it unless it is open. Its opening starts no check.
5. **Release check**: the command starts the workflow `release-check.yml` on request on the branch, once, and follows its run; a passed check of the head is taken as it is and a run of the head in progress is followed. The job `Gate` posts the commit status `nurt/release-check` of the head: `success` when every job passed. A failed run stops the command; the fault is fixed by a pull request into the release branch, whose merge starts no check, and the command is run again, which starts the check of the new head.
6. **Publish** (only with `--publish`): the head must have the status `nurt/release-check` in the state `success`, otherwise the command stops before any tag; the signed tag `v<version>` is pushed; the command starts the workflow `release.yml`, which builds the archives of the two macOS targets on GitHub, and in the meantime builds the six Linux and Windows targets and the setup wizards with `build-release.sh <version> <dir> --release --keep-output` (Authenticode with the PKCS#12 file of the signing configuration, see [build-release.sh](#build-releasesh)); it then waits for the run, downloads the artifacts `macos-archive-*` (four archives, otherwise it stops), writes `checksums.txt` of every archive sorted by name, signs it with the GnuPG key of the signing configuration (`checksums.txt.asc`), verifies the signature with `packaging/release/danaco-nurt.asc` and uploads every file as the draft GitHub Release `v<version>` with the notes of the section of the changelog; the command publishes the draft with the title `Danaco Nurt <version>`, which starts the workflows that publish the packages, merges the pull request into `main`, and verifies the signature of `checksums.txt` with `packaging/release/danaco-nurt.asc` and the sum that GitHub reports for every published file.
7. **After the publication** (only with `--publish`): `after-publish.sh` runs the steps below. A failed step there ends the command with exit code 1 and leaves the publication in place; `tools/release/after-publish.sh <version>` repeats the steps.

The command keeps only `checksums.txt` and its signature, in a temporary directory that it removes at its end, also after an error or an interrupt. The summary shows the seconds of every step.

## after-publish.sh

```sh
tools/release/after-publish.sh 0.1.11      # the steps after the publication of v0.1.11
```

The steps run in this order; every step runs even when an earlier one failed (only `authenticode` needs `assets`), and the summary names each step with `ok`, `failed` or `skipped`:

| Step | What it does |
|---|---|
| `assets` | downloads `checksums.txt` with its signature, the setup wizards, the Windows archives and the Linux archives of the release; checks the signature with `packaging/release/danaco-nurt.asc` and the SHA-256 sum of every file |
| `authenticode` | checks with `osslsigncode` the Authenticode signature of every setup wizard and of `nurt.exe` in every Windows archive against `packaging/release/danaco-root-ca.pem`, with the time stamp checked against the system certificates |
| `winget` | follows the run of `packaging-winget.yml` that the publication started (the pull request to `microsoft/winget-pkgs`) |
| `repository` | sets the description, the homepage and the topics of the repository on GitHub from `.github/repository.json` |
| `announcement` | opens the discussion `Danaco Nurt <version>` in the category Announcements with the links of the release, unless it is open |
| `website` | starts the workflow `website.yml` on the tag, which builds `website/` (the build draws the charts and the diagrams of the site from the data of the tag, so a release needs no step of its own for them), runs `npm run check` (with the agreement of the charts with their data, the search engine rules and the sitemap) and keeps the build as the artifact `website`; downloads the artifact |
| `host` | runs the program of the host with the environment `DANACO_NURT_RELEASE_VERSION`, `DANACO_NURT_RELEASE_ASSETS`, `DANACO_NURT_RELEASE_WEBSITE` and `DANACO_NURT_RELEASE_ROOT`; the program is named by `DANACO_NURT_RELEASE_HOST` or is `$XDG_CONFIG_HOME/danaco-nurt/release-host`, and the step is skipped without it |
| `next branch` | deletes the merged branch `release-<version>` if GitHub kept it and opens `release-X.Y.(Z+1)` from `main` when no release branch is open |
| `order` | checks that no draft release is left, that the latest release is the new one, that the version badge of `README.md` on `main` names it, that no check run of `main` failed, the branch rules (`tools/ci/check-branches.sh`) and the open Dependabot alerts; the problems go to the issue `Release <version>: checks after the publication` (label `release`), which is closed once every check passes |

The program of the host carries the steps that need the machine of the release and its secrets, which the public repository does not name: for Danaco Nurt the deployment of the website, IndexNow and the report of Google Search Console with the submission of the sitemap, the setup wizard on the desktop of the computer of the maintainer and the installation of Nurt for `danaco-code-mcp`.

## full-check.sh and tests/run-all.sh

`tools/release/full-check.sh [<branch>]` is the full check of a release branch on GitHub Actions: it takes a passed check of the head as it is, follows a run of the workflow `release-check.yml` of the head in progress or starts the workflow on request on the branch (the workflow runs only on request, once per release; a change of the release branch or of its pull request into `main` starts nothing), and ends with exit code 0 only when the head of the branch has the commit status `nurt/release-check` in the state `success`. The head on GitHub must equal the local head. The workflow calls `ci.yml` and the five workflows `bindings-*.yml`, runs the steps `patterns`, `unused-dependencies`, `duplicate-dependencies`, `size-budget`, `release-tests` and `generated-files` of `tests/run-all.sh`, which those workflows do not run, scans the commits of the release for secrets with gitleaks, and posts the status in its job `Gate`. `tools/release/full-check.sh --local` runs the earlier check on the machine that calls it instead: `danaco-git-test` with the scope `release` (`tools/verify/verify.py --scope release --mode block`), whose area `shell-tests` runs `tests/run-all.sh`; it builds and tests on that machine, posts no status, and a release does not need it.

```sh
tests/run-all.sh --scope changed --keep-logs --out /tmp/run-all-0.1.9
tests/run-all.sh --only fmt,doc --base origin/main
tests/run-all.sh --list
```

The workflow `ci.yml` and the workflows of the bindings (`bindings-*.yml`) run in the release check, once, on the head of `release-X.Y.Z`; a pull request into the release branch, a push and a schedule do not start them. The workflows of the integrations and of the oracles run on request (`gh workflow run <file> --ref release-X.Y.Z`) and do not hold the release. Pull requests, commits and branches are verified locally by the static checks of the Danaco program `danaco-git-test` (git hooks in `.githooks`, `tools/verify/verify.py`, `.github/git-test.json`, `.github/git-test-exceptions.tsv`), which compile nothing. The release is merged into `main` only after the release check is green: the head of `release-X.Y.Z` has the status `nurt/release-check` in the state `success`. The rule is part of [docs/conventions/branches-and-releases.md](../../docs/conventions/branches-and-releases.md#the-full-check).

Scope of the change. The default scope is the whole workspace. With `--scope changed` the script takes the files that differ from `--base` (`tools/release/cycle_scope.py crates` and `steps`), the crates that own them and every crate that depends on those (the graph of `cargo metadata`), and runs only the steps that the change needs, for these crates only. A change of `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, `rustfmt.toml`, `clippy.toml`, `deny.toml` or `.cargo/config.toml` touches every crate. The steps `hygiene-content`, `hygiene-style` and `hygiene-headers` scan only the changed and the new files: the script copies them into a temporary directory and runs `tools/ci/repo-hygiene.sh` there with the allow list of the repository (the script scans the directory that it runs in when that is not a git work tree); the full scope scans the whole repository, which takes about nine minutes. A step that the change does not need is a `SKIP` with the reason `not needed for the change`. The scope `changed` serves the work with the code; the full scope runs once, in the release check that the release command starts.

Result per tree. A step that passed is recorded under the hash of the git tree that was checked (`tools/release/cycle_result.py tree`: the content of the work tree, tracked and untracked files that git does not ignore, hashed with a temporary index, so a merge commit of the same content has the same hash), with the crates of its scope, in `$XDG_CACHE_HOME/danaco-nurt/check-results` (`~/.cache/danaco-nurt/check-results`; `NURT_CHECK_RESULTS_DIR` names another directory; the newest 200 trees stay). The next run for the same tree reports the step as `PASS` with the note `cached, passed in <n>s for this tree` and does not run it: the merge into `release-0.1.10`, the merge into `main` and the release of the same content repeat nothing, and after a fix only the steps and the crates that the difference touches run. A result of the whole workspace covers a result of some crates; a failed step is never recorded. The steps `head` and `commits` always run. `--no-cache` runs every step.

The steps run in this order and all of them run even when one fails, so that one run lists every fault:

| Step | What it runs |
|---|---|
| `head` | Commit, branch, versions of `rustc` and `cargo`; fails on a working tree with changes. |
| `fmt` | `cargo fmt --all --check` |
| `patterns` | Refreshes the patterns of the contracts (`NURT_BLESS=1 cargo test -p nurt-contracts`), of the bindings (`NURT_REGENERATE_GOLDEN=1`, test `bind_golden`), of the correction corpus (`NURT_REGENERATE_CORPUS=1`, `nurt-correct`), of the hashes (`NURT_BLESS=1`, test `hash_golden` of `nurt-syntax`) and of the tool definitions (`NURT_BLESS=1`, `nurt-tooldef`), and fails when any file changes. |
| `clippy` | `cargo clippy --workspace --all-targets --locked -- -D warnings` (`-p <crate>` for the crates of the scope `changed`) |
| `build` | `cargo build --workspace --all-targets --locked` (the same scope rule) |
| `test` | `cargo nextest run --workspace --locked --no-fail-fast` (the same scope rule; the runner starts every test, also every case of one test binary, in its own process and runs them in parallel, and stops a test after ten minutes, `.config/nextest.toml`); `NURT_REQUIRE_C_TOOLCHAIN=1` and `NURT_REQUIRE_MANDOC=1` are set when `clang` and `mandoc` are installed. |
| `doctest` | `cargo test --workspace --doc --locked` (for the scope `changed`, the touched crates with a library) |
| `differential` | The differential tests of `nurt-files` (Linux). |
| `conformance` | The mandatory cases of the conformance suite (`conformance/`) against `nurt serve --stdio` of the tree; the report is `conformance.json` in the output directory. |
| `doc` | `cargo doc --workspace --no-deps --locked` with `RUSTDOCFLAGS=-D warnings` (the same scope rule) |
| `docgen-repository` | `cargo test -p nurt-docgen --test repository` |
| `deny`, `advisories` | `cargo deny check bans licenses sources` and `cargo deny check advisories` |
| `hygiene-content`, `hygiene-style`, `hygiene-headers` | `tools/ci/repo-hygiene.sh --only content`, `--only style` and `--only headers` |
| `shell-scripts` | ShellCheck of the tracked `*.sh` files, as in the job Shell scripts of `ci.yml`: without the test inputs under `tests/language/corpus/migrate` and `tests/documents/corpus/code` and without the frozen copies under `tests/corpus/scripts` and the conformance cases under `crates/nurt-shcompat/tests/corpus` |
| `actionlint` | `actionlint` on the workflow files |
| `release-tests` | `python3 -I -m unittest discover -s packaging/tests -p 'test_*.py'`: the release scripts, the Windows resources, the setup wizard, the manifests and this script |
| `bindings-python-types`, `bindings-python-test`, `bindings-python-mypy`, `bindings-python-ruff` | `python3 tools/gen_types.py --check`, the unit tests, `mypy` and `ruff` of `bindings/python` (the checks of `bindings-python.yml`) |
| `bindings-node` | Install, build, `npm test` and the conformance cases of `bindings/node` |
| `bindings-go` | `gofmt`, `go vet`, the license files, the version, `go test -race` and the conformance cases of `bindings/go` |
| `bindings-dotnet` | The version, `dotnet build` and `dotnet test` of `bindings/dotnet`, with the stub of `nurt-ffi` |
| `bindings-java` | The version and `mvn verify` of `bindings/java`, with the stub of `nurt-ffi` |
| `generated-files` | Fails when `--check` is used by a generator in `tools`, in `.github/workflows` or in `bindings/*/tools` and the script does not name that generator (`KNOWN_CHECK_SCRIPTS`), so that a new generated file cannot be left out of the full check. |

Each step writes `<step>.log` to the output directory (default `$TMPDIR/nurt-full-check-<commit>-<time>`; it must be absent or empty). The summary on the standard output holds the status and time of every step, the last 15 lines of the log of every failed step, the disk use before and after and the exit code; after it the script removes the output directory and the logs, also after an error or an interrupt, unless `--keep-logs` is given. `summary.txt` has one line per step with a tab between the fields: `PASS`, `FAIL` or `SKIP`, the step, the seconds and the reason (for `FAIL` the exit code and the log, for `SKIP` the missing tool). `exit-code.txt` holds the exit code of the script: 0 when no step failed, 1 when at least one did, and 2 for a usage error.

A step is skipped only when a tool that it needs is not installed (`cargo-deny`, `shellcheck`, `actionlint`, `mypy`, `ruff`, `node`, `go`, `dotnet`, `java`, `mvn`). The skip names the tool. A skipped step has not passed: install the tool and run the step again (`--only <step>`), or accept the skip when the merge is approved. `RUSTUP_HOME` and `RUSTUP_TOOLCHAIN` are taken from the caller.

Build directory. `run-all.sh` builds in the directory that the cargo configuration names (`build.target-dir` of the closest `.cargo/config.toml` from the repository upwards; on the server of the project one directory for every checkout and worktree) and does not set `CARGO_TARGET_DIR`. A variable `CARGO_TARGET_DIR` or `CARGO_BUILD_TARGET_DIR` that names another directory stops the script with exit code 1, because the variable has precedence over the configuration and each checkout would build the dependencies again in a directory of its own. `tools/release/cycle_disk.py configured` prints the directory and `check-environment` runs the comparison; `tools/release/cycle-lib.sh` holds the shell functions that the scripts share.

Free space of the disk. Before the first step `run-all.sh`, and before the first target `build-release.sh`, run `cycle_disk.py guard`: when the free space of the disk is below `NURT_MIN_FREE_GIB` (default 150 GiB) the build directory is pruned inside as described below, and when that frees too little the script stops with exit code 1 and the message instead of filling the disk. `run-all.sh` prints the free space and the size of the build directory before and after the run.

Limit of the build directory. `NURT_TARGET_LIMIT_GIB` (default 150) is the size limit of the shared build directory. At its end `run-all.sh` runs `cycle_disk.py prune`, which removes artifacts inside the directory until it is within the limit, and never empties it: first the incremental caches (oldest first), then the profile directories of other targets, then the files of `deps`, `build` and `.fingerprint`, oldest first, so the outdated versions of the dependencies go before the current ones. A profile that another cargo process holds (the lock file `.cargo-lock` is locked) is skipped, so a build of another checkout is not disturbed. `cycle_disk.py prune --dry-run` lists what would go.

Runs of GitHub Actions. `tools/release/github-runs.sh` waits for a started run to appear with up to `NURT_GITHUB_APPEAR_POLLS` polls of 6 seconds (default 20) and polls a run that is not complete every `NURT_GITHUB_POLL_SECONDS` seconds (default 30).

Temporary files. The scripts remove what they create when they end: `run-all.sh` removes the build outputs that the steps of the bindings leave in `bindings/` and that git ignores (`git clean -fdX bindings`), and `build-release.sh` removes its work directory `<output>/.work`. The removal runs after a success, after an error, after an interrupt (`INT`) and after a termination (`TERM`) and is permanent, not to the trash (`cycle_remove_at_exit`, `cycle_call_at_exit` and `cycle_make_temp_dir` of `cycle-lib.sh`).

Time budgets. The development cycle has budgets, and a run that exceeds one says so in its output (`budget <level>: <seconds>s of <budget>s, within the budget` or `OVER THE BUDGET by <seconds>s`):

| Level | Budget | Kept by |
|---|---|---|
| Hook of a commit | 30 s | `danaco-git-test`, level `pre-commit` |
| Check of a change (`run-all.sh --scope changed`) | 300 s | `run-all.sh` |
| Full check (`full-check.sh`, `tests/run-all.sh`) | 900 s | `tests/run-all.sh` |
| Build of the release (`build-release.sh`) | 1200 s | `build-release.sh` |
| Check of the release (`full-check.sh`, `danaco-git-test` level `release`) | 1800 s | `danaco-git-test` |
| Whole release | 1800 s | the release command |

`tools/verify/verify.py` sets the budgets of the levels of `danaco-git-test` (30 s for a commit, 300 s for the push level, 900 s for the full level, 1800 s for the release level) in `DANACO_CODE_MCP_GIT_TEST_BUDGET_<LEVEL>_SECONDS` unless the caller sets them, so the hooks and `full-check.sh` report a run over its budget. The seconds of every step are in the summary of each script, so a step that takes the budget can be seen and cut. `measure_cycle.py` measures the compile, test and build steps with the disk use.


Variant of the check. `full-check.sh --variant vm` runs the final check and the checks of the platforms of `.github/git-test.json` on machines of the broker of the virtual machines: the cache of the project `danaco-nurt` keeps the compiled dependencies between runs, so the compilation is incremental, and the session is closed and cleaned at its end, so nothing stays on the disk of the server; the artifacts of the release return from the machine only to the release command. The variant depends on the broker, which is outside this repository; until the broker holds the cache of the project, the check runs in the variant `fast` on this server, in the shared build directory with the limit and the removal of the leftovers described above.

## scenarios.sh

```sh
cargo build --release -p nurt-cli
tools/release/scenarios.sh target/release/nurt /tmp/nurt-scenarios
```

Each scenario runs in its own empty temporary directory with its own `HOME`, `XDG_STATE_HOME` and `XDG_CONFIG_HOME`. The temporary directories are created under `$TMPDIR` (the volume of that directory shares one trash, which scenario T01 relies on) and are removed at the end. The trash is inactive on a memory-backed volume, so a `$TMPDIR` on `tmpfs` or `ramfs` ends the script with exit code 2 before the first scenario; on such a system set `TMPDIR` to a directory on a disk volume.

The results directory receives `results.tsv` (identifier, status, reason, separated by tabs), `table.txt` (the table printed at the end) and `<id>.log` (the output of every command of the scenario).

| Status | Meaning |
|---|---|
| `PASS` | The behaviour that the fix specifies was observed. |
| `FAIL` | The behaviour differs; the reason names the observed difference. |
| `SKIP` | The scenario needs Windows or macOS (T05, T09 path part, T10). |

Exit code: 0 without a `FAIL`, 1 with at least one `FAIL`, 2 for a usage error. `NURT_SCENARIO_ONLY` (a space-separated list of identifiers) runs a subset; `NURT_SCENARIO_TIMEOUT` sets the limit of one command in seconds (default 120).

## build-release.sh

```sh
tools/release/build-release.sh 0.1.9 /tmp/release-0.1.9
tools/release/build-release.sh 0.1.9 /tmp/release-0.1.9 --sign /path/to/gnupg-home KEYID
tools/release/build-release.sh 0.1.9 /tmp/release-0.1.9 --codesign /path/to/codesign.p12 /path/to/password-file
```

Steps: build of `nurt-cli` with the profile `release` and of `nurt-ffi` with the profile `library` (`Cargo.toml`: `inherits = "release"`, `opt-level = "z"`, `lto = "fat"`, `codegen-units = 1`, `strip = "symbols"`; the panics keep unwinding because the panic boundary of the library relies on it) for the targets of the table below, so the library is under `target/<triple>/library`; `nurt-docgen man`, `completions` and `site`; `packaging/release/pack.py` for each target; for each Windows target the setup wizard (below); `checksums.txt`; with `--sign` a detached armored signature `checksums.txt.asc` and `gpg --verify`; then, for the target of the host only, `nurt version` and `nurt doctor` from the unpacked archive of the program and `examples/c/hello.c` built (flags from `pkg-config`) and run against the unpacked archive of the library. On an x86_64 Linux host with a glibc target the static musl library `libnurt.a` of `x86_64-unknown-linux-musl` is checked as well (`pkg-config --static`, `-static`, C compiler `$CC_x86_64_unknown_linux_musl` or `packaging/release/zig-cc-musl.sh`).

| Target | Built | C compiler and linker |
|---|---|---|
| `x86_64-unknown-linux-gnu` | always | `cc` of the host |
| `x86_64-unknown-linux-musl` | release: always; build: `NURT_RELEASE_MUSL=auto` (target installed), `1` or `0` | compiler `packaging/release/zig-cc-musl.sh` (zig cc), linker `cc` |
| `aarch64-unknown-linux-gnu` | release: always; build: `NURT_RELEASE_AARCH64=auto` (both aarch64 Linux targets installed and zig available), `1` or `0` | `packaging/release/zig-cc-aarch64-linux-gnu.sh` (`-target aarch64-linux-gnu.2.31`) |
| `aarch64-unknown-linux-musl` | together with the previous one | `packaging/release/zig-cc-aarch64-linux-musl.sh` |
| `x86_64-pc-windows-msvc`, `aarch64-pc-windows-msvc` | release: always; build: unless `--no-windows` | `cargo xwin build --target <target>` with `NURT_REQUIRE_RESOURCES=1` (no resource compiler: the build stops); the setup wizard unless `--no-setup` |

### Release and build

A run with `--sign` or `--codesign` is a **release**. It builds the full set of six targets (Linux gnu and musl for x86_64 and aarch64, Windows for x86_64 and aarch64) and refuses `--no-windows`, `NURT_RELEASE_MUSL=0` and `NURT_RELEASE_AARCH64=0`: a release never leaves a target out. A run with neither option is a **build**: `auto` (the default of `NURT_RELEASE_MUSL` and `NURT_RELEASE_AARCH64`) builds the musl and aarch64 Linux targets when the environment allows it and logs `skipped target: ...` with the reason otherwise.

Parallel build. The targets are built at the same time: the Linux targets in one process each, the Windows targets one after another in one more process (cargo-xwin fills its cache of the Windows SDK on the first use, which two processes must not do together). The final link of the program takes one core for minutes (`lto = "thin"`, `codegen-units = 1`), so the targets overlap there. After the parallel phase the script goes through the targets in order, finds each build up to date, and packs, signs and checks them in that order. The logs of the parallel builds are in the work directory; the last 20 lines of a failed build are printed. `NURT_RELEASE_PARALLEL=0` builds the targets one after another. The build of the release is built once per tag: the output directory that `--keep-output` leaves is what the release command publishes, and the macOS archives come from the workflow `release.yml`. The summary says `OVER THE BUDGET` when the build of the six targets exceeds the budget of 1200 s with a warm build directory.

Before anything is built, and before the output directory is created, the script checks everything that the targets of the run need and stops at once when something is missing. It lists every problem of the run and the commands that fix it, instead of failing after minutes in the build of one target:

| Checked | Fix that the error names |
|---|---|
| The Rust standard library of every target, from `rustup target list --installed` | `rustup target add <the missing targets>`; the error names the `RUSTUP_HOME` and the toolchain that were searched, because a toolchain in another home (for example a private `RUSTUP_HOME`) needs `RUSTUP_HOME` and `RUSTUP_TOOLCHAIN` set to it |
| `rustup` itself | install rustup or put it in `PATH` |
| `zig` (`ZIG`), for the musl and aarch64 Linux targets | install zig or set `ZIG` |
| `cargo-xwin`, `clang` (`NURT_MSVC_CLANG`; without it `clang` of `PATH`, otherwise the newest `clang-<major>` of `PATH`) and a resource compiler (`NURT_RC`, `llvm-rc` or `rc`), for the Windows targets | `cargo install cargo-xwin --locked`; install `clang`, `lld` and `llvm` |
| `llvm-objcopy` (`LLVM_OBJCOPY`, `llvm-objcopy` or `rust-objcopy`), for the musl targets | install `llvm` or `rustup component add llvm-tools` |
| `gpg`, with `--sign` | install GnuPG |

The certificates of `--codesign` are checked first (see below), and the PKCS#12 file and the password file before them.

### The macOS archives

The script does not build the archives of macOS. The workflow `.github/workflows/release.yml` builds them on GitHub runners, started by the release command on the tag `v<version>` while this script builds the other six targets on the server:

1. The job `verify` stops the run unless the commit of the tag has the status `nurt/release-check` in the state `success` and `CHANGELOG.md` has the section of the version.
2. The job `macos` builds `aarch64-apple-darwin` and `x86_64-apple-darwin` from the tag on the Apple silicon runner, packs `nurt-<version>-<target>.tar.gz` and `nurt-lib-<version>-<target>.tar.gz` with `packaging/release/pack.py` and keeps them as the artifacts `macos-archive-<target>` of the run (seven days).

The release command downloads the four archives into the output directory of this script, writes `checksums.txt` of every archive again, sorted by name, verifies it with `sha256sum --check --strict`, signs it with the GnuPG key of the signing configuration (`checksums.txt.asc`), verifies the signature with the public key `packaging/release/danaco-nurt.asc`, and uploads every file as the draft GitHub Release `v<version>` with the notes of the section of the changelog, which it then publishes.

The workflow reads no secret and writes nothing to the repository (`contents: read`). The channels of the package managers (apt repository, Homebrew tap, Scoop bucket, winget and Chocolatey) are not in the workflow; the renderers of their manifests stay in `packaging/`.

Signature of the macOS archives. The shared library carries an ad hoc signature (`codesign --sign -`), which the install name of `libnurt.1.dylib` needs, and the archives are covered by `checksums.txt.asc`. A signature of the developer (Developer ID) and the notarization of Apple need a certificate of the Apple Developer Program, which the account does not hold, so a macOS that enforces Gatekeeper asks the user to allow the program once; the decision to enroll in the program belongs to Danaco Official.

So the `checksums.txt.asc` that this script writes with `--sign` or `--release` covers the files of this script only; the file that a release publishes is the one that the release command signs after the macOS archives are added.

For the targets built with zig the script sets `CC_<target>`, `AR_<target>` (`packaging/release/zig-ar.sh`, `zig ar`) and `CFLAGS_<target>=-fno-sanitize=undefined` and, for aarch64, `CARGO_TARGET_<TARGET>_LINKER`, unless the caller has set them; `ZIG` names the zig executable (`zig` by default). The wrappers drop the option `--target=...` of the `cc` crate and, for aarch64, the linker options `-Wl,--fix-cortex-a53-843419` and `-Wl,-O1`, which zig rejects or warns about.

The layout has two archives per target: `nurt-<version>-<target>` with the executable and `nurt-lib-<version>-<target>` with the shared library (`libnurt.so.1`, `libnurt.1.dylib` or `nurt.dll`) and the header. On musl targets the library is static: the build passes `libnurt_ffi.a`, and the archive holds `libnurt.a`, `nurt.h` and a `nurt.pc` whose `Libs.private` lists the libraries of a static link. One call of `pack.py` with `--library` writes both archives. Both archives are listed in `checksums.txt`.

The environment of the build (`CARGO_TARGET_DIR`, `RUSTUP_TOOLCHAIN`, `RUSTC_WRAPPER`) is taken from the caller. The output directory must be empty or absent. `--release` reads the signing configuration of the account (below); `--sign` and `--codesign` still name the keys in the command and replace the pair of the file.

### Who signs what

A release is signed by three keys with three roles. The agent that runs the release does not look for a key and does not ask for one.

| Role | Key | Where it is used |
|---|---|---|
| Commits and tags (`v<version>`) | the GnuPG key of the account, Danaco Official | the global git configuration of the account: `user.signingkey`, `commit.gpgsign` and `tag.gpgsign`; the release command signs the tag without a command-line option |
| `checksums.txt.asc` of the release | the GnuPG release key of Nurt (`F6F1FF0DA87FDE26E4537B50C54ED0C4ED9C0643`) | the GnuPG home `GNUPGHOME` and the key `SIGNING_KEY_ID` of the signing configuration of the account on the server (`~/.config/danaco-nurt/release-signing.conf`), read by `release.sh`; the public key is `packaging/release/danaco-nurt.asc` |
| Authenticode signature of `nurt.exe` and of the setup wizards | the code signing certificate `CN=Danaco Holding Group Sp. z o.o.` | the PKCS#12 file `CODESIGN_P12` and the password file `CODESIGN_PASSWORD_FILE` of the signing configuration of the account on the server, read by `build-release.sh --release`; `osslsigncode` signs |

A missing or unusable key of the signing configuration, and a missing secret `WINGET_PUBLISH_TOKEN` of the environment `release`, stop the release command in its preflight, before any tag. The secrets `NURT_CODESIGN_P12`, `NURT_CODESIGN_PASSWORD` and `NURT_RELEASE_GPG_KEY` of the environment `release` are no longer read by any workflow.

### Signing configuration of the account

`build-release.sh <version> <output-dir> --release` builds and signs a release without any key in the command. It reads the file `~/.config/danaco-nurt/release-signing.conf` (`NURT_RELEASE_SIGNING_CONFIG` names another file), which holds lines `KEY=VALUE` with paths and identifiers, never the content of a key; the script does not run the file as a shell script, and a key that it does not know is an error:

| Key | Value | Used for |
|---|---|---|
| `GNUPGHOME` | the directory of the GnuPG home of the release key | `checksums.txt.asc` |
| `SIGNING_KEY_ID` | the identifier of the release key | `checksums.txt.asc` |
| `CODESIGN_P12` | the PKCS#12 file of the code signing certificate | Authenticode signature of `nurt.exe` and of the wizards |
| `CODESIGN_PASSWORD_FILE` | the file that holds the password of the PKCS#12 file | Authenticode signature |

A pair is used when both of its keys are given; a pair with one key is an error, and a file without any pair is an error. `--sign` and `--codesign` in the same command replace the pair of the file. A run with a signature is a release: it builds the six targets (see above).

### Setup wizard and Authenticode signature

For each Windows target the script builds the setup wizard `packaging/windows-installer` right after the program archive of that target is packed, and copies it to the output directory as `nurt-<version>-<target>-setup.exe`. The wizard is built twice. The first build, without the archive and in `<target-dir>/uninstaller`, is the uninstaller; with `--codesign` it is signed at once. The second build embeds the archive and that uninstaller, which the setup writes as `uninstall.exe`, so that the root of an installation holds no second copy of the archive:

```sh
CARGO_TARGET_DIR=<target-dir>/uninstaller cargo xwin build --release --locked \
    --manifest-path packaging/windows-installer/Cargo.toml --target <target>
NURT_SETUP_PAYLOAD=<output-dir>/nurt-<version>-<target>.zip \
NURT_SETUP_PAYLOAD_SHA256=<sum of the archive from sha256sum> \
NURT_SETUP_UNINSTALLER=<work-dir>/uninstaller-<target>.exe \
cargo xwin build --release --locked \
    --manifest-path packaging/windows-installer/Cargo.toml --target <target>
```

Both builds run with the directory `packaging/release/msvc-clang` first in `PATH` like the other Windows targets; the second uses the same `CARGO_TARGET_DIR`; the wizard has its own `Cargo.lock` and is excluded from the workspace. `build.rs` embeds the archive and stops when its SHA-256 sum differs from `NURT_SETUP_PAYLOAD_SHA256`, so the archive listed in `checksums.txt` and the archive inside the wizard are the same file. The resource compiler is `NURT_RC`, or `llvm-rc` or `rc` from `PATH`; when none is set, the script uses the `llvm-rc` next to the clang of `NURT_MSVC_CLANG`.

The version of the package `nurt-setup` in `packaging/windows-installer/Cargo.toml` must equal `<version>`; the script stops before the build when it does not. When the version of a release is raised, these files change together: `Cargo.toml` of the workspace (and its `Cargo.lock`), `packaging/windows-installer/Cargo.toml` and `packaging/windows-installer/Cargo.lock`, and the attribute `version` of `assemblyIdentity` in `packaging/windows-installer/setup.manifest`, which is written as four numbers (`0.1.3.0`). The version information of `setup.rc.in` is filled from the version of the package by `build.rs`.

`--no-setup` builds the Windows archives without the wizards; `--no-windows` skips every Windows target. The files `nurt-*-setup.exe` are listed in `checksums.txt` together with the archives, before `checksums.txt` is signed with GnuPG.

`--codesign <p12-file> <password-file>` signs with Authenticode through `osslsigncode` (the executable of `NURT_OSSLSIGNCODE`, `osslsigncode` by default):

| Order for a Windows target | Step |
|---|---|
| 1 | build `nurt.exe` |
| 2 | copy it to the work directory and sign the copy |
| 3 | `pack.py` packs the signed copy (`--binary`), so the archive and its sum are final |
| 4 | build the wizard around that archive |
| 5 | sign the wizard |

The signature uses SHA-256, the name "Danaco Nurt" and the address of the project. The time stamp is requested from the first of `http://timestamp.digicert.com`, `http://time.certum.pl` and `http://timestamp.sectigo.com` that accepts a connection (`curl -m 8`); when none does, the files are signed without a time stamp and the script logs a warning. Before the build, `--codesign` checks with `openssl` that `packaging/release/danaco-nurt-codesign.pem` is issued by `packaging/release/danaco-root-ca.pem`, has not expired and has the subject `CN=Danaco Holding Group Sp. z o.o.`. After each signature `osslsigncode verify -CAfile packaging/release/danaco-root-ca.pem` runs and the script stops the release when the verification fails (no signature, or a chain that does not end at the authority), when the signer in the report is not `CN=Danaco Holding Group Sp. z o.o.` or when the issuer is not `CN=Danaco Holding Group Root CA`; an untrusted chain is not a warning. The password file is read by `osslsigncode` only; the password is not an argument of any command, and no command line with it is logged. The key, the password file and the PKCS#12 file of the release are not part of the repository; the public files are:

| File | Content |
|---|---|
| `packaging/release/danaco-root-ca.pem` | Certification authority `CN=Danaco Holding Group Root CA`, valid to 2046-12-03, SHA-256 `72:A6:A4:F3:70:53:47:0E:03:37:0D:1C:D7:E5:FA:E2:48:35:9A:65:44:56:82:A7:23:30:82:41:C2:D2:E6:D0`. |
| `packaging/release/danaco-nurt-codesign.pem` | Signer `CN=Danaco Holding Group Sp. z o.o.`, extended key usage Code Signing, valid to 2029-12-03. |
| `packaging/release/danaco-nurt-codesign-0.1.1-0.1.5.pem` | Self-signed certificate `CN=Danaco Nurt` of the releases 0.1.1 to 0.1.5, kept to verify them; the script does not use it. |

To trust the signature on Windows, install the authority as administrator: `copy danaco-root-ca.pem danaco-root-ca.cer`, `certutil -addstore Root danaco-root-ca.cer` (or import it into "Trusted Root Certification Authorities"). Verification: `Get-AuthenticodeSignature .\nurt.exe` (status `Valid`) or `osslsigncode verify -CAfile packaging/release/danaco-root-ca.pem -in nurt.exe`. The releases 0.1.1 to 0.1.5 verify with `-CAfile packaging/release/danaco-nurt-codesign-0.1.1-0.1.5.pem`.

### Summary and removal of the output of build-release.sh

At its end `build-release.sh` prints on the standard error the summary of the run: the version and the exit code, the step that failed (the last message of the script) when the exit code is not 0, the seconds of every step (every `build <target>` and `pack <target>` message), the size of every file of the output directory, the content of `checksums.txt` (the sums of the artifacts) and the disk use. The standard error of the script is the log of the run, so the failing command is above the summary. After the summary the script removes the output directory permanently (not to the trash), also after an error, an interrupt or a termination, because the artifacts are read from the summary and published by the release command. `--keep-output` keeps the directory; the release command uses it until the artifacts are published and removes it itself.

## size_budget.py

```sh
tools/release/size_budget.py archives DIR --version 0.1.10 [--require-all]
tools/release/size_budget.py dependencies
tools/release/size_budget.py snapshot
```

Keeps the size of a release and its dependencies inside the budget of `tools/release/size-budget.json`. `archives` compares the archives `nurt-<version>-<target>` and `nurt-lib-<version>-<target>` of a directory, and the files inside them that the budget names (`libnurt.so.1` of the gnu and Windows targets, `libnurt.a` of the musl targets), with the budget of their target, and prints a markdown table (size, baseline, budget, growth) that belongs in the description of a pull request that changes the size; `build-release.sh` runs it after the checksums and stops on an archive over the budget. `dependencies` counts the packages of the dependency tree (`cargo tree -p <crate> -e normal,build`, the lines without duplicates) of `nurt-ffi` and `nurt-cli` against the budget and checks that every direct external dependency of the workspace is in `baseline_dependencies` or in `added_dependencies` with a reason; it is the step `size-budget` of `tests/run-all.sh`. `snapshot` prints the direct external dependencies. The exit code is 0 inside the budget, 1 over it and 2 on a usage error.

The budget is the baseline of the section below plus about 5%.

### Raising a budget and adding a dependency

A budget rises only in the pull request that states the growth (the table of `archives`) and the reason, and a new direct external dependency is added to `added_dependencies` with the reason in one sentence: what the code needs it for and why the code of the repository or a dependency that is already present does not do it. The step `size-budget` fails without the entry. The share of every dependency in the size of the library (`cargo bloat --crates`) is the item 8.10 and needs the program `cargo-bloat`. The packages that exist in several versions in `Cargo.lock`, and the dependents that keep the older versions, are listed in [`duplicate-packages.md`](duplicate-packages.md).

## Baseline of the size of the release

The sizes of the release 0.1.9 and of the dependency trees of the tree of 0.1.10 at the start of the release. A later release is compared with these values; the figures of 0.1.9 for the trees (636 packages of `nurt-ffi`, 703 of `nurt-cli`) were counted in another way and the figures here come from `cargo tree -p <crate> -e normal,build` with the lines counted once.

| File | Baseline | Budget |
|---|---|---|
| `nurt-<version>-<target>` archive, every target | 50 to 55 MiB | 58 MiB |
| `nurt-lib-<version>-<target>` archive, gnu and Windows | 35 to 38 MiB | 40 MiB |
| `nurt-lib-<version>-<target>` archive, musl | 62 to 65 MiB | 68 MiB |
| `libnurt.so.1` without symbols (`.text` 70 MB, `.rodata` 38 MB, 29 functions `nurt_*`) | 117.7 MiB | 124 MiB |
| `libnurt.a` of a musl target | 304.5 MiB | 320 MiB |
| Packages of the tree of `nurt-ffi` (with `wasmtime`, `gix`, `russh`, `rustls`) | 653 | 670 |
| Packages of the tree of `nurt-cli` | 720 | 740 |

The macOS archives are built on a macOS runner by `release.yml`, outside this script, and have no baseline yet; the first release that measures them adds their entries.

## crate_sizes.py

```sh
tools/release/crate_sizes.py [--top N] [--out FILE]
```

Measures the share of every crate, own and external, in the `.text` section of the library `nurt-ffi` and of the executable `nurt` with `cargo bloat --crates` (the profile `library` for the library, `--release` for the executable), and prints a markdown table per target (the `--top` largest crates, 30 by default, and the sum of the others). It is the first step of the plan to shrink the library: the table says which dependencies (`wasmtime`, `gix`, `russh`, `rustls`) weigh most before any of them is removed or made optional. The run is a release build of two crates, so it belongs to the cycle that measures the size, not to a commit. The program `cargo-bloat` is not installed on the build server (the dependency Z4.2 of the list of the release 0.1.10); without it the script exits with 2 and says so, and the measurement of the item 8.10 is made when the program is installed. The table of the measurement goes into the description of the pull request and, with the date, into this section.

## bump_version.py

```sh
tools/release/bump_version.py 0.1.9 0.1.10 [--date 2026-12-11] [--check]
```

Raises the version in every place that carries it, so that the release command does it and no agent does it by hand. The script goes through the files that git tracks and changes the old version by the rule of the kind of file: the `Version` field of every file header (the date of the header stays); `Cargo.toml` (the package version and the dependencies on paths of the repository, never the version of another dependency); `Cargo.lock` (the packages without a source, that is the packages of Nurt); `package-lock.json` (the package and its root entry); the other text files, such as the manifests of the bindings, the installer, the documentation and the scripts (the old version as a whole word, so `v0.1.9` and `10.1.9` stay); and `CHANGELOG.md` (the section `[Unreleased]` becomes the section of the new version with the date, a new empty `[Unreleased]` precedes it, and the link of the comparison is added). The files of test data (`tests`, `corpus`, `golden`, `fixtures`, `data`), `third_party`, `node_modules` and the website outside its headers are left out; the recorded values of the tests are regenerated by the step `patterns`, and the measured values of the website (the number of tests, the result of the differential tests, the scenarios of the clean Linux check) come from the measuring runs. The script prints the files that it changed. `--check` changes nothing and exits with 1 while the old version is found in a place that the rules change.

## clean-linux-check.sh

```sh
tools/release/clean-linux-check.sh /tmp/release-0.1.9/nurt-0.1.9-x86_64-unknown-linux-gnu.tar.gz
```

The archive is mounted read-only into a container of `debian:stable-slim` (glibc archive) or `alpine:latest` (musl archive; checked as well when it lies next to the glibc archive). The container has no network. It unpacks the archive, runs `nurt version` and `nurt doctor`, overwrites a file, runs `undo` and compares the file with its original content. `NURT_CONTAINER_ENGINE` selects `docker` or `podman`; without it the first engine that answers `info` is used (rootless `podman` without subordinate user identifiers cannot unpack the images). The images must be present or pullable by the engine.

## work_status.py

```sh
tools/release/work_status.py --list LIST.md --repo REPO --base COMMIT --ref origin/release-0.1.10 \
    --agent 'Agent 1=WORKTREE=TRANSCRIPT' --agent 'Agent 2=WORKTREE=TRANSCRIPT'
```

Rewrites the state of a release work list shared by two agents. The list holds one six-column table between `<!-- work-status:start -->` and `<!-- work-status:end -->`: ID, state and title for each agent; a row with an empty ID and a bold title is a topic heading. An item is done (✅) when a commit in `COMMIT..REF` of the scanned references or of the agent worktree carries the trailer `Item: <ID>`; an ID followed by `(part)` does not make the item done; the open item that the newest JSONL transcript of the agent names last, or else its first open item, is in progress (🔄) while the transcript has a record from the last `--idle` minutes (default 10), paused (⏸) otherwise; a rejected item (❌) and an item waiting for a decision (⏳) keep their state. Three status rows show the last tool call of each agent, the number of done items and the uncommitted files of its worktree. `--check` prints the table instead of writing it; the file is written in place. The hook `.githooks/commit-msg` requires the trailer on the branches matched by `git config commit.itemBranches` and checks the IDs against `git config commit.itemList`; without `commit.itemBranches` the hook does nothing.

## measure_cycle.py

```sh
tools/release/measure_cycle.py --out "$TMPDIR/cycle.tsv" [--steps compile,tests] [--touch crates/nurt-cli/src/main.rs]
```

Measures the steps of the development cycle one after another and writes one tab-separated line per measurement: step, seconds, size of the shared build directory in MiB, free space of the disk in MiB and a note. The steps are `compile` (`cargo build --workspace --all-targets --locked`; the note says `cold` when the build directory was empty), `compile-unchanged`, `compile-one-file` (after `--touch` set the modification time of one source file), `tests` (`cargo nextest run --workspace`), `doctests` and `release-build` (`build-release.sh`, one line per target and one for the whole run, unsigned, without the setup wizards). The release build writes to a temporary directory that the script removes before it ends, also after an error or an interrupt. The script uses the build directory of the project configuration and does not set `CARGO_TARGET_DIR`. Run it once before the changes of a topic and once after them, and compare the files.

### Baseline of the previous release (`v0.1.9`)

The values come from the full check of `v0.1.9` on 32 cores (`run-all.sh`, 2026-12-09) and from one run of `measure_cycle.py` on the same host while another build used the shared directory. The compile and test times of the whole workspace in one run of the tools are not known for a cold directory, and the time of the release build of each of the six targets is not known; the run that measures them is part of the acceptance of a topic that changes the cycle.

| Measurement | Value |
|---|---|
| Full check, all steps | about 40 min |
| `test` (`cargo test --workspace`, 736 test targets in sequence) | 1042 s, of which 954 s of test execution; the coverage suite of the cases of the log alone 327 s |
| `hygiene-style`, `hygiene-content`, `hygiene-headers` | 275 s, 170 s, 98 s (543 s together, full scan of the repository) |
| `bindings-python-test`, `build`, `patterns` | 215 s, 145 s, 102 s |
| `compile`, build directory of 11.8 GiB at the start, nearly cold | 164 s |
| `compile-unchanged` | 1.3 s |
| `compile-one-file` (`crates/nurt-cli/src/main.rs`) | 3.4 s |
| Build directory after `compile` | 83.7 GiB; one run of the full check in its own directory: 96.8 GiB (137267 files) |
| Free space of the disk of the server | 345 GiB before and 275 GiB after the run |

## Tests

`python3 -I -m unittest discover -s packaging/tests -p 'test_release_scripts.py'` tests the parsing of the scenario results and the argument handling of the scripts. `python3 -I -m unittest discover -s packaging/tests -p 'test_setup_release.py'` tests the options `--no-setup`, `--no-windows` and `--codesign`, the check of the version of the wizard and the order of the steps of `build-release.sh`. `python3 -I -m unittest discover -s packaging/tests -p 'test_windows_resources.py'` finds every Windows resource template of the repository (`*.rc.in`, `*.rc` and any file with a `VERSIONINFO` statement, so a template that moves or is added is checked without a change of the test) and requires `FileDescription` and `ProductName` to be `Danaco Nurt` and `CompanyName` to be `Danaco Holding Group Sp. z o.o.`; the descriptions "Danaco Nurt setup" and "Danaco Nurt command shell" of the release 0.1.5 fail it. The release workflow (`packaging.yml`, job `unit`) and `tests/run-all.sh` run it together with the other packaging tests.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
