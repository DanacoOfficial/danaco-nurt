#!/usr/bin/env bash
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tools/release/release.sh
# Responsibility:   The command of the release: preflight, version, pull request into main, release check, build, signing, tag, GitHub Release, merge into main and the steps after the publication; the Linux and Windows archives are built on the machine of the release, the release check and the macOS archives on GitHub Actions.
# Dependencies:     tools/release/cycle-lib.sh, tools/release/github-runs.sh, tools/release/build-release.sh, tools/release/after-publish.sh, .github/workflows/release-prepare.yml, .github/workflows/release-check.yml, .github/workflows/release.yml, git, gh, gpg, sha256sum
# Author:           Danaco Official
# Version:          0.1.13, 2026-12-18
# License:          see the LICENSE file or https://www.danaco-group.pl

set -euo pipefail

#
# Release command.
#
# One command takes the release branch from the end of the work with the code to the
# published release, without a question. The release check and the build of the two
# macOS targets run on GitHub Actions; the Linux and Windows archives are built and
# signed on the machine that runs the command (tools/release/build-release.sh
# --release), which also signs checksums.txt of every archive and uploads the release.
# The order:
#
#   1. preflight        gh, the changelog, the branch on GitHub, the workflows, the
#                       secret of winget in the environment release and the toolchain
#                       and the keys of the local build (build-release.sh --preflight),
#                       every problem in one message
#   2. version          when the version changes: the workflow release-prepare.yml raises
#                       it and regenerates the patterns, the command commits its patch
#                       (signed) and merges it into the release branch by a pull request
#   3. readiness        no pull request into the release branch is open and the work of
#                       the release is complete (tools/release/release_ready.py: versions,
#                       changelog, website); otherwise the command stops here
#   4. pull request     the pull request release-<version> -> main is opened; it starts
#                       no check
#   5. release check    the command starts the workflow release-check.yml once on the
#                       head of the branch, which posts the commit status
#                       nurt/release-check; after a fix the command is run again
#   6. publish          only with --publish: the signed tag v<version> is pushed; the
#                       workflow release.yml builds the macOS archives on GitHub while
#                       build-release.sh builds and signs the Linux and Windows archives
#                       here; the macOS archives are downloaded and added, checksums.txt
#                       of every archive is written and signed with the release key of
#                       the signing configuration, the draft GitHub Release is uploaded
#                       and published (which starts the workflows that publish the
#                       packages), the pull request is merged into main and the sums of
#                       the published files are verified
#   7. after            only with --publish: tools/release/after-publish.sh checks the
#                       published files and their signatures, follows winget, sets the
#                       repository on GitHub, announces the release, builds the website,
#                       runs the program of the host (deployment of the website, search
#                       engines, installation on the machines of the maintainer), opens
#                       the next release branch and checks the order of the repository;
#                       a failed step there leaves the publication in place and is
#                       repeated with tools/release/after-publish.sh <version>
#
# Without --publish the command stops after the step 5 and publishes nothing. A failed
# check leaves everything in place: fix the fault by a pull request into the release
# branch and run the command again, which starts the check of the new head; a change
# of the branch and the pull request of the release start no check.
#
# Usage:
#
#   tools/release/release.sh <version> [--publish]
#
#   --publish  tag, build, publish and merge (an effect outside the repository)
#
# The command runs on the branch release-<version> with a clean work tree whose head is
# the head of the branch on GitHub. The version is MAJOR.MINOR.PATCH. The summary shows
# the time of every step.
#
# Exit code: 0 the release is ready (or published with --publish), 1 a step failed, 2 usage.

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cycle_name=release
# shellcheck source=tools/release/cycle-lib.sh
. "$root/tools/release/cycle-lib.sh"
# shellcheck source=tools/release/github-runs.sh
. "$root/tools/release/github-runs.sh"

# The secret of the environment release that the workflow packaging-winget.yml needs;
# the keys of the signatures are those of the signing configuration of the machine.
release_secrets=(WINGET_PUBLISH_TOKEN)

# The number of macOS archives that the workflow release.yml gives: the program and
# the library of aarch64-apple-darwin and x86_64-apple-darwin.
release_macos_archives=4

# The programs that the steps after the publication need on the machine of the release.
release_after_programs=(jq osslsigncode unzip sha256sum gpg)

