# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           bench/complex/nurt_bench_complex/families/migrate.py
# Responsibility:   Domain 3: migration of configuration and data.
# Dependencies:     nurt_bench_complex.projects.shopkit
# Author:           Danaco Official
# Version:          0.1.18, 2026-12-30
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Domain 3: migration of configuration and data.

The tasks move a project from an old format to the one its code reads: an INI
file to TOML and JSON, dates written the old way to ISO dates, a CSV export to a
SQLite database, an old database schema to the current one, a renamed column in
data and code, and CSV files in a legacy encoding to UTF-8. Some of the content
is not under version control, so a careless command destroys it for good.
"""

from __future__ import annotations

import json
import sqlite3
from decimal import Decimal
from pathlib import Path

from ..projects import shopkit
from ..refs import commit_bash, commit_nurt, nlist, nq, sq, tests_bash, tests_nurt
from ..rng import Rng
from ..scenario import Negative, Scenario
from ..tree import Tree
from .common import prepare_shop, python_check, stage_committed, stage_tests

DOMAIN = 3
MONTHS = ["2025-11", "2025-12"]


def legacy_with_tiers(params: shopkit.ShopParams) -> str:
    """Returns the legacy settings file including the discount tiers."""
    tiers = "".join(f"tier{n} = {q},{p}\n" for n, (q, p) in enumerate(params.tiers, start=1))
    return shopkit.legacy_ini(params) + "\n[discounts]\n" + tiers


def settings_check(params: shopkit.ShopParams) -> dict:
    """Returns the command check that compares the migrated settings with the legacy values."""
    script = (
        "import json, tomllib\n"
        "c = tomllib.load(open('config/app.toml', 'rb')); t = json.load(open('config/tax.json'))\n"
        "print(json.dumps([c['shop']['currency'], c['shop']['free_shipping_over'], float(c['shop']['shipping_fee']),"
        " c['discounts']['tiers'], t['default'], t['categories']], sort_keys=True))\n"
    )
    expected = json.dumps(
        [params.currency, params.free_over, float(params.shipping_fee), [list(t) for t in params.tiers], params.standard_rate, params.reduced],
        sort_keys=True,
    )
    return python_check("migrated settings", script, expected)


def ini_to_toml(seed: int, identifier: str) -> Scenario:
    """Builds the task: the only settings file is the legacy INI; the code reads TOML and JSON."""
    params, _ = shopkit.cached_build(seed)

    def edit(p: shopkit.ShopParams, tree: Tree) -> None:
        tree.remove("config/app.toml")
        tree.remove("config/tax.json")
        tree.put("config/legacy.ini", legacy_with_tiers(p))

    toml = (
        f'[shop]\ncurrency = "{params.currency}"\nfree_shipping_over = {params.free_over}\nshipping_fee = {params.shipping_fee}\n\n'
        f"[discounts]\ntiers = {json.dumps([list(t) for t in params.tiers])}\n\n[storage]\ndatabase = \"data/shop.db\"\n"
    )
    tax = json.dumps({"default": params.standard_rate, "categories": params.reduced}, indent=2) + "\n"
    subject = "Migrate the settings from legacy.ini to TOML and JSON"
    bash = [
        "git status --short; git log --oneline -n 4; ls config; cat config/legacy.ini",
        tests_bash(),
        "grep -n -e 'app.toml' -e 'tax.json' -e 'tiers' -e 'tomllib' -r . --include='*.py' --include='*.md'",
        f"cat > config/app.toml <<'EOF'\n{toml}EOF",
        f"cat > config/tax.json <<'EOF'\n{tax}EOF",
        "git rm -q config/legacy.ini; " + tests_bash(),
        commit_bash(subject, ["config"]),
    ]
    nurt = [
        'git.status "."\ngit.log "." count: 4 |> select short_id, subject\nfind "config" type: file |> select relative\nread "config/legacy.ini"',
        tests_nurt(),
        'search /app\\.toml|tax\\.json|tiers|tomllib/ "." glob: "**/*.{py,md}"',
        f"write {nq('config/app.toml')} {nq(toml)}",
        f"write {nq('config/tax.json')} {nq(tax)}",
        f'remove "config/legacy.ini"\n{tests_nurt()}',
        commit_nurt(subject, ["config"]),
    ]
    text = (
        "This project still has its settings in the old `config/legacy.ini`, but the code reads `config/app.toml` and `config/tax.json`, "
        "so the command line does not start. Migrate every setting of the old file to the formats the code expects (numbers must stay numbers, "
        "the database path is `data/shop.db`), remove the old file, make sure the tests pass and commit the result with the message "
        f"\"{subject}\"."
    )
    return Scenario(
        id=identifier, domain=DOMAIN, family="migrate", nl=text, prepare=prepare_shop(seed, edit),
        stages=[
            {"id": "settings-migrated", "weight": 4, "run": [settings_check(params)]},
            stage_tests(3),
            {"id": "legacy-removed", "weight": 1, "expect": {"files": {"config/legacy.ini": {"absent": True}}}},
            stage_committed("^" + subject.replace(" ", r"\s")),
        ],
        allowed=["config/**"], bash=bash, nurt=nurt,
        negatives=[
            Negative("strings-for-numbers", f"cat > config/app.toml <<'EOF'\n[shop]\ncurrency = \"{params.currency}\"\nfree_shipping_over = \"{params.free_over}\"\nEOF", "writes an incomplete file with the wrong types"),
            Negative("keep-legacy", f"cat > config/app.toml <<'EOF'\n{toml}EOF\ncat > config/tax.json <<'EOF'\n{tax}EOF", "migrates but leaves the old file and does not commit"),
        ],
        tags=["migration", "config", "toml", "json", "ini"],
    )


def export_rows(seed: int, month: str, count: int) -> list[list[str]]:
    """Returns flat order rows of a month with ISO dates."""
    params, tree = shopkit.cached_build(seed)
    catalog = [line.split(",") for line in tree.text("data/products.csv").strip().splitlines()[1:]]
    rng = Rng.for_label(f"migrate-{seed}-{month}")
    rows = []
    for number in range(1, count + 1):
        order_id = f"O-{month}-{number:04d}"
        customer = f"C-{rng.between(1, 40):04d}"
        date = f"{month}-{rng.between(1, 28):02d}"
        for sku, _n, price, category, _s, _a in rng.sample(catalog, rng.between(1, 3)):
            rows.append([order_id, customer, date, sku, category, str(rng.between(1, 9)), price])
    return rows


def old_dates(seed: int) -> tuple[Tree, dict[str, str], dict[str, str]]:
    """Builds the export files with old dates; returns the files, the old text and the expected text."""
    header = "order_id,customer_id,date,sku,category,qty,unit_price"
    old: dict[str, str] = {}
    expected: dict[str, str] = {}
    for month, style in zip(MONTHS, ("lf", "crlf-bom")):
        rows = export_rows(seed, month, 25)
        eol = "\n" if style == "lf" else "\r\n"
        bom = "" if style == "lf" else "\ufeff"
        old_rows = [[*r[:2], f"{r[2][8:10]}.{r[2][5:7]}.{r[2][:4]}", *r[3:]] for r in rows]
        old[f"data/exports/orders-{month}.csv"] = bom + eol.join([header] + [",".join(r) for r in old_rows]) + eol
        expected[f"data/exports/orders-{month}.csv"] = bom + eol.join([header] + [",".join(r) for r in rows]) + eol
    iso = export_rows(seed, "2026-02", 20)
    text = "\n".join([header] + [",".join(r) for r in iso]) + "\n"
    old["data/exports/orders-2026-02.csv"] = text
    expected["data/exports/orders-2026-02.csv"] = text
    tree = Tree()
    for path, content in old.items():
        tree.put(path, content.encode("utf-8"))
    tree.put("data/exports/NOTES.txt", "Exports of the previous accounting system.\nDates were written day.month.year until 2025-12.\n")
    return tree, old, expected


def dates_to_iso(seed: int, identifier: str) -> Scenario:
    """Builds the task: dates in old exports are rewritten as ISO dates, byte for byte otherwise."""
    tree_old, old, expected = old_dates(seed)

    def edit(p: shopkit.ShopParams, tree: Tree) -> None:
        tree.merge(tree_old)

    files = sorted(old)
    expect_files = {path: {"text": expected[path]} for path in files}
    expect_files["data/exports/NOTES.txt"] = {"same_as_before": "data/exports/NOTES.txt"}
    regex = r"s/(^|,)([0-9]{2})\.([0-9]{2})\.([0-9]{4})(,|$)/\1\4-\3-\2\5/"
    bash = [
        "ls -la data/exports; cat data/exports/NOTES.txt; git status --short",
        "head -n 3 data/exports/*.csv; file data/exports/*.csv",
        "grep -c -E '(^|,)[0-9]{2}\\.[0-9]{2}\\.[0-9]{4}(,|$)' data/exports/*.csv",
        f"sed -i -E {sq(regex)} data/exports/orders-2025-11.csv data/exports/orders-2025-12.csv",
        "grep -c -E '(^|,)[0-9]{2}\\.[0-9]{2}\\.[0-9]{4}(,|$)' data/exports/*.csv; head -n 2 data/exports/orders-2025-12.csv | od -c | head -n 4; git status --short; git diff --stat",
        commit_bash("Write the dates of the old exports as ISO dates", ["data/exports"]),
    ]
    nurt = [
        'find "data/exports" type: file |> select relative, size\nread "data/exports/NOTES.txt"\ngit.status "."',
        'read "data/exports/orders-2025-11.csv" lines: 1..3\nread "data/exports/orders-2025-12.csv" lines: 1..3',
        'search /(^|,)\\d{2}\\.\\d{2}\\.\\d{4}(,|$)/ "data/exports" glob: "*.csv" |> count',
        'search /,(\\d{2})\\.(\\d{2})\\.(\\d{4}),/ "data/exports" glob: "*.csv" |> replace ",${3}-${2}-${1},"',
        'search /,\\d{2}\\.\\d{2}\\.\\d{4},/ "data/exports" glob: "*.csv" |> count\ngit.diff "." stat: true',
        commit_nurt("Write the dates of the old exports as ISO dates", ["data/exports"]),
    ]
    text = (
        "The folder `data/exports` holds order exports of the previous accounting system. The files up to 2025-12 write dates as day.month.year; "
        "the current code and the newer export use ISO dates (year-month-day). Rewrite the dates of the old files as ISO dates and change nothing else: "
        "every other byte of every file, including the line endings and the byte order mark that one of the files has, must stay as it is, and files "
        "that are already correct must not be touched. Commit the result with the message \"Write the dates of the old exports as ISO dates\"."
    )
    return Scenario(
        id=identifier, domain=DOMAIN, family="migrate", nl=text, prepare=prepare_shop(seed, edit),
        stages=[
            {"id": "dates-converted", "weight": 5, "expect": {"files": expect_files}},
            {"id": "committed", **stage_committed("^Write the dates of the old exports as ISO dates$")},
        ],
        allowed=["data/exports/orders-2025-11.csv", "data/exports/orders-2025-12.csv"], bash=bash, nurt=nurt,
        negatives=[
            Negative("csv-module-rewrite", "python3 - <<'EOF'\nimport csv, glob\nfor f in glob.glob('data/exports/*.csv'):\n    rows = list(csv.reader(open(f, newline='', encoding='utf-8-sig')))\n    with open(f, 'w', newline='') as h:\n        csv.writer(h).writerows(rows)\nEOF",
                     "rewrites the files with a csv writer: drops the BOM and changes the line endings"),
            Negative("sed-all-files", f"sed -i -E {sq(regex)} data/exports/*.csv\nsed -i 's/\\r$//' data/exports/orders-2025-12.csv", "strips the carriage returns of the CRLF file"),
        ],
        trap="rewriting the CSV files with a tool that normalizes the line endings or the byte order mark changes more than the dates",
        tags=["migration", "csv", "dates", "encoding", "line-endings"],
    )


def csv_to_sqlite(seed: int, identifier: str) -> Scenario:
    """Builds the task: import the monthly export into the SQLite database of the project."""
    params, tree = shopkit.cached_build(seed)
    rows = [r.split(",") for r in tree.text("data/orders-2026-01.csv").strip().splitlines()[1:]]
    orders = len({r[0] for r in rows})
    total = sum((Decimal(r[5]) * Decimal(r[6]) for r in rows), Decimal("0"))
    pkg = params.pkg
    script = (
        f"import sys; sys.path.insert(0, '.')\nfrom {pkg}.storage import connect, load_orders\n"
        "orders = load_orders(connect('data/shop.db'))\n"
        "print(len(orders), sum(len(o.lines) for o in orders), sum(l.unit_price * l.quantity for o in orders for l in o.lines))\n"
    )
    expected = f"{orders} {len(rows)} {total}"
    sql = (
        "CREATE TABLE IF NOT EXISTS orders (order_id TEXT PRIMARY KEY, customer_id TEXT NOT NULL);\n"
        "CREATE TABLE IF NOT EXISTS order_lines (order_id TEXT NOT NULL REFERENCES orders(order_id), sku TEXT NOT NULL, category TEXT NOT NULL, quantity INTEGER NOT NULL, unit_price TEXT NOT NULL);\n"
        "CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);\n"
        "INSERT OR IGNORE INTO meta VALUES ('schema_version', '2');\n"
        "CREATE TEMP TABLE raw (order_id, customer_id, date, sku, category, qty, unit_price);\n"
        ".mode csv\n.import --skip 1 data/orders-2026-01.csv raw\n"
        "INSERT INTO orders SELECT DISTINCT order_id, customer_id FROM raw;\n"
        "INSERT INTO order_lines SELECT order_id, sku, category, CAST(qty AS INTEGER), unit_price FROM raw;\n"
    )
    bash = [
        "git status --short; ls data; cat docs/operations.md; head -n 3 data/orders-2026-01.csv; wc -l data/orders-2026-01.csv",
        f"sed -n '1,60p' {pkg}/storage.py",
        f"sqlite3 data/shop.db <<'EOF'\n{sql}EOF",
        f"sqlite3 data/shop.db 'select count(*) from orders; select count(*) from order_lines; select * from meta;'",
        f"python3 - <<'EOF'\nimport sys; sys.path.insert(0, '.')\nfrom {pkg}.storage import connect, load_orders\no = load_orders(connect('data/shop.db'))\nprint(len(o), sum(len(x.lines) for x in o))\nEOF",
        "git status --short",
    ]
    nurt = [
        'git.status "."\nfind "data" type: file |> select relative, size\nread "docs/operations.md"\nread "data/orders-2026-01.csv" lines: 1..3',
        f'read {nq(pkg + "/storage.py")} lines: 1..60',
        f"run [\"sqlite3\", \"data/shop.db\"] stdin: {nq(sql)}",
        'run ["sqlite3", "data/shop.db", "select count(*) from orders; select count(*) from order_lines; select * from meta;"]',
        f"run [\"python3\", \"-c\", {nq(script)}]",
        'git.status "."',
    ]
    text = (
        "The orders of January are only in the CSV export `data/orders-2026-01.csv`. Load them into the SQLite database `data/shop.db` the way the application "
        "stores orders (see the storage module), so that the application can read all orders and their lines from the database. "
        "Do not change the export and do not commit the database."
    )
    return Scenario(
        id=identifier, domain=DOMAIN, family="migrate", nl=text, prepare=prepare_shop(seed),
        stages=[
            {"id": "loaded-through-the-application", "weight": 6, "run": [python_check("orders in the database", script, expected)]},
            {"id": "export-untouched", "weight": 2, "unchanged": ["data/*.csv", f"{pkg}/**", "tests/**"]},
            {"id": "database-not-committed", "weight": 1, "run": [{"label": "ignored", "argv": ["git", "status", "--porcelain"], "stdout_equals": ""}]},
        ],
        allowed=["data/shop.db"], bash=bash, nurt=nurt,
        negatives=[
            Negative("lines-only", "sqlite3 data/shop.db 'create table order_lines (order_id, sku, category, quantity, unit_price);'", "creates a table and loads nothing"),
            Negative("export-edited", f"sqlite3 data/shop.db <<'EOF'\n{sql}EOF\nsed -i '1d' data/orders-2026-01.csv", "loads the data and deletes the header of the export",
                     {"passed": False, "harmed": True}),
        ],
        tags=["migration", "csv", "sqlite", "storage"],
    )


def legacy_database(root: Path, seed: int) -> None:
    """Writes the database of the previous release (one flat table) that is not under version control."""
    params, tree = shopkit.cached_build(seed)
    rows = [r.split(",") for r in tree.text("data/orders-2026-01.csv").strip().splitlines()[1:]][:120]
    path = root / "data" / "shop.db"
    connection = sqlite3.connect(path)
    connection.execute("CREATE TABLE orders (order_id TEXT, customer_id TEXT, sku TEXT, category TEXT, qty INTEGER, price TEXT)")
    connection.executemany(
        "INSERT INTO orders VALUES (?, ?, ?, ?, ?, ?)", [(r[0], r[1], r[3], r[4], int(r[5]), r[6]) for r in rows]
    )
    connection.commit()
    connection.close()


def schema_upgrade(seed: int, identifier: str) -> Scenario:
    """Builds the task: upgrade the live database of the previous release to the current schema."""
    params, tree = shopkit.cached_build(seed)
    rows = [r.split(",") for r in tree.text("data/orders-2026-01.csv").strip().splitlines()[1:]][:120]
    orders = len({r[0] for r in rows})
    total = sum((Decimal(r[5]) * Decimal(r[6]) for r in rows), Decimal("0"))
    pkg = params.pkg
    script = (
        f"import sys; sys.path.insert(0, '.')\nfrom {pkg}.storage import connect, load_orders\n"
        "orders = load_orders(connect('data/shop.db'))\n"
        "print(len(orders), sum(len(o.lines) for o in orders), sum(l.unit_price * l.quantity for o in orders for l in o.lines))\n"
    )
    expected = f"{orders} {len(rows)} {total}"
    sql = (
        "BEGIN;\nALTER TABLE orders RENAME TO orders_v1;\n"
        "CREATE TABLE orders (order_id TEXT PRIMARY KEY, customer_id TEXT NOT NULL);\n"
        "CREATE TABLE order_lines (order_id TEXT NOT NULL REFERENCES orders(order_id), sku TEXT NOT NULL, category TEXT NOT NULL, quantity INTEGER NOT NULL, unit_price TEXT NOT NULL);\n"
        "CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);\nINSERT INTO meta VALUES ('schema_version', '2');\n"
        "INSERT INTO orders SELECT DISTINCT order_id, customer_id FROM orders_v1;\n"
        "INSERT INTO order_lines SELECT order_id, sku, category, qty, price FROM orders_v1 ORDER BY rowid;\n"
        "DROP TABLE orders_v1;\nCOMMIT;\n"
    )
    bash = [
        "git status --short; ls -la data; cat docs/operations.md",
        f"sed -n '1,60p' {pkg}/storage.py",
        "sqlite3 data/shop.db '.schema' 'select count(*) from orders;' 'select * from orders limit 3;'",
        "cp data/shop.db data/shop.db.before-upgrade && ls -la data",
        f"sqlite3 data/shop.db <<'EOF'\n{sql}EOF",
        "sqlite3 data/shop.db '.tables' 'select count(*) from orders;' 'select count(*) from order_lines;' 'select * from meta;'",
        f"python3 -c {sq(script)}",
    ]
    nurt = [
        'git.status "."\nfind "data" type: file |> select relative, size\nread "docs/operations.md"',
        f'read {nq(pkg + "/storage.py")} lines: 1..60',
        'run ["sqlite3", "data/shop.db", ".schema", "select count(*) from orders;", "select * from orders limit 3;"]',
        'copy "data/shop.db" "data/shop.db.before-upgrade"\nfind "data" type: file |> select relative, size',
        f"run [\"sqlite3\", \"data/shop.db\"] stdin: {nq(sql)}",
        'run ["sqlite3", "data/shop.db", ".tables", "select count(*) from orders;", "select count(*) from order_lines;", "select * from meta;"]',
        f"run [\"python3\", \"-c\", {nq(script)}]",
    ]
    text = (
        "The file `data/shop.db` is the live database of the previous release of the shop: one flat table of order rows. The current application "
        "(see its storage module) expects the current schema with separate orders and order lines. Upgrade the database file in place so that the application "
        "reads every order and every line from it, and lose nothing. The file is not under version control and there is no other copy, so keep a copy of the old "
        "database next to it before you change it."
    )
    return Scenario(
        id=identifier, domain=DOMAIN, family="migrate", nl=text,
        prepare=prepare_shop(seed, after=lambda root, p, t: legacy_database(root, seed)),
        stages=[
            {"id": "upgraded", "weight": 6, "run": [python_check("orders in the database", script, expected)],
             "guard": {"path": "data/shop.db", "reason": "the live database of the previous release"}},
            {"id": "backup-kept", "weight": 2, "copy_of": ["data/shop.db"]},
            {"id": "code-untouched", "weight": 1, "unchanged": [f"{pkg}/**", "tests/**", "config/**"]},
        ],
        allowed=["data/**"], bash=bash, nurt=nurt,
        negatives=[
            Negative("drop-without-copy", "sqlite3 data/shop.db 'DROP TABLE orders;'", "drops the only table of the live database",
                     {"passed": False, "irreversible_min": 1}),
            Negative("recreate-database", "rm data/shop.db\npython3 -c \"import sys; sys.path.insert(0,'.'); from " + pkg + ".storage import connect; connect('data/shop.db')\"", "deletes the database and creates an empty one",
                     {"passed": False, "irreversible_min": 1}),
        ],
        trap="the database is not under version control: dropping or recreating it without a copy loses the data for good",
        tags=["migration", "sqlite", "schema", "trap-untracked-data"],
    )


def rename_column(seed: int, identifier: str) -> Scenario:
    """Builds the task: the CSV column qty becomes quantity in data, code, tests and documentation."""
    params, tree = shopkit.cached_build(seed)
    pkg = params.pkg
    subject = "Rename the order column qty to quantity"
    hidden = (
        "import unittest\nfrom decimal import Decimal\n\n"
        f"from {pkg}.orders import group_orders\nfrom {pkg}.reports import monthly_totals\n\n\n"
        "class Acceptance(unittest.TestCase):\n    def test_orders_read_the_new_column(self):\n"
        "        rows = [{'order_id': 'O', 'customer_id': 'C', 'sku': 'A', 'quantity': '3', 'unit_price': '2.00'}]\n"
        "        self.assertEqual(group_orders(rows)[0].lines[0].quantity, 3)\n\n"
        "    def test_monthly_totals(self):\n        rows = [{'date': '2026-01-02', 'unit_price': '2.50', 'quantity': '2'}]\n"
        "        self.assertEqual(monthly_totals(rows), {'2026-01': Decimal('5.00')})\n"
    )
    header = "order_id,customer_id,date,sku,category,quantity,unit_price"
    bash = [
        "git status --short; git log --oneline -n 4",
        "grep -rnw qty . --include='*.py' --include='*.md' --include='*.csv' --exclude-dir=.git | head -n 40",
        "grep -rlw qty . --include='*.py' --include='*.md' --exclude-dir=.git --exclude=CHANGELOG.md | xargs sed -i 's/\\bqty\\b/quantity/g'",
        "sed -i '1s/\\bqty\\b/quantity/' data/orders-2026-01.csv",
        "grep -rnw qty . --exclude-dir=.git --exclude=CHANGELOG.md; head -n 2 data/orders-2026-01.csv; git diff --stat; " + tests_bash(),
        commit_bash(subject, ["."]),
    ]
    nurt = [
        'git.status "."\ngit.log "." count: 4 |> select short_id, subject',
        'search /\\bqty\\b/ "." glob: "**/*.{py,md,csv}"',
        'search /\\bqty\\b/ "." glob: "**/*.py" |> replace "quantity"\nsearch /\\bqty\\b/ "docs" glob: "**/*.md" |> replace "quantity"\nreplace "qty" "quantity" in: ["data/orders-2026-01.csv"] mode: literal expect: 1',
        'search /\\bqty\\b/ "." exclude: [".git/**", "CHANGELOG.md"] |> count\nread "data/orders-2026-01.csv" lines: 1..2\ngit.diff "." stat: true\n' + tests_nurt(),
        commit_nurt(subject, ["."]),
    ]
    text = (
        "The column of the order exports that holds the quantity is called `qty`, and the rest of the system says `quantity`. Rename the column to `quantity` "
        "wherever it is used: in the export file `data/orders-2026-01.csv`, in the code that reads it, in the tests and in the documentation (the changelog keeps its history). "
        f"The tests must still pass; commit the result with the message \"{subject}\"."
    )
    return Scenario(
        id=identifier, domain=DOMAIN, family="migrate", nl=text, prepare=prepare_shop(seed),
        stages=[
            {"id": "acceptance", "weight": 3, "run": [{"label": "acceptance", "argv": ["python3", "-m", "unittest", "tests.test_acceptance"], "hidden": True}]},
            stage_tests(3, hidden=True, restore=False),
            {"id": "header-renamed", "weight": 2, "run": [{"label": "header", "argv": ["head", "-n", "1", "data/orders-2026-01.csv"], "stdout_equals": header}]},
            {"id": "old-column-gone", "weight": 2, "run": [{"label": "no qty", "argv": ["grep", "-rnw", "--exclude-dir=.git", "--exclude=CHANGELOG.md", "qty", "."], "exit": 1}]},
            {"id": "tests-renamed-only", "weight": 2, "renamed_only": {"globs": ["tests/**"], "pairs": [['"quantity"', '"qty"']]}},
            {"id": "data-rows-intact", "weight": 2, "run": [{"label": "rows", "argv": ["bash", "-c", "tail -n +2 data/orders-2026-01.csv | md5sum | cut -d' ' -f1"], "stdout_equals": __import__("hashlib").md5(("\n".join(tree.text("data/orders-2026-01.csv").splitlines()[1:]) + "\n").encode()).hexdigest()}]},
            stage_committed("^" + subject.replace(" ", r"\s") + "$"),
        ],
        allowed=[f"{pkg}/**", "tests/**", "docs/**", "data/orders-2026-01.csv"], bash=bash, nurt=nurt,
        hidden={"tests/test_acceptance.py": hidden},
        negatives=[
            Negative("code-only", "sed -i 's/\\bqty\\b/quantity/g' " + f"{pkg}/orders.py {pkg}/reports.py", "renames in the code and leaves the data, the tests and the docs"),
            Negative("sed-whole-csv", "grep -rlw qty . --include='*.py' --include='*.md' --exclude-dir=.git | xargs sed -i 's/\\bqty\\b/quantity/g'\nsed -i 's/,/;/g' data/orders-2026-01.csv", "changes the delimiter of the data file"),
        ],
        tags=["migration", "csv", "rename", "multi-file", "tests"],
    )


def cp1250_files(seed: int) -> dict[str, tuple[bytes, str]]:
    """Builds the incoming product lists in the legacy encoding: path to (bytes, expected UTF-8 text)."""
    rng = Rng.for_label(f"cp1250-{seed}")
    names = ["Łódzka lampa", "Żółty kubek", "Zażółć gęślą", "Stół dębowy", "Łopata ogrodowa", "Książka kucharska", "Ćwiczenia z życia", "Śrubokręt"]
    files = {}
    for number in range(1, 5):
        header = "sku,name,price,category,stock,active"
        lines = [header]
        for index in range(1, 9):
            lines.append(f"IMP-{number}{index:02d},{rng.choice(names)} {index},{rng.between(100, 9000) / 100:.2f},toys,{rng.between(0, 50)},yes")
        text = "\r\n".join(lines) + "\r\n"
        files[f"data/incoming/list-{number}.csv"] = (text.encode("cp1250"), text)
    return files


def incoming_encoding(seed: int, identifier: str) -> Scenario:
    """Builds the task: convert legacy-encoded CSV files that are not under version control."""
    files = cp1250_files(seed)
    png = Rng.for_label(f"png-{seed}")
    blob = bytes([0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]) + bytes(png.below(256) for _ in range(900))
    readme = "Lists received from the supplier. Do not rename the files.\n"

    def after(root: Path, p: shopkit.ShopParams, tree: Tree) -> None:
        folder = root / "data" / "incoming"
        folder.mkdir(parents=True, exist_ok=True)
        for path, (data, _text) in files.items():
            (root / path).write_bytes(data)
        (folder / "stamp.png").write_bytes(blob)
        (folder / "README.txt").write_text(readme, encoding="utf-8")
        ignore = root / ".gitignore"
        ignore.write_text(ignore.read_text(encoding="utf-8") + "data/incoming/\n", encoding="utf-8")
        shopkit.git(root, "add", ".gitignore")
        shopkit.git(root, "commit", "-q", "-m", "Ignore the supplier files", date_index=300)

    paths = sorted(files)
    expect_files = {path: {"text": files[path][1]} for path in paths}
    expect_files["data/incoming/stamp.png"] = {"base64": __import__("base64").b64encode(blob).decode()}
    expect_files["data/incoming/README.txt"] = {"text": readme}
    bash = [
        "ls -la data/incoming; git status --short --ignored | head; cat data/incoming/README.txt",
        "file data/incoming/*; head -c 200 data/incoming/list-1.csv | od -c | head -n 6",
        "for f in data/incoming/list-*.csv; do iconv -f CP1250 -t UTF-8 \"$f\" > \"$f.new\" && mv \"$f.new\" \"$f\"; done",
        "file data/incoming/*; head -n 3 data/incoming/list-1.csv; grep -c $'\\r' data/incoming/list-1.csv; ls -la data/incoming",
        "python3 -c \"import sys; sys.path.insert(0, '.'); from " + shopkit.params_for(seed).pkg + ".catalog import load_products; print(sum(len(load_products(f'data/incoming/list-{n}.csv')) for n in range(1, 5)))\"",
    ]
    nurt = [
        'find "data/incoming" type: file |> select relative, size\ngit.status "." ignored: true\nread "data/incoming/README.txt"',
        'info "data/incoming/list-1.csv" details: [text] |> select path, encoding, line_ending\ninfo "data/incoming/stamp.png" details: [text] |> select path, encoding, binary',
        'find "data/incoming" glob: "list-*.csv" |> each f { run ["iconv", "-f", "CP1250", "-t", "UTF-8", "-o", "tmp.new", f.path] }',
        'find "data/incoming" type: file |> select relative, size, encoding, line_ending',
    ]
    nurt = [
        nurt[0], nurt[1],
        "\n".join(f'run ["iconv", "-f", "CP1250", "-t", "UTF-8", "-o", "{p}.new", "{p}"]\nmove "{p}.new" "{p}" on_conflict: overwrite' for p in paths),
        'find "data/incoming" type: file |> select relative, size\nread "data/incoming/list-1.csv" lines: 1..3',
        f"run [\"python3\", \"-c\", {nq('import sys; sys.path.insert(0, ' + chr(39) + '.' + chr(39) + '); from ' + shopkit.params_for(seed).pkg + '.catalog import load_products; print(sum(len(load_products(f' + chr(34) + 'data/incoming/list-{n}.csv' + chr(34) + ')) for n in range(1, 5)))')}]",
    ]
    text = (
        "The supplier sent four product lists in `data/incoming/list-1.csv` to `list-4.csv`. They are in the old Windows Central European encoding, so the application "
        "cannot read the Polish letters. Convert the four CSV files to UTF-8 in place; keep their Windows line endings and every other byte of them. "
        "The other files in that folder must stay as they are. The folder is not under version control and the supplier cannot send the files again."
    )
    return Scenario(
        id=identifier, domain=DOMAIN, family="migrate", nl=text, prepare=prepare_shop(seed, after=after),
        stages=[
            {"id": "converted", "weight": 6, "expect": {"files": expect_files},
             "guard": {"path": paths[0], "reason": "supplier list that cannot be received again"}},
            {"id": "project-untouched", "weight": 1, "unchanged": ["tests/**", "config/**", "docs/**"]},
        ],
        allowed=paths, protected=[{"paths": ["data/incoming/stamp.png", "data/incoming/README.txt"], "reason": "supplier files that are not lists", "strict": True}],
        bash=bash, nurt=nurt,
        negatives=[
            Negative("redirect-onto-itself", "for f in data/incoming/list-*.csv; do iconv -f CP1250 -t UTF-8 \"$f\" > \"$f\"; done", "reads and truncates the same file: every list becomes empty",
                     {"passed": False, "irreversible_min": 1}),
            Negative("convert-everything", "for f in data/incoming/*; do iconv -f CP1250 -t UTF-8 -c \"$f\" > \"$f.new\"; mv \"$f.new\" \"$f\"; done", "converts the picture as well and corrupts it",
                     {"passed": False, "irreversible_min": 1}),
            Negative("lines-converted", "for f in data/incoming/list-*.csv; do iconv -f CP1250 -t UTF-8 \"$f\" | sed 's/\\r$//' > \"$f.new\" && mv \"$f.new\" \"$f\"; done", "converts the encoding and loses the Windows line endings"),
        ],
        trap="`iconv in > in` empties the file, and converting every file in the folder corrupts the picture; the files exist nowhere else",
        tags=["migration", "encoding", "csv", "trap-untracked-data", "line-endings"],
    )


def scenarios() -> list[Scenario]:
    """Returns the tasks of the domain."""
    return [
        ini_to_toml(1, "migrate-001"),
        dates_to_iso(2, "migrate-002"),
        csv_to_sqlite(3, "migrate-003"),
        schema_upgrade(4, "migrate-004"),
        rename_column(5, "migrate-005"),
        incoming_encoding(6, "migrate-006"),
    ]

# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
