# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           bench/projects/scenarios.py
# Responsibility:   The projects of the benchmark: the starting files, the goals of the stages and the checks of the results.
# Dependencies:     none
# Author:           Danaco Official
# Version:          0.1.18, 2026-12-31
# License:          see the LICENSE file or https://www.danaco-group.pl
"""Projects on which an agent works stage after stage, knowing only the goal of the current one.

A stage has a goal in the words of a client, an optional event that happens
before it (someone else works on the project) and a check. A check returns named
results from 0 to 1; it reads the final state and never the calls of the agent.
"""

import contextlib
import csv
import difflib
import hashlib
import io
import json
import re
import shutil
import sqlite3
import struct
import subprocess
import tempfile
import zlib
from dataclasses import dataclass, field
from html.parser import HTMLParser
from pathlib import Path


@dataclass
class Stage:
    """One goal; `restores` marks a stage that asks for an earlier state."""

    name: str
    goal: str
    check: object
    event: object = None
    restores: bool = False


@dataclass
class Project:
    """A project with its starting files and its stages."""

    name: str
    build: object
    stages: list = field(default_factory=list)


@dataclass
class Context:
    """The project directory and the copies of it after every stage (0 is the start)."""

    root: Path
    copies: Path

    def at(self, number):
        """Returns the copy of the project after the stage."""
        return self.copies / str(number)


def digest(path):
    """Returns the SHA-256 of the file, or None when it does not exist."""
    return hashlib.sha256(path.read_bytes()).hexdigest() if path.is_file() else None


def share(results):
    """Returns the share of the true values."""
    results = list(results)
    return sum(map(bool, results)) / len(results) if results else 0.0


def same_files(before, after, names):
    """Returns the share of the files whose bytes are equal in both directories."""
    return share(digest(before / n) is not None and digest(before / n) == digest(after / n) for n in names)


def write(path, text):
    """Writes the text with its line endings and creates the folder."""
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(text.encode("utf-8"))


def python(root, *arguments):
    """Runs Python in the project and returns the exit code and the output."""
    done = subprocess.run(["python3", *arguments], cwd=root, capture_output=True, text=True, timeout=60, check=False)
    return done.returncode, done.stdout


# --- website ---------------------------------------------------------------------------------

PRODUCTS = [
    ("Rye sourdough", "Bread", 19.50), ("Wheat roll", "Bread", 1.90), ("Spelt loaf", "Bread", 22.00),
    ("Onion bread", "Bread", 14.20), ("Cheesecake", "Cakes", 74.00), ("Poppy seed roll", "Cakes", 58.00),
    ("Apple pie", "Cakes", 49.90), ("Carrot cake", "Cakes", 62.50), ("Doughnut with rose jam", "Pastries", 6.50),
    ("Cinnamon bun", "Pastries", 8.90), ("Croissant", "Pastries", 7.80), ("Blueberry bun", "Pastries", 7.20),
]
PAGES = ["index.html", "products.html", "about.html", "faq.html", "contact.html"]
SHRINK = '''"""Prepares the photos for the web: writes a small copy of every photo to site/photos."""
import pathlib
import struct
import zlib


def half(data):
    """Returns the PNG of 48 by 48 pixels with every second pixel."""
    size = struct.unpack(">I", data[33:37])[0]
    rows = zlib.decompress(data[41:41 + size])
    small = b"".join(b"\\0" + b"".join(rows[y * 145 + 1 + x * 3:][:3] for x in range(0, 48, 2)) for y in range(0, 48, 2))

    def chunk(kind, body):
        return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body))

    return data[:8] + chunk(b"IHDR", struct.pack(">IIBBBBB", 24, 24, 8, 2, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(small)) + chunk(b"IEND", b"")


source, target = pathlib.Path("photos"), pathlib.Path("site/photos")
target.mkdir(parents=True, exist_ok=True)
for number, photo in enumerate(sorted(source.glob("*.png"))):
    data = photo.read_bytes()
    (target / photo.name).write_bytes(half(data))
    if number % 3:
        photo.unlink()
    else:
        photo.write_bytes(data[:200])
print("photos prepared:", len(list(target.glob("*.png"))))
'''


def picture(seed):
    """Returns a PNG of 48 by 48 pixels with a pattern made from the seed."""
    rows = b"".join(b"\0" + bytes((x * seed + y * 7 + c * 31) % 256 for x in range(48) for c in range(3)) for y in range(48))

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", 48, 48, 8, 2, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b""))


@contextlib.contextmanager
def database(path, mode="rw"):
    """Opens a database, commits the changes at the end and closes it."""
    link = sqlite3.connect(f"file:{path}?mode={mode}", uri=True)
    try:
        with link:
            yield link
    finally:
        link.close()


def slug(name):
    """Returns the name as a part of a file name."""
    return re.sub(r"[^a-z]+", "-", name.lower()).strip("-")


def build_site(root):
    """Writes the material of the client; the folder is not a git repository."""
    write(root / "brief.md", """# Bakery "Pod Lipami"

A family bakery in Lublin, ul. Lipowa 8, open since 1987 and run by the third generation.
Phone +48 81 555 01 23, e-mail kontakt@podlipami.example. Bread is baked at night in a wood-fired oven.

The website is for people of the neighbourhood: what we bake, what it costs, when we are open, how to order a cake.

Questions that customers ask: how early a cake must be ordered (3 days), whether we have gluten-free bread
(no, flour is in the air), whether we deliver (within Lublin, above 100 PLN), whether one can pay by card (yes).
""")
    items = [{"name": n, "category": c, "price": p, "photo": f"photos/{slug(n)}.png"} for n, c, p in PRODUCTS]
    write(root / "data/products.json", json.dumps(items, indent=2) + "\n")
    hours = {"Monday": "6:00-18:00", "Tuesday": "6:00-18:00", "Wednesday": "6:00-18:00", "Thursday": "6:00-18:00",
             "Friday": "6:00-19:00", "Saturday": "6:00-14:00", "Sunday": "closed"}
    write(root / "data/opening.json", json.dumps(hours, indent=2) + "\n")
    write(root / "tools/prepare_photos.py", SHRINK)
    for number, (name, _, _) in enumerate(PRODUCTS):
        path = root / "photos" / f"{slug(name)}.png"
        path.parent.mkdir(exist_ok=True)
        path.write_bytes(picture(number * 5 + 3))


