#!/usr/bin/env bash
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           packaging/winget/submit.sh
# Responsibility:   Submits the rendered winget manifests of a release as a pull request to microsoft/winget-pkgs.
# Dependencies:     gh, jq
# Author:           Danaco Official
# Version:          0.1.13, 2026-12-15
# License:          see the LICENSE file or https://www.danaco-group.pl

set -euo pipefail

#
# Opens the pull request that adds the manifests of one version of Danaco.Nurt
# to microsoft/winget-pkgs. The manifests are the files rendered by
# packaging/release/render.py from packaging/winget; the producer header of the
# templates is replaced by one line naming the source, as winget-pkgs keeps
# only the manifest content.
#
# The master branch of the fork is first brought level with microsoft/winget-pkgs;
# the branch Danaco.Nurt-<version> is then created in the fork through the
# GitHub API on top of it, so no clone of winget-pkgs is needed. The script ends without a change when winget-pkgs
# already has the version or an open pull request of the fork for it.
#
# Usage: packaging/winget/submit.sh <version> <manifest-directory>
# Example: packaging/winget/submit.sh 0.1.13 rendered/winget/manifests/d/Danaco/Nurt/0.1.13
#
# Environment:
#   GH_TOKEN      token of the owner of the fork: a classic personal access
#                 token with the scopes public_repo and workflow (required
#                 unless DRY_RUN=1).
#   WINGET_FORK   fork of microsoft/winget-pkgs (default: DanacoGroup/winget-pkgs).
#   DRY_RUN       1 prints the manifests and the pull request without sending
#                 them and without asking GitHub.
#

readonly UPSTREAM=microsoft/winget-pkgs
readonly BASE=master
readonly PACKAGE_DIR=manifests/d/Danaco/Nurt
readonly SOURCE_LINE="# Created by Danaco Official from packaging/winget of github.com/DanacoOfficial/danaco-nurt"
readonly FILES="Danaco.Nurt.yaml Danaco.Nurt.installer.yaml Danaco.Nurt.locale.en-US.yaml"

die() {
  echo "submit-winget: $*" >&2
  exit 1
}

# Prints a manifest with the schema line, the source line, an empty line and
# the content without comments and without leading or trailing empty lines.
strip_manifest() {
  awk -v source="$SOURCE_LINE" '
    NR == 1 { print; print source; print ""; next }
    /^#/ { next }
    { lines[++n] = $0 }
    END {
      s = 1; while (s <= n && lines[s] == "") s++
      e = n; while (e >= s && lines[e] == "") e--
      for (i = s; i <= e; i++) print lines[i]
    }' "$1"
}

[ "$#" -eq 2 ] || die "usage: submit.sh <version> <manifest-directory>"
version=$1
manifests=$2
fork=${WINGET_FORK:-DanacoGroup/winget-pkgs}
owner=${fork%%/*}
branch="Danaco.Nurt-$version"
target="$PACKAGE_DIR/$version"

[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "version '$version' is not X.Y.Z"
for name in $FILES; do
  [ -f "$manifests/$name" ] || die "missing manifest $manifests/$name"
  grep -q "^PackageVersion: $version\$" "$manifests/$name" \
    || die "$manifests/$name does not carry PackageVersion $version"
done
[ "${DRY_RUN:-0}" = 1 ] || [ -n "${GH_TOKEN:-}" ] \
  || die "GH_TOKEN is empty: set the secret WINGET_PUBLISH_TOKEN of the environment release"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
for name in $FILES; do
  strip_manifest "$manifests/$name" >"$work/$name"
done

if [ "${DRY_RUN:-0}" = 1 ]; then
  for name in $FILES; do
    echo "=== $target/$name"
    cat "$work/$name"
  done
  echo "=== pull request into $UPSTREAM:$BASE from $owner:$branch"
  exit 0
fi

if gh api "repos/$UPSTREAM/contents/$target?ref=$BASE" >/dev/null 2>&1; then
  echo "submit-winget: $UPSTREAM already has $target; nothing to do"
  exit 0
fi
open=$(gh pr list --repo "$UPSTREAM" --head "$branch" --state open \
  --json number,headRepositoryOwner \
  --jq "[.[] | select(.headRepositoryOwner.login == \"$owner\") | .number] | map(tostring) | join(\" \")")
if [ -n "$open" ]; then
  echo "submit-winget: pull request $open of $owner for $branch is open; nothing to do"
  exit 0
fi

if gh api "repos/$UPSTREAM/contents/$PACKAGE_DIR?ref=$BASE" >/dev/null 2>&1; then
  title="New version: Danaco.Nurt version $version"
else
  title="New package: Danaco.Nurt version $version"
fi
body="Manifests of the release v$version of [Danaco Nurt](https://github.com/DanacoOfficial/danaco-nurt/releases/tag/v$version), rendered from \`packaging/winget\` and checked with \`winget validate\` by the release workflow."

gh api --method POST "repos/$fork/merge-upstream" -f branch="$BASE" >/dev/null
base_sha=$(gh api "repos/$fork/git/ref/heads/$BASE" --jq .object.sha)
tree_entries=$(for name in $FILES; do
  jq -n --arg path "$target/$name" --rawfile content "$work/$name" \
    '{path: $path, mode: "100644", type: "blob", content: $content}'
done | jq -s .)
tree=$(jq -n --arg base "$base_sha" --argjson tree "$tree_entries" '{base_tree: $base, tree: $tree}' \
  | gh api "repos/$fork/git/trees" --input - --jq .sha)
commit=$(jq -n --arg message "$title" --arg tree "$tree" --arg parent "$base_sha" \
  '{message: $message, tree: $tree, parents: [$parent]}' \
  | gh api "repos/$fork/git/commits" --input - --jq .sha)

# A branch left by an earlier run without an open pull request is moved to the
# new commit.
if gh api "repos/$fork/git/ref/heads/$branch" >/dev/null 2>&1; then
  gh api --method PATCH "repos/$fork/git/refs/heads/$branch" -f sha="$commit" -F force=true >/dev/null
else
  gh api --method POST "repos/$fork/git/refs" -f ref="refs/heads/$branch" -f sha="$commit" >/dev/null
fi

gh pr create --repo "$UPSTREAM" --base "$BASE" --head "$owner:$branch" --title "$title" --body "$body"

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
