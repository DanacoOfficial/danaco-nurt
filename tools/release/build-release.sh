#!/usr/bin/env bash
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tools/release/build-release.sh
# Responsibility:   Builds the archives of the executable and of nurt-lib for every target and writes their checksums.
# Dependencies:     none
# Author:           Danaco Official
# Version:          0.1.13, 2026-12-18
# License:          see the LICENSE file or https://www.danaco-group.pl

set -euo pipefail

#
# Release build.
#
# Builds the executable and the C library nurt-lib for Linux x86_64 and aarch64
# (glibc and musl) and Windows (x86_64 and aarch64 MSVC, cross-built with
# cargo-xwin), generates the manual pages, the shell
# completions and the documentation site, assembles the program archive and the
# archive of nurt-lib of every target with packaging/release/pack.py (the
# library of a musl target is the static library libnurt.a without the debug
# information and the embedded bitcode), builds the Windows setup wizard of every
# Windows target around the program archive of that target
# (nurt-<version>-<target>-setup.exe), writes checksums.txt, optionally signs it,
# and, for the target of the host only, runs the executable of its archive and
# builds and runs examples/c/hello.c against the library archive.
#
# The Linux targets that are not built with the C compiler of the host are built
# with zig cc: the scripts packaging/release/zig-cc-*.sh and zig-ar.sh set the
# target of zig and drop the options of rustc and of the cc crate that zig
# rejects. The script sets CC_<target>, AR_<target>, CFLAGS_<target>=
# -fno-sanitize=undefined and, for aarch64, CARGO_TARGET_<TARGET>_LINKER, unless
# the caller has set them.
#
# Release mode and build mode. A run with --sign or --codesign is a release and
# builds the full set of targets: Linux gnu and musl for x86_64 and aarch64, and
# Windows for x86_64 and aarch64. Before anything is built, the script checks
# that the Rust standard library of every target is installed
# (rustup target list --installed), that zig, cargo-xwin, the resource compiler
# and clang of the Windows targets and llvm-objcopy are available, and stops at
# once, listing everything that is missing together with the commands that fix
# it (rustup target add ..., the RUSTUP_HOME that was searched). A release never
# skips a target silently, and --no-windows, NURT_RELEASE_MUSL=0 and
# NURT_RELEASE_AARCH64=0 are errors in a release. A run without --sign and
# --codesign is a build: the musl and aarch64 Linux targets are built when the
# environment allows it (auto) and are logged as skipped otherwise, and the
# targets that are built are checked before the first one is built.
#
# The archive for macOS is not built by this script. The workflow release.yml
# builds it on a macOS runner (nurt-<version>-<target>.tar.gz and
# nurt-lib-<version>-<target>.tar.gz for x86_64-apple-darwin and
# aarch64-apple-darwin); tools/release/README.md describes how these archives
# join the output directory of this script and checksums.txt.
#
# The setup wizard (packaging/windows-installer, its own Cargo.lock, outside the
# workspace) embeds the program archive of its target. The script passes the
# archive in NURT_SETUP_PAYLOAD and the sum that sha256sum reports for it in
# NURT_SETUP_PAYLOAD_SHA256, so that the archive in checksums.txt and the
# archive in the wizard are the same file. The version of the package nurt-setup
# must equal <version>; the script stops when it does not.
#
# Usage:
#
#   tools/release/build-release.sh <version> <output-dir>
#       [--sign <gnupg-home> <key-id>] [--codesign <p12-file> <password-file>]
#       [--release] [--no-windows] [--no-setup] [--keep-output] [--preflight]
#
#   --sign         sign checksums.txt with the key <key-id> of the GnuPG home
#                  <gnupg-home> (checksums.txt.asc) and verify the signature
#   --codesign     sign nurt.exe before it is packed and every setup wizard
#                  after it is built with Authenticode (osslsigncode), using
#                  the PKCS#12 file <p12-file> and the password that the file
#                  <password-file> holds
#   --release      build a release and sign it with the signing configuration of
#                  the account, so that no key is named in the command: the file
#                  $NURT_RELEASE_SIGNING_CONFIG, default
#                  ~/.config/danaco-nurt/release-signing.conf, holds lines KEY=VALUE
#                  (paths and identifiers, never the content of a key):
#                  GNUPGHOME and SIGNING_KEY_ID (checksums.txt.asc), CODESIGN_P12 and
#                  CODESIGN_PASSWORD_FILE (Authenticode); a pair is used when it is
#                  complete, and --sign and --codesign given in the same command
#                  replace the pair of the file
#   --preflight    check the toolchain, the tools and the signing options and end
#                  without building anything; the release command runs it first
#   --no-windows   skip the Windows targets (and so the setup wizards); not
#                  allowed with --sign or --codesign
#   --no-setup     build the Windows archives but not the setup wizards
#   --keep-output  keep the output directory; without it the script prints the
#                  summary (the time of every step, the artifacts with their
#                  sizes and the checksums, the step that failed) and then
#                  removes the output directory, also after an error or an
#                  interrupt; the release command keeps the directory until the
#                  artifacts are published
#
# Environment (all optional):
#
#   NURT_RELEASE_MUSL   auto (default), 1 or 0: build the musl target of x86_64
#                       (build mode, auto: when the target is installed; a
#                       release always builds it and rejects 0)
#   NURT_RELEASE_PARALLEL  auto (default) or 1: build the targets at the same time
#                       (the Linux targets one process each, the Windows targets
#                       one after another); 0: one after another
#   NURT_RELEASE_AARCH64  auto (default), 1 or 0: build the aarch64 Linux
#                       targets (glibc and musl); build mode, auto: needs both
#                       installed targets and zig; a release always builds
#                       them and rejects 0
#   RUSTUP_HOME, RUSTUP_TOOLCHAIN  select the toolchain whose installed targets
#                       are checked and used (as for rustup)
#   ZIG                 the zig executable of the zig cc wrappers; zig when unset
#   NURT_MSVC_CLANG     the clang executable of the MSVC wrappers of
#                       packaging/release/msvc-clang; /usr/bin/clang when unset,
#                       or the newest /usr/bin/clang-<major> when that is missing
#   NURT_RC             the resource compiler of nurt.exe and of the setup wizard
#                       (a Windows target is built with NURT_REQUIRE_RESOURCES=1,
#                       so without a compiler the build stops); when unset
#                       and neither llvm-rc nor rc is in PATH, the llvm-rc next
#                       to the clang of NURT_MSVC_CLANG
#   NURT_OSSLSIGNCODE   the osslsigncode executable of --codesign;
#                       osslsigncode when unset
#   SOURCE_DATE_EPOCH   time of the archive entries; the commit time of HEAD
#                       when unset
#   CARGO_TARGET_DIR    build directory; the target directory of the workspace
#                       when unset
#   NURT_MIN_FREE_GIB, NURT_TARGET_LIMIT_GIB  least free space of the disk
#                       before the build and size limit of the build directory
#                       in GiB (150 each); see tools/release/cycle-lib.sh
#
# The output directory receives the archives, the setup wizards, checksums.txt
# and, with --sign, checksums.txt.asc. The directory must not exist or must be
# empty. Exit code 0 means that every step succeeded.
#
# The password file of --codesign is read by osslsigncode only; its content is
# neither printed nor passed in an argument. The time stamp of a signature comes
# from the first of three servers that answers (RFC 3161); when none answers,
# the files are signed without a time stamp and the script says so.

