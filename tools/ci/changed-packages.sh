#!/usr/bin/env bash
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tools/ci/changed-packages.sh
# Responsibility:   Lists the workspace packages that a change touches, with every package that depends on them.
# Dependencies:     cargo, git, jq
# Author:           Danaco Official
# Version:          0.1.8, 2026-12-05
# License:          see the LICENSE file or https://www.danaco-group.pl

#
# Prints the cargo arguments that select the packages to test for the change
# <base>...HEAD: `-p <name>` for every workspace package with a changed file
# and for every workspace package that depends on one of them, directly or
# through other packages. A change of a file that every build reads (the
# lock file, the manifest of the workspace, the toolchain, the cargo
# configuration, the configuration of nextest) prints `--workspace`. A
# change outside the packages prints nothing.
#
# Usage: tools/ci/changed-packages.sh <base-ref>
# Example: tools/ci/changed-packages.sh origin/release-0.1.8
#
# Exit codes: 0 the arguments were printed (possibly none); 2 wrong usage or
# a failed command.

set -euo pipefail

if [[ $# -ne 1 ]]; then
  echo "usage: tools/ci/changed-packages.sh <base-ref>" >&2
  exit 2
fi
base="$1"

root="$(git rev-parse --show-toplevel)"
cd "$root"

changed="$(git diff --name-only "${base}...HEAD")"
if [[ -z "${changed}" ]]; then
  exit 0
fi

if grep -qxE 'Cargo\.lock|Cargo\.toml|rust-toolchain(\.toml)?|\.cargo/.*|\.config/nextest\.toml' <<<"${changed}"; then
  echo "--workspace"
  exit 0
fi

metadata="$(cargo metadata --format-version 1 --locked)"

jq -r --arg root "${root}/" --arg files "${changed}" '
  # Workspace packages with the directory of their manifest, relative to the
  # root of the repository and ending with a slash.
  (.workspace_members) as $members
  | [.packages[] | select(.id as $id | $members | index($id))
     | {id, name, dir: (.manifest_path | ltrimstr($root) | sub("Cargo\\.toml$"; ""))}] as $packages
  # The package of a file is the one with the longest directory that holds it.
  | [($files | split("\n"))[] as $file
     | [$packages[] | select(.dir as $dir | $dir != "" and ($file | startswith($dir)))]
     | sort_by(.dir | length) | last | select(. != null) | .id] as $touched
  # Workspace packages that depend on a package of the set, until no package
  # is added.
  | [.resolve.nodes[] | select(.id as $id | $members | index($id))
     | {id, deps: [.deps[].pkg]}] as $nodes
  | {set: ($touched | unique), size: -1}
  | until(.size == (.set | length);
      .size = (.set | length)
      | .set as $set
      | .set = ([$set[], ($nodes[] | select(any(.deps[]; . as $dep | $set | index($dep))) | .id)] | unique))
  | .set as $set
  | [$packages[] | select(.id as $id | $set | index($id)) | .name] | sort
  | map("-p " + .) | join(" ")
' <<<"${metadata}"

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
