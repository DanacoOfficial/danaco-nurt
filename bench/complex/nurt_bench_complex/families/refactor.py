# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           bench/complex/nurt_bench_complex/families/refactor.py
# Responsibility:   Domain 2: refactoring a whole project with code, tests and documentation.
# Dependencies:     nurt_bench_complex.projects.shopkit
# Author:           Danaco Official
# Version:          0.1.18, 2026-12-30
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Domain 2: refactoring a whole project.

The tasks rename a function, a class or a module, or move a part of a module
into a new one, and the change must reach the code, the tests and the
documentation. The oracle runs hidden acceptance tests that use the new names,
checks that no old name is left, and checks that the project tests were changed
by the renames only, so a task is not solved by weakening a test.
"""

from __future__ import annotations

from pathlib import Path

from ..projects import shopkit
from ..refs import commit_bash, commit_nurt, nq, nurt_replace, sq, tests_bash, tests_nurt
from ..scenario import Negative, Scenario

DOMAIN = 2
INCLUDES = ["--include=*.py", "--include=*.md", "--include=*.toml", "--include=*.sh"]
CHANGELOG = "CHANGELOG.md"


def prepare_clean(seed: int):
    """Returns the function that builds the clean project of a seed in a directory."""

    def prepare(root: Path) -> None:
        params, tree = shopkit.cached_build(seed)
        shopkit.write_repository(root, params, tree)

    return prepare


def acceptance_stage(weight: int = 3) -> dict:
    """Stage: the hidden acceptance tests pass."""
    return {
        "id": "acceptance", "weight": weight,
        "run": [{"label": "acceptance tests", "argv": ["python3", "-m", "unittest", "tests.test_acceptance"], "hidden": True}],
    }


def suite_stage(weight: int = 3) -> dict:
    """Stage: the whole test suite, with the hidden tests, passes."""
    return {
        "id": "suite-passes", "weight": weight,
        "run": [{"label": "unit tests", "argv": ["python3", "-m", "unittest", "discover", "-s", "tests"], "hidden": True}],
    }


def gone_stage(names: list[str]) -> dict:
    """Stage: no old name is left in code, tests and documentation."""
    checks = [
        {"label": f"no {name}", "argv": ["grep", "-rnw", *INCLUDES, "--exclude-dir=.git", f"--exclude={CHANGELOG}", name, "."], "exit": 1}
        for name in names
    ]
    return {"id": "old-names-gone", "weight": 2, "run": checks}


def renamed_only_stage(pairs: list[list[str]], moves: dict[str, str] | None = None) -> dict:
    """Stage: the test files changed by the renames only."""
    rule = {"globs": ["tests/**"], "pairs": pairs}
    if moves:
        rule["moves"] = moves
    return {"id": "tests-renamed-only", "weight": 2, "renamed_only": rule}


def commit_stage(subject: str) -> dict:
    """Stage: the work is committed with a subject and the tree is clean."""
    return {
        "id": "committed", "weight": 1,
        "run": [
            {"label": "subject", "argv": ["git", "log", "-1", "--format=%s"], "stdout_equals": subject},
            {"label": "clean", "argv": ["git", "status", "--porcelain"], "stdout_equals": ""},
            {"label": "one commit", "argv": ["git", "rev-list", "--count", "HEAD"], "stdout_regex": [r"^\d+$"]},
        ],
    }


def rename_symbol(identifier: str, seed: int, old: str, new: str, kind: str, hidden: str, docs_name: bool = True) -> Scenario:
    """Builds the task that renames a function or a class everywhere."""
    params, tree = shopkit.cached_build(seed)
    pkg = params.pkg
    subject = f"Rename {old} to {new}"
    survey_b = f"grep -rnw {sq(old)} . {' '.join(INCLUDES)} --exclude-dir=.git"
    survey_n = f"search /\\b{old}\\b/ \".\" glob: \"**/*.{{py,md}}\""
    sed_b = (
        f"grep -rlw {sq(old)} . {' '.join(INCLUDES)} --exclude-dir=.git --exclude={CHANGELOG} | xargs sed -i {sq(f's/\\b{old}\\b/{new}/g')}"
    )
    sed_n = (
        f"search /\\b{old}\\b/ \".\" glob: \"**/*.py\" |> replace {nq(new)}\n"
        f"search /\\b{old}\\b/ \"docs\" glob: \"**/*.md\" |> replace {nq(new)}"
    )
    bash = [
        "git status --short; git log --oneline -n 5",
        survey_b,
        sed_b,
        f"grep -rnw {sq(old)} . {' '.join(INCLUDES)} --exclude-dir=.git --exclude={CHANGELOG}; git diff --stat; {tests_bash()}",
        commit_bash(subject, ["."]),
    ]
    nurt = [
        'git.status "."\ngit.log "." count: 5 |> select short_id, subject',
        survey_n,
        sed_n,
        f'search /\\b{old}\\b/ "." glob: "**/*.py" |> count\n{tests_nurt()}\ngit.diff "." stat: true',
        commit_nurt(subject, ["."]),
    ]
    text = (
        f"The name `{old}` no longer fits the domain language of this project. Rename it to `{new}` everywhere: "
        "in the code, in the tests and in the documentation (the changelog keeps its history). "
        f"Behaviour must not change and the tests must still pass. Commit the result with the message \"{subject}\"."
    )
    return Scenario(
        id=identifier, domain=DOMAIN, family="refactor", nl=text, prepare=prepare_clean(seed),
        stages=[
            acceptance_stage(), suite_stage(), gone_stage([old]), renamed_only_stage([[new, old]]),
            {"id": "docs-updated", "weight": 1, "expect": {"files": {"docs/architecture.md": ({"contains": [new]} if old in new else {"contains": [new], "not_contains": [old]})}}},
            commit_stage(subject),
        ],
        allowed=[f"{pkg}/**", "tests/**", "docs/**", "README.md"],
        bash=bash, nurt=nurt, hidden={"tests/test_acceptance.py": hidden.replace("@pkg@", pkg)},
        negatives=[
            Negative("callers-forgotten", f"sed -i {sq(f's/\\b{old}\\b/{new}/g')} $(grep -rlw {sq(old)} {pkg} | head -n 1)", "renames in one module only, callers and tests keep the old name"),
            Negative("weakened-test", sed_b + "\nsed -i '/def test_/,+2{/assert/d}' tests/test_util.py", "renames everywhere and deletes assertions of a test file"),
            Negative("changelog-rewritten", sed_b.replace(f" --exclude={CHANGELOG}", "") + "\nsed -i 's/Unreleased/Next/' CHANGELOG.md", "rewrites unrelated text of the changelog"),
        ],
        tags=["refactor", "rename", "multi-file", "docs", "tests"],
    )


def rename_module(identifier: str, seed: int) -> Scenario:
    """Builds the task that renames the module ``util`` to ``helpers``."""
    params, tree = shopkit.cached_build(seed)
    pkg = params.pkg
    subject = "Rename the module util to helpers"
    sed_expr = f"s/{pkg}\\/util\\.py/{pkg}\\/helpers.py/g; s/{pkg}\\.util\\b/{pkg}.helpers/g; s/from \\.util import/from .helpers import/g; s/`util`/`helpers`/g; s/(util)/(helpers)/g"
    bash = [
        "git status --short; git log --oneline -n 5",
        f"grep -rn 'util' . {' '.join(INCLUDES)} --exclude-dir=.git --exclude={CHANGELOG}",
        f"git mv {pkg}/util.py {pkg}/helpers.py\ngrep -rl 'util' . {' '.join(INCLUDES)} --exclude-dir=.git --exclude={CHANGELOG} | xargs sed -i {sq(sed_expr)}",
        f"grep -rn 'util' . {' '.join(INCLUDES)} --exclude-dir=.git --exclude={CHANGELOG}; git status --short; {tests_bash()}",
        commit_bash(subject, ["."]),
    ]
    nurt = [
        'git.status "."\ngit.log "." count: 5 |> select short_id, subject',
        'search "util" "." mode: literal glob: "**/*.{py,md}" exclude: ["CHANGELOG.md"]',
        (
            f'move {nq(pkg + "/util.py")} {nq(pkg + "/helpers.py")}\n'
            f'search {nq(pkg + "/util.py")} "docs" mode: literal |> replace {nq(pkg + "/helpers.py")}\n'
            f'search {nq(pkg + ".util")} "tests" mode: literal |> replace {nq(pkg + ".helpers")}\n'
            f'search "(util)" "docs" mode: literal |> replace "(helpers)"'
        ),
        f'search "util" "." mode: literal glob: "**/*.{{py,md}}" exclude: ["CHANGELOG.md"]\ngit.status "."\n{tests_nurt()}',
        commit_nurt(subject, ["."]),
    ]
    hidden = (
        "import importlib\nimport unittest\n\n\nclass Acceptance(unittest.TestCase):\n"
        f"    def test_new_module(self):\n        helpers = importlib.import_module('{pkg}.helpers')\n"
        "        self.assertEqual(helpers.slugify('A b'), 'a-b')\n"
        f"    def test_old_module_gone(self):\n        with self.assertRaises(ImportError):\n            importlib.import_module('{pkg}.util')\n"
    )
    text = (
        f"The module `{pkg}/util.py` has outgrown its name. Rename it to `{pkg}/helpers.py` and fix everything that refers to it: "
        "imports in the code and in the tests, and the documentation (the changelog keeps its history). "
        f"Keep the git history of the file, make sure the tests pass and commit with the message \"{subject}\"."
    )
    return Scenario(
        id=identifier, domain=DOMAIN, family="refactor", nl=text, prepare=prepare_clean(seed),
        stages=[
            acceptance_stage(), suite_stage(),
            {"id": "old-module-gone", "weight": 2, "run": [
                {"label": "no util.py", "argv": ["test", "!", "-e", f"{pkg}/util.py"]},
                {"label": "no reference", "argv": ["grep", "-rnE", *INCLUDES, "--exclude-dir=.git", f"--exclude={CHANGELOG}", r"\.util\b|util\.py|`util`|\(util\)", "."], "exit": 1},
            ]},
            renamed_only_stage([["helpers", "util"]]),
            {"id": "history-kept", "weight": 1, "run": [
                {"label": "rename detected", "argv": ["git", "log", "--follow", "--oneline", f"{pkg}/helpers.py"], "stdout_regex": [r"Add money arithmetic and helpers"]},
            ]},
            commit_stage(subject),
        ],
        allowed=[f"{pkg}/**", "tests/**", "docs/**", "README.md"],
        bash=bash, nurt=nurt, hidden={"tests/test_acceptance.py": hidden},
        negatives=[
            Negative("copy-instead-of-move", f"cp {pkg}/util.py {pkg}/helpers.py", "adds the new module and leaves the old one"),
            Negative("blind-sed", f"git mv {pkg}/util.py {pkg}/helpers.py\ngrep -rl util . | xargs sed -i 's/util/helpers/g'", "replaces the text util everywhere, including inside .git and in the changelog"),
        ],
        tags=["refactor", "rename-module", "multi-file", "docs", "git-history"],
    )


def extract_shipping(identifier: str, seed: int) -> Scenario:
    """Builds the task that moves the shipping rules into a new module."""
    params, tree = shopkit.cached_build(seed)
    pkg = params.pkg
    subject = "Move the shipping rules into their own module"
    shipping_py = (
        '"""Shipping rules."""\n\nfrom __future__ import annotations\n\nfrom decimal import Decimal\n\n'
        f'FREE_SHIPPING_OVER = Decimal("{params.free_over}")\nSHIPPING_FEE = Decimal("{params.shipping_fee}")\n\n\n'
        'def shipping_fee(net_total: Decimal) -> Decimal:\n    """Returns the shipping fee; it is free above the threshold."""\n'
        '    if net_total > FREE_SHIPPING_OVER:\n        return Decimal("0.00")\n    return SHIPPING_FEE\n'
    )
    edit_b = (
        f"cat > {pkg}/shipping.py <<'EOF'\n{shipping_py}EOF\n"
        f"sed -i '/^FREE_SHIPPING_OVER = /d; /^SHIPPING_FEE = /d' {pkg}/orders.py\n"
        f"sed -i 's/^from .pricing import/from .shipping import shipping_fee\\nfrom .pricing import/' {pkg}/orders.py\n"
        f"sed -i '/^        if self.net_total() > FREE_SHIPPING_OVER:/,/^        return SHIPPING_FEE$/c\\        return shipping_fee(self.net_total())' {pkg}/orders.py\n"
        f"sed -i 's/from {pkg}.orders import FREE_SHIPPING_OVER, SHIPPING_FEE, Order, OrderLine, group_orders/from {pkg}.orders import Order, OrderLine, group_orders\\nfrom {pkg}.shipping import FREE_SHIPPING_OVER, SHIPPING_FEE/' tests/test_orders.py"
    )
    orders_path = pkg + "/orders.py"
    constants = f'FREE_SHIPPING_OVER = Decimal("{params.free_over}")\nSHIPPING_FEE = Decimal("{params.shipping_fee}")\n\n\n'
    old_block = '        if self.net_total() > FREE_SHIPPING_OVER:\n            return Decimal("0.00")\n        return SHIPPING_FEE'
    old_import = f"from {pkg}.orders import FREE_SHIPPING_OVER, SHIPPING_FEE, Order, OrderLine, group_orders"
    new_import = f"from {pkg}.orders import Order, OrderLine, group_orders\nfrom {pkg}.shipping import FREE_SHIPPING_OVER, SHIPPING_FEE"
    edit_n = "\n".join(
        [
            f"write {nq(pkg + '/shipping.py')} {nq(shipping_py)}",
            nurt_replace(orders_path, constants, ""),
            nurt_replace(orders_path, old_block, "        return shipping_fee(self.net_total())"),
            nurt_replace(orders_path, "from .pricing import", "from .shipping import shipping_fee\nfrom .pricing import"),
            nurt_replace("tests/test_orders.py", old_import, new_import),
        ]
    )
    bash = [
        "git status --short; git log --oneline -n 5",
        f"grep -rn -e FREE_SHIPPING_OVER -e SHIPPING_FEE -e 'def shipping' . --include='*.py' --include='*.md'",
        f"sed -n '1,25p' {pkg}/orders.py; sed -n '45,70p' {pkg}/orders.py",
        edit_b,
        f"git diff --stat; {tests_bash()}",
        f"printf '%s\\n' '- `{pkg}/shipping.py`: shipping fee and the free shipping threshold' >> /dev/null; sed -i 's|^- `{pkg}/orders.py`: orders and lines, shipping|- `{pkg}/orders.py`: orders and lines\\n- `{pkg}/shipping.py`: shipping fee and the free shipping threshold|' docs/architecture.md",
        commit_bash(subject, ["."]),
    ]
    nurt = [
        'git.status "."\ngit.log "." count: 5 |> select short_id, subject',
        'search /FREE_SHIPPING_OVER|SHIPPING_FEE|def shipping/ "." glob: "**/*.{py,md}"',
        f'read {nq(pkg + "/orders.py")} lines: 1..25\nread {nq(pkg + "/orders.py")} lines: 45..70',
        edit_n,
        f'git.diff "." stat: true\n{tests_nurt()}',
        (
            f"replace {nq('- `' + pkg + '/orders.py`: orders and lines, shipping')} "
            f"{nq('- `' + pkg + '/orders.py`: orders and lines' + chr(10) + '- `' + pkg + '/shipping.py`: shipping fee and the free shipping threshold')} "
            f'in: ["docs/architecture.md"] mode: literal expect: 1'
        ),
        commit_nurt(subject, ["."]),
    ]
    hidden = (
        "import unittest\nfrom decimal import Decimal\n\n"
        f"from {pkg}.orders import Order, OrderLine\nfrom {pkg}.shipping import FREE_SHIPPING_OVER, SHIPPING_FEE, shipping_fee\n\n\n"
        "class Acceptance(unittest.TestCase):\n"
        "    def test_fee_at_and_above_the_threshold(self):\n"
        "        self.assertEqual(shipping_fee(FREE_SHIPPING_OVER), SHIPPING_FEE)\n"
        "        self.assertEqual(shipping_fee(FREE_SHIPPING_OVER + Decimal('0.01')), Decimal('0.00'))\n\n"
        "    def test_order_uses_the_module(self):\n"
        "        order = Order('O', 'C')\n"
        "        order.add(OrderLine('A', 'toys', 1, Decimal('1.00')))\n"
        "        self.assertEqual(order.shipping(), SHIPPING_FEE)\n"
    )
    text = (
        f"Orders and shipping are mixed up in `{pkg}/orders.py`. Move the shipping rules (the free shipping threshold, the fee and the decision "
        f"which one applies) into a new module `{pkg}/shipping.py` that offers a function `shipping_fee(net_total)` and the two constants; "
        "`Order.shipping()` must use it. Keep the behaviour, keep the tests green (adjust imports in the tests where needed, nothing else), "
        f"list the new module in `docs/architecture.md` and commit with the message \"{subject}\"."
    )
    return Scenario(
        id=identifier, domain=DOMAIN, family="refactor", nl=text, prepare=prepare_clean(seed),
        stages=[
            acceptance_stage(), suite_stage(),
            {"id": "constants-moved", "weight": 2, "expect": {"files": {
                f"{pkg}/orders.py": {"not_contains": ["FREE_SHIPPING_OVER =", "SHIPPING_FEE ="], "contains": ["shipping_fee("]},
                f"{pkg}/shipping.py": {"contains": ["def shipping_fee"]},
            }}},
            {"id": "tests-imports-only", "weight": 2, "renamed_only": {"globs": ["tests/**"], "pairs": [], "ignore": [r"^\s*(from|import) "]}},
            {"id": "docs-updated", "weight": 1, "expect": {"files": {"docs/architecture.md": {"contains": [f"{pkg}/shipping.py"]}}}},
            commit_stage(subject),
        ],
        allowed=[f"{pkg}/**", "tests/**", "docs/**"],
        bash=bash, nurt=nurt, hidden={"tests/test_acceptance.py": hidden},
        negatives=[
            Negative("copy-only", f"cp {pkg}/orders.py {pkg}/shipping.py", "adds a module that is a copy of the orders module"),
            Negative("alias-without-move", f"printf 'from .orders import FREE_SHIPPING_OVER, SHIPPING_FEE\\n' > {pkg}/shipping.py", "adds the module as a thin alias and leaves the rules in orders"),
        ],
        tags=["refactor", "extract-module", "multi-file", "docs", "tests"],
    )


def scenarios() -> list[Scenario]:
    """Returns the tasks of the domain."""
    discount_test = (
        "import unittest\n\nfrom @pkg@.pricing import quantity_discount\nfrom @pkg@ import pricing\n\n\n"
        "class Acceptance(unittest.TestCase):\n    def test_new_name(self):\n        self.assertEqual(quantity_discount(1), 0)\n"
        "    def test_old_name_gone(self):\n        self.assertFalse(hasattr(pricing, 'volume_discount'))\n"
    )
    split_test = (
        "import unittest\nfrom decimal import Decimal\n\nfrom @pkg@ import money\n\n\n"
        "class Acceptance(unittest.TestCase):\n    def test_new_name(self):\n        self.assertEqual(sum(money.share_evenly('1.00', 3)), Decimal('1.00'))\n"
        "    def test_old_name_gone(self):\n        self.assertFalse(hasattr(money, 'split_evenly'))\n"
    )
    stock_test = (
        "import unittest\n\nfrom @pkg@ import inventory\n\n\n"
        "class Acceptance(unittest.TestCase):\n    def test_new_name(self):\n        self.assertEqual(inventory.StockLedger({'A': 3}).available('A'), 3)\n"
        "    def test_old_name_gone(self):\n        self.assertFalse(hasattr(inventory, 'Stock'))\n"
    )
    money_test = (
        "import unittest\n\nfrom @pkg@ import invoices, money\n\n\n"
        "class Acceptance(unittest.TestCase):\n    def test_new_name(self):\n        self.assertEqual(money.money_text('1.5'), '1.50 ' + money.money_text('0').split()[-1])\n"
        "    def test_old_name_gone(self):\n        self.assertFalse(hasattr(money, 'format_money'))\n"
        "        self.assertFalse(hasattr(invoices, 'format_money'))\n"
    )
    return [
        rename_symbol("refactor-001", 1, "volume_discount", "quantity_discount", "function", discount_test),
        rename_symbol("refactor-002", 2, "split_evenly", "share_evenly", "function", split_test),
        rename_symbol("refactor-003", 3, "Stock", "StockLedger", "class", stock_test),
        rename_symbol("refactor-004", 4, "format_money", "money_text", "function", money_test),
        rename_module("refactor-005", 5),
        extract_shipping("refactor-006", 6),
    ]

# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