LINUX_GNU=x86_64-unknown-linux-gnu
LINUX_MUSL=x86_64-unknown-linux-musl
LINUX_AARCH64_GNU=aarch64-unknown-linux-gnu
LINUX_AARCH64_MUSL=aarch64-unknown-linux-musl
WINDOWS=x86_64-pc-windows-msvc
WINDOWS_ARM=aarch64-pc-windows-msvc

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cycle_name=build-release
# shellcheck source=tools/release/cycle-lib.sh
. "$root/tools/release/cycle-lib.sh"

# The clang of the MSVC wrappers, exported as NURT_MSVC_CLANG for the wrappers, the
# preflight and the resource compiler: the value of the caller, otherwise clang of
# PATH, otherwise the newest versioned clang-<major> of PATH (Debian installs
# clang-21 without the link clang).
if [ -z "${NURT_MSVC_CLANG:-}" ]; then
  msvc_clang="$(command -v clang 2>/dev/null || true)"
  if [ -z "$msvc_clang" ]; then
    versioned_clang="$(compgen -c clang- | grep -E '^clang-[0-9]+$' | sort -u -t- -k2,2n | tail -n 1)"
    if [ -n "$versioned_clang" ]; then
      msvc_clang="$(command -v "$versioned_clang")"
    fi
  fi
  if [ -n "$msvc_clang" ]; then
    NURT_MSVC_CLANG="$msvc_clang"
    export NURT_MSVC_CLANG
  fi
fi

usage() {
  sed -n '/^# Usage:/,/^# The output/p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//' >&2
  exit 2
}

# Every message is a step of the run; the summary lists the steps with their times.
step_log=()
current_step="start"
log() {
  printf '[build-release] %s\n' "$*" >&2
  current_step="$*"
  step_log+=("$SECONDS|$*")
}
die() { printf '[build-release] error: %s\n' "$*" >&2; exit 1; }

version=""
output=""
sign=0
gnupg_home=""
key_id=""
windows=1
setup=1
keep_output=0
use_config=0
preflight_only=0
codesign=0
codesign_p12=""
codesign_pass=""

while [ $# -gt 0 ]; do
  case "$1" in
    --sign)
      [ $# -ge 3 ] || usage
      sign=1
      gnupg_home="$2"
      key_id="$3"
      shift 3
      ;;
    --codesign)
      [ $# -ge 3 ] || usage
      codesign=1
      codesign_p12="$2"
      codesign_pass="$3"
      shift 3
      ;;
    --no-windows) windows=0; shift ;;
    --no-setup) setup=0; shift ;;
    --keep-output) keep_output=1; shift ;;
    --release) use_config=1; shift ;;
    --preflight) preflight_only=1; shift ;;
    -h | --help) usage ;;
    -*) usage ;;
    *)
      if [ -z "$version" ]; then version="$1"
      elif [ -z "$output" ]; then output="$1"
      else usage
      fi
      shift
      ;;
  esac
done
[ -n "$version" ] && [ -n "$output" ] || usage

# Sets the signing options that the command line did not set from the signing
# configuration of the account (cycle_read_signing_config of cycle-lib.sh).
load_signing_config() {
  cycle_read_signing_config || die "$cycle_config_error"
  if [ -n "$cycle_sign_home" ] && [ "$sign" -eq 0 ]; then
    sign=1
    gnupg_home="$cycle_sign_home"
    key_id="$cycle_sign_id"
  fi
  if [ -n "$cycle_sign_p12" ] && [ "$codesign" -eq 0 ]; then
    codesign=1
    codesign_p12="$cycle_sign_p12"
    codesign_pass="$cycle_sign_pass_file"
  fi
}
if [ "$use_config" -eq 1 ]; then load_signing_config; fi
printf '%s' "$version" | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$' \
  || die "invalid version: $version"

substitution_1=$(ls -A "$output" 2>/dev/null) || true
if [ -e "$output" ] && [ -n "${substitution_1}" ]; then
  die "output directory is not empty: $output"
fi

