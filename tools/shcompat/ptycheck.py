#!/usr/bin/env python3
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tools/shcompat/ptycheck
# Responsibility:   Runs scenarios of the interactive shell on a terminal and compares the interpreter with bash.
# Dependencies:     /usr/bin/bash, examples/shell
# Author:           Danaco Official
# Version:          0.1.9, 2026-12-08
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Runs scenarios of the interactive shell on a pseudo-terminal.

Each scenario is a list of steps that type text and keys into the shell, as a
user does: commands, ``^Z``, the tab key, the arrow keys, ``^R``. The shell
runs once as the reference ``/usr/bin/bash`` and once as the interpreter under
test (the example program ``shell``). The programs repaint the line in their own
way, so the comparison does not look at the screen: it keeps the lines that the
commands of the scenario print (they start with ``>>``) and the lines of job
notices (``[1]+  Stopped ...``), and compares those.

Usage::

    python3 -I tools/shcompat/ptycheck.py --shell PATH_OF_EXAMPLE_SHELL [--only NAME] [--verbose]

Exit status: 0 when every scenario gives the same lines, 1 otherwise.
"""

import argparse
import fcntl
import os
import pty
import re
import select
import shutil
import signal
import struct
import sys
import tempfile
import termios
import time

BASH = "/usr/bin/bash"
PROMPT = "P> "
STEP_TIMEOUT = 8.0
ANSI = re.compile(r"\x1b(\[[0-9;?]*[ -/]*[@-~]|\][^\x07\x1b]*(\x07|\x1b\\)|[()][0-9A-B]|[=>78])")
JOB_LINE = re.compile(r"^\[\d+\][+-]?\s+(Stopped|Running|Done|Terminated|Killed|Exit)")

# A step is ("cmd", text): type a line and wait for the next prompt;
# ("keys", text): type without waiting; ("wait", seconds); ("prompt",): wait for
# the prompt; ("file", name, text): write a file in the directory of the run.
SCENARIOS = {
    "echo": [("cmd", "echo '>>hello'")],
    "variables": [
        ("cmd", "x=42"),
        ("cmd", "echo \">>x=$x\""),
        ("cmd", "echo \">>status=$?\""),
        ("cmd", "false"),
        ("cmd", "echo \">>status=$?\""),
    ],
    "jobs_background": [
        ("cmd", "sleep 30 &"),
        ("cmd", "jobs"),
        ("cmd", "kill %1"),
        ("wait", 0.5),
        ("cmd", "jobs"),
        ("cmd", "echo '>>after'"),
    ],
    "job_stop_bg_fg": [
        ("keys", "sleep 30\n"),
        ("wait", 0.8),
        ("keys", "\x1a"),
        ("prompt",),
        ("cmd", "jobs"),
        ("cmd", "bg"),
        ("wait", 0.3),
        ("cmd", "jobs"),
        ("keys", "fg\n"),
        ("wait", 0.8),
        ("keys", "\x03"),
        ("prompt",),
        ("cmd", "jobs"),
        ("cmd", "echo '>>done'"),
    ],
    "job_disown_wait": [
        ("cmd", "sleep 30 &"),
        ("cmd", "disown %1"),
        ("cmd", "jobs"),
        ("cmd", "sleep 0.3 & wait"),
        ("cmd", "echo '>>waited'"),
    ],
    "job_suspend_done": [
        ("cmd", "sleep 0.2 &"),
        ("wait", 0.6),
        ("cmd", "echo '>>x'"),
        ("cmd", "jobs"),
    ],
    "ctrl_c_line": [
        ("keys", "echo abandoned\x03"),
        ("prompt",),
        ("cmd", "echo '>>after-ctrl-c'"),
        ("cmd", "echo \">>status=$?\""),
    ],
    "history_up": [
        ("cmd", "echo '>>one'"),
        ("cmd", "echo '>>two'"),
        ("keys", "\x1b[A\n"),
        ("prompt",),
        ("keys", "\x1b[A\x1b[A\n"),
        ("prompt",),
    ],
    "history_expansion": [
        ("cmd", "echo '>>first'"),
        ("cmd", "!!"),
        ("cmd", "echo '>>a b c'"),
        ("cmd", "echo '>>'!$"),
    ],
    "history_builtin": [
        ("cmd", "echo '>>a'"),
        ("cmd", "echo '>>b'"),
        ("cmd", "history | sed 's/^/>>/'"),
    ],
    "history_search": [
        ("cmd", "echo '>>needle one'"),
        ("cmd", "echo '>>other'"),
        ("keys", "\x12needle\n"),
        ("prompt",),
    ],
    "tab_complete_file": [
        ("file", "unique_alpha_file", ""),
        ("keys", "echo '>>'unique_al\t\n"),
        ("prompt",),
    ],
    "tab_complete_command": [
        ("keys", "echo '>>'$(printf '%s' hel)\n"),
        ("prompt",),
        ("keys", "ech\t '>>cmd'\n"),
        ("prompt",),
    ],
    "tab_complete_variable": [
        ("cmd", "export UNIQUE_COMPLETION_VAR=ok"),
        ("keys", "echo \">>$UNIQUE_COMPLETION_V\t\"\n"),
        ("prompt",),
    ],
    "tab_complete_directory": [
        ("cmd", "mkdir -p dir_unique/sub"),
        ("keys", "cd dir_uni\t\n"),
        ("prompt",),
        ("cmd", "echo \">>$(basename \"$PWD\")\""),
    ],
    "programmable_completion": [
        ("cmd", "_comp() { COMPREPLY=($(compgen -W 'alpha_option beta_option' -- \"$2\")); }"),
        ("cmd", "complete -F _comp mycmd"),
        ("cmd", "mycmd() { echo \">>mycmd $*\"; }"),
        ("keys", "mycmd alp\t\n"),
        ("prompt",),
    ],
    "programmable_completion_words": [
        ("cmd", "complete -W 'start stop status' svc"),
        ("cmd", "svc() { echo \">>svc $*\"; }"),
        ("keys", "svc sto\t\n"),
        ("prompt",),
    ],
    "completion_default_loader": [
        ("cmd", "_loader() { complete -W 'loaded_word' -- \"$1\"; return 124; }"),
        ("cmd", "complete -D -F _loader"),
        ("cmd", "lazy() { echo \">>lazy $*\"; }"),
        ("keys", "lazy loaded_w\t\n"),
        ("prompt",),
    ],
    "emacs_editing": [
        ("keys", "abc\x01echo \n"),
        ("prompt",),
        ("keys", "echo '>>one two three'\x02\x02\x02\x02\x02\x02\x02\x02\x08\n"),
        ("prompt",),
        ("keys", "echo '>>kill'\x15echo '>>after-kill'\n"),
        ("prompt",),
    ],
    "emacs_word_motions": [
        ("keys", "echo '>>word1 word2'\x1b\x7f\x1bb\x1bf\n"),
        ("prompt",),
    ],
    "vi_mode": [
        ("cmd", "set -o vi"),
        ("keys", "echo '>>abc def'\x1bbD\n"),
        ("prompt",),
        ("keys", "echo '>>vi-x'\x1b0x\n"),
        ("prompt",),
        ("cmd", "set -o emacs"),
        ("cmd", "echo '>>emacs again'"),
    ],
    "bind_x": [
        ("cmd", "bind -x '\"\\C-t\":READLINE_LINE=\"echo >>bound\"; READLINE_POINT=${#READLINE_LINE}'"),
        ("keys", "\x14\n"),
        ("prompt",),
    ],
    "bind_macro": [
        ("cmd", "bind '\"\\C-xm\": \"echo >>macro\\n\"'"),
        ("keys", "\x18m"),
        ("prompt",),
    ],
    "prompt_command": [
        ("cmd", "PROMPT_COMMAND='echo \">>pc\"'"),
        ("cmd", "true"),
        ("cmd", "unset PROMPT_COMMAND"),
    ],
    "ps2_continuation": [
        ("keys", "echo '>>multi\n"),
        ("keys", "line'\n"),
        ("prompt",),
        ("keys", "for i in 1 2; do\n"),
        ("keys", "echo \">>i=$i\"\n"),
        ("keys", "done\n"),
        ("prompt",),
    ],
    "ignoreeof": [
        ("cmd", "IGNOREEOF=1"),
        ("keys", "\x04"),
        ("wait", 0.3),
        ("cmd", "echo '>>still-here'"),
    ],
    "exit_status": [
        ("keys", "exit 7\n"),
    ],
    "eof_exit": [
        ("keys", "\x04"),
    ],
    "login_logout": [
        ("keys", "logout\n"),
    ],
    "cd_and_pwd": [
        ("cmd", "mkdir -p a/b"),
        ("cmd", "cd a/b"),
        ("cmd", "echo \">>$(basename \"$PWD\") $OLDPWD\" | sed \"s|$HOME||\""),
        ("cmd", "cd -"),
    ],
    "alias_expansion": [
        ("cmd", "alias hi='echo >>aliased'"),
        ("cmd", "hi there"),
        ("cmd", "unalias hi"),
    ],
    "fc_edit": [
        ("cmd", "echo '>>to-edit'"),
        ("cmd", "fc -s"),
        ("cmd", "fc -ln -2 | sed 's/^/>>/'"),
    ],
    "background_done_notice": [
        ("cmd", "sleep 0.1 &"),
        ("wait", 0.8),
        ("cmd", "true"),
    ],
    "dirs_pushd": [
        ("cmd", "mkdir p1 p2"),
        ("cmd", "pushd p1 >/dev/null"),
        ("cmd", "pushd ../p2 >/dev/null"),
        ("cmd", "dirs -p | sed \"s|$HOME|~|;s/^/>>/\""),
    ],
}


def strip(text):
    """Removes the terminal control sequences and the carriage returns."""
    text = ANSI.sub("", text)
    return text.replace("\r\n", "\n").replace("\r", "\n").replace("\x08", "")


def interesting(text):
    """Keeps the lines that the commands of a scenario print."""
    kept = []
    for line in strip(text).split("\n"):
        line = line.rstrip()
        # The prompt and a repainted line can come in front of an output line.
        index = line.rfind(">>")
        if index >= 0 and not line.lstrip().startswith(PROMPT.strip()):
            kept.append(line[index:])
        elif JOB_LINE.match(line):
            kept.append(re.sub(r"\s+", " ", line))
    return kept


def run(command, name, steps):
    """Runs one scenario with a shell and returns the lines that count."""
    directory = tempfile.mkdtemp(prefix="nurt-pty-")
    try:
        environment = {
            "PATH": "/usr/local/bin:/usr/bin:/bin",
            "HOME": directory,
            "TERM": "xterm",
            "PS1": PROMPT,
            "LC_ALL": "C",
            "TMPDIR": directory,
            "INPUTRC": "/dev/null",
            "HISTFILE": os.path.join(directory, ".history"),
        }
        master, slave = pty.openpty()
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 24, 200, 0, 0))
        process = os.fork()
        if process == 0:
            os.setsid()
            fcntl.ioctl(slave, termios.TIOCSCTTY, 0)
            for descriptor in (0, 1, 2):
                os.dup2(slave, descriptor)
            os.close(master)
            os.close(slave)
            os.chdir(directory)
            executable = command[0]
            try:
                os.execve(executable, [os.path.basename(command[0])] + command[1:], environment)
            finally:
                os._exit(127)
        os.close(slave)
        output = []

        def read(until, timeout):
            """Reads until the text ends with `until` or the time is up."""
            end = time.time() + timeout
            collected = ""
            while time.time() < end:
                ready, _, _ = select.select([master], [], [], 0.1)
                if not ready:
                    if until is not None and collected.endswith(until):
                        break
                    continue
                try:
                    data = os.read(master, 65536)
                except OSError:
                    return collected, True
                if not data:
                    return collected, True
                collected += data.decode("utf-8", "replace")
                output.append(data.decode("utf-8", "replace"))
                if until is not None and strip(collected).endswith(until):
                    break
            return collected, False

        read(PROMPT, STEP_TIMEOUT)
        for step in steps:
            kind = step[0]
            if kind == "cmd":
                os.write(master, (step[1] + "\n").encode())
                read(PROMPT, STEP_TIMEOUT)
            elif kind == "keys":
                os.write(master, step[1].encode())
                read(None, 0.6)
            elif kind == "wait":
                read(None, step[1])
            elif kind == "prompt":
                read(PROMPT, STEP_TIMEOUT)
            elif kind == "file":
                with open(os.path.join(directory, step[1]), "w", encoding="utf-8") as handle:
                    handle.write(step[2])
        read(None, 0.5)
        try:
            os.write(master, b"\n")
        except OSError:
            pass
        read(None, 0.3)
        try:
            os.kill(process, signal.SIGHUP)
        except ProcessLookupError:
            pass
        waited = False
        for _ in range(30):
            done, status = os.waitpid(process, os.WNOHANG)
            if done:
                waited = True
                break
            time.sleep(0.05)
        if not waited:
            try:
                os.kill(process, signal.SIGKILL)
                os.waitpid(process, 0)
            except (ProcessLookupError, ChildProcessError):
                pass
        os.close(master)
        return "".join(output)
    finally:
        shutil.rmtree(directory, ignore_errors=True)


def main():
    """Runs the scenarios with both shells and compares the lines."""
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--shell", required=True, help="path of the example program `shell`")
    parser.add_argument("--only", help="run one scenario")
    parser.add_argument("--verbose", action="store_true", help="show the screen output on a difference")
    arguments = parser.parse_args()
    candidate = os.path.abspath(arguments.shell)
    # `--shell /usr/bin/bash` runs bash against bash, to check the scenarios.
    ours_command = (
        [BASH, "--norc", "--noprofile", "-i"]
        if candidate == BASH
        else [candidate, "bash", "--norc", "--noprofile", "-i"]
    )
    failures = 0
    names = [arguments.only] if arguments.only else sorted(SCENARIOS)
    for name in names:
        steps = SCENARIOS[name]
        reference = interesting(run([BASH, "--norc", "--noprofile", "-i"], name, steps))
        ours = interesting(run(ours_command, name, steps))
        if reference == ours:
            print("ok   %s (%d lines)" % (name, len(reference)))
            continue
        failures += 1
        print("FAIL %s" % name)
        print("  want: %r" % reference)
        print("  got:  %r" % ours)
        if arguments.verbose:
            print("  screen of bash: %r" % strip(run([BASH, "--norc", "--noprofile", "-i"], name, steps)))
            print("  screen of ours: %r" % strip(run(ours_command, name, steps)))
    total = len(names)
    print("scenarios: %d/%d" % (total - failures, total))
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
