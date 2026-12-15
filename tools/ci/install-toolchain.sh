#!/usr/bin/env bash
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tools/ci/install-toolchain.sh
# Responsibility:   Installs the toolchain of rust-toolchain.toml, repeating the download after a network failure.
# Dependencies:     rustup
# Author:           Danaco Official
# Version:          0.1.11, 2026-12-15
# License:          see the LICENSE file or https://www.danaco-group.pl

#
# Runs `rustup toolchain install` for the toolchain of rust-toolchain.toml.
# A hosted runner sometimes cannot resolve or reach static.rust-lang.org for a
# moment; the installation is then repeated up to NURT_TOOLCHAIN_ATTEMPTS
# times (default 5), with a pause of 15, 30, 45 and 60 seconds between the
# attempts. The active toolchain is printed at the end.
#
# Usage: tools/ci/install-toolchain.sh
#
# Exit codes: 0 the toolchain is installed; 1 every attempt failed.

set -euo pipefail

attempts=${NURT_TOOLCHAIN_ATTEMPTS:-5}
attempt=1
until rustup toolchain install; do
  if [ "$attempt" -ge "$attempts" ]; then
    echo "install-toolchain: rustup failed $attempts times" >&2
    exit 1
  fi
  pause=$((attempt * 15))
  echo "install-toolchain: rustup failed (attempt $attempt of $attempts); next attempt in $pause s" >&2
  sleep "$pause"
  attempt=$((attempt + 1))
done
rustup show active-toolchain
