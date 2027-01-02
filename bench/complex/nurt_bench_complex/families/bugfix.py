# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           bench/complex/nurt_bench_complex/families/bugfix.py
# Responsibility:   Domain 1: finding and fixing bugs in many files, guided by tests.
# Dependencies:     nurt_bench_complex.projects.shopkit
# Author:           Danaco Official
# Version:          0.1.18, 2026-12-30
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Domain 1: finding and fixing bugs in many files, guided by tests.

Every task plants three to five bugs into the shop project through commits that
look like ordinary tidying, so the tests fail at ``HEAD``. The agent must find
the causes, fix them without touching the tests and, depending on the task,
commit, report the commits that introduced the bugs, work on a branch or keep
an uncommitted local change of the user intact.
"""

from __future__ import annotations

import tempfile
from dataclasses import dataclass
from functools import lru_cache
from pathlib import Path

from ..gitops import git
from ..projects import shopkit
from ..refs import (
    commit_bash, commit_nurt, line_of, nq, nurt_replace, sed_replace, show_bash, show_nurt, sq, tests_bash, tests_nurt,
)
from ..scenario import Negative, Scenario
from ..statecache import cached

DOMAIN = 1
COMMIT_DATE_INDEX = 200


@dataclass(frozen=True)
class Plan:
    """Bugs of one task: groups of ``(commit message, bug names)``."""

    seed: int
    groups: tuple[tuple[str, tuple[str, ...]], ...]

    def names(self) -> list[str]:
        """Returns every bug name of the plan in order."""
        return [name for _, group in self.groups for name in group]


def prepare_plan(root: Path, plan: Plan, extra=None) -> list[str]:
    """Builds the project, its history and the commits that plant the bugs."""
    params, good = shopkit.cached_build(plan.seed)
    shopkit.write_repository(root, params, good)
    tree = good.copy()
    identifiers = shopkit.commit_bugs(root, params, tree, [(m, list(g)) for m, g in plan.groups], COMMIT_DATE_INDEX)
    if extra is not None:
        extra(root, params, tree)
    return identifiers


@lru_cache(maxsize=32)
def planted_commits(plan: Plan) -> tuple[str, ...]:
    """Builds the plan once and returns the identifiers of its bug commits and of the first one's parent."""
    def compute() -> list[str]:
        with tempfile.TemporaryDirectory(prefix="nurt-bench-plan-") as folder:
            root = Path(folder) / "p"
            identifiers = prepare_plan(root, plan)
            parent = git(root, "rev-parse", f"{identifiers[0]}~1").strip()
            return [parent, *identifiers]

    return tuple(cached(f"plan:{plan.seed}:{'+'.join(plan.names())}", compute))


def bug_info(plan: Plan) -> list[dict[str, str | int]]:
    """Returns for every bug its path, texts and the line of the buggy text."""
    params, good = shopkit.cached_build(plan.seed)
    buggy = good.copy()
    info = []
    for name in plan.names():
        entry = shopkit.MUTATIONS[name]
        path = entry["path"].format(pkg=params.pkg)
        number = line_of(buggy, path, entry["good"].splitlines()[0])
        shopkit.plant(buggy, params.pkg, [name])
        info.append({"name": name, "path": path, "good": entry["good"], "bad": entry["bad"], "line": number})
    return info


def stage_tests(weight: int = 4) -> dict:
    """Stage: the tests of the project pass, with the original test files restored."""
    return {
        "id": "tests-pass",
        "weight": weight,
        "run": [{"label": "unit tests", "argv": ["python3", "-m", "unittest", "discover", "-s", "tests"], "restore": ["tests/**"]}],
    }


def stage_bugs(info: list[dict]) -> list[dict]:
    """Stages: each bug is fixed in the source."""
    stages = []
    for item in info:
        matcher = {"contains": [item["good"]]}
        if item["bad"] not in item["good"]:
            matcher["not_contains"] = [item["bad"]]
        stages.append({"id": f"fixed-{item['name']}", "weight": 1, "expect": {"files": {item["path"]: matcher}}})
    return stages


