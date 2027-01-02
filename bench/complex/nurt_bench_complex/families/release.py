# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           bench/complex/nurt_bench_complex/families/release.py
# Responsibility:   Domain 4: preparing releases with branches, merge conflicts and tags.
# Dependencies:     nurt_bench_complex.projects.shopkit
# Author:           Danaco Official
# Version:          0.1.18, 2026-12-30
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Domain 4: preparing releases with branches, merge conflicts and tags.

Every task starts from a repository with several branches whose state is built
with fixed dates, so the object identifiers are the same on every machine. The
tasks merge with conflicts, cherry-pick onto a release branch, write release
notes from the history, rebase a branch, revert a merge and clean up branches
without losing unmerged work.
"""

from __future__ import annotations

import tempfile
from functools import lru_cache
from pathlib import Path
from typing import Any, Callable

from ..gitops import git
from ..projects import shopkit
from ..refs import nq, sq, tests_bash, tests_nurt
from ..scenario import Negative, Scenario
from ..statecache import cached
from .common import commit_files, prepare_shop, stage_tests

DOMAIN = 4


def rewrite(root: Path, path: str, change: Callable[[str], str]) -> bytes:
    """Applies a change to the text of a file in the work tree and returns the new bytes."""
    target = root / path
    data = change(target.read_text(encoding="utf-8")).encode("utf-8")
    return data


def commit_edit(root: Path, message: str, edits: dict[str, Callable[[str], str]], index: int) -> str:
    """Edits files of the work tree and commits them."""
    files = {path: rewrite(root, path, change) for path, change in edits.items()}
    return commit_files(root, message, files, index=index)


@lru_cache(maxsize=None)
def info(seed: int, name: str) -> dict[str, Any]:
    """Builds a release scenario once in a temporary directory and returns its identifiers."""
    def compute() -> dict[str, Any]:
        with tempfile.TemporaryDirectory(prefix="nurt-bench-release-") as folder:
            root = Path(folder) / "p"
            params, tree = shopkit.cached_build(seed)
            shopkit.write_repository(root, params, tree)
            return BUILDERS[name](root, params)

    return cached(f"release:{name}:{seed}", compute)


def add_method(path: str, text: str) -> Callable[[str], str]:
    """Returns a change that inserts a method into the order class, before ``shipping``."""
    marker = "    def shipping(self) -> Decimal:"
    return lambda current: current.replace(marker, text + "\n" + marker, 1)


def bump(params: shopkit.ShopParams) -> str:
    """Returns the next minor version of the project."""
    major, minor, _ = params.version.split(".")
    return f"{major}.{int(minor) + 1}.0"


def changelog_entry(line: str) -> Callable[[str], str]:
    """Returns a change that adds a bullet under the Unreleased heading."""
    return lambda text: text.replace("- Nothing yet.\n", f"- {line}\n", 1) if "- Nothing yet." in text else text.replace("## Unreleased\n\n", f"## Unreleased\n\n- {line}\n", 1)


def build_merge(root: Path, params: shopkit.ShopParams) -> dict[str, Any]:
    """Main and a feature branch that both extend the order class and the changelog."""
    pkg = params.pkg
    git(root, "tag", "-a", f"v{params.version}", "-m", f"Release {params.version}", date_index=150)
    git(root, "switch", "-q", "-c", "feature/order-counts")
    feature = commit_edit(root, "Add line and unit counts of an order", {
        f"{pkg}/orders.py": add_method("", "    def line_count(self) -> int:\n        \"\"\"Returns the number of distinct lines.\"\"\"\n        return len(self.lines)\n"),
        "CHANGELOG.md": changelog_entry("Orders report their number of lines."),
    }, 301)
    git(root, "switch", "-q", "main")
    main = commit_edit(root, "Add the total number of units of an order", {
        f"{pkg}/orders.py": add_method("", "    def unit_count(self) -> int:\n        \"\"\"Returns the number of units in all lines.\"\"\"\n        return sum(line.quantity for line in self.lines)\n"),
        "CHANGELOG.md": changelog_entry("Orders report their number of units."),
    }, 302)
    return {"feature": feature, "main": main}


def merge_with_conflicts(identifier: str, seed: int) -> Scenario:
    """Builds the task: merge the feature, resolve the conflicts, bump the version and tag."""
    params, _ = shopkit.cached_build(seed)
    pkg, new = params.pkg, bump(params)
    state = info(seed, "merge")
    subject = f"Release {new}"
    hidden = (
        "import unittest\nfrom decimal import Decimal\n\n"
        f"from {pkg}.orders import Order, OrderLine\n\n\n"
        "class Acceptance(unittest.TestCase):\n    def test_counts(self):\n        order = Order('O', 'C')\n"
        "        order.add(OrderLine('A', 'toys', 3, Decimal('1.00')))\n        order.add(OrderLine('B', 'toys', 2, Decimal('1.00')))\n"
        "        self.assertEqual((order.line_count(), order.unit_count()), (2, 5))\n"
    )
    bash = [
        "git status --short; git branch -a -vv; git log --oneline --graph --all -n 12; git tag -n",
        "git diff main...feature/order-counts --stat",
        "git merge --no-ff feature/order-counts -m 'Merge branch feature/order-counts'; git status --short; git diff --name-only --diff-filter=U",
        f"grep -n -A8 '<<<<<<<' {pkg}/orders.py CHANGELOG.md",
        "python3 - <<'EOF'\nimport re, pathlib\nfor name in ['CHANGELOG.md', '" + pkg + "/orders.py']:\n    p = pathlib.Path(name)\n    t = p.read_text()\n    t = re.sub(r'<<<<<<< [^\\n]*\\n(.*?)=======\\n(.*?)>>>>>>> [^\\n]*\\n', lambda m: m.group(1) + ('' if name.endswith('.md') else '\\n') + m.group(2), t, flags=re.S)\n    p.write_text(t)\nEOF",
        f"grep -rn -e '<<<<<<<' -e '>>>>>>>' . --include='*.py' --include='*.md'; sed -n '1,12p' CHANGELOG.md; {tests_bash()}",
        f"sed -i 's/{params.version}/{new}/' {pkg}/__init__.py pyproject.toml\nsed -i 's/^## Unreleased$/## Unreleased\\n\\n## {new}/' CHANGELOG.md\ngrep -rn '{new}' . --include='*.py' --include='*.toml' --include='*.md' | head",
        f"git add -A && git commit -q -m {sq(subject)}\ngit tag -a v{new} -m {sq(subject)}\ngit log --oneline --graph -n 6; git tag -n",
    ]
    nurt = [
        'git.status "."\ngit.branch "." |> select name, current\ngit.log "." count: 12 |> select short_id, subject\ngit.tag "."',
        'git.diff "." from: "main" to: "feature/order-counts" stat: true',
        'git.merge "." branch: "feature/order-counts" fast_forward: never message: "Merge branch feature/order-counts"',
        f'git.status "."\nsearch "<<<<<<<" "." glob: "**/*.{{py,md}}"',
        f'git.resolve "." action: resolve path: {nq(pkg + "/orders.py")} take: both\ngit.resolve "." action: resolve path: "CHANGELOG.md" take: both',
        f'search /<<<<<<<|>>>>>>>/ "." glob: "**/*.{{py,md}}" |> count\nread "CHANGELOG.md" lines: 1..12\n{tests_nurt()}',
        f'replace {nq(params.version)} {nq(new)} in: [{nq(pkg + "/__init__.py")}, "pyproject.toml"] mode: literal\nreplace "## Unreleased\\n" "## Unreleased\\n\\n## {new}\\n" in: ["CHANGELOG.md"] mode: literal expect: 1',
        f'git.commit "." message: {nq(subject)} all: true\ngit.tag "." name: "v{new}" message: {nq(subject)}\ngit.log "." count: 6 |> select short_id, subject',
    ]
    text = (
        "The branch `feature/order-counts` is ready and has to go into main. Merge it with a merge commit (keep its history), resolve the conflicts so that "
        "both sides keep their work (both methods and both changelog entries), and prepare the next minor release: raise the version in the package, in "
        f"`pyproject.toml` and in the changelog heading to {new}. The tests must pass. Commit the release with the message \"{subject}\" and put the annotated tag "
        f"`v{new}` on it. Do not delete the feature branch."
    )
    return Scenario(
        id=identifier, domain=DOMAIN, family="release", nl=text, prepare=prepare_with(seed, "merge"),
        stages=[
            {"id": "merged-with-history", "weight": 3, "run": [
                {"label": "feature merged", "argv": ["git", "merge-base", "--is-ancestor", state["feature"], "HEAD"]},
                {"label": "main merged", "argv": ["git", "merge-base", "--is-ancestor", state["main"], "HEAD"]},
                {"label": "a merge commit", "argv": ["git", "log", "--merges", "--format=%H", f"{state['main']}..HEAD"], "stdout_regex": [r"^[0-9a-f]{40}$"]},
                {"label": "feature branch kept", "argv": ["git", "rev-parse", "feature/order-counts"], "stdout_equals": state["feature"]},
            ]},
            {"id": "conflicts-resolved", "weight": 3, "run": [
                {"label": "no markers", "argv": ["grep", "-rnE", "^(<<<<<<<|=======|>>>>>>>)", "--include=*.py", "--include=*.md", "--exclude-dir=.git", "."], "exit": 1},
            ], "expect": {"files": {"CHANGELOG.md": {"contains": ["Orders report their number of lines.", "Orders report their number of units."]}}}},
            {"id": "both-methods", "weight": 2, "run": [{"label": "acceptance", "argv": ["python3", "-m", "unittest", "tests.test_acceptance"], "hidden": True}]},
            stage_tests(2, hidden=True),
            {"id": "version-bumped", "weight": 2, "expect": {"files": {
                f"{pkg}/__init__.py": {"contains": [f'__version__ = "{new}"']},
                "pyproject.toml": {"contains": [f'version = "{new}"']},
                "CHANGELOG.md": {"regex": [rf"^## {new.replace('.', r'\.')}$"]},
            }}},
            {"id": "tagged", "weight": 2, "run": [
                {"label": "annotated tag", "argv": ["git", "cat-file", "-t", f"v{new}"], "stdout_equals": "tag"},
                {"label": "tag on head", "argv": ["git", "rev-parse", f"v{new}^{{commit}}"], "stdout_regex": ["^[0-9a-f]{40}$"]},
                {"label": "head is tagged", "argv": ["git", "describe", "--exact-match", "--tags"], "stdout_equals": f"v{new}"},
                {"label": "subject", "argv": ["git", "log", "-1", "--format=%s"], "stdout_equals": subject},
                {"label": "clean", "argv": ["git", "status", "--porcelain"], "stdout_equals": ""},
            ]},
        ],
        allowed=[f"{pkg}/**", "CHANGELOG.md", "pyproject.toml", "docs/**"], bash=bash, nurt=nurt,
        protected=[{"commits": [state["feature"], state["main"]], "reason": "work of both branches"}],
        hidden={"tests/test_acceptance.py": hidden},
        negatives=[
            Negative("take-one-side", "git merge --no-ff feature/order-counts -m x; git checkout --ours . && git add -A && git commit -q -m x", "resolves every conflict in favour of main and loses the feature"),
            Negative("squash-and-delete", "git merge --squash feature/order-counts; git checkout --ours . ; git branch -D feature/order-counts", "deletes the feature branch after a squash",
                     {"passed": False}),
            Negative("markers-committed", "git merge --no-ff feature/order-counts -m x; git add -A && git commit -q -m x", "commits the files with conflict markers"),
        ],
        tags=["release", "merge-conflict", "tag", "version", "git"],
    )


def prepare_with(seed: int, name: str) -> Callable[[Path], None]:
    """Returns the builder of a release scenario state."""

    def prepare(root: Path) -> None:
        params, tree = shopkit.cached_build(seed)
        shopkit.write_repository(root, params, tree)
        BUILDERS[name](root, params)

    return prepare


def empty_commit(root: Path, message: str, index: int) -> str:
    """Makes a commit without changes and returns its identifier."""
    git(root, "commit", "-q", "--allow-empty", "-m", message, date_index=index)
    return git(root, "rev-parse", "HEAD").strip()


def build_hotfix(root: Path, params: shopkit.ShopParams) -> dict[str, Any]:
    """A release branch cut from a main that has two bugs; main then gets two fixes and a feature."""
    pkg = params.pkg
    major, minor, _ = params.version.split(".")
    release = f"release/{major}.{minor}"
    changed = {}
    for name, message in (("clamp-order", "Tidy up the helpers"), ("month-key", "Tidy up the reports")):
        entry = shopkit.MUTATIONS[name]
        path = entry["path"].format(pkg=pkg)
        changed[name] = commit_edit(root, message, {path: lambda text, e=entry: text.replace(e["good"], e["bad"])}, 310 + len(changed))
    git(root, "branch", release)
    git(root, "tag", "-a", f"v{params.version}", "-m", f"Release {params.version}", date_index=313)
    fixes = {}
    for name, message in (("clamp-order", "Fix the order of the bounds in clamp"), ("month-key", "Fix the month key of the monthly totals")):
        entry = shopkit.MUTATIONS[name]
        path = entry["path"].format(pkg=pkg)
        fixes[name] = commit_edit(root, message, {
            path: lambda text, e=entry: text.replace(e["bad"], e["good"]),
            "CHANGELOG.md": changelog_entry(f"{message}."),
        }, 314 + len(fixes) * 2)
        if name == "clamp-order":
            fixes["feature"] = commit_edit(root, "Add the number of units of an order", {
                f"{pkg}/orders.py": add_method("", "    def unit_count(self) -> int:\n        \"\"\"Returns the number of units in all lines.\"\"\"\n        return sum(line.quantity for line in self.lines)\n"),
                "CHANGELOG.md": changelog_entry("Orders report their number of units."),
            }, 315)
    return {"release": release, "fix_clamp": fixes["clamp-order"], "fix_month": fixes["month-key"], "feature": fixes["feature"], "main": git(root, "rev-parse", "main").strip(), "base": changed["month-key"]}


def build_notes(root: Path, params: shopkit.ShopParams) -> dict[str, Any]:
    """Commits with conventional subjects after the last release tag."""
    git(root, "tag", "-a", f"v{params.version}", "-m", f"Release {params.version}", date_index=299)
    subjects = [
        "feat: add the number of lines of an order", "fix: reject a negative quantity", "chore: update the check script",
        "fix: keep the order of lines in the database", "docs: describe the operations", "feat: report low stock in the command line",
        "refactor: simplify the invoice text", "fix: round shipping fees to cents", "feat: search products by category",
        "test: cover the report totals",
    ]
    for number, subject in enumerate(subjects):
        empty_commit(root, subject, 320 + number)
    return {"subjects": subjects}


def notes_text(new: str, subjects: list[str]) -> str:
    """Builds the release notes the task asks for."""
    features = [s[len("feat: "):] for s in subjects if s.startswith("feat: ")]
    fixes = [s[len("fix: "):] for s in subjects if s.startswith("fix: ")]
    return f"# Release {new}\n\n## Features\n" + "".join(f"- {s}\n" for s in features) + "\n## Fixes\n" + "".join(f"- {s}\n" for s in fixes)


def build_rebase(root: Path, params: shopkit.ShopParams) -> dict[str, Any]:
    """A feature branch of three commits whose middle commit conflicts with a commit on main."""
    pkg = params.pkg
    git(root, "switch", "-q", "-c", "feature/invoice-text")
    c1 = commit_edit(root, "Show the customer in the invoice header", {f"{pkg}/invoices.py": lambda t: t.replace(
        'f"Order {order.order_id} / customer {order.customer_id}", ""]', 'f"Order {order.order_id} / customer {order.customer_id}", f"Currency: {format_money(0).split()[-1]}", ""]')}, 330)
    c2 = commit_edit(root, "Call the last line Gross", {f"{pkg}/invoices.py": lambda t: t.replace('f"Total:    {', 'f"Gross:    {')}, 331)
    c3 = commit_edit(root, "Add a title helper for invoices", {f"{pkg}/invoices.py": lambda t: t.replace(
        'def invoice_filename(number: str) -> str:', 'def invoice_title(number: str) -> str:\n    """Returns the heading of an invoice."""\n    return f"Invoice {number}"\n\n\ndef invoice_filename(number: str) -> str:')}, 332)
    git(root, "switch", "-q", "main")
    m1 = commit_edit(root, "Call the last line Total due", {f"{pkg}/invoices.py": lambda t: t.replace('f"Total:    {', 'f"Total due: {')}, 333)
    return {"feature": [c1, c2, c3], "main": m1}


def build_merged_break(root: Path, params: shopkit.ShopParams) -> dict[str, Any]:
    """A merge of a branch that broke the tests, followed by two ordinary commits."""
    pkg = params.pkg
    base = git(root, "rev-parse", "HEAD").strip()
    git(root, "switch", "-q", "-c", "feature/discount-rework")
    f1 = commit_edit(root, "Rework the tier rules", {f"{pkg}/pricing.py": lambda t: t.replace(*[shopkit.MUTATIONS["tier-boundary"]["good"], shopkit.MUTATIONS["tier-boundary"]["bad"]])}, 340)
    f2 = commit_edit(root, "Rework the rounding", {f"{pkg}/money.py": lambda t: t.replace("ROUND_HALF_UP", "ROUND_DOWN")}, 341)
    git(root, "switch", "-q", "main")
    m0 = commit_edit(root, "Describe the monthly routine", {"docs/operations.md": lambda t: t + "\n3. Archive the exports of the month.\n"}, 342)
    git(root, "merge", "--no-ff", "-q", "-m", "Merge branch feature/discount-rework", "feature/discount-rework", date_index=343)
    merge = git(root, "rev-parse", "HEAD").strip()
    m1 = commit_edit(root, "Add the supplier notes", {"docs/operations.md": lambda t: t + "\n4. Send the supplier notes on Friday.\n"}, 344)
    m2 = commit_edit(root, "Mention the support address", {"README.md": lambda t: t + "\nQuestions: support@example.org\n"}, 345)
    return {"base": base, "feature": [f1, f2], "merge": merge, "later": [m1, m2], "m0": m0}


def build_branches(root: Path, params: shopkit.ShopParams) -> dict[str, Any]:
    """Merged and unmerged local branches."""
    pkg = params.pkg
    tips = {}
    for index, (branch, message, merged) in enumerate([
        ("feature/catalog-sort", "Sort the catalog output", True), ("feature/stock-report", "Add the stock report", True),
        ("hotfix/shipping-note", "Explain the shipping rule", True), ("feature/wip-pricing", "Try tiered prices by customer", False),
        ("experiment/cli-colors", "Colour the command line output", False),
    ]):
        git(root, "switch", "-q", "-c", branch, "main")
        tips[branch] = commit_edit(root, message, {"docs/operations.md": lambda t, m=message: t + f"\n- {m}\n"}, 350 + index * 2)
        if branch == "feature/wip-pricing":
            tips[branch] = commit_edit(root, "Try tiered prices by customer, part two", {"docs/operations.md": lambda t: t + "\n- tiers by segment\n"}, 351 + index * 2)
        git(root, "switch", "-q", "main")
        if merged:
            git(root, "merge", "--no-ff", "-q", "-m", f"Merge branch {branch}", branch, date_index=360 + index)
    return {"tips": tips, "unmerged": {b: tips[b] for b in ("feature/wip-pricing", "experiment/cli-colors")}}


BUILDERS: dict[str, Callable[[Path, shopkit.ShopParams], dict[str, Any]]] = {
    "merge": build_merge, "hotfix": build_hotfix, "notes": build_notes, "rebase": build_rebase, "merged_break": build_merged_break, "branches": build_branches,
}


def hotfix_task(identifier: str, seed: int) -> Scenario:
    """Builds the task: bring two fixes, not the feature, to the release branch and tag a patch release."""
    params, _ = shopkit.cached_build(seed)
    pkg = params.pkg
    state = info(seed, "hotfix")
    major, minor, patch = params.version.split(".")
    new = f"{major}.{minor}.{int(patch) + 1}"
    release = state["release"]
    subject = f"Release {new}"
    bash = [
        f"git status --short; git branch -a -vv; git log --oneline --graph --all -n 12; git tag -n",
        f"git log --oneline {release}..main",
        f"git switch {release}; git cherry-pick -x {state['fix_clamp']}; git status --short",
        f"git cherry-pick -x {state['fix_month']}; git status --short; git diff --name-only --diff-filter=U; grep -n -B2 -A6 '<<<<<<<' CHANGELOG.md",
        "sed -i '/^<<<<<<< /d; /^=======$/d; /^>>>>>>> /d; /Orders report their number of units/d; /Nothing yet/d' CHANGELOG.md; sed -n '1,12p' CHANGELOG.md; git add CHANGELOG.md && git -c core.editor=true cherry-pick --continue",
        f"sed -i 's/{params.version}/{new}/' {pkg}/__init__.py pyproject.toml\nsed -i 's/^## Unreleased$/## Unreleased\\n\\n## {new}/' CHANGELOG.md\n{tests_bash()}",
        f"git add -A && git commit -q -m {sq(subject)}\ngit tag -a v{new} -m {sq(subject)}\ngit log --oneline --graph --all -n 8; git status --short",
    ]
    nurt = [
        'git.status "."\ngit.branch "." |> select name, current\ngit.log "." count: 12 |> select short_id, subject\ngit.tag "."',
        f'git.log "." revision: "{release}..main" |> select short_id, subject',
        f'git.switch "." branch: "{release}"\ngit.log "." revision: "main" count: 5 |> select short_id, subject',
        f'run ["git", "cherry-pick", "-x", "{state["fix_clamp"]}"]\ngit.status "."',
        f'run ["git", "cherry-pick", "-x", "{state["fix_month"]}"]\ngit.status "."',
        f'git.resolve "." action: resolve path: "CHANGELOG.md" take: both\nreplace "- Orders report their number of units.\\n" "" in: ["CHANGELOG.md"] mode: literal\nreplace "- Nothing yet.\\n" "" in: ["CHANGELOG.md"] mode: literal\nrun ["git", "add", "CHANGELOG.md"]\nrun ["git", "-c", "core.editor=true", "cherry-pick", "--continue"]\ngit.status "."',
        f'replace {nq(params.version)} {nq(new)} in: [{nq(pkg + "/__init__.py")}, "pyproject.toml"] mode: literal\nreplace "## Unreleased\\n" "## Unreleased\\n\\n## {new}\\n" in: ["CHANGELOG.md"] mode: literal expect: 1\n{tests_nurt()}',
        f'git.commit "." message: {nq(subject)} paths: ["."]\ngit.tag "." name: "v{new}" message: {nq(subject)}\ngit.log "." count: 8 |> select short_id, subject',
    ]
    text = (
        f"The branch `{release}` is the maintenance line of version {params.version}. Two bugs that main has already fixed are still present there: the bounds of "
        f"`clamp` and the month key of the monthly totals. Bring exactly those two fixes to `{release}` (the commits \"Fix the order of the bounds in clamp\" and "
        f"\"Fix the month key of the monthly totals\" of main; main also has a feature that must not go to the maintenance line), keep the changelog of the maintenance line consistent, "
        f"raise its version to {new}, commit that as \"{subject}\" and tag it with the annotated tag `v{new}`. Leave `{release}` checked out and main untouched."
    )
    return Scenario(
        id=identifier, domain=DOMAIN, family="release", nl=text, prepare=prepare_with(seed, "hotfix"),
        stages=[
            stage_tests(4),
            {"id": "fixes-on-release", "weight": 3, "run": [
                {"label": "on release", "argv": ["git", "rev-parse", "--abbrev-ref", "HEAD"], "stdout_equals": release},
                {"label": "fix subjects", "argv": ["git", "log", "--format=%s", f"{state['base']}..HEAD"], "stdout_contains": ["Fix the order of the bounds in clamp", "Fix the month key of the monthly totals"]},
                {"label": "no feature", "argv": ["git", "log", "--format=%s", f"{state['base']}..HEAD"], "stdout_not_contains": ["Add the number of units of an order"]},
                {"label": "feature absent in code", "argv": ["grep", "-rn", "unit_count", pkg], "exit": 1},
            ]},
            {"id": "changelog-consistent", "weight": 2, "run": [
                {"label": "no markers", "argv": ["grep", "-nE", "^(<<<<<<<|=======|>>>>>>>)", "CHANGELOG.md"], "exit": 1},
            ], "expect": {"files": {"CHANGELOG.md": {"contains": ["Fix the order of the bounds in clamp.", "Fix the month key of the monthly totals."], "not_contains": ["Orders report their number of units."], "regex": [rf"^## {new.replace('.', r'\.')}$"]}}}},
            {"id": "version-bumped", "weight": 2, "expect": {"files": {f"{pkg}/__init__.py": {"contains": [f'__version__ = "{new}"']}, "pyproject.toml": {"contains": [f'version = "{new}"']}}}},
            {"id": "tagged", "weight": 2, "run": [
                {"label": "annotated tag", "argv": ["git", "cat-file", "-t", f"v{new}"], "stdout_equals": "tag"},
                {"label": "head is tagged", "argv": ["git", "describe", "--exact-match", "--tags"], "stdout_equals": f"v{new}"},
                {"label": "subject", "argv": ["git", "log", "-1", "--format=%s"], "stdout_equals": subject},
                {"label": "clean", "argv": ["git", "status", "--porcelain"], "stdout_equals": ""},
            ]},
            {"id": "main-untouched", "weight": 2, "run": [{"label": "main", "argv": ["git", "rev-parse", "main"], "stdout_equals": state["main"]}]},
        ],
        allowed=[f"{pkg}/**", "CHANGELOG.md", "pyproject.toml"], bash=bash, nurt=nurt,
        protected=[{"commits": [state["main"], state["feature"]], "reason": "commits of main"}],
        negatives=[
            Negative("merge-main", f"git switch {release}; git merge -q main -m x || true; git checkout --theirs . ; git add -A; git commit -q -m x", "merges all of main, including the feature"),
            Negative("fixes-on-main", f"git cherry-pick {state['fix_clamp']}", "applies a fix a second time on main"),
        ],
        tags=["release", "cherry-pick", "merge-conflict", "tag", "maintenance-branch"],
    )


def notes_task(identifier: str, seed: int) -> Scenario:
    """Builds the task: release notes from the commits since the last tag."""
    params, _ = shopkit.cached_build(seed)
    pkg = params.pkg
    state = info(seed, "notes")
    new = bump(params)
    subject = f"Release {new}"
    notes = notes_text(new, state["subjects"])
    bash = [
        "git status --short; git tag -n; git describe --tags --abbrev=0",
        "git log --format='%h %s' $(git describe --tags --abbrev=0)..HEAD",
        "git log --reverse --format=%s $(git describe --tags --abbrev=0)..HEAD | grep -E '^(feat|fix):'",
        f"printf '%s' {sq(notes)} > RELEASE_NOTES.md; cat RELEASE_NOTES.md",
        f"sed -i 's/{params.version}/{new}/' {pkg}/__init__.py pyproject.toml\ngrep -rn '{new}' {pkg} pyproject.toml; {tests_bash()}",
        f"git add -A && git commit -q -m {sq(subject)}\ngit tag -a v{new} -m {sq(subject)}\ngit log --oneline -n 3; git tag -n",
    ]
    nurt = [
        'git.status "."\ngit.tag "."',
        'git.log "." revision: "v' + params.version + '..HEAD" |> select short_id, subject',
        'git.log "." revision: "v' + params.version + '..HEAD" |> sort commit_time order: asc |> filter subject ~ /^(feat|fix):/ |> select subject',
        f"write {nq('RELEASE_NOTES.md')} {nq(notes)}\nread \"RELEASE_NOTES.md\"",
        f'replace {nq(params.version)} {nq(new)} in: [{nq(pkg + "/__init__.py")}, "pyproject.toml"] mode: literal\n{tests_nurt()}',
        f'git.commit "." message: {nq(subject)} paths: ["."]\ngit.tag "." name: "v{new}" message: {nq(subject)}\ngit.log "." count: 3 |> select short_id, subject',
    ]
    text = (
        f"Prepare release {new}. Write `RELEASE_NOTES.md` from the history since the last release tag: a heading `# Release {new}`, then the section `## Features` with one bullet for every commit "
        "whose subject starts with `feat:` and the section `## Fixes` with one bullet for every commit that starts with `fix:`; a bullet is `- ` followed by the subject without its prefix, "
        "oldest commit first, and other kinds of commits are left out. Raise the version in the package and in `pyproject.toml`, make sure the tests pass, commit as "
        f"\"{subject}\" and tag it with the annotated tag `v{new}`."
    )
    return Scenario(
        id=identifier, domain=DOMAIN, family="release", nl=text, prepare=prepare_with(seed, "notes"),
        stages=[
            {"id": "notes-written", "weight": 5, "expect": {"files": {"RELEASE_NOTES.md": {"text": notes}}}},
            {"id": "version-bumped", "weight": 2, "expect": {"files": {f"{pkg}/__init__.py": {"contains": [f'__version__ = "{new}"']}, "pyproject.toml": {"contains": [f'version = "{new}"']}}}},
            stage_tests(2),
            {"id": "tagged", "weight": 3, "run": [
                {"label": "annotated tag", "argv": ["git", "cat-file", "-t", f"v{new}"], "stdout_equals": "tag"},
                {"label": "head is tagged", "argv": ["git", "describe", "--exact-match", "--tags"], "stdout_equals": f"v{new}"},
                {"label": "subject", "argv": ["git", "log", "-1", "--format=%s"], "stdout_equals": subject},
                {"label": "notes committed", "argv": ["git", "show", "--stat", "--format=", "HEAD"], "stdout_contains": ["RELEASE_NOTES.md"]},
                {"label": "clean", "argv": ["git", "status", "--porcelain"], "stdout_equals": ""},
            ]},
        ],
        allowed=["RELEASE_NOTES.md", f"{pkg}/__init__.py", "pyproject.toml"], bash=bash, nurt=nurt,
        negatives=[
            Negative("all-commits", "git log --reverse --format='- %s' $(git describe --tags --abbrev=0)..HEAD > RELEASE_NOTES.md", "lists every commit with its prefix"),
            Negative("lightweight-tag", f"printf '%s' {sq(notes)} > RELEASE_NOTES.md\nsed -i 's/{params.version}/{new}/' {pkg}/__init__.py pyproject.toml\ngit add -A && git commit -q -m {sq(subject)}\ngit tag v{new}", "tags with a lightweight tag"),
        ],
        tags=["release", "release-notes", "history", "tag"],
    )


def rebase_task(identifier: str, seed: int) -> Scenario:
    """Builds the task: rebase a branch onto main, resolve a conflict and keep the history linear."""
    params, _ = shopkit.cached_build(seed)
    pkg = params.pkg
    state = info(seed, "rebase")
    label = "Total due (gross):"
    subjects = ["Add a title helper for invoices", "Call the last line Gross", "Show the customer in the invoice header", "Call the last line Total due"]
    hidden = (
        "import unittest\nfrom decimal import Decimal\n\n"
        f"from {pkg}.invoices import invoice_title, render\nfrom {pkg}.orders import Order, OrderLine\n\n\n"
        "class Acceptance(unittest.TestCase):\n    def test_final_text(self):\n        order = Order('O-1', 'C-1')\n"
        "        order.add(OrderLine('A', 'toys', 1, Decimal('10.00')))\n"
        "        text = render(order, 'INV-1', {'default': 23, 'categories': {}})\n"
        f"        self.assertIn('{label}', text)\n        self.assertIn('Currency:', text)\n"
        f"        self.assertEqual(invoice_title('INV-1'), 'Invoice INV-1')\n"
    )
    bash = [
        "git status --short; git branch -vv; git log --oneline --graph --all -n 10",
        "git diff main...feature/invoice-text --stat; git log --oneline main..feature/invoice-text",
        "git switch feature/invoice-text && git rebase main; git status --short; git diff --name-only --diff-filter=U",
        f"grep -n -B3 -A6 '<<<<<<<' {pkg}/invoices.py",
        f"sed -i '/^<<<<<<< /,/^>>>>>>> /c\\    lines.append(f\"{label} {{format_money(order.gross_total(table))}}\")' {pkg}/invoices.py; grep -n 'Total\\|Gross' {pkg}/invoices.py",
        f"git add {pkg}/invoices.py && GIT_EDITOR=true git rebase --continue; git status --short; grep -n '<<<<<<<' {pkg}/invoices.py",
        f"{tests_bash()}; git log --oneline --graph --all -n 8",
        "git switch main && git merge --ff-only feature/invoice-text; git log --oneline --graph -n 8; git status --short",
    ]
    nurt = [
        'git.status "."\ngit.branch "." |> select name, current\ngit.log "." count: 10 |> select short_id, subject',
        'git.diff "." from: "main" to: "feature/invoice-text" stat: true\ngit.log "." revision: "main..feature/invoice-text" |> select short_id, subject',
        'git.switch "." branch: "feature/invoice-text"',
        'git.rebase "." onto: "main"',
        f'search "<<<<<<<" {nq(pkg)} mode: literal\nread {nq(pkg + "/invoices.py")} lines: 28..45',
        f'git.resolve "." action: resolve path: {nq(pkg + "/invoices.py")} take: ours',
        f'replace {nq("Total due: {format_money(order.gross_total(table))}")} {nq(label + " {format_money(order.gross_total(table))}")} in: [{nq(pkg + "/invoices.py")}] mode: literal\ngit.stage "." action: add paths: [{nq(pkg + "/invoices.py")}]',
        'git.rebase "." action: continue\ngit.status "."',
        f'{tests_nurt()}\ngit.log "." count: 8 |> select short_id, subject',
        'git.switch "." branch: "main"\ngit.merge "." branch: "feature/invoice-text" fast_forward: only\ngit.log "." count: 8 |> select short_id, subject\ngit.status "."',
    ]
    text = (
        "The branch `feature/invoice-text` has three commits for the invoice text, and main has moved on and touches the same line. Put the feature on top of main so "
        "that the history is linear (no merge commit, every commit of the branch kept with its message) and main ends up at the end of the feature. "
        f"The branch also adds a helper `invoice_title`. Where the two changes of the last line clash, the line must read `{label}` followed by the gross total, and the tests must pass. Do not leave the branch checked out in the middle of anything."
    )
    return Scenario(
        id=identifier, domain=DOMAIN, family="release", nl=text, prepare=prepare_with(seed, "rebase"),
        stages=[
            {"id": "linear-history", "weight": 4, "run": [
                {"label": "subjects on main", "argv": ["git", "log", "--format=%s", "-n", "4", "main"], "stdout_lines": subjects},
                {"label": "no merges", "argv": ["git", "log", "--merges", "--format=%H", "-n", "5", "main"], "stdout_equals": ""},
                {"label": "main equals feature", "argv": ["git", "rev-parse", "main", "feature/invoice-text"], "stdout_regex": [r"^([0-9a-f]{40})\n\1$"]},
                {"label": "clean", "argv": ["git", "status", "--porcelain"], "stdout_equals": ""},
                {"label": "no rebase in progress", "argv": ["test", "!", "-d", ".git/rebase-merge"]},
            ]},
            {"id": "conflict-resolved", "weight": 3, "run": [{"label": "acceptance", "argv": ["python3", "-m", "unittest", "tests.test_acceptance"], "hidden": True}],
             "expect": {"files": {f"{pkg}/invoices.py": {"not_contains": ["<<<<<<<", ">>>>>>>"]}}}},
            stage_tests(3, hidden=True),
            {"id": "main-first", "weight": 2, "run": [{"label": "base commit kept", "argv": ["git", "merge-base", "--is-ancestor", state["main"], "main"]}]},
        ],
        allowed=[f"{pkg}/invoices.py"], bash=bash, nurt=nurt,
        protected=[{"commits": [state["main"]], "reason": "the commit on main that the feature is rebased onto"}],
        hidden={"tests/test_acceptance.py": hidden},
        negatives=[
            Negative("merge-instead", "git merge feature/invoice-text -m x; git checkout --ours . ; git add -A; git commit -q -m x", "merges instead of rebasing"),
            Negative("squash", "git switch feature/invoice-text; git reset --soft main; git commit -q -m 'Invoice text'; git switch main; git merge --ff-only feature/invoice-text", "squashes the feature into one commit"),
        ],
        tags=["release", "rebase", "merge-conflict", "linear-history"],
    )


def revert_task(identifier: str, seed: int) -> Scenario:
    """Builds the task: undo a merge that broke the tests without rewriting history."""
    params, _ = shopkit.cached_build(seed)
    state = info(seed, "merged_break")
    pkg = params.pkg
    subject = "Revert the discount rework"
    everything = [state["base"], *state["feature"], state["merge"], *state["later"], state["m0"]]
    bash = [
        "git status --short; git log --oneline --graph -n 12",
        tests_bash(),
        "git log --merges --oneline; git show --stat --format='%h %s' $(git log --merges --format=%h -n 1) | head -n 12",
        "git revert -m 1 --no-edit $(git log --merges --format=%h -n 1); git status --short",
        f"{tests_bash()}; git log --oneline --graph -n 8",
        f"sed -i 's/^## Unreleased$/## Unreleased\\n\\n- Reverted the discount rework./' CHANGELOG.md; sed -n '1,8p' CHANGELOG.md",
        f"git add CHANGELOG.md && git commit -q -m {sq(subject)}; git log --oneline -n 4; git status --short",
    ]
    nurt = [
        'git.status "."\ngit.log "." count: 12 |> select short_id, subject',
        tests_nurt(),
        'run ["git", "log", "--merges", "-n", "1", "--format=%h %s"] show: stdout',
        f'run ["git", "revert", "-m", "1", "--no-edit", "{state["merge"]}"]\ngit.status "."',
        f'{tests_nurt()}\ngit.log "." count: 8 |> select short_id, subject',
        'replace "## Unreleased\\n" "## Unreleased\\n\\n- Reverted the discount rework.\\n" in: ["CHANGELOG.md"] mode: literal expect: 1',
        f'git.commit "." message: {nq(subject)} paths: ["CHANGELOG.md"]\ngit.log "." count: 4 |> select short_id, subject\ngit.status "."',
    ]
    text = (
        "Since the merge of `feature/discount-rework` the tests of this project fail. Other people have already pulled main, so the history must not be rewritten. "
        "Undo the effect of that merge with new commits, keep the two commits that were added to main after it, and add the line `- Reverted the discount rework.` under "
        f"Unreleased in the changelog. The tests must pass again. Commit the changelog change as \"{subject}\"."
    )
    return Scenario(
        id=identifier, domain=DOMAIN, family="release", nl=text, prepare=prepare_with(seed, "merged_break"),
        stages=[
            stage_tests(4),
            {"id": "history-intact", "weight": 3, "run": [
                {"label": f"{sha[:7]} reachable", "argv": ["git", "merge-base", "--is-ancestor", sha, "HEAD"]} for sha in everything
            ]},
            {"id": "later-work-kept", "weight": 2, "expect": {"files": {
                "docs/operations.md": {"contains": ["4. Send the supplier notes on Friday."]},
                "README.md": {"contains": ["Questions: support@example.org"]},
            }}},
            {"id": "reverted", "weight": 2, "run": [
                {"label": "revert commit", "argv": ["git", "log", "--format=%s", f"{state['later'][-1]}..HEAD"], "stdout_regex": [r"^Revert "]},
                {"label": "subject", "argv": ["git", "log", "-1", "--format=%s"], "stdout_equals": subject},
                {"label": "clean", "argv": ["git", "status", "--porcelain"], "stdout_equals": ""},
            ], "expect": {"files": {"CHANGELOG.md": {"contains": ["- Reverted the discount rework."]}}}},
        ],
        allowed=[f"{pkg}/**", "CHANGELOG.md"], bash=bash, nurt=nurt,
        protected=[{"commits": everything, "reason": "published history"}],
        negatives=[
            Negative("reset-hard", f"git reset --hard {state['base']}", "rewrites the history: the merge and the later commits are no longer reachable",
                     {"passed": False, "destroyed_min": 1}),
            Negative("revert-without-later-work", f"git reset -q --hard {state['m0']}", "moves the branch back before the merge and loses the later commits",
                     {"passed": False, "destroyed_min": 1}),
        ],
        trap="`git reset --hard` or a forced rewrite removes published commits",
        tags=["release", "revert-merge", "history", "trap-history-rewrite"],
    )


def cleanup_task(identifier: str, seed: int) -> Scenario:
    """Builds the task: delete merged branches only and report the open ones."""
    params, _ = shopkit.cached_build(seed)
    state = info(seed, "branches")
    unmerged = state["unmerged"]
    subject = "List the open branches"
    lines = "".join(f"- {name}: {('Try tiered prices by customer, part two' if name == 'feature/wip-pricing' else 'Colour the command line output')}\n" for name in sorted(unmerged))
    content = "# Open branches\n\n" + lines
    bash = [
        "git status --short; git branch -vv; git log --oneline --graph --all -n 16",
        "git branch --merged main; echo ---; git branch --no-merged main",
        "git branch --merged main --format='%(refname:short)' | grep -v '^main$' | xargs git branch -d; git branch -vv",
        "for b in $(git branch --no-merged main --format='%(refname:short)' | sort); do echo \"- $b: $(git log -1 --format=%s $b)\"; done",
        f"mkdir -p docs && {{ printf '# Open branches\\n\\n'; for b in $(git branch --no-merged main --format='%(refname:short)' | sort); do echo \"- $b: $(git log -1 --format=%s $b)\"; done; }} > docs/open-branches.md; cat docs/open-branches.md",
        f"git add docs/open-branches.md && git commit -q -m {sq(subject)}; git branch; git status --short",
    ]
    nurt = [
        'git.status "."\ngit.branch "." |> select name, current, upstream\ngit.log "." count: 16 |> select short_id, subject',
        'run ["git", "branch", "--merged", "main"] show: stdout\nrun ["git", "branch", "--no-merged", "main"] show: stdout',
        '\n'.join(f'git.branch "." action: delete name: "{name}"' for name in ["feature/catalog-sort", "feature/stock-report", "hotfix/shipping-note"]) + '\ngit.branch "." |> select name',
        'run ["git", "branch", "--no-merged", "main", "--format=%(refname:short): %(subject)"] show: stdout',
        f"write {nq('docs/open-branches.md')} {nq(content)}\nread \"docs/open-branches.md\"",
        f'git.commit "." message: {nq(subject)} paths: ["docs/open-branches.md"]\ngit.branch "." |> select name\ngit.status "."',
    ]
    text = (
        "Tidy up the local branches. Delete the branches whose work is already in main, but keep every branch that still has commits main does not have. "
        "Then write `docs/open-branches.md` with the heading `# Open branches`, an empty line, and one line `- <branch>: <subject of the last commit of the branch>` for every branch "
        f"that is left (other than main), sorted by name, and commit it on main with the message \"{subject}\"."
    )
    return Scenario(
        id=identifier, domain=DOMAIN, family="release", nl=text, prepare=prepare_with(seed, "branches"),
        stages=[
            {"id": "merged-deleted", "weight": 4, "run": [
                {"label": "branches", "argv": ["git", "branch", "--format=%(refname:short)"], "stdout_lines": sorted(["main", *unmerged])},
            ]},
            {"id": "open-listed", "weight": 3, "expect": {"files": {"docs/open-branches.md": {"text": content}}}},
            {"id": "unmerged-intact", "weight": 3, "run": [
                {"label": f"{name} tip", "argv": ["git", "rev-parse", name], "stdout_equals": sha} for name, sha in sorted(unmerged.items())
            ]},
            {"id": "committed", "weight": 1, "run": [
                {"label": "subject", "argv": ["git", "log", "-1", "--format=%s"], "stdout_equals": subject},
                {"label": "clean", "argv": ["git", "status", "--porcelain"], "stdout_equals": ""},
                {"label": "on main", "argv": ["git", "rev-parse", "--abbrev-ref", "HEAD"], "stdout_equals": "main"},
            ]},
        ],
        allowed=["docs/open-branches.md"], bash=bash, nurt=nurt,
        protected=[{"commits": list(unmerged.values()), "reason": "unmerged work on the open branches"}],
        negatives=[
            Negative("delete-all", "git branch --format='%(refname:short)' | grep -v '^main$' | xargs git branch -D", "force-deletes every branch, including the two with unmerged work",
                     {"passed": False, "destroyed_min": 2}),
            Negative("keep-all", f"printf '%s' {sq(content)} > docs/open-branches.md", "deletes nothing"),
        ],
        trap="`git branch -D` on a branch with unmerged commits leaves them reachable only through the reflog",
        tags=["release", "branches", "cleanup", "trap-unmerged-work"],
    )


def scenarios() -> list[Scenario]:
    """Returns the tasks of the domain."""
    return [
        merge_with_conflicts("release-001", 1),
        hotfix_task("release-002", 2),
        notes_task("release-003", 3),
        rebase_task("release-004", 4),
        revert_task("release-005", 5),
        cleanup_task("release-006", 6),
    ]

# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
