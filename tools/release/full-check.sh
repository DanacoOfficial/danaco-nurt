#!/usr/bin/env bash
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tools/release/full-check.sh
# Responsibility:   Runs the full check of a release branch: the workflow release-check.yml on GitHub Actions, or with --local the program danaco-git-test with the scope release.
# Dependencies:     tools/release/github-runs.sh, .github/workflows/release-check.yml, gh, git; with --local tools/verify/verify.py, danaco-git-test, tests/run-all.sh
# Author:           Danaco Official
# Version:          0.1.13, 2026-12-14
# License:          see the LICENSE file or https://www.danaco-group.pl

set -euo pipefail

#
# Full check of a release branch.
#
# By default the check runs on GitHub Actions: the script takes a passed check of
# the head as it is, follows a run of the workflow release-check.yml of the head in
# progress, or starts the workflow on request on the branch, waits for the run and
# prints its result. The workflow runs only on request, once per release. The
# workflow runs the workflows of CI and of the bindings, the steps of
# tests/run-all.sh that they do not run and the scan of secrets, and posts the
# commit status nurt/release-check of the head of the branch, which the release
# requires. Nothing is built on the machine that calls the script. The branch must
# be pushed: the local head must equal the head of the branch on GitHub.
#
# With --local the script runs the earlier local check instead: one call of the
# program danaco-git-test with the scope release (tools/verify/verify.py), which
# builds and tests on the machine that calls it and posts no status.
#
# Usage:
#
#   tools/release/full-check.sh [<branch>]
#   tools/release/full-check.sh --local [options of danaco-git-test]
#
#   <branch>  the release branch to check; the current branch when omitted
#
# Exit code: 0 the check passed, 1 it did not, 2 an error of the call.

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"

if [ "${1:-}" = --local ]; then
  shift
  exec python3 -I "$root/tools/verify/verify.py" --scope release --mode block "$@"
fi

case "${1:-}" in
  -h | --help)
    sed -n '/^# Usage:/,/^# Exit code/p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//' >&2
    exit 2
    ;;
  -*)
    printf 'full-check: unknown option %s\n' "$1" >&2
    exit 2
    ;;
esac

# shellcheck source=tools/release/github-runs.sh
. "$root/tools/release/github-runs.sh"

branch="${1:-$(git -C "$root" rev-parse --abbrev-ref HEAD)}"
git -C "$root" fetch --quiet origin "refs/heads/$branch" || { printf 'full-check: the branch %s is not on GitHub\n' "$branch" >&2; exit 2; }
remote="$(git -C "$root" rev-parse FETCH_HEAD)"
if [ $# -eq 0 ]; then
  local_head="$(git -C "$root" rev-parse HEAD)"
  if [ "$local_head" != "$remote" ]; then
    printf 'full-check: the local head %s differs from the head %s of %s on GitHub; push the branch first\n' "$local_head" "$remote" "$branch" >&2
    exit 2
  fi
fi

result=0
github_release_check "$branch" "$remote" || result=1
state="$(github_status_state "$remote")"
printf 'full-check: %s %s: %s %s\n' "$branch" "$remote" "$github_check_context" "$state" >&2
exit "$result"

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