# The Danaco certification authority and the names that every Authenticode
# signature of a release must carry.
root_ca="$root/packaging/release/danaco-root-ca.pem"
signer_certificate="$root/packaging/release/danaco-nurt-codesign.pem"
signer_name="Danaco Holding Group Sp. z o.o."
issuer_name="Danaco Holding Group Root CA"

# Checks before the build that the public certificate of the signer in the
# repository is issued by the Danaco authority, is valid and names the signer,
# so that a release is never signed with a certificate that Windows cannot trust.
check_codesign_certificates() {
  command -v openssl >/dev/null 2>&1 || die "--codesign needs openssl to check the certificates"
  [ -f "$root_ca" ] || die "missing the certification authority $root_ca"
  [ -f "$signer_certificate" ] || die "missing the signer certificate $signer_certificate"
  openssl verify -CAfile "$root_ca" "$signer_certificate" >/dev/null 2>&1 \
    || die "$signer_certificate is not issued by the authority $root_ca"
  openssl x509 -in "$signer_certificate" -noout -checkend 0 >/dev/null 2>&1 \
    || die "the signer certificate $signer_certificate has expired"
  openssl x509 -in "$signer_certificate" -noout -subject -nameopt RFC2253 | grep -qE "CN=${signer_name//./\\.}(,|\$)" \
    || die "the subject of $signer_certificate is not CN=$signer_name"
}

osslsigncode="${NURT_OSSLSIGNCODE:-osslsigncode}"
if [ "$codesign" -eq 1 ]; then
  [ -f "$codesign_p12" ] || die "the PKCS#12 file of --codesign does not exist: $codesign_p12"
  [ -f "$codesign_pass" ] || die "the password file of --codesign does not exist: $codesign_pass"
  command -v "$osslsigncode" >/dev/null 2>&1 || die "--codesign needs osslsigncode (set NURT_OSSLSIGNCODE)"
  check_codesign_certificates
fi

# The version of the package of the setup wizard. The preflight of the release command
# runs before its step version raises the version, so --preflight does not compare it.
setup_manifest="$root/packaging/windows-installer/Cargo.toml"
if [ "$windows" -eq 1 ] && [ "$setup" -eq 1 ] && [ "$preflight_only" -eq 0 ]; then
  setup_version="$(sed -n '/^\[package\]/,/^\[/{s/^version *= *"\([^"]*\)".*/\1/p}' "$setup_manifest" | head -n 1)"
  [ -n "$setup_version" ] || die "no version in $setup_manifest"
  [ "$setup_version" = "$version" ] \
    || die "the version of the package nurt-setup is $setup_version, not $version (packaging/windows-installer/Cargo.toml)"
fi

# Targets of the run. A release (--sign or --codesign) builds the full set; a
# build builds the targets that the environment allows and names the others.
release=0
if [ "$sign" -eq 1 ] || [ "$codesign" -eq 1 ]; then release=1; fi

host="$(rustc -vV | sed -n 's/^host: //p')"
zig_command="${ZIG:-zig}"
rustup_available=0
installed_targets=""
if command -v rustup >/dev/null 2>&1; then
  rustup_available=1
  installed_targets="$(rustup target list --installed 2>/dev/null || true)"
fi

target_installed() { printf '%s\n' "$installed_targets" | grep -qx "$1"; }

zig_available() { command -v "$zig_command" >/dev/null 2>&1; }

musl_mode="${NURT_RELEASE_MUSL:-auto}"
aarch64_mode="${NURT_RELEASE_AARCH64:-auto}"
case "$musl_mode" in auto | 1 | 0) ;; *) die "NURT_RELEASE_MUSL must be auto, 1 or 0" ;; esac
case "$aarch64_mode" in auto | 1 | 0) ;; *) die "NURT_RELEASE_AARCH64 must be auto, 1 or 0" ;; esac
if [ "$release" -eq 1 ]; then
  [ "$windows" -eq 1 ] \
    || die "a release (--sign or --codesign) builds the Windows targets; remove --no-windows"
  [ "$musl_mode" != 0 ] \
    || die "a release (--sign or --codesign) builds the musl target; remove NURT_RELEASE_MUSL=0"
  [ "$aarch64_mode" != 0 ] \
    || die "a release (--sign or --codesign) builds the aarch64 Linux targets; remove NURT_RELEASE_AARCH64=0"
  musl_mode=1
  aarch64_mode=1
fi

targets=("$LINUX_GNU")
skipped=()
case "$musl_mode" in
  1) targets+=("$LINUX_MUSL") ;;
  0) skipped+=("$LINUX_MUSL (NURT_RELEASE_MUSL=0)") ;;
  auto)
    if target_installed "$LINUX_MUSL"; then
      targets+=("$LINUX_MUSL")
    else
      skipped+=("$LINUX_MUSL (the Rust target is not installed)")
    fi
    ;;
esac
case "$aarch64_mode" in
  1) targets+=("$LINUX_AARCH64_GNU" "$LINUX_AARCH64_MUSL") ;;
  0) skipped+=("$LINUX_AARCH64_GNU and $LINUX_AARCH64_MUSL (NURT_RELEASE_AARCH64=0)") ;;
  auto)
    if target_installed "$LINUX_AARCH64_GNU" && target_installed "$LINUX_AARCH64_MUSL" && zig_available; then
      targets+=("$LINUX_AARCH64_GNU" "$LINUX_AARCH64_MUSL")
    else
      skipped+=("$LINUX_AARCH64_GNU and $LINUX_AARCH64_MUSL (both Rust targets and zig are needed)")
    fi
    ;;
esac
if [ "$windows" -eq 1 ]; then
  targets+=("$WINDOWS" "$WINDOWS_ARM")
else
  skipped+=("$WINDOWS and $WINDOWS_ARM (--no-windows)")
