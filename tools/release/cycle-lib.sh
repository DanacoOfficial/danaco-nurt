#!/usr/bin/env bash
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tools/release/cycle-lib.sh
# Responsibility:   Shell functions of the check and build scripts: the shared build directory, the disk guard, the removal of temporary files and the time budgets.
# Dependencies:     none
# Author:           Danaco Official
# Version:          0.1.10, 2026-12-09
# License:          see the LICENSE file or https://www.danaco-group.pl

#
# Functions that tools/release/full-check.sh and tools/release/build-release.sh
# share. The file is sourced; it sets the shell options -e, -u and pipefail of
# the script that sources it and runs nothing else by itself. The caller sets root (the repository) before it calls a function, and
# cycle_name (the name in the messages).
#

# The functions are called by the scripts that source this file, which also set root.
# shellcheck disable=SC2034,SC2154,SC2329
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

# Copies the files that a list names (one path per line, relative to the repository)
# into a directory, with their directories. Paths that no longer exist, links and
# directories are left out.
cycle_copy_listed_files() {
  local list="$1" destination="$2" path parent
  while IFS= read -r path; do
    if [ -f "$root/$path" ] && [ ! -L "$root/$path" ]; then
      parent="${path%/*}"
      if [ "$parent" != "$path" ]; then mkdir -p "$destination/$parent"; fi
      cp -- "$root/$path" "$destination/$path"
    fi
  done <"$list"
}

# Time budgets in seconds of the levels of the development cycle: the hook of a
# commit, the check of a change, the full check, the build of the release and the
# whole release. The budget of the hook is kept by danaco-git-test (level
# pre-commit, 30 s); the other budgets are checked by the scripts at their end.
cycle_budget_hook_commit=30
cycle_budget_changed_check=300
cycle_budget_full_check=900
cycle_budget_release_build=1200
cycle_budget_release=1800

# Prints the line of a budget: the duration, the budget and whether the budget is
# kept. Arguments: seconds, budget in seconds, name of the level.
cycle_budget_text() {
  local seconds="$1" budget="$2" level="$3"
  if [ "$seconds" -le "$budget" ]; then
    printf 'budget %s: %ss of %ss, within the budget' "$level" "$seconds" "$budget"
  else
    printf 'budget %s: %ss of %ss, OVER THE BUDGET by %ss' "$level" "$seconds" "$budget" "$((seconds - budget))"
  fi
}

# Paths that the script removes when it ends, the functions that print its summary
# before that and the functions that it calls after that.
cycle_cleanup_paths=()
cycle_summary_functions=()
cycle_cleanup_functions=()

# The exit code of the script, set when it ends; a summary function reads it.
cycle_exit_code=0

# Removes files and directories permanently. The program rm of the server of the
# project moves what it removes to a trash directory, which frees no space; the
# system program at /bin/rm removes the data.
cycle_rm() {
  local tool=/bin/rm
  if [ ! -x "$tool" ]; then tool="rm"; fi
  "$tool" -rf -- "$@"
}

# Calls the summary functions, removes the registered paths permanently (not to
# the trash) and calls the registered functions. The traps call it once; a second
# call finds nothing to do.
cycle_cleanup() {
  local path function_name
  for function_name in "${cycle_summary_functions[@]}"; do
    "$function_name" || true
  done
  cycle_summary_functions=()
  for path in "${cycle_cleanup_paths[@]}"; do
    cycle_rm "$path"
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
  trap 'cycle_exit_code=$?; cycle_cleanup' EXIT
  trap 'cycle_exit_code=130; cycle_cleanup; exit 130' INT
  trap 'cycle_exit_code=143; cycle_cleanup; exit 143' TERM
}