# The workflows that the release starts.
release_workflows=(release-check.yml release.yml)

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
  local version="$1" heading
  heading="$(printf '## [%s]' "$version")"
  awk -v heading="$heading" 'index($0, heading) == 1 { found = 1; next } found && /^## \[/ { exit } found { print }' "$root/CHANGELOG.md"
}

# Ends with an error when the section of the version in CHANGELOG.md is not dated
# with the day of the publication (UTC): the date is part of the tree of the tag,
# so it is set by a pull request into the release branch before --publish.
# Argument: version.
release_check_changelog_date() {
  local version="$1" dated today
  dated="$(sed -n "s/^## \[${version//./\\.}\] - \([0-9-]*\)\$/\1/p" "$root/CHANGELOG.md" | head -n 1)"
  today="$(date -u +%Y-%m-%d)"
  [ "$dated" = "$today" ] \
    || release_die "the section [$version] of CHANGELOG.md is dated '${dated:-none}', not $today; set the date of the publication by a pull request into release-$version"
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

# Prints the head of a branch on GitHub. Argument: branch.
release_remote_head() {
  git -C "$root" fetch --quiet origin "refs/heads/$1"
  git -C "$root" rev-parse FETCH_HEAD
}

# Prints the state of the status nurt/release-check of the head of the work tree.
release_status_state() {
  github_status_state "$(release_head)"
}

# Stops unless the head of the release branch has the status nurt/release-check with the
# state success: the tag, the build and the merge of the release rely on that result and
# run no check again.
release_require_status() {
  local state sha
  sha="$(release_head)"
  state="$(release_status_state)"
  [ "$state" = success ] || release_die "the commit $sha has the status nurt/release-check $state, not success"
}

# Reads the version of the workspace from Cargo.toml.
release_current_version() {
  cycle_workspace_version
}

# Prints the state of a workflow on GitHub: active, disabled_manually and the other states
# of GitHub, or missing when GitHub does not know the file. GitHub knows a workflow once it
# is on the default branch; the release check of the first release that adds it starts from
# the pull request into main, so a missing release-check.yml is no problem. Arguments:
# repository, workflow file.
release_workflow_state() {
  local repository="$1" workflow="$2" state
  state="$(gh api "repos/$repository/actions/workflows/$workflow" --jq .state 2>/dev/null)" || state=""
  if [ -n "$state" ]; then
    printf '%s\n' "$state"
  else
    printf 'missing\n'
  fi
}

# Checks the toolchain, the tools and the keys of the local build of the Linux and
# Windows archives without building anything. Argument: version.
release_build_preflight() {
  "$root/tools/release/build-release.sh" "$1" "${TMPDIR:-/tmp}/nurt-release-preflight-$$" --release --preflight
}

# Step 1: the checks before anything changes, every problem in one message. Argument:
# version.
release_preflight() {
  local version="$1" branch repository name state names problem remote head
  cycle_problems=()
  branch="release-$version"
  command -v gh >/dev/null 2>&1 || cycle_problem "the program gh is not installed"
  if ! gh auth status >/dev/null 2>&1; then
    cycle_problem "gh is not logged in to GitHub (gh auth login)"
  fi
  for name in "${release_after_programs[@]}"; do
    command -v "$name" >/dev/null 2>&1 || cycle_problem "the program $name of the steps after the publication is not installed"
  done
  cycle_check_changelog "$version"
  if [ "${#cycle_problems[@]}" -eq 0 ]; then
    remote="$(release_remote_head "$branch")"
    head="$(release_head)"
    if [ "$remote" != "$head" ]; then
      cycle_problem "the head of $branch differs from the head of the branch on GitHub; merge the work by pull requests and pull it"
    fi
    # A hotfix reaches main without a release; the release that does not contain it would
    # leave the tree of main different from the tree of the tag.
    if ! git -C "$root" merge-base --is-ancestor "$(release_remote_head main)" "$head"; then
      cycle_problem "$branch does not contain main (a hotfix); merge the pull request main -> $branch of the workflow Main into release and pull it"
    fi
    repository="$(github_repository)"
    for name in "${release_workflows[@]}"; do
      state="$(release_workflow_state "$repository" "$name")"
      case "$name:$state" in
        *:active) ;;
        release-check.yml:missing) ;;
        *) cycle_problem "the workflow $name is $state on GitHub (gh workflow enable $name)" ;;
      esac
    done
    names="$(gh api "repos/$repository/environments/release/secrets" --jq '.secrets[].name' 2>/dev/null || true)"
    for name in "${release_secrets[@]}"; do
      grep -qx "$name" <<<"$names" || cycle_problem "the environment release has no secret $name"
    done
    if ! problem="$(release_build_preflight "$version" 2>&1)"; then
      cycle_problem "the local build cannot start: $(printf '%s' "$problem" | grep -F '[build-release]' | tr '\n' ' ')"
    fi
  fi
  if [ "${#cycle_problems[@]}" -gt 0 ]; then
    for problem in "${cycle_problems[@]}"; do
      release_log "problem: $problem"
    done
    release_die "the preflight found ${#cycle_problems[@]} problem(s)"
  fi
}

