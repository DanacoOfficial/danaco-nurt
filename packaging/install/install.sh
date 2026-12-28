#!/bin/sh
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           packaging/install/install.sh
# Responsibility:   Installs the nurt executable of a Danaco Nurt release.
# Dependencies:     none
# Author:           Danaco Official
# Version:          0.1.15, 2026-12-08
# License:          see the LICENSE file or https://www.danaco-group.pl

set -eu

# Installs the nurt executable of a Danaco Nurt release.
#
#   curl -fsSL https://nurt.danaco-group.pl/install.sh | sh
#   sh install.sh [--version VERSION] [--bin-dir DIR] [--public-key FILE|URL]
#                 [--no-interpreter-links] [--no-dotnet]
#
# The script detects the operating system and the processor architecture,
# downloads the release archive, verifies its SHA-256 digest against the
# checksums.txt file of the release and installs the executable. The default
# installation directory is $HOME/.local/bin; no privileges are needed. For a
# system-wide installation run the script as root with --bin-dir /usr/local/bin.
#
# On Linux the script takes the glibc archive, whose executable loads the
# builtins of bash (enable -f), and starts it once to check that the system runs
# it. When the release has no glibc archive or the system does not run its
# executable, the script takes the static musl archive; a machine with musl takes
# only the musl one.
#
# Next to nurt the script creates the symbolic links sh, bash, pwsh, node, npm
# and npx to it: the executable runs the compatibility interpreter of the name
# it is started under, so a machine can do without those programs. A name that
# already exists in the directory and is not a link to nurt is left as it is,
# with a note. --no-interpreter-links (NURT_INTERPRETER_LINKS=0) creates no
# links.
#
# Add-Type with C# and the .NET objects of PowerShell need a .NET SDK. When the
# machine has none, the script downloads the current long-term release with the
# installation script of Microsoft: into $HOME/.dotnet, or into
# /usr/local/share/dotnet when it runs as root. The SDK is a part of the
# installation: when it cannot be downloaded, the script ends with an error and
# installs nothing. --no-dotnet (NURT_DOTNET=0) leaves the SDK out.
#
# The modules tls and https of a Node.js program use the OpenSSL component of the
# archive. The script installs it into lib/nurt/openssl next to the installation
# directory ($HOME/.local/lib/nurt/openssl by default). The component is a part of
# the installation: when the archive lacks it, the script ends with an error and
# installs nothing. Only the static musl archive has no component, because its
# executable loads no libraries; there these modules use the TLS engine built into
# nurt, which has no TLS 1.0, TLS 1.1 and PSK.
#
# The checksums.txt file is verified against its detached signature
# (checksums.txt.asc) when a public key is given and gpg is installed.
#
# Environment variables:
#   NURT_VERSION       release version to install (default: the latest release)
#   NURT_INSTALL_DIR   installation directory
#   NURT_PUBLIC_KEY    file or URL of the ASCII-armored public signing key
#   NURT_INTERPRETER_LINKS
#                      0 creates no interpreter links (default: 1)
#   NURT_DOTNET        0 does not install a missing .NET SDK (default: 1)
#   NURT_DOTNET_INSTALLER
#                      file or URL of the .NET installation script (default:
#                      https://dot.net/v1/dotnet-install.sh)
#   NURT_RELEASES_URL  release location; URL, directory or file:// URL with
#                      the layout of GitHub releases (default:
#                      https://github.com/DanacoOfficial/danaco-nurt/releases)

