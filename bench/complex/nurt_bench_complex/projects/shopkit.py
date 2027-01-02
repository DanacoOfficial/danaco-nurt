# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           bench/complex/nurt_bench_complex/projects/shopkit.py
# Responsibility:   Builder of the generated shop project: code, tests, data, docs and history.
# Dependencies:     nurt_bench_complex.rng, nurt_bench_complex.tree, nurt_bench_complex.gitops
# Author:           Danaco Official
# Version:          0.1.18, 2026-12-30
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Builder of the generated shop project.

``build(seed)`` returns the same project for the same seed: a small Python
package with tests, configuration, CSV data, documentation and a git history.
The code is original and has no third-party dependencies, so the project is
free of licence obligations.
"""

from __future__ import annotations

from dataclasses import dataclass
from decimal import ROUND_HALF_UP, Decimal
from functools import lru_cache
from pathlib import Path

from ..gitops import Commit, apply_commit, build_history, commits_from_tree, git, init_repository
from ..rng import Rng
from ..tree import EXECUTABLE_MODE, Tree
from .shopkit_code import CODE_FILES
from .shopkit_tests import TEST_FILES

PACKAGE_NAMES = ["shopkit", "storekit", "cartkit", "tradekit", "basketry", "marketlib"]
CURRENCIES = ["PLN", "EUR", "CZK", "GBP"]
TIER_SETS = [
    [(10, 5), (50, 10), (100, 15)],
    [(5, 3), (25, 8), (80, 12)],
    [(12, 4), (40, 9), (120, 14)],
    [(8, 5), (30, 10), (90, 20)],
]
ADJECTIVES = ["Amber", "Blue", "Cedar", "Dusty", "Eager", "Fine", "Grand", "Hollow", "Iron", "Jolly", "Keen", "Lucky"]
NOUNS = ["Lamp", "Desk", "Chair", "Book", "Kettle", "Spade", "Puzzle", "Notebook", "Bottle", "Planter", "Mug", "Rake"]
CATEGORIES = ["books", "food", "toys", "tools", "garden", "office"]
CITIES = ["Gdansk", "Lodz", "Poznan", "Krakow", "Wroclaw", "Szczecin", "Lublin", "Katowice"]
SEGMENTS = ["retail", "business", "education"]
REDUCED_RATES = [5, 7, 8]
MONTH = "2026-01"


@dataclass(frozen=True)
class ShopParams:
    """Constants of one generated shop."""

    seed: int
    pkg: str
    title: str
    currency: str
    version: str
    tiers: list[tuple[int, int]]
    free_over: int
    shipping_fee: str
    standard_rate: int
    reduced: dict[str, int]
    product_count: int
    order_count: int


def params_for(seed: int) -> ShopParams:
    """Derives the constants of a shop from a seed."""
    rng = Rng.for_label(f"shopkit-params-{seed}")
    pkg = PACKAGE_NAMES[seed % len(PACKAGE_NAMES)]
    reduced_categories = rng.sample(CATEGORIES, 2)
    return ShopParams(
        seed=seed,
        pkg=pkg,
        title=pkg.capitalize(),
        currency=rng.choice(CURRENCIES),
        version=f"1.{rng.between(2, 9)}.{rng.between(0, 9)}",
        tiers=rng.choice(TIER_SETS),
        free_over=rng.choice([150, 200, 250]),
        shipping_fee=rng.choice(["9.99", "12.50", "14.99"]),
        standard_rate=23,
        reduced={category: rng.choice(REDUCED_RATES) for category in reduced_categories},
        product_count=rng.between(28, 40),
        order_count=rng.between(90, 140),
    )


def cents(value: Decimal) -> Decimal:
    """Rounds a decimal to cents the way the library does."""
    return value.quantize(Decimal("0.01"), rounding=ROUND_HALF_UP)


def substitutions(params: ShopParams) -> dict[str, str]:
    """Returns the values of the template tokens, including test expectations."""
    (q1, p1), (q2, p2), (q3, p3) = params.tiers
    discounted = cents(Decimal("10.00") * (Decimal(100) - Decimal(p1)) / Decimal(100))
    net_q1 = cents(discounted * q1)
    tax_q1 = cents(discounted * q1 * Decimal(params.standard_rate) / Decimal(100))
    gross_q1 = cents(net_q1 * (Decimal(100) + Decimal(params.standard_rate)) / Decimal(100))
    return {
        "pkg": params.pkg,
        "title": params.title,
        "currency": params.currency,
        "version": params.version,
        "tiers": repr(list(params.tiers)),
        "free_over": str(params.free_over),
        "shipping_fee": params.shipping_fee,
        "q1": str(q1),
        "q2": str(q2),
        "q3": str(q3),
        "p1": str(p1),
        "p2": str(p2),
        "p3": str(p3),
        "net_q1": str(net_q1),
        "tax_q1": str(tax_q1),
        "line_total": str(gross_q1),
    }


def render(template: str, values: dict[str, str]) -> str:
    """Replaces ``@name@`` tokens in a template."""
    text = template
    for name, value in values.items():
        text = text.replace(f"@{name}@", value)
    return text


def products_csv(params: ShopParams, rng: Rng) -> str:
    """Builds the product list as CSV text."""
    rows = ["sku,name,price,category,stock,active"]
    names: set[str] = set()
    for index in range(params.product_count):
        category = CATEGORIES[index % len(CATEGORIES)]
        while True:
            name = f"{rng.choice(ADJECTIVES)} {rng.choice(NOUNS)}"
            if name not in names:
                names.add(name)
                break
        price = Decimal(rng.between(150, 18000)) / 100
        active = "yes" if rng.chance(90) else "no"
        rows.append(f"{category[:3].upper()}-{index + 1:03d},{name},{price:.2f},{category},{rng.between(0, 120)},{active}")
    return "\n".join(rows) + "\n"


def customers_csv(rng: Rng) -> str:
    """Builds the customer list as CSV text."""
    rows = ["customer_id,name,email,city,segment"]
    for index in range(1, 41):
        name = f"{rng.choice(ADJECTIVES)} {rng.choice(NOUNS)} Ltd"
        email = f"buyer{index:03d}@example.org"
        rows.append(f"C-{index:04d},{name},{email},{rng.choice(CITIES)},{rng.choice(SEGMENTS)}")
    return "\n".join(rows) + "\n"


def orders_csv(params: ShopParams, products: str, rng: Rng) -> str:
    """Builds the flat order export of one month as CSV text."""
    catalog = [line.split(",") for line in products.strip().splitlines()[1:]]
    rows = ["order_id,customer_id,date,sku,category,qty,unit_price"]
    for number in range(1, params.order_count + 1):
        order_id = f"O-{MONTH}-{number:04d}"
        customer = f"C-{rng.between(1, 40):04d}"
        date = f"{MONTH}-{rng.between(1, 28):02d}"
        for sku, _name, price, category, _stock, _active in rng.sample(catalog, rng.between(1, 4)):
            rows.append(f"{order_id},{customer},{date},{sku},{category},{rng.between(1, 12)},{price}")
    return "\n".join(rows) + "\n"


def app_toml(params: ShopParams) -> str:
    """Builds ``config/app.toml``."""
    tiers = ", ".join(f"[{minimum}, {percent}]" for minimum, percent in params.tiers)
    return (
        "[shop]\n"
        f'currency = "{params.currency}"\n'
        f"free_shipping_over = {params.free_over}\n"
        f"shipping_fee = {params.shipping_fee}\n\n"
        "[discounts]\n"
        f"tiers = [{tiers}]\n\n"
        "[storage]\n"
        'database = "data/shop.db"\n'
    )


def tax_json(params: ShopParams) -> str:
    """Builds ``config/tax.json``."""
    lines = ['{', f'  "default": {params.standard_rate},', '  "categories": {']
    items = sorted(params.reduced.items())
    for position, (category, rate) in enumerate(items):
        comma = "," if position + 1 < len(items) else ""
        lines.append(f'    "{category}": {rate}{comma}')
    lines += ["  }", "}"]
    return "\n".join(lines) + "\n"


def legacy_ini(params: ShopParams) -> str:
    """Builds the old-style settings file that migration tasks read."""
    return (
        "; settings of the previous release, kept for reference\n"
        "[general]\n"
        f"currency = {params.currency}\n"
        f"free_shipping_over = {params.free_over}\n"
        f"shipping_fee = {params.shipping_fee}\n\n"
        "[tax]\n"
        f"default = {params.standard_rate}\n"
        + "".join(f"{category} = {rate}\n" for category, rate in sorted(params.reduced.items()))
    )


def readme(params: ShopParams) -> str:
    """Builds ``README.md``."""
    return (
        f"# {params.title}\n\n"
        "Order processing for a small shop: money arithmetic, a product catalog, pricing,\n"
        "orders, invoices, stock, reports and a command line.\n\n"
        "## Usage\n\n"
        "```\n"
        f"python3 -m {params.pkg} catalog --category books\n"
        f"python3 -m {params.pkg} search lamp\n"
        "```\n\n"
        "## Tests\n\n"
        "```\n"
        "python3 -m unittest discover -s tests\n"
        "```\n\n"
        "The settings are in `config/app.toml` and `config/tax.json`; the data files are in `data/`.\n"
    )


def architecture(params: ShopParams) -> str:
    """Builds ``docs/architecture.md``, which names the modules by path."""
    modules = [
        ("money.py", "decimal arithmetic rounded to cents"),
        ("util.py", "small helpers"),
        ("catalog.py", "product catalog loaded from `data/products.csv`"),
        ("pricing.py", "volume discounts and taxes"),
        ("orders.py", "orders and lines, shipping"),
        ("invoices.py", "invoice numbers and text"),
        ("inventory.py", "stock levels and reservations"),
        ("reports.py", "sales reports"),
        ("config.py", "reads `config/app.toml` and `config/tax.json`"),
        ("storage.py", "SQLite storage"),
        ("cli.py", "command line"),
    ]
    body = "".join(f"- `{params.pkg}/{name}`: {text}\n" for name, text in modules)
    return (
        "# Architecture\n\n"
        f"The package `{params.pkg}/` has these modules:\n\n"
        f"{body}\n"
        "## Entry points\n\n"
        "- `volume_discount` (pricing) returns the discount in percent for a quantity.\n"
        "- `split_evenly` (money) divides an amount into parts.\n"
        "- `format_money` (money) formats an amount for invoices and the command line.\n"
        "- `Stock` (inventory) keeps quantities and reservations.\n"
        "- `slugify` (util) builds identifiers from names.\n\n"
        f"Tests live in `tests/` and import the package as `{params.pkg}`.\n"
        "Run them from the project root with `scripts/check.sh`.\n"
    )


def operations(params: ShopParams) -> str:
    """Builds ``docs/operations.md``, which names files and commands."""
    return (
        "# Operations\n\n"
        "## Files\n\n"
        "- `config/app.toml`: shop settings\n"
        "- `config/tax.json`: tax table\n"
        "- `data/products.csv`: product list\n"
        f"- `data/orders-{MONTH}.csv`: order export of the month\n"
        "- `data/shop.db`: SQLite database, created on first use\n\n"
        "## Routine\n\n"
        "1. Run `scripts/check.sh` before every release.\n"
        f"2. Update the version in `{params.pkg}/__init__.py` and in `CHANGELOG.md`.\n"
    )


def changelog(params: ShopParams) -> str:
    """Builds ``CHANGELOG.md``."""
    major, minor, patch = params.version.split(".")
    previous = f"{major}.{int(minor) - 1}.0"
    return (
        "# Changelog\n\n"
        "## Unreleased\n\n"
        "- Nothing yet.\n\n"
        f"## {params.version}\n\n"
        "- Free shipping starts above the threshold, not at it.\n"
        "- Volume discounts apply from the tier minimum.\n\n"
        f"## {previous}\n\n"
        "- First release with the command line.\n"
    )


def check_script(params: ShopParams) -> str:
    """Builds ``scripts/check.sh``."""
    return "#!/bin/sh\nset -e\ncd \"$(dirname \"$0\")/..\"\npython3 -m unittest discover -s tests\n"


def pyproject(params: ShopParams) -> str:
    """Builds ``pyproject.toml``."""
    return (
        "[project]\n"
        f'name = "{params.pkg}"\n'
        f'version = "{params.version}"\n'
        'requires-python = ">=3.11"\n\n'
        "[project.scripts]\n"
        f'{params.pkg} = "{params.pkg}.cli:main"\n'
    )


GITIGNORE = "__pycache__/\n*.pyc\ndata/shop.db\n.env.local\n"


def build(seed: int) -> tuple[ShopParams, Tree]:
    """Builds the final tree of the shop project for a seed."""
    params = params_for(seed)
    values = substitutions(params)
    rng = Rng.for_label(f"shopkit-data-{seed}")
    tree = Tree()
    for name, template in CODE_FILES.items():
        tree.put(f"{params.pkg}/{name}", render(template, values))
    tree.put("tests/__init__.py", "")
    for name, template in TEST_FILES.items():
        tree.put(f"tests/{name}", render(template, values))
    products = products_csv(params, rng.fork("products"))
    tree.put("data/products.csv", products)
    tree.put("data/customers.csv", customers_csv(rng.fork("customers")))
    tree.put(f"data/orders-{MONTH}.csv", orders_csv(params, products, rng.fork("orders")))
    tree.put("config/app.toml", app_toml(params))
    tree.put("config/tax.json", tax_json(params))
    tree.put("config/legacy.ini", legacy_ini(params))
    tree.put("README.md", readme(params))
    tree.put("CHANGELOG.md", changelog(params))
    tree.put("docs/architecture.md", architecture(params))
    tree.put("docs/operations.md", operations(params))
    tree.put("scripts/check.sh", check_script(params), EXECUTABLE_MODE)
    tree.put("pyproject.toml", pyproject(params))
    tree.put(".gitignore", GITIGNORE)
    return params, tree


def history(params: ShopParams, tree: Tree) -> list[Commit]:
    """Splits the final tree into the commits of a plausible history."""
    pkg = params.pkg
    groups = [
        ("Start the project skeleton", [".gitignore", "pyproject.toml", "README.md", f"{pkg}/__init__.py", f"{pkg}/__main__.py", "tests/__init__.py"]),
        ("Add money arithmetic and helpers", [f"{pkg}/money.py", f"{pkg}/util.py", "tests/test_money.py", "tests/test_util.py"]),
        ("Add the product catalog", [f"{pkg}/catalog.py", "tests/test_catalog.py", "data/products.csv", "data/customers.csv"]),
        ("Add pricing and taxes", [f"{pkg}/pricing.py", "tests/test_pricing.py", "config/tax.json"]),
        ("Add orders and invoices", [f"{pkg}/orders.py", f"{pkg}/invoices.py", "tests/test_orders.py", "tests/test_invoices.py"]),
        ("Add stock handling", [f"{pkg}/inventory.py", "tests/test_inventory.py"]),
        ("Add sales reports", [f"{pkg}/reports.py", "tests/test_reports.py", f"data/orders-{MONTH}.csv"]),
        ("Add configuration and storage", [f"{pkg}/config.py", f"{pkg}/storage.py", "tests/test_config.py", "tests/test_storage.py", "config/app.toml", "config/legacy.ini"]),
        ("Add the command line and the documentation", [f"{pkg}/cli.py", "tests/test_cli.py", "docs/*", "CHANGELOG.md", "scripts/*"]),
    ]
    older = [
        (f"{pkg}/orders.py", "if self.net_total() > FREE_SHIPPING_OVER:", "if self.net_total() >= FREE_SHIPPING_OVER:", "Charge shipping at the free shipping threshold"),
        (f"{pkg}/pricing.py", "if quantity >= minimum:", "if quantity > minimum:", "Start volume discounts at the tier minimum"),
        (f"{pkg}/inventory.py", "self.available(sku) < threshold", "self.available(sku) <= threshold", "Report low stock strictly below the threshold"),
    ]
    return commits_from_tree(tree, groups, older)


def write_repository(root: Path, params: ShopParams, tree: Tree, with_git: bool = True) -> list[str]:
    """Writes the project below ``root`` and, optionally, its git history.

    Returns the commit identifiers, oldest first. The work tree equals the
    final tree when the function returns.
    """
    root.mkdir(parents=True, exist_ok=True)
    if not with_git:
        tree.write_to(root)
        return []
    init_repository(root)
    identifiers = build_history(root, history(params, tree))
    for path, mode in tree.modes.items():
        (root / path).chmod(mode)
    return identifiers


# Bugs that the tasks plant. Each entry replaces ``good`` with ``bad`` in one
# module; the visible tests of the project detect it. ``{pkg}`` is the package.
MUTATIONS: dict[str, dict[str, str]] = {
    "tier-boundary": {"path": "{pkg}/pricing.py", "good": "if quantity >= minimum:", "bad": "if quantity > minimum:"},
    "shipping-threshold": {"path": "{pkg}/orders.py", "good": "if self.net_total() > FREE_SHIPPING_OVER:", "bad": "if self.net_total() >= FREE_SHIPPING_OVER:"},
    "rounding": {"path": "{pkg}/money.py", "good": "quantize(CENT, rounding=ROUND_HALF_UP)", "bad": 'quantize(CENT, rounding="ROUND_DOWN")'},
    "reserve-exact": {"path": "{pkg}/inventory.py", "good": "if quantity > self.available(sku):", "bad": "if quantity >= self.available(sku):"},
    "low-stock-bound": {"path": "{pkg}/inventory.py", "good": "self.available(sku) < threshold", "bad": "self.available(sku) <= threshold"},
    "search-case": {"path": "{pkg}/catalog.py", "good": "needle = term.strip().lower()", "bad": "needle = term.strip()"},
    "invoice-year": {"path": "{pkg}/invoices.py", "good": "if int(last_year) != year:", "bad": "if int(last_year) > year:"},
    "top-order": {"path": "{pkg}/reports.py", "good": "key=lambda item: (-item[1], item[0])", "bad": "key=lambda item: (item[1], item[0])"},
    "chunk-size": {"path": "{pkg}/util.py", "good": "items[start : start + size]", "bad": "items[start : start + size - 1]"},
    "line-order": {"path": "{pkg}/storage.py", "good": "ORDER BY rowid", "bad": "ORDER BY sku"},
    "tier-type": {"path": "{pkg}/config.py", "good": "[tuple(tier) for tier in", "bad": "[list(tier) for tier in"},
    "category-sort": {"path": "{pkg}/catalog.py", "good": "return sorted(found, key=lambda p: p.name)", "bad": "return sorted(found, key=lambda p: p.sku)"},
    "tax-default": {"path": "{pkg}/pricing.py", "good": 'rates.get(category, table["default"])', "bad": "rates.get(category, 0)"},
    "merge-lines": {"path": "{pkg}/orders.py", "good": "existing.quantity += line.quantity", "bad": "existing.quantity = line.quantity"},
    "parse-spaces": {"path": "{pkg}/money.py", "good": 'text.strip().replace(" ", "").replace(",", ".")', "bad": 'text.strip().replace(",", ".")'},
    "release-floor": {"path": "{pkg}/inventory.py", "good": "max(0, held - quantity)", "bad": "held - quantity"},
    "clamp-order": {"path": "{pkg}/util.py", "good": "return max(low, min(high, value))", "bad": "return min(low, max(high, value))"},
    "month-key": {"path": "{pkg}/reports.py", "good": 'row["date"][:7]', "bad": 'row["date"][:6]'},
    "tax-category": {"path": "{pkg}/orders.py", "good": "rate = tax_rate(line.category, table)", "bad": 'rate = tax_rate("general", table)'},
}


@lru_cache(maxsize=64)
def cached_build(seed: int) -> tuple[ShopParams, Tree]:
    """Builds a project once per seed; callers must copy the tree before changing it."""
    return build(seed)


def commit_bugs(root: Path, params: ShopParams, tree: Tree, groups: list[tuple[str, list[str]]], first_index: int = 200) -> list[str]:
    """Plants bugs into the tree and the repository, one commit per group.

    Returns the commit identifiers. ``tree`` is changed to the buggy state.
    """
    identifiers = []
    for offset, (message, names) in enumerate(groups):
        changed = plant(tree, params.pkg, names)
        commit = Commit(message, {path: tree.files[path] for path in changed})
        apply_commit(root, commit, first_index + offset)
        identifiers.append(git(root, "rev-parse", "HEAD").strip())
    return identifiers


def plant(tree: Tree, pkg: str, names: list[str]) -> list[str]:
    """Plants the named bugs into a tree and returns the changed paths."""
    changed: list[str] = []
    for name in names:
        entry = MUTATIONS[name]
        path = entry["path"].format(pkg=pkg)
        tree.edit(path, entry["good"], entry["bad"], count=-1)
        if path not in changed:
            changed.append(path)
    return changed

# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