# Registers a function that prints the summary of the script at its end, before
# the registered paths are removed; the function reads cycle_exit_code.
cycle_summarize_at_exit() {
  cycle_summary_functions+=("$1")
  cycle_install_cleanup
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

# Preflight of the release. Every check adds its problems to cycle_problems with
# cycle_problem, and cycle_preflight prints them together, so that one run shows
# every fault before anything is built or checked.
cycle_problems=()

# Adds a problem to the list.
cycle_problem() {
  cycle_problems+=("$*")
}

# Checks that CHANGELOG.md holds the section of the version or the section Unreleased.
# Argument: the version.
cycle_check_changelog() {
  local version="$1"
  if ! grep -Eq "^## \[(${version//./\\.}|Unreleased)\]" "$root/CHANGELOG.md"; then
    cycle_problem "CHANGELOG.md has no section [$version] and no section [Unreleased]"
  fi
}

# Checks the toolchain of the release: build-release.sh with --preflight checks the Rust
# standard library of every target, zig, cargo-xwin, the resource compiler, clang, gpg and
# the signing configuration, and ends before it builds anything. Argument: the version.
cycle_version=""
cycle_toolchain_text() {
  bash "$root/tools/release/build-release.sh" "$cycle_version" "${TMPDIR:-/tmp}/nurt-preflight-$$" --release --preflight 2>&1
}

cycle_check_toolchain() {
  local text
  cycle_version="$1"
  if ! text="$(cycle_toolchain_text)"; then
    cycle_problem "toolchain: $text"
  fi
}

# Checks the free space of the disk, without pruning the build directory.
cycle_check_disk() {
  local free
  cycle_dir="$(cycle_target_dir)"
  free="$(cycle_free_gib)"
  if ! awk -v free="$free" -v minimum="$cycle_min_free_gib" 'BEGIN { exit !(free + 0 >= minimum + 0) }'; then
    cycle_problem "the disk has $free GiB free, less than the minimum of $cycle_min_free_gib GiB (NURT_MIN_FREE_GIB)"
  fi
}

# The signing configuration of the account: lines KEY=VALUE with paths and identifiers,
# never the content of a key (see tools/release/README.md). The file is read, not run.
cycle_signing_config="${NURT_RELEASE_SIGNING_CONFIG:-${HOME:-}/.config/danaco-nurt/release-signing.conf}"
cycle_sign_home=""
cycle_sign_id=""
cycle_sign_p12=""
cycle_sign_pass_file=""
cycle_config_error=""

# Prints a value of the signing configuration without the double quotes around it.
cycle_unquote() {
  local value="$1"
  value="${value#\"}"
  printf '%s\n' "${value%\"}"
}

# Reads the signing configuration into cycle_sign_home, cycle_sign_id, cycle_sign_p12
# and cycle_sign_pass_file. Returns 1 and sets cycle_config_error when the file is missing,
# holds an unknown key, holds a pair with one key or holds no pair.
cycle_read_signing_config() {
  local key value
  cycle_sign_home=""
  cycle_sign_id=""
  cycle_sign_p12=""
  cycle_sign_pass_file=""
  if [ ! -f "$cycle_signing_config" ]; then
    cycle_config_error="no signing configuration: create $cycle_signing_config with the lines GNUPGHOME=<directory>, SIGNING_KEY_ID=<key identifier>, CODESIGN_P12=<file> and CODESIGN_PASSWORD_FILE=<file>"
    return 1
  fi
  while IFS='=' read -r key value || [ -n "$key" ]; do
    case "$key" in
      "" | "#"*) ;;
      GNUPGHOME) cycle_sign_home="$(cycle_unquote "$value")" ;;
      SIGNING_KEY_ID) cycle_sign_id="$(cycle_unquote "$value")" ;;
      CODESIGN_P12) cycle_sign_p12="$(cycle_unquote "$value")" ;;
      CODESIGN_PASSWORD_FILE) cycle_sign_pass_file="$(cycle_unquote "$value")" ;;
      *)
        cycle_config_error="unknown key $key in $cycle_signing_config"
        return 1
        ;;
    esac
  done <"$cycle_signing_config"
  if { [ -n "$cycle_sign_home" ] || [ -n "$cycle_sign_id" ]; } && { [ -z "$cycle_sign_home" ] || [ -z "$cycle_sign_id" ]; }; then
    cycle_config_error="$cycle_signing_config needs both GNUPGHOME and SIGNING_KEY_ID"
    return 1
  fi
  if { [ -n "$cycle_sign_p12" ] || [ -n "$cycle_sign_pass_file" ]; } && { [ -z "$cycle_sign_p12" ] || [ -z "$cycle_sign_pass_file" ]; }; then
    cycle_config_error="$cycle_signing_config needs both CODESIGN_P12 and CODESIGN_PASSWORD_FILE"
    return 1
  fi
  if [ -z "$cycle_sign_home" ] && [ -z "$cycle_sign_p12" ]; then
    cycle_config_error="$cycle_signing_config names no key: set GNUPGHOME and SIGNING_KEY_ID, or CODESIGN_P12 and CODESIGN_PASSWORD_FILE"
    return 1
  fi
}

# Signs a probe file with the release key of the configuration and verifies the
# signature; the key must sign without a question. The probe file is cycle_probe.
cycle_probe=""
cycle_probe_gpg() {
  GNUPGHOME="$cycle_sign_home" gpg --batch --yes --armor --detach-sign -u "$cycle_sign_id" --output "$cycle_probe.asc" "$cycle_probe" &&
    GNUPGHOME="$cycle_sign_home" gpg --batch --verify "$cycle_probe.asc" "$cycle_probe"
}

# Prints the certificate of the PKCS#12 file of the configuration in PEM form.
cycle_certificate_pem() {
  openssl pkcs12 -in "$cycle_sign_p12" -clcerts -nokeys -passin "file:$cycle_sign_pass_file"
}