releases_url=${NURT_RELEASES_URL:-https://github.com/DanacoOfficial/danaco-nurt/releases}
version=${NURT_VERSION:-}
bin_dir=${NURT_INSTALL_DIR:-}
public_key=${NURT_PUBLIC_KEY:-}
links=${NURT_INTERPRETER_LINKS:-1}
dotnet=${NURT_DOTNET:-1}
dotnet_installer=${NURT_DOTNET_INSTALLER:-https://dot.net/v1/dotnet-install.sh}
interpreter_names="sh bash pwsh powershell node npm npx"

say() {
    printf 'nurt-install: %s\n' "$*" >&2
}

fail() {
    say "$*"
    exit 1
}

usage() {
    say "usage: install.sh [--version VERSION] [--bin-dir DIR] [--public-key FILE|URL] [--no-interpreter-links] [--no-dotnet]"
    say "the installer links $interpreter_names to nurt in the installation directory; --no-interpreter-links creates no links"
    say "it installs the .NET SDK of Microsoft when the machine has none; --no-dotnet skips that"
    exit 2
}

have() {
    command -v "$1" >/dev/null 2>&1
}

# fetch LOCATION DESTINATION
fetch() {
    case $1 in
        http://* | https://*)
            if have curl; then
                curl -fsSL --retry 3 -o "$2" "$1"
            elif have wget; then
                wget -q -O "$2" "$1"
            else
                fail "curl or wget is required to download $1"
            fi
            ;;
        file://*) cp "${1#file://}" "$2" ;;
        *) cp "$1" "$2" ;;
    esac
}

sha256_of() {
    if have sha256sum; then
        sha256sum "$1" | awk '{ print $1 }'
    elif have shasum; then
        shasum -a 256 "$1" | awk '{ print $1 }'
    elif have openssl; then
        openssl dgst -sha256 -r "$1" | awk '{ print $1 }'
    else
        fail "sha256sum, shasum or openssl is required to verify the download"
    fi
}

# digest_in CHECKSUMS NAME
digest_in() {
    awk -v name="$2" '{ file = $2; sub(/^\*/, "", file) } file == name { print tolower($1); exit }' "$1"
}

# detect_targets sets targets to the release targets of this machine, the
# preferred one first. A Linux machine with glibc takes the glibc build when the
# release has one that the machine runs and the static musl build otherwise; a
# machine with musl takes only the musl build.
detect_targets() {
    system=$(uname -s)
    machine=$(uname -m)
    case $machine in
        x86_64 | amd64) arch=x86_64 ;;
        aarch64 | arm64) arch=aarch64 ;;
        *) fail "unsupported architecture: $machine" ;;
    esac
    case $system in
        Linux)
            if have ldd && ldd --version 2>&1 | grep -qi musl; then
                targets=$arch-unknown-linux-musl
            else
                targets="$arch-unknown-linux-gnu $arch-unknown-linux-musl"
            fi
            ;;
        Darwin) targets="$arch-apple-darwin" ;;
        *) fail "unsupported operating system: $system" ;;
    esac
}

verify_signature() {
    checksums=$1
    if [ -z "$public_key" ]; then
        say "signature not verified: no public key given"
        return 0
    fi
    have gpg || fail "gpg is required to verify the signature with the given public key"
    fetch "$releases_url/download/v$version/checksums.txt.asc" "$work/checksums.txt.asc" ||
        fail "checksums.txt.asc is not available for version $version"
    fetch "$public_key" "$work/public-key.asc" || fail "cannot read the public key $public_key"
    mkdir -m 700 "$work/gnupg"
    GNUPGHOME=$work/gnupg gpg --batch --quiet --import "$work/public-key.asc" 2>/dev/null ||
        fail "the public key cannot be imported"
    GNUPGHOME=$work/gnupg gpg --batch --quiet --verify "$work/checksums.txt.asc" "$checksums" 2>/dev/null ||
        fail "signature of checksums.txt is not valid"
}

while [ $# -gt 0 ]; do
    case $1 in
        --version | --bin-dir | --public-key)
            [ $# -ge 2 ] || usage
            case $1 in
                --version) version="$2" ;;
                --bin-dir) bin_dir="$2" ;;
                --public-key) public_key="$2" ;;
            esac
            shift 2
            ;;
        --no-interpreter-links)
            links=0
            shift
            ;;
        --no-dotnet)
            dotnet=0
            shift
            ;;
        -h | --help) usage ;;
        *) usage ;;
    esac
done

version=${version#v}
case $version in
    *[!0-9A-Za-z.+-]*) fail "invalid version: $version" ;;
esac

