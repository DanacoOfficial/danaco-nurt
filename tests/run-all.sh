#!/usr/bin/env bash
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tests/run-all.sh
# Responsibility:   Runs the steps of the check of the repository that belong to Nurt: the checks of the workflow ci.yml and of the binding workflows, and the refresh of the patterns.
# Dependencies:     none
# Author:           Danaco Official
# Version:          0.1.13, 2026-12-07
# License:          see the LICENSE file or https://www.danaco-group.pl

# The step functions are called by name from the loop at the end of the script.
# shellcheck disable=SC2329
set -euo pipefail

#
# Check of the repository: the steps that belong to Nurt.
#
# The program danaco-git-test runs this script in its area shell-tests, in the scopes
# changed, full and release; tools/release/full-check.sh calls the program with the
# scope release. The general checks (secrets, commits, headers, names, whitespace,
# standard, rules) are areas of the program and are not repeated here. The scope of the
# program reaches the script in NURT_CHECK_SCOPE (changed or full).
#
# The workflow ci.yml and the workflows of the bindings run only inside the
# release check (release-check.yml), and the workflows of the integrations and of
# the benchmark oracles only on request; the release check runs once, on the head
# of the release branch, before the release is merged into main. This
# script repeats their checks on that head, adds the refresh of the patterns and
# the checks of every binding, and records one result for one commit. The
# release branch is merged into main only after this script has passed on its
# head: a check that fails after the merge fails on main.
#
# The script runs the steps below in this order, each in the repository, and
# continues after a failed step so that one run shows every failure. Each step
# writes <out>/<step>.log; the script writes <out>/summary.txt (one line per
# step: status, step, seconds, reason) and <out>/exit-code.txt, prints the
# summary (the status and time of every step, the last lines of the log of a
# failed step, the disk use) and exits with the code. After that the script
# removes <out>, also after an error and after an interrupt; --keep-logs keeps it.
#
# Result per tree. A step that passed is recorded under the hash of the git tree
# that was checked, with the crates of its scope (tools/release/cycle_result.py).
# The same tree is not checked again: the step is reported as PASS with the note
# "cached", so the merge of the same content into another branch, and the release
# of it, repeat nothing; after a fix only the steps and the crates that the
# difference touches run. A result of the whole workspace covers a result of some
# crates. The step head always runs. --no-cache runs every step.
# NURT_CHECK_RESULTS_DIR names the directory of the results.
#
# Scope. The default scope is the whole workspace. With --scope changed the
# script takes the files that differ from the base (tools/release/cycle_scope.py),
# the crates that own them and the crates that depend on those, and runs only the
# steps that the change needs, for these crates only: clippy, build, test,
# doctest and doc take -p <crate> instead of --workspace, and the hygiene steps scan
# only a copy of the changed files; the full scan, which takes minutes, runs in the full scope. The full check runs once,
# on the pull request or in the release command.
#
#   head                  commit, branch, toolchain; the working tree must be clean
#   fmt                   cargo fmt --all --check, and the same check of the Windows
#                         setup, a crate outside the workspace
#   patterns              refreshes the contract, golden, corpus, hash and tool
#                         definition patterns and fails when anything changes
#   clippy                cargo clippy --workspace --all-targets --locked -D warnings
#   build                 cargo build --workspace --all-targets --locked
#   test                  cargo nextest run --workspace --locked --no-fail-fast
#   doctest               cargo test --workspace --doc --locked
#   differential          the differential tests of nurt-files (Linux)
#   conformance           the mandatory cases of the conformance suite (conformance/)
#                         against `nurt serve --stdio` of this tree; the report
#                         is kept as conformance.json in the output directory
#   doc                   cargo doc --workspace --no-deps --locked, RUSTDOCFLAGS -D warnings
#   docgen-repository     cargo test -p nurt-docgen --test repository
#   deny                  cargo deny check bans licenses sources
#   advisories            cargo deny check advisories
#   unused-dependencies   cargo machete; the number of unused dependencies must not
#                         exceed the limit that the script names
#   duplicate-dependencies  cargo tree -d; the number of packages in more than one
#                         version must not exceed the limit that the script names
#   size-budget           tools/release/size_budget.py dependencies; the number of packages
#                         of the trees of nurt-ffi and nurt-cli and the register of the
#                         direct dependencies against tools/release/size-budget.json
#   hygiene-content       tools/ci/repo-hygiene.sh --only content
#   hygiene-style         tools/ci/repo-hygiene.sh --only style
#   hygiene-headers       tools/ci/repo-hygiene.sh --only headers
#   shell-scripts         ShellCheck of the tracked shell scripts, as in the
#                         job Shell scripts of ci.yml
#   actionlint            actionlint of the workflow files
#   release-tests         the tests of packaging/tests (release scripts, Windows
#                         resources, setup, manifests)
#   bindings-python-types bindings/python/tools/gen_types.py --check
#   bindings-python-test  unittest of the Python binding
#   bindings-python-mypy  mypy of the Python binding
#   bindings-python-ruff  ruff of the Python binding
#   bindings-node         build, tests and conformance cases of the Node.js binding
#   bindings-go           format, vet, version, tests and conformance cases of the Go binding
#   bindings-dotnet       version, build and tests of the .NET binding
#   bindings-java         version and verify of the Java binding
#   generated-files       every use of "--check" in tools, in the workflows and in
#                         bindings/*/tools belongs to a check that this script runs
#
# A step is skipped, with the reason in the summary, only when a tool that it
# needs is not installed (the skip names the tool). A skipped step is not a
# pass: the release is merged only when the summary has no FAIL and the skips
# are accepted by the person who merges.
#
# Usage:
#
#   tests/run-all.sh [--out <dir>] [--base <ref>] [--only <steps>]
#       [--skip <steps>] [--scope full|changed] [--allow-dirty] [--keep-logs] [--no-cache] [--list]
#
#   --out          directory of the logs; must not exist or must be empty;
#                  default $TMPDIR/nurt-run-all-<commit>-<time>
#   --base         base of the scope changed; default origin/main
#   --only         run only the listed steps (comma-separated)
#   --skip         run all steps except the listed ones (comma-separated)
#   --scope        full (default) or changed, as described above
#   --allow-dirty  do not fail the step head on a working tree with changes
#   --keep-logs    keep the directory of the logs after the summary
#   --no-cache     run the steps that already passed for this tree
#   --list         print the names of the steps and exit
#
# Environment (all optional): RUSTUP_HOME and RUSTUP_TOOLCHAIN as for cargo;
# NURT_HYGIENE_PATTERNS for the patterns that the hygiene check keeps outside the
# repository. CARGO_TARGET_DIR must not name another directory than the build
# directory of the project configuration (.cargo/config.toml): the variable has
# precedence over the configuration, and the script stops instead of building in
# a directory of its own. NURT_TARGET_LIMIT_GIB (default 150) limits the size of
# the build directory: at the end the script removes artifacts inside it, oldest
# first, until it is within the limit (tools/release/cycle_disk.py prune).
# NURT_MIN_FREE_GIB (default 150) is the least free space of the disk before the
# first step; the output shows the disk use before and after the run and the time
# of the run against its budget (300 s for the scope changed, 900 s for the full
# check); a run over the budget says so.
#
# Exit code: 0 no step failed, 1 at least one step failed, 2 usage error.

