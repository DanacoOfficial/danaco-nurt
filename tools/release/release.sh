#!/usr/bin/env bash
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tools/release/release.sh
# Responsibility:   The command of the release: preflight, version, check, build, signing, tag, GitHub Release and merge into main, in one run.
# Dependencies:     tools/release/cycle-lib.sh, tools/release/bump_version.py, tools/release/full-check.sh, tools/release/build-release.sh, git, gh, gpg
# Author:           Danaco Official
# Version:          0.1.9, 2026-12-10
# License:          see the LICENSE file or https://www.danaco-group.pl

set -euo pipefail

#
# Release command.
#
# One command takes the release branch from the end of the work with the code to the
# published release, without a question. The goal is 30 minutes (the budget of
# the whole release in tools/release/cycle-lib.sh). The order:
#
#   1. preflight        the toolchain, the changelog, the disk, the signatures and the
#                       versions of the components, every problem in one message
#   2. version          bump_version.py raises the version in every place, the patterns
#                       that record the version are regenerated, one signed commit
#   3. check and build  the full check (tools/release/full-check.sh) and the build of
#                       the six targets (build-release.sh --release --keep-output) run at
#                       the same time, once, from the warm build directory
#   4. publish          only with --publish: the signed tag v<version> and the release
#                       branch are pushed, the workflow of the macOS archives runs and its
#                       archives join checksums.txt, which is signed with the release key
#                       of the server, the GitHub Release is created with every file, the
#                       release branch is merged into main with a pull request, and the
#                       files of the release are downloaded and verified
#
# Without --publish the command stops after the step 3 and publishes nothing. The output
# directory with the artifacts exists for the run only and is removed at its end, also after
# an error or an interrupt. A failed check leaves the commit of the version in place: fix the
# fault, commit it and run the command again; the steps of the check that passed for the same
# tree are not run again (tools/release/cycle_result.py).
#
# Usage:
#
#   tools/release/release.sh <version> [--publish]
#
#   --publish  push, tag, publish and merge (an effect outside the repository)
#
# The command runs on the branch release-<version> with a clean work tree. The version is
# MAJOR.MINOR.PATCH. The summary shows the time of every step against the budget.
#
# Exit code: 0 the release is ready (or published with --publish), 1 a step failed, 2 usage.

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cycle_name=release
# shellcheck source=tools/release/cycle-lib.sh
. "$root/tools/release/cycle-lib.sh"

# Prints the usage of the command (the header of this file) and ends with exit code 2.
release_usage() {
  sed -n '/^# Usage:/,/^# Exit code/p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//' >&2
  exit 2
}

# Prints a line of progress to the standard error. Arguments: the words of the message.
release_log() { printf '[release] %s\n' "$*" >&2; }
# Prints an error to the standard error and ends with exit code 1. Arguments: the words of the message.
release_die() { printf '[release] error: %s\n' "$*" >&2; exit 1; }

# Prints the section of a version from CHANGELOG.md without its heading, for the notes of
# the GitHub Release. Argument: version.
release_notes() {
  local version="$1"
  awk -v heading="## [$version]" 'index($0, heading) == 1 { found = 1; next } found && /^## \[/ { exit } found { print }' "$root/CHANGELOG.md"
}

# Adds the macOS archives of a directory to checksums.txt of the output directory: the lines
# of the archives are replaced or added, the file is sorted and verified. Arguments: output
# directory, directory of the macOS archives.
release_merge_checksums() {
  local output="$1" macos="$2" archive name
  for archive in "$macos"/nurt-*.tar.gz; do
    name="${archive##*/}"
    cp -- "$archive" "$output/$name"
    grep -v -F " $name" "$output/checksums.txt" >"$output/checksums.new" || true
    mv "$output/checksums.new" "$output/checksums.txt"
  done
  (
    cd "$output"
    for archive in "$macos"/nurt-*.tar.gz; do
      sha256sum -- "${archive##*/}" >>checksums.txt
    done
    sort -k 2 checksums.txt -o checksums.txt
    sha256sum --check --strict checksums.txt >/dev/null
  )
}

# Signs checksums.txt of the output directory with the release key of the signing
# configuration of the account and verifies the signature. Argument: output directory.
release_sign_checksums() {
  local output="$1"
  cycle_read_signing_config || release_die "$cycle_config_error"
  [ -n "$cycle_sign_home" ] || release_die "$cycle_signing_config names no GNUPGHOME and SIGNING_KEY_ID"
  rm -f -- "$output/checksums.txt.asc"
  GNUPGHOME="$cycle_sign_home" gpg --batch --yes --armor --detach-sign -u "$cycle_sign_id" --output "$output/checksums.txt.asc" "$output/checksums.txt"
  GNUPGHOME="$cycle_sign_home" gpg --batch --verify "$output/checksums.txt.asc" "$output/checksums.txt"
}

# Prints the name of the current branch.
release_branch() {
  git -C "$root" rev-parse --abbrev-ref HEAD
}

# Prints the changes of the work tree, nothing when it is clean.
release_changes() {
  git -C "$root" status --porcelain
}