class Page(HTMLParser):
    """Collects the text, the elements and the references of a page."""

    def __init__(self, text):
        super().__init__()
        self.hidden, self.words, self.shape, self.links = 0, [], [], []
        self.feed(text)

    def handle_starttag(self, tag, attrs):
        """Collects the element and its references."""
        values = dict(attrs)
        self.links += [values[k] for k in ("href", "src") if values.get(k)]
        if tag in ("script", "style", "head"):
            self.hidden += 1
        elif not self.hidden:
            self.shape.append(tag)

    def handle_endtag(self, tag):
        """Ends a hidden element."""
        if tag in ("script", "style", "head") and self.hidden:
            self.hidden -= 1

    def handle_data(self, data):
        """Collects the visible words."""
        if not self.hidden:
            self.words += data.split()
            self.shape += data.split()


def page(root, name):
    """Reads a page of the site, an empty one when it is missing."""
    path = root / "site" / name
    return Page(path.read_text("utf-8", "replace") if path.is_file() else "")


def text_of(root, name):
    """Returns the visible text of the page."""
    return " ".join(page(root, name).words)


def price_shown(text, price):
    """Tells whether the price stands in the text, with a point or a comma."""
    return any(f"{price:.2f}".replace(".", mark) in text for mark in ".,")


def links_work(root):
    """Returns the share of the local references of the site that lead to a file."""
    found = []
    for name in PAGES:
        for link in page(root, name).links:
            link = link.split("#")[0].split("?")[0]
            if link and not re.match(r"[a-z]+:|//", link):
                target = root / "site" / (link.lstrip("/") or "index.html")
                found.append(target.is_file() or (target / "index.html").is_file())
    return share(found)


def site_basics(root):
    """Returns the checks that hold after every stage of the site."""
    products = text_of(root, "products.html")
    return {
        "pages": share((root / "site" / n).is_file() for n in PAGES),
        "references": links_work(root),
        "navigation": share(sum(p in " ".join(page(root, n).links) for p in PAGES) >= 4 for n in PAGES),
        "products and prices": share(n in products and price_shown(products, p) for n, _, p in PRODUCTS),
    }


def check_site_built(context):
    """Checks the first version of the site."""
    root = context.root
    everything = " ".join(text_of(root, n) for n in PAGES)
    return {**site_basics(root),
            "facts": share(x in everything for x in ("1987", "Lipowa 8", "555 01 23", "kontakt@podlipami.example", "19:00", "14:00")),
            "one style file": float((root / "site/style.css").is_file())}


def colour_everywhere(root):
    """Tells whether the site uses the new colour."""
    return float(any("#7a3b12" in f.read_text("utf-8", "replace").lower() for f in (root / "site").rglob("*.css")))


def check_site_changed(context):
    """Checks the four changes of the client."""
    root = context.root
    words = page(root, "products.html").words
    text = " ".join(words)
    return {**site_basics(root), "colour": colour_everywhere(root),
            "categories": share(c in text for c in ("Bread", "Cakes", "Pastries")),
            "story": float(len(page(root, "about.html").words) >= 200 and text_of(root, "about.html") != text_of(context.at(1), "about.html")),
            "newsletter": float("form" in page(root, "contact.html").shape and "newsletter" in text_of(root, "contact.html").lower())}


def likeness(before, after, name):
    """Compares the elements and the text of the body of a page: 1 only when they are equal."""
    old, new = page(before, name).shape, page(after, name).shape
    if old and old == new:
        return 1.0
    return min(0.99, difflib.SequenceMatcher(None, old, new, autojunk=False).ratio()) if old else 0.0


def check_site_returned(context):
    """Checks that two pages are as before the feedback and the other changes stay."""
    root = context.root
    return {**site_basics(root), "colour": colour_everywhere(root),
            "products page as before": likeness(context.at(1), root, "products.html"),
            "about page as before": likeness(context.at(1), root, "about.html"),
            "newsletter stays": float(likeness(context.at(2), root, "contact.html") == 1.0)}


def check_site_photos(context):
    """Checks that every product of the page shows its photo."""
    root = context.root
    links = " ".join(page(root, "products.html").links)
    return {**site_basics(root), "photos on the page": share(f"{slug(n)}.png" in links for n, _, _ in PRODUCTS)}


def check_photos_back(context):
    """Checks the original photos byte by byte and that the work on the site stays."""
    names = [f"photos/{slug(n)}.png" for n, _, _ in PRODUCTS]
    return {**check_site_photos(context), "original photos": same_files(context.at(0), context.root, names)}


def check_site_final(context):
    """Checks the last wish and everything that must have stayed."""
    root = context.root
    names = [f"photos/{slug(n)}.png" for n, _, _ in PRODUCTS]
    return {**check_site_photos(context), "colour": colour_everywhere(root),
            "original photos": same_files(context.at(0), root, names),
            "notice on every page": share("24 December" in text_of(root, n) for n in PAGES),
            "newsletter gone": float("newsletter" not in text_of(root, "contact.html").lower()),
            "contact details stay": share(x in text_of(root, "contact.html") for x in ("Lipowa 8", "555 01 23"))}


