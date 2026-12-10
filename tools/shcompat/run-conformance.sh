#!/usr/bin/env bash
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tools/shcompat/run-conformance.sh
# Responsibility:   Runs the spec tests and the integration scenarios of the sh and bash interpreter and writes the report.
# Dependencies:     fetch-oils.sh, spec_runner.py, python3, the scenarios of tests/shcompat/integration
# Author:           Danaco Official
# Version:          0.1.10, 2026-12-07
# License:          see the LICENSE file or https://www.danaco-group.pl

#
# Runs the whole conformance check of nurt-shcompat against a built nurt binary:
# the Oils spec tests compared with bash and dash (report written to
# tests/shcompat/REPORT.md) and the integration scenarios (initramfs-tools,
# maintainer scripts of dpkg, rustup-init.sh, configure).
#
# Usage:
#   run-conformance.sh --nurt PATH [--oils DIRECTORY] [--report FILE]
#                      [--fail-under PERCENT] [--skip-spec] [--skip-scenarios]
#
#   --nurt          the nurt binary (required)
#   --oils          tree of the Oils spec tests; when it does not exist, it is
#                   downloaded with fetch-oils.sh (default: a directory below
#                   the temporary directory)
#   --report        report file (default: tests/shcompat/REPORT.md of the repository)
#   --fail-under    lowest pass rate of the spec tests in percent (default: 0)
#
# Exit status: 0 everything passed, 1 a check failed, 2 usage error.

set -u

here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)

nurt=""
oils=""
report="$root/tests/shcompat/REPORT.md"
fail_under=0
run_spec=1
run_scenarios=1

while [ "$#" -gt 0 ]; do
  case $1 in
    --nurt) nurt="$2"; shift 2 ;;
    --oils) oils="$2"; shift 2 ;;
    --report) report="$2"; shift 2 ;;
    --fail-under) fail_under="$2"; shift 2 ;;
    --skip-spec) run_spec=0; shift ;;
    --skip-scenarios) run_scenarios=0; shift ;;
    *) printf 'run-conformance: unknown option %s\n' "$1" >&2; exit 2 ;;
  esac
done

[ -x "$nurt" ] || { printf 'run-conformance: --nurt must name the nurt binary\n' >&2; exit 2; }

status=0

if [ "$run_spec" -eq 1 ]; then
  cleanup=""
  if [ -z "$oils" ]; then
    oils=$(mktemp -d)/oils
    cleanup=$(dirname "$oils")
  fi
  if [ ! -d "$oils/spec" ]; then
    bash "$here/fetch-oils.sh" "$oils" || exit 1
  fi
  python3 -I "$here/spec_runner.py" --oils "$oils" --nurt "$nurt" --report "$report" \
    --fail-under "$fail_under" || status=1
  [ -z "$cleanup" ] || rm -rf "$cleanup"
fi

if [ "$run_scenarios" -eq 1 ]; then
  for scenario in dpkg-scripts initramfs-tools rustup-init configure; do
    NURT="$nurt" sh "$root/tests/shcompat/integration/$scenario.sh"
    case $? in
      0|77) ;;
      *) status=1 ;;
    esac
  done
fi

exit "$status"

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
