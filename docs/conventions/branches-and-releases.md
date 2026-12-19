<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/conventions/branches-and-releases.md -->
<!-- Responsibility:   Documents the branches, the order of a release and the state of main. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.13, 2026-12-18 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Branches and releases

## The state of `main`

`main` is the current release. The code of `main` equals the code of the
latest signed release tag `vX.Y.Z` at every moment between two releases; only
a hotfix (see [Hotfix](#hotfix)) changes, between two releases, comments, file
headers and the prose of Markdown files. Without a hotfix the command

```sh
git diff --quiet "$(git describe --tags --abbrev=0 --match 'v*' origin/main)" origin/main
```

exits with code 0. A fix of the code, a feature, a change of the generated
documentation and an update of a dependency wait on their branches until the
release that contains them.

## Branches

| Branch | Content | Base | Merged into |
|---|---|---|---|
| `main` | the current release | — | — |
| `release-X.Y.Z` | the next release: the work merged for it and the release commit | `main` | `main`, when the release is published |
| `fix/<topic>`, `feat/<topic>`, `docs/<topic>`, `build/<topic>` | one change | the tag of the current release, or `release-X.Y.Z` when it exists | `release-X.Y.Z` |
| `hotfix/<topic>` | one correction of comments, headers or prose | `main` | `main`, then by the workflow Main into release into `release-X.Y.Z` |

A work branch holds one change, as a pull request holds one change
([CONTRIBUTING.md](../../CONTRIBUTING.md)). Its commits follow the
[commit conventions](commits.md) and are signed. The name of the topic
follows the [naming rules](naming.md).

The repository has, at every moment, only these branches:

- `main`;
- exactly one open branch `release-X.Y.Z` of the next release;
- the short-lived work branches, each the head of an open pull request into
  `release-X.Y.Z`. A work branch is deleted when its pull request is merged
  (the repository setting deletes the head branch on merge) or closed;
- the short-lived hotfix branches `hotfix/<topic>`, each the head of an open
  pull request into `main`, deleted in the same way.

A branch that is not the head of such a pull request, a second release
branch and a branch named `release/<name>` are not kept: their change is
merged by a pull request into `release-X.Y.Z` or the branch is deleted.
A pull request whose base is `main` and whose head is neither
`release-X.Y.Z` nor a hotfix branch (an update proposed by Dependabot, for
example) is retargeted to `release-X.Y.Z`.

The workflow [Branch policy](../../.github/workflows/branch-policy.yml) and
the script [tools/ci/check-branches.sh](../../tools/ci/check-branches.sh)
enforce these rules: on every pull request (opened, edited, updated) the
workflow retargets a pull request into `main` to the open release branch and
then fails when a rule is broken; a daily run and a manual run check the
branches of the repository. `Branch policy` is a required check of the
protected branches.

## Protected and unprotected branches

The organization ruleset of DanacoOfficial protects the default branch and
every branch `release-*` (and `release/*`) in
every repository of the organization: a change arrives only by a pull request,
without required approvals. The ruleset `Ochrona main` of this repository
applies to the same branches and adds the required checks. On a protected
branch of this repository:

- a change arrives only by a pull request; a direct push is rejected;
- a pull request is merged only after the required checks pass (the quick
  checks of continuous integration: Format, Dependency policy, Shell scripts,
  Workflow files, Commit messages and sign-off, and Branch policy), and only
  when the branch is up to date with its base. The compilation, Clippy, the
  tests and the other jobs of the full run are not checks of a pull request:
  they run once for the release, as [The full check](#the-full-check)
  describes.

The ruleset does not block the deletion of a protected branch, the rewrite
of its history, or a merge with unresolved review threads. The creation of a
protected branch (a new `release-X.Y.Z` from `main`) does not wait for the
required checks.

A work branch is unprotected: a push, a rewrite of history and a deletion
are allowed on it without checks, for as long as its pull request into
`release-X.Y.Z` is open.

## Order of a release

1. The branch `release-X.Y.Z` is created from `main`. `X.Y.Z` follows
   [Semantic Versioning 2.0.0](https://semver.org/spec/v2.0.0.html) from the
   current release.
2. The work branches are merged into `release-X.Y.Z` by pull requests. Each
   pull request passes the checks of
   [CONTRIBUTING.md](../../CONTRIBUTING.md#checks-before-a-pull-request) and
   the local verification of `danaco-git-test`
   (`danaco-git-test --level pre-push`), run once for the pull request; the
   hook `pre-commit` in `.githooks` runs the static checks of the changed
   files on the commit, and the hook `pre-push` runs only gitleaks.
3. When the work is complete, the release commit is merged into
   `release-X.Y.Z` by a pull request: the version in `Cargo.toml` and the other version fields,
   the file headers of the changed files, and the section `[X.Y.Z]` of
   [CHANGELOG.md](../../CHANGELOG.md) made from `[Unreleased]`.
4. The release command `tools/release/release.sh X.Y.Z --publish` opens the
   pull request `release-X.Y.Z` → `main` and starts the full check on GitHub
   Actions once (see [The full check](#the-full-check)), which posts the
   commit status `nurt/release-check` of the head of `release-X.Y.Z`. The
   opening of the pull request and a change of the branch start no check. A
   failed check is fixed by a pull request into `release-X.Y.Z`, and the
   release command is run again, which starts the check of the new head.
5. When the head has the status `nurt/release-check` with the state `success`,
   the signed annotated tag `vX.Y.Z` is created on that head and pushed. The
   workflow [release.yml](../../.github/workflows/release.yml) builds the two
   macOS archives on GitHub runners while the release command builds the six
   Linux and Windows targets and the setup wizards on the server of the
   project and signs `nurt.exe` and the wizards with Authenticode; the command
   then adds the macOS archives, signs `checksums.txt` of every archive with
   the release key of the server and uploads every file as a draft GitHub
   Release under the one tag, as
   [tools/release/README.md](../../tools/release/README.md) describes.
6. The release command then, in one step:
   - publishes the draft GitHub Release `vX.Y.Z`, which starts the workflows
     that publish the packages;
   - merges the pull request `release-X.Y.Z` → `main` with a merge commit,
     so that the tree of `main` equals the tree of `vX.Y.Z` and the tag stays
     in the history of `main`;
   - verifies the signature of `checksums.txt` and the sum of every published
     file.
7. The pull requests merged through the release and the work branches they
   came from are closed and deleted.
8. The branch `release-X.Y.Z` is deleted after the merge into `main`, and
   the branch of the next release, `release-X.Y.(Z+1)` unless the next
   version is decided otherwise, is created from `main` in the same step, so
   that one release branch is open at every moment.

Nothing but a hotfix is merged into `main` without a release, and no release
is published without the merge into `main`. The release command refuses, in
its preflight, a branch `release-X.Y.Z` that does not contain `main`.

## Hotfix

A hotfix corrects, on `main` and without a release, text that no build, test
or release reads: a file header, a comment of a code file, the prose of a
Markdown file (a `README.md` of a directory of code as well). It does not
wait for the next release and skips the full check, so the change itself is
checked, in milliseconds, and nothing else:

1. A branch `hotfix/<topic>` is created from `main`, the correction is
   committed (signed, [commit conventions](commits.md), type `docs` or
   `style`) and pushed, and a pull request into `main` is opened. The
   workflow Branch policy keeps its base.
2. The workflow [Hotfix](../../.github/workflows/text-only-fix.yml) (event
   `pull_request_target`: the workflow and the check of `main` run, never the
   files of the pull request) runs
   [tools/ci/check-text-only.py](../../tools/ci/check-text-only.py) on the
   change `main...hotfix/<topic>` and posts the status `nurt/release-check`
   of the head: `success` when the change is a hotfix, `failure` otherwise.
3. The pull request is merged with a merge commit. The last commit of `main`
   has the status `nurt/release-check` with the state `success`.
4. The workflow [Main into release](../../.github/workflows/main-into-release.yml)
   opens the pull request `main` → `release-X.Y.Z` and merges it, so the next
   release contains the hotfix. A conflict (the release changed the same
   lines) leaves the pull request open; it is resolved by a work branch into
   `release-X.Y.Z`.

The check accepts a change when every changed file:

- is modified: no file is added, deleted or renamed, and the mode stays;
- lies outside the protected paths: `.github/`, `.githooks/`, `.cargo/`,
  `.config/`, `CHANGELOG.md`, `CONTRIBUTING.md`, `website/`, `spec/`,
  `docs/cli/`, `docs/commands/`, `docs/site/`, `docs/cheatsheets/`, the test
  data (`tests/`, `corpus/`, `golden/`, `fixtures/`, `data/`, `testdata/`,
  `snapshots/`), `third_party/`, `node_modules/` and the lock files;
- in a code file (Rust, Python, shell, PowerShell, TOML, YAML, JavaScript,
  TypeScript, Go, C and the other languages with `//` comments), keeps the
  code: the lines without their comments, and every line inside a string, a
  heredoc or a YAML block scalar, are equal before and after. A comment that a
  tool reads is code: a shebang, a coding line, a lint or type directive,
  `#requires`, a Go directive, a Rust doc comment (`///`, `//!`, `/** */`,
  `/*! */`);
- in a Markdown file, changes prose only: no heading, code fence, line of a
  code block, front matter, HTML or component line, image or link definition
  changes, the targets of the links stay, and no string of a source file
  names the file (`include_str!("…/file.md")`, a path in a script).

A hotfix changes no more than 50 files and 500 lines. A change that the check
refuses goes into `release-X.Y.Z` as every other change. The website shows a
hotfix with the next release: the website is built from the release tag.

## The full check

The checks have two levels, and no level compiles or tests on the server of
the project; the server builds only the archives of a release (step 5 above).

The local verification is done by the Danaco program `danaco-git-test`
(engine `danaco_git_test`) with its static checks only: the git hook
`pre-commit` in `.githooks` starts it for the staged files
(`core.hooksPath=.githooks`) and reports its findings without blocking the
commit, the hook `pre-push` runs gitleaks on the pushed commits and refuses a
push to `main`, and the hook `commit-msg` checks the trailers of the work
branches. None of them compiles. The script `tools/verify/verify.py` is the
entry point, the configuration is `.github/git-test.json` and the accepted
exceptions are in `.github/git-test-exceptions.tsv`.

The full check runs only for a release, on GitHub Actions. It is the workflow
[release-check.yml](../../.github/workflows/release-check.yml), which runs
only on request on a release branch, once the work of the release is
complete; the pull request `release-X.Y.Z` → `main`, a change of the branch
and a merge of a fix into it start nothing:

```sh
tools/release/full-check.sh release-X.Y.Z
```

The script takes a passed check of the head as it is, follows a run of the
head in progress or starts the workflow on request, and ends with exit code
0 only when the head has the status `nurt/release-check` with the state
`success`. The workflow calls the whole workflow
[ci.yml](../../.github/workflows/ci.yml) (the hygiene scan, ShellCheck,
actionlint, the commit check of `origin/main..HEAD`, the formatting, Clippy,
the tests on Linux, macOS and Windows, the coverage, the differential tests,
the documentation build, the dependency policy with the security advisories
and the cross-target checks) and the workflows of the five bindings
(`bindings-*.yml`), runs the steps of `tests/run-all.sh` that those workflows
do not run (`patterns`, `unused-dependencies`, `duplicate-dependencies`,
`size-budget`, `release-tests` and `generated-files`), scans the commits of the
release for secrets with gitleaks, and its job `Gate` posts the commit status
`nurt/release-check`: `success` when every job passed, `failure` with the
names of the failed jobs otherwise. The release 0.1.5 merged with a stale
`bindings/python/src/nurt/types.py`, and the workflow `python-binding` failed
on `main`; the full check runs every binding whatever paths the release
changes, so that the release is merged into `main` with the evidence of one
run on one commit.

The rule: **a release is merged into `main` only after the full check has
passed on the head of `release-X.Y.Z`**, that is with the status
`nurt/release-check` in the state `success`. The workflow
[release.yml](../../.github/workflows/release.yml) refuses to build a tag
whose commit has no such status. The workflows of the integrations
(`integrations-*.yml`) and of the oracles (`bench-oracles.yml`,
`cmd-oracle.yml`, `ps-oracle.yml`, `undo-acceptance.yml`) are started on
request (`gh workflow run <file> --ref release-X.Y.Z`) and do not hold the
release. The workflows that publish packages (`bindings-python`,
`bindings-dotnet`, `bindings-java`, `integrations-containers`,
`integrations-devcontainer` and `integrations-vscode`) run when the release is
published. After the publication `tools/release/after-publish.sh` checks the
published files and their signatures, follows winget, sets the repository on
GitHub, announces the release, builds the website (`website.yml`), runs the
program of the host and opens the next release branch `release-X.Y.(Z+1)`.
The property tests with their full number of cases run with
`NURT_PROPTEST_FULL=1`.

The script `tests/run-all.sh` keeps every step of the check (`head`, `fmt`,
`patterns`, `clippy`, `build`, `test`, `doctest`, `differential`, `conformance`, `doc`,
`docgen-repository`, `deny`, `advisories`, `hygiene-content`,
`hygiene-style`, `hygiene-headers`, `shell-scripts`, `actionlint`,
`release-tests`, the checks of the bindings and `generated-files`) for a run on
the machine of a contributor, which `tools/release/full-check.sh --local` starts
through `danaco-git-test` with the scope `release`; a release does not need
it. A new workflow of the full check, a new generated file with a `--check`
option and a new bindings workflow are added to tests/run-all.sh and to
`release-check.yml` in the same pull request; `packaging/tests/test_run_all.py`
fails otherwise.

## Fix of a published release

A defect of the current release is fixed by a pull request from a branch
`fix/<topic>` into the open branch `release-X.Y.Z`. A fix that cannot wait
for the planned content of that release is published by releasing the open
branch earlier, by the order above; the work that is not ready stays on its
pull request and continues in the next release branch. No pull request
merges a fix into `main` directly, and no second release branch is opened
beside the open one.

A published tag and a published release are not changed. The fix of a
defect found after publication is described under `### Fixed` of the section
of the release that contains it in [CHANGELOG.md](../../CHANGELOG.md).

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
