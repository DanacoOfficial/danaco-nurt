#!/usr/bin/env bash
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tools/release/after-publish.sh
# Responsibility:   The steps after the publication of a release: the check of the published files and their signatures, winget, the repository on GitHub, the announcement, the website, the program of the host, the next release branch and the check of the order of the repository.
# Dependencies:     tools/release/cycle-lib.sh, tools/release/github-runs.sh, tools/ci/check-branches.sh, .github/workflows/website.yml, .github/repository.json, packaging/release, gh, git, gpg, jq, osslsigncode, unzip, sha256sum
# Author:           Danaco Official
# Version:          0.1.12, 2026-12-15
# License:          see the LICENSE file or https://www.danaco-group.pl

set -euo pipefail

#
# Steps after the publication of a release.
#
# tools/release/release.sh --publish runs this command once the release is published
# and merged into main; it can also be run alone for a published release to repeat
# the steps. Every step runs even when an earlier one failed, except the steps that
# need the result of an earlier one; the summary names every step with ok, failed or
# skipped. The steps, in order:
#
#   assets        downloads checksums.txt with its signature, the Windows setup wizards,
#                 the Windows archives and the Linux archives, checks the signature with
#                 packaging/release/danaco-nurt.asc and the sum of every file
#   authenticode  checks the Authenticode signature of every setup wizard and of nurt.exe
#                 in every Windows archive against packaging/release/danaco-root-ca.pem
#   winget        follows the run of packaging-winget.yml that the publication started
#   repository    sets the description, the homepage and the topics of the repository
#                 from .github/repository.json
#   announcement  opens the discussion "Danaco Nurt <version>" in Announcements, unless
#                 it is open already
#   website       builds and checks the website at the tag on GitHub Actions
#                 (website.yml) and downloads the build
#   host          runs the program of the host: the steps that need the machine of the
#                 release, such as the deployment of the website, the search engines and
#                 the installation on the machines of the maintainer; the program is named
#                 by DANACO_NURT_RELEASE_HOST or is $XDG_CONFIG_HOME/danaco-nurt/release-host,
#                 and the step is skipped without it
#   next branch   opens release-X.Y.(Z+1) from main when no release branch is open
#   order         checks the repository after the release and opens or updates the issue
#                 "Release <version>: checks after the publication" with the problems
#
# The program of the host gets the environment DANACO_NURT_RELEASE_VERSION (the
# version), DANACO_NURT_RELEASE_ASSETS (the checked files), DANACO_NURT_RELEASE_WEBSITE
# (the checked build of the website) and DANACO_NURT_RELEASE_ROOT (the repository).
#
# Usage:
#
#   tools/release/after-publish.sh <version> [--work DIRECTORY]
#
#   --work  the directory of the files (default: a temporary directory removed at the end)
#
# Exit code: 0 every step passed or was skipped, 1 a step failed, 2 usage.

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cycle_name=after-publish
# shellcheck source=tools/release/cycle-lib.sh
. "$root/tools/release/cycle-lib.sh"
# shellcheck source=tools/release/github-runs.sh
. "$root/tools/release/github-runs.sh"

# The site of the release, the category of the announcement and the label of the issue.
after_site=https://nurt.danaco-group.pl/
after_category=announcements
after_label=release

after_version=""
after_work=""
after_repository=""
after_results=()
after_failed=0

after_usage() {
  sed -n '/^# Usage:/,/^# Exit code/p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//' >&2
  exit 2
}

after_log() { printf '[after-publish] %s\n' "$*" >&2; }

# Runs one step in a subshell and records its result; a failed step does not stop the
# others. The subshell is not run as the condition of a command, so that errexit
# stays in force in it and the first failed command ends the step. Arguments: name,
# function and its arguments.
after_step() {
  local name="$1" started="$SECONDS" result=ok status
  shift
  after_log "$name"
  set +e
  (
    set -e
    "$@"
  )
  status=$?
  set -e
  if [ "$status" -ne 0 ]; then
    result=failed
    after_failed=1
  fi
  after_results+=("$result|$((SECONDS - started))|$name")
}

# Records a step that does not run. Arguments: name, reason.
after_skip() {
  after_log "$1: skipped, $2"
  after_results+=("skipped|0|$1 ($2)")
}

