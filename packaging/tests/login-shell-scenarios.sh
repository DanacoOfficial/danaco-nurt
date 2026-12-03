#!/bin/sh
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           packaging/tests/login-shell-scenarios.sh
# Responsibility:   Scenarios of the acceptance check of nurt as the login shell of an account, run on a clean Debian 13 machine.
# Dependencies:     none
# Author:           Danaco Official
# Version:          0.1.6, 2026-12-03
# License:          see the LICENSE file or https://www.danaco-group.pl

# Scenarios M4 of the acceptance check of nurt as the login shell of an
# account. Run as root on a clean Debian 13 machine on which the packages of
# nurt, openssh-server, openssh-client, rsync and git are installed:
#
#   login-shell-scenarios.sh [ACCOUNT]
#
# The script creates the account ACCOUNT (default nurttest) with the shell
# /usr/bin/nurt, runs the scenarios through `ssh` to localhost and, at the
# end, returns the account to /bin/bash and removes it. Every scenario prints
# `ok NAME` or `FAILED NAME`; the exit code is the number of failures. The
# script needs a key of root in /root/.ssh/id_ed25519 (it is created when
# missing) and starts `sshd` when nothing listens on port 22.

set -u

account=${1:-nurttest}
shell=/usr/bin/nurt
failures=0
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

pass() {
    printf 'ok %s\n' "$1"
}

fail() {
    printf 'FAILED %s\n' "$1" >&2
    failures=$((failures + 1))
}

check() {
    name=$1
    shift
    if "$@" >"$work/out" 2>"$work/err"; then
        pass "$name"
    else
        fail "$name"
        sed 's/^/    /' "$work/err" >&2
    fi
}

as_account() {
    ssh -o BatchMode=yes -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null \
        -o LogLevel=ERROR "$account@localhost" "$@"
}

grep -qx "$shell" /etc/shells || fail "shell listed in /etc/shells"

id "$account" >/dev/null 2>&1 || useradd --create-home --shell "$shell" "$account"
usermod --shell "$shell" "$account"
[ -f /root/.ssh/id_ed25519 ] || ssh-keygen -q -t ed25519 -N '' -f /root/.ssh/id_ed25519
install -d -m 700 -o "$account" "/home/$account/.ssh"
install -m 600 -o "$account" /root/.ssh/id_ed25519.pub "/home/$account/.ssh/authorized_keys"
if ! ss -ltn 2>/dev/null | grep -q ':22 '; then
    mkdir -p /run/sshd
    /usr/sbin/sshd
fi

check "getent shows the shell" sh -c "getent passwd $account | grep -q ':$shell\$'"

check "ssh runs a program of the language" sh -c \
    "ssh -o BatchMode=yes -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR $account@localhost 'list \"/etc\" depth: 1' | grep -q hostname"

check "ssh runs a line in bash notation" sh -c \
    "ssh -o BatchMode=yes -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR $account@localhost 'cd /etc && ls' | grep -q hostname"

check "ssh passes the exit code of a program" sh -c \
    "! ssh -o BatchMode=yes -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR $account@localhost 'git-upload-pack /nonexistent' 2>/dev/null"

printf 'scp-content\n' >"$work/scp-source"
check "scp to the account" scp -q -o BatchMode=yes -o StrictHostKeyChecking=no \
    -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR "$work/scp-source" "$account@localhost:/tmp/scp-target"
check "scp from the account" scp -q -o BatchMode=yes -o StrictHostKeyChecking=no \
    -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR "$account@localhost:/tmp/scp-target" "$work/scp-back"
check "scp content is intact" cmp "$work/scp-source" "$work/scp-back"

mkdir -p "$work/tree/sub"
printf 'a\n' >"$work/tree/a"
printf 'b\n' >"$work/tree/sub/b"
check "rsync to the account" rsync -a \
    -e 'ssh -o BatchMode=yes -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR' \
    "$work/tree/" "$account@localhost:/tmp/rsync-target/"
check "rsync content is intact" sh -c \
    "ssh -o BatchMode=yes -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR $account@localhost 'read \"/tmp/rsync-target/sub/b\"' | grep -q b"

git init -q --bare "/home/$account/repo.git"
chown -R "$account" "/home/$account/repo.git"
check "git clone over ssh" env GIT_SSH_COMMAND='ssh -o BatchMode=yes -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR' \
    git clone -q "$account@localhost:repo.git" "$work/clone"
printf 'x\n' >"$work/clone/file"
check "git push over ssh" sh -c \
    "cd '$work/clone' && git add file && git -c user.name=t -c user.email=t@example.com commit -q -m x && GIT_SSH_COMMAND='ssh -o BatchMode=yes -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR' git push -q origin HEAD"

check "su - runs a command with the login shell" sh -c \
    "su - $account -c 'nurt version' | grep -q '^nurt '"

check "an executable file with #! runs" sh -c \
    "printf '#!/usr/bin/env nurt\nlist \"/etc\" depth: 1\n' >'$work/ls.nurt' && chmod +x '$work/ls.nurt' && '$work/ls.nurt' | grep -q hostname"

check "the program on the standard input runs" sh -c \
    "printf 'list \"/etc\" depth: 1\n' | $shell - | grep -q hostname"

usermod --shell /bin/bash "$account"
check "the account returns to bash" sh -c "getent passwd $account | grep -q ':/bin/bash\$'"
check "bash runs for the account again" sh -c \
    "ssh -o BatchMode=yes -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR $account@localhost 'echo back' | grep -qx back"

userdel --remove "$account" >/dev/null 2>&1 || true

exit "$failures"

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
