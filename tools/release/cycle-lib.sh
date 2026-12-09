#!/usr/bin/env bash
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tools/release/cycle-lib.sh
# Responsibility:   Shell functions of the check and build scripts: the shared build directory, the disk guard, the removal of temporary files and the time budgets.
# Dependencies:     none
# Author:           Danaco Official
# Version:          0.1.9, 2026-12-09
# License:          see the LICENSE file or https://www.danaco-group.pl

#
# Functions that tools/release/full-check.sh and tools/release/build-release.sh
# share. The file is sourced; it sets no shell option and runs nothing by
# itself. The caller sets root (the repository) before it calls a function, and
# cycle_name (the name in the messages).
#

# The functions are called by the scripts that source this file, which also set root.
# shellcheck disable=SC2154,SC2329
set -euo pipefail

# Runs a tool of tools/release with the Python interpreter in isolated mode.
cycle_tool() {
  local name="$1"
  shift
  python3 -I "$root/tools/release/$name" "$@"
}

# Prints the shared build directory of the project configuration.
cycle_target_dir() {
  cycle_tool cycle_disk.py configured --root "$root"
}

# Stops with exit code 1 and a message of the tool when a variable names a build
# directory other than the configured one. The variable has precedence over the
# configuration, so a script that accepted it would build in a directory of its
# own.
cycle_require_shared_target() {
  cycle_tool cycle_disk.py check-environment --root "$root" || exit 1
}

# Least free space of the disk before a build in GiB (NURT_MIN_FREE_GIB, default 150).
cycle_min_free_gib="${NURT_MIN_FREE_GIB:-150}"

# The build directory that the three functions below work on; set by their caller.
cycle_dir=""

cycle_free_gib() {
  cycle_tool cycle_disk.py free --dir "$cycle_dir"
}

cycle_used_gib() {
  cycle_tool cycle_disk.py usage --dir "$cycle_dir"
}

cycle_guard_text() {
  cycle_tool cycle_disk.py guard --dir "$cycle_dir" --min-free-gib "$cycle_min_free_gib" --limit-gib "$cycle_target_limit_gib" 2>&1
}

# Prints one line with the free space of the disk and the size of the build
# directory (argument: the directory, default the configured one), for the
# summary of a check or of a build.
cycle_disk_line() {
  cycle_dir="${1:-$(cycle_target_dir)}"
  printf 'disk free %s GiB, build directory %s GiB (%s)' "$(cycle_free_gib)" "$(cycle_used_gib)" "$cycle_dir"
}

# Checks the free space before a build (argument: the build directory, default
# the configured one). Below the minimum the build directory is pruned inside
# (see cycle_prune_target), and when that frees too little the script stops with
# exit code 1 and the message instead of filling the disk.
cycle_disk_guard() {
  local text
  cycle_dir="${1:-$(cycle_target_dir)}"
  if ! text="$(cycle_guard_text)"; then
    printf '%s: error: %s\n' "${cycle_name:-cycle}" "$text" >&2
    exit 1
  fi
  printf '%s: %s\n' "${cycle_name:-cycle}" "$text" >&2
}

# Size limit of the shared build directory in GiB (NURT_TARGET_LIMIT_GIB, default 150).
cycle_target_limit_gib="${NURT_TARGET_LIMIT_GIB:-150}"

# Prunes the shared build directory to its limit. The artifacts are removed
# inside the directory, oldest first (incremental caches, other targets, the
# outdated files of the dependencies); the directory is not emptied and a profile
# that a running cargo holds is skipped.
cycle_prune_target() {
  local text
  text="$(cycle_tool cycle_disk.py prune --dir "$(cycle_target_dir)" --limit-gib "$cycle_target_limit_gib")"
  printf '%s: %s\n' "${cycle_name:-cycle}" "$text" >&2
}

# Paths that the script removes when it ends and functions that it calls then.
cycle_cleanup_paths=()
cycle_cleanup_functions=()

# Removes the registered paths permanently (not to the trash) and calls the
# registered functions. The traps call it once; a second call finds nothing to do.
cycle_cleanup() {
  local path function_name
  for path in "${cycle_cleanup_paths[@]}"; do
    rm -rf -- "$path"
  done
  cycle_cleanup_paths=()
  for function_name in "${cycle_cleanup_functions[@]}"; do
    "$function_name" || true
  done
  cycle_cleanup_functions=()
}

# Installs the cleanup on the normal end, on an error end, on an interrupt and
# on a termination of the script.
cycle_install_cleanup() {
  trap cycle_cleanup EXIT
  trap 'cycle_cleanup; exit 130' INT
  trap 'cycle_cleanup; exit 143' TERM
}

# Registers paths for removal at the end of the script.
cycle_remove_at_exit() {
  cycle_cleanup_paths+=("$@")
  cycle_install_cleanup
}

# Registers a function that the script calls at its end, after the paths are removed.
cycle_call_at_exit() {
  cycle_cleanup_functions+=("$1")
  cycle_install_cleanup
}

# Creates a temporary directory below $TMPDIR (argument: the name prefix),
# registers it for removal at the end of the script and sets cycle_temp_dir to
# its path. The caller must not run the function in a command substitution: the
# registration would be lost with the subshell.
cycle_temp_dir=""
cycle_make_temp_dir() {
  cycle_temp_dir="$(mktemp -d "${TMPDIR:-/tmp}/${1:-nurt-cycle}-XXXXXX")"
  cycle_remove_at_exit "$cycle_temp_dir"
}

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