# Step 2: raises the version on GitHub (the workflow release-prepare.yml), commits the
# patch that it gives with the signature of the account and merges it into the release
# branch by a pull request. Arguments: old version, new version, work directory.
release_prepare_version() {
  local old="$1" new="$2" work="$3" branch topic sha
  if [ "$old" = "$new" ]; then
    release_log "the version is $new already; no change of version"
    return 0
  fi
  branch="release-$new"
  topic="build/release-$new-version"
  sha="$(release_head)"
  github_dispatch release-prepare.yml "$branch" "$sha" -f "version=$new" || release_die "the workflow release-prepare.yml failed"
  gh run download "$github_run_id" --name release-version-patch --dir "$work/version"
  git -C "$root" switch -q -c "$topic"
  git -C "$root" apply --index "$work/version/release-version.patch"
  git -C "$root" commit -q -F - <<EOF
chore(release): prepare release $new

Sets the version $new in the workspace, the lock files, the bindings, the Windows setup
wizard, the Version field of every file header and the examples of the documentation, opens
the section $new of the changelog from Unreleased and regenerates the patterns that record
the version. The workflow release-prepare.yml made the change on GitHub Actions.

Signed-off-by: Danaco Official (Danaco Holding Group Sp. z o.o.) <support@danaco-group.pl>
Co-Authored-By: Danaco Agent in Danaco Code CLI [danaco-agent-5-0] <support@danaco-group.pl>
EOF
  git -C "$root" push -q -u origin "$topic"
  gh pr create --base "$branch" --head "$topic" --title "chore(release): prepare release $new" \
    --body "Sets the version $new. Generated in Danaco Code CLI by Danaco Agent [danaco-agent-5-0]" >/dev/null
  gh pr merge "$topic" --merge --delete-branch >/dev/null
  git -C "$root" switch -q "$branch"
  git -C "$root" pull -q --ff-only origin "$branch"
  git -C "$root" branch -q -D "$topic" 2>/dev/null || true
}

# Step 3: stops unless the work of the release is complete: no pull request into the
# release branch is open, and tools/release/release_ready.py finds the version of every
# component, the section of the changelog and the website of the version. The pull
# request into main and the full check never start before. Argument: version.
release_ready() {
  local version="$1" open
  open="$(gh pr list --base "release-$version" --state open --json number --jq 'map("#\(.number)") | join(" ")')"
  [ -z "$open" ] || release_die "the pull requests $open into release-$version are open; merge or close them before the full check"
  python3 -I "$root/tools/release/release_ready.py" "$version" --root "$root" || release_die "the work of the release $version is not complete; finish the updates by a pull request into release-$version and run the command again"
}

# Step 4: opens the pull request of the release into main unless it is open; the
# release check is started by step 5, not by the pull request. Argument: version.
release_open_pull_request() {
  local version="$1" branch title body open
  branch="release-$version"
  open="$(github_release_pull_request "$branch")"
  if [ -n "$open" ]; then
    release_log "the pull request $branch -> main is open"
    return 0
  fi
  printf -v title 'chore(release): release %s' "$version"
  printf -v body 'Merges the release %s into main. The release command starts the workflow release-check.yml once on the head of the branch, and the workflow posts the commit status nurt/release-check.\n\nGenerated in Danaco Code CLI by Danaco Agent [danaco-agent-5-0]' "$version"
  gh pr create --base main --head "$branch" --title "$title" --body "$body" >/dev/null
}

# Step 5: the release check of the head of the release branch on GitHub Actions.
# Argument: version.
release_check() {
  local version="$1"
  github_release_check "release-$version" "$(release_head)" || release_die "the release check of release-$version failed; fix the fault by a pull request into the branch and run the command again"
}

