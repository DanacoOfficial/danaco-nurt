#!/bin/sh
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tests/shcompat/integration/dpkg-scripts.sh
# Responsibility:   Scenario: the maintainer scripts of installed Debian packages parse under the interpreter.
# Dependencies:     common.sh, dpkg
# Author:           Danaco Official
# Version:          0.1.10, 2026-12-07
# License:          see the LICENSE file or https://www.danaco-group.pl

#
# Runs the interpreter with -n (read the commands, do not run them) on every
# preinst, postinst, prerm, postrm and config script of the installed packages
# in /var/lib/dpkg/info, in the dialect of the interpreter line of the script.
# A script that dash or bash accepts and the interpreter rejects fails the
# scenario, and so does a script that the interpreter accepts and the reference
# rejects.
#
# Environment: NURT (required), WORKDIR (optional), DPKG_INFO (default
# /var/lib/dpkg/info).

substitution_1=$(dirname "$0")
. "${substitution_1}/common.sh"

info=${DPKG_INFO:-/var/lib/dpkg/info}
[ -d "$info" ] || skip "$info does not exist"

files=$(find "$info" -type f \( -name '*.postinst' -o -name '*.preinst' -o -name '*.prerm' \
  -o -name '*.postrm' -o -name '*.config' \) | sort)
[ -n "$files" ] || skip "no maintainer scripts in $info"

# shellcheck disable=SC2086
check_syntax "$files"
finish

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