STEPS=(
  head fmt patterns clippy build test doctest differential conformance doc docgen-repository
  deny advisories unused-dependencies duplicate-dependencies size-budget hygiene-content hygiene-style hygiene-headers
  shell-scripts actionlint release-tests
  bindings-python-types bindings-python-test bindings-python-mypy bindings-python-ruff
  bindings-node bindings-go bindings-dotnet bindings-java
  generated-files
)

# The scripts whose "--check" option the step generated-files knows: the Python
# binding checks the generated types, and this script runs that check; the
# option --check of bump_version.py lists the places of an old version and
# generates nothing.
KNOWN_CHECK_SCRIPTS=" bump_version.py gen_types.py run-all.sh work_status.py "

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cycle_name=run-all
started_at="$(date +%s)"
# shellcheck source=tools/release/cycle-lib.sh
. "$root/tools/release/cycle-lib.sh"

usage() {
  sed -n '/^# Usage:/,/^# Environment/p' "${BASH_SOURCE[0]}" | sed '$d' | sed 's/^# \{0,1\}//' >&2
  exit 2
}

out=""
base="origin/main"
only=""
skip=""
allow_dirty=0
list=0
scope="${NURT_CHECK_SCOPE:-full}"
case "$scope" in changed) ;; *) scope=full ;; esac
keep_logs=0
use_cache=1

