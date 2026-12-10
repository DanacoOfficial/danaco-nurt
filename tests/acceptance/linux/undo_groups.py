#!/usr/bin/env python3
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           /tests/acceptance/linux/undo_groups.py (path in the repository)
# Responsibility:   Checks that undo and redo restore the changes of the groups git, archive and documents, and of SQLite databases.
# Dependencies:     python3 with sqlite3, git, the nurt executable under test, undo.py of the same directory
# Author:           Danaco Official
# Version:          0.1.10, 2026-12-08
# License:          see the LICENSE file or https://www.danaco-group.pl
#
# Usage: python3 -I undo_groups.py NURT [--results DIR] [--directory DIR] [--only TEXT]
#
# Every scenario prepares a repository, a document, a database or an archive
# with Python and git, changes it with one Nurt program, and checks three
# transitions against snapshots: undo of the change gives the state before,
# redo gives the state after, and undo of the redo gives the state before
# again. The snapshot of a repository holds the files of the work tree and the
# facts of git (head, references, index, stashes, work trees); the snapshot of
# a database is its logical dump, so that a rewritten file with the same
# content is the same state.
#
# Results: one line per scenario with the identifier, PASS or FAIL and the
# detail, separated by tabs, printed and written to the file undo_groups.tsv in
# DIR when --results is given. The exit code is 1 when any scenario failed.

import argparse
import importlib.util
import json
import os
import shutil
import sqlite3
import subprocess
import sys
import tarfile
import time
import zipfile

HERE = os.path.dirname(os.path.abspath(__file__))
SPEC = importlib.util.spec_from_file_location("undo_harness", os.path.join(HERE, "undo.py"))
HARNESS = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(HARNESS)

GIT_ENV = {
    "GIT_CONFIG_GLOBAL": "/dev/null",
    "GIT_CONFIG_SYSTEM": "/dev/null",
    "GIT_TERMINAL_PROMPT": "0",
    # `git status` would refresh the index and change the file that Nurt
    # compares before an undo.
    "GIT_OPTIONAL_LOCKS": "0",
    "GIT_AUTHOR_NAME": "Test",
    "GIT_AUTHOR_EMAIL": "test@example.com",
    "GIT_COMMITTER_NAME": "Test",
    "GIT_COMMITTER_EMAIL": "test@example.com",
    "GIT_AUTHOR_DATE": "2026-01-01T00:00:00Z",
    "GIT_COMMITTER_DATE": "2026-01-01T00:00:00Z",
}


def git(repo, *args):
    """Run git in a repository and return its output."""
    env = dict(os.environ, **GIT_ENV)
    done = subprocess.run(["git", "-C", repo] + list(args), capture_output=True, text=True, env=env, check=False)
    return done.stdout + done.stderr


def make_repo(root):
    """Create a repository with two commits on main and a diverged branch side."""
    os.makedirs(root, exist_ok=True)
    git(root, "init", "-q", "-b", "main")
    git(root, "config", "user.name", "Test")
    git(root, "config", "user.email", "test@example.com")
    git(root, "config", "commit.gpgsign", "false")
    HARNESS.write_file(root + "/a.txt", "one\n")
    HARNESS.write_file(root + "/b.txt", "two\n")
    git(root, "add", "-A")
    git(root, "commit", "-q", "-m", "first")
    HARNESS.write_file(root + "/a.txt", "one\nmore\n")
    git(root, "commit", "-q", "-am", "second")
    git(root, "switch", "-q", "-c", "side", "HEAD~1")
    HARNESS.write_file(root + "/c.txt", "side\n")
    git(root, "add", "-A")
    git(root, "commit", "-q", "-m", "side")
    git(root, "switch", "-q", "main")


def tree_state(root, skip=(".git",)):
    """Snapshot of the files of a tree without the directories named in skip."""
    state = {}
    if not os.path.lexists(root):
        return state
    full = HARNESS.snapshot([root])
    for path, value in full.items():
        parts = os.path.relpath(path, root).split(os.sep)
        if any(part in skip for part in parts):
            continue
        state[path] = value
    return state


def repo_state(root):
    """Snapshot of a repository: the work tree and the facts of git."""
    state = tree_state(root)
    if not os.path.isdir(root + "/.git"):
        return state
    facts = {
        "head": git(root, "rev-parse", "-q", "--verify", "HEAD"),
        "branch": git(root, "symbolic-ref", "-q", "HEAD"),
        "refs": git(root, "for-each-ref", "--format=%(refname) %(objectname)"),
        "index": git(root, "ls-files", "-s"),
        "status": git(root, "status", "--porcelain=v1", "-uall"),
        "stash": git(root, "stash", "list"),
        "worktrees": git(root, "worktree", "list", "--porcelain"),
    }
    for name, text in facts.items():
        state["git:" + name] = ("fact", 0, text.strip())
    return state


