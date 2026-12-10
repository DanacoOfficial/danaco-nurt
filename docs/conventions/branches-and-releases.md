<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/conventions/branches-and-releases.md -->
<!-- Responsibility:   Documents the branches, the order of a release and the state of main. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.9, 2026-12-07 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Branches and releases

## The state of `main`

`main` is the current release. The content of `main` equals the content of
the latest signed release tag `vX.Y.Z` at every moment between two releases:

```sh
git diff --quiet "$(git describe --tags --abbrev=0 --match 'v*' origin/main)" origin/main
```

The command exits with code 0. No commit reaches `main` between two
releases: a fix, a feature, a change of the documentation and an update of a
dependency wait on their branches until the release that contains them.

## Branches

| Branch | Content | Base | Merged into |
|---|---|---|---|
| `main` | the current release | — | — |
| `release-X.Y.Z` | the next release: the work merged for it and the release commit | `main` | `main`, when the release is published |
| `fix/<topic>`, `feat/<topic>`, `docs/<topic>`, `build/<topic>` | one change | the tag of the current release, or `release-X.Y.Z` when it exists | `release-X.Y.Z` |

A work branch holds one change, as a pull request holds one change
([CONTRIBUTING.md](../../CONTRIBUTING.md)). Its commits follow the
[commit conventions](commits.md) and are signed. The name of the topic
follows the [naming rules](naming.md).

The repository has, at every moment, only these branches:

- `main`;
- exactly one open branch `release-X.Y.Z` of the next release;
- the short-lived work branches, each the head of an open pull request into
  `release-X.Y.Z`. A work branch is deleted when its pull request is merged
  (the repository setting deletes the head branch on merge) or closed.

