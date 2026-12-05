# Temporary probe of the stop of a program on a pseudoterminal on macOS.
import os, pty, signal, subprocess, sys, threading, time

def state(pid):
    return subprocess.run(["ps", "-o", "stat=", "-p", str(pid)], capture_output=True, text=True).stdout.strip()

def probe(name, waiter, nonblocking):
    pid, fd = pty.fork()
    if pid == 0:
        os.execv("/bin/sh", ["/bin/sh", "-c", "echo started; read line; echo resumed"])
    time.sleep(0.5)
    print(name, "read", os.read(fd, 100), flush=True)
    if nonblocking:
        os.set_blocking(fd, False)
    try:
        print(name, "tcgetpgrp", os.tcgetpgrp(fd), "pid", pid, flush=True)
    except OSError as error:
        print(name, "tcgetpgrp fails", error, "pid", pid, flush=True)
    result = {}
    if waiter:
        def wait():
            try:
                result["waitid"] = os.waitid(os.P_PID, pid, os.WEXITED | os.WNOWAIT)
            except Exception as error:
                result["waitid"] = repr(error)
            result["at"] = time.monotonic()
        threading.Thread(target=wait, daemon=True).start()
        time.sleep(0.2)
    start = time.monotonic()
    os.killpg(pid, signal.SIGSTOP)
    for i in range(15):
        time.sleep(0.1)
        print(name, f"{time.monotonic() - start:.1f}s", state(pid), result, flush=True)
    os.killpg(pid, signal.SIGCONT)
    os.write(fd, b"\n")
    time.sleep(0.3)
    try:
        print(name, "after continue", os.read(fd, 100), flush=True)
    except OSError as error:
        print(name, "after continue read fails", error, flush=True)
    print(name, "end", os.waitpid(pid, 0), flush=True)

probe("plain", False, False)
probe("waiter", True, False)
probe("waiter-nonblocking", True, True)