def db_state(path):
    """Logical dump of an SQLite database, or its absence."""
    if not os.path.exists(path):
        return {path: ("missing", 0, "")}
    connection = sqlite3.connect(path)
    try:
        dump = "\n".join(connection.iterdump())
    finally:
        connection.close()
    return {path: ("database", 0, dump)}


def file_state(root):
    """Snapshot of every file under a directory, for documents and archives."""
    return tree_state(root, skip=())


def call(binary, session, program):
    """Run one Nurt program and return its report."""
    return HARNESS.nurt(binary, session, program)


def failure(report):
    """Describe a failed report with the details of its error, or return None."""
    problem = HARNESS.failure(report)
    if problem is None:
        return None
    details = (report.get("error") or {}).get("details")
    if details:
        problem += " " + json.dumps(details, sort_keys=True)[:420]
    return problem


def run_scenario(binary, session, fixture, program, state, outside=False):
    """Run one scenario and return None on success or the description of the failure.

    A scenario that reaches outside the file system (a clone) may report an
    irreversible effect for the remote part; its local part is still undone."""
    fixture()
    before = state()
    change = call(binary, session, program)
    problem = failure(change)
    if problem:
        return "change: " + problem
    after = state()
    if after == before:
        return "change: nothing changed"
    op = change.get("op")
    if op is None:
        return "change: no operation id (the change was not recorded, undo cannot revert it)"
    if change.get("irreversible") and not outside:
        return "change reported irreversible: %s" % json.dumps(change.get("irreversible"))[:300]
    undo = call(binary, session, "undo %s" % op)
    problem = failure(undo)
    if problem:
        return "undo: " + problem
    found = state()
    if found != before:
        return "undo: " + HARNESS.difference(before, found)
    redo = call(binary, session, "redo %s" % undo.get("op"))
    problem = failure(redo)
    if problem:
        return "redo: " + problem
    found = state()
    if found != after:
        return "redo: " + HARNESS.difference(after, found)
    again = call(binary, session, "undo %s" % redo.get("op"))
    problem = failure(again)
    if problem:
        return "undo after redo: " + problem
    found = state()
    if found != before:
        return "undo after redo: " + HARNESS.difference(before, found)
    return None


# Scenarios whose command also acts outside the local file system.
OUTSIDE = {"git.clone"}