fi

# Prints the objcopy of LLVM, which reads the archives of every target:
# LLVM_OBJCOPY, llvm-objcopy in PATH, or rust-objcopy of the component
# llvm-tools of the toolchain.
llvm_objcopy() {
  local tool
  if [ -n "${LLVM_OBJCOPY:-}" ]; then echo "$LLVM_OBJCOPY"; return 0; fi
  if command -v llvm-objcopy >/dev/null 2>&1; then command -v llvm-objcopy; return 0; fi
  tool="$(rustc --print sysroot)/lib/rustlib/$host/bin/rust-objcopy"
  if [ -x "$tool" ]; then echo "$tool"; return 0; fi
  return 1
}

# Makes a resource compiler available to the build script of the setup wizard:
# NURT_RC, or llvm-rc or rc in PATH, or the llvm-rc next to the clang of the MSVC
# wrappers. Returns 1 when there is none.
resource_compiler_environment() {
  local clang_dir
  if [ -n "${NURT_RC:-}" ] || command -v llvm-rc >/dev/null 2>&1 || command -v rc >/dev/null 2>&1; then
    return 0
  fi
  clang_dir="$(dirname "${NURT_MSVC_CLANG:-/usr/bin/clang}")"
  if [ -x "$clang_dir/llvm-rc" ]; then
    export NURT_RC="$clang_dir/llvm-rc"
    return 0
  fi
  return 1
}

# Stops before anything is built when the toolchain cannot build every target of
# the run. It lists everything that is missing, with the commands that fix it,
# so that one run shows all the faults: the build of a target that lacks its
# Rust standard library otherwise fails after minutes, and a target that the
# environment cannot build would be left out without a word.
preflight() {
  local target missing=() needs_zig=0 problems=() fixes=() entry active
  if [ "$rustup_available" -eq 0 ]; then
    problems+=("rustup is not installed or is not in PATH, so the installed Rust targets cannot be checked")
    fixes+=("install rustup (https://rustup.rs), or put the rustup that holds the toolchain of the release in PATH")
  else
    for target in "${targets[@]}"; do
      target_installed "$target" || missing+=("$target")
    done
    if [ "${#missing[@]}" -gt 0 ]; then
      active="$(rustup show active-toolchain 2>/dev/null | head -n 1 | cut -d ' ' -f 1 || true)"
      problems+=("the Rust standard library of these targets is not installed: ${missing[*]}")
      fixes+=("rustup target add ${missing[*]}")
      fixes+=("the targets are looked up in RUSTUP_HOME=${RUSTUP_HOME:-${HOME:-~}/.rustup}, toolchain ${active:-unknown}; when the toolchain of the release is in another home, set RUSTUP_HOME (and RUSTUP_TOOLCHAIN) to it and run the script again")
    fi
  fi
  for target in "${targets[@]}"; do
    case "$target" in "$LINUX_AARCH64_GNU" | "$LINUX_AARCH64_MUSL") needs_zig=1 ;; esac
  done
  if [ "$release" -eq 1 ]; then needs_zig=1; fi
  if [ "$needs_zig" -eq 1 ] && ! zig_available; then
    problems+=("zig is not installed (ZIG=$zig_command): it builds the musl and aarch64 Linux targets")
    fixes+=("install zig (https://ziglang.org/download/) or set ZIG to its executable")
  fi
  if [ "$windows" -eq 1 ]; then
    if ! command -v cargo-xwin >/dev/null 2>&1; then
      problems+=("cargo-xwin is not installed: it builds the Windows targets")
      fixes+=("cargo install cargo-xwin --locked")
    fi
    if [ ! -x "${NURT_MSVC_CLANG:-/usr/bin/clang}" ]; then
      problems+=("clang for the Windows targets is not found at ${NURT_MSVC_CLANG:-/usr/bin/clang}")
      fixes+=("install clang and lld (for example apt-get install clang lld llvm) or set NURT_MSVC_CLANG to the clang executable")
    fi
    if ! resource_compiler_environment; then
      problems+=("no resource compiler for the Windows targets (NURT_RC, llvm-rc or rc)")
      fixes+=("install llvm (for example apt-get install llvm) or set NURT_RC to llvm-rc")
    fi
  fi
  for target in "${targets[@]}"; do
    case "$target" in
      *-linux-musl)
        if ! llvm_objcopy >/dev/null; then
          problems+=("llvm-objcopy is not found: it shrinks the static libraries of the musl targets")
          fixes+=("install llvm (for example apt-get install llvm), run rustup component add llvm-tools, or set LLVM_OBJCOPY")
        fi
        break
        ;;
    esac
  done
  if [ "$sign" -eq 1 ] && ! command -v gpg >/dev/null 2>&1; then
    problems+=("gpg is not installed: it signs checksums.txt (--sign)")
    fixes+=("install gnupg")
  fi
  if [ "${#problems[@]}" -gt 0 ]; then
    log "error: the build cannot start; ${#problems[@]} problem(s):"
    for entry in "${problems[@]}"; do log "  - $entry"; done
    log "fix:"
    for entry in "${fixes[@]}"; do log "  $entry"; done
    exit 1
  fi
}
preflight
if [ "$preflight_only" -eq 1 ]; then
  log "the preflight passed"
  exit 0
fi

mkdir -p "$output"
output="$(cd "$output" && pwd)"
work="$output/.work"
mkdir -p "$work"
# The work directory goes at the end of the run, also after an error, an interrupt or a
# termination; it is removed permanently, not to the trash.
cycle_remove_at_exit "$work"

