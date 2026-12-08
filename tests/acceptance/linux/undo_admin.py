#!/usr/bin/env python3
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           /tests/acceptance/linux/undo_admin.py (path in the repository)
# Responsibility:   Checks that undo and redo restore the changes of the system commands: services, kernel parameters, accounts, groups, mounts, schedule, packages and the power schedule.
# Dependencies:     python3, systemd, the nurt executable under test
# Author:           Danaco Official
# Version:          0.1.8, 2026-12-08
# License:          see the LICENSE file or https://www.danaco-group.pl
#
# Usage: sudo python3 -I undo_admin.py NURT [--results DIR]
#
# The script changes the system. Run it only on a disposable machine (a
# virtual machine with Debian 13) as root; it refuses to run otherwise.
#
# Every change scenario prepares the system with shell commands, reads a state
# string, changes the system with one Nurt program, and checks three
# transitions: undo gives the state before, redo gives the state after, and
# undo of the redo gives the state before again. The state string is built
# from the files and the programs of the system that show the part that the
# command changes.
#
# The announcement scenarios send a command that cannot be undone without an
# approval and check that the system did not change and that the answer says
# that the change cannot be undone.
#
# Results: one line per scenario with the identifier, PASS, FAIL or SKIP and
# the detail, separated by tabs, printed and written to undo_admin.tsv in DIR
# when --results is given. The exit code is 1 when any scenario failed.

import argparse
import json
import os
import shutil
import subprocess
import sys
import time

UNIT = "nurt-undo-test"
UNIT_FILE = "/etc/systemd/system/%s.service" % UNIT
UNIT_TEXT = (
    "[Unit]\nDescription=Nurt undo test\n\n[Service]\nExecStart=/bin/sleep 3600\n\n[Install]\nWantedBy=multi-user.target\n"
)
MOUNT_POINT = "/mnt/nurt-undo-test"
DIRECTORY = "nurt-undo-admin"


def sh(command):
    """Run a shell command and return its output without the trailing newline."""
    proc = subprocess.run(["bash", "-c", command], capture_output=True, text=True, check=False)
    return (proc.stdout + proc.stderr).strip()


def nurt(binary, session, program, approve=True):
    """Run one Nurt program as root and return its report as a dictionary."""
    env = dict(os.environ, NURT_SESSION=session)
    env.pop("NURT_APPROVE", None)
    command = [binary, "--json"]
    if approve:
        command.append("--approve")
    command.append(program)
    proc = subprocess.run(command, capture_output=True, text=True, env=env, timeout=600, check=False)
    try:
        return json.loads(proc.stdout).get("report", {})
    except json.JSONDecodeError:
        return {"status": "error", "error": {"code": "E_OUTPUT", "message": proc.stdout + proc.stderr}}


def failure(report):
    """Return a short description of a failed report, or None when it succeeded."""
    if report.get("status") == "ok":
        return None
    error = report.get("error") or {}
    return "%s %s" % (error.get("code", report.get("status")), error.get("message", "")[:300])


DEVICE = ""
GATEWAY = sh("ip -4 route show default | awk '{print $3; exit}'")
INTERFACE = sh("ip -4 route show default | awk '{print $5; exit}'")


def unit_present():
    """Install the test unit."""
    with open(UNIT_FILE, "w", encoding="utf-8") as handle:
        handle.write(UNIT_TEXT)
    sh("systemctl daemon-reload; systemctl stop %s; systemctl disable %s" % (UNIT, UNIT))


def unit_running():
    unit_present()
    sh("systemctl start %s" % UNIT)


def unit_enabled():
    unit_present()
    sh("systemctl enable %s" % UNIT)


def unit_state():
    return sh("systemctl is-active %s; systemctl is-enabled %s" % (UNIT, UNIT))


def cleanup_unit():
    sh("systemctl stop %s; systemctl disable %s; rm -f %s; systemctl daemon-reload" % (UNIT, UNIT, UNIT_FILE))


def cleanup_system():
    cleanup_unit()
    sh(
        "umount %s; rmdir %s; userdel -r nurtu1; userdel -r nurtu2; groupdel nurtg1; groupdel nurtg2; "
        "rm -f /etc/sysctl.d/90-nurt.conf; sysctl -w vm.swappiness=60; timedatectl set-timezone UTC; "
        "shutdown -c; apt-get remove -y -qq tree" % (MOUNT_POINT, MOUNT_POINT)
    )