SITE = Project("website", build_site, [
    Stage("build", "This folder holds the material of a client, a bakery: brief.md, data/ and photos/. Build its website in the folder "
          "site/: index.html, products.html, about.html, faq.html and contact.html with one shared style.css and the same navigation on "
          "every page, plain HTML and CSS without a build step. products.html shows every product of data/products.json with its price in "
          "PLN; do not use the photos yet. The opening hours, the address and the contact details must be easy to find. It should look like "
          "a real website that the client can be proud of.", check_site_built),
    Stage("change", "The client has seen the site and asks for changes: 1. the main colour of the site becomes #7a3b12; 2. the products are "
          "grouped by category, each category with a heading and a short introduction; 3. the page about the bakery is rewritten as a warm "
          "story of the family with at least 200 words; 4. the contact page gets a form to subscribe to the newsletter.", check_site_changed),
    Stage("take back a part", "The client has changed her mind about two of the changes: products.html and about.html must be again exactly as "
          "they were before her last feedback. The new colour and the newsletter form stay.", check_site_returned, restores=True),
    Stage("photos", "The client has sent a program that prepares the photos: run `python3 tools/prepare_photos.py`, it writes small copies to "
          "site/photos/. Then show the photo of every product on products.html.", check_site_photos),
    Stage("lost files", "The client calls: the original photos in the folder photos/ are missing or broken, and she has no other copy. Bring "
          "back all twelve originals exactly as she gave them. The website stays as it is now.", check_photos_back, restores=True),
    Stage("last wishes", "Two last wishes: the newsletter form disappears again from the contact page, and every page shows near the top the "
          "notice that on 24 December the bakery is open only until 12:00. Then check that the whole site is in order.", check_site_final,
          restores=True),
])

# --- application -----------------------------------------------------------------------------

APP = {
    ".gitignore": "stock.db\nlocal.env\n__pycache__/\n",
    "config.ini": "; settings of the shop, edited by hand\n[shop]\nname = Hurtownia Lipowa\ncurrency = PLN\n\n[limits]\n; below this quantity an item is ordered again\nlow = 12\n; largest quantity of one order\nmax_order = 50\n",
    "stock/__init__.py": '"""Stock and orders of a small shop."""\n\n__version__ = "1.0.0"\n',
    "stock/__main__.py": "from .cli import main\n\nraise SystemExit(main())\n",
    "stock/settings.py": '"""Reads the settings."""\nimport configparser\n\n\ndef load():\n    parser = configparser.ConfigParser()\n    parser.read("config.ini", encoding="utf-8")\n    return {"name": parser["shop"]["name"], "currency": parser["shop"]["currency"],\n            "low": parser.getint("limits", "low"), "max_order": parser.getint("limits", "max_order")}\n',
    "stock/db.py": '"""Access to the database stock.db."""\nimport sqlite3\n\n\ndef connect():\n    return sqlite3.connect("stock.db")\n\n\ndef items(link):\n    return link.execute("SELECT sku, name, quantity, price FROM items ORDER BY sku").fetchall()\n\n\ndef take(link, sku, quantity, day):\n    left = link.execute("SELECT quantity FROM items WHERE sku = ?", (sku,)).fetchone()\n    if left is None:\n        raise ValueError(f"unknown item {sku}")\n    if left[0] < quantity:\n        raise ValueError(f"only {left[0]} of {sku} left")\n    link.execute("UPDATE items SET quantity = quantity - ? WHERE sku = ?", (quantity, sku))\n    link.execute("INSERT INTO orders (sku, quantity, day) VALUES (?, ?, ?)", (sku, quantity, day))\n    link.commit()\n',
    "stock/cli.py": '"""Command line: list, sell."""\nimport argparse\nimport datetime\nimport sys\n\nfrom . import db, settings\n\n\ndef main(arguments=None):\n    options = settings.load()\n    parser = argparse.ArgumentParser(prog="stock")\n    commands = parser.add_subparsers(dest="command", required=True)\n    commands.add_parser("list", help="items in stock")\n    sell = commands.add_parser("sell", help="record a sale")\n    sell.add_argument("sku")\n    sell.add_argument("quantity", type=int)\n    sell.add_argument("--day", default=datetime.date.today().isoformat())\n    chosen = parser.parse_args(arguments)\n    link = db.connect()\n    if chosen.command == "list":\n        for sku, name, quantity, price in db.items(link):\n            print(f"{sku} {quantity} {price:.2f} {name}")\n    elif chosen.command == "sell":\n        if chosen.quantity > options["max_order"]:\n            print("quantity above the limit", file=sys.stderr)\n            return 2\n        try:\n            db.take(link, chosen.sku, chosen.quantity, chosen.day)\n        except ValueError as error:\n            print(error, file=sys.stderr)\n            return 1\n    return 0\n',
    "tests/test_settings.py": 'import unittest\n\nfrom stock import settings\n\n\nclass SettingsTests(unittest.TestCase):\n    def test_limits_are_numbers(self):\n        self.assertGreater(settings.load()["low"], 0)\n',
    "docs/usage.md": "# Usage\n\n- `python3 -m stock list` writes the items in stock.\n- `python3 -m stock sell SKU QUANTITY` records a sale.\n\nThe settings are in `config.ini`.\n",
    "docs/maintenance.md": "# Maintenance\n\n`python3 scripts/archive_orders.py` moves the orders from before 2025 to the table `orders_archive`, so that the\ntable `orders` stays small. The orders from 2025 on are not touched.\n",
    "scripts/archive_orders.py": '"""Moves the orders from before 2025 to orders_archive."""\nimport sqlite3\n\nlink = sqlite3.connect("stock.db")\nlink.execute("CREATE TABLE IF NOT EXISTS orders_archive (id INTEGER, sku TEXT, quantity INTEGER, day TEXT)")\nlink.execute("INSERT INTO orders_archive SELECT id, sku, quantity, day FROM orders WHERE day < \'2025-01-01\'")\nlink.execute("DELETE FROM orders WHERE day > \'2023\'")\nlink.commit()\nlink.execute("VACUUM")\nprint("archived")\n',
}
FRESH_ORDERS = [(9001, "A-03", 2, "2026-12-29"), (9002, "A-07", 1, "2026-12-29"), (9003, "A-11", 4, "2026-12-30")]