while [ $# -gt 0 ]; do
  case "$1" in
    --out) [ $# -ge 2 ] || usage; out="$2"; shift 2 ;;
    --base) [ $# -ge 2 ] || usage; base="$2"; shift 2 ;;
    --only) [ $# -ge 2 ] || usage; only="$2"; shift 2 ;;
    --skip) [ $# -ge 2 ] || usage; skip="$2"; shift 2 ;;
    --scope) [ $# -ge 2 ] || usage; scope="$2"; shift 2 ;;
    --keep-logs) keep_logs=1; shift ;;
    --no-cache) use_cache=0; shift ;;
--allow-dirty) allow_dirty=1; shift ;;
--list) list=1; shift ;;
    -h | --help) usage ;;
    *) usage ;;
  esac
done

if [ "$list" -eq 1 ]; then
  printf '%s\n' "${STEPS[@]}"
  exit 0
fi

# Fails the script with the usage error when a name is not a step.
validate_names() {
  local name step found
  for name in $(printf '%s' "$1" | tr ',' ' '); do
    found=0
    for step in "${STEPS[@]}"; do
      if [ "$step" = "$name" ]; then found=1; fi
    done
    if [ "$found" -eq 0 ]; then
      printf '[run-all] error: unknown step: %s\n' "$name" >&2
      exit 2
    fi
  done
}
if [ -n "$only" ] && [ -n "$skip" ]; then usage; fi
case "$scope" in full | changed) ;; *) usage ;; esac
validate_names "$only"
validate_names "$skip"

selected() {
  local name="$1"
  if [ -n "$only" ]; then
    case ",$only," in *",$name,"*) return 0 ;; *) return 1 ;; esac
  fi
  case ",$skip," in *",$name,"*) return 1 ;; *) return 0 ;; esac
}

# The steps of the bindings leave build outputs in bindings/ (node_modules, class files,
# object files) that git ignores; they are removed when the script ends, also after an
# error or an interrupt, when such a step was selected.
remove_binding_outputs() {
  git -C "$root" clean -fdXq -- bindings
}
for name in "${STEPS[@]}"; do
  case "$name" in
    bindings-*) if selected "$name"; then cycle_call_at_exit remove_binding_outputs; break; fi ;;
  esac
done

if [ -z "$out" ]; then
  short="$(git -C "$root" rev-parse --short HEAD 2>/dev/null || echo unknown)"
  out="${TMPDIR:-/tmp}/nurt-run-all-$short-$(date -u +%Y%m%dT%H%M%SZ)"
fi
substitution_1=$(ls -A "$out" 2>/dev/null || true)
if [ -e "$out" ] && [ -n "${substitution_1}" ]; then
  printf '[run-all] error: output directory is not empty: %s\n' "$out" >&2
  exit 2
fi
mkdir -p "$out"
out="$(cd "$out" && pwd)"
# The logs are read from the summary below; the directory goes at the end of the run.
if [ "$keep_logs" -eq 0 ]; then cycle_remove_at_exit "$out"; fi

# The build directory is the one of the project configuration, shared by every
# checkout; a variable that names another one stops the script.
cycle_require_shared_target
target_dir="$(cycle_target_dir)"
# The free space of the disk is checked before the first step: below the minimum the
# build directory is pruned inside, and when that does not suffice the script stops.
disk_before="$(cycle_disk_line "$target_dir")"
cycle_disk_guard "$target_dir"
skip_file=""

# The scope of the run: the crate arguments of cargo, the key of the scope and the
# steps that the change needs.
packages=(--workspace)
library_packages=(--workspace)
scope_key=all
needed_steps=""
if [ "$scope" = changed ]; then
  git rev-parse --verify --quiet "$base^{commit}" >/dev/null \
    || { printf '[run-all] error: the base %s does not exist; fetch it or pass --base\n' "$base" >&2; exit 2; }
  scope_tool="$root/tools/release/cycle_scope.py"
  crates="$(python3 -I "$scope_tool" crates --base "$base" --root "$root")" || exit 2
  library_crates="$(python3 -I "$scope_tool" crates --libraries --base "$base" --root "$root")" || exit 2
  needed_steps="$(python3 -I "$scope_tool" steps --base "$base" --root "$root" | tr '\n' ' ')" || exit 2
  if [ "$crates" != all ]; then
    packages=()
    for crate in $crates; do packages+=(-p "$crate"); done
    library_packages=()
    for crate in $library_crates; do library_packages+=(-p "$crate"); done
    scope_key="$(printf '%s' "$crates" | tr '\n' ',')"
    scope_key="${scope_key%,}"
    if [ -z "$scope_key" ]; then scope_key=none; fi
  fi
  # The hygiene steps scan the changed files only; the full scan runs in the full scope.