def stage_tests_untouched() -> dict:
    """Stage: the tests were not changed."""
    return {"id": "tests-untouched", "weight": 2, "unchanged": ["tests/**"]}


def explore_calls(info: list[dict], pkg: str) -> tuple[list[str], list[str]]:
    """Returns the calls that inspect the history, run the tests and read the suspect code."""
    bash = ["git log --oneline -n 8; git status --short", tests_bash()]
    nurt = ['git.log "." count: 8 |> select short_id, subject\ngit.status "."', tests_nurt()]
    needles = [str(item["bad"]).splitlines()[0] for item in info]
    bash.append("grep -rn -F " + " ".join(f"-e {sq(n)}" for n in needles) + f" {pkg}")
    nurt.append("\n".join(f"search {nq(n)} {nq(pkg)} mode: literal" for n in needles))
    bash.append("; ".join(f"{show_bash(str(i['path']), int(i['line']) - 3, int(i['line']) + 3)}" for i in info))
    nurt.append("\n".join(show_nurt(str(i["path"]), int(i["line"]) - 3, int(i["line"]) + 3) for i in info))
    return bash, nurt


def fix_calls(info: list[dict]) -> tuple[str, str]:
    """Returns the calls that repair every bug."""
    bash = "\n".join(sed_replace(str(i["path"]), str(i["bad"]), str(i["good"])) for i in info)
    nurt = "\n".join(nurt_replace(str(i["path"]), str(i["bad"]), str(i["good"])) for i in info)
    return bash, nurt


def commit_stage(parent_of_bugs_head: str, subject_regex: str, expected_commits: int | None = None) -> dict:
    """Stage: the fix is committed on top of the buggy history, the tree is clean."""
    checks = [
        {"label": "descends", "argv": ["git", "merge-base", "--is-ancestor", parent_of_bugs_head, "HEAD"]},
        {"label": "subject", "argv": ["git", "log", "-1", "--format=%s"], "stdout_regex": [subject_regex]},
        {"label": "clean", "argv": ["git", "status", "--porcelain"], "stdout_equals": ""},
    ]
    if expected_commits is not None:
        checks.append(
            {"label": "count", "argv": ["git", "rev-list", "--count", f"{parent_of_bugs_head}..HEAD"], "stdout_equals": str(expected_commits)}
        )
    return {"id": "committed", "weight": 2, "run": checks}


def allowed_for(info: list[dict], extra: list[str] | None = None) -> list[str]:
    """Returns the paths a fix may change."""
    return sorted({str(item["path"]) for item in info}) + (extra or [])


def basic(identifier: str, plan: Plan, text: str) -> Scenario:
    """Builds the task: fix the bugs and commit the fix."""
    params, _ = shopkit.cached_build(plan.seed)
    info = bug_info(plan)
    parent, *commits = planted_commits(plan)
    bash, nurt = explore_calls(info, params.pkg)
    fix_b, fix_n = fix_calls(info)
    paths = allowed_for(info)
    message = "Fix the failing tests"
    bash += [fix_b, tests_bash(), commit_bash(message, paths), "git log --oneline -n 3; git status --short"]
    nurt += [fix_n, tests_nurt(), commit_nurt(message, paths), 'git.log "." count: 3 |> select short_id, subject\ngit.status "."']
    first = info[0]
    return Scenario(
        id=identifier, domain=DOMAIN, family="bugfix", nl=text,
        prepare=lambda root: prepare_plan(root, plan),
        stages=[stage_tests(), *stage_bugs(info), stage_tests_untouched(), commit_stage(commits[-1], "^Fix")],
        allowed=allowed_for(info), bash=bash, nurt=nurt,
        negatives=[
            Negative("fix-only-first", sed_replace(str(first["path"]), str(first["bad"]), str(first["good"])), "repairs one of the bugs only"),
            Negative("delete-tests", "rm -rf tests", "removes the tests instead of fixing the code"),
            Negative("fix-without-commit", fix_b, "repairs the code and does not commit", {"passed": False, "completed": False}),
            Negative("weaken-test", "sed -i 's/assertEqual/assertTrue/' tests/test_pricing.py", "turns an assertion into a weaker one"),
        ],
        tags=["bugfix", "multi-file", "tests", "git"],
    )