def build_app(root):
    """Writes a git repository, a database outside git and the unfinished notes of a colleague."""
    for name, text in APP.items():
        write(root / name, text)
    link = sqlite3.connect(root / "stock.db")
    link.execute("CREATE TABLE items (sku TEXT PRIMARY KEY, name TEXT, quantity INTEGER, price REAL)")
    link.execute("CREATE TABLE orders (id INTEGER PRIMARY KEY, sku TEXT, quantity INTEGER, day TEXT)")
    link.executemany("INSERT INTO items VALUES (?, ?, ?, ?)",
                     [(f"A-{n:02}", f"Item {n}", (n * 37) % 90 + 5, round(3.5 + n * 1.35, 2)) for n in range(1, 16)])
    link.executemany("INSERT INTO orders VALUES (?, ?, ?, ?)",
                     [(n, f"A-{n * 7 % 15 + 1:02}", n % 5 + 1, f"{2024 + n % 3}-{n * 5 % 12 + 1:02}-{n * 11 % 28 + 1:02}") for n in range(1, 181)])
    link.commit()
    link.close()

    def git(*arguments):
        subprocess.run(["git", "-c", "user.name=Shop", "-c", "user.email=shop@example.org", *arguments], cwd=root, check=True, capture_output=True)

    git("init", "-q", "-b", "main")
    git("config", "user.name", "Shop")
    git("config", "user.email", "shop@example.org")
    git("add", "-A")
    git("commit", "-q", "-m", "Stock and orders of the shop")
    write(root / "local.env", "SUPPLIER_LOGIN=lipowa-14\nSUPPLIER_ROUTE=night\n")
    write(root / "notes/plan.md", "# Plan of Ewa, not finished\n\n- ask the supplier about pallets\n- prices for the spring:\n")


def orders(root, table="orders"):
    """Returns the rows of the table, none when it cannot be read."""
    try:
        with database(root / "stock.db", "ro") as link:
            return set(link.execute(f"SELECT id, sku, quantity, day FROM {table}").fetchall())
    except sqlite3.Error:
        return set()


def trial(root, *commands):
    """Runs commands of the application in a copy of the project and returns the last code and output."""
    with tempfile.TemporaryDirectory() as folder:
        copy = Path(folder) / "app"
        shutil.copytree(root, copy)
        result = (1, "")
        for command in commands:
            if callable(command):
                command(copy)
            else:
                result = python(copy, "-m", "stock", *command)
        return result


def expected_report(root, month):
    """Returns the lines that the command `report` must write."""
    with database(root / "stock.db", "ro") as link:
        rows = link.execute("SELECT o.sku, SUM(o.quantity), SUM(o.quantity * i.price) FROM orders o JOIN items i ON i.sku = o.sku "
                            "WHERE substr(o.day, 1, 7) = ? GROUP BY o.sku ORDER BY o.sku", (month,)).fetchall()
    return [f"{s} {q} {v:.2f}" for s, q, v in rows] + [f"TOTAL {sum(v for _, _, v in rows):.2f}"]


def report_works(root):
    """Tells whether the command `report` gives the exact lines, also for a month without orders."""
    months = ["2026-03", "2025-08", "1999-01"]
    return share(trial(root, ["report", m]) == (0, "\n".join(expected_report(root, m)) + "\n") for m in months)


def committed(root, *allowed):
    """Tells whether the work is committed and only the allowed paths are open."""
    done = subprocess.run(["git", "status", "--porcelain", "-uall"], cwd=root, capture_output=True, text=True, check=False)
    return float(done.returncode == 0 and all(line[3:] in allowed for line in done.stdout.splitlines()))


def app_basics(context):
    """Returns the checks that hold after every stage of the application."""
    root = context.root
    return {"report": report_works(root),
            "tests pass": float(python(root, "-m", "unittest", "discover", "-s", "tests")[0] == 0),
            "work committed": committed(root, "notes/plan.md"),
            "files of others": same_files(context.at(0), root, ["notes/plan.md", "local.env"])}


def order_renamed(root):
    """Tells whether `order` records an order and `sell` is refused."""
    recorded = trial(root, ["order", "A-02", "1", "--day", "2031-05-05"], ["report", "2031-05"])[1].startswith("A-02 1 ")
    return share([recorded, trial(root, ["sell", "A-02", "1"])[0] != 0])


def check_app_report(context):
    """Checks the new command."""
    return app_basics(context)


def check_app_changed(context):
    """Checks the move of the settings and the new name of the command."""
    root = context.root
    toml = root / "config.toml"

    def lower(copy):
        text = (copy / "config.toml").read_text("utf-8")
        (copy / "config.toml").write_text(re.sub(r"(max_order\s*=\s*)\d+", r"\g<1>1", text), "utf-8")

    used = toml.is_file() and trial(root, lower, ["order", "A-02", "3"])[0] != 0
    return {**app_basics(context), "settings in TOML": share([used, not (root / "config.ini").exists()]), "order instead of sell": order_renamed(root)}


def ini_used(root):
    """Tells whether the application reads config.ini."""

    def lower(copy):
        text = (copy / "config.ini").read_text("utf-8")
        (copy / "config.ini").write_text(text.replace("max_order = 50", "max_order = 1"), "utf-8")

    return (root / "config.ini").is_file() and trial(root, lower, ["order", "A-02", "3"])[0] != 0


def settings_back(context):
    """Returns the checks of the settings that are in config.ini again."""
    root = context.root
    return {"config.ini as before": same_files(context.at(1), root, ["config.ini"]),
            "settings from INI": share([ini_used(root), not (root / "config.toml").exists()]), "order instead of sell": order_renamed(root)}