# Prints the commit that the work tree is on.
release_head() {
  git -C "$root" rev-parse HEAD
}

# The commit whose status release_status_state reads.
release_status_sha=""

# Prints the state of the status danaco/git-test of the commit release_status_sha: success,
# failure, error, pending, or missing when the commit has no such status.
release_status_state() {
  local repository
  repository="$(gh repo view --json nameWithOwner --jq .nameWithOwner)"
  gh api "repos/$repository/commits/$release_status_sha/status" \
    --jq '[.statuses[] | select(.context == "danaco/git-test")] | first | .state // "missing"'
}

# Stops unless the head of the release branch has the status danaco/git-test with the state
# success: the merge of the release and the release itself rely on that result and run no
# check again.
release_require_status() {
  local state
  release_status_sha="$(release_head)"
  state="$(release_status_state)"
  [ "$state" = success ] || release_die "the commit $release_status_sha has the status danaco/git-test $state, not success"
}

# Reads the version of the workspace from Cargo.toml.
release_current_version() {
  sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -n 1
}

# Regenerates the patterns that record the version: the same commands as the step patterns of
# tests/run-all.sh, without the comparison that fails on a change.
release_regenerate_patterns() {
  NURT_BLESS=1 cargo test --locked -p nurt-contracts
  NURT_REGENERATE_GOLDEN=1 cargo test --locked -p nurt-bind --test bind_golden
  NURT_REGENERATE_CORPUS=1 cargo test --locked -p nurt-correct
  NURT_BLESS=1 cargo test --locked -p nurt-syntax --test hash_golden
  NURT_BLESS=1 cargo test --locked -p nurt-tooldef
}

# Step 2: raises the version, regenerates the patterns and commits (signed by the git
# configuration of the account). Arguments: old version, new version.
release_prepare_version() {
  local old="$1" new="$2"
  if [ "$old" = "$new" ]; then
    release_log "the version is $new already; no change of version"
    return 0
  fi
  python3 -I "$root/tools/release/bump_version.py" "$old" "$new" >/dev/null
  release_regenerate_patterns
  git -C "$root" add -A
  git -C "$root" commit -q -F - <<EOF
chore(release): prepare release $new

Sets the version $new in the workspace, the lock files, the bindings, the Windows setup
wizard, the Version field of every file header and the examples of the documentation, opens
the section $new of the changelog from Unreleased and regenerates the patterns that record
the version.

Signed-off-by: Danaco Official (Danaco Holding Group Sp. z o.o.) <support@danaco-group.pl>
Co-Authored-By: Danaco Agent in Danaco Code CLI [danaco-agent-5-0] <support@danaco-group.pl>
EOF
}

# The arguments of the full check: --post-status when the check posts its result as the status
# danaco/git-test of the commit.
release_check_arguments=()

# Runs the full check and the build at the same time and waits for both. Arguments: version,
# output directory, directory of the logs. The check gets the arguments of release_check_arguments.
release_check_and_build() {
  local version="$1" output="$2" logs="$3" check_status=0 build_status=0
  bash "$root/tools/release/full-check.sh" "${release_check_arguments[@]}" >"$logs/check.log" 2>&1 &
  local check_pid=$!
  bash "$root/tools/release/build-release.sh" "$version" "$output" --release --keep-output >"$logs/build.log" 2>&1 &
  local build_pid=$!
  wait "$check_pid" || check_status=$?
  wait "$build_pid" || build_status=$?
  if [ "$check_status" -ne 0 ]; then
    release_log "the full check failed (exit code $check_status); the end of its log:"
    tail -n 25 "$logs/check.log" >&2
  fi
  if [ "$build_status" -ne 0 ]; then
    release_log "the build failed (exit code $build_status); the end of its log:"
    tail -n 25 "$logs/build.log" >&2
  fi
  [ "$check_status" -eq 0 ] && [ "$build_status" -eq 0 ] || release_die "the check or the build failed"
  tail -n 5 "$logs/check.log" >&2
  tail -n 12 "$logs/build.log" >&2
}

# Waits for the workflow of the macOS archives of the tag and downloads its artifacts.
# Arguments: version, directory of the archives. The run that is taken is the one that this call
# started: its identifier is above the newest identifier before the start and its commit is the
# commit of the tag, so the run of an earlier attempt is never taken.
release_macos_archives() {
  local version="$1" macos="$2" run_id="" before sha filter
  sha="$(git -C "$root" rev-parse "v$version^{commit}")"
  before="$(gh run list --workflow release.yml --event workflow_dispatch --limit 1 --json databaseId --jq '.[0].databaseId // 0')"
  [[ "$before" =~ ^[0-9]+$ ]] || release_die "the newest run of the workflow release.yml cannot be read"
  gh workflow run release.yml -f "version=$version" --ref "v$version"
  printf -v filter '[.[] | select(.databaseId > %s and .headSha == "%s")] | first | .databaseId // empty' "$before" "$sha"
  for _ in 1 2 3 4 5 6 7 8 9 10; do
    sleep 6
    run_id="$(gh run list --workflow release.yml --event workflow_dispatch --limit 20 --json databaseId,headSha --jq "$filter")"
    [ -n "$run_id" ] && break
  done
  [ -n "$run_id" ] || release_die "the workflow of the macOS archives did not start"
  gh run watch "$run_id" --exit-status >/dev/null
  mkdir -p "$macos"
  gh run download "$run_id" --dir "$macos.artifacts"
  find "$macos.artifacts" -name 'nurt-*.tar.gz' -exec mv -t "$macos" {} +
}

