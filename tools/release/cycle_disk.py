#!/usr/bin/env python3
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tools/release/cycle_disk.py
# Responsibility:   Reports the free space, limits the size of the shared Cargo build directory and stops a build when the disk is nearly full.
# Dependencies:     none
# Author:           Danaco Official
# Version:          0.1.10, 2026-12-09
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Keep the shared Cargo build directory within its limit and the disk free.

Usage:

  cycle_disk.py free  [--dir DIR]
  cycle_disk.py usage [--dir DIR]
  cycle_disk.py prune [--dir DIR] [--limit-gib N] [--dry-run]
  cycle_disk.py guard [--dir DIR] [--min-free-gib N] [--limit-gib N]
  cycle_disk.py configured [--root DIR]
  cycle_disk.py check-environment [--root DIR]

  free    print the free space of the file system of DIR in GiB
  usage   print the size of DIR in GiB
  prune   remove build artifacts inside DIR until its size is at most the limit
  guard   stop (exit code 1) when the free space is below the minimum after the
          directory was pruned to the limit and, when that is not enough, to
          the size that frees the missing space
  configured         print the build directory that the cargo configuration of
                     the project names (the closest .cargo/config.toml from
                     the root up, then $CARGO_HOME/config.toml; without one,
                     ROOT/target)
  check-environment  exit 1 with a message when CARGO_TARGET_DIR or
                     CARGO_BUILD_TARGET_DIR is set to another directory than
                     the configured one; the variable has precedence over the
                     configuration, so every checkout would build in its own
                     directory
  --dir            the build directory; default: the configured one
  --root           the repository (default: the repository of this script)
  --limit-gib      size limit of the build directory (default 150)
  --min-free-gib   least free space of the file system (default 150)
  --dry-run        print what prune would remove and remove nothing

The artifacts are removed in this order, and the order is the only policy:

  1. the incremental compilation caches (profile/incremental), oldest first;
  2. the profile directories of other targets and of rarely used profiles
     (every profile directory except debug and release of the host), oldest
     first;
  3. the files of deps, build and .fingerprint of every profile, oldest first,
     which removes the outdated versions of the dependencies before the
     current ones.

A profile that another cargo process holds (the lock file .cargo-lock is
locked) is skipped. The artifacts are removed permanently, not to the trash.
The directory itself and the files that a running build writes stay.