# Prints the summary of the run when the script ends: the time of every step, the
# step that failed, the artifacts with their sizes, the checksums and the disk use.
# The artifacts are read from the output directory, which is removed right after
# the summary unless --keep-output was given.
summarize_build() {
  local index=0 count="${#step_log[@]}" entry next started file file_size
  printf '\n[build-release] summary: version %s, exit code %s\n' "$version" "$cycle_exit_code" >&2
  if [ "$cycle_exit_code" -ne 0 ]; then
    printf '[build-release] failed during: %s\n' "$current_step" >&2
  fi
  while [ "$index" -lt "$count" ]; do
    entry="${step_log[$index]}"
    started="${entry%%|*}"
    if [ "$((index + 1))" -lt "$count" ]; then
      next="${step_log[$((index + 1))]%%|*}"
    else
      next="$SECONDS"
    fi
    printf '[build-release]   %5ss  %s\n' "$((next - started))" "${entry#*|}" >&2
    index=$((index + 1))
  done
  for file in "$output"/*; do
    if [ -f "$file" ]; then
  file_size=$(stat -c %s "$file") || file_size=unknown
  printf '[build-release]   %12s bytes  %s\n' "$file_size" "${file##*/}" >&2
fi
  done
  if [ -f "$output/checksums.txt" ]; then
    printf '[build-release] checksums.txt:\n' >&2
    sed 's/^/[build-release]   /' "$output/checksums.txt" >&2
  fi
  printf '[build-release] ' >&2
  cycle_budget_text "$SECONDS" "$cycle_budget_release_build" "release build" >&2
  printf '\n[build-release] ' >&2
  cycle_disk_line "$target_dir" >&2
  printf '\n' >&2
}
target_dir=""
cycle_summarize_at_exit summarize_build
if [ "$keep_output" -eq 0 ]; then
  cycle_remove_at_exit "$output"
fi

cd "$root"

epoch="${SOURCE_DATE_EPOCH:-$(git log -1 --format=%ct HEAD)}"
export SOURCE_DATE_EPOCH="$epoch"
date_text="$(date -u -d "@$epoch" +%Y-%m-%d)"

target_dir="${CARGO_TARGET_DIR:-$(cargo metadata --no-deps --format-version 1 \
  | python3 -I -c 'import json, sys; print(json.load(sys.stdin)["target_directory"])')}"

# The free space of the disk is checked before the first target is built: below the
# minimum (NURT_MIN_FREE_GIB, default 150 GiB) the build directory is pruned inside,
# and when that does not suffice the script stops instead of filling the disk.
cycle_disk_guard "$target_dir"

log "version $version, targets: ${targets[*]}"
for entry in ${skipped[@]+"${skipped[@]}"}; do log "skipped target: $entry"; done

# Sets the variable $1 to $2 unless the caller has set it.
export_default() {
  if [ -z "${!1:-}" ]; then export "$1=$2"; fi
}

# Environment of the cargo build of a Linux target that is built with zig cc.
zig_environment() {
  local target="$1" wrapper="" linker=0 name upper
  case "$target" in
    "$LINUX_MUSL") wrapper=zig-cc-musl.sh ;;
    "$LINUX_AARCH64_GNU") wrapper=zig-cc-aarch64-linux-gnu.sh; linker=1 ;;
    "$LINUX_AARCH64_MUSL") wrapper=zig-cc-aarch64-linux-musl.sh; linker=1 ;;
    *) return 0 ;;
  esac
  if ! zig_available; then
    # The musl target of x86_64 can use another C compiler (musl-gcc).
    [ "$target" = "$LINUX_MUSL" ] && return 0
    die "zig is required to build $target (set ZIG)"
  fi
  export ZIG="$zig_command"
  name="${target//-/_}"
  upper="$(printf '%s' "$name" | tr '[:lower:]' '[:upper:]')"
  export_default "CC_$name" "$root/packaging/release/$wrapper"
  export_default "CFLAGS_$name" "-fno-sanitize=undefined"
  if [ "$linker" -eq 1 ]; then
    export_default "AR_$name" "$root/packaging/release/zig-ar.sh"
    export_default "CARGO_TARGET_${upper}_LINKER" "$root/packaging/release/$wrapper"
  fi
}

# Removes the link clang-cl of the cache of cargo-xwin when its target no longer
# exists. cargo-xwin links clang-cl to the clang that it finds first in PATH,
# the wrapper of packaging/release/msvc-clang of the working tree of the build;
# after that tree is removed the link is broken, and cargo-xwin fails with
# "Failed to setup clang-cl symlink ... File exists" instead of replacing it.
remove_stale_clang_cl_link() {
  local cache link
  cache="${XWIN_CACHE_DIR:-${XDG_CACHE_HOME:-$HOME/.cache}/cargo-xwin}"
  link="$cache/clang-cl"
  if [ -L "$link" ] && [ ! -e "$link" ]; then
  broken_target="$(readlink -- "$link")"
  echo "[build-release] removing the broken link $link -> $broken_target"
  rm -f "$link"
  fi
}

build_target() {
  case "$1" in
    "$WINDOWS" | "$WINDOWS_ARM")
      # The wrappers of packaging/release/msvc-clang translate the options
      # of cargo-xwin that clang (ring, aarch64 assembly) and clang-cl (aws-lc,
      # /FI with an absolute path) do not take from a Linux host. The icon, the
      # version information and the manifest of nurt.exe are required: a missing
      # resource compiler stops the build instead of producing a program without
      # them.
      resource_compiler_environment
      remove_stale_clang_cl_link
      PATH="$root/packaging/release/msvc-clang:$PATH" NURT_REQUIRE_RESOURCES=1 \
        cargo xwin build --release --locked --target "$1" -p nurt-cli
      # The library has its own profile (Cargo.toml, [profile.library]).
      PATH="$root/packaging/release/msvc-clang:$PATH" NURT_REQUIRE_RESOURCES=1 \
        cargo xwin build --profile library --locked --target "$1" -p nurt-ffi ;;
    *)
      zig_environment "$1"
      cargo build --release --locked --target "$1" -p nurt-cli
      cargo build --profile library --locked --target "$1" -p nurt-ffi ;;
  esac
}