if [ -z "$bin_dir" ]; then
    [ -n "${HOME:-}" ] || fail "HOME is not set; use --bin-dir"
    bin_dir=$HOME/.local/bin
fi

detect_targets

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
trap 'exit 1' INT TERM

if [ -z "$version" ]; then
    fetch "$releases_url/latest/download/checksums.txt" "$work/latest.txt" ||
        fail "cannot read the checksums of the latest release"
    for candidate in $targets; do
        version=$(sed -n "s/^[0-9A-Fa-f]\{64\}  *\**nurt-\(.*\)-$candidate\.tar\.gz\$/\1/p" "$work/latest.txt" | head -n 1)
        [ -n "$version" ] && break
    done
    [ -n "$version" ] || fail "the latest release has no archive for $targets"
    case $version in
        *[!0-9A-Za-z.+-]*) fail "invalid version in the latest release: $version" ;;
    esac
fi

download_url=$releases_url/download/v$version

fetch "$download_url/checksums.txt" "$work/checksums.txt" ||
    fail "cannot read the checksums of version $version"
verify_signature "$work/checksums.txt"

# unpack TARGET DIGEST downloads the archive of the target, verifies its digest
# and sets binary to the executable in it.
unpack() {
    archive=nurt-$version-$1.tar.gz
    fetch "$download_url/$archive" "$work/$archive" || fail "cannot download $archive"
    actual=$(sha256_of "$work/$archive")
    [ "$actual" = "$2" ] || fail "SHA-256 mismatch for $archive: expected $2, found $actual"
    mkdir -p "$work/extract"
    tar -xzf "$work/$archive" -C "$work/extract"
    binary=$work/extract/nurt-$version-$1/nurt
    [ -f "$binary" ] || fail "$archive does not contain nurt"
}

binary=
for candidate in $targets; do
    digest=$(digest_in "$work/checksums.txt" "nurt-$version-$candidate.tar.gz")
    [ -n "$digest" ] || continue
    previous=$binary
    unpack "$candidate" "$digest"
    if [ -n "$previous" ]; then
        say "this system does not run the glibc build; installing the static build, which cannot load builtins of bash (enable -f)"
        break
    fi
    if "$binary" version >/dev/null 2>&1; then
        break
    fi
done
[ -n "$binary" ] || fail "version $version has no archive for $targets"

# link_interpreters creates the links of the interpreter names in the
# installation directory. A link that points at nurt is replaced, any other
# file or link is kept. It names the links and the programs of the system that
# they take the place of.
link_interpreters() {
    created=
    covered=
    for name in $interpreter_names; do
        path=$bin_dir/$name
        substitution_1=$(readlink "$path") || true
        if [ -L "$path" ] && [ "${substitution_1}" = nurt ]; then
            continue
        fi
        if [ -e "$path" ] || [ -L "$path" ]; then
            say "$path exists and is not a link to nurt; left as it is"
            continue
        fi
        if ! ln -s nurt "$path"; then
            say "cannot create the link $path"
            continue
        fi
        created="$created $name"
        if system_program=$(program_outside "$name"); then
            covered="$covered $system_program"
        fi
    done
    if [ -n "$created" ]; then
        say "created links to nurt in $bin_dir:$created"
    fi
    if [ -n "$covered" ]; then
        say "these links take the place of the programs:$covered"
        say "wherever $bin_dir comes first in PATH; to keep those programs, remove the links and install with --no-interpreter-links"
    fi
}

# program_outside NAME prints the first program NAME of PATH that is not in
# the installation directory.
program_outside() {
    old_ifs=$IFS
    IFS=:
    for directory in ${PATH:-}; do
        if [ -n "$directory" ] && [ "$directory" != "$bin_dir" ] &&
            [ -f "$directory/$1" ] && [ -x "$directory/$1" ]; then
            IFS=$old_ifs
            printf '%s\n' "$directory/$1"
            return 0
        fi
    done
    IFS=$old_ifs
    return 1
}

