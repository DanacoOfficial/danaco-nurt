#!/usr/bin/env bash
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tools/ci/changed-packages.sh
# Responsibility:   Lists the workspace packages that a change touches, with every package that depends on them.
# Dependencies:     cargo, git, jq
# Author:           Danaco Official
# Version:          0.1.10, 2026-12-05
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

jq -r --arg root "${root}/" --arg files "${changed}" -f tools/ci/changed-packages.jq <<<"${metadata}"

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