library_file() {
  local dir="$target_dir/$1/library"
  case "$1" in
    *-windows-*) echo "$dir/nurt_ffi.dll" ;;
    *-apple-darwin) echo "$dir/libnurt_ffi.dylib" ;;
    *-linux-musl) echo "$dir/libnurt_ffi.a" ;;
    *) echo "$dir/libnurt_ffi.so" ;;
  esac
}

# Copies the static library $1 of a musl target to $2 without what a link does
# not use: the debug information and the LLVM bitcode that rustc embeds in every
# object for link-time optimization (the sections .llvmbc and .llvmcmd, more
# than half of the file). The symbol tables stay, so the exported functions of
# nurt.symbols remain defined.
shrink_static_library() {
  local source="$1" copy="$2" tool
  tool="$(llvm_objcopy)" || die "llvm-objcopy is required to shrink the static library (set LLVM_OBJCOPY)"
  cp "$source" "$copy"
  "$tool" --strip-debug --remove-section=.llvmbc --remove-section=.llvmcmd "$copy"
  substitution_2=$(stat -c %s "$source") || true
  substitution_3=$(stat -c %s "$copy") || true
  log "static library: ${substitution_2} bytes, shrunk to ${substitution_3} bytes"
}

# RFC 3161 servers of the time stamp of an Authenticode signature, in the order
# of preference.
timestamp_servers=(http://timestamp.digicert.com http://time.certum.pl http://timestamp.sectigo.com)
timestamp_server=""
codesign_ready=0

# Picks the first time stamp server that accepts a connection; sets
# timestamp_server, which stays empty when none does.
pick_timestamp_server() {
  local url
  if command -v curl >/dev/null 2>&1; then
    for url in "${timestamp_servers[@]}"; do
      if curl -sS -m 8 -o /dev/null "$url" 2>/dev/null; then
        timestamp_server="$url"
        log "time stamp server: $url"
        return 0
      fi
    done
  fi
  log "warning: no time stamp server answers; the files are signed without a time stamp"
}

# Prints the lines of the verification report $1 whose label is $2 (Subject or
# Issuer) and whose common name is $3. osslsigncode writes the names either as
# /C=PL/O=.../CN=name/... or as C=PL, O=..., CN=name, ...; both end the common
# name at a slash, a comma or the end of the line.
report_names() {
  local name
  name="$(printf '%s' "$3" | sed 's/[.[\*^$]/\\&/g')"
  grep -E "^[[:space:]]*$2[[:space:]]*:.*CN[[:space:]]*=[[:space:]]*$name([/,]|[[:space:]]*\$)" "$1" || true
}

# Checks the Authenticode signature of a file against the Danaco certification
# authority of the repository (packaging/release/danaco-root-ca.pem). Every
# failure stops the release: a missing signature, a chain that does not end at
# the Danaco authority, a signer other than the signer name, and a signer whose
# issuer is not the Danaco authority. Argument: file.
verify_signature() {
  local file="$1" report="$work/verify.log"
  if ! "$osslsigncode" verify -CAfile "$root_ca" -in "$file" >"$report" 2>&1; then
    cat "$report" >&2
    if grep -qiE 'no signature found|not signed' "$report" || ! grep -qi 'signature' "$report"; then
      die "the file has no Authenticode signature: $file"
    fi
    substitution_4=$(basename "$file") || true
    die "the signature of ${substitution_4} does not verify against $root_ca (the chain must end at $issuer_name)"
  fi
  substitution_5=$(report_names "$report" Subject "$signer_name") || true
  if [ -z "${substitution_5}" ]; then
    cat "$report" >&2
    substitution_6=$(basename "$file") || true
    die "the signer of ${substitution_6} is not CN=$signer_name"
  fi
  substitution_7=$(report_names "$report" Issuer "$issuer_name") || true
  if [ -z "${substitution_7}" ]; then
    cat "$report" >&2
    substitution_8=$(basename "$file") || true
    die "the chain of ${substitution_8} does not end at CN=$issuer_name"
  fi
  substitution_9=$(basename "$file") || true
  log "signature verified: ${substitution_9} (signer $signer_name, chain ends at $issuer_name)"
}

# Signs a file with Authenticode in place and verifies the signature. The
# password is read by osslsigncode from the password file; it is not an
# argument and no command line is logged. Argument: file.
sign_file() {
  local file="$1" signed="$1.signed" log_file="$work/osslsigncode.log"
  local arguments=(sign -pkcs12 "$codesign_p12" -readpass "$codesign_pass" -h sha256
    -n "Danaco Nurt" -i https://github.com/DanacoOfficial/danaco-nurt)
  if [ "$codesign_ready" -eq 0 ]; then
    pick_timestamp_server
    codesign_ready=1
  fi
  if [ -n "$timestamp_server" ]; then arguments+=(-ts "$timestamp_server"); fi
  substitution_10=$(basename "$file") || true
  log "sign ${substitution_10}"
  if ! "$osslsigncode" "${arguments[@]}" -in "$file" -out "$signed" >"$log_file" 2>&1; then
    cat "$log_file" >&2
    rm -f "$signed"
    substitution_11=$(basename "$file") || true
    die "osslsigncode failed to sign ${substitution_11}"
  fi
  mv -f "$signed" "$file"
  verify_signature "$file"
}

# Builds the setup wizard of a Windows target around the program archive of the
# target and copies it to the output directory. The wizard is built twice: first
# without the archive, as the uninstaller that the setup writes as
# uninstall.exe (signed before it is embedded), then with the archive and that
# uninstaller. The root of an installation then holds a small uninstaller
# instead of a second copy of the archive. Argument: target.
build_setup() {
  local target="$1" archive="$output/nurt-$version-$1.zip" sum built uninstaller
  [ -f "$archive" ] || die "missing $archive"
  sum="$(sha256sum "$archive" | cut -d ' ' -f 1)"
  resource_compiler_environment
  log "build the uninstaller of $target"
  # The wizard has its own Cargo.lock and is not a member of the workspace, so
  # the build directory is named here; the uninstaller has a directory of its own,
  # so that the two builds do not rebuild each other.
  env -u NURT_SETUP_PAYLOAD -u NURT_SETUP_PAYLOAD_SHA256 -u NURT_SETUP_UNINSTALLER \
    CARGO_TARGET_DIR="$target_dir/uninstaller" PATH="$root/packaging/release/msvc-clang:$PATH" \
    cargo xwin build --release --locked --manifest-path "$setup_manifest" --target "$target"
  built="$target_dir/uninstaller/$target/release/nurt-setup.exe"
  [ -f "$built" ] || die "missing $built"
  uninstaller="$work/uninstaller-$target.exe"
  cp "$built" "$uninstaller"
  if [ "$codesign" -eq 1 ]; then sign_file "$uninstaller"; fi
  log "build the setup wizard of $target"
  CARGO_TARGET_DIR="$target_dir" PATH="$root/packaging/release/msvc-clang:$PATH" \
    NURT_SETUP_PAYLOAD="$archive" NURT_SETUP_PAYLOAD_SHA256="$sum" \
    NURT_SETUP_UNINSTALLER="$uninstaller" \
    cargo xwin build --release --locked --manifest-path "$setup_manifest" --target "$target"
  built="$target_dir/$target/release/nurt-setup.exe"
  [ -f "$built" ] || die "missing $built"
  cp "$built" "$output/nurt-$version-$target-setup.exe"
  if [ "$codesign" -eq 1 ]; then sign_file "$output/nurt-$version-$target-setup.exe"; fi
}

log "documentation tools"
cargo build --release --locked -p nurt-docgen
docgen="$target_dir/release/nurt-docgen"
[ -x "$docgen" ] || die "missing $docgen"
"$docgen" man --root "$root" --out "$work/man" --date "$date_text" --version "$version"
"$docgen" completions --root "$root" --out "$work/completions"
"$docgen" site --root "$root" --out "$work/site" --version "$version"

# Builds the targets at the same time: the Linux targets one process each, the Windows
# targets one after another in one process (cargo-xwin fills its cache of the Windows
# SDK on the first use, which two processes must not do together). The final link of
# the program uses one core for minutes (lto thin, codegen-units 1), so the targets
# overlap there. The loop below builds every target again and finds it up to date,
# so the packing, the signing and the checks stay in the order of the targets. The
# logs of the builds are in the work directory; the last lines of a failed one are
# printed. NURT_RELEASE_PARALLEL=0 builds the targets one after another.
build_targets_in_parallel() {
  local target index status=0 pids=() names=() windows_chain=()
  mkdir -p "$work/build-logs"
  for target in "${targets[@]}"; do
    case "$target" in
      *-windows-*) windows_chain+=("$target") ;;
      *)
        build_target "$target" >"$work/build-logs/$target.log" 2>&1 &
        pids+=("$!")
        names+=("$target")
        ;;
    esac
  done
  if [ "${#windows_chain[@]}" -gt 0 ]; then
    build_windows_chain >"$work/build-logs/windows.log" 2>&1 &
    pids+=("$!")
    names+=(windows)
  fi
  for index in "${!pids[@]}"; do
    if ! wait "${pids[$index]}"; then
      status=1
      log "the build of ${names[$index]} failed; the last lines of its log:"
      tail -n 20 "$work/build-logs/${names[$index]}.log" >&2
    fi
  done
  [ "$status" -eq 0 ] || die "the parallel build failed"
}