def git_scenarios(d):
    """Scenarios of the group git: (name, fixture, program, state)."""
    r = d + "/repo"
    w = d + "/worktree"

    def repo():
        make_repo(r)

    def edited():
        make_repo(r)
        HARNESS.write_file(r + "/a.txt", "changed\n")

    def edited_two():
        make_repo(r)
        HARNESS.write_file(r + "/a.txt", "changed\n")
        HARNESS.write_file(r + "/b.txt", "changed too\n")

    def untracked():
        make_repo(r)
        HARNESS.write_file(r + "/new.txt", "new\n")

    def staged():
        edited()
        git(r, "add", "a.txt")

    def tagged():
        make_repo(r)
        git(r, "tag", "v1")

    def stashed():
        edited()
        git(r, "stash", "push", "-q")

    def clean():
        os.makedirs(d, exist_ok=True)

    def state():
        return repo_state(r)

    def state_with_worktree():
        merged = repo_state(r)
        merged.update(tree_state(w))
        return merged

    def state_new():
        return repo_state(d + "/new")

    def state_clone():
        return repo_state(d + "/clone")

    return [
        ("git.commit-all", edited, 'git.commit "%s" message: "third" all: true' % r, state),
        ("git.commit-paths", edited_two, 'git.commit "%s" message: "third" paths: ["%s/a.txt"]' % (r, r), state),
        ("git.commit-amend", repo, 'git.commit "%s" message: "amended" amend: true' % r, state),
        ("git.stage-add", edited, 'git.stage "%s" action: add paths: ["%s/a.txt"]' % (r, r), state),
        ("git.stage-add-untracked", untracked, 'git.stage "%s" action: add paths: ["%s/new.txt"]' % (r, r), state),
        ("git.stage-unstage", staged, 'git.stage "%s" action: unstage paths: ["%s/a.txt"]' % (r, r), state),
        ("git.branch-create", repo, 'git.branch "%s" action: create name: "feature"' % r, state),
        ("git.branch-delete", repo, 'git.branch "%s" action: delete name: "side" force: true' % r, state),
        ("git.tag-create", repo, 'git.tag "%s" action: create name: "v1"' % r, state),
        ("git.tag-delete", tagged, 'git.tag "%s" action: delete name: "v1"' % r, state),
        ("git.switch", repo, 'git.switch "%s" branch: "side"' % r, state),
        ("git.switch-create", repo, 'git.switch "%s" branch: "fresh" create: true' % r, state),
        ("git.restore-worktree", edited, 'git.restore "%s" paths: ["%s/a.txt"]' % (r, r), state),
        ("git.restore-staged", staged, 'git.restore "%s" paths: ["%s/a.txt"] staged: true' % (r, r), state),
        ("git.reset-soft", repo, 'git.reset "%s" revision: "HEAD~1" mode: soft' % r, state),
        ("git.reset-mixed", repo, 'git.reset "%s" revision: "HEAD~1" mode: mixed' % r, state),
        ("git.reset-hard", repo, 'git.reset "%s" revision: "HEAD~1" mode: hard' % r, state),
        ("git.stash-push", edited, 'git.stash "%s" action: push' % r, state),
        ("git.stash-pop", stashed, 'git.stash "%s" action: pop' % r, state),
        ("git.stash-apply", stashed, 'git.stash "%s" action: apply' % r, state),
        ("git.stash-drop", stashed, 'git.stash "%s" action: drop' % r, state),
        ("git.merge", repo, 'git.merge "%s" branch: "side" message: "merge"' % r, state),
        ("git.checkpoint-create", edited, 'git.checkpoint "%s" action: create label: "cp"' % r, state),
        ("git.worktree-add", repo, 'git.worktree "%s" action: add path: "%s" branch: "wtb"' % (r, w), state_with_worktree),
        ("git.init", clean, 'git.init "%s/new"' % d, state_new),
        ("git.clone", repo, 'git.clone "%s" "%s/clone"' % (r, d), state_clone),
    ]


def json_text():
    return '{\n  "name": "demo",\n  "scripts": {"test": "old"},\n  "list": [1, 2]\n}\n'


def document_scenarios(d):
    """Scenarios of the command set and of SQLite databases."""
    f = d + "/doc"
    db = d + "/app.db"

    def document(name, text):
        def fixture():
            HARNESS.write_file(f + "/" + name, text)
        return fixture

    def database():
        os.makedirs(d, exist_ok=True)
        if os.path.exists(db):
            os.remove(db)
        connection = sqlite3.connect(db)
        connection.executescript(
            "create table t(id integer primary key, name text not null, qty integer default 0);"
            "insert into t(name, qty) values ('a', 1), ('b', 2);"
            "create index t_name on t(name);"
        )
        connection.commit()
        connection.close()

    def docs():
        return file_state(f)

    def base():
        return db_state(db)

    return [
        ("documents.json-modify", document("a.json", json_text()), 'set "%s/a.json" key: "scripts.test" value: "new"' % f, docs),
        ("documents.json-create-key", document("a.json", json_text()), 'set "%s/a.json" key: "scripts.build" value: "make"' % f, docs),
        ("documents.json-array", document("a.json", json_text()), 'set "%s/a.json" key: "list[1]" value: 9' % f, docs),
        ("documents.toml", document("a.toml", '# comment\nname = "demo"\n[tool]\nlevel = 1\n'), 'set "%s/a.toml" key: "tool.level" value: 2' % f, docs),
        ("documents.yaml", document("a.yaml", "# comment\nname: demo\ntool:\n  level: 1\n"), 'set "%s/a.yaml" key: "tool.level" value: 2' % f, docs),
        ("documents.ini", document("a.ini", "[tool]\nlevel = 1\n"), 'set "%s/a.ini" key: "tool.level" value: 2' % f, docs),
        ("documents.env", document("a.env", "NAME=demo\nLEVEL=1\n"), 'set "%s/a.env" key: "LEVEL" value: 2' % f, docs),
        ("documents.create-file", lambda: os.makedirs(f, exist_ok=True), 'set "%s/new.json" key: "a.b" value: 1 create: true' % f, docs),
        ("sqlite.insert", database, 'sql "%s" "insert into t(name, qty) values (\'c\', 3)"' % db, base),
        ("sqlite.update", database, 'sql "%s" "update t set qty = qty + 10"' % db, base),
        ("sqlite.delete", database, 'sql "%s" "delete from t where name = \'a\'"' % db, base),
        ("sqlite.create-table", database, 'sql "%s" "create table u(x integer)"' % db, base),
        ("sqlite.drop-table", database, 'sql "%s" "drop table t"' % db, base),
        ("sqlite.add-column", database, 'sql "%s" "alter table t add column note text"' % db, base),
        ("sqlite.several-statements", database, 'sql "%s" "insert into t(name) values (\'x\'); update t set qty = 7 where name = \'b\'; delete from t where name = \'a\'"' % db, base),
        ("sqlite.params", database, 'sql "%s" "insert into t(name, qty) values (?, ?)" params: ["p", 5]' % db, base),
    ]