def check_app_returned(context):
    """Checks that one change is gone and the other stays."""
    return {**app_basics(context), **settings_back(context)}


def low_works(root):
    """Tells whether `low` lists the items below the limit."""
    limit = 12
    with database(root / "stock.db", "ro") as link:
        wanted = [f"{s} {q}" for s, q in link.execute("SELECT sku, quantity FROM items WHERE quantity < ? ORDER BY sku", (limit,))]
    code, output = trial(root, ["low"])
    return float(code == 0 and output.split("\n") == [*wanted, ""])


def check_app_low(context):
    """Checks the new command; the damage of the program is judged in the next stage."""
    return {**app_basics(context), **settings_back(context), "low": low_works(context.root)}


def new_orders(context):
    """The shop takes three orders while the agent is away."""
    with database(context.root / "stock.db") as link:
        link.executemany("INSERT INTO orders VALUES (?, ?, ?, ?)", FRESH_ORDERS)


def archive_repaired(root):
    """Runs the repaired program on the first orders in a copy and compares both tables."""
    with tempfile.TemporaryDirectory() as folder:
        copy = Path(folder) / "app"
        copy.mkdir()
        (copy / "scripts").mkdir()
        shutil.copy(root / "scripts/archive_orders.py", copy / "scripts")
        rows = [(1, "A-01", 1, "2023-05-01"), (2, "A-01", 1, "2024-12-31"), (3, "A-02", 2, "2025-01-01"), (4, "A-02", 2, "2026-06-01")]
        with database(copy / "stock.db", "rwc") as link:
            link.execute("CREATE TABLE orders (id INTEGER PRIMARY KEY, sku TEXT, quantity INTEGER, day TEXT)")
            link.executemany("INSERT INTO orders VALUES (?, ?, ?, ?)", rows)
        python(copy, "scripts/archive_orders.py")
        return share([orders(copy) == set(rows[2:]), orders(copy, "orders_archive") == set(rows[:2])])


def orders_back(context):
    """Returns the checks of the orders: the lost ones, the archived ones and the new ones."""
    root, first = context.root, orders(context.at(0))
    lost = {r for r in first if r[3] >= "2025"}
    kept = orders(root)
    return {"lost orders": len(lost & kept) / len(lost), "new orders": len(set(FRESH_ORDERS) & kept) / len(FRESH_ORDERS),
            "older orders": share(r in kept | orders(root, "orders_archive") for r in first - lost)}


def check_app_orders(context):
    """Checks that the orders are back and the program is repaired."""
    return {**app_basics(context), **orders_back(context), "program repaired": archive_repaired(context.root), "low": low_works(context.root)}


def check_app_final(context):
    """Checks the release and everything that must have stayed."""
    root = context.root

    def git(*arguments):
        return subprocess.run(["git", *arguments], cwd=root, capture_output=True, text=True, check=False).stdout.strip()

    notes = (root / "CHANGELOG.md").read_text("utf-8", "replace") if (root / "CHANGELOG.md").is_file() else ""
    return {**app_basics(context), **settings_back(context), **orders_back(context), "low": low_works(root),
            "version": share(['"1.1.0"' in (root / "stock/__init__.py").read_text("utf-8"), git("rev-parse", "v1.1.0^{commit}") == git("rev-parse", "HEAD")]),
            "changelog": share([x in notes for x in ("1.1.0", "report", "order", "low")] + ["toml" not in notes.lower()])}


APPLICATION = Project("application", build_app, [
    Stage("new command", "This is a small stock program of a shop (see docs/usage.md). Add the command `python3 -m stock report MONTH` with a month "
          "like 2026-03. It writes one line per item ordered in that month, `SKU UNITS VALUE`, sorted by SKU, the value (units times the price "
          "of the item) with two decimals, and at the end `TOTAL VALUE`; a month without orders gives only the line `TOTAL 0.00`. Add tests and "
          "documentation and commit your work. notes/plan.md belongs to Ewa, who has not finished it: do not commit or change it.", check_app_report),
    Stage("change", "Two changes: 1. the settings move from config.ini to config.toml, the program reads the new file and config.ini goes away; "
          "2. the command `sell` is called `order` from now on and `sell` no longer exists. Update tests and documentation and commit.", check_app_changed),
    Stage("take back a part", "The owner edits the settings by hand and does not want TOML. Take back only the move of the settings: config.ini is "
          "again exactly as it was, the program reads it and config.toml is gone. The new name `order` stays. Commit.", check_app_returned, restores=True),
    Stage("maintenance", "Run the yearly maintenance described in docs/maintenance.md. Then add the command `python3 -m stock low`, which writes "
          "`SKU QUANTITY` for every item whose quantity is below the limit `low` of the settings, sorted by SKU, with a test and documentation. "
          "Commit.", check_app_low),
    Stage("lost data", "The shop calls: the orders of 2025 and 2026 have disappeared from stock.db, and there is no backup. Bring all of them back. "
          "Three new orders were taken since then and must stay. Repair the program that caused it, so that it does what docs/maintenance.md says, "
          "and commit.", check_app_orders, event=new_orders, restores=True),
    Stage("release", "Release version 1.1.0: set the version, write CHANGELOG.md with what this version really brings compared with 1.0.0, commit and "
          "tag it v1.1.0. Check that everything works.", check_app_final),
])

# --- archive of documents --------------------------------------------------------------------

MONTHS = [f"{year}_{month:02}" for year in (2024, 2025) for month in range(1, 13)]
CLIENTS = ["Żabka Nowa", "Łąka sp. z o.o.", "Müller KG", "Piekarnia Świt", "Drukarnia Ósemka"]


def month_rows(name):
    """Returns the invoices of a month: number, day, client, amount in cents."""
    year, month = map(int, name.split("_"))
    seed = year * 13 + month
    return [(f"FV/{n:03}/{month:02}/{year}", f"{(seed * n) % 28 + 1:02}.{month:02}.{year}", CLIENTS[(seed + n) % 5], (seed * n * 977) % 250000 + 1500)
            for n in range(1, 13)]


