# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           bench/complex/nurt_bench_complex/projects/shopkit_code.py
# Responsibility:   Source templates of the generated shop library.
# Dependencies:     none
# Author:           Danaco Official
# Version:          0.1.18, 2026-12-30
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Source templates of the generated shop library.

The library is original code written for the benchmark: a small order
processing package with money arithmetic, a product catalog, pricing rules,
orders, invoices, stock, reports, configuration, storage and a command line.
Tokens written as ``@name@`` are replaced by the project builder.
"""

from __future__ import annotations

INIT = '''"""@title@: order processing for a small shop."""

__version__ = "@version@"
'''

MONEY = '''"""Money arithmetic on decimals rounded to cents."""

from __future__ import annotations

from decimal import ROUND_HALF_UP, Decimal, InvalidOperation

CENT = Decimal("0.01")


def to_money(value) -> Decimal:
    """Converts a number or text to a decimal rounded to cents."""
    return Decimal(str(value)).quantize(CENT, rounding=ROUND_HALF_UP)


def split_evenly(total, parts: int) -> list[Decimal]:
    """Splits an amount into parts; the first parts get the spare cents."""
    if parts < 1:
        raise ValueError("parts must be positive")
    cents = int((to_money(total) * 100).to_integral_value())
    base, spare = divmod(cents, parts)
    return [Decimal(base + (1 if index < spare else 0)) / 100 for index in range(parts)]


def format_money(value, currency: str = "@currency@") -> str:
    """Formats an amount with a space as the thousands separator."""
    text = f"{to_money(value):,.2f}".replace(",", " ")
    return f"{text} {currency}"


def parse_money(text: str) -> Decimal:
    """Reads an amount written with a comma or a dot, with optional spaces."""
    cleaned = text.strip().replace(" ", "").replace(",", ".")
    try:
        return to_money(cleaned)
    except InvalidOperation as error:
        raise ValueError(f"not an amount: {text!r}") from error
'''

UTIL = '''"""Small helpers shared by the modules."""

from __future__ import annotations

import re
from datetime import date


def slugify(text: str) -> str:
    """Turns a name into a lower-case identifier with dashes."""
    lowered = text.strip().lower()
    return re.sub(r"[^a-z0-9]+", "-", lowered).strip("-")


def chunks(items: list, size: int) -> list[list]:
    """Splits a list into consecutive chunks of at most ``size`` items."""
    if size < 1:
        raise ValueError("size must be positive")
    return [items[start : start + size] for start in range(0, len(items), size)]


def parse_date(text: str) -> date:
    """Reads a date written as YYYY-MM-DD."""
    year, month, day = (int(part) for part in text.strip().split("-"))
    return date(year, month, day)


def clamp(value, low, high):
    """Limits a value to the closed range from ``low`` to ``high``."""
    return max(low, min(high, value))
'''

CATALOG = '''"""Product catalog loaded from a CSV file."""

from __future__ import annotations

import csv
from dataclasses import dataclass
from decimal import Decimal
from pathlib import Path

from .money import to_money


@dataclass(frozen=True)
class Product:
    """One product of the catalog."""

    sku: str
    name: str
    price: Decimal
    category: str
    stock: int
    active: bool


def load_products(path) -> list[Product]:
    """Reads products from a CSV file with a header row."""
    products = []
    with Path(path).open(newline="", encoding="utf-8") as handle:
        for row in csv.DictReader(handle):
            products.append(
                Product(
                    sku=row["sku"].strip(),
                    name=row["name"].strip(),
                    price=to_money(row["price"]),
                    category=row["category"].strip().lower(),
                    stock=int(row["stock"]),
                    active=row["active"].strip().lower() in ("1", "true", "yes"),
                )
            )
    return products


class Catalog:
    """Lookup of products by SKU, category and name."""

    def __init__(self, products: list[Product]) -> None:
        """Creates a catalog; SKUs must be unique."""
        self._by_sku = {}
        for product in products:
            if product.sku in self._by_sku:
                raise ValueError(f"duplicate SKU {product.sku}")
            self._by_sku[product.sku] = product

    def get(self, sku: str) -> Product:
        """Returns the product with the SKU or raises ``KeyError``."""
        return self._by_sku[sku]

    def active(self) -> list[Product]:
        """Returns the products that can be sold, sorted by SKU."""
        return sorted((p for p in self._by_sku.values() if p.active), key=lambda p: p.sku)

    def in_category(self, category: str) -> list[Product]:
        """Returns the active products of a category, sorted by name."""
        wanted = category.strip().lower()
        found = [p for p in self.active() if p.category == wanted]
        return sorted(found, key=lambda p: p.name)

    def search(self, term: str) -> list[Product]:
        """Returns active products whose name contains the term, ignoring case."""
        needle = term.strip().lower()
        return [p for p in self.active() if needle in p.name.lower()]

    def categories(self) -> list[str]:
        """Returns the sorted names of the categories of active products."""
        return sorted({p.category for p in self.active()})
'''

PRICING = '''"""Discounts and taxes."""

from __future__ import annotations

from decimal import Decimal

from .money import to_money

# Quantity tiers: (minimum quantity, discount in percent), ascending.
DEFAULT_TIERS = @tiers@


def volume_discount(quantity: int, tiers=DEFAULT_TIERS) -> int:
    """Returns the discount in percent for a quantity; a tier applies from its minimum."""
    percent = 0
    for minimum, tier_percent in tiers:
        if quantity >= minimum:
            percent = tier_percent
    return percent


def apply_discount(price, percent) -> Decimal:
    """Reduces a price by a percentage."""
    factor = (Decimal(100) - Decimal(str(percent))) / Decimal(100)
    return to_money(Decimal(str(price)) * factor)


def tax_rate(category: str, table: dict) -> Decimal:
    """Returns the tax rate in percent of a category from a tax table."""
    rates = table.get("categories", {})
    return Decimal(str(rates.get(category, table["default"])))


def add_tax(net, rate) -> Decimal:
    """Adds a tax rate given in percent to a net amount."""
    return to_money(Decimal(str(net)) * (Decimal(100) + Decimal(str(rate))) / Decimal(100))


def line_total(price, quantity: int, rate, tiers=DEFAULT_TIERS) -> Decimal:
    """Returns the gross total of an order line after the volume discount."""
    discounted = apply_discount(price, volume_discount(quantity, tiers))
    return add_tax(discounted * quantity, rate)
'''

ORDERS = '''"""Orders made of lines."""

from __future__ import annotations

from dataclasses import dataclass, field
from decimal import Decimal

from .money import to_money
from .pricing import apply_discount, tax_rate, volume_discount

FREE_SHIPPING_OVER = Decimal("@free_over@")
SHIPPING_FEE = Decimal("@shipping_fee@")


@dataclass
class OrderLine:
    """A product in an order with a quantity and a unit price."""

    sku: str
    category: str
    quantity: int
    unit_price: Decimal


@dataclass
class Order:
    """An order of one customer."""

    order_id: str
    customer_id: str
    lines: list[OrderLine] = field(default_factory=list)

    def add(self, line: OrderLine) -> None:
        """Adds a line; a line with the same SKU increases the quantity."""
        for existing in self.lines:
            if existing.sku == line.sku:
                existing.quantity += line.quantity
                return
        self.lines.append(line)

    def net_total(self) -> Decimal:
        """Returns the sum of the lines after volume discounts, without tax."""
        total = Decimal("0.00")
        for line in self.lines:
            price = apply_discount(line.unit_price, volume_discount(line.quantity))
            total += price * line.quantity
        return to_money(total)

    def tax_total(self, table: dict) -> Decimal:
        """Returns the tax of all lines according to a tax table."""
        total = Decimal("0.00")
        for line in self.lines:
            price = apply_discount(line.unit_price, volume_discount(line.quantity))
            rate = tax_rate(line.category, table)
            total += to_money(price * line.quantity * rate / Decimal(100))
        return to_money(total)

    def shipping(self) -> Decimal:
        """Returns the shipping fee; it is free above the threshold."""
        if self.net_total() > FREE_SHIPPING_OVER:
            return Decimal("0.00")
        return SHIPPING_FEE

    def gross_total(self, table: dict) -> Decimal:
        """Returns net total plus tax plus shipping."""
        return to_money(self.net_total() + self.tax_total(table) + self.shipping())


def group_orders(rows: list[dict]) -> list[Order]:
    """Builds orders from flat rows of a CSV export, keeping the row order."""
    orders: dict[str, Order] = {}
    for row in rows:
        order = orders.setdefault(row["order_id"], Order(row["order_id"], row["customer_id"]))
        order.add(
            OrderLine(
                sku=row["sku"],
                category=row.get("category", "general"),
                quantity=int(row["qty"]),
                unit_price=to_money(row["unit_price"]),
            )
        )
    return list(orders.values())
'''

INVOICES = '''"""Invoice numbers and invoice text."""

from __future__ import annotations

from .money import format_money
from .orders import Order

PREFIX = "INV"


def next_number(last: str | None, year: int) -> str:
    """Returns the invoice number after ``last``; the counter restarts every year."""
    if last is None:
        return f"{PREFIX}-{year}-0001"
    prefix, last_year, counter = last.split("-")
    if int(last_year) != year:
        return f"{PREFIX}-{year}-0001"
    return f"{PREFIX}-{year}-{int(counter) + 1:04d}"


def invoice_filename(number: str) -> str:
    """Returns the file name of an invoice."""
    return number.lower() + ".txt"


def render(order: Order, number: str, table: dict) -> str:
    """Renders an invoice as plain text."""
    lines = [f"Invoice {number}", f"Order {order.order_id} / customer {order.customer_id}", ""]
    for line in order.lines:
        lines.append(f"{line.sku:<10} {line.quantity:>4} x {format_money(line.unit_price):>14}")
    lines.append("")
    lines.append(f"Net:      {format_money(order.net_total())}")
    lines.append(f"Tax:      {format_money(order.tax_total(table))}")
    lines.append(f"Shipping: {format_money(order.shipping())}")
    lines.append(f"Total:    {format_money(order.gross_total(table))}")
    return "\\n".join(lines) + "\\n"
'''

INVENTORY = '''"""Stock levels with reservations."""

from __future__ import annotations


class OutOfStock(Exception):
    """Raised when a reservation exceeds the available quantity."""


class Stock:
    """Quantities on hand and reserved per SKU."""

    def __init__(self, on_hand: dict[str, int]) -> None:
        """Creates a stock from quantities on hand."""
        self.on_hand = dict(on_hand)
        self.reserved: dict[str, int] = {}

    def available(self, sku: str) -> int:
        """Returns the quantity that is not reserved."""
        return self.on_hand.get(sku, 0) - self.reserved.get(sku, 0)

    def reserve(self, sku: str, quantity: int) -> None:
        """Reserves a quantity or raises :class:`OutOfStock`."""
        if quantity > self.available(sku):
            raise OutOfStock(sku)
        self.reserved[sku] = self.reserved.get(sku, 0) + quantity

    def release(self, sku: str, quantity: int) -> None:
        """Releases a reservation."""
        held = self.reserved.get(sku, 0)
        self.reserved[sku] = max(0, held - quantity)

    def commit(self, sku: str, quantity: int) -> None:
        """Takes reserved goods out of the stock."""
        self.on_hand[sku] = self.on_hand.get(sku, 0) - quantity
        self.release(sku, quantity)

    def low_stock(self, threshold: int) -> list[str]:
        """Returns the sorted SKUs whose available quantity is below the threshold."""
        return sorted(sku for sku in self.on_hand if self.available(sku) < threshold)
'''

REPORTS = '''"""Sales reports."""

from __future__ import annotations

import csv
from collections import defaultdict
from decimal import Decimal
from pathlib import Path

from .money import to_money
from .orders import Order


def sales_by_category(orders: list[Order]) -> dict[str, Decimal]:
    """Returns the net sales per category."""
    totals: dict[str, Decimal] = defaultdict(lambda: Decimal("0.00"))
    for order in orders:
        for line in order.lines:
            totals[line.category] += line.unit_price * line.quantity
    return {category: to_money(total) for category, total in sorted(totals.items())}


def top_products(orders: list[Order], count: int) -> list[tuple[str, int]]:
    """Returns the SKUs with the highest quantity sold; ties are sorted by SKU."""
    sold: dict[str, int] = defaultdict(int)
    for order in orders:
        for line in order.lines:
            sold[line.sku] += line.quantity
    ranking = sorted(sold.items(), key=lambda item: (-item[1], item[0]))
    return ranking[:count]


def monthly_totals(rows: list[dict]) -> dict[str, Decimal]:
    """Returns net sales per month (YYYY-MM) from flat order rows."""
    totals: dict[str, Decimal] = defaultdict(lambda: Decimal("0.00"))
    for row in rows:
        month = row["date"][:7]
        totals[month] += to_money(row["unit_price"]) * int(row["qty"])
    return {month: to_money(total) for month, total in sorted(totals.items())}


def export_csv(rows: list[tuple], header: tuple, path) -> None:
    """Writes rows to a CSV file with a header."""
    with Path(path).open("w", newline="", encoding="utf-8") as handle:
        writer = csv.writer(handle)
        writer.writerow(header)
        writer.writerows(rows)
'''

CONFIG = '''"""Configuration from TOML and JSON files."""

from __future__ import annotations

import json
import os
import tomllib
from pathlib import Path

DEFAULTS = {"currency": "@currency@", "database": "data/shop.db"}


def load_config(directory) -> dict:
    """Reads ``app.toml`` and ``tax.json`` from a directory.

    The environment variable ``SHOP_DATABASE`` overrides the database path.
    """
    base = Path(directory)
    with (base / "app.toml").open("rb") as handle:
        data = tomllib.load(handle)
    shop = data.get("shop", {})
    config = dict(DEFAULTS)
    config["currency"] = shop.get("currency", config["currency"])
    config["database"] = data.get("storage", {}).get("database", config["database"])
    config["tiers"] = [tuple(tier) for tier in data.get("discounts", {}).get("tiers", [])]
    with (base / "tax.json").open(encoding="utf-8") as handle:
        config["tax"] = json.load(handle)
    override = os.environ.get("SHOP_DATABASE")
    if override:
        config["database"] = override
    return config
'''

STORAGE = '''"""Order storage in SQLite."""

from __future__ import annotations

import sqlite3
from decimal import Decimal

from .orders import Order, OrderLine

SCHEMA_VERSION = 2


def connect(path) -> sqlite3.Connection:
    """Opens a database and makes sure the schema exists."""
    connection = sqlite3.connect(path)
    connection.execute("PRAGMA foreign_keys = ON")
    init_db(connection)
    return connection


def init_db(connection: sqlite3.Connection) -> None:
    """Creates the tables when they do not exist."""
    connection.executescript(
        """
        CREATE TABLE IF NOT EXISTS orders (
            order_id TEXT PRIMARY KEY,
            customer_id TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS order_lines (
            order_id TEXT NOT NULL REFERENCES orders(order_id),
            sku TEXT NOT NULL,
            category TEXT NOT NULL,
            quantity INTEGER NOT NULL,
            unit_price TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
        """
    )
    connection.execute(
        "INSERT OR IGNORE INTO meta (key, value) VALUES ('schema_version', ?)", (str(SCHEMA_VERSION),)
    )
    connection.commit()


def save_order(connection: sqlite3.Connection, order: Order) -> None:
    """Stores an order with its lines, replacing an order with the same identifier."""
    connection.execute("DELETE FROM order_lines WHERE order_id = ?", (order.order_id,))
    connection.execute("DELETE FROM orders WHERE order_id = ?", (order.order_id,))
    connection.execute("INSERT INTO orders VALUES (?, ?)", (order.order_id, order.customer_id))
    connection.executemany(
        "INSERT INTO order_lines VALUES (?, ?, ?, ?, ?)",
        [(order.order_id, l.sku, l.category, l.quantity, str(l.unit_price)) for l in order.lines],
    )
    connection.commit()


def load_orders(connection: sqlite3.Connection) -> list[Order]:
    """Loads all orders sorted by identifier."""
    orders = []
    for order_id, customer_id in connection.execute("SELECT order_id, customer_id FROM orders ORDER BY order_id"):
        order = Order(order_id, customer_id)
        rows = connection.execute(
            "SELECT sku, category, quantity, unit_price FROM order_lines WHERE order_id = ? ORDER BY rowid",
            (order_id,),
        )
        for sku, category, quantity, price in rows:
            order.lines.append(OrderLine(sku, category, quantity, Decimal(price)))
        orders.append(order)
    return orders
'''

CLI = '''"""Command line of the shop."""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

from .catalog import Catalog, load_products
from .config import load_config
from .money import format_money


def build_parser() -> argparse.ArgumentParser:
    """Builds the argument parser."""
    parser = argparse.ArgumentParser(prog="@pkg@")
    parser.add_argument("--root", default=".", help="project directory")
    commands = parser.add_subparsers(dest="command", required=True)
    listing = commands.add_parser("catalog", help="list active products")
    listing.add_argument("--category", default=None)
    search = commands.add_parser("search", help="search products by name")
    search.add_argument("term")
    return parser


def run(argv: list[str], out=None) -> int:
    """Runs a command and returns the exit code."""
    out = out or sys.stdout
    args = build_parser().parse_args(argv)
    root = Path(args.root)
    config = load_config(root / "config")
    catalog = Catalog(load_products(root / "data" / "products.csv"))
    if args.command == "catalog":
        products = catalog.in_category(args.category) if args.category else catalog.active()
    else:
        products = catalog.search(args.term)
    for product in products:
        out.write(f"{product.sku} {product.name} {format_money(product.price, config['currency'])}\\n")
    return 0


def main() -> None:
    """Entry point of the console script."""
    raise SystemExit(run(sys.argv[1:]))
'''

MAIN = '''"""Allows ``python -m @pkg@``."""

from .cli import main

main()
'''

CODE_FILES = {
    "__init__.py": INIT,
    "__main__.py": MAIN,
    "money.py": MONEY,
    "util.py": UTIL,
    "catalog.py": CATALOG,
    "pricing.py": PRICING,
    "orders.py": ORDERS,
    "invoices.py": INVOICES,
    "inventory.py": INVENTORY,
    "reports.py": REPORTS,
    "config.py": CONFIG,
    "storage.py": STORAGE,
    "cli.py": CLI,
}

# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