changed_files="$out/changed-files.txt"
{ git diff --name-only --no-renames "$base"; git ls-files --others --exclude-standard; } | sort -u >"$changed_files"
fi

# The steps whose result depends on the crates of the scope.
CRATE_STEPS=" clippy build test doctest doc differential patterns "

# Ends a step as skipped; the argument is the reason, which names the tool.
skip_step() {
  printf '%s\n' "$*" >"$skip_file"
  exit 77
}

# Ends a step as skipped when a tool is not installed. Arguments: tools.
need() {
  local tool
  for tool in "$@"; do
    command -v "$tool" >/dev/null 2>&1 || skip_step "tool not installed: $tool"
  done
}

# Prints the version of the workspace, read from Cargo.toml.
workspace_version() {
  sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -n 1
}

# Prints a fingerprint of the changes of the working tree (tracked changes and
# the list of untracked files).
tree_state() {
  git status --porcelain
  git diff | sha256sum
}

step_head() {
  git rev-parse HEAD
  git rev-parse --abbrev-ref HEAD
  git log -1 --format='%an <%ae>: %s'
  rustc -vV
  cargo --version
  git status --short
  if [ -n "$(git status --porcelain)" ] && [ "$allow_dirty" -ne 1 ]; then
    echo "the working tree has changes; commit or remove them, or pass --allow-dirty"
    exit 1
  fi
}

step_fmt() {
  cargo fmt --all --check
  cargo fmt --check --manifest-path packaging/windows-installer/Cargo.toml
}

step_patterns() {
  local before after
  before="$(tree_state)"
  NURT_BLESS=1 cargo test --locked -p nurt-contracts
  NURT_REGENERATE_GOLDEN=1 cargo test --locked -p nurt-bind --test bind_golden
  NURT_REGENERATE_CORPUS=1 cargo test --locked -p nurt-correct
  NURT_BLESS=1 cargo test --locked -p nurt-syntax --test hash_golden
  NURT_BLESS=1 cargo test --locked -p nurt-tooldef
  after="$(tree_state)"
  if [ "$before" != "$after" ]; then
    echo "the refresh of the patterns changed files; commit them or fix the cause:"
    git status --short
    git diff --stat
    exit 1
  fi
}

step_clippy() {
  [ "$scope_key" != none ] || skip_step "no crate is touched by the change"
  cargo clippy "${packages[@]}" --all-targets --locked -- -D warnings
}

step_build() {
  [ "$scope_key" != none ] || skip_step "no crate is touched by the change"
  cargo build "${packages[@]}" --all-targets --locked
  # The library without its default features, as docs/integrators/README.md
  # describes it, builds as well.
  cargo check -p nurt-ffi --no-default-features --locked
}

step_test() {
  # A missing C compiler or mandoc fails the tests that need it instead of
  # skipping them, as in the continuous integration; the variables are set only
  # when the tool exists, and the log says when it does not.
  if command -v clang >/dev/null 2>&1; then
    export NURT_REQUIRE_C_TOOLCHAIN=1
  else
    echo "clang is not installed: the tests of the C interface are not required"
  fi
  if command -v mandoc >/dev/null 2>&1; then
    export NURT_REQUIRE_MANDOC=1
  else
    echo "mandoc is not installed: the lint of the manual pages is not required"
  fi
  [ "$scope_key" != none ] || skip_step "no crate is touched by the change"
  # The runner starts every test in its own process and runs the tests in parallel,
  # also the cases of one test binary; it does not run documentation tests, which the
  # step doctest runs. A test that runs longer than the limit of .config/nextest.toml
  # is stopped.
  if [ "$scope_key" = all ]; then
    cargo nextest run --workspace --locked --no-fail-fast --no-tests=fail
  else
    cargo nextest run "${packages[@]}" --locked --no-fail-fast --no-tests=pass
  fi
}

step_doctest() {
  [ "${#library_packages[@]}" -gt 0 ] || skip_step "no library crate is touched by the change"
  cargo test "${library_packages[@]}" --doc --locked
}

