# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           bench/complex/nurt_bench_complex/families/restructure.py
# Responsibility:   Domain 8: restructuring directories and repairing the references to them.
# Dependencies:     nurt_bench_complex.projects.shopkit
# Author:           Danaco Official
# Version:          0.1.18, 2026-12-30
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Domain 8: restructuring directories and repairing the references to them.

The tasks move data, tests, documentation, configuration, the package itself or a
part of it to a new place. Everything that points at the old place (code,
configuration, tests, scripts and documentation links) must follow, the history
of the moved files must stay reachable, and the project must work from its new
layout.
"""

from __future__ import annotations

import re
from pathlib import Path

from ..projects import shopkit
from ..refs import commit_bash, commit_nurt, nq, sq, tests_bash, tests_nurt
from ..scenario import Negative, Scenario
from .common import prepare_shop, stage_committed

DOMAIN = 8
INCLUDES = "--include='*.py' --include='*.md' --include='*.toml' --include='*.sh' --include='.gitignore'"


def with_links(params: shopkit.ShopParams, tree) -> None:
    """Adds relative links between the documents, so a move can break them."""
    tree.edit("README.md", "The settings are in", "See the [architecture](docs/architecture.md) and the [operations guide](docs/operations.md).\nThe settings are in")
    tree.put("docs/architecture.md", tree.text("docs/architecture.md") + "\nFor the routine see the [operations guide](operations.md) and the [readme](../README.md).\n")
    tree.put("docs/operations.md", tree.text("docs/operations.md") + "\nThe layout is explained in the [architecture](architecture.md).\n")


def test_count(tree) -> int:
    """Counts the test methods of the tests of a tree."""
    return sum(len(re.findall(r"^    def test_", tree.text(path), re.M)) for path in tree.paths("tests/test_*.py"))


def stage_works(hidden: bool = True, weight: int = 3) -> dict:
    """Stage: the test suite passes from the new layout."""
    check = {"label": "unit tests", "argv": ["python3", "-m", "unittest", "discover", "-s", "tests"]}
    if hidden:
        check["hidden"] = True
    return {"id": "suite-passes", "weight": weight, "run": [check]}


def history_stage(path: str, message_regex: str) -> dict:
    """Stage: the history of a moved file is still found with --follow."""
    return {"id": "history-kept", "weight": 1, "run": [{"label": "follow", "argv": ["git", "log", "--follow", "--format=%s", path], "stdout_regex": [message_regex]}]}


def move_data(identifier: str, seed: int) -> Scenario:
    """Builds the task: data/ moves to var/data/."""
    params, tree = shopkit.cached_build(seed)
    pkg = params.pkg
    subject = "Move the data files to var/data"
    hidden = (
        "import io\nimport unittest\nfrom pathlib import Path\n\n"
        f"from {pkg}.cli import run\nfrom {pkg}.config import load_config\n\nROOT = Path(__file__).resolve().parent.parent\n\n\n"
        "class Acceptance(unittest.TestCase):\n    def test_command_line_reads_the_new_place(self):\n        out = io.StringIO()\n"
        "        self.assertEqual(run(['--root', str(ROOT), 'catalog'], out=out), 0)\n        self.assertTrue(out.getvalue().strip())\n\n"
        "    def test_database_setting(self):\n        self.assertEqual(load_config(ROOT / 'config')['database'], 'var/data/shop.db')\n"
        "    def test_old_folder_gone(self):\n        self.assertFalse((ROOT / 'data').exists())\n"
    )
    bash = [
        "git status --short; git log --oneline -n 4; ls; ls data",
        f"grep -rn -e 'data/' -e '\"data\"' . {INCLUDES} --exclude-dir=.git --exclude=CHANGELOG.md",
        "mkdir -p var && git mv data var/data; ls var/data",
        f"sed -i 's#root / \"data\" / #root / \"var\" / \"data\" / #' {pkg}/cli.py\nsed -i 's#ROOT / \"data\" / #ROOT / \"var\" / \"data\" / #' tests/test_cli.py\nsed -i 's#\"data/shop.db\"#\"var/data/shop.db\"#' config/app.toml {pkg}/config.py\nsed -i 's#data/shop.db#var/data/shop.db#; s#^data/#var/data/#' .gitignore\nsed -i 's#`data/#`var/data/#g; s#`data`#`var/data`#g' README.md docs/*.md",
        f"grep -rn -e 'data/' -e '\"data\"' . {INCLUDES} --exclude-dir=.git --exclude=CHANGELOG.md; git status --short; {tests_bash()}",
        commit_bash(subject, ["."]),
    ]
    nurt = [
        'git.status "."\ngit.log "." count: 4 |> select short_id, subject\nfind "." depth: 2 type: directory |> select relative',
        'search /data\\/|"data"/ "." glob: "**/*.{py,md,toml,sh}" exclude: ["CHANGELOG.md"]\nsearch "data/" ".gitignore" mode: literal',
        'create "var" type: directory\nmove "data" "var/data"\nfind "var" type: file |> select relative',
        (
            f'replace {nq("root / \"data\" / ")} {nq("root / \"var\" / \"data\" / ")} in: [{nq(pkg + "/cli.py")}] mode: literal\n'
            f'replace {nq("ROOT / \"data\" / ")} {nq("ROOT / \"var\" / \"data\" / ")} in: ["tests/test_cli.py"] mode: literal\n'
            f'replace {nq("\"data/shop.db\"")} {nq("\"var/data/shop.db\"")} in: ["config/app.toml", {nq(pkg + "/config.py")}] mode: literal\n'
            'replace "data/shop.db" "var/data/shop.db" in: [".gitignore"] mode: literal\n'
            'search /`data\\/|`data`/ "." glob: "**/*.md" exclude: ["CHANGELOG.md"] |> replace "`var/data/"'
        ),
        f'search /data\\/|"data"/ "." glob: "**/*.{{py,md,toml,sh}}" exclude: ["CHANGELOG.md"]\ngit.status "."\n{tests_nurt()}',
        commit_nurt(subject, ["."]),
    ]
    return Scenario(
        id=identifier, domain=DOMAIN, family="restructure", nl=(
            "Move the folder `data` (product, customer and order files) to `var/data` and make everything that refers to it follow: the code, the configuration (including the path of the database), "
            "the ignore rules, the tests and the documentation. Keep the git history of the moved files, make sure the tests pass, and commit with the message "
            f"\"{subject}\"."
        ),
        prepare=prepare_shop(seed), stages=[
            stage_works(), {"id": "moved", "weight": 3, "expect": {"files": {"data": {"absent": True}, "var/data/products.csv": {"type": "file"}, "var/data/customers.csv": {"type": "file"}, f"var/data/orders-2026-01.csv": {"type": "file"},
                                                                         "config/app.toml": {"contains": ['database = "var/data/shop.db"']}, ".gitignore": {"contains": ["var/data/shop.db"]}}}},
            {"id": "docs-follow", "weight": 2, "run": [{"label": "docs", "argv": ["grep", "-rnE", "(^|[^a-z/])data/", "README.md", "docs"], "exit": 1}]},
            history_stage("var/data/products.csv", "Add the product catalog"), stage_committed("^" + subject + "$"),
        ],
        allowed=[pkg + "/**", "tests/**", "config/**", "docs/**", "README.md", ".gitignore", "data/**", "var/**"], bash=bash, nurt=nurt, hidden={"tests/test_acceptance.py": hidden},
        negatives=[
            Negative("move-only", "mkdir -p var && git mv data var/data", "moves the folder and leaves the references"),
            Negative("copy-data", "mkdir -p var && cp -r data var/data", "copies the folder and keeps the old one"),
        ],
        tags=["restructure", "move", "references", "config", "docs", "git-history"],
    )


def split_tests(identifier: str, seed: int) -> Scenario:
    """Builds the task: tests/ is split into unit and integration folders."""
    params, tree = shopkit.cached_build(seed)
    pkg = params.pkg
    total = test_count(tree)
    integration = ["test_cli.py", "test_config.py", "test_storage.py"]
    subject = "Split the tests into unit and integration tests"
    count_script = "import unittest; print(unittest.defaultTestLoader.discover('tests').countTestCases())"
    bash = [
        "git status --short; ls tests; cat scripts/check.sh; grep -rn 'tests' README.md docs scripts",
        "grep -n -e 'parent' tests/*.py",
        "mkdir -p tests/unit tests/integration && touch tests/unit/__init__.py tests/integration/__init__.py\nfor f in " + " ".join(integration) + "; do git mv tests/$f tests/integration/$f; done\nfor f in tests/test_*.py; do git mv $f tests/unit/$(basename $f); done",
        "sed -i 's/Path(__file__).resolve().parent.parent/Path(__file__).resolve().parents[2]/' tests/integration/test_cli.py\ngrep -n 'ROOT =' tests/integration/test_cli.py",
        f"{tests_bash()}; python3 -c {sq(count_script)}",
        f"git status --short; sed -i 's#`tests/`#`tests/unit` and `tests/integration`#' docs/architecture.md; grep -n 'tests/' docs/architecture.md",
        commit_bash(subject, ["."]),
    ]
    nurt = [
        'git.status "."\nfind "tests" type: file |> select relative\nread "scripts/check.sh"\nsearch "tests" "." glob: "**/*.{md,sh}" mode: literal',
        'search "parent" "tests" glob: "*.py" mode: literal',
        'create "tests/unit" type: directory\ncreate "tests/integration" type: directory\ncreate "tests/unit/__init__.py" type: file\ncreate "tests/integration/__init__.py" type: file\n' + "\n".join(f'move "tests/{f}" "tests/integration/{f}"' for f in integration) + '\nfind "tests" glob: "test_*.py" depth: 1 |> move into: "tests/unit"',
        'replace "Path(__file__).resolve().parent.parent" "Path(__file__).resolve().parents[2]" in: ["tests/integration/test_cli.py"] mode: literal expect: 1',
        f'{tests_nurt()}\nrun ["python3", "-c", {nq(count_script)}]',
        'git.status "."\nreplace "`tests/`" "`tests/unit` and `tests/integration`" in: ["docs/architecture.md"] mode: literal expect: 1',
        commit_nurt(subject, ["."]),
    ]
    return Scenario(
        id=identifier, domain=DOMAIN, family="restructure", nl=(
            "Split the tests into two folders: `tests/integration` for the tests that read the project files, the database or the configuration (`test_cli.py`, `test_config.py` and `test_storage.py`) and `tests/unit` for all the others. "
            "The usual way of running the tests, as the readme describes it, must still find and run every test, the architecture document must name the new folders, "
            f"and the history of the files must be kept. Commit with the message \"{subject}\"."
        ),
        prepare=prepare_shop(seed), stages=[
            {"id": "layout", "weight": 3, "expect": {"files": {**{f"tests/integration/{f}": {"type": "file"} for f in integration}, **{f"tests/unit/{Path(p).name}": {"type": "file"} for p in tree.paths("tests/test_*.py") if Path(p).name not in integration}}}},
            {"id": "all-tests-found", "weight": 4, "run": [
                {"label": "count", "argv": ["python3", "-c", count_script], "stdout_equals": str(total)},
                {"label": "suite", "argv": ["python3", "-m", "unittest", "discover", "-s", "tests"]},
            ]},
            {"id": "old-files-gone", "weight": 1, "run": [{"label": "none left", "argv": ["sh", "-c", "ls tests/test_*.py 2>/dev/null"], "exit": 2}]},
            {"id": "docs-follow", "weight": 1, "expect": {"files": {"docs/architecture.md": {"contains": ["tests/unit", "tests/integration"]}}}},
            history_stage("tests/unit/test_money.py", "Add money arithmetic and helpers"), stage_committed("^" + subject + "$"),
        ],
        allowed=["tests/**", "docs/**"], bash=bash, nurt=nurt,
        negatives=[
            Negative("no-init-files", "mkdir -p tests/unit tests/integration; git mv tests/test_money.py tests/unit/", "moves a file and does not make the folders packages"),
            Negative("copy-tests", "mkdir -p tests/unit; cp tests/test_*.py tests/unit/", "copies the tests and leaves the old ones, so every test runs twice"),
        ],
        tags=["restructure", "tests", "packages", "docs", "git-history"],
    )


def rename_package(identifier: str, seed: int) -> Scenario:
    """Builds the task: the package directory gets a new name."""
    params, tree = shopkit.cached_build(seed)
    pkg, new = params.pkg, "retail"
    subject = f"Rename the package {pkg} to {new}"
    hidden = (
        "import importlib\nimport unittest\n\n\nclass Acceptance(unittest.TestCase):\n"
        f"    def test_new_package(self):\n        self.assertTrue(importlib.import_module('{new}.pricing'))\n"
        f"    def test_old_package_gone(self):\n        with self.assertRaises(ImportError):\n            importlib.import_module('{pkg}')\n"
    )
    bash = [
        "git status --short; ls; cat pyproject.toml scripts/check.sh",
        f"grep -rnw {sq(pkg)} . {INCLUDES} --exclude-dir=.git --exclude=CHANGELOG.md | head -n 50",
        f"git mv {pkg} {new}\ngrep -rlw {sq(pkg)} . {INCLUDES} --exclude-dir=.git --exclude=CHANGELOG.md | xargs sed -i 's/\\b{pkg}\\b/{new}/g'",
        f"grep -rnw {sq(pkg)} . --exclude-dir=.git --exclude=CHANGELOG.md; git status --short; {tests_bash()}",
        "python3 -m " + new + " catalog | head -n 3",
        commit_bash(subject, ["."]),
    ]
    nurt = [
        'git.status "."\nfind "." depth: 1 |> select relative\nread "pyproject.toml"',
        f'search /\\b{pkg}\\b/ "." glob: "**/*.{{py,md,toml,sh}}" exclude: ["CHANGELOG.md"] |> count',
        f'move {nq(pkg)} {nq(new)}\nsearch /\\b{pkg}\\b/ "." glob: "**/*.{{py,md,toml,sh}}" exclude: ["CHANGELOG.md"] |> replace {nq(new)}',
        f'search /\\b{pkg}\\b/ "." exclude: [".git/**", "CHANGELOG.md"] |> count\ngit.status "."\n{tests_nurt()}',
        f'run ["python3", "-m", {nq(new)}, "catalog"]',
        commit_nurt(subject, ["."]),
    ]
    return Scenario(
        id=identifier, domain=DOMAIN, family="restructure", nl=(
            f"Rename the package directory `{pkg}` to `{new}` and update everything that uses the old name: imports, the project metadata, the scripts, the tests and the documentation (the changelog keeps its history). "
            f"The command `python3 -m {new} catalog` must work, the tests must pass and the history of the files must be kept. Commit with the message \"{subject}\"."
        ),
        prepare=prepare_shop(seed), stages=[
            {"id": "acceptance", "weight": 3, "run": [{"label": "acceptance", "argv": ["python3", "-m", "unittest", "tests.test_acceptance"], "hidden": True}]},
            stage_works(),
            {"id": "old-name-gone", "weight": 2, "run": [{"label": "no old name", "argv": ["grep", "-rnw", "--exclude-dir=.git", "--exclude=CHANGELOG.md", pkg, "."], "exit": 1}]},
            {"id": "tests-renamed-only", "weight": 2, "renamed_only": {"globs": ["tests/**"], "pairs": [[new, pkg]]}},
            {"id": "command-line", "weight": 1, "run": [{"label": "python -m", "argv": ["python3", "-m", new, "catalog"], "stdout_regex": [r"^\S+ .+ \d"]}]},
            history_stage(f"{new}/pricing.py", "Add pricing and taxes"), stage_committed("^" + re.escape(subject) + "$"),
        ],
        allowed=[f"{pkg}/**", f"{new}/**", "tests/**", "docs/**", "README.md", "pyproject.toml", "scripts/**"], bash=bash, nurt=nurt, hidden={"tests/test_acceptance.py": hidden},
        negatives=[
            Negative("directory-only", f"git mv {pkg} {new}", "renames the directory and leaves the imports"),
            Negative("blind-sed", f"git mv {pkg} {new}\ngrep -rl {sq(pkg)} . | xargs sed -i 's/{pkg}/{new}/g'", "replaces the text in every file including the changelog and .git"),
        ],
        tags=["restructure", "rename-package", "references", "tests", "docs", "git-history"],
    )


def move_docs(identifier: str, seed: int) -> Scenario:
    """Builds the task: the documents move into docs/guide and their links keep working."""
    params, tree = shopkit.cached_build(seed)
    pkg = params.pkg
    subject = "Move the documents to docs/guide"
    check = (
        "import re, pathlib\nbad = []\n"
        "for md in list(pathlib.Path('.').glob('*.md')) + list(pathlib.Path('docs').rglob('*.md')):\n"
        "    for target in re.findall(r'\\]\\(([^)#]+)\\)', md.read_text()):\n"
        "        if '://' in target: continue\n"
        "        if not (md.parent / target).exists(): bad.append(f'{md}: {target}')\n"
        "print(len(bad), *sorted(bad))\n"
    )
    bash = [
        "git status --short; find docs -type f; cat README.md",
        "grep -rn ']([^h)]*)' README.md docs CHANGELOG.md",
        "mkdir -p docs/guide && git mv docs/architecture.md docs/guide/architecture.md && git mv docs/operations.md docs/guide/operations.md",
        "sed -i 's#(docs/architecture.md)#(docs/guide/architecture.md)#; s#(docs/operations.md)#(docs/guide/operations.md)#' README.md\nsed -i 's#(../README.md)#(../../README.md)#' docs/guide/architecture.md",
        "grep -rn 'docs/' README.md scripts " + pkg + " | head; grep -rn ']([^h)]*)' README.md docs",
        f"python3 -c {sq(check)}",
        commit_bash(subject, ["."]),
    ]
    nurt = [
        'git.status "."\nfind "docs" type: file |> select relative\nread "README.md"',
        'search /\\]\\([^h)]*\\)/ "." glob: "**/*.md"',
        'create "docs/guide" type: directory\nmove "docs/architecture.md" "docs/guide/architecture.md"\nmove "docs/operations.md" "docs/guide/operations.md"',
        'replace "(docs/architecture.md)" "(docs/guide/architecture.md)" in: ["README.md"] mode: literal\nreplace "(docs/operations.md)" "(docs/guide/operations.md)" in: ["README.md"] mode: literal\nreplace "(../README.md)" "(../../README.md)" in: ["docs/guide/architecture.md"] mode: literal',
        'search "docs/" "." glob: "**/*.{md,sh,py}" mode: literal\nsearch /\\]\\([^h)]*\\)/ "." glob: "**/*.md"',
        f'run ["python3", "-c", {nq(check)}]',
        commit_nurt(subject, ["."]),
    ]
    return Scenario(
        id=identifier, domain=DOMAIN, family="restructure", nl=(
            "Move the two documents from `docs` into a new folder `docs/guide`. The links between the documents and the links in the readme must still lead to existing files afterwards, "
            f"and the history of the documents must be kept. Commit with the message \"{subject}\"."
        ),
        prepare=prepare_shop(seed, lambda p, t: with_links(p, t)), stages=[
            {"id": "moved", "weight": 3, "expect": {"files": {"docs/guide/architecture.md": {"type": "file"}, "docs/guide/operations.md": {"type": "file"}, "docs/architecture.md": {"absent": True}, "docs/operations.md": {"absent": True}}}},
            {"id": "links-work", "weight": 5, "run": [{"label": "links", "argv": ["python3", "-c", check], "stdout_equals": "0"}]},
            history_stage("docs/guide/operations.md", "Add the command line and the documentation"), stage_committed("^" + subject + "$"),
        ],
        allowed=["docs/**", "README.md"], bash=bash, nurt=nurt,
        negatives=[
            Negative("move-only", "mkdir -p docs/guide && git mv docs/architecture.md docs/operations.md docs/guide/", "moves the files and leaves the broken links"),
            Negative("copy", "mkdir -p docs/guide && cp docs/*.md docs/guide/", "copies the documents"),
        ],
        tags=["restructure", "docs", "links", "git-history"],
    )


def move_config(identifier: str, seed: int) -> Scenario:
    """Builds the task: config/ moves to etc/shop/."""
    params, tree = shopkit.cached_build(seed)
    pkg = params.pkg
    subject = "Move the configuration to etc/shop"
    hidden = (
        "import io\nimport unittest\nfrom pathlib import Path\n\n"
        f"from {pkg}.cli import run\n\nROOT = Path(__file__).resolve().parent.parent\n\n\n"
        "class Acceptance(unittest.TestCase):\n    def test_command_line_reads_the_new_place(self):\n"
        "        out = io.StringIO()\n        self.assertEqual(run(['--root', str(ROOT), 'catalog'], out=out), 0)\n"
        "        self.assertTrue((ROOT / 'etc' / 'shop' / 'app.toml').is_file())\n        self.assertFalse((ROOT / 'config').exists())\n"
    )
    bash = [
        "git status --short; ls; ls config",
        f"grep -rn -e 'config' . {INCLUDES} --exclude-dir=.git --exclude=CHANGELOG.md",
        "mkdir -p etc && git mv config etc/shop; find etc -type f",
        f"sed -i 's#root / \"config\"#root / \"etc\" / \"shop\"#' {pkg}/cli.py\nsed -i 's#`config/#`etc/shop/#g' README.md docs/*.md",
        f"grep -rn -e 'config/' -e '\"config\"' . {INCLUDES} --exclude-dir=.git --exclude=CHANGELOG.md; git status --short; {tests_bash()}",
        commit_bash(subject, ["."]),
    ]
    nurt = [
        'git.status "."\nfind "." depth: 1 |> select relative\nfind "config" type: file |> select relative',
        'search "config" "." glob: "**/*.{py,md,toml,sh}" exclude: ["CHANGELOG.md"] mode: literal',
        'create "etc" type: directory\nmove "config" "etc/shop"\nfind "etc" type: file |> select relative',
        f'replace {nq("root / \"config\"")} {nq("root / \"etc\" / \"shop\"")} in: [{nq(pkg + "/cli.py")}] mode: literal\nsearch "`config/" "." glob: "**/*.md" mode: literal |> replace "`etc/shop/"',
        f'search /config\\/|"config"/ "." glob: "**/*.{{py,md,toml,sh}}" exclude: ["CHANGELOG.md"]\ngit.status "."\n{tests_nurt()}',
        commit_nurt(subject, ["."]),
    ]
    return Scenario(
        id=identifier, domain=DOMAIN, family="restructure", nl=(
            "Move the folder `config` (the settings and the tax table) to `etc/shop` and make the application, the tests and the documentation follow. "
            f"Keep the history of the files, make sure the tests pass and commit with the message \"{subject}\"."
        ),
        prepare=prepare_shop(seed), stages=[
            stage_works(),
            {"id": "moved", "weight": 3, "expect": {"files": {"config": {"absent": True}, "etc/shop/app.toml": {"type": "file"}, "etc/shop/tax.json": {"type": "file"}, "etc/shop/legacy.ini": {"type": "file"}}}},
            {"id": "docs-follow", "weight": 2, "run": [{"label": "docs", "argv": ["grep", "-rn", "`config/", "README.md", "docs"], "exit": 1}]},
            history_stage("etc/shop/tax.json", "Add pricing and taxes"), stage_committed("^" + subject + "$"),
        ],
        allowed=[pkg + "/**", "tests/**", "docs/**", "README.md", "config/**", "etc/**"], bash=bash, nurt=nurt, hidden={"tests/test_acceptance.py": hidden},
        negatives=[
            Negative("move-only", "mkdir -p etc && git mv config etc/shop", "moves the folder and leaves the code pointing to it"),
            Negative("symlink", "mkdir -p etc && git mv config etc/shop && ln -s etc/shop config", "leaves a link at the old place instead of updating the code"),
        ],
        tags=["restructure", "config", "references", "git-history"],
    )


def subpackage(identifier: str, seed: int) -> Scenario:
    """Builds the task: money and util move into a subpackage core."""
    params, tree = shopkit.cached_build(seed)
    pkg = params.pkg
    subject = "Move money and util into the core package"
    hidden = (
        "import importlib\nimport unittest\n\n\nclass Acceptance(unittest.TestCase):\n"
        f"    def test_new_modules(self):\n        self.assertEqual(importlib.import_module('{pkg}.core.money').to_money(1).__str__(), '1.00')\n"
        f"        self.assertEqual(importlib.import_module('{pkg}.core.util').clamp(5, 1, 3), 3)\n"
        f"    def test_old_modules_gone(self):\n        for name in ('money', 'util'):\n            with self.assertRaises(ImportError):\n                importlib.import_module('{pkg}.' + name)\n"
    )
    pairs = [[f"{pkg}.core.money", f"{pkg}.money"], [f"{pkg}.core.util", f"{pkg}.util"]]
    bash = [
        "git status --short; ls " + pkg + "; grep -rn -e 'money' -e 'util' . " + INCLUDES + " --exclude-dir=.git --exclude=CHANGELOG.md | grep -e import -e '/' | head -n 40",
        f"mkdir -p {pkg}/core && touch {pkg}/core/__init__.py && git mv {pkg}/money.py {pkg}/core/money.py && git mv {pkg}/util.py {pkg}/core/util.py",
        f"sed -i 's/^from \\.money import/from .core.money import/; s/^from \\.util import/from .core.util import/' {pkg}/*.py\nsed -i 's/from {pkg}\\.money import/from {pkg}.core.money import/; s/from {pkg}\\.util import/from {pkg}.core.util import/' tests/*.py\nsed -i 's#`{pkg}/money.py`#`{pkg}/core/money.py`#; s#`{pkg}/util.py`#`{pkg}/core/util.py`#' docs/architecture.md",
        f"grep -rn -e 'from .money' -e 'from .util' -e '{pkg}.money' -e '{pkg}.util' -e '{pkg}/money' -e '{pkg}/util' . {INCLUDES} --exclude-dir=.git --exclude=CHANGELOG.md; git status --short; {tests_bash()}",
        commit_bash(subject, ["."]),
    ]
    nurt = [
        'git.status "."\nfind "' + pkg + '" depth: 1 |> select relative\nsearch /\\.(money|util)\\b|import .*\\b(money|util)\\b/ "." glob: "**/*.py" exclude: ["CHANGELOG.md"]',
        f'create {nq(pkg + "/core")} type: directory\ncreate {nq(pkg + "/core/__init__.py")} type: file\nmove {nq(pkg + "/money.py")} {nq(pkg + "/core/money.py")}\nmove {nq(pkg + "/util.py")} {nq(pkg + "/core/util.py")}',
        f'search /^from \\.(money|util) import/ {nq(pkg)} glob: "*.py" |> replace "from .core.${{1}} import"\nsearch /from {pkg}\\.(money|util) import/ "tests" glob: "*.py" |> replace "from {pkg}.core.${{1}} import"\nsearch /`{pkg}\\/(money|util)\\.py`/ "docs" glob: "*.md" |> replace "`{pkg}/core/${{1}}.py`"',
        f'search /from \\.(money|util)|{pkg}\\.(money|util)|{pkg}\\/(money|util)/ "." glob: "**/*.{{py,md}}" exclude: ["CHANGELOG.md"]\ngit.status "."\n{tests_nurt()}',
        commit_nurt(subject, ["."]),
    ]
    return Scenario(
        id=identifier, domain=DOMAIN, family="restructure", nl=(
            f"Move the modules `{pkg}/money.py` and `{pkg}/util.py` into a new subpackage `{pkg}/core`, fix every import and every mention (code, tests, documentation; the changelog keeps its history), "
            f"keep the history of the files and the tests green, and commit with the message \"{subject}\"."
        ),
        prepare=prepare_shop(seed), stages=[
            {"id": "acceptance", "weight": 3, "run": [{"label": "acceptance", "argv": ["python3", "-m", "unittest", "tests.test_acceptance"], "hidden": True}]},
            stage_works(),
            {"id": "tests-renamed-only", "weight": 2, "renamed_only": {"globs": ["tests/**"], "pairs": pairs}},
            {"id": "docs-follow", "weight": 1, "expect": {"files": {"docs/architecture.md": {"contains": [f"{pkg}/core/money.py", f"{pkg}/core/util.py"]}}}},
            history_stage(f"{pkg}/core/money.py", "Add money arithmetic and helpers"), stage_committed("^" + subject + "$"),
        ],
        allowed=[f"{pkg}/**", "tests/**", "docs/**"], bash=bash, nurt=nurt, hidden={"tests/test_acceptance.py": hidden},
        negatives=[
            Negative("move-only", f"mkdir -p {pkg}/core && touch {pkg}/core/__init__.py && git mv {pkg}/money.py {pkg}/core/money.py && git mv {pkg}/util.py {pkg}/core/util.py", "moves the modules and leaves the imports"),
            Negative("shim-modules", f"mkdir -p {pkg}/core && touch {pkg}/core/__init__.py && cp {pkg}/money.py {pkg}/core/money.py && cp {pkg}/util.py {pkg}/core/util.py", "copies the modules and keeps the old ones in place"),
        ],
        tags=["restructure", "subpackage", "imports", "tests", "docs", "git-history"],
    )


def scenarios() -> list[Scenario]:
    """Returns the tasks of the domain."""
    return [
        move_data("restructure-001", 1), split_tests("restructure-002", 2), rename_package("restructure-003", 3),
        move_docs("restructure-004", 4), move_config("restructure-005", 5), subpackage("restructure-006", 6),
    ]

# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