# Tells whether the certificate on the standard input is valid now.
cycle_certificate_valid() {
  openssl x509 -noout -checkend 0
}

# Checks the signatures of the release: the key of checksums.txt.asc signs a probe file
# without a question, the PKCS#12 file and its password file are readable and the
# certificate has not expired. A problem is added with cycle_problem.
cycle_check_signing() {
  local text certificate
  if ! cycle_read_signing_config; then
    cycle_problem "signing: $cycle_config_error"
    return 0
  fi
  if [ -n "$cycle_sign_home" ]; then
    cycle_probe="$(mktemp "${TMPDIR:-/tmp}/nurt-probe.XXXXXX")"
    printf 'probe\n' >"$cycle_probe"
    if ! text="$(cycle_probe_gpg 2>&1)"; then
      cycle_problem "signing: gpg cannot sign a probe file with the key $cycle_sign_id in $cycle_sign_home: $text"
    fi
    cycle_rm "$cycle_probe" "$cycle_probe.asc"
  fi
  if [ -n "$cycle_sign_p12" ]; then
    if [ ! -r "$cycle_sign_p12" ] || [ ! -r "$cycle_sign_pass_file" ]; then
      cycle_problem "signing: $cycle_sign_p12 or $cycle_sign_pass_file is not readable"
    elif ! certificate="$(cycle_certificate_pem 2>&1)"; then
      cycle_problem "signing: openssl cannot read the certificate of $cycle_sign_p12 with its password file"
    elif ! printf '%s\n' "$certificate" | cycle_certificate_valid >/dev/null 2>&1; then
      cycle_problem "signing: the certificate of $cycle_sign_p12 has expired"
    fi
  fi
}

# Checks that the components that follow the version of Nurt agree and that the components
# with a numbering of their own have the version of the table of CONTRIBUTING.md
# (bump_version.py --components).
cycle_versions_text() {
  python3 -I "$root/tools/release/bump_version.py" --components --root "$root" 2>&1
}

cycle_check_versions() {
  local text
  if ! text="$(cycle_versions_text)"; then
    cycle_problem "versions: $text"
  fi
}

# The directory of the recorded measures: files NAME-<version>.json of shell-replacement and of
# bench/sessions/session_bench.py (see tools/release/measures_gate.py).
cycle_measures_directory() {
  printf '%s\n' "$root/bench/measures"
}

# Prints the result of the gate of the measures between the version of the work tree and the
# version of the release (the variable cycle_version).
cycle_measures_text() {
  python3 -I "$root/tools/release/measures_gate.py" --directory "$root/bench/measures" --previous "$cycle_previous" --current "$cycle_version" 2>&1
}

cycle_previous=""

# Checks that no measure of the shell replacement and of the long sessions is worse than in the
# previous release. When the directory holds no report of the version of the release, the
# measures were not run for it and the check says so without a problem. Argument: the version.
cycle_check_measures() {
  local text
  cycle_version="$1"
  cycle_previous="$(cycle_workspace_version)"
  if ! ls "$root"/bench/measures/*-"$cycle_version".json >/dev/null 2>&1; then
    printf '%s: no measures are recorded for %s; the benchmark was not run for this release\n' "${cycle_name:-cycle}" "$cycle_version" >&2
    return 0
  fi
  if ! text="$(cycle_measures_text)"; then
    cycle_problem "measures: a measure is worse than in $cycle_previous: $text"
  fi
}

# Prints the version of the workspace from Cargo.toml.
cycle_workspace_version() {
  sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -n 1
}

# Runs the checks of the release before the first build and prints the problems
# together. A check of the signatures (cycle_check_signing) and a check of the versions of
# the components (cycle_check_versions) run when the library defines them. Argument: the
# version. Returns 1 when there is a problem.
cycle_preflight() {
  local version="$1" entry
  cycle_problems=()
  cycle_check_toolchain "$version"
  cycle_check_changelog "$version"
  cycle_check_disk
  if declare -F cycle_check_signing >/dev/null; then cycle_check_signing; fi
  if declare -F cycle_check_versions >/dev/null; then cycle_check_versions "$version"; fi
  if declare -F cycle_check_measures >/dev/null; then cycle_check_measures "$version"; fi
  if [ "${#cycle_problems[@]}" -gt 0 ]; then
    printf '%s: the preflight found %s problem(s):\n' "${cycle_name:-cycle}" "${#cycle_problems[@]}" >&2
    for entry in "${cycle_problems[@]}"; do
      printf '  - %s\n' "$entry" >&2
    done
    return 1
  fi
  printf '%s: the preflight passed\n' "${cycle_name:-cycle}" >&2
}

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