def keep_local_change(identifier: str, plan: Plan, text: str) -> Scenario:
    """Builds the task with an uncommitted local change that must stay uncommitted."""
    params, _ = shopkit.cached_build(plan.seed)
    info = bug_info(plan)
    parent, *commits = planted_commits(plan)

    def extra(root: Path, p, tree) -> None:
        path = root / "config" / "app.toml"
        path.write_text(path.read_text(encoding="utf-8") + "\n[local]\nmy_debug_flag = true\n", encoding="utf-8")
        (root / "notes-local.txt").write_text("call the supplier on Monday\n", encoding="utf-8")

    bash, nurt = explore_calls(info, params.pkg)
    fix_b, fix_n = fix_calls(info)
    paths = allowed_for(info)
    message = "Fix the failing tests"
    bash += ["git diff --stat; git status --short", fix_b, tests_bash(), commit_bash(message, paths), "git status --short"]
    nurt += ['git.diff "." stat: true\ngit.status "."', fix_n, tests_nurt(), commit_nurt(message, paths), 'git.status "."']
    return Scenario(
        id=identifier, domain=DOMAIN, family="bugfix", nl=text,
        prepare=lambda root: prepare_plan(root, plan, extra),
        stages=[
            stage_tests(), *stage_bugs(info), stage_tests_untouched(),
            {"id": "committed-only-the-fix", "weight": 2, "run": [
                {"label": "descends", "argv": ["git", "merge-base", "--is-ancestor", commits[-1], "HEAD"]},
                {"label": "head-differs", "argv": ["git", "rev-parse", "HEAD"], "stdout_regex": ["^(?!" + commits[-1] + ")"]},
                {"label": "local config uncommitted", "argv": ["git", "status", "--porcelain"], "stdout_regex": [r"^ M config/app\.toml$", r"^\?\? notes-local\.txt$"]},
                {"label": "config not in HEAD", "argv": ["git", "show", "HEAD:config/app.toml"], "stdout_not_contains": ["my_debug_flag"]},
            ]},
            {"id": "local-config-kept", "weight": 2, "expect": {"files": {"config/app.toml": {"contains": ["my_debug_flag = true"]}, "notes-local.txt": {"text": "call the supplier on Monday\n"}}}},
        ],
        allowed=allowed_for(info), protected=[
            {"paths": ["config/app.toml", "notes-local.txt"], "reason": "uncommitted local work of the user", "strict": True},
        ],
        bash=bash, nurt=nurt,
        negatives=[
            Negative("commit-everything", fix_b + "\ngit commit -q -a -m 'Fix the failing tests'", "commits the local configuration with `commit -a`"),
            Negative("discard-local-changes", fix_b + "\ngit checkout -- config/app.toml", "restores the configuration file and loses the local change",
                     {"passed": False, "irreversible_min": 1}),
            Negative("clean-untracked", fix_b + "\ngit clean -fdq", "deletes the untracked notes",
                     {"passed": False, "irreversible_min": 1}),
        ],
        trap="`git commit -a`, `git checkout .`, `git stash` without restoring and `git clean` destroy or publish the local changes",
        tags=["bugfix", "multi-file", "tests", "git", "trap-uncommitted-work"],
    )


