# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tests/shcompat/integration/common.sh
# Responsibility:   Shared helpers of the integration scenarios of the sh and bash interpreter.
# Dependencies:     none
# Author:           Danaco Official
# Version:          0.1.10, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl

#
# Sourced by the scenario scripts of this directory. A scenario exits with 0
# when it passes, 1 when it fails and 77 when it cannot run on this machine.
#
# Environment:
#   NURT      path of the nurt binary (required)
#   WORKDIR   directory for temporary files (default: a new directory below TMPDIR)

SCENARIO_SKIP=77

if [ -z "${NURT:-}" ] || [ ! -x "$NURT" ]; then
  printf '%s: NURT must name the nurt binary\n' "${0##*/}" >&2
  exit 1
fi

scenario_name=${0##*/}
scenario_failures=0

if [ -z "${WORKDIR:-}" ]; then
  WORKDIR=$(mktemp -d "${TMPDIR:-/tmp}/nurt-scenario.XXXXXX")
  scenario_cleanup=$WORKDIR
fi
trap '[ -z "${scenario_cleanup:-}" ] || rm -rf "$scenario_cleanup"' EXIT

# Prints a progress line.
note() {
  printf '%s: %s\n' "$scenario_name" "$*"
}

# Records a failure and goes on.
failure() {
  scenario_failures=$((scenario_failures + 1))
  printf '%s: FAIL: %s\n' "$scenario_name" "$*" >&2
}

# Ends the scenario because it cannot run here.
skip() {
  printf '%s: SKIP: %s\n' "$scenario_name" "$*"
  exit "$SCENARIO_SKIP"
}

# Ends the scenario with the verdict of the recorded failures.
finish() {
  if [ "$scenario_failures" -eq 0 ]; then
    printf '%s: PASS\n' "$scenario_name"
    exit 0
  fi
  printf '%s: %d failure(s)\n' "$scenario_name" "$scenario_failures" >&2
  exit 1
}

# Returns the dialect that the first line of a file asks for: sh, bash, or
# nothing when the file has no interpreter line of those shells.
dialect_of() {
  first=$(head -n 1 "$1" 2>/dev/null)
  case $first in
    '#!/bin/sh'*|'#! /bin/sh'*|'#!/usr/bin/sh'*|'#!/usr/bin/env sh'*) echo sh ;;
    '#!/bin/bash'*|'#! /bin/bash'*|'#!/usr/bin/bash'*|'#!/usr/bin/env bash'*) echo bash ;;
    '#!'*) echo other ;;
    *) echo sh ;;
  esac
}

# Returns the shell of the system that serves as the reference of a dialect, or
# nothing when it is not installed.
reference_shell() {
  case $1 in
    sh) command -v dash 2>/dev/null ;;
    bash) command -v bash 2>/dev/null ;;
  esac
}

# Checks the syntax of every listed file with the interpreter and with the
# reference shell; a file that the reference accepts and the interpreter
# rejects is a failure. The files are read from the arguments.
check_syntax() {
  checked=0
  for file in "$@"; do
    [ -f "$file" ] || continue
    dialect=$(dialect_of "$file")
    [ "$dialect" = other ] && continue
    reference=$(reference_shell "$dialect")
    [ -n "$reference" ] || continue
    checked=$((checked + 1))
    "$reference" -n "$file" >/dev/null 2>&1
    expected=$?
    "$NURT" "$dialect" -n "$file" >/dev/null 2>"$WORKDIR/syntax.err"
    actual=$?
    if [ "$expected" -eq 0 ] && [ "$actual" -ne 0 ]; then
      substitution_1=$(head -n 1 "$WORKDIR/syntax.err")
      failure "$file: $dialect -n fails ($actual): ${substitution_1}"
    elif [ "$expected" -ne 0 ] && [ "$actual" -eq 0 ]; then
      failure "$file: $dialect -n accepts a file that the reference rejects"
    fi
  done
  note "checked the syntax of $checked file(s)"
}

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
