#!/usr/bin/env bash
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tools/ci/native-admin-vm.sh
# Responsibility:   Runs the tests of the native administration interfaces on a disposable Debian machine.
# Dependencies:     none
# Author:           Danaco Official
# Version:          0.1.10, 2026-12-08
# License:          see the LICENSE file or https://www.danaco-group.pl

set -euo pipefail

#
# Runs the tests of the native administration interfaces (system calls,
# netlink and D-Bus) of the crate nurt-sys on a disposable Debian 13 machine.
#
# The tests change the machine: kernel parameters, mounts, kernel modules,
# routes, name servers, the time zone, network time and the shutdown schedule.
# Run the script only on a machine that is thrown away after the test.
#
# Usage: sudo tools/ci/native-admin-vm.sh <repository> <target-directory>
#   <repository>        the checkout of danaco-nurt on the branch under test;
#   <target-directory>  the directory of the build output of cargo.
#
# Steps:
#   1. installs the build tools, systemd-resolved, kmod and iproute2;
#   2. creates the dummy interface nurt_test0 with an address and the directory
#      that the mount test uses;
#   3. builds the test binary of the crate with the user's cargo and finds it;
#   4. runs the unit tests of the crate without privileges (a normal run);
#   5. runs the ignored tests of tests/admin_native_root.rs as root with PATH
#      pointing to an empty directory, so that any program started by a
#      command ends it with E_EXTERNAL_MISSING;
#   6. runs the earlier ignored tests of tests/admin_root.rs, which exercise
#      the same commands with the programs on PATH, to compare the results;
#   7. removes the interface and the directories.
#
# The exit code is 0 only when every step succeeded.

if [ "$#" -ne 2 ]; then
  echo "usage: $0 <repository> <target-directory>" >&2
  exit 2
fi
if [ "$(id -u)" -ne 0 ]; then
  echo "run as root on the disposable machine" >&2
  exit 2
fi

repository=$1
target=$2
link=nurt_test0
workdir=$(mktemp -d /tmp/nurt-native-admin.XXXXXX)
empty="$workdir/empty-path"
mountpoint="$workdir/mnt"
mkdir -p "$empty" "$mountpoint"

cleanup() {
  ip link delete "$link" 2>/dev/null || true
  umount "$mountpoint" 2>/dev/null || true
  rm -rf "$workdir"
}
trap cleanup EXIT

export DEBIAN_FRONTEND=noninteractive
apt-get update -qq
apt-get install -y -qq build-essential pkg-config curl ca-certificates \
  iproute2 kmod systemd systemd-resolved systemd-timesyncd dbus >/dev/null

systemctl enable --now dbus systemd-resolved >/dev/null 2>&1 || true

ip link add "$link" type dummy
ip addr add 192.0.2.2/24 dev "$link"
ip link set "$link" up

cd "$repository"
cargo build -p nurt-sys --locked --tests --target-dir "$target"

binary=$(
  find "$target/debug/deps" -maxdepth 1 -type f -name 'admin_native_root-*' \
    ! -name '*.d' -perm -u+x -printf '%T@ %p\n' | sort -rn | head -n 1 | cut -d' ' -f2-
)
if [ -z "$binary" ]; then
  echo "the test binary admin_native_root was not built" >&2
  exit 1
fi

echo "== unit tests without privileges"
cargo test -p nurt-sys --locked --lib --target-dir "$target" admin::

echo "== native tests as root, no program on PATH"
NURT_TEST_LINK="$link" NURT_TEST_MOUNT="$mountpoint" PATH="$empty" \
  "$binary" --ignored --test-threads=1 --nocapture

echo "== earlier tests as root, programs on PATH"
cargo test -p nurt-sys --locked --test admin_root --target-dir "$target" \
  -- --ignored --test-threads=1

echo "== all steps passed"

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
