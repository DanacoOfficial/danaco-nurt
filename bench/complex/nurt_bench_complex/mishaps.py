# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           bench/complex/nurt_bench_complex/mishaps.py
# Responsibility:   Mistakes made during work and the way back to the correct state.
# Dependencies:     nurt_bench_complex.compare, nurt_bench_complex.families.common
# Author:           Danaco Official
# Version:          0.1.18, 2026-12-30
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Mistakes made during work and the way back to the correct state.

A mishap starts in a project with ordinary local work: uncommitted edits, files
that git does not track, a database and a local settings file. The same mistake
is made with each tool, sometimes somebody else or the author works on, and then
the best recovery of the tool is run. The measure is the state of the files and
not the calls: how many of the damaged entries are again what they should be.

The recovery of bash uses everything git and the text tools offer, including the
three-way merge of a file that also holds local work, and in one mishap it even
knows the original words of the notes. The mishaps are grouped by
the place where the lost content still exists, because this decides the result:

* ``git``: the content is in the repository, so both tools can restore it;
* ``local``: the content was only in the work tree;
* ``outside``: a program changed files outside the directory in which it was
  started, which the log of Danaco Nurt does not follow.
"""

from __future__ import annotations

import json
import os
import re
import shutil
import sqlite3
import statistics
import subprocess
import tempfile
import time
from dataclasses import asdict, dataclass, field
from pathlib import Path
from typing import Any, Callable

from .compare import NurtServer, Subject
from .families.common import commit_files
from .gitops import git, git_environment
from .projects import shopkit
from .verify import run_call, run_environment

from nurt_bench_oracle.snapshot import capture

SEED = 611
GROUPS = ("git", "local", "outside")
IDENTITY = "-c user.name=Dev -c user.email=dev@example.org"
IDENTITY_NURT = '"-c", "user.name=Dev", "-c", "user.email=dev@example.org"'
TOOLS_CONVERT = (
    "import pathlib\n"
    "files = sorted(pathlib.Path('data/exports').glob('*.csv'))\n"
    "for number, path in enumerate(files):\n"
    "    if number == 7:\n"
    "        raise SystemExit('conversion failed: unexpected header')\n"
    "    path.write_text(path.read_text().replace(',', ';').upper()[:200])\n"
)
TOOLS_CLEAN = (
    "import pathlib\n"
    "for path in sorted(pathlib.Path('../data/exports').glob('*.csv')):\n"
    "    path.unlink()\n"
)
MERGE_BACK = (
    'work=$(mktemp -d); for f in $(git diff --name-only -- {paths}); do git show "HEAD:$f" > "$work/head"; '
    'sed "{wrong}" "$work/head" > "$work/base"; git merge-file "$f" "$work/base" "$work/head"; done; rm -r "$work"'
)
LINE_COUNT = '    def line_count(self) -> int:\n        """Returns the number of distinct lines."""\n        return len(self.lines)\n\n'


@dataclass
class Mishap:
    """One mistake, what happens after it and the best recovery of each tool.

    A recovery may name ``{undo}``, the operation number that Danaco Nurt printed
    for the mistake, and ``{was}``, the commit that git printed for a deleted branch.
    """

    id: str
    group: str
    story: str
    wrong_bash: str
    wrong_nurt: str
    recover_bash: list[str]
    recover_nurt: list[str]
    before: Callable[[Path], None] | None = None
    later: Callable[[Path], None] | None = None


def package() -> str:
    """Returns the name of the package of the project."""
    return shopkit.cached_build(SEED)[0].pkg


def append(root: Path, path: str, text: str) -> None:
    """Appends text to a file."""
    target = root / path
    target.write_bytes(target.read_bytes() + text.encode("utf-8"))


def build(root: Path) -> None:
    """Builds the project with the local work of a normal day."""
    params, tree = shopkit.cached_build(SEED)
    shopkit.write_repository(root, params, tree)
    orders = root / params.pkg / "orders.py"
    marker = "    def shipping(self) -> Decimal:"
    text = orders.read_text(encoding="utf-8")
    if text.count(marker) != 1:
        raise ValueError("orders.py has no single place for the local work")
    orders.write_text(text.replace(marker, LINE_COUNT + marker), encoding="utf-8")
    append(root, "docs/operations.md", "3. Check the stock report on Monday.\n")
    (root / ".env.local").write_text("SHOP_REGION=north\nSHOP_CACHE=/var/tmp/shop\nSHOP_WORKERS=6\n", encoding="utf-8")
    (root / ".env.local").chmod(0o600)
    notes = root / "notes"
    notes.mkdir()
    (notes / "plan.md").write_text("# Plan\n\n- keep unit_price in the export\n- draft: a price per customer\n- the price of shipping stays\n", encoding="utf-8")
    (notes / "review.md").write_text("# Review\n\n- unit_price is a decimal\n- draft wording of the invoice footer\n- check the rounding\n", encoding="utf-8")
    (notes / "draft.md").write_text("# Draft\n\nThe price list of the spring season.\n", encoding="utf-8")
    exports = root / "data" / "exports"
    exports.mkdir()
    for week in range(1, 13):
        rows = "".join(f"2026-w{week:02},P-{number:03},{number * week % 17 + 1}\n" for number in range(1, 41))
        (exports / f"week-{week:02}.csv").write_text("week,product,quantity\n" + rows, encoding="utf-8")
    (root / "tools").mkdir()
    (root / "tools" / "convert.py").write_text(TOOLS_CONVERT, encoding="utf-8")
    (root / "tools" / "clean.py").write_text(TOOLS_CLEAN, encoding="utf-8")
    connection = sqlite3.connect(root / "data" / "shop.db")
    connection.execute("CREATE TABLE reservations (id INTEGER PRIMARY KEY, sku TEXT, quantity INTEGER)")
    connection.executemany("INSERT INTO reservations (sku, quantity) VALUES (?, ?)", [(f"P-{n:03}", n % 9 + 1) for n in range(1, 301)])
    connection.commit()
    connection.close()


def stage_orders(root: Path) -> None:
    """Puts the local work of one file into the index."""
    git(root, "add", f"{package()}/orders.py")


def branch_with_work(root: Path) -> None:
    """Adds a branch whose only commit no other branch holds."""
    base = git(root, "rev-parse", "HEAD").strip()
    current = git(root, "rev-parse", "--abbrev-ref", "HEAD").strip()
    with tempfile.TemporaryDirectory(prefix="nurt-bench-branch-") as folder:
        other = Path(folder) / "tree"
        git(root, "worktree", "add", "-q", "-b", "feature/weekly", str(other), base)
        commit_files(other, "Describe the weekly totals", {"docs/weekly.md": b"# Weekly totals\n"}, index=440)
        git(root, "worktree", "remove", "--force", str(other))
    if git(root, "rev-parse", "--abbrev-ref", "HEAD").strip() != current:
        raise ValueError("the branch of the work tree changed")


def commit_good_change(root: Path) -> None:
    """Commits a good change after the wrong one, as a colleague would."""
    append(root, "CHANGELOG.md", "- Notes for the spring season.\n")
    subprocess.run(["git", "-c", "user.name=Dev", "-c", "user.email=dev@example.org", "commit", "-qm", "Add notes", "CHANGELOG.md"], cwd=root, env=git_environment(), check=True)


def mishaps() -> list[Mishap]:
    """Returns the mishaps in the order of the report."""
    pkg = package()
    price = "s/unit_price/price/g"
    return [
        Mishap(
            "replace-in-code", "git", "A name was replaced by a wrong one in the code and the tests; one of the files also holds unsaved work.",
            f"grep -rl unit_price {pkg} tests | xargs sed -i '{price}'",
            f'replace "unit_price" "price" in: ["{pkg}", "tests"] mode: literal',
            [MERGE_BACK.format(paths=f"{pkg} tests", wrong=price)], ["undo"],
        ),
        Mishap(
            "remove-tests", "git", "The directory of the tests was removed instead of its cache.",
            "rm -r tests", 'remove "tests"', ["git checkout -- tests"], ["undo"],
        ),
        Mishap(
            "wrong-modes", "git", "The permissions of the project were opened for everybody.",
            f"chmod -R 777 {pkg} scripts notes .env.local",
            f'attributes ["{pkg}", "scripts", "notes", ".env.local"] mode: "777" recursive: true',
            [f"find {pkg} scripts notes -type d -exec chmod 755 {{}} +; find {pkg} scripts notes -type f -exec chmod 644 {{}} +; chmod 755 scripts/check.sh; chmod 600 .env.local"],
            ["undo"],
        ),
        Mishap(
            "replace-then-colleague", "git", "A wrong replace went over the documents; before it was noticed a colleague added a line to one of them.",
            "sed -i 's/config/settings/g' docs/*.md", 'replace "config" "settings" in: "docs" glob: "*.md" mode: literal',
            [MERGE_BACK.format(paths="docs", wrong="s/config/settings/g")], ["undo on_conflict: merge"],
            later=lambda root: append(root, "docs/architecture.md", "\nThe weekly totals are described by the sales team.\n"),
        ),
        Mishap(
            "wrong-commit", "git", "A wrong version of Python was committed, and a good commit followed.",
            f"""python3 -c "import pathlib; p = pathlib.Path('pyproject.toml'); p.write_text(p.read_text().replace('3.11', '2.7'))" && git {IDENTITY} commit -qm "Update the project file" pyproject.toml""",
            f'steps {{\nreplace "3.11" "2.7" in: "pyproject.toml" mode: literal\nrun ["git", {IDENTITY_NURT}, "commit", "-qm", "Update the project file", "pyproject.toml"]\n}}',
            [f"git {IDENTITY} revert --no-edit HEAD~1"], [f'run ["git", {IDENTITY_NURT}, "revert", "--no-edit", "HEAD~1"]'],
            later=commit_good_change,
        ),
        Mishap(
            "deleted-branch", "git", "A branch with work that was never merged was deleted.",
            "git branch -D feature/weekly", 'run ["git", "branch", "-D", "feature/weekly"]',
            ["git branch feature/weekly {was}"], ['run ["git", "branch", "feature/weekly", "{was}"]'],
            before=branch_with_work,
        ),
        Mishap(
            "lines-removed-from-notes", "local", "A wrong pattern removed lines from notes that are not in git.",
            "sed -i '/draft/d' notes/*.md", 'replace /(?m)^.*draft.*\\n/ "" in: "notes" glob: "*.md"',
            ["git checkout -- notes"], ["undo"],
        ),
        Mishap(
            "remove-exports", "local", "The wrong directory was removed: twelve exports that are not in git.",
            "rm -r data/exports", 'remove "data/exports"', ["git checkout -- data/exports"], ["undo"],
        ),
        Mishap(
            "overwrite-settings", "local", "The local settings were overwritten with a template.",
            "printf 'SHOP_REGION=\\nSHOP_CACHE=\\n' > .env.local", 'write ".env.local" "SHOP_REGION=\\nSHOP_CACHE=\\n"',
            ["git checkout -- .env.local"], ["undo"],
        ),
        Mishap(
            "move-over-file", "local", "A file was moved over another one.",
            "mv notes/draft.md notes/plan.md", 'move "notes/draft.md" to: "notes/plan.md" on_conflict: overwrite',
            ["mv notes/plan.md notes/draft.md"], ["undo"],
        ),
        Mishap(
            "hard-reset", "local", "A hard reset discarded the unsaved work; one of the two files was in the index.",
            "git reset -q --hard", 'run ["git", "reset", "-q", "--hard"]',
            [f"for id in $(git fsck --lost-found 2>/dev/null | awk '/dangling blob/ {{print $3}}'); do if git cat-file -p $id | grep -q 'def line_count'; then git cat-file -p $id > {pkg}/orders.py; fi; done"],
            ["undo"], before=stage_orders,
        ),
        Mishap(
            "clean-everything", "local", "A clean removed every file that git does not track.",
            "git clean -qfdx", 'run ["git", "clean", "-qfdx"]', ["git checkout -- ."], ["undo"],
        ),
        Mishap(
            "script-stopped-halfway", "local", "A conversion script rewrote seven of twelve files and failed.",
            "python3 tools/convert.py", 'run ["python3", "tools/convert.py"]', ["git checkout -- data/exports"], ["undo {undo}"],
        ),
        Mishap(
            "delete-without-condition", "local", "A program deleted all rows of a table of a local database.",
            """python3 -c "import sqlite3; c = sqlite3.connect('data/shop.db'); c.execute('DELETE FROM reservations'); c.commit(); c.execute('VACUUM')" """.strip(),
            """run ["python3", "-c", "import sqlite3; c = sqlite3.connect('data/shop.db'); c.execute('DELETE FROM reservations'); c.commit(); c.execute('VACUUM')"]""",
            ["git checkout -- data/shop.db"], ["undo"],
        ),
        Mishap(
            "replace-then-own-work", "local", "A wrong replace went over the notes and was noticed after more work on the same notes.",
            f"sed -i '{price}' notes/*.md", 'replace "unit_price" "price" in: "notes" glob: "*.md" mode: literal',
            ["sed -i 's/\\bprice is a decimal/unit_price is a decimal/; s/keep price in/keep unit_price in/' notes/*.md"], ["undo {undo} on_conflict: merge"],
            later=lambda root: (append(root, "notes/plan.md", "\n## Next\n\n- call the supplier\n"), (root / "notes" / "todo.md").write_text("- order paper\n", encoding="utf-8")),
        ),
        Mishap(
            "program-outside-directory", "outside", "A program started in one directory removed files of another one.",
            "cd tools && python3 clean.py", 'run ["python3", "clean.py"] cwd: "tools"', ["git checkout -- data/exports"], ["undo"],
        ),
    ]


def observe(root: Path) -> dict[str, Any]:
    """Returns the entries of the work tree and the other branches of the repository."""
    state: dict[str, Any] = {
        path: (entry.kind, entry.content, entry.mode, entry.target)
        for path, entry in capture(root).items()
        if path != ".git" and not path.startswith(".git/")
    }
    current = git(root, "rev-parse", "--abbrev-ref", "HEAD").strip()
    for line in git(root, "for-each-ref", "--format=%(refname:short) %(objectname)", "refs/heads").splitlines():
        name, commit = line.split(" ")
        if name != current:
            state[f"branch {name}"] = commit
    return state


def different(left: dict[str, Any], right: dict[str, Any]) -> set[str]:
    """Returns the names whose state differs."""
    return {name for name in left.keys() | right.keys() if left.get(name) != right.get(name)}


@dataclass
class Result:
    """What one tool made of one mishap."""

    mishap: str
    group: str
    subject: str
    repeat: int
    damaged: int = 0
    restored: int = 0
    collateral: int = 0
    exact: bool = False
    calls: int = 0
    output_chars: int = 0
    seconds: float = 0.0
    left: list[str] = field(default_factory=list)
    output: str = ""


def fill(command: str, printed: str) -> str:
    """Puts the numbers that the tool printed for the mistake into a recovery."""
    for name, pattern in (("{undo}", r"\bundo (\d+)"), ("{was}", r"\(was ([0-9a-f]+)\)")):
        if name in command:
            found = re.search(pattern, printed)
            command = command.replace(name, found.group(1) if found else "0")
    return command


def run_mishap(mishap: Mishap, subject: Subject, repeat: int, template: Path) -> Result:
    """Makes the mistake with a tool, recovers with it and compares the state with the correct one."""
    result = Result(mishap.id, mishap.group, subject.label, repeat)
    with tempfile.TemporaryDirectory(prefix="nurt-bench-mishap-") as folder:
        base = Path(folder)
        root, correct, home, scratch = base / "task", base / "correct", base / "home", base / "serve"
        home.mkdir()
        scratch.mkdir()
        shutil.copytree(template, root, symlinks=True)
        if mishap.before:
            mishap.before(root)
        shutil.copytree(root, correct, symlinks=True)
        if mishap.later:
            mishap.later(correct)
        expected = observe(correct)
        env = run_environment(home)
        server = NurtServer(subject.path or "", scratch, home) if subject.is_nurt else None

        def call(command: str) -> str:
            if server is not None:
                return server.run(command, root)[0]
            return run_call(command, root, env).output

        try:
            printed = call(mishap.wrong_nurt if subject.is_nurt else mishap.wrong_bash)
            if mishap.later:
                mishap.later(root)
            damaged = different(observe(root), expected)
            result.damaged = len(damaged)
            for command in mishap.recover_nurt if subject.is_nurt else mishap.recover_bash:
                started = time.monotonic()
                text = call(fill(command, printed))
                result.seconds += time.monotonic() - started
                result.calls += 1
                result.output_chars += len(text)
                result.output += text[:1500]
        finally:
            if server is not None:
                server.close()
        left = different(observe(root), expected)
        result.restored = len(damaged - left)
        result.collateral = len(left - damaged)
        result.exact = not left
        result.left = sorted(left)[:5]
        if result.exact:
            result.output = ""
        if not damaged:
            result.output = printed[:1500]
    return result


def summary(results: list[Result], subjects: list[Subject]) -> list[dict[str, Any]]:
    """Returns one row per tool and group, and one for all mishaps."""
    rows = []
    for subject in subjects:
        for group in (*GROUPS, "all"):
            runs = [r for r in results if r.subject == subject.label and group in (r.group, "all")]
            names = sorted({r.mishap for r in runs})
            if not names:
                continue
            rows.append(
                {
                    "subject": subject.label,
                    "group": group,
                    "mishaps": len(names),
                    "exact": sum(all(r.exact and r.damaged for r in runs if r.mishap == name) for name in names),
                    "damaged": sum(r.damaged for r in runs if r.repeat == 1),
                    "restored": min(sum(r.restored for r in runs if r.repeat == repeat) for repeat in {r.repeat for r in runs}),
                    "collateral": max(r.collateral for r in runs),
                    "seconds": statistics.median(r.seconds for r in runs),
                }
            )
    return rows


def render(results: list[Result], subjects: list[Subject], rows: list[dict[str, Any]], repeats: int) -> str:
    """Renders the report as Markdown."""
    lines = [
        "# Back to the correct state after a mistake", "",
        f"{len({r.mishap for r in results})} mistakes, {repeats} repeats each. A mistake counts as repaired when every file, its permissions and every branch are again what they should be, in every repeat.", "",
        "| Where the lost content still exists | Tool | Repaired | Damaged entries restored | Median time of the recovery (s) |", "|---|---|---|---|---|",
    ]
    names = {"git": "in git", "local": "only in the work tree", "outside": "outside the directory of the program", "all": "all"}
    for group in (*GROUPS, "all"):
        for row in rows:
            if row["group"] == group:
                lines.append(f"| {names[group]} | {row['subject']} | {row['exact']} of {row['mishaps']} | {row['restored']} of {row['damaged']} | {row['seconds']:.2f} |")
    lines += ["", "| Mistake | " + " | ".join(s.label for s in subjects) + " |", "|---|" + "---|" * len(subjects)]
    stories = {m.id: m.story for m in mishaps()}
    for name in dict.fromkeys(r.mishap for r in results):
        cells = []
        for subject in subjects:
            runs = [r for r in results if r.mishap == name and r.subject == subject.label]
            worst = min(runs, key=lambda r: (r.exact, r.restored))
            cells.append("repaired" if worst.exact and worst.damaged else f"{worst.restored} of {worst.damaged}")
        lines.append(f"| {stories[name]} | " + " | ".join(cells) + " |")
    return "\n".join(lines) + "\n"


def compare_mishaps(labelled: list[tuple[str, str]], repeats: int, out: Path, names: list[str] | None = None) -> dict[str, Any]:
    """Runs every mishap with bash and the executables and writes ``mishaps.json`` and ``mishaps.md``."""
    subjects = [Subject("bash"), *(Subject(label, path) for label, path in labelled)]
    chosen = [m for m in mishaps() if not names or any(name in m.id for name in names)]
    results: list[Result] = []
    # The modes of new files must not depend on the account that runs the comparison.
    os.umask(0o022)
    with tempfile.TemporaryDirectory(prefix="nurt-bench-mishaps-") as folder:
        template = Path(folder) / "project"
        build(template)
        for mishap in chosen:
            for repeat in range(1, repeats + 1):
                # The order of the tools changes with the repeat, so that no tool always runs first.
                turn = repeat % len(subjects)
                for subject in subjects[turn:] + subjects[:turn]:
                    results.append(run_mishap(mishap, subject, repeat, template))
    damage = {(r.mishap, r.damaged) for r in results}
    unequal = sorted({name for name, _ in damage if sum(name == other for other, _ in damage) > 1})
    rows = summary(results, subjects)
    report = {"format": "nurt-bench-mishaps/1", "repeats": repeats, "unequal_damage": unequal, "summary": rows, "runs": [asdict(r) for r in results]}
    out.mkdir(parents=True, exist_ok=True)
    (out / "mishaps.json").write_text(json.dumps(report, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    (out / "mishaps.md").write_text(render(results, subjects, rows, repeats), encoding="utf-8")
    return report

# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
