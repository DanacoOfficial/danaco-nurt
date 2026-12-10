#!/usr/bin/env bash
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tools/shcompat/fetch-oils.sh
# Responsibility:   Downloads the pinned revision of the Oils spec tests and verifies its checksum.
# Dependencies:     curl or wget, sha256sum, tar
# Author:           Danaco Official
# Version:          0.1.10, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl

#
# Downloads the spec tests of the Oils project (license: Apache-2.0) in the
# revision that the conformance report of nurt-shcompat was measured with.
#
# Usage:
#   fetch-oils.sh DIRECTORY
#
# DIRECTORY must not exist or must be empty. After the run it contains the tree
# of the pinned revision: spec/*.test.sh, spec/bin, test/spec-common.sh and
# LICENSE.txt. The archive is verified against the SHA-256 value below before it
# is unpacked; a different value stops the script.
#
# Environment:
#   NURT_OILS_ARCHIVE  path of an archive that was downloaded earlier (skips the
#                      download, the checksum is still verified)
#
# Exit status: 0 success, 1 download or checksum failure, 2 usage error.

set -eu

readonly OILS_REVISION="d114978ca467143f171a835cbcbe8ab6ccc009a7"
readonly OILS_SHA256="08ee1e0f8160288f9e9e8ee7816128ab6b3498276775baa9d3ba9cca2f002022"
readonly OILS_URL="https://github.com/oils-for-unix/oils/archive/${OILS_REVISION}.tar.gz"

fail() {
  printf 'fetch-oils: %s\n' "$1" >&2
  exit "${2:-1}"
}

[ "$#" -eq 1 ] || fail "usage: fetch-oils.sh DIRECTORY" 2
target=$1
if [ -e "$target" ]; then
  [ -d "$target" ] || fail "$target is not a directory" 2
  substitution_1=$(ls -A "$target") || true
  if [ -n "${substitution_1}" ]; then
    fail "$target is not empty" 2
  fi
else
  mkdir -p "$target"
fi

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
archive="$work/oils.tar.gz"

if [ -n "${NURT_OILS_ARCHIVE:-}" ]; then
  cp "$NURT_OILS_ARCHIVE" "$archive"
elif command -v curl >/dev/null 2>&1; then
  curl --fail --silent --show-error --location --max-time 600 --output "$archive" "$OILS_URL" ||
    fail "download of $OILS_URL failed"
elif command -v wget >/dev/null 2>&1; then
  wget --quiet --timeout=600 --output-document="$archive" "$OILS_URL" ||
    fail "download of $OILS_URL failed"
else
  fail "neither curl nor wget is available"
fi

actual=$(sha256sum "$archive" | cut -d ' ' -f 1)
if [ "$actual" != "$OILS_SHA256" ]; then
  fail "checksum mismatch: expected $OILS_SHA256, got $actual"
fi

tar -xzf "$archive" -C "$target" --strip-components=1 \
  --wildcards '*/spec' '*/test/spec-common.sh' '*/test/spec_lib.py' '*/LICENSE.txt' ||
  fail "unpacking of the archive failed"

[ -f "$target/LICENSE.txt" ] || fail "the archive has no LICENSE.txt"
grep -q 'Apache License' "$target/LICENSE.txt" || fail "LICENSE.txt is not the Apache License"

printf 'fetch-oils: revision %s unpacked into %s\n' "$OILS_REVISION" "$target"

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