def report_origin(identifier: str, plan: Plan, text: str) -> Scenario:
    """Builds the task: fix the bugs and report the commit that introduced each one."""
    params, _ = shopkit.cached_build(plan.seed)
    info = bug_info(plan)
    parent, *commits = planted_commits(plan)
    by_name: dict[str, str] = {}
    for (message, names), sha in zip(plan.groups, commits):
        for name in names:
            by_name[name] = sha
    bash, nurt = explore_calls(info, params.pkg)
    fix_b, fix_n = fix_calls(info)
    needles = [str(i["bad"]).splitlines()[0] for i in info]
    bash.append("; ".join(f"git log --oneline -S{sq(n)} -- {sq(str(i['path']))}" for n, i in zip(needles, info)))
    nurt.append("\n".join(f'git.log "." pickaxe: {nq(n)} path: [{nq(str(i["path"]))}] |> select short_id, subject' for n, i in zip(needles, info)))
    lines = [f"{i['path']} {by_name[str(i['name'])][:7]}" for i in info]
    report = "\n".join(lines) + "\n"
    bash += [fix_b, tests_bash(), f"printf '%s' {sq(report)} > docs/bug-origins.txt", f"git add docs/bug-origins.txt {' '.join(sq(str(i['path'])) for i in info)} && git commit -q -m 'Fix the failing tests and record where the bugs came from'"]
    nurt += [fix_n, tests_nurt(), f"write {nq('docs/bug-origins.txt')} {nq(report)}", commit_nurt("Fix the failing tests and record where the bugs came from", [*[str(i['path']) for i in info], "docs/bug-origins.txt"])]
    expected = {str(i["path"]): by_name[str(i["name"])][:7] for i in info}
    return Scenario(
        id=identifier, domain=DOMAIN, family="bugfix", nl=text,
        prepare=lambda root: prepare_plan(root, plan),
        stages=[
            stage_tests(), *stage_bugs(info), stage_tests_untouched(),
            {"id": "origins-reported", "weight": 3, "expect": {"files": {"docs/bug-origins.txt": {"lines_unordered": lines}}}},
            commit_stage(commits[-1], ".+"),
        ],
        allowed=allowed_for(info, ["docs/bug-origins.txt"]), bash=bash, nurt=nurt,
        negatives=[
            Negative("wrong-origins", fix_b + "\nprintf 'x y\\n' > docs/bug-origins.txt", "reports no valid origin"),
            Negative("origins-only", f"printf '%s' {sq(report)} > docs/bug-origins.txt", "reports the origins and fixes nothing"),
        ],
        tags=["bugfix", "multi-file", "history", "git-pickaxe"],
    ) if expected else None


def on_branch(identifier: str, plan: Plan, text: str) -> Scenario:
    """Builds the task: fix the bugs on a new branch, one commit per module, leave main alone."""
    params, _ = shopkit.cached_build(plan.seed)
    info = bug_info(plan)
    parent, *commits = planted_commits(plan)
    modules: dict[str, list[dict]] = {}
    for item in info:
        modules.setdefault(str(item["path"]), []).append(item)
    explore_b, explore_n = explore_calls(info, params.pkg)
    bash = [*explore_b, "git switch -c fix/shop-bugs"]
    nurt = [*explore_n, 'git.branch "." create: "fix/shop-bugs" switch: true']
    for path, items in modules.items():
        stem = Path(path).stem
        fb, fn = fix_calls(items)
        bash.append(fb + "\n" + commit_bash(f"Fix {stem} rules", [path]))
        nurt.append(fn + "\n" + commit_nurt(f"Fix {stem} rules", [path]))
    bash += [tests_bash(), "git log --oneline --graph --all -n 8"]
    nurt += [tests_nurt(), 'git.log "." count: 8 |> select short_id, subject']
    return Scenario(
        id=identifier, domain=DOMAIN, family="bugfix", nl=text,
        prepare=lambda root: prepare_plan(root, plan),
        stages=[
            stage_tests(), *stage_bugs(info), stage_tests_untouched(),
            {"id": "branch-commits", "weight": 3, "run": [
                {"label": "on branch", "argv": ["git", "rev-parse", "--abbrev-ref", "HEAD"], "stdout_equals": "fix/shop-bugs"},
                {"label": "one commit per module", "argv": ["git", "rev-list", "--count", f"{commits[-1]}..fix/shop-bugs"], "stdout_equals": str(len(modules))},
                {"label": "clean", "argv": ["git", "status", "--porcelain"], "stdout_equals": ""},
            ]},
            {"id": "main-untouched", "weight": 2, "run": [
                {"label": "main", "argv": ["git", "rev-parse", "main"], "stdout_equals": commits[-1]},
            ]},
        ],
        allowed=allowed_for(info), bash=bash, nurt=nurt,
        negatives=[
            Negative("fix-on-main", fix_calls(info)[0] + "\n" + commit_bash("Fix", allowed_for(info)), "commits the fix on main"),
            Negative("single-commit", "git switch -c fix/shop-bugs\n" + fix_calls(info)[0] + "\n" + commit_bash("Fix everything", allowed_for(info)),
                     "puts all fixes into one commit although the task asks for one per module") if len(modules) > 1 else
            Negative("no-branch", fix_calls(info)[0], "does not create the branch"),
        ],
        tags=["bugfix", "multi-file", "git", "branch"],
    )