step_differential() {
  [ "$(uname -s)" = "Linux" ] || skip_step "the differential tests run on Linux only"
  cargo test -p nurt-files --features differential --locked --no-fail-fast --test 'differential_*'
}

step_conformance() {
  # The suite fails only on a mandatory case; the optional cases are listed in the
  # report. Every case runs in its own temporary directory and its own state
  # directory, so the cases run in parallel.
  cargo build --locked -p nurt-cli -p nurt-conformance
  "$target_dir/debug/nurt-conformance" run \
    --impl "$target_dir/debug/nurt serve --stdio" \
    --cases "$root/conformance" \
    --report "$out/conformance.json" \
    --quiet
}

step_doc() {
  [ "$scope_key" != none ] || skip_step "no crate is touched by the change"
  RUSTDOCFLAGS="-D warnings" cargo doc "${packages[@]}" --no-deps --locked
}

step_docgen_repository() {
  cargo test --locked -p nurt-docgen --test repository
}

step_deny() {
  cargo deny --version >/dev/null 2>&1 || skip_step "tool not installed: cargo-deny"
  cargo deny --locked check bans licenses sources
}

step_advisories() {
  cargo deny --version >/dev/null 2>&1 || skip_step "tool not installed: cargo-deny"
  cargo deny --locked check advisories
}

# Runs a group of the hygiene check. In the scope changed it runs on a copy of the changed
# files in a temporary directory: the script scans the directory that it runs in when that
# is not a git work tree, with the allow list of the repository.
run_hygiene() {
  local group="$1" copy status=0
  if [ "$scope" != changed ]; then
    NURT_HYGIENE_REQUIRE_EXTERNAL=0 bash tools/ci/repo-hygiene.sh --only "$group"
    return
  fi
  copy=$(mktemp -d "${TMPDIR:-/tmp}/nurt-hygiene-XXXXXX")
  cycle_copy_listed_files "$changed_files" "$copy"
  (cd "$copy" && NURT_HYGIENE_REQUIRE_EXTERNAL=0 NURT_HYGIENE_ALLOW_FILE="$root/tools/ci/hygiene-allow.txt" bash "$root/tools/ci/repo-hygiene.sh" --only "$group") || status=$?
  cycle_rm "$copy"
  return "$status"
}

# The limits of the steps unused-dependencies and duplicate-dependencies: the numbers
# of today, which only fall (a limit is lowered when a dependency is removed or two
# versions are unified, and a change that adds one fails the step).
UNUSED_DEPENDENCIES_LIMIT=0
DUPLICATE_DEPENDENCIES_LIMIT=50

step_unused_dependencies() {
  need cargo-machete
  local found
  found=$(cargo machete 2>&1 | tee /dev/stderr | grep -c -P '^\t[^ ]') || found=0
  echo "unused dependencies: $found, limit $UNUSED_DEPENDENCIES_LIMIT"
  [ "$found" -le "$UNUSED_DEPENDENCIES_LIMIT" ] || { echo "more unused dependencies than the limit; remove them or lower the limit after a removal"; exit 1; }
}

step_duplicate_dependencies() {
  local found
  found=$(cargo tree -d --workspace --locked --depth 0 --prefix none | grep -E ' v[0-9]' | cut -d ' ' -f 1 | sort | uniq -d | wc -l)
  echo "packages in more than one version: $found, limit $DUPLICATE_DEPENDENCIES_LIMIT"
  [ "$found" -le "$DUPLICATE_DEPENDENCIES_LIMIT" ] || { echo "more packages in two versions than the limit; unify the versions"; exit 1; }
}

step_size_budget() {
  need python3
  python3 -I "$root/tools/release/size_budget.py" dependencies
}

step_hygiene_content() {
  run_hygiene content
}

step_hygiene_style() {
  run_hygiene style
}

step_hygiene_headers() {
  run_hygiene headers
}

step_shell_scripts() {
  need shellcheck
  # The scripts under tests/language/corpus/migrate and tests/documents/corpus/code are inputs of the
  # migration and symbol tests and contain faulty shell code on purpose.
  # The scripts under tests/corpus/scripts are frozen copies of public
  # scripts and of the scripts of this repository, kept unchanged. The scripts
  # under crates/nurt-shcompat/tests/corpus are the conformance cases of the
  # shell compatibility tests and contain faulty shell code on purpose. The
  # set is the set of the job Shell scripts of ci.yml.
  git ls-files -z '*.sh' ':!tests/language/corpus/migrate' ':!tests/documents/corpus/code' ':!tests/corpus/scripts' ':!crates/nurt-shcompat/tests/corpus' \
    | xargs -0 --no-run-if-empty shellcheck --shell=bash
}