def archive_scenarios(d):
    """Scenarios of the group archive and of the compression commands."""
    src = d + "/src"
    out = d + "/out"
    zip_path = d + "/data.zip"
    tar_path = d + "/data.tar.gz"

    def make_archives():
        os.makedirs(src, exist_ok=True)
        HARNESS.write_file(src + "/x.txt", "x from the archive\n")
        HARNESS.write_file(src + "/sub/y.txt", "y from the archive\n")
        with zipfile.ZipFile(zip_path, "w") as archive:
            archive.write(src + "/x.txt", "x.txt")
            archive.write(src + "/sub/y.txt", "sub/y.txt")
        with tarfile.open(tar_path, "w:gz") as archive:
            archive.add(src + "/x.txt", "x.txt")
            archive.add(src + "/sub/y.txt", "sub/y.txt")
        shutil.rmtree(out, ignore_errors=True)

    def with_existing():
        make_archives()
        HARNESS.write_file(out + "/x.txt", "existing content\n")

    def plain():
        make_archives()

    def text_file():
        os.makedirs(d, exist_ok=True)
        HARNESS.write_file(d + "/plain.txt", "compress me\n" * 20)

    def compressed():
        text_file()
        subprocess.run(["gzip", "-k", d + "/plain.txt"], check=False)
        os.remove(d + "/plain.txt")

    def everything():
        return file_state(d)

    return [
        ("archive.extract-zip", plain, 'archive.extract "%s" into: "%s"' % (zip_path, out), everything),
        ("archive.extract-tar", plain, 'archive.extract "%s" into: "%s"' % (tar_path, out), everything),
        ("archive.extract-overwrite", with_existing, 'archive.extract "%s" into: "%s"' % (zip_path, out), everything),
        ("archive.extract-only", plain, 'archive.extract "%s" into: "%s" only: "x.txt"' % (zip_path, out), everything),
        ("archive.create-zip", plain, 'find "%s" glob: "**/*.txt" type: file |> archive.create "%s/new.zip" base: "%s"' % (src, d, src), everything),
        ("compress.gzip-keep", text_file, 'compress "%s/plain.txt" algorithm: gzip' % d, everything),
        ("compress.gzip-replace", text_file, 'compress "%s/plain.txt" algorithm: gzip keep: false' % d, everything),
        ("decompress.keep-false", compressed, 'decompress "%s/plain.txt.gz" keep: false' % d, everything),
    ]


def main():
    """Run every scenario and print one result line per scenario."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary")
    parser.add_argument("--results")
    parser.add_argument("--directory", default="/tmp/nurt-undo-groups-%d" % os.getpid())
    parser.add_argument("--only", default="", help="run the scenarios whose name contains this text")
    args = parser.parse_args()
    stamp = "%d-%d" % (int(time.time()), os.getpid())
    results = []
    families = [git_scenarios, document_scenarios, archive_scenarios]
    for family in families:
        for name, fixture, program, state in family(args.directory):
            if args.only not in name:
                continue
            shutil.rmtree(args.directory, ignore_errors=True)
            os.makedirs(args.directory, exist_ok=True)
            try:
                problem = run_scenario(
                    args.binary,
                    "undo-groups-%s-%s" % (name, stamp),
                    fixture,
                    program,
                    state,
                    outside=name in OUTSIDE,
                )
            except OSError as error:
                problem = "fixture or snapshot: %s" % error
            results.append((name, problem))
    shutil.rmtree(args.directory, ignore_errors=True)
    lines = ["%s\t%s\t%s" % (name, "FAIL" if problem else "PASS", problem or "") for name, problem in results]
    print("\n".join(lines))
    failed = sum(1 for _, problem in results if problem)
    print("total %d, passed %d, failed %d" % (len(results), len(results) - failed, failed))
    if args.results:
        os.makedirs(args.results, exist_ok=True)
        with open(os.path.join(args.results, "undo_groups.tsv"), "w", encoding="utf-8") as handle:
            handle.write("\n".join(lines) + "\n")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
