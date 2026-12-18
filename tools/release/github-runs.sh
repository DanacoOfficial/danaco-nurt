#!/usr/bin/env bash
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tools/release/github-runs.sh
# Responsibility:   Functions of the release tools that start or follow the runs of GitHub Actions, run the release check of a release branch and read the commit status nurt/release-check.
# Dependencies:     gh, git
# Author:           Danaco Official
# Version:          0.1.13, 2026-12-14
# License:          see the LICENSE file or https://www.danaco-group.pl

set -euo pipefail

#
# Runs of GitHub Actions for the release tools.
#
# The file is sourced by tools/release/full-check.sh and tools/release/release.sh.
# The release check and the build of the macOS archives run on GitHub runners;
# these functions only start or follow a run and read its result.
#
# The release check (.github/workflows/release-check.yml) starts by itself when the
# pull request release-X.Y.Z -> main is opened or its branch changes, and on
# request (workflow_dispatch) once the workflow is on main. Its job Gate posts the
# commit status nurt/release-check of the head of the release branch.
#

# The commit status that the workflow release-check.yml posts on the commit it checks.
github_check_context=nurt/release-check

# The workflow of the release check.
github_check_workflow=release-check.yml

# The identifier of the run that the last call of github_dispatch or
# github_release_check followed; tools/release/release.sh reads it.
github_run_id=""

# The number of polls of 6 seconds for a run to appear, and the seconds between the
# polls of a run that is not complete; the environment can change both.
github_appear_polls=${NURT_GITHUB_APPEAR_POLLS:-20}
github_poll_seconds=${NURT_GITHUB_POLL_SECONDS:-30}

# Prints a line of progress to the standard error. Arguments: the words of the message.
github_runs_log() { printf '[github] %s\n' "$*" >&2; }

# Prints the repository of the work tree in the form owner/name.
github_repository() {
  gh repo view --json nameWithOwner --jq .nameWithOwner
}

# Prints the state of the commit status nurt/release-check of a commit: success,
# failure, error, pending, or missing when the commit has no such status.
# Argument: commit.
github_status_state() {
  local filter
  printf -v filter '[.statuses[] | select(.context == "%s")] | first | .state // "missing"' "$github_check_context"
  gh api "repos/$(github_repository)/commits/$1/status" --jq "$filter"
}

# Prints the identifier of the newest run of a workflow for a commit and an event,
# nothing when there is none. Arguments: workflow file, commit, event.
github_latest_run() {
  local filter
  printf -v filter '[.[] | select(.headSha == "%s")] | first | .databaseId // empty' "$2"
  gh run list --workflow "$1" --event "$3" --limit 30 --json databaseId,headSha --jq "$filter"
}

# Waits until a run is complete and prints its conclusion line. Sets
# github_run_id. Argument: run identifier. Returns 0 when the run succeeded.
github_follow() {
  local run_id="$1" status="" conclusion url
  # shellcheck disable=SC2034
  github_run_id="$run_id"
  url="$(gh run view "$run_id" --json url --jq .url)"
  github_runs_log "run $run_id: $url"
  while [ "$status" != completed ]; do
    gh run watch "$run_id" --interval "$github_poll_seconds" >/dev/null 2>&1 || true
    status="$(gh run view "$run_id" --json status --jq .status)"
    [ "$status" = completed ] || sleep "$github_poll_seconds"
  done
  conclusion="$(gh run view "$run_id" --json conclusion --jq .conclusion)"
  github_runs_log "run $run_id: $conclusion"
  [ "$conclusion" = success ]
}

# Starts a workflow on request and sets github_run_id to the run that this call
# started, without waiting for its end: its identifier is above the newest
# identifier before the start and its commit is the given commit, so the run of an
# earlier attempt is never taken. Arguments: workflow file, reference (branch or
# tag), commit of the reference, then the options of gh workflow run (for example
# -f version=1.2.3). Returns 0 when the run started.
github_start() {
  local workflow="$1" ref="$2" sha="$3" before filter run_id=""
  shift 3
  before="$(gh run list --workflow "$workflow" --event workflow_dispatch --limit 1 --json databaseId --jq '.[0].databaseId // 0')"
  if ! [[ "$before" =~ ^[0-9]+$ ]]; then
    github_runs_log "the newest run of the workflow $workflow cannot be read"
    return 1
  fi
  gh workflow run "$workflow" --ref "$ref" "$@" >/dev/null
  printf -v filter '[.[] | select(.databaseId > %s and .headSha == "%s")] | first | .databaseId // empty' "$before" "$sha"
  for _ in $(seq "$github_appear_polls"); do
    sleep 6
    run_id="$(gh run list --workflow "$workflow" --event workflow_dispatch --limit 20 --json databaseId,headSha --jq "$filter")"
    [ -z "$run_id" ] || break
  done
  if [ -z "$run_id" ]; then
    github_runs_log "the workflow $workflow did not start on $ref"
    return 1
  fi
  # shellcheck disable=SC2034
  github_run_id="$run_id"
  github_runs_log "run $run_id of $workflow started on $ref"
}

# Starts a workflow on request (github_start) and waits for the end of its run.
# Arguments: as github_start. Returns 0 when the run succeeded.
github_dispatch() {
  github_start "$@" || return 1
  github_follow "$github_run_id"
}

# Prints the number of the open pull request of a release branch into main,
# nothing when there is none. Argument: branch.
github_release_pull_request() {
  gh pr list --head "$1" --base main --state open --json number --jq '.[0].number // empty'
}

# Runs the release check of the head of a release branch and waits for it. When the
# pull request of the branch into main is open, the check of that pull request is
# followed: the run in progress is waited for, a failed run is run again and a
# passed run is taken as it is. Without the pull request the workflow is started
# on request. Arguments: branch, commit of its head on GitHub. Returns 0 when the
# commit has the status nurt/release-check with the state success.
github_release_check() {
  local branch="$1" sha="$2" pull_request run_id="" status conclusion state
  state="$(github_status_state "$sha")"
  if [ "$state" = success ]; then
    github_runs_log "$sha has the status $github_check_context success already"
    return 0
  fi
  pull_request="$(github_release_pull_request "$branch")"
  if [ -z "$pull_request" ]; then
    github_dispatch "$github_check_workflow" "$branch" "$sha" || true
  else
    for _ in $(seq "$github_appear_polls"); do
      run_id="$(github_latest_run "$github_check_workflow" "$sha" pull_request)"
      [ -z "$run_id" ] || break
      sleep 6
    done
    if [ -z "$run_id" ]; then
      github_runs_log "the release check of the pull request #$pull_request did not start for $sha"
      return 1
    fi
    status="$(gh run view "$run_id" --json status --jq .status)"
    conclusion="$(gh run view "$run_id" --json conclusion --jq .conclusion)"
    if [ "$status" = completed ] && [ "$conclusion" != success ]; then
      github_runs_log "run $run_id ended with $conclusion; it runs again"
      gh run rerun "$run_id" >/dev/null
      sleep 10
    fi
    github_follow "$run_id" || true
  fi
  state="$(github_status_state "$sha")"
  [ "$state" = success ]
}

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
