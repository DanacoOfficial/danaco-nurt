#!/usr/bin/env bash
# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           integrations/containers/tests/smoke.sh
# Responsibility:   Runs a built image and checks the executable, the license files, the user and the state directory.
# Dependencies:     none
# Author:           Danaco Official
# Version:          0.1.18, 2026-12-05
# License:          see the LICENSE file or https://www.danaco-group.pl

# Runs a built image and checks the executable, the license files, the user
# and the state directory. Usage: smoke.sh IMAGE [ci|devcontainer|nurt].
# CONTAINER_ENGINE names the program that runs the image: docker (default) or podman.

set -euo pipefail
image=${1:?usage: smoke.sh IMAGE [nurt|ci|devcontainer]}
kind=${2:-nurt}
engine=${CONTAINER_ENGINE:-docker}
failures=0

check() {
  local description=$1
  shift
  if "$@" >/dev/null 2>&1; then
    printf 'ok   %s\n' "$description"
  else
    printf 'FAIL %s\n' "$description"
    failures=$((failures + 1))
  fi
}

run_nurt() {
  "$engine" run --rm --entrypoint /usr/local/bin/nurt "$image" "$@"
}

# An image that is not present yet is pulled first: `run` reports a
# pull on its standard error, which the check of the version output reads.
if ! "$engine" image inspect "$image" >/dev/null 2>&1; then
  if ! "$engine" pull --quiet "$image" >/dev/null; then
    printf 'FAIL the image cannot be pulled: %s\n' "$image"
    exit 1
  fi
fi

version_output=$(run_nurt version 2>&1)
case $version_output in
  'nurt '[0-9]*) printf 'ok   version output\n' ;;
  *)
    printf 'FAIL version output: %s\n' "$version_output"
    failures=$((failures + 1))
    ;;
esac

substitution_1=$("$engine" inspect --format '{{range .Config.Env}}{{println .}}{{end}}' "$image" | grep -c '^NURT_STATE_DIR=/var/lib/nurt$')
check 'state directory is set' \
  test "${substitution_1}" -eq 1
substitution_2=$("$engine" inspect --format '{{index .Config.Labels "org.opencontainers.image.licenses"}}' "$image")
check 'license label' \
  test "${substitution_2}" = LicenseRef-Danaco-Nurt-1.0

case $kind in
  nurt)
    substitution_3=$("$engine" inspect --format '{{.Config.User}}' "$image")
    check 'runs as an unprivileged user' \
      test "${substitution_3}" = 65532:65532
    ;;
  ci)
    substitution_4=$("$engine" inspect --format '{{.Config.User}}' "$image")
    check 'runs as an unprivileged user' \
      test "${substitution_4}" = 10001:10001
    check 'git is installed' "$engine" run --rm --entrypoint git "$image" --version
    check 'license files are present' \
      "$engine" run --rm --entrypoint test "$image" -f /usr/share/doc/nurt/LICENSE -a -f /usr/share/doc/nurt/NOTICE
    check 'state directory is writable' \
      "$engine" run --rm --entrypoint touch "$image" /var/lib/nurt/probe
    ;;
  devcontainer)
    check 'git is installed' "$engine" run --rm --entrypoint git "$image" --version
    check 'license files are present' \
      "$engine" run --rm --entrypoint test "$image" -f /usr/share/doc/nurt/LICENSE -a -f /usr/share/doc/nurt/NOTICE
    ;;
  *)
    printf 'unknown image kind: %s\n' "$kind" >&2
    exit 2
    ;;
esac

((failures == 0))

# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