# Downloads the files of the published release and verifies the sums and the signature.
# Arguments: version, directory.
release_verify_published() {
  local version="$1" directory="$2"
  mkdir -p "$directory"
  gh release download "v$version" --dir "$directory"
  (cd "$directory" && sha256sum --check --strict checksums.txt >/dev/null)
  gpg --batch --verify "$directory/checksums.txt.asc" "$directory/checksums.txt"
}

# Sends the release branch: the status danaco/git-test that the full check posts belongs to a
# commit that the server must know. Argument: version.
release_push_branch() {
  git -C "$root" push origin "release-$1"
}

# Step 4: publishes the release. Arguments: version, output directory, work directory. The head
# of the release branch must have the status danaco/git-test with the state success before the
# tag is made: the merge and the release rely on that result.
release_publish() {
  local version="$1" output="$2" work="$3" branch notes title body
  branch="release-$version"
  release_log "the status danaco/git-test of the head of $branch"
  release_require_status
  release_log "tag v$version and push"
  git -C "$root" tag -s "v$version" -m "Danaco Nurt $version"
  git -C "$root" push origin "refs/tags/v$version"
  release_log "the archives of macOS"
  release_macos_archives "$version" "$work/macos"
  release_merge_checksums "$output" "$work/macos"
  release_sign_checksums "$output"
  notes="$work/notes.md"
  release_notes "$version" >"$notes"
  release_log "the GitHub Release v$version"
  gh release create "v$version" --title "Danaco Nurt $version" --notes-file "$notes" "$output"/nurt-* "$output/checksums.txt" "$output/checksums.txt.asc"
  release_log "the merge of $branch into main"
  printf -v title 'chore(release): release %s' "$version"
  printf -v body 'Merges the release %s into main.\n\nGenerated in Danaco Code CLI by Danaco Agent [danaco-agent-5-0]' "$version"
  gh pr create --base main --head "$branch" --title "$title" --body "$body" || true
  gh pr merge "$branch" --merge
  release_log "verify the published files"
  release_verify_published "$version" "$work/published"
}

# The steps that ran: seconds and name, in order.
release_steps=()

# Prints the summary of the run: the time of every step against the budget.
release_summary() {
  local entry
  printf '\n[release] summary of the release %s, exit code %s\n' "${release_version:-?}" "$cycle_exit_code" >&2
  for entry in "${release_steps[@]}"; do
    printf '[release]   %5ss  %s\n' "${entry%%|*}" "${entry#*|}" >&2
  done
  printf '[release] ' >&2
  cycle_budget_text "$SECONDS" "$cycle_budget_release" "release" >&2
  printf '\n' >&2
}

# Runs one step by name and records its time. Arguments: name, function and its arguments.
release_step() {
  local name="$1" started="$SECONDS"
  shift
  release_log "$name"
  "$@"
  release_steps+=("$((SECONDS - started))|$name")
}

# Runs the release of the version named by the arguments: preflight, version, check and build,
# and, with --publish, the publication. Arguments: version [--publish].
release_main() {
  local publish=0 version="" old output work logs branch changes
  while [ $# -gt 0 ]; do
    case "$1" in
      --publish) publish=1; shift ;;
      -h | --help) release_usage ;;
      -*) release_usage ;;
      *) [ -z "$version" ] || release_usage; version="$1"; shift ;;
    esac
  done
  [ -n "$version" ] || release_usage
  printf '%s' "$version" | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+$' || release_die "invalid version: $version"
  release_version="$version"
  cycle_summarize_at_exit release_summary
  branch="$(release_branch)"
  [ "$branch" = "release-$version" ] || release_die "the command runs on the branch release-$version"
  changes="$(release_changes)"
  [ -z "$changes" ] || release_die "the work tree has changes; commit or remove them"

  cycle_make_temp_dir nurt-release
  work="$cycle_temp_dir"
  output="$work/output"
  logs="$work/logs"
  mkdir -p "$logs"
  old="$(release_current_version)"

  release_step "preflight" cycle_preflight "$version"
  release_step "version $old -> $version" release_prepare_version "$old" "$version"
  if [ "$publish" -eq 1 ]; then
    release_step "push of the branch" release_push_branch "$version"
    release_check_arguments=(--post-status)
  fi
  release_step "full check and build of the six targets" release_check_and_build "$version" "$output" "$logs"
  if [ "$publish" -eq 1 ]; then
    release_step "publish" release_publish "$version" "$output" "$work"
  else
    release_log "ready; nothing is published without --publish"
  fi
}

release_version=""
if [ "${BASH_SOURCE[0]}" = "$0" ]; then
  release_main "$@"
fi

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