The exit code is 0 on success, 1 when guard stops the build or
check-environment finds another directory, and 2 on a usage error.
"""

import fcntl
import os
import shutil
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
GIB = 1024 ** 3
DEFAULT_LIMIT_GIB = 150.0
DEFAULT_MIN_FREE_GIB = 150.0
PROFILE_PARTS = ("deps", "build", ".fingerprint")
COMMANDS = ("free", "usage", "prune", "guard", "configured", "check-environment")
OPTIONS = ("--dir", "--limit-gib", "--min-free-gib", "--root")


class UsageError(Exception):
    """An invalid command line."""


def warn(path, error):
    """Report a path that could not be read or removed; a build may remove it while the script runs."""
    print(f"cycle_disk.py: warning: {path}: {error}", file=sys.stderr)


def size_of(entry):
    """Return the size of a directory entry in bytes, 0 when it vanished."""
    try:
        return entry.stat(follow_symlinks=False).st_size
    except OSError as error:
        warn(entry.path, error)
        return 0


def directory_bytes(path):
    """Return the size of the files below a path, links not followed."""
    total = 0
    stack = [str(path)]
    while stack:
        try:
            entries = list(os.scandir(stack.pop()))
        except OSError as error:
            warn(path, error)
            continue
        for entry in entries:
            if entry.is_dir(follow_symlinks=False):
                stack.append(entry.path)
            else:
                total += size_of(entry)
    return total


def free_bytes(path):
    """Return the free space of the file system that holds a path, also a path that does not exist yet."""
    existing = Path(path)
    while not existing.exists():
        existing = existing.parent
    return shutil.disk_usage(existing).free


def is_profile(path):
    """Tell whether a directory is the output of one cargo profile."""
    return (path / "deps").is_dir() and (path / ".fingerprint").is_dir()


def profile_directories(build_dir):
    """Return the profile directories of the build directory: <profile> and <triple>/<profile>."""
    found = []
    if not build_dir.is_dir():
        return found
    for first in sorted(build_dir.iterdir()):
        if not first.is_dir():
            continue
        if is_profile(first):
            found.append(first)
        else:
            found.extend(second for second in sorted(first.iterdir()) if second.is_dir() and is_profile(second))
    return found


def remove_tree(path):
    """Remove a directory tree; a path that cannot be removed is reported and left."""
    if sys.version_info >= (3, 12):
        shutil.rmtree(path, onexc=lambda function, name, error: warn(name, error))
    else:
        shutil.rmtree(path, onerror=lambda function, name, error: warn(name, error[1]))


def timed_entries(directory):
    """Return (modification time, path) of the entries of a directory; an entry that a build removed meanwhile is left out."""
    found = []
    for entry in os.scandir(directory):
        try:
            found.append((entry.stat(follow_symlinks=False).st_mtime, Path(entry.path)))
        except OSError:
            continue
    return found


def newest_time(path):
    """Return the latest modification time found in the first level of a directory."""
    times = []
    try:
        times.append(path.stat().st_mtime)
        for entry in os.scandir(path):
            try:
                times.append(entry.stat(follow_symlinks=False).st_mtime)
            except OSError:
                continue  # a build removed the entry while the directory was read
    except OSError as error:
        warn(path, error)
    return max(times, default=0.0)


def is_host_profile(build_dir, profile):
    """Tell whether a profile is debug or release of the host (directly below the build directory)."""
    return profile.parent == build_dir and profile.name in ("debug", "release")


def lock_profile(profile):
    """Return the open lock file of a profile that no other cargo process holds, None when it is held."""
    handle = open(profile / ".cargo-lock", "a+b")  # noqa: SIM115 - held until the prune ends
    try:
        fcntl.flock(handle.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
    except BlockingIOError:
        handle.close()
        return None
    return handle


def remove(path, dry_run):
    """Remove a file or a directory tree permanently and return the bytes it held."""
    path = Path(path)
    is_tree = path.is_dir() and not path.is_symlink()
    size = directory_bytes(path) if is_tree else path.lstat().st_size
    if dry_run:
        print(f"would remove {path} ({size / GIB:.2f} GiB)")
    elif is_tree:
        remove_tree(path)
    else:
        path.unlink()
    return size


class Pruner:
    """Removes artifacts of the profiles that are free until the build directory is at most the limit."""

    def __init__(self, build_dir, limit_bytes, dry_run):
        """Measure the build directory and note the limit."""
        self.build_dir = build_dir
        self.limit = limit_bytes
        self.dry_run = dry_run
        self.size = directory_bytes(build_dir)
        self.removed = 0

    def done(self):
        """Tell whether the build directory is within the limit."""
        return self.size - self.removed <= self.limit

    def take(self, path):
        """Remove one path when the limit is not reached yet."""
        if not self.done() and path.exists():
            self.removed += remove(path, self.dry_run)

    def incremental_caches(self, profiles):
        """Stage 1: the incremental caches, oldest first."""
        caches = [profile / "incremental" for profile in profiles if (profile / "incremental").is_dir()]
        for cache in sorted(caches, key=newest_time):
            self.take(cache)

    def other_profiles(self, profiles):
        """Stage 2: the profiles of other targets and of rarely used profiles, oldest first."""
        others = [profile for profile in profiles if not is_host_profile(self.build_dir, profile)]
        for profile in sorted(others, key=newest_time):
            for part in PROFILE_PARTS + ("examples",):
                self.take(profile / part)

    def oldest_files(self, profiles):
        """Stage 3: the files of the remaining profiles, oldest first."""
        files = []
        for profile in profiles:
            for part in PROFILE_PARTS:
                directory = profile / part
                if directory.is_dir():
                    files.extend(timed_entries(directory))
        for _, path in sorted(files):
            self.take(path)

    def run(self):
        """Run the three stages over the profiles that no other cargo process holds; return the bytes removed."""
        if self.done():
            return 0
        locks = {profile: lock_profile(profile) for profile in profile_directories(self.build_dir)}
        try:
            free = [profile for profile, handle in locks.items() if handle is not None]
            self.incremental_caches(free)
            self.other_profiles(free)
            self.oldest_files(free)
        finally:
            for handle in locks.values():
                if handle is not None:
                    handle.close()
        return self.removed


def prune(build_dir, limit_bytes, dry_run=False):
    """Remove artifacts until the build directory is at most limit_bytes; return the bytes removed."""
    return Pruner(Path(build_dir), limit_bytes, dry_run).run()


def guard(build_dir, min_free_bytes, limit_bytes):
    """Prune the build directory when the disk is nearly full; return (ok, message)."""
    free = free_bytes(build_dir)
    if free >= min_free_bytes and directory_bytes(build_dir) <= limit_bytes:
        return True, f"disk free {free / GIB:.1f} GiB, build directory {directory_bytes(build_dir) / GIB:.1f} GiB"
    removed = prune(build_dir, limit_bytes)
    free = free_bytes(build_dir)
    if free < min_free_bytes:
        missing = min_free_bytes - free
        removed += prune(build_dir, max(0, directory_bytes(build_dir) - missing))
        free = free_bytes(build_dir)
    size = directory_bytes(build_dir)
    text = f"disk free {free / GIB:.1f} GiB, build directory {size / GIB:.1f} GiB, removed {removed / GIB:.1f} GiB"
    if free < min_free_bytes:
        return False, f"{text}; the minimum is {min_free_bytes / GIB:.0f} GiB; free space on the disk before the build"
    return True, text


def target_directory_of(config_file):
    """Return the build.target-dir of a cargo configuration file, resolved against the directory that holds .cargo, or None."""
    if not config_file.is_file():
        return None
    data = tomllib.loads(config_file.read_text(encoding="utf-8"))
    value = data.get("build", {}).get("target-dir")
    if not isinstance(value, str):
        return None
    path = Path(value)
    return path if path.is_absolute() else config_file.parent.parent / path


def configured_target_directory(root):
    """Return the build directory that the cargo configuration names for a repository."""
    root = Path(root).resolve()
    home = Path(os.environ.get("CARGO_HOME") or Path.home() / ".cargo")
    directories = [directory / ".cargo" for directory in (root, *root.parents)] + [home]
    for directory in directories:
        for name in ("config.toml", "config"):
            found = target_directory_of(directory / name)
            if found is not None:
                return found
    return root / "target"


def environment_problem(root):
    """Return the message of a build directory variable that differs from the configuration, or an empty text."""
    configured = configured_target_directory(root)
    for name in ("CARGO_TARGET_DIR", "CARGO_BUILD_TARGET_DIR"):
        value = os.environ.get(name)
        if value and Path(value).resolve() != configured.resolve():
            return (f"{name}={value} differs from the build directory of the project configuration, {configured}; "
                    f"unset {name}: one shared directory keeps the compiled dependencies once")
    return ""


def parse_arguments(argv):
    """Return (command, options) of the command line; the options are the values by name plus the flag dry_run."""
    if not argv or argv[0] not in COMMANDS:
        raise UsageError(f"expected the command {', '.join(COMMANDS)}")
    options = {"dir": None, "root": ROOT, "limit": DEFAULT_LIMIT_GIB, "minimum": DEFAULT_MIN_FREE_GIB, "dry_run": False}
    names = {"--dir": "dir", "--root": "root", "--limit-gib": "limit", "--min-free-gib": "minimum"}
    index = 1
    while index < len(argv):
        name = argv[index]
        if name == "--dry-run":
            options["dry_run"] = True
            index += 1
            continue
        if name not in OPTIONS or index + 1 >= len(argv):
            raise UsageError(f"unknown or incomplete option: {name}")
        options[names[name]] = argv[index + 1]
        index += 2
    try:
        options["limit"] = float(options["limit"])
        options["minimum"] = float(options["minimum"])
    except ValueError:
        raise UsageError("--limit-gib and --min-free-gib need a number") from None
    options["root"] = Path(options["root"])
    options["dir"] = Path(options["dir"]) if options["dir"] else configured_target_directory(options["root"])
    return argv[0], options


def execute(command, options):
    """Run a command with its options and return the exit code."""
    build_dir = options["dir"]
    if command == "configured":
        print(build_dir)
    elif command == "check-environment":
        problem = environment_problem(options["root"])
        if problem:
            print(f"cycle_disk.py: error: {problem}", file=sys.stderr)
            return 1
    elif command == "free":
        print(f"{free_bytes(build_dir) / GIB:.1f}")
    elif command == "usage":
        print(f"{directory_bytes(build_dir) / GIB:.1f}")
    elif command == "prune":
        removed = prune(build_dir, int(options["limit"] * GIB), options["dry_run"])
        print(f"removed {removed / GIB:.2f} GiB; build directory {directory_bytes(build_dir) / GIB:.1f} GiB")
    else:
        ok, message = guard(build_dir, int(options["minimum"] * GIB), int(options["limit"] * GIB))
        print(message, file=sys.stdout if ok else sys.stderr)
        return 0 if ok else 1
    return 0


def main(argv):
    """Parse the command line, run the command and return the exit code of the script."""
    try:
        command, options = parse_arguments(argv[1:])
    except UsageError as error:
        print(f"cycle_disk.py: {error}", file=sys.stderr)
        print(__doc__.split("Usage:")[1].split("The artifacts")[0].rstrip(), file=sys.stderr)
        return 2
    return execute(command, options)


if __name__ == "__main__":
    sys.exit(main(sys.argv))

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