# Builds the Windows targets of the run one after another.
build_windows_chain() {
  local target
  for target in "${targets[@]}"; do
    case "$target" in
      *-windows-*) build_target "$target" ;;
    esac
  done
}

parallel_mode="${NURT_RELEASE_PARALLEL:-auto}"
case "$parallel_mode" in auto | 1 | 0) ;; *) die "NURT_RELEASE_PARALLEL must be auto, 1 or 0" ;; esac
if [ "$parallel_mode" != 0 ] && [ "${#targets[@]}" -gt 1 ]; then
  log "build the targets in parallel: ${targets[*]}"
  build_targets_in_parallel
fi

for target in "${targets[@]}"; do
  log "build $target"
  build_target "$target"
  binary="$target_dir/$target/release/nurt"
  case "$target" in *-windows-*) binary="$binary.exe" ;; esac
  [ -f "$binary" ] || die "missing $binary"
  case "$target" in
    *-windows-*)
      if [ "$codesign" -eq 1 ]; then
        # The archive is packed from a signed copy, so that no file of the
        # output directory changes after its sum is computed.
        mkdir -p "$work/signed/$target"
        cp "$binary" "$work/signed/$target/nurt.exe"
        sign_file "$work/signed/$target/nurt.exe"
        binary="$work/signed/$target/nurt.exe"
      fi ;;
  esac
  library="$(library_file "$target")"
  [ -f "$library" ] || die "missing $library"
  case "$target" in
    *-linux-musl)
      mkdir -p "$work/library/$target"
      shrink_static_library "$library" "$work/library/$target/libnurt_ffi.a"
      library="$work/library/$target/libnurt_ffi.a"
      ;;
  esac
  library_args=(--library "$library")
  man_args=(--man "$work/man")
  case "$target" in *-windows-*) man_args=() ;; esac
  log "third-party notices $target"
  python3 -I "$root/tools/release/third_party_notices.py" --root "$root" --target "$target" \
    --output "$work/third-party/$target/program/THIRD-PARTY-NOTICES"
  python3 -I "$root/tools/release/third_party_notices.py" --root "$root" --target "$target" \
    --package nurt-ffi --output "$work/third-party/$target/library/THIRD-PARTY-NOTICES"
  log "pack $target"
  python3 -I "$root/packaging/release/pack.py" --root "$root" --version "$version" \
    --target "$target" --binary "$binary" "${library_args[@]}" "${man_args[@]}" \
    --completions "$work/completions" --site "$work/site" --output "$output" \
    --third-party "$work/third-party/$target/program/THIRD-PARTY-NOTICES" \
    --library-third-party "$work/third-party/$target/library/THIRD-PARTY-NOTICES"
  case "$target" in
    *-windows-*) if [ "$setup" -eq 1 ]; then build_setup "$target"; fi ;;
  esac