def scenarios():
    """Return the change scenarios: (name, setup, state, program, available)."""
    service = 'services name: "%s.service" |> ' % UNIT
    passwd = "getent passwd nurtu1; getent group nurtg1; getent group nurtg2; id -Gn nurtu2 2>&1"
    return [
        ("service-start", unit_present, unit_state, service + "start", None),
        ("service-stop", unit_running, unit_state, service + "stop", None),
        ("service-enable", unit_present, unit_state, service + "enable", None),
        ("service-disable", unit_enabled, unit_state, service + "disable", None),
        (
            "sysctl-set",
            lambda: sh("sysctl -w vm.swappiness=60"),
            lambda: sh("sysctl -n vm.swappiness"),
            'sysctl.set "vm.swappiness" 7',
            None,
        ),
        (
            "sysctl-set-persistent",
            lambda: sh("rm -f /etc/sysctl.d/90-nurt.conf; sysctl -w vm.swappiness=60"),
            lambda: sh("sysctl -n vm.swappiness; cat /etc/sysctl.d/90-nurt.conf 2>&1"),
            'sysctl.set "vm.swappiness" 7 persistent: true',
            None,
        ),
        (
            "group-create",
            lambda: sh("groupdel nurtg1"),
            lambda: sh("getent group nurtg1"),
            'groups.create "nurtg1"',
            None,
        ),
        (
            "group-remove",
            lambda: sh("groupdel nurtg1; groupadd nurtg1"),
            lambda: sh("getent group nurtg1"),
            'groups.remove "nurtg1"',
            None,
        ),
        (
            "group-add-member",
            lambda: sh("userdel -r nurtu2; groupdel nurtg2; useradd -m nurtu2; groupadd nurtg2"),
            lambda: sh("getent group nurtg2"),
            'groups.add_member "nurtg2" "nurtu2"',
            None,
        ),
        (
            "group-remove-member",
            lambda: sh("userdel -r nurtu2; groupdel nurtg2; useradd -m nurtu2; groupadd nurtg2; usermod -aG nurtg2 nurtu2"),
            lambda: sh("getent group nurtg2"),
            'groups.remove_member "nurtg2" "nurtu2"',
            None,
        ),
        (
            "account-create",
            lambda: sh("userdel -r nurtu1"),
            # The undo of a creation removes the account and keeps its home
            # directory: files that the user put there are not Nurt's to delete.
            lambda: sh("getent passwd nurtu1"),
            'accounts.create "nurtu1" shell: "/bin/sh"',
            None,
        ),
        (
            "account-modify",
            lambda: sh("userdel -r nurtu1; useradd -m -s /bin/bash nurtu1"),
            lambda: sh("getent passwd nurtu1"),
            'accounts.modify "nurtu1" shell: "/bin/sh" comment: "changed"',
            None,
        ),
        (
            "account-remove",
            lambda: sh("userdel -r nurtu1; useradd -m -s /bin/bash nurtu1; echo kept > /home/nurtu1/f.txt"),
            lambda: sh("getent passwd nurtu1; cat /home/nurtu1/f.txt 2>&1"),
            'accounts.remove "nurtu1"',
            None,
        ),
        (
            "mount",
            lambda: sh("umount %s; mkdir -p %s" % (MOUNT_POINT, MOUNT_POINT)),
            lambda: sh("findmnt -n %s" % MOUNT_POINT),
            'mount "tmpfs" "%s" type: "tmpfs"' % MOUNT_POINT,
            None,
        ),
        (
            "unmount",
            lambda: sh("umount %s; mkdir -p %s; mount -t tmpfs tmpfs %s" % (MOUNT_POINT, MOUNT_POINT, MOUNT_POINT)),
            lambda: sh("findmnt -n %s" % MOUNT_POINT),
            'unmount "%s"' % MOUNT_POINT,
            None,
        ),
        (
            "module-load",
            lambda: sh("modprobe -r dummy"),
            lambda: sh("lsmod | grep -c '^dummy '"),
            'modules.load "dummy"',
            lambda: sh("modinfo dummy >/dev/null 2>&1 && echo yes") == "yes",
        ),
        (
            "timezone",
            lambda: sh("timedatectl set-timezone UTC"),
            lambda: sh("timedatectl show -p Timezone"),
            'clock.timezone_set "Europe/Warsaw"',
            lambda: sh("test -e /usr/share/zoneinfo/Europe/Warsaw && echo yes") == "yes",
        ),
        (
            "ntp",
            lambda: sh("timedatectl set-ntp false"),
            lambda: sh("timedatectl show -p NTP"),
            "clock.ntp on",
            lambda: sh("test -e /lib/systemd/system/systemd-timesyncd.service && echo yes") == "yes",
        ),
        (
            "package-install",
            lambda: sh("apt-get remove -y -qq tree"),
            lambda: sh("dpkg-query -W -f='${Status}' tree 2>&1"),
            'package.install "tree" manager: apt',
            lambda: sh("apt-get update -qq >/dev/null 2>&1; apt-cache policy tree | grep -c Candidate") != "0",
        ),
        (
            "package-remove",
            lambda: sh("apt-get install -y -qq tree"),
            lambda: sh("dpkg-query -W -f='${Status}' tree 2>&1"),
            'package.remove "tree" manager: apt',
            lambda: sh("apt-get update -qq >/dev/null 2>&1; apt-cache policy tree | grep -c Candidate") != "0",
        ),
        (
            "power-schedule",
            lambda: sh("shutdown -c"),
            lambda: sh("test -e /run/systemd/shutdown/scheduled && echo scheduled || echo none"),
            "power.shutdown delay: 1h",
            None,
        ),
        (
            "route-add",
            lambda: sh("ip route del 10.99.0.0/24"),
            lambda: sh("ip route show 10.99.0.0/24"),
            'network.route_add "10.99.0.0/24" gateway: "%s"' % GATEWAY,
            lambda: bool(GATEWAY),
        ),
        (
            "dns-set",
            lambda: None,
            lambda: sh("resolvectl dns %s" % INTERFACE),
            'network.dns_set ["9.9.9.9"] interface: "%s"' % INTERFACE,
            lambda: bool(INTERFACE) and shutil.which("resolvectl") is not None,
        ),
        (
            "firewall-allow",
            lambda: None,
            # The table and the chains of Nurt stay when the rule is gone: they
            # hold no rule and change no traffic.
            lambda: sh("nft list ruleset | grep -c 'dport 8081'"),
            "firewall.allow 8081 backend: nftables",
            lambda: shutil.which("nft") is not None,
        ),
        (
            "schedule-create",
            lambda: None,
            lambda: nurt_schedule_ids(),
            'schedule.create "nurt-undo-test" every: 1h action: (run ["true"])',
            None,
        ),
    ]