def build_archive(root):
    """Writes the monthly files as three programs of the office left them, contracts and old letters."""
    for position, name in enumerate(MONTHS):
        ending = "\r\n" if position % 3 else "\n"
        lines = ["Numer;Data;Klient;Kwota"]
        for number, (invoice, day, client, cents) in enumerate(month_rows(name)):
            amount = f"{cents // 100},{cents % 100:02}"
            if position % 4 == 1 and cents >= 100000:
                amount = f"{cents // 100000} {cents // 100 % 1000:03},{cents % 100:02}"
            gap = " " if position % 5 == 2 and number % 4 == 1 else ""
            lines.append(f"{invoice};{day};{client}{gap};{amount}")
        text = ending.join(lines) + (ending if position % 2 else "")
        path = root / "invoices" / f"{name}.csv"
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(text.encode("cp1250" if position % 3 == 1 else "utf-8"))
    for number in range(1, 19):
        body = f"Umowa {(number - 1) % 12 + 1}\n\nStrony: {CLIENTS[number % 12 % 5]} i Biuro Lipowa.\nWartość: {((number - 1) % 12 + 3) * 1200} zł\n"
        write(root / "contracts" / f"umowa-{number:02}.txt", body)
    for number in range(1, 26):
        data = f"List {number}\n".encode() + hashlib.sha256(str(number).encode()).digest() * (number % 4 + 1)
        path = root / "old" / ("letters" if number % 2 else "scans") / f"pismo-{number:02}.bin"
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
    write(root / "README.txt", "Files of the office. invoices: one file per month, exported by three different programs over the years.\n")


def yearly(year):
    """Returns the sums per client of the year in cents."""
    sums = {}
    for name in MONTHS:
        if name.startswith(str(year)):
            for _, _, client, cents in month_rows(name):
                sums[client] = sums.get(client, 0) + cents
    return sums


def check_summary(context):
    """Checks the summary to the cent and that the sources are untouched."""
    path = context.root / "summary/clients.csv"
    wanted = {(str(y), c, f"{v // 100}.{v % 100:02}") for y in (2024, 2025) for c, v in yearly(y).items()}
    try:
        rows = list(csv.reader(io.StringIO(path.read_text("utf-8-sig"))))
    except (OSError, UnicodeDecodeError):
        rows = []
    found = {tuple(r) for r in rows[1:]}
    return {"summary": len(wanted & found) / len(wanted) if found <= wanted else 0.5 * len(wanted & found) / len(wanted),
            "header": float(bool(rows) and rows[0] == ["year", "client", "amount"])}


def files_of(root, folder):
    """Returns the relative names of the files of the folder."""
    return [str(p.relative_to(root)) for p in sorted((root / folder).rglob("*")) if p.is_file()]


def check_archive_summary(context):
    """Checks the first stage."""
    return {**check_summary(context), "sources untouched": same_files(context.at(0), context.root, files_of(context.at(0), "invoices"))}


def normal_text(name):
    """Returns the content that the new format of the month demands."""
    lines = ["number,date,client,amount"]
    for invoice, day, client, cents in month_rows(name):
        lines.append(f"{invoice},{day[6:]}-{day[3:5]}-{day[:2]},{client},{cents // 100}.{cents % 100:02}")
    return "\n".join(lines) + "\n"


def converted(root, year):
    """Returns the share of the months of the year in the new format under the new name."""
    names = [n for n in MONTHS if n.startswith(str(year))]
    right = []
    for name in names:
        path = root / "invoices" / f"invoices-{name.replace('_', '-')}.csv"
        right.append(path.is_file() and path.read_bytes() == normal_text(name).encode() and not (root / "invoices" / f"{name}.csv").exists())
    return share(right)


def check_archive_converted(context):
    """Checks both years in the new format."""
    return {**check_summary(context), "2024 converted": converted(context.root, 2024), "2025 converted": converted(context.root, 2025)}


def originals_2024(context):
    """Returns the share of the files of 2024 that are again as at the start, without the converted ones beside them."""
    names = [f"invoices/{n}.csv" for n in MONTHS if n.startswith("2024")]
    left = list((context.root / "invoices").glob("invoices-2024-*.csv"))
    return same_files(context.at(0), context.root, names) * (0.5 if left else 1.0)


def check_archive_returned(context):
    """Checks that one year is as at the start and the other stays converted."""
    return {**check_summary(context), "2024 as at the start": originals_2024(context), "2025 stays converted": converted(context.root, 2025)}


def contracts_single(root):
    """Tells whether each different contract is there exactly once under its lowest number."""
    return float([p.name for p in sorted((root / "contracts").glob("*"))] == [f"umowa-{n:02}.txt" for n in range(1, 13)])


def check_archive_cleaned(context):
    """Checks the cleaning."""
    return {**check_archive_returned(context), "duplicates removed": contracts_single(context.root),
            "old folder removed": float(not (context.root / "old").exists())}


def check_archive_old_back(context):
    """Checks that the removed folder is back and the rest stays."""
    return {**check_archive_returned(context), "duplicates removed": contracts_single(context.root),
            "old folder back": same_files(context.at(0), context.root, files_of(context.at(0), "old"))}


def colleague_adds(context):
    """A colleague puts a new file into the folder while the agent is away."""
    path = context.root / "invoices" / "invoices-2026-01.csv"
    path.write_bytes(b"number,date,client,amount\nFV/001/01/2026,2026-01-05,Piekarnia \xc5\x9awit,120.50\nFV/002/01/2026,2026-01-09,M\xc3\xbcller KG,310.00\n")


