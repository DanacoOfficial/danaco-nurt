# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tests/acceptance/linux/lib.sh
# Responsibility:   Result recording and process helpers of the Linux acceptance scripts.
# Dependencies:     bash, coreutils
# Author:           Danaco Official
# Version:          0.1.7, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl
#
# Sourced by the acceptance scripts of tests/acceptance/linux. A script calls
# acceptance_begin with its name and a results directory, records one line per
# scenario with pass, fail or skip, and ends with acceptance_end, whose exit
# code is 1 when any scenario failed.
#
# Results file <results-dir>/<name>.tsv: one line per scenario with the
# identifier, PASS, FAIL or SKIP, and the detail, separated by tabs.

set -euo pipefail

ACCEPTANCE_FAILED=0
ACCEPTANCE_RESULTS=""
ACCEPTANCE_WORK=""

# acceptance_begin NAME RESULTS_DIR: opens the results file and a work
# directory below the current directory. The current directory is the project
# of the run: a change outside the project, in the home directory, needs an
# approval, and /tmp of Debian 13 is a tmpfs, on which the journal is not kept,
# so the scenarios of undo need a directory of the project on a disk volume.
acceptance_begin() {
  mkdir -p "$2"
  ACCEPTANCE_RESULTS="$2/$1.tsv"
  : > "$ACCEPTANCE_RESULTS"
  ACCEPTANCE_WORK="$(mktemp -d "$PWD/nurt-acceptance-$1.XXXXXX")"
}

# record ID STATUS DETAIL: writes one result line and prints it.
record() {
  local detail
  detail="$(printf '%s' "$3" | tr '\t\n' '  ' | cut -c1-400)"
  printf '%s\t%s\t%s\n' "$1" "$2" "$detail" >> "$ACCEPTANCE_RESULTS"
  printf '%-4s %-4s %s\n' "$1" "$2" "$detail"
  if [ "$2" = FAIL ]; then
    ACCEPTANCE_FAILED=1
  fi
}

pass() { record "$1" PASS "$2"; }
fail() { record "$1" FAIL "$2"; }
skip() { record "$1" SKIP "$2"; }

# expect ID EXPECTED ACTUAL DETAIL: pass when the texts are equal.
expect() {
  if [ "$2" = "$3" ]; then
    pass "$1" "$4"
  else
    fail "$1" "$4; expected [$2] got [$3]"
  fi
}

# run_captured SECONDS COMMAND...: runs the command with a time limit and sets
# OUT (standard output), ERR (standard error) and CODE (exit code), which the
# scripts that source this file read.
# shellcheck disable=SC2034
run_captured() {
  local limit="$1"
  shift
  local out_file err_file
  out_file="$(mktemp)"
  err_file="$(mktemp)"
  CODE=0
  timeout --kill-after=5 "$limit" "$@" > "$out_file" 2> "$err_file" || CODE=$?
  OUT="$(cat "$out_file")"
  ERR="$(cat "$err_file")"
  rm -f "$out_file" "$err_file"
}

# median_ms COUNT COMMAND...: runs the command COUNT times and prints the
# median wall-clock time in milliseconds.
median_ms() {
  local count="$1"
  shift
  local i start end
  for ((i = 0; i < count; i++)); do
    start="$(date +%s%N)"
    "$@" > /dev/null 2>&1 || true
    end="$(date +%s%N)"
    echo $(((end - start) / 1000000))
  done | sort -n | awk '{ value[NR] = $1 } END { if (NR % 2) print value[(NR + 1) / 2]; else print int((value[NR / 2] + value[NR / 2 + 1]) / 2) }'
}

# acceptance_end: removes the work directory and returns 1 when a scenario failed.
acceptance_end() {
  rm -rf "$ACCEPTANCE_WORK"
  printf 'results: %s\n' "$ACCEPTANCE_RESULTS"
  return "$ACCEPTANCE_FAILED"
}

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