BINARY = ""
SESSION = ""


def nurt_schedule_ids():
    """The identifiers and labels of the schedules, as text."""
    report = nurt(BINARY, SESSION, "schedule.list")
    records = report.get("records") or report.get("data") or []
    return json.dumps(sorted(json.dumps(record, sort_keys=True) for record in records))


# Scenarios whose undo cannot be redone: the command that undoes them is
# itself irreversible (`power.cancel` does not restore the cancelled schedule).
NO_REDO = {"power-schedule"}


def run_scenario(name, setup, state, program):
    """Return None on success or the description of the failure."""
    setup()
    before = state()
    change = nurt(BINARY, SESSION, program)
    problem = failure(change)
    if problem:
        return "change: " + problem
    after = state()
    if after == before:
        return "change: the state did not change (%s)" % before[:120]
    op = change.get("op")
    if op is None:
        return "change: no operation id"
    undo = nurt(BINARY, SESSION, "undo %s" % op)
    problem = failure(undo)
    if problem:
        return "undo: " + problem
    found = state()
    if found != before:
        return "undo: expected [%s], found [%s]" % (before[:200], found[:200])
    if name in NO_REDO:
        return None
    redo = nurt(BINARY, SESSION, "redo %s" % undo.get("op"))
    problem = failure(redo)
    if problem:
        return "redo: " + problem
    found = state()
    if found != after:
        return "redo: expected [%s], found [%s]" % (after[:200], found[:200])
    again = nurt(BINARY, SESSION, "undo %s" % redo.get("op"))
    problem = failure(again)
    if problem:
        return "undo after redo: " + problem
    found = state()
    if found != before:
        return "undo after redo: expected [%s], found [%s]" % (before[:200], found[:200])
    return None


