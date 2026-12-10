#!/usr/bin/env bash
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tests/acceptance/linux/prepare.sh
# Responsibility:   Prepares a Debian 13 machine for the clean-machine acceptance.
# Dependencies:     bash, sudo, apt-get, tar
# Author:           Danaco Official
# Version:          0.1.10, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl
#
# Prepares a disposable Debian 13 machine for the scenarios of ps.sh and
# node.sh: removes Node.js, npm and PowerShell when they are installed,
# unpacks the release archive to /opt/nurt and links nurt and the names of
# the compatibility interpreters (pwsh, powershell, node, npm, npx) into
# /usr/local/bin. The names sh and bash of the archive are not linked, so the
# shell of the system stays the shell of Debian.
#
# Usage:
#
#   sudo tests/acceptance/linux/prepare.sh <nurt-VERSION-x86_64-unknown-linux-gnu.tar.gz>
#
# Exit code 0 means that the machine is ready: none of the removed programs is
# left in PATH and `nurt --version` runs.

set -euo pipefail

archive="${1:?usage: prepare.sh <archive.tar.gz>}"
if [ "$(id -u)" -ne 0 ]; then
  echo "prepare.sh: run as root (sudo)" >&2
  exit 2
fi

export DEBIAN_FRONTEND=noninteractive
for package in nodejs npm powershell; do
  if dpkg -s "$package" > /dev/null 2>&1; then
    apt-get purge -y -qq "$package" > /dev/null
  fi
done
apt-get autoremove -y -qq > /dev/null

rm -rf /opt/nurt
mkdir -p /opt/nurt
tar -xzf "$archive" -C /opt/nurt --strip-components=1
for name in nurt pwsh powershell node npm npx; do
  ln -sf /opt/nurt/nurt "/usr/local/bin/$name"
done

hash -r
for name in node npm npx pwsh; do
  target="$(readlink -f "$(command -v "$name")")"
  if [ "$target" != /opt/nurt/nurt ]; then
    echo "prepare.sh: $name resolves to $target, not to nurt" >&2
    exit 1
  fi
done
/usr/local/bin/nurt --version

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