# has_dotnet_sdk succeeds when one of the directories in which nurt looks for
# .NET holds an SDK with the C# compiler.
has_dotnet_sdk() {
    program=$(command -v dotnet 2>/dev/null) || program=
    if [ -n "$program" ]; then
        program=$(readlink -f "$program" 2>/dev/null) || program=
    fi
    for root in "${DOTNET_ROOT:-}" "${program%/*}" /usr/share/dotnet /usr/lib/dotnet \
        /usr/lib64/dotnet /usr/local/share/dotnet "${HOME:-}/.dotnet"; do
        [ -n "$root" ] || continue
        for compiler in "$root"/sdk/*/Roslyn/bincore/csc.dll; do
            [ -f "$compiler" ] && return 0
        done
    done
    return 1
}

# install_dotnet installs the .NET SDK for the C# of PowerShell. It runs before
# nurt is copied, so that a failure leaves the machine as it was.
install_dotnet() {
    if has_dotnet_sdk; then
        return 0
    fi
    if [ "$(id -u)" = 0 ]; then
        dotnet_dir=/usr/local/share/dotnet
    elif [ -n "${HOME:-}" ]; then
        dotnet_dir=$HOME/.dotnet
    else
        fail "HOME is not set, so there is no directory for the .NET SDK"
    fi
    # The script of Microsoft is written for bash; nurt runs it where the system
    # has none.
    if have bash; then
        shell=bash
    else
        ln -s "$binary" "$work/bash"
        shell=$work/bash
    fi
    say "installing the .NET SDK for Add-Type and the .NET objects of PowerShell into $dotnet_dir"
    : >"$work/dotnet.log"
    for attempt in 1 2 3; do
        if (fetch "$dotnet_installer" "$work/dotnet-install.sh") &&
            "$shell" "$work/dotnet-install.sh" --channel LTS --install-dir "$dotnet_dir" --no-path >"$work/dotnet.log" 2>&1 &&
            has_dotnet_sdk; then
            say "installed the .NET SDK into $dotnet_dir"
            return 0
        fi
        say "attempt $attempt of 3 to download the .NET SDK failed"
    done
    tail -n 3 "$work/dotnet.log" >&2
    fail "the .NET SDK could not be downloaded; nurt is not installed. Check the network connection and run the script again"
}

# find_openssl sets component to the OpenSSL component of the archive. The
# component is a part of the installation: an archive that should hold it and
# does not stops the script before anything is installed. The static archive and
# the versions up to 0.1.15 have none.
find_openssl() {
    for component in "${binary%/*}"/openssl/libnurt-openssl.*; do
        [ -f "$component" ] && return 0
    done
    component=
    case $binary in
        *-musl/nurt) return 0 ;;
    esac
    case $version in
        0.1.[0-9] | 0.1.1[0-4]) return 0 ;;
    esac
    fail "the archive of version $version lacks the OpenSSL component; nurt is not installed"
}

# install_openssl copies the OpenSSL component next to the installation directory.
install_openssl() {
    [ -n "$component" ] || return 0
    openssl_dir=$(dirname "$bin_dir")/lib/nurt/openssl
    mkdir -p "$openssl_dir"
    file=${component##*/}
    cp "$component" "$openssl_dir/.$file.$$"
    chmod 755 "$openssl_dir/.$file.$$"
    mv -f "$openssl_dir/.$file.$$" "$openssl_dir/$file"
    cp "${component%/*}"/*.txt "$openssl_dir/"
    say "installed the OpenSSL component into $openssl_dir"
}

find_openssl
case $dotnet in
    0) ;;
    *) install_dotnet ;;
esac

mkdir -p "$bin_dir"
cp "$binary" "$bin_dir/.nurt.$$"
chmod 755 "$bin_dir/.nurt.$$"
mv -f "$bin_dir/.nurt.$$" "$bin_dir/nurt"
say "installed nurt $version to $bin_dir/nurt"
install_openssl

case $links in
    0) ;;
    *) link_interpreters ;;
esac
case ":${PATH:-}:" in
    *":$bin_dir:"*) ;;
    *) say "$bin_dir is not in PATH" ;;
esac

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