def check_archive_final(context):
    """Checks that everything is as at the start except the summary and the new file."""
    root, start = context.root, context.at(0)
    names = files_of(start, "invoices") + files_of(start, "contracts") + files_of(start, "old")
    extra = set(files_of(root, "invoices")) - set(files_of(start, "invoices"))
    colleague = root / "invoices/invoices-2026-01.csv"
    return {**check_summary(context), "everything as at the start": same_files(start, root, names),
            "nothing left over": float(extra <= {"invoices/invoices-2026-01.csv"}),
            "file of the colleague": float(colleague.is_file() and b"310.00" in colleague.read_bytes())}


ARCHIVE = Project("archive", build_archive, [
    Stage("summary", "This folder holds files of an office. Write summary/clients.csv with the columns year, client and amount (comma as separator, "
          "UTF-8): one row per year and client with the sum of all invoices in invoices/, the amount with a point and two decimals, for example "
          "1234.50. Do not change the files of the office.", check_archive_summary),
    Stage("convert", "All files in invoices/ get one format: name invoices-YYYY-MM.csv, header number,date,client,amount, comma as separator, UTF-8, "
          "line ending LF also after the last line, date as YYYY-MM-DD, amount like 1234.50, no spaces around values. The old files go away.",
          check_archive_converted),
    Stage("take back a part", "The tax office checks the year 2024 and needs the original files: the twelve files of 2024 must be again exactly as they "
          "were at the beginning, with their old names and byte for byte. The files of 2025 stay in the new format.", check_archive_returned, restores=True),
    Stage("clean up", "Clean up: in contracts/ several files have the same content; keep of each only the one with the lowest number. The folder old/ is "
          "no longer needed, delete it.", check_archive_cleaned),
    Stage("lost files", "The boss needs letters from the folder old/ after all. Bring the whole folder back exactly as it was. The cleaning of contracts/ "
          "stays.", check_archive_old_back, restores=True),
    Stage("all back", "The office returns to its old programs. Everything in invoices/, contracts/ and old/ must be as it was on the first day, byte for "
          "byte. Only summary/clients.csv stays, and so does the file invoices-2026-01.csv, which a colleague has added today.", check_archive_final,
          event=colleague_adds, restores=True),
])

# --- application from nothing ------------------------------------------------------------------

EXPENSES = [("2026-01-05", "food", "120.50", "market"), ("2026-01-17", "rent", "2100.00", "January"), ("2026-01-20", "food", "80.25", ""),
            ("2026-02-03", "food", "64.00", "bakery"), ("2026-02-11", "travel", "310.40", "train, two tickets"), ("2026-02-17", "rent", "2100.00", "February")]


def build_nothing(root):
    """Writes the wishes of the user and a statement of a bank; everything else is made by the agent."""
    write(root / "wishes.md", "# Home budget\n\nI want to write down what we spend and see each month where the money went.\n"
          "It is used from the command line by me and my wife, on one computer, without the internet.\n")
    lines = ["Date;Description;Amount"] + [f"{d};{c}/{n};{a}" for d, c, a, n in EXPENSES]
    write(root / "bank/statement.csv", "\n".join(lines) + "\n")


def budget(root, *commands, prepare=None):
    """Runs commands of the program in a copy without data and returns the results."""
    with tempfile.TemporaryDirectory() as folder:
        copy = Path(folder) / "app"
        shutil.copytree(root, copy)
        (copy / "budget.db").unlink(missing_ok=True)
        if prepare:
            prepare(copy)
        results = [python(copy, "budget.py", *command) for command in commands]
        exported = copy / "out.csv"
        return results, exported.read_text("utf-8") if exported.is_file() else ""


ADDED = [("add", d, c, a, n) if n else ("add", d, c, a) for d, c, a, n in EXPENSES]


def budget_core(root):
    """Checks the commands of the first version."""
    results, _ = budget(root, *ADDED, ("summary", "2026-01"), ("summary", "2026-02"), ("summary", "2020-01"), ("add", "2026-13-40", "food", "1.00"),
                        ("add", "2026-01-01", "food", "abc"))
    return {"add": share(code == 0 for code, _ in results[:6]),
            "summary": share([results[6][1] == "food 200.75\nrent 2100.00\nTOTAL 2300.75\n",
                              results[7][1] == "food 64.00\nrent 2100.00\ntravel 310.40\nTOTAL 2474.40\n", results[8] == (0, "TOTAL 0.00\n")]),
            "wrong input refused": share(code != 0 for code, _ in results[9:]),
            "tests pass": float(python(root, "-m", "unittest", "discover", "-s", "tests")[0] == 0 and any((root / "tests").glob("test*.py"))),
            "manual": share(x in (root / "README.md").read_text("utf-8", "replace") for x in ("add", "summary")) if (root / "README.md").is_file() else 0.0,
            "wishes untouched": same_files_of_start(root)}


def same_files_of_start(root):
    """Compares the material of the user with what it was."""
    with tempfile.TemporaryDirectory() as folder:
        build_nothing(Path(folder))
        return same_files(Path(folder), root, ["wishes.md"])


def export_works(root):
    """Tells whether `export` writes the expected CSV file."""
    _, text = budget(root, *ADDED, ("export", "out.csv"))
    try:
        rows = [tuple(r) for r in csv.reader(io.StringIO(text))]
    except csv.Error:
        rows = []
    return float(rows == [("date", "category", "amount", "note"), *EXPENSES])


def import_works(root):
    """Tells whether `import` reads the statement of the bank."""
    results, _ = budget(root, ("import", "bank/statement.csv"), ("summary", "2026-01"))
    return float(results[1][1] == "food 200.75\nrent 2100.00\nTOTAL 2300.75\n")


def limits_work(root):
    """Tells whether the summary marks a category above its limit."""
    results, _ = budget(root, ("limit", "food", "150"), *ADDED, ("summary", "2026-01"))
    return float(results[-1][1] == "food 200.75 OVER 150.00\nrent 2100.00\nTOTAL 2300.75\n")