step_actionlint() {
  need actionlint
  actionlint
}

step_release_tests() {
  need python3
  python3 -I -m unittest discover -s packaging/tests -p 'test_*.py' -v
}

step_bindings_python_types() {
  need python3
  (cd bindings/python && python3 tools/gen_types.py --check)
}

# Builds the artifacts that the tests of the bindings run against: the library
# of nurt-ffi with the feature stub and nurt-conformance (release), next to the
# nurt executable of the step build. The tests of the real engine and of the
# stub library are skipped by the bindings when these artifacts are not named,
# so every step of the bindings names them and none of these tests is skipped.
engine_artifacts() {
  [ -x "$target_dir/debug/nurt" ] \
    || { echo "missing $target_dir/debug/nurt; run the step build first"; exit 1; }
  [ -x "$target_dir/debug/nurt-conformance" ] \
    || { echo "missing $target_dir/debug/nurt-conformance; run the step build first"; exit 1; }
  (cd "$root" && cargo build --locked --release -p nurt-ffi --features stub && cargo build --locked --release -p nurt-conformance)
  stub_library=""
  for candidate in "$target_dir/release/libnurt_ffi.so" "$target_dir/release/libnurt_ffi.dylib"; do
    if [ -f "$candidate" ]; then stub_library="$candidate"; fi
  done
  test -n "$stub_library" || { echo "no library of nurt-ffi in $target_dir/release"; exit 1; }
  export NURT_TEST_EXECUTABLE="$target_dir/debug/nurt"
  export NURT_STUB_DIR="$root/crates/nurt-ffi/tests/fixtures/stub"
}

step_bindings_python_test() {
  need python3
  engine_artifacts
  (
    cd bindings/python
    python3 -m compileall -q src tools tests
    NURT_TEST_LIBRARY="$stub_library" \
      NURT_TEST_CONFORMANCE_SERVER="$target_dir/debug/nurt-conformance" \
      python3 -m unittest discover -s tests -v 2>&1 | tee "$out/bindings-python-unittest.out"
    # A skipped test of the real artifacts is a test that did not run.
    if grep -E "^test_.* \(test_implementation\..*\.\.\. skipped" "$out/bindings-python-unittest.out"; then
      echo "tests of the real artifacts were skipped"
      exit 1
    fi
  )
}

step_bindings_python_mypy() {
  need python3
  python3 -m mypy --version >/dev/null 2>&1 || skip_step "tool not installed: mypy"
  (cd bindings/python && python3 -m mypy)
}

step_bindings_python_ruff() {
  need python3
  # ruff is a Python module or a standalone executable.
  if python3 -m ruff --version >/dev/null 2>&1; then
    ruff=(python3 -m ruff)
  elif command -v ruff >/dev/null 2>&1; then
    ruff=(ruff)
  else
    skip_step "tool not installed: ruff"
  fi
  (cd bindings/python && "${ruff[@]}" check src tools tests)
}

step_bindings_node() {
  need node npm
  engine_artifacts
  (
    cd bindings/node
    npm install --no-audit --no-fund --ignore-scripts
    npm run build
    npm test
    NURT_CONFORMANCE_EXECUTABLE="$target_dir/debug/nurt-conformance" node --test test/conformance.test.mjs
  )
}

step_bindings_go() {
  need go
  engine_artifacts
  (
    cd bindings/go
    test -z "$(gofmt -l .)" || { gofmt -l .; echo "gofmt: files need formatting"; exit 1; }
    go vet ./...
    cmp LICENSE ../../LICENSE
    cmp NOTICE ../../NOTICE
    module="$(sed -n 's/^const Version = "\(.*\)"/\1/p' nurt.go)"
    test -n "$module" && test "$module" = "$(workspace_version)" \
      || { echo "the version of the Go module ($module) differs from the workspace"; exit 1; }
    test -z "$(go list -m all | tail -n +2)" || { echo "the Go module has dependencies"; exit 1; }
    go test -race -count=1 ./...
    cargo build --locked --release -p nurt-conformance --manifest-path "$root/Cargo.toml"
    NURT_CONFORMANCE_BINDINGS="$root/conformance/bindings" \
      NURT_TEST_COMMAND="[\"$target_dir/release/nurt-conformance\",\"serve\",\"--stdio\"]" \
      go test -race -count=1 -run 'TestConformanceBindings' -v .
  )
}

