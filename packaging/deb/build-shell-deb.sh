#!/bin/sh
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           packaging/deb/build-shell-deb.sh
# Responsibility:   Builds the Debian package nurt-shell that makes nurt the system shells sh, bash, rbash and dash.
# Dependencies:     dpkg-deb
# Author:           Danaco Official
# Version:          0.1.10, 2026-12-07
# License:          see the LICENSE file or https://www.danaco-group.pl

# Builds the Debian package nurt-shell. The package holds the symbolic links
# /usr/bin/sh, /usr/bin/bash, /usr/bin/rbash and /usr/bin/dash to nurt, lists
# them in /etc/shells, and replaces the packages bash and dash, so that the
# system and its maintainer scripts run on the interpreter built into nurt.
#
# Usage:
#   build-shell-deb.sh --version VERSION --arch amd64|arm64 --output DIR
#
# VERSION is the version of the package nurt that the new package depends on.
# SOURCE_DATE_EPOCH must be set. The package is not part of build-deb.sh: it
# changes the shells of the system and is installed on purpose.

set -eu
umask 022

here=$(cd "$(dirname "$0")" && pwd)

maintainer="Danaco Official <support@danaco-group.pl>"
homepage="https://nurt.danaco-group.pl"

usage() {
    echo "usage: build-shell-deb.sh --version VERSION --arch amd64|arm64 --output DIR" >&2
    exit 2
}

fail() {
    echo "build-shell-deb.sh: $*" >&2
    exit 1
}

version=
arch=
output=
while [ $# -gt 0 ]; do
    [ $# -ge 2 ] || usage
    case $1 in
        --version) version="$2" ;;
        --arch) arch="$2" ;;
        --output) output="$2" ;;
        *) usage ;;
    esac
    shift 2
done
[ -n "$version" ] && [ -n "$arch" ] && [ -n "$output" ] || usage
[ -n "${SOURCE_DATE_EPOCH:-}" ] || fail "SOURCE_DATE_EPOCH is not set"
command -v dpkg-deb >/dev/null 2>&1 || fail "dpkg-deb is not installed"

case $arch in
    amd64 | arm64) ;;
    *) fail "unsupported architecture: $arch" ;;
esac

case $version in
    *-*) deb_version=$(printf '%s' "$version" | sed 's/-/~/') ;;
    *) deb_version="$version" ;;
esac

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
trap 'exit 1' INT TERM

date_rfc=$(date -u -d "@$SOURCE_DATE_EPOCH" -R)
dir=$work/pkg/nurt-shell
mkdir -p "$dir/usr/bin" "$dir/DEBIAN" "$dir/usr/share/doc/nurt-shell"
for name in sh bash rbash dash; do
    ln -s nurt "$dir/usr/bin/$name"
done
install -m 644 "$here/copyright" "$dir/usr/share/doc/nurt-shell/copyright"
{
    printf 'nurt-shell (%s) stable; urgency=medium\n\n' "$deb_version"
    printf '  * Release %s. Changes are listed in CHANGELOG.md of the source tree.\n\n' "$version"
    printf ' -- %s  %s\n' "$maintainer" "$date_rfc"
} | gzip -9n >"$dir/usr/share/doc/nurt-shell/changelog.gz"
chmod 644 "$dir/usr/share/doc/nurt-shell/changelog.gz"

size=$(du -sk --exclude=DEBIAN "$dir" | cut -f1)
{
    printf 'Package: nurt-shell\n'
    printf 'Source: nurt\n'
    printf 'Version: %s\n' "$deb_version"
    printf 'Architecture: %s\n' "$arch"
    printf 'Maintainer: %s\n' "$maintainer"
    printf 'Installed-Size: %s\n' "$size"
    printf 'Section: shells\n'
    printf 'Priority: required\n'
    printf 'Essential: yes\n'
    printf 'Multi-Arch: foreign\n'
    printf 'Pre-Depends: nurt (= %s)\n' "$deb_version"
    printf 'Provides: bash, dash, sh\n'
    printf 'Conflicts: bash, dash\n'
    printf 'Replaces: bash, dash\n'
    printf 'Description: Danaco Nurt as the system shells sh, bash, rbash and dash\n'
    printf ' The package links /usr/bin/sh, /usr/bin/bash, /usr/bin/rbash and\n'
    printf ' /usr/bin/dash to nurt, which runs the POSIX sh and bash interpreter built\n'
    printf ' into it. It replaces the packages bash and dash and lists the shells in\n'
    printf ' /etc/shells.\n'
    printf 'Homepage: %s\n' "$homepage"
} >"$dir/DEBIAN/control"
chmod 644 "$dir/DEBIAN/control"
install -m 755 "$here/shell-postinst" "$dir/DEBIAN/postinst"
install -m 755 "$here/shell-postrm" "$dir/DEBIAN/postrm"

mkdir -p "$output"
find "$dir" -depth -exec touch -h -d "@$SOURCE_DATE_EPOCH" {} +
dpkg-deb --root-owner-group -Zxz --build "$dir" "$output/nurt-shell_${deb_version}_${arch}.deb" >/dev/null
printf '%s\n' "$output/nurt-shell_${deb_version}_${arch}.deb"

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