done

log "checksums"
(
  cd "$output"
  files=()
  for file in nurt-*.tar.gz nurt-*.zip nurt-*-setup.exe; do
    if [ -e "$file" ]; then files+=("$file"); fi
  done
  [ "${#files[@]}" -gt 0 ] || die "no archives were written"
  sha256sum "${files[@]}" > checksums.txt
  sha256sum --check --strict checksums.txt
)

log "size budget"
python3 -I "$root/tools/release/size_budget.py" archives "$output" --version "$version" \
  || die "an archive is over the size budget (tools/release/size-budget.json)"

if [ "$sign" -eq 1 ]; then
  log "sign checksums.txt"
  export GNUPGHOME="$gnupg_home"
  gpg --batch --yes --armor --detach-sign -u "$key_id" \
    --output "$output/checksums.txt.asc" "$output/checksums.txt"
  gpg --verify "$output/checksums.txt.asc" "$output/checksums.txt"
else
  log "signing skipped"
fi

# Runs the executable of the program archive of a target that the host runs.
# Argument: target.
run_executable() {
  local target="$1" run="$work/run/$1"
  mkdir -p "$run/account"
  tar -xzf "$output/nurt-$version-$target.tar.gz" -C "$run"
  local nurt="$run/nurt-$version-$target/nurt"
  [ -x "$nurt" ] || die "the archive has no executable $nurt"
  (
    cd "$run"
    export HOME="$run/account" XDG_STATE_HOME="$run/account/state" XDG_CONFIG_HOME="$run/account/config"
    export LD_LIBRARY_PATH="$run/nurt-$version-$target"
    "$nurt" version
    "$nurt" doctor
  )
}

# Builds examples/c/hello.c against the archive nurt-lib of a Linux target with
# the flags of its nurt.pc and runs the program. The musl library is static, so
# the program is linked with --static and the compiler of the musl target.
# Arguments: target, C compiler, extra compiler flags.
check_c_example() {
  local target="$1" compiler="$2" extra="$3" dir="$work/c-example/$1"
  local lib="$dir/nurt-lib-$version-$target" static=()
  command -v pkg-config >/dev/null || die "pkg-config is required for the C example"
  mkdir -p "$dir/lib"
  tar -xzf "$output/nurt-lib-$version-$target.tar.gz" -C "$dir"
  for name in libnurt.so.1 libnurt.a; do
    if [ -e "$lib/$name" ]; then ln -sf "$lib/$name" "$dir/lib/$name"; fi
  done
  if [ -e "$dir/lib/libnurt.so.1" ]; then ln -sf libnurt.so.1 "$dir/lib/libnurt.so"; fi
  case "$target" in *-linux-musl) static=(--static) ;; esac
  local flags compiler_words flag_words
flags="$(PKG_CONFIG_PATH="$lib" pkg-config --define-variable=libdir="$dir/lib" \
  --define-variable=includedir="$lib" "${static[@]}" --cflags --libs nurt)"
# The compiler, the extra flags and the flags of pkg-config are words of one
# command line; the paths hold no spaces.
read -r -a compiler_words <<<"$compiler $extra"
read -r -a flag_words <<<"$flags"
"${compiler_words[@]}" "$root/examples/c/hello.c" "${flag_words[@]}" -o "$dir/hello"
  LD_LIBRARY_PATH="$dir/lib" "$dir/hello" | tee "$dir/hello.out"
  grep -Eqx 'nurt [0-9]+\.[0-9]+\.[0-9]+.*' "$dir/hello.out" || die "the C example of $target printed no version"
}

# Only the target of the host is run: the executable of its archive, and the C
# example against its library archive. The static musl library of the host
# architecture is checked on an x86_64 Linux host as well, because the program
# linked with it is static.
host_target_built=0
for target in "${targets[@]}"; do
  if [ "$target" = "$host" ]; then
    host_target_built=1
    log "run the executable of the archive of $target"
    run_executable "$target"
    log "build and run the C example against the library of $target"
    check_c_example "$target" cc ""
  elif [ "$target" = "$LINUX_MUSL" ] && [ "$host" = "$LINUX_GNU" ]; then
    log "build and run the C example against the static library of $target"
    check_c_example "$target" "${CC_x86_64_unknown_linux_musl:-$root/packaging/release/zig-cc-musl.sh}" "-static"
  fi
done
if [ "$host_target_built" -eq 0 ]; then
  log "the host $host is not a target of this release: no executable was run"
fi

# The names in the output directory are the artifact names of this script.
# shellcheck disable=SC2012
substitution_12=$(ls "$output" | tr '\n' ' ') || true
log "done: ${substitution_12}"

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