# Pushes the signed tag v<version> on the head of the release branch, unless GitHub has it
# on that commit already. Argument: version.
release_tag() {
  local version="$1" tag remote sha
  tag="v$version"
  sha="$(release_head)"
  remote="$(git -C "$root" ls-remote origin "refs/tags/$tag^{}" | cut -f 1)"
  if [ -z "$remote" ]; then
    remote="$(git -C "$root" ls-remote origin "refs/tags/$tag" | cut -f 1)"
  fi
  if [ -n "$remote" ]; then
    [ "$remote" = "$sha" ] || release_die "the tag $tag on GitHub names $remote, not the head $sha"
    release_log "the tag $tag is on GitHub already"
    return 0
  fi
  git -C "$root" tag -s "$tag" -m "Danaco Nurt $version"
  git -C "$root" push -q origin "refs/tags/$tag"
}

# Verifies the published release: checksums.txt carries a valid signature of the key of
# packaging/release/danaco-nurt.asc and lists the sum that GitHub reports for every
# archive. Arguments: version, work directory.
release_verify_published() {
  local version="$1" work="$2" directory repository name digest listed
  directory="$work/published"
  mkdir -p "$directory" "$work/gnupg"
  chmod 700 "$work/gnupg"
  gh release download "v$version" --pattern checksums.txt --pattern checksums.txt.asc --dir "$directory"
  GNUPGHOME="$work/gnupg" gpg --batch --quiet --import "$root/packaging/release/danaco-nurt.asc"
  GNUPGHOME="$work/gnupg" gpg --batch --verify "$directory/checksums.txt.asc" "$directory/checksums.txt"
  gpgconf --homedir "$work/gnupg" --kill gpg-agent >/dev/null 2>&1 || true
  repository="$(github_repository)"
  while IFS=$'\t' read -r name digest; do
    case "$name" in checksums.txt | checksums.txt.asc) continue ;; esac
    listed="$(awk -v name="$name" '$2 == name { print $1 }' "$directory/checksums.txt")"
    [ -n "$listed" ] || release_die "$name of the release is not listed in checksums.txt"
    [ "sha256:$listed" = "$digest" ] || release_die "the sum of $name on GitHub ($digest) differs from checksums.txt"
  done < <(gh api "repos/$repository/releases/tags/v$version" --jq '.assets[] | [.name, (.digest // "none")] | @tsv')
}

# Builds and signs the Linux and Windows archives of the tree of the tag on this machine
# (build-release.sh --release: the signing configuration of the account). Arguments:
# version, output directory.
release_build_local() {
  "$root/tools/release/build-release.sh" "$1" "$2" --release --keep-output
}

# Copies the macOS archives that the run of release.yml gave into the output directory
# and writes checksums.txt of every archive of the directory again, sorted by name.
# Arguments: output directory, directory of the downloaded artifacts.
release_add_macos_archives() {
  local out="$1" from="$2" archive count=0
  while IFS= read -r archive; do
    cp -- "$archive" "$out/"
    count=$((count + 1))
  done < <(find "$from" -type f -name 'nurt-*.tar.gz')
  [ "$count" -eq "$release_macos_archives" ] \
    || release_die "the run of release.yml gave $count macOS archives, not $release_macos_archives"
  (
    cd "$out"
    find . -maxdepth 1 -type f -name 'nurt-*' -printf '%f\n' | LC_ALL=C sort | xargs -d '\n' sha256sum > checksums.txt
    sha256sum --check --strict --quiet checksums.txt
  )
}

# Signs checksums.txt with the release key of the signing configuration of the account
# (checksums.txt.asc) and verifies the signature with the public key of the repository.
# Argument: output directory.
release_sign_checksums() {
  local out="$1" public
  cycle_read_signing_config || release_die "$cycle_config_error"
  [ -n "$cycle_sign_home" ] || release_die "the signing configuration names no key for checksums.txt.asc (GNUPGHOME, SIGNING_KEY_ID)"
  rm -f "$out/checksums.txt.asc"
  GNUPGHOME="$cycle_sign_home" gpg --batch --yes --armor --detach-sign -u "$cycle_sign_id" \
    --output "$out/checksums.txt.asc" "$out/checksums.txt"
  public="$(mktemp -d "${TMPDIR:-/tmp}/nurt-release-public.XXXXXX")"
  GNUPGHOME="$public" gpg --batch --quiet --import "$root/packaging/release/danaco-nurt.asc"
  GNUPGHOME="$public" gpg --batch --verify "$out/checksums.txt.asc" "$out/checksums.txt"
  gpgconf --homedir "$public" --kill gpg-agent >/dev/null 2>&1 || true
  rm -rf "$public"
}