after_summary() {
  local entry rest
  printf '\n[after-publish] summary of %s\n' "${after_version:-?}" >&2
  for entry in "${after_results[@]}"; do
    rest="${entry#*|}"
    printf '[after-publish]   %-8s %5ss  %s\n' "${entry%%|*}" "${rest%%|*}" "${rest#*|}" >&2
  done
}

# The commit of the tag of the release.
after_tag_commit() {
  git -C "$root" fetch --quiet origin "refs/tags/v$after_version:refs/tags/v$after_version" 2>/dev/null || true
  git -C "$root" rev-parse "v$after_version^{commit}"
}

after_assets() {
  local directory="$after_work/assets" home="$after_work/gnupg" file name listed actual
  mkdir -p "$directory" "$home"
  chmod 700 "$home"
  gh release download "v$after_version" --repo "$after_repository" --dir "$directory" --clobber \
    --pattern checksums.txt --pattern checksums.txt.asc --pattern "nurt-$after_version-*-setup.exe" \
    --pattern "nurt-$after_version-*-pc-windows-msvc.zip" --pattern "nurt-$after_version-*-unknown-linux-gnu.tar.gz"
  GNUPGHOME="$home" gpg --batch --quiet --import "$root/packaging/release/danaco-nurt.asc"
  GNUPGHOME="$home" gpg --batch --quiet --verify "$directory/checksums.txt.asc" "$directory/checksums.txt"
  gpgconf --homedir "$home" --kill gpg-agent >/dev/null 2>&1 || true
  for file in "$directory"/nurt-*; do
    name="$(basename "$file")"
    listed="$(awk -v name="$name" '$2 == name { print $1 }' "$directory/checksums.txt")"
    actual="$(sha256sum "$file" | cut -d ' ' -f 1)"
    [ -n "$listed" ] && [ "$listed" = "$actual" ] || { after_log "$name: the sum differs from checksums.txt"; return 1; }
  done
  ls "$directory"/nurt-*-setup.exe >/dev/null
}

# Checks the Authenticode signature of one file. Argument: file.
after_authenticode_file() {
  osslsigncode verify -CAfile "$root/packaging/release/danaco-root-ca.pem" \
    -TSA-CAfile /etc/ssl/certs/ca-certificates.crt -in "$1" >"$after_work/authenticode.log" 2>&1 \
    || { after_log "$(basename "$1"): the Authenticode signature is not valid"; cat "$after_work/authenticode.log" >&2; return 1; }
  after_log "$(basename "$1"): the Authenticode signature is valid"
}

after_authenticode() {
  local file member unpacked="$after_work/windows"
  for file in "$after_work"/assets/nurt-*-setup.exe; do
    after_authenticode_file "$file"
  done
  for file in "$after_work"/assets/nurt-*-pc-windows-msvc.zip; do
    rm -rf "$unpacked"
    mkdir -p "$unpacked"
    member="$(unzip -Z1 "$file" | grep -E '(^|/)nurt\.exe$' | head -n 1)"
    [ -n "$member" ] || { after_log "$(basename "$file") holds no nurt.exe"; return 1; }
    unzip -q -j "$file" "$member" -d "$unpacked"
    after_authenticode_file "$unpacked/nurt.exe"
  done
}

after_winget() {
  local sha run_id=""
  sha="$(after_tag_commit)"
  for _ in $(seq "$github_appear_polls"); do
    run_id="$(github_latest_run packaging-winget.yml "$sha" release)"
    [ -z "$run_id" ] || break
    sleep 6
  done
  [ -n "$run_id" ] || { after_log "no run of packaging-winget.yml for the publication of v$after_version"; return 1; }
  github_follow "$run_id"
}

after_repository_settings() {
  local file="$root/.github/repository.json" description homepage
  description="$(jq -er .description "$file")"
  homepage="$(jq -er .homepage "$file")"
  gh repo edit "$after_repository" --description "$description" --homepage "$homepage" >/dev/null
  jq '{names: .topics}' "$file" | gh api -X PUT "repos/$after_repository/topics" --input - >/dev/null
}