A branch that is not the head of such a pull request, a second release
branch and a branch named `release/<name>` are not kept: their change is
merged by a pull request into `release-X.Y.Z` or the branch is deleted.
A pull request whose base is `main` and whose head is not `release-X.Y.Z`
(an update proposed by Dependabot, for example) is retargeted to
`release-X.Y.Z`.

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
4. The full check passes for the head of `release-X.Y.Z`. The full check is
   [tools/release/full-check.sh](../../tools/release/full-check.sh) (see
   [The full check](#the-full-check)); its summary has no `FAIL`. The full
   run of continuous integration is started manually, once, on that head;
   it runs in parallel with the release and does not hold it.
5. The release artifacts are built from that commit and signed, as
   [tools/release/README.md](../../tools/release/README.md) describes, and
   checked: sums, signatures, a run on each supported system.
6. The release is approved. Then, in one step:
   - the signed annotated tag `vX.Y.Z` is created on the head of
     `release-X.Y.Z` and pushed;
   - the pull request `release-X.Y.Z` → `main` is merged with a merge commit,
     so that the tree of `main` equals the tree of `vX.Y.Z` and the tag stays
     in the history of `main`;
   - the GitHub Release `vX.Y.Z` is published from the tag with the
     artifacts.
7. The pull requests merged through the release and the work branches they
   came from are closed and deleted.
8. The branch `release-X.Y.Z` is deleted after the merge into `main`, and
   the branch of the next release, `release-X.Y.(Z+1)` unless the next
   version is decided otherwise, is created from `main` in the same step, so
   that one release branch is open at every moment.

Nothing is merged into `main` without a release, and no release is
published without the merge into `main`.

## The full check

The checks have two levels.

The local verification is done by the Danaco program `danaco-git-test`
(engine `danaco_git_test`), which checks pull requests, commits, branches and
merges on the machine of the contributor. The git hook `pre-commit` in
`.githooks` starts it for the staged files (`core.hooksPath=.githooks`), the
hook `pre-push` runs only gitleaks and refuses a push to `main`, the script
`tools/verify/verify.py` is its entry point, the configuration is
`.github/verify.json` (mode `report`) and the accepted exceptions are in
`.github/verify-exceptions.tsv`. The agent runs it by hand with
`danaco-git-test --level pre-push` (or with the MCP tool GitTest),
and after the level `full` or `release` it posts the commit status
`danaco/verification` (`--post-status`). On GitHub remain the workflow
`branch-policy.yml`, the workflows that publish packages
(`release: published`) and the full run below.

The full run runs only for a release. It consists of the whole workflow
[ci.yml](../../.github/workflows/ci.yml): the hygiene scan, ShellCheck,
actionlint, the commit check of `origin/main..HEAD`, the formatting, Clippy,
the tests on Linux, macOS and Windows, the coverage, the differential tests,
the documentation build, the dependency policy with the security advisories,
the cross-target checks and the acceptance run of the Node.js host, and of the
workflows of the bindings, of the integrations and of the benchmark oracles.
The workflows are started only manually (`workflow_dispatch`), once, at the
release, on the head of `release-X.Y.Z`. The run goes in parallel with the
release and does not hold it; a defect that its result shows is fixed by a new
pull request:

```sh
gh workflow run ci.yml --ref release-X.Y.Z
```

The same command with the file name of each workflow of the bindings
(`bindings-*.yml`), of the integrations (`integrations-*.yml`) and of the
benchmark oracles (`bench-oracles.yml`) starts it. A pull request, a push, a
merge group and a schedule start none of these workflows, and a new security
advisory stops the run. The workflows that publish packages (`bindings-python`,
`bindings-dotnet`, `bindings-java`, `integrations-containers`,
`integrations-devcontainer` and `integrations-vscode`) also run when a release
is published. The property tests with their full number of cases run locally
with `NURT_PROPTEST_FULL=1`.

The full check repeats the checks of the full run locally on the head of the
release branch, adds the refresh of the patterns and the checks of every
binding whatever paths the release changes, and records the result in one
summary, so that the release is merged into `main` with the evidence of one
run on one commit. The release 0.1.5 merged with a
stale `bindings/python/src/nurt/types.py`, and the workflow `python-binding`
failed on `main`; the hygiene job `Repository content` exceeded its time limit
there as well.

The rule: **a release is merged into `main` only after the full check has
passed on the head of `release-X.Y.Z`.** The full check is the script
`tools/release/full-check.sh`, run on a clean tree of that head. It calls the
program `danaco-git-test` with the scope `release`, and the program runs the
steps that belong to Nurt with `tests/run-all.sh`:

```sh
tools/release/full-check.sh
```

The script `tests/run-all.sh` runs the steps `head`, `fmt`, `patterns` (the refresh of the contract,
golden, corpus, hash and tool definition patterns, which must change nothing),
`clippy`, `build`, `test`, `doctest`, `differential`, `doc`,
`docgen-repository`, `deny`, `advisories`, `hygiene-content`, `hygiene-style`,
`hygiene-headers`, `shell-scripts`,
`actionlint`, `release-tests`, then the checks that the binding workflows run
(`bindings-python-types`, `bindings-python-test`,
`bindings-python-mypy`, `bindings-python-ruff`, `bindings-node`, `bindings-go`,
`bindings-dotnet`, `bindings-java`) and `generated-files`, which fails when a
`--check` option of a generator is used in `tools`, in the workflows or in
`bindings/*/tools` without a step that runs it. Each step writes
`<step>.log` to the output directory; `summary.txt` has one line per step
(`PASS`, `FAIL` or `SKIP`) and `exit-code.txt` holds the exit code, which is 0
only when no step failed. A step is skipped only when a tool that it needs is
not installed, and the summary names the tool; the person who merges accepts
every `SKIP` or installs the tool and runs the step again.

A new workflow of the full run of a release, a new generated file with a `--check`
option and a new bindings workflow are added to tests/run-all.sh in the same pull
request; `packaging/tests/test_run_all.py` fails otherwise.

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