# Uploads every archive, checksums.txt and checksums.txt.asc as the draft GitHub Release
# v<version> with the notes of the section of the changelog; a release that exists gets
# the files again. Arguments: version, output directory, work directory.
release_upload_draft() {
  local version="$1" out="$2" notes="$3/notes.md"
  release_notes "$version" > "$notes"
  if gh release view "v$version" >/dev/null 2>&1; then
    gh release upload "v$version" --clobber "$out"/nurt-* "$out/checksums.txt" "$out/checksums.txt.asc"
    gh release edit "v$version" --notes-file "$notes" >/dev/null
  else
    gh release create "v$version" --draft --verify-tag --title "v$version" --notes-file "$notes" \
      "$out"/nurt-* "$out/checksums.txt" "$out/checksums.txt.asc" >/dev/null
  fi
}

# Step 5: publishes the release. Arguments: version, work directory. The head of the
# release branch must have the status nurt/release-check with the state success before the
# tag is made: the build and the merge rely on that result. The macOS archives are built
# on GitHub while the Linux and Windows archives are built here.
release_publish() {
  local version="$1" work="$2" branch sha macos_run
  branch="release-$version"
  release_require_status
  sha="$(release_head)"
  release_log "tag v$version"
  release_tag "$version"
  release_log "the build of the macOS archives on GitHub Actions"
  github_start release.yml "v$version" "$sha" -f "version=$version" || release_die "the workflow release.yml did not start"
  macos_run="$github_run_id"
  release_log "the build of the Linux and Windows archives on this machine"
  release_build_local "$version" "$work/out" || release_die "the build of the Linux and Windows archives failed"
  release_log "the macOS archives of the run $macos_run"
  github_follow "$macos_run" || release_die "the workflow release.yml failed"
  gh run download "$macos_run" --pattern 'macos-archive-*' --dir "$work/macos"
  release_add_macos_archives "$work/out" "$work/macos"
  release_log "sign checksums.txt"
  release_sign_checksums "$work/out"
  release_log "the draft GitHub Release v$version"
  release_upload_draft "$version" "$work/out" "$work"
  release_log "the GitHub Release v$version"
  gh release edit "v$version" --draft=false --latest --title "Danaco Nurt $version" >/dev/null
  release_log "the merge of $branch into main"
  gh pr merge "$branch" --merge >/dev/null
  release_log "verify the published files"
  release_verify_published "$version" "$work"
}

# Step 6: the steps after the publication (tools/release/after-publish.sh). Arguments:
# version, work directory.
release_after() {
  "$root/tools/release/after-publish.sh" "$1" --work "$2/after" \
    || release_die "a step after the publication failed; the release is published; repeat with tools/release/after-publish.sh $1"
}

# The steps that ran: seconds and name, in order.
release_steps=()

# Prints the summary of the run: the time of every step.
release_summary() {
  local entry
  printf '\n[release] summary of the release %s, exit code %s\n' "${release_version:-?}" "$cycle_exit_code" >&2
  for entry in "${release_steps[@]}"; do
    printf '[release]   %5ss  %s\n' "${entry%%|*}" "${entry#*|}" >&2
  done
  printf '[release] %ss in total\n' "$SECONDS" >&2
}

# Runs one step by name and records its time. Arguments: name, function and its arguments.
release_step() {
  local name="$1" started="$SECONDS"
  shift
  release_log "$name"
  "$@"
  release_steps+=("$((SECONDS - started))|$name")
}

# Runs the release of the version named by the arguments: preflight, version, pull
# request, release check and, with --publish, the publication. Arguments: version [--publish].
release_main() {
  local publish=0 version="" old work branch changes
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
  old="$(release_current_version)"

  if [ "$publish" -eq 1 ]; then
    release_check_changelog_date "$version"
  fi
  release_step "preflight" release_preflight "$version"
  release_step "version $old -> $version" release_prepare_version "$old" "$version" "$work"
  release_step "readiness of the release" release_ready "$version"
  release_step "pull request into main" release_open_pull_request "$version"
  release_step "release check on GitHub" release_check "$version"
  if [ "$publish" -eq 1 ]; then
    release_step "publish" release_publish "$version" "$work"
    release_step "after the publication" release_after "$version" "$work"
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
