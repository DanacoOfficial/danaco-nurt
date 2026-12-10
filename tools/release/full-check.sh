#!/usr/bin/env bash
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tools/release/full-check.sh
# Responsibility:   Runs the full check of a release branch: one call of the program danaco-git-test with the scope release.
# Dependencies:     tools/verify/verify.py, danaco-git-test, tests/run-all.sh
# Author:           Danaco Official
# Version:          0.1.10, 2026-12-09
# License:          see the LICENSE file or https://www.danaco-group.pl

set -euo pipefail

#
# Full check of a release branch.
#
# One call of the program danaco-git-test with the scope release: the general
# areas of the program (secrets, commits, headers, names, whitespace, standard,
# rules, dependencies and the others) and, in its area shell-tests, the script
# tests/run-all.sh with the steps that belong to Nurt (format, lint, build, tests,
# patterns, documentation, bindings). The result is the report of the program; a
# step of tests/run-all.sh that already passed for the same git tree is not run again.
#
# Usage:
#
#   tools/release/full-check.sh [options of danaco-git-test]
#
# The options go to tools/verify/verify.py, for example --areas shell-tests or
# --format json. The budget of the run is 1800 s, set by tools/verify/verify.py in
# DANACO_CODE_MCP_GIT_TEST_BUDGET_RELEASE_SECONDS; the program reports a run over it.
#
# Exit code: 0 the check passed, 1 it did not, 2 an error of the call.

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
exec python3 -I "$root/tools/verify/verify.py" --scope release --mode block "$@"

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
