<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/conventions/branches-and-releases.md -->
<!-- Responsibility:   Documents the branches, the order of a release and the state of main. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.7, 2026-12-04 -->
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

A pull request whose base is `main` and that is not the merge of a release
(an update proposed by Dependabot, for example) is retargeted to the open
branch `release-X.Y.Z` before review.

## Protected and unprotected branches

The organization ruleset of DanacoOfficial protects the default branch and
every branch `release-*` (and `release/*`) in
every repository of the organization: a change arrives only by a pull request,
without required approvals. The ruleset `Ochrona main` of this repository
applies to the same branches and adds the required checks. On a protected
branch of this repository:

- a change arrives only by a pull request; a direct push is rejected;
- a pull request is merged only after the required checks of continuous
  integration pass (Format, Clippy and Test on Linux, macOS and Windows,
  Documentation, Dependency policy, Repository content, Shell scripts,
  Workflow files, Commit messages and sign-off), and only when the branch is
  up to date with its base.

The ruleset does not block the deletion of a protected branch, the rewrite
of its history, or a merge with unresolved review threads. The creation of a
protected branch (a new `release-X.Y.Z` from `main`) does not wait for the
required checks.

Every other branch is unprotected: work branches, trial changes,
experimental features and parallel fixes that are not bound to the order of
a later merge. A push, a rewrite of history and a deletion are allowed on
them without a pull request and without checks.

## Order of a release

1. The branch `release-X.Y.Z` is created from `main`. `X.Y.Z` follows
   [Semantic Versioning 2.0.0](https://semver.org/spec/v2.0.0.html) from the
   current release.
2. The work branches are merged into `release-X.Y.Z` by pull requests. Each
   pull request passes the checks of
   [CONTRIBUTING.md](../../CONTRIBUTING.md#checks-before-a-pull-request) and
   continuous integration on Linux, macOS and Windows.
3. When the work is complete, the release commit is merged into
   `release-X.Y.Z` by a pull request: the version in `Cargo.toml` and the other version fields,
   the file headers of the changed files, and the section `[X.Y.Z]` of
   [CHANGELOG.md](../../CHANGELOG.md) made from `[Unreleased]`.
4. The full check and continuous integration pass for the head of
   `release-X.Y.Z`. The full check is
   [tools/release/full-check.sh](../../tools/release/full-check.sh) (see
   [The full check](#the-full-check)); its summary has no `FAIL`.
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

Nothing is merged into `main` without a release, and no release is
published without the merge into `main`.

## The full check

The checks of a pull request finish in seconds. The builds, the tests, the
documentation, the dependency audit, the hygiene scan and the workflows of the
bindings (`bindings-*.yml`, which run only after a merge into `main` or a
release branch) run in full later, so a fault that only they find would
appear on `main` after the merge. The release 0.1.5 merged with a stale
`bindings/python/src/nurt/types.py`, and the workflow `python-binding` failed
on `main`; the hygiene job `Repository content` exceeded its time limit there
as well.

The rule: **a release is merged into `main` only after the full check has
passed on the head of `release-X.Y.Z`.** The full check is the script
`tools/release/full-check.sh`, run on a clean tree of that head:

```sh
tools/release/full-check.sh --out /tmp/full-check-X.Y.Z
```

It runs the steps `head`, `fmt`, `patterns` (the refresh of the contract,
golden, corpus, hash and tool definition patterns, which must change nothing),
`clippy`, `build`, `test`, `doctest`, `differential`, `doc`,
`docgen-repository`, `deny`, `advisories`, `hygiene-content`, `hygiene-style`,
`hygiene-headers`, `commits` (`origin/main..HEAD`), `shell-scripts`,
`actionlint`, `release-tests`, then the checks that the binding workflows run
after the merge (`bindings-python-types`, `bindings-python-test`,
`bindings-python-mypy`, `bindings-python-ruff`, `bindings-node`, `bindings-go`,
`bindings-dotnet`, `bindings-java`) and `generated-files`, which fails when a
`--check` option of a generator is used in `tools`, in the workflows or in
`bindings/*/tools` without a step that runs it. Each step writes
`<step>.log` to the output directory; `summary.txt` has one line per step
(`PASS`, `FAIL` or `SKIP`) and `exit-code.txt` holds the exit code, which is 0
only when no step failed. A step is skipped only when a tool that it needs is
not installed, and the summary names the tool; the person who merges accepts
every `SKIP` or installs the tool and runs the step again.

A new workflow that runs after a merge, a new generated file with a `--check`
option and a new bindings workflow are added to the script in the same pull
request; `packaging/tests/test_full_check.py` fails otherwise.

## Fix of a published release

A defect of the current release is fixed by the same order with the next
PATCH version: a branch `fix/<topic>`, the branch `release-X.Y.(Z+1)`, the
release commit, the tag, the merge into `main` and the GitHub Release.

A fix that does not wait for the open release (out of order) goes from its
unprotected branch `fix/<topic>` to `main` by a pull request with the same
required checks. The pull request contains the release commit of the next
PATCH version, and its merge is published as that release in the same step,
so that `main` stays equal to the current release. The open branch
`release-X.Y.Z` then takes `main` by a merge and continues unchanged.

A published tag and a published release are not changed. A defect found
after publication is listed under `### Known issues` of the section of the
release in [CHANGELOG.md](../../CHANGELOG.md) until the release that fixes it.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