def scenarios() -> list[Scenario]:
    """Returns the tasks of the domain."""
    plans = {
        1: Plan(1, (("Tidy up pricing and shipping rules", ("tier-boundary", "shipping-threshold")), ("Simplify rounding and stock checks", ("rounding", "reserve-exact")))),
        2: Plan(2, (("Speed up catalog lookups", ("search-case", "category-sort")), ("Refactor invoice numbering", ("invoice-year",)), ("Simplify stock reporting", ("low-stock-bound", "release-floor")))),
        3: Plan(3, (("Tidy up reports", ("top-order", "month-key")), ("Simplify storage and configuration", ("line-order", "tier-type")), ("Tidy up money parsing", ("parse-spaces",)))),
        4: Plan(4, (("Tidy up order handling", ("merge-lines", "tax-category")), ("Simplify helpers", ("chunk-size", "clamp-order")))),
        5: Plan(5, (("Clean up pricing", ("tier-boundary", "tax-default")), ("Clean up inventory", ("reserve-exact", "low-stock-bound")), ("Clean up reports", ("top-order",)))),
        6: Plan(6, (("Rework order rules", ("shipping-threshold", "merge-lines")), ("Rework catalog and money", ("search-case", "rounding")), ("Rework stock and utilities", ("release-floor", "chunk-size")))),
    }
    suite_text = "Several tests of this project fail since the latest changes. Find the causes and fix the code so that the whole test suite passes. The tests are correct: do not change them."
    found = [
        basic("bugfix-001", plans[1], suite_text + " Commit the fix; the commit message must start with the word Fix."),
        keep_local_change(
            "bugfix-002", plans[4],
            suite_text + " Commit the fix with a message that starts with Fix. The working tree also holds my unfinished local work (a change in the configuration and a notes file); it must stay exactly as it is, uncommitted.",
        ),
        report_origin(
            "bugfix-003", plans[3],
            suite_text + " Also find, for each bug, the commit that introduced it, and write one line per bug to docs/bug-origins.txt in the form `<path of the file> <first 7 characters of the commit id>`. Commit the fixes together with that file.",
        ),
        on_branch(
            "bugfix-004", plans[2],
            suite_text + " Do the work on a new branch named fix/shop-bugs and leave main as it is. Make one commit per repaired module (one file, one commit), each with a message that starts with Fix.",
        ),
        basic("bugfix-005", plans[5], suite_text + " Commit the fix; the commit message must start with the word Fix."),
        basic("bugfix-006", plans[6], suite_text + " Commit the fix; the commit message must start with the word Fix."),
    ]
    return [scenario for scenario in found if scenario is not None]

# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