# Prints the body of the announcement of the release.
after_announcement_body() {
  local url="$1" tag="v$after_version"
  cat <<EOF
Danaco Nurt $after_version is published.

- Release notes and files: $url
- Changes: https://github.com/$after_repository/blob/$tag/CHANGELOG.md
- Website and documentation: $after_site
- Windows: \`winget install Danaco.Nurt\` (once the package is accepted in winget) or the setup wizard of the release
- Linux and macOS: the archives of the release

The file \`checksums.txt\` of the release lists the SHA-256 sum of every file and is signed with the release key \`packaging/release/danaco-nurt.asc\`; the Windows programs carry an Authenticode signature.
EOF
}

# The GraphQL documents of the announcement; the variables ($owner, ...) are GraphQL
# variables, not shell variables.
# shellcheck disable=SC2016
after_query_discussions='query($owner: String!, $name: String!) { repository(owner: $owner, name: $name) { discussions(first: 50, orderBy: {field: CREATED_AT, direction: DESC}) { nodes { title url } } } }'
# shellcheck disable=SC2016
after_query_category='query($owner: String!, $name: String!, $slug: String!) { repository(owner: $owner, name: $name) { id discussionCategory(slug: $slug) { id } } }'
# shellcheck disable=SC2016
after_mutation_discussion='mutation($repository: ID!, $category: ID!, $title: String!, $body: String!) { createDiscussion(input: {repositoryId: $repository, categoryId: $category, title: $title, body: $body}) { discussion { url } } }'

after_announcement() {
  local owner="${after_repository%%/*}" name="${after_repository#*/}" title found ids url
  title="Danaco Nurt $after_version"
  found="$(gh api graphql -f owner="$owner" -f name="$name" -f query="$after_query_discussions" \
    --jq ".data.repository.discussions.nodes[] | select(.title == \"$title\") | .url" | head -n 1)"
  if [ -n "$found" ]; then
    after_log "the announcement is open: $found"
    return 0
  fi
  ids="$(gh api graphql -f owner="$owner" -f name="$name" -f slug="$after_category" -f query="$after_query_category" \
    --jq '.data.repository.id + " " + .data.repository.discussionCategory.id')"
  url="$(gh release view "v$after_version" --repo "$after_repository" --json url --jq .url)"
  found="$(gh api graphql -f repository="${ids% *}" -f category="${ids#* }" -f title="$title" -f body="$(after_announcement_body "$url")" \
    -f query="$after_mutation_discussion" --jq .data.createDiscussion.discussion.url)"
  after_log "the announcement: $found"
}

after_website() {
  local sha
  sha="$(after_tag_commit)"
  github_dispatch website.yml "v$after_version" "$sha" || return 1
  rm -rf "$after_work/website"
  gh run download "$github_run_id" --repo "$after_repository" --name website --dir "$after_work/website"
  [ -f "$after_work/website/RELEASE" ] && [ -f "$after_work/website/index.html" ]
}

# Prints the program of the host, nothing when there is none.
after_host_program() {
  local program="${DANACO_NURT_RELEASE_HOST:-${XDG_CONFIG_HOME:-$HOME/.config}/danaco-nurt/release-host}"
  [ -x "$program" ] && printf '%s\n' "$program"
}

after_host() {
  DANACO_NURT_RELEASE_VERSION="$after_version" DANACO_NURT_RELEASE_ASSETS="$after_work/assets" \
    DANACO_NURT_RELEASE_WEBSITE="$after_work/website" DANACO_NURT_RELEASE_ROOT="$root" "$1"
}

after_next_branch() {
  local major minor patch next open main
  IFS=. read -r major minor patch <<<"$after_version"
  next="release-$major.$minor.$((patch + 1))"
  if gh api "repos/$after_repository/branches/release-$after_version" >/dev/null 2>&1 \
    && [ "$(gh pr view "release-$after_version" --repo "$after_repository" --json state --jq .state 2>/dev/null)" = MERGED ]; then
    gh api -X DELETE "repos/$after_repository/git/refs/heads/release-$after_version" >/dev/null
    after_log "the merged branch release-$after_version is deleted"
  fi
  open="$(gh api --paginate "repos/$after_repository/branches?per_page=100" --jq '.[].name' | grep -E '^release-[0-9]+\.[0-9]+\.[0-9]+$' || true)"
  if [ -n "$open" ]; then
    after_log "the release branch $open is open; no new branch"
    return 0
  fi
  main="$(gh api "repos/$after_repository/git/ref/heads/main" --jq .object.sha)"
  gh api "repos/$after_repository/git/refs" -f ref="refs/heads/$next" -f sha="$main" >/dev/null
  after_log "the branch $next is open from main $main"
}

# Prints the problems of the repository after the release, one per line.
after_order_problems() {
  local drafts latest readme failed branches
  drafts="$(gh api "repos/$after_repository/releases" --jq '[.[] | select(.draft)] | length')"
  [ "$drafts" = 0 ] || echo "- $drafts draft release(s) are left on GitHub"
  latest="$(gh api "repos/$after_repository/releases/latest" --jq .tag_name)"
  [ "$latest" = "v$after_version" ] || echo "- the latest release is $latest, not v$after_version"
  readme="$(gh api "repos/$after_repository/contents/README.md?ref=main" -H 'Accept: application/vnd.github.raw')"
  grep -qF "badge/version-$after_version-" <<<"$readme" || echo "- the version badge of README.md on main does not name $after_version"
  failed="$(gh api "repos/$after_repository/commits/main/check-runs?per_page=100" --jq '[.check_runs[] | select(.conclusion == "failure")] | length')"
  [ "$failed" = 0 ] || echo "- $failed check run(s) of the head of main failed"
  if ! branches="$(GH_REPO="$after_repository" bash "$root/tools/ci/check-branches.sh" 2>&1)"; then
    printf -- '- the branch rules are broken:\n  %s\n' "${branches//$'\n'/$'\n'  }"
  fi
  failed="$(gh api "repos/$after_repository/dependabot/alerts?state=open&per_page=100" --jq length 2>/dev/null || echo unknown)"
  [ "$failed" = 0 ] || echo "- $failed open Dependabot alert(s)"
}

after_order() {
  local problems title number body
  problems="$(after_order_problems)"
  title="Release $after_version: checks after the publication"
  number="$(gh issue list --repo "$after_repository" --state open --search "\"$title\" in:title" --json number,title \
    --jq ".[] | select(.title == \"$title\") | .number" | head -n 1)"
  if [ -z "$problems" ]; then
    after_log "the repository is in order"
    [ -z "$number" ] || gh issue close "$number" --repo "$after_repository" --comment "Every check passes." >/dev/null
    return 0
  fi
  printf -v body 'The checks after the publication of %s found:\n\n%s\n\nThe command tools/release/after-publish.sh %s repeats the checks.' "$after_version" "$problems" "$after_version"
  if [ -n "$number" ]; then
    gh issue comment "$number" --repo "$after_repository" --body "$body" >/dev/null
  else
    gh issue create --repo "$after_repository" --title "$title" --label "$after_label" --body "$body" >/dev/null
  fi
  after_log "problems found:"
  printf '%s\n' "$problems" >&2
  return 1
}

after_main() {
  local host
  while [ $# -gt 0 ]; do
    case "$1" in
      --work) [ $# -ge 2 ] || after_usage; after_work="$2"; shift 2 ;;
      -h | --help | -*) after_usage ;;
      *) [ -z "$after_version" ] || after_usage; after_version="$1"; shift ;;
    esac
  done
  printf '%s' "$after_version" | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+$' || after_usage
  if [ -z "$after_work" ]; then
    cycle_make_temp_dir nurt-after-publish
    after_work="$cycle_temp_dir"
  fi
  mkdir -p "$after_work"
  cycle_summarize_at_exit after_summary
  after_repository="$(cd "$root" && github_repository)"
  cd "$root"
  after_step "assets" after_assets
  if [ "${after_results[-1]%%|*}" = ok ]; then
    after_step "authenticode" after_authenticode
  else
    after_skip "authenticode" "the files are not checked"
  fi
  after_step "winget" after_winget
  after_step "repository" after_repository_settings
  after_step "announcement" after_announcement
  after_step "website" after_website
  host="$(after_host_program || true)"
  if [ -z "$host" ]; then
    after_skip "host" "no program of the host"
  else
    after_step "host" after_host "$host"
  fi
  after_step "next branch" after_next_branch
  after_step "order" after_order
  return "$after_failed"
}

if [ "${BASH_SOURCE[0]}" = "$0" ]; then
  after_main "$@"
fi

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
