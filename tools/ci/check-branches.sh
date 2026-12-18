#!/usr/bin/env bash
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tools/ci/check-branches.sh
# Responsibility:   Checks the branches of the repository and the base of a pull request against the branch rules.
# Dependencies:     gh, jq
# Author:           Danaco Official
# Version:          0.1.13, 2026-12-18
# License:          see the LICENSE file or https://www.danaco-group.pl

set -euo pipefail

#
# Checks the branch rules of docs/conventions/branches-and-releases.md:
#   - the repository has exactly one open release branch release-X.Y.Z and no
#     branch release/<anything>;
#   - every branch other than main and the release branch is the head of an
#     open pull request whose base is the release branch, except a hotfix
#     branch hotfix/<topic>, which is the head of an open pull request into main;
#   - a pull request (when one is named) targets the release branch; only the
#     release branch itself and a hotfix branch target main, and main targets
#     only the release branch (the merge of the hotfixes into the release).
#
# Usage: tools/ci/check-branches.sh [<base-branch> <head-branch>]
# Example: tools/ci/check-branches.sh release-0.1.8 fix/python-typecheck
#
# Environment:
#   GH_REPO    repository in the form owner/name (required).
#   GH_TOKEN   token with read access to branches and pull requests (required
#              outside an authenticated gh session).
#
# Exit code: 0 when every rule holds, 1 when a rule is broken, 2 on wrong use.

if [ "$#" -ne 0 ] && [ "$#" -ne 2 ]; then
  echo "usage: tools/ci/check-branches.sh [<base-branch> <head-branch>]" >&2
  exit 2
fi
if [ -z "${GH_REPO:-}" ]; then
  echo "check-branches: GH_REPO is not set" >&2
  exit 2
fi

readonly MAIN=main
readonly RELEASE_PATTERN='^release-[0-9]+\.[0-9]+\.[0-9]+$'
failures=0

fail() {
  echo "check-branches: $*" >&2
  failures=$((failures + 1))
}

branches=$(gh api --paginate "repos/$GH_REPO/branches?per_page=100" --jq '.[].name')
open_heads=$(gh api --paginate "repos/$GH_REPO/pulls?state=open&per_page=100" \
  --jq '.[] | select(.head.repo.full_name == .base.repo.full_name) | "\(.head.ref) \(.base.ref)"')

releases=$(printf '%s\n' "$branches" | grep -E "$RELEASE_PATTERN" || true)
release_count=$(printf '%s' "$releases" | grep -c . || true)

if [ "$release_count" -ne 1 ]; then
  fail "expected exactly one open release branch release-X.Y.Z, found $release_count: ${releases:-none}"
fi
release=$(printf '%s\n' "$releases" | head -n 1)

while IFS= read -r name; do
  [ -n "$name" ] || continue
  case "$name" in
    "$MAIN") continue ;;
    release/*)
      fail "branch $name uses the form release/<name>; the release branch is release-X.Y.Z"
      continue
      ;;
  esac
  if printf '%s\n' "$name" | grep -qE "$RELEASE_PATTERN"; then
    continue
  fi
  if [ "${name#hotfix/}" != "$name" ]; then
    if ! printf '%s\n' "$open_heads" | grep -qxF "$name $MAIN"; then
      fail "hotfix branch $name is not the head of an open pull request into $MAIN; merge it by a pull request into $MAIN or delete it"
    fi
    continue
  fi
  if ! printf '%s\n' "$open_heads" | grep -qxF "$name $release"; then
    fail "branch $name is not the head of an open pull request into $release; merge it by a pull request into $release or delete it"
  fi
done <<<"$branches"

if [ "$#" -eq 2 ]; then
  base=$1
  head=$2
  if [ "$head" = "$release" ]; then
    if [ "$base" != "$MAIN" ]; then
      fail "the release branch $release is merged only into $MAIN, not into $base"
    fi
  elif [ "${head#hotfix/}" != "$head" ]; then
    if [ "$base" != "$MAIN" ]; then
      fail "the hotfix branch $head is merged only into $MAIN, not into $base"
    fi
  elif [ "$base" != "$release" ]; then
    fail "the pull request from $head targets $base; the base of a pull request is the open release branch $release"
  fi
fi

if [ "$failures" -ne 0 ]; then
  echo "check-branches: $failures rule(s) broken; see docs/conventions/branches-and-releases.md" >&2
  exit 1
fi
echo "check-branches: main, $release and the heads of its open pull requests follow the branch rules"

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