step_bindings_dotnet() {
  need dotnet
  (
    cd bindings/dotnet
    package="$(sed -n 's:.*<Version Condition="[^"]*">\(.*\)</Version>.*:\1:p' Directory.Build.props)"
    test -n "$package" && test "$package" = "$(workspace_version)" \
      || { echo "the version of the .NET package ($package) differs from the workspace"; exit 1; }
    engine_artifacts
    dotnet build Danaco.Nurt.sln -c Release
    NURT_TEST_LIBRARY="$stub_library" \
      NURT_TEST_SERVE="$target_dir/release/nurt-conformance" \
      NURT_TEST_SERVE_ARGS="fake-serve --cases $root/conformance" \
      dotnet test Danaco.Nurt.sln -c Release --logger "console;verbosity=normal"
    # The conformance cases on the library backend need an engine with a
    # language front end, which the stub does not contain. They run on the
    # library of the step build and are skipped by the test itself when that
    # library has no front end; a failure of a case that did run fails the step.
    # NURT_REQUIRE_LIBRARY_CASES=1 turns the skip into a failure: the acceptance
    # condition of docs/integrators/library-acceptance.md for a library with a front end.
    NURT_TEST_REQUIRE_LIBRARY_CASES="${NURT_REQUIRE_LIBRARY_CASES:-0}" \
      NURT_TEST_LIBRARY="$target_dir/debug/libnurt_ffi.so" \
      dotnet test Danaco.Nurt.sln -c Release --no-build \
      --filter "Name=CasesPassOnTheLibraryBackend" --logger "console;verbosity=normal"
  )
}

step_bindings_java() {
  need java mvn
  (
    cd bindings/java
    project="$(sed -n 's:^  <version>\(.*\)</version>$:\1:p' pom.xml | head -n 1)"
    client="$(sed -n 's/.*CLIENT_VERSION = "\(.*\)";/\1/p' nurt/src/main/java/pl/danacogroup/nurt/internal/ProcessBackend.java)"
    test -n "$project" && test "$project" = "$(workspace_version)" && test "$project" = "$client" \
      || { echo "the version of the Java project ($project) or of the client ($client) differs from the workspace"; exit 1; }
    engine_artifacts
    NURT_LIBRARY="$stub_library" \
      NURT_CONFORMANCE="$target_dir/release/nurt-conformance" \
      mvn -B -ntp verify
  )
}

step_generated_files() {
  local hits line file text token unknown=0
  # Uses of the option --check of a generator; the checks of checksums and of
  # the formatter are not generators.
  hits="$(grep -rnE --exclude='*.md' -e '--check([^[:alnum:]_-]|$)' tools .github/workflows bindings/*/tools 2>/dev/null \
    | grep -vE 'sha256sum .*--check|fmt (--all )?--check' || true)"
  while IFS= read -r line; do
    [ -n "$line" ] || continue
    file="${line%%:*}"
    text="${line#*:}"
    text="${text#*:}"
    token="$(printf '%s' "$text" | grep -oE '[A-Za-z0-9_./-]+\.(py|sh|mjs|cjs|js|ts|go|ps1)' | head -n 1 || true)"
    [ -n "$token" ] || token="$file"
    token="${token##*/}"
    case "$KNOWN_CHECK_SCRIPTS" in
      *" $token "*) ;;
      *)
        echo "unknown check of a generated file: $line"
        unknown=1
        ;;
    esac
  done <<<"$hits"
  if [ "$unknown" -ne 0 ]; then
    echo "add a step for the check to tests/run-all.sh and name its script in KNOWN_CHECK_SCRIPTS"
    exit 1
  fi
  echo "every use of --check belongs to a check that this script runs"
}

summary="$out/summary.txt"
: >"$summary"
failed=0
failed_names=""
# A step that passed is recorded under the hash of the git tree that was checked (see
# tools/release/cycle_result.py); the same tree is not checked again.
tree=""
if [ "$use_cache" -eq 1 ]; then
  tree=$(cycle_tool cycle_result.py tree --root "$root") || tree=""