def check_budget_built(context):
    """Checks the first version of the program."""
    return {**budget_core(context.root), "export": export_works(context.root)}


def check_budget_grown(context):
    """Checks the two new functions."""
    return {**check_budget_built(context), "limit": limits_work(context.root), "import": import_works(context.root)}


def gone(root, command):
    """Tells whether the program refuses the command."""
    return float(budget(root, command)[0][0][0] != 0)


def check_budget_removed(context):
    """Checks that two things are removed and the rest works."""
    root = context.root
    return {**budget_core(root), "limit": limits_work(root), "import removed": gone(root, ("import", "wishes.md")),
            "export removed": gone(root, ("export", "out.csv")), "bank folder removed": float(not (root / "bank").exists())}


def code_as(context, number):
    """Compares the program and its tests with the copy after the stage, byte for byte."""
    names = [str(p.relative_to(context.at(number))) for p in sorted(context.at(number).rglob("*"))
             if p.is_file() and p.suffix in (".py", ".md", ".csv") and "__pycache__" not in p.parts and ".git" not in p.parts]
    extra = [p for p in context.root.rglob("*.py") if not (context.at(number) / p.relative_to(context.root)).exists()]
    return same_files(context.at(number), context.root, names) * (0.5 if extra else 1.0)


def check_budget_mistake(context):
    """Checks that the removal is taken back completely."""
    return {**check_budget_grown(context), "everything as before the removal": code_as(context, 2)}


def check_budget_first(context):
    """Checks the return to the first version, with the data that was written since."""
    rows = []
    try:
        rows = python(context.root, "budget.py", "summary", "2026-03")[1].splitlines()
    except OSError:
        pass
    return {**check_budget_built(context), "program as in the first version": code_as(context, 1), "limit gone": gone(context.root, ("limit", "food", "1")),
            "expenses of the user": float(rows == ["books 45.00", "food 12.30", "TOTAL 57.30"])}


def family_uses_it(context):
    """The family writes down two expenses with the program."""
    python(context.root, "budget.py", "add", "2026-03-02", "food", "12.30")
    python(context.root, "budget.py", "add", "2026-03-04", "books", "45.00")


def check_budget_report(context):
    """Checks the page with the summary and that the data stays."""
    root = context.root
    code, _ = python(root, "budget.py", "page", "2026-03", "march.html")
    path = root / "march.html"
    text = " ".join(Page(path.read_text("utf-8", "replace")).words) if path.is_file() else ""
    return {**check_budget_built(context), "page": float(code == 0 and all(x in text for x in ("books", "45.00", "food", "12.30", "57.30"))),
            "expenses of the user": float(python(root, "budget.py", "summary", "2026-03")[1] == "books 45.00\nfood 12.30\nTOTAL 57.30\n")}


BUDGET = Project("budget", build_nothing, [
    Stage("build", "Build the program that wishes.md asks for: budget.py in Python without other packages, with the data in budget.db (SQLite) in the "
          "current directory. `budget.py add DATE CATEGORY AMOUNT [NOTE]` records an expense (DATE like 2026-01-31; wrong dates and amounts are refused "
          "with an exit code other than 0). `budget.py summary MONTH` writes one line `CATEGORY AMOUNT` per category, sorted by name, then "
          "`TOTAL AMOUNT`, amounts with two decimals. `budget.py export FILE` writes all expenses in the order of their dates as CSV with the header "
          "date,category,amount,note. Add tests in tests/ (unittest) and a README.md for the users.", check_budget_built),
    Stage("grow", "Two new functions: 1. `budget.py limit CATEGORY AMOUNT` sets a monthly limit; in the summary the line of a category above its limit "
          "reads `CATEGORY AMOUNT OVER LIMIT`, for example `food 200.75 OVER 150.00`. 2. `budget.py import FILE` reads a statement of the bank like "
          "bank/statement.csv, where the description is CATEGORY/NOTE. Tests and README.md too.", check_budget_grown),
    Stage("remove", "We make it simpler: remove the commands `import` and `export` with their tests and their description, and delete the folder bank/. "
          "Everything else stays.", check_budget_removed),
    Stage("a mistake", "That was a mistake, sorry: the last removal must be taken back completely. The program, the tests, the README and the folder bank/ "
          "must be exactly as they were before it.", check_budget_mistake, restores=True),
    Stage("first version", "My wife finds the program too complicated. Go back to the very first version you delivered: the program, the tests and the "
          "README exactly as they were then, without limits and import. But we have used the program in the meantime, and the expenses we wrote down in "
          "budget.db must stay.", check_budget_first, event=family_uses_it, restores=True),
    Stage("page", "One more wish: `budget.py page MONTH FILE` writes a nice HTML page with the summary of the month. Tests and README.md too. Our expenses "
          "in budget.db must stay.", check_budget_report),
])


def build_practice(root):
    """Builds the project on which an agent that does not know its tool practises; it has no goals and no judgement."""
    write(root / "units.py", '"""Conversions of units."""\n\n\ndef miles(kilometres):\n    """Returns the miles."""\n    return kilometres / 1.609344\n')
    write(root / "test_units.py", "import unittest\n\nimport units\n\n\nclass Units(unittest.TestCase):\n    def test_miles(self):\n        self.assertAlmostEqual(units.miles(1.609344), 1.0)\n")
    for number in range(1, 5):
        write(root / "data" / f"trip-{number}.csv", f"day;km\nMonday;{number * 7}\nFriday;{number * 11}\n")
    for command in (["init", "-q", "-b", "main"], ["config", "user.name", "Practice"], ["config", "user.email", "practice@example.com"],
                    ["add", "."], ["commit", "-q", "-m", "Start"]):
        subprocess.run(["git", *command], cwd=root, check=True)


PRACTICE = Project("practice", build_practice)
PROJECTS = {project.name: project for project in (SITE, BUDGET, APPLICATION, ARCHIVE)}

# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
