#!/bin/sh
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tests/shcompat/integration/rustup-init.sh
# Responsibility:   Scenario: the installer script of rustup answers --help under the interpreter.
# Dependencies:     common.sh, curl or wget (when the script is not given)
# Author:           Danaco Official
# Version:          0.1.10, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl

#
# Runs rustup-init.sh with --help under the interpreter in the dialect sh and
# compares the output and the exit status with the run under dash. The script
# is read from the file named by RUSTUP_INIT_SH, or downloaded from
# https://sh.rustup.rs.
#
# Environment: NURT (required), WORKDIR (optional), RUSTUP_INIT_SH (optional).

substitution_1=$(dirname "$0")
. "${substitution_1}/common.sh"

script=${RUSTUP_INIT_SH:-}
if [ -z "$script" ]; then
  script="$WORKDIR/rustup-init.sh"
  if command -v curl >/dev/null 2>&1; then
    curl --fail --silent --show-error --location --max-time 60 --output "$script" https://sh.rustup.rs ||
      skip "the script cannot be downloaded"
  elif command -v wget >/dev/null 2>&1; then
    wget --quiet --timeout=60 --output-document="$script" https://sh.rustup.rs ||
      skip "the script cannot be downloaded"
  else
    skip "neither curl nor wget is available"
  fi
fi
[ -s "$script" ] || skip "the script is empty"

"$NURT" sh -n "$script" 2>"$WORKDIR/syntax.err" ||
  substitution_2=$(head -n 1 "$WORKDIR/syntax.err")
  failure "sh -n fails: ${substitution_2}"

"$NURT" sh "$script" --help >"$WORKDIR/nurt.out" 2>"$WORKDIR/nurt.err"
nurt_status=$?
substitution_3=$(head -n 1 "$WORKDIR/nurt.err")
[ "$nurt_status" -eq 0 ] || failure "--help exits with $nurt_status: ${substitution_3}"
grep -q 'rustup-init' "$WORKDIR/nurt.out" || failure "the help text does not mention rustup-init"
grep -q 'USAGE\|Usage' "$WORKDIR/nurt.out" || failure "the help text has no usage section"

reference=$(command -v dash || true)
if [ -n "$reference" ]; then
  "$reference" "$script" --help >"$WORKDIR/dash.out" 2>"$WORKDIR/dash.err"
  dash_status=$?
  [ "$dash_status" -eq "$nurt_status" ] || failure "exit status $nurt_status differs from dash ($dash_status)"
  diff -q "$WORKDIR/dash.out" "$WORKDIR/nurt.out" >/dev/null ||
    failure "the help text differs from the output of dash"
fi

finish

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