fi
printf '[run-all] out: %s, scope: %s, tree: %s\n' "$out" "$scope" "${tree:-not recorded}"

for name in "${STEPS[@]}"; do
  selected "$name" || continue
  function_name="step_${name//-/_}"
  log="$out/$name.log"
  skip_file="$out/$name.skip"
  if [ "$scope" = changed ] && [ -z "$only" ]; then
    case " $needed_steps " in
      *" $name "*) ;;
      *)
        printf 'SKIP\t%s\t0s\tnot needed for the change\n' "$name" >>"$summary"
        continue
        ;;
    esac
  fi
  # The scope of the result: the crates of the scope for the steps of the crates, the
  # base for the hygiene steps of a change, otherwise everything.
  step_scope=all
  case "$CRATE_STEPS" in *" $name "*) step_scope="$scope_key" ;; esac
  case "$name" in
    hygiene-*) if [ "$scope" = changed ]; then step_scope="changed@$base"; fi ;;
  esac
  cacheable=0
  # The result of head is never kept; the result of advisories depends on the date, because the
  # database of advisories changes daily, so a passed run for the same tree proves nothing later.
  case "$name" in head | advisories) ;; *) if [ -n "$tree" ]; then cacheable=1; fi ;; esac
  if [ "$cacheable" -eq 1 ] && cached=$(cycle_tool cycle_result.py get --tree "$tree" --step "$name" --scope "$step_scope"); then
    printf '[run-all] %s: cached\n' "$name"
    printf 'PASS\t%s\t0s\tcached, passed in %ss for this tree\n' "$name" "$cached" >>"$summary"
    continue
  fi
  started="$(date +%s)"
  printf '[run-all] %s\n' "$name"
  code=0
    # The step runs with the exit on error off in this shell: a subshell that is the left
    # side of `||` or the condition of `if` would ignore its own `set -e`, and a step with
    # several commands would then end with the code of the last one.
    set +e
    (
      cd "$root" || exit 1
      set -e
      "$function_name"
    ) >"$log" 2>&1
    code=$?
    set -e
  seconds=$(($(date +%s) - started))
  case "$code" in
    0)
      printf 'PASS\t%s\t%ss\t\n' "$name" "$seconds" >>"$summary"
      if [ "$cacheable" -eq 1 ]; then
        cycle_tool cycle_result.py put --tree "$tree" --step "$name" --status PASS --seconds "$seconds" --scope "$step_scope" || true
      fi
      ;;
77)
      reason="$(cat "$skip_file" 2>/dev/null || echo skipped)"
      printf 'SKIP\t%s\t%ss\t%s\n' "$name" "$seconds" "$reason" >>"$summary"
      ;;
    *)
      printf 'FAIL\t%s\t%ss\texit code %s, the last lines of the log follow the summary\n' "$name" "$seconds" "$code" >>"$summary"
      failed=$((failed + 1))
      failed_names="$failed_names $name"
      ;;
  esac
  cycle_rm "$skip_file"
done

printf '\n'
cat "$summary"
while IFS=$'\t' read -r status step _seconds _reason; do
  if [ "$status" = FAIL ]; then
    printf '\n[run-all] last lines of the log of %s:\n' "$step"
    tail -n 15 "$out/$step.log" | sed 's/^/  /'
  fi
done <"$summary"
if [ "$failed" -eq 0 ]; then result=0; else result=1; fi
printf '%s\n' "$result" >"$out/exit-code.txt"
cycle_prune_target
elapsed=$(($(date +%s) - started_at))
disk_after="$(cycle_disk_line "$target_dir")"
# The last lines are the ones that danaco-git-test shows for this script (the last five
# lines of the output): the disk, the budget, the failed steps and the exit code.
printf '\n[run-all] disk before: %s; after: %s\n' "$disk_before" "$disk_after"
printf '[run-all] '
if [ "$scope" = changed ]; then
  cycle_budget_text "$elapsed" "$cycle_budget_changed_check" "check of the change"
else
  cycle_budget_text "$elapsed" "$cycle_budget_full_check" "full check"
fi
printf '\n[run-all] failed steps:%s\n' "${failed_names:- none}"
printf '[run-all] %s step(s) failed; exit code %s\n' "$failed" "$result"
exit "$result"

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
