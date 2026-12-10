#!/bin/sh
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tests/shcompat/integration/initramfs-tools.sh
# Responsibility:   Scenario: the scripts of initramfs-tools run under the interpreter.
# Dependencies:     common.sh, initramfs-tools
# Author:           Danaco Official
# Version:          0.1.10, 2026-12-07
# License:          see the LICENSE file or https://www.danaco-group.pl

#
# Checks the syntax of every script of initramfs-tools (the init script, the
# hooks, the boot scripts, mkinitramfs and update-initramfs) with the
# interpreter. When the scenario runs as root and a kernel is installed, it also
# builds an image with mkinitramfs under the interpreter and under dash and
# compares the lists of files of both images.
#
# Environment: NURT (required), WORKDIR (optional).

substitution_1=$(dirname "$0")
. "${substitution_1}/common.sh"

base=/usr/share/initramfs-tools
[ -d "$base" ] || skip "initramfs-tools is not installed"

files=$(find "$base" /etc/initramfs-tools /usr/sbin/mkinitramfs /usr/sbin/update-initramfs \
  /usr/sbin/mkinitramfs-kpkg -type f 2>/dev/null | sort)
# shellcheck disable=SC2086
check_syntax "$files"

if [ "$(id -u)" -ne 0 ] || [ ! -x /usr/sbin/mkinitramfs ] || ! command -v lsinitramfs >/dev/null 2>&1; then
  note "image build skipped (needs root, mkinitramfs and lsinitramfs)"
  finish
fi

kernel=$(find /lib/modules -mindepth 1 -maxdepth 1 ! -name '.*' -printf '%f\n' 2>/dev/null | sort -V | tail -n 1)
[ -n "$kernel" ] || { note "image build skipped (no kernel modules installed)"; finish; }

reference=$(command -v dash || true)
"$NURT" sh /usr/sbin/mkinitramfs -o "$WORKDIR/nurt.img" "$kernel" >"$WORKDIR/nurt.log" 2>&1 ||
  substitution_2=$(tail -n 1 "$WORKDIR/nurt.log")
  failure "mkinitramfs under the interpreter failed: ${substitution_2}"

if [ -s "$WORKDIR/nurt.img" ]; then
  lsinitramfs "$WORKDIR/nurt.img" | sort >"$WORKDIR/nurt.list"
  grep -q '^init$' "$WORKDIR/nurt.list" || failure "the image has no init script"
  grep -q '^\(usr/\)\?bin/sh$' "$WORKDIR/nurt.list" || failure "the image has no /bin/sh"
fi

if [ -n "$reference" ]; then
  "$reference" /usr/sbin/mkinitramfs -o "$WORKDIR/dash.img" "$kernel" >"$WORKDIR/dash.log" 2>&1 ||
    note "the reference build failed; the lists are not compared"
  if [ -s "$WORKDIR/dash.img" ] && [ -s "$WORKDIR/nurt.list" ]; then
    lsinitramfs "$WORKDIR/dash.img" | sort >"$WORKDIR/dash.list"
    if ! diff -q "$WORKDIR/dash.list" "$WORKDIR/nurt.list" >/dev/null; then
      substitution_3=$(diff "$WORKDIR/dash.list" "$WORKDIR/nurt.list" | head -n 5 | tr '\n' ' ')
      failure "the file lists of the images differ: ${substitution_3}"
    fi
  fi
fi

finish

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