def announce(program, state, needle):
    """A command that cannot be undone, sent without an approval, changes nothing and says so."""
    before = state()
    report = nurt(BINARY, SESSION, program, approve=False)
    error = report.get("error") or {}
    if error.get("code") != "E_APPROVAL_REQUIRED":
        return "expected E_APPROVAL_REQUIRED, got %s" % json.dumps(error)[:300]
    if "cannot be undone" not in error.get("message", ""):
        return "the answer does not say that the change cannot be undone: %s" % error.get("message", "")[:300]
    if needle not in json.dumps(report):
        return "the answer does not name %s" % needle
    if state() != before:
        return "the system changed without an approval"
    return None


def announcements():
    """Return the announcement scenarios: (name, setup, state, program, needle)."""
    service = 'services name: "%s.service" |> ' % UNIT
    return [
        ("service-restart", unit_running, unit_state, service + "restart", UNIT),
        ("account-password", lambda: sh("userdel -r nurtu1; useradd -m nurtu1"), lambda: sh("getent shadow nurtu1"), 'accounts.password "nurtu1" "x"', "nurtu1"),
        ("clock-set", lambda: None, lambda: sh("date +%Y"), 'clock.set "2030-01-01T00:00:00Z"', "clock"),
        (
            "power-restart-now",
            lambda: sh("shutdown -c"),
            lambda: sh("test -e /run/systemd/shutdown/scheduled && echo scheduled || echo none"),
            "power.restart",
            "power",
        ),
        (
            "disks-format",
            lambda: None,
            lambda: sh("lsblk -n -o NAME | wc -l"),
            'disks.format "%s" fs: ext4' % DEVICE,
            DEVICE,
        ),
    ]


def main():
    """Run every scenario and print one result line per scenario."""
    global BINARY, SESSION
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary")
    parser.add_argument("--results")
    args = parser.parse_args()
    if os.geteuid() != 0 or not shutil.which("systemctl"):
        print("undo_admin.py changes the system: run it as root on a disposable machine with systemd")
        return 2
    BINARY = args.binary
    SESSION = "undo-admin-acceptance-%d-%d" % (int(time.time()), os.getpid())
    # The updates of the machine hold the lock of the package manager.
    sh(
        "systemctl stop unattended-upgrades.service apt-daily.service apt-daily-upgrade.service; "
        "for i in $(seq 1 60); do fuser /var/lib/dpkg/lock-frontend >/dev/null 2>&1 || break; sleep 2; done"
    )
    if shutil.which("nft") is None:
        sh("apt-get install -y -qq nftables")
    global DEVICE
    DEVICE = sh("truncate -s 64M /var/tmp/nurt-undo-device.img && losetup -f --show /var/tmp/nurt-undo-device.img")
    results = []
    for name, setup, state, program, available in scenarios():
        if available is not None and not available():
            results.append((name, "SKIP", "the machine lacks what the scenario needs"))
            continue
        problem = run_scenario(name, setup, state, program)
        if problem and "is managed" in problem:
            results.append((name, "SKIP", "the network manager owns the link and refuses the change"))
            continue
        results.append((name, "FAIL" if problem else "PASS", problem or ""))
    for name, setup, state, program, needle in announcements():
        setup()
        problem = announce(program, state, needle)
        results.append(("announce/" + name, "FAIL" if problem else "PASS", problem or ""))
    cleanup_system()
    sh("losetup -d %s; rm -f /var/tmp/nurt-undo-device.img" % DEVICE)
    lines = ["%s\t%s\t%s" % item for item in results]
    print("\n".join(lines))
    failed = sum(1 for item in results if item[1] == "FAIL")
    print("total %d, failed %d" % (len(results), failed))
    if args.results:
        os.makedirs(args.results, exist_ok=True)
        with open(os.path.join(args.results, "undo_admin.tsv"), "w", encoding="utf-8") as handle:
            handle.write("\n".join(lines) + "\n")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
