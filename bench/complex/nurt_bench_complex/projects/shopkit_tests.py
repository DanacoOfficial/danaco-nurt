# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           bench/complex/nurt_bench_complex/projects/shopkit_tests.py
# Responsibility:   Test templates of the generated shop library.
# Dependencies:     none
# Author:           Danaco Official
# Version:          0.1.18, 2026-12-30
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Test templates of the generated shop library.

Tokens written as ``@name@`` are replaced by the project builder with values
computed from the same constants as the library, so the tests of a generated
project pass on the unmodified code.
"""

from __future__ import annotations

TEST_MONEY = '''import unittest
from decimal import Decimal

from @pkg@.money import format_money, parse_money, split_evenly, to_money


class MoneyTests(unittest.TestCase):
    def test_rounds_half_up(self):
        self.assertEqual(to_money("2.675"), Decimal("2.68"))
        self.assertEqual(to_money("2.674"), Decimal("2.67"))

    def test_integer_gets_cents(self):
        self.assertEqual(str(to_money(1)), "1.00")

    def test_split_gives_spare_cents_to_first_parts(self):
        self.assertEqual(split_evenly("10.00", 3), [Decimal("3.34"), Decimal("3.33"), Decimal("3.33")])

    def test_split_keeps_total(self):
        parts = split_evenly("0.02", 3)
        self.assertEqual(sum(parts), Decimal("0.02"))
        self.assertEqual(parts[2], Decimal("0.00"))

    def test_split_rejects_zero_parts(self):
        with self.assertRaises(ValueError):
            split_evenly("1.00", 0)

    def test_format_uses_space_separator(self):
        self.assertEqual(format_money("1234567.8"), "1 234 567.80 @currency@")

    def test_format_small_amount(self):
        self.assertEqual(format_money(5), "5.00 @currency@")

    def test_parse_comma_and_spaces(self):
        self.assertEqual(parse_money(" 1 234,50 "), Decimal("1234.50"))

    def test_parse_rejects_text(self):
        with self.assertRaises(ValueError):
            parse_money("abc")


if __name__ == "__main__":
    unittest.main()
'''

TEST_UTIL = '''import unittest
from datetime import date

from @pkg@.util import chunks, clamp, parse_date, slugify


class UtilTests(unittest.TestCase):
    def test_slugify(self):
        self.assertEqual(slugify("  Hello, World! "), "hello-world")

    def test_slugify_collapses_runs(self):
        self.assertEqual(slugify("a --  b"), "a-b")

    def test_chunks_keeps_remainder(self):
        self.assertEqual(chunks([1, 2, 3, 4, 5], 2), [[1, 2], [3, 4], [5]])

    def test_chunks_exact(self):
        self.assertEqual(chunks([1, 2, 3, 4], 2), [[1, 2], [3, 4]])

    def test_chunks_rejects_zero(self):
        with self.assertRaises(ValueError):
            chunks([1], 0)

    def test_parse_date(self):
        self.assertEqual(parse_date("2026-01-31"), date(2026, 1, 31))

    def test_clamp_limits(self):
        self.assertEqual(clamp(5, 1, 3), 3)
        self.assertEqual(clamp(-1, 0, 9), 0)
        self.assertEqual(clamp(2, 1, 3), 2)


if __name__ == "__main__":
    unittest.main()
'''

TEST_CATALOG = '''import tempfile
import unittest
from decimal import Decimal
from pathlib import Path

from @pkg@.catalog import Catalog, Product, load_products


def product(sku, name, category, active=True, price="1.00", stock=5):
    return Product(sku, name, Decimal(price), category, stock, active)


class CatalogTests(unittest.TestCase):
    def setUp(self):
        self.catalog = Catalog(
            [
                product("B-2", "Amber lamp", "home"),
                product("A-1", "Blue Lamp", "home"),
                product("C-3", "Cedar Desk", "office"),
                product("Z-4", "Old Lamp", "home", active=False),
            ]
        )

    def test_get_returns_product(self):
        self.assertEqual(self.catalog.get("C-3").name, "Cedar Desk")

    def test_get_unknown_raises(self):
        with self.assertRaises(KeyError):
            self.catalog.get("Z-9")

    def test_duplicate_sku_rejected(self):
        with self.assertRaises(ValueError):
            Catalog([product("A-1", "x", "home"), product("A-1", "y", "home")])

    def test_active_sorted_by_sku(self):
        self.assertEqual([p.sku for p in self.catalog.active()], ["A-1", "B-2", "C-3"])

    def test_category_sorted_by_name_and_without_inactive(self):
        self.assertEqual([p.sku for p in self.catalog.in_category("Home")], ["B-2", "A-1"])

    def test_search_ignores_case(self):
        self.assertEqual([p.sku for p in self.catalog.search("LAMP")], ["A-1", "B-2"])

    def test_categories_sorted(self):
        self.assertEqual(self.catalog.categories(), ["home", "office"])

    def test_load_products_reads_csv(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "products.csv"
            path.write_text("sku,name,price,category,stock,active\\nX-1, Pen ,2.5, Office ,7,Yes\\n", encoding="utf-8")
            loaded = load_products(path)
        self.assertEqual(loaded, [Product("X-1", "Pen", Decimal("2.50"), "office", 7, True)])


if __name__ == "__main__":
    unittest.main()
'''

TEST_PRICING = '''import unittest
from decimal import Decimal

from @pkg@.pricing import add_tax, apply_discount, line_total, tax_rate, volume_discount

TABLE = {"default": 23, "categories": {"books": 5}}


class PricingTests(unittest.TestCase):
    def test_no_discount_below_first_tier(self):
        self.assertEqual(volume_discount(@q1@ - 1), 0)

    def test_first_tier_starts_at_its_minimum(self):
        self.assertEqual(volume_discount(@q1@), @p1@)

    def test_second_tier_boundary(self):
        self.assertEqual(volume_discount(@q2@ - 1), @p1@)
        self.assertEqual(volume_discount(@q2@), @p2@)

    def test_top_tier(self):
        self.assertEqual(volume_discount(@q3@), @p3@)
        self.assertEqual(volume_discount(@q3@ * 4), @p3@)

    def test_apply_discount(self):
        self.assertEqual(apply_discount("100.00", 15), Decimal("85.00"))
        self.assertEqual(apply_discount("19.99", 10), Decimal("17.99"))

    def test_tax_rate_default_and_category(self):
        self.assertEqual(tax_rate("books", TABLE), Decimal("5"))
        self.assertEqual(tax_rate("toys", TABLE), Decimal("23"))

    def test_add_tax(self):
        self.assertEqual(add_tax("100.00", 23), Decimal("123.00"))
        self.assertEqual(add_tax("10.01", 8), Decimal("10.81"))

    def test_line_total_with_discount(self):
        self.assertEqual(line_total("10.00", @q1@, 23), Decimal("@line_total@"))


if __name__ == "__main__":
    unittest.main()
'''

TEST_ORDERS = '''import unittest
from decimal import Decimal

from @pkg@.orders import FREE_SHIPPING_OVER, SHIPPING_FEE, Order, OrderLine, group_orders

TABLE = {"default": 23, "categories": {"books": 5}}


def make(*lines):
    order = Order("O-1", "C-1")
    for sku, category, quantity, price in lines:
        order.add(OrderLine(sku, category, quantity, Decimal(price)))
    return order


class OrderTests(unittest.TestCase):
    def test_same_sku_merges(self):
        order = make(("A", "toys", 2, "5.00"), ("A", "toys", 3, "5.00"))
        self.assertEqual(len(order.lines), 1)
        self.assertEqual(order.lines[0].quantity, 5)

    def test_net_total_without_discount(self):
        self.assertEqual(make(("A", "toys", 2, "5.00"), ("B", "books", 1, "7.50")).net_total(), Decimal("17.50"))

    def test_net_total_applies_volume_discount(self):
        self.assertEqual(make(("A", "toys", @q1@, "10.00")).net_total(), Decimal("@net_q1@"))

    def test_tax_total_uses_category_rates(self):
        order = make(("A", "toys", 1, "100.00"), ("B", "books", 1, "100.00"))
        self.assertEqual(order.tax_total(TABLE), Decimal("28.00"))

    def test_tax_total_is_computed_after_the_discount(self):
        self.assertEqual(make(("A", "toys", @q1@, "10.00")).tax_total(TABLE), Decimal("@tax_q1@"))

    def test_shipping_charged_below_threshold(self):
        self.assertEqual(make(("A", "toys", 1, "1.00")).shipping(), SHIPPING_FEE)

    def test_shipping_charged_at_threshold(self):
        self.assertEqual(make(("A", "toys", 1, str(FREE_SHIPPING_OVER))).shipping(), SHIPPING_FEE)

    def test_shipping_free_above_threshold(self):
        price = FREE_SHIPPING_OVER + Decimal("0.01")
        self.assertEqual(make(("A", "toys", 1, str(price))).shipping(), Decimal("0.00"))

    def test_gross_total(self):
        order = make(("A", "toys", 1, "100.00"))
        self.assertEqual(order.gross_total(TABLE), Decimal("100.00") + Decimal("23.00") + SHIPPING_FEE)

    def test_group_orders_keeps_order_of_rows(self):
        rows = [
            {"order_id": "O-2", "customer_id": "C-9", "sku": "A", "qty": "1", "unit_price": "2.00"},
            {"order_id": "O-1", "customer_id": "C-1", "sku": "B", "qty": "2", "unit_price": "3.00"},
            {"order_id": "O-2", "customer_id": "C-9", "sku": "A", "qty": "4", "unit_price": "2.00"},
        ]
        orders = group_orders(rows)
        self.assertEqual([o.order_id for o in orders], ["O-2", "O-1"])
        self.assertEqual(orders[0].lines[0].quantity, 5)


if __name__ == "__main__":
    unittest.main()
'''

TEST_INVOICES = '''import unittest
from decimal import Decimal

from @pkg@.invoices import invoice_filename, next_number, render
from @pkg@.orders import Order, OrderLine

TABLE = {"default": 23, "categories": {}}


class InvoiceTests(unittest.TestCase):
    def test_first_number(self):
        self.assertEqual(next_number(None, 2026), "INV-2026-0001")

    def test_increment(self):
        self.assertEqual(next_number("INV-2026-0041", 2026), "INV-2026-0042")

    def test_counter_restarts_in_new_year(self):
        self.assertEqual(next_number("INV-2025-0099", 2026), "INV-2026-0001")

    def test_counter_grows_past_four_digits(self):
        self.assertEqual(next_number("INV-2026-9999", 2026), "INV-2026-10000")

    def test_filename_is_lower_case(self):
        self.assertEqual(invoice_filename("INV-2026-0007"), "inv-2026-0007.txt")

    def test_render_lists_lines_and_totals(self):
        order = Order("O-5", "C-2")
        order.add(OrderLine("SKU-1", "toys", 2, Decimal("10.00")))
        text = render(order, "INV-2026-0001", TABLE)
        self.assertIn("Invoice INV-2026-0001", text)
        self.assertIn("SKU-1", text)
        self.assertIn("Net:      20.00 @currency@", text)
        self.assertTrue(text.endswith("\\n"))


if __name__ == "__main__":
    unittest.main()
'''

TEST_INVENTORY = '''import unittest

from @pkg@.inventory import OutOfStock, Stock


class StockTests(unittest.TestCase):
    def setUp(self):
        self.stock = Stock({"A": 10, "B": 2, "C": 0})

    def test_available_is_on_hand_minus_reserved(self):
        self.stock.reserve("A", 4)
        self.assertEqual(self.stock.available("A"), 6)

    def test_reserve_exactly_available(self):
        self.stock.reserve("B", 2)
        self.assertEqual(self.stock.available("B"), 0)

    def test_reserve_too_much_fails(self):
        with self.assertRaises(OutOfStock):
            self.stock.reserve("B", 3)

    def test_unknown_sku_has_nothing(self):
        self.assertEqual(self.stock.available("Z"), 0)

    def test_release_never_goes_negative(self):
        self.stock.reserve("A", 1)
        self.stock.release("A", 5)
        self.assertEqual(self.stock.reserved["A"], 0)

    def test_commit_reduces_on_hand(self):
        self.stock.reserve("A", 3)
        self.stock.commit("A", 3)
        self.assertEqual(self.stock.on_hand["A"], 7)
        self.assertEqual(self.stock.available("A"), 7)

    def test_low_stock_is_strictly_below_threshold(self):
        self.assertEqual(self.stock.low_stock(2), ["C"])
        self.assertEqual(self.stock.low_stock(3), ["B", "C"])

    def test_low_stock_counts_reservations(self):
        self.stock.reserve("A", 9)
        self.assertEqual(self.stock.low_stock(2), ["A", "C"])


if __name__ == "__main__":
    unittest.main()
'''

TEST_REPORTS = '''import tempfile
import unittest
from decimal import Decimal
from pathlib import Path

from @pkg@.orders import Order, OrderLine
from @pkg@.reports import export_csv, monthly_totals, sales_by_category, top_products


def order(order_id, *lines):
    result = Order(order_id, "C-1")
    for sku, category, quantity, price in lines:
        result.add(OrderLine(sku, category, quantity, Decimal(price)))
    return result


class ReportTests(unittest.TestCase):
    def setUp(self):
        self.orders = [
            order("1", ("A", "toys", 2, "5.00"), ("B", "books", 1, "12.00")),
            order("2", ("A", "toys", 3, "5.00"), ("C", "books", 5, "1.00")),
        ]

    def test_sales_by_category(self):
        self.assertEqual(sales_by_category(self.orders), {"books": Decimal("17.00"), "toys": Decimal("25.00")})

    def test_top_products_orders_by_quantity_then_sku(self):
        self.assertEqual(top_products(self.orders, 3), [("A", 5), ("C", 5), ("B", 1)])

    def test_top_products_limit(self):
        self.assertEqual(top_products(self.orders, 1), [("A", 5)])

    def test_monthly_totals_group_by_month(self):
        rows = [
            {"date": "2026-01-05", "unit_price": "2.50", "qty": "2"},
            {"date": "2026-01-20", "unit_price": "1.00", "qty": "1"},
            {"date": "2026-02-01", "unit_price": "10.00", "qty": "1"},
        ]
        self.assertEqual(monthly_totals(rows), {"2026-01": Decimal("6.00"), "2026-02": Decimal("10.00")})

    def test_export_csv_writes_header_and_rows(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "out.csv"
            export_csv([("toys", "25.00")], ("category", "net"), path)
            self.assertEqual(path.read_text(encoding="utf-8").splitlines(), ["category,net", "toys,25.00"])


if __name__ == "__main__":
    unittest.main()
'''

TEST_CONFIG = '''import json
import os
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from @pkg@.config import load_config

APP = """[shop]
currency = "EUR"

[discounts]
tiers = [[5, 3], [20, 8]]

[storage]
database = "data/test.db"
"""


class ConfigTests(unittest.TestCase):
    def setUp(self):
        self.folder = tempfile.TemporaryDirectory()
        base = Path(self.folder.name)
        (base / "app.toml").write_text(APP, encoding="utf-8")
        (base / "tax.json").write_text(json.dumps({"default": 20, "categories": {"books": 5}}), encoding="utf-8")

    def tearDown(self):
        self.folder.cleanup()

    def test_reads_values(self):
        with mock.patch.dict(os.environ, {}, clear=False):
            os.environ.pop("SHOP_DATABASE", None)
            config = load_config(self.folder.name)
        self.assertEqual(config["currency"], "EUR")
        self.assertEqual(config["database"], "data/test.db")
        self.assertEqual(config["tax"]["categories"]["books"], 5)

    def test_tiers_are_tuples(self):
        config = load_config(self.folder.name)
        self.assertEqual(config["tiers"], [(5, 3), (20, 8)])

    def test_environment_overrides_database(self):
        with mock.patch.dict(os.environ, {"SHOP_DATABASE": "/tmp/x.db"}):
            self.assertEqual(load_config(self.folder.name)["database"], "/tmp/x.db")


if __name__ == "__main__":
    unittest.main()
'''

TEST_STORAGE = '''import unittest
from decimal import Decimal

from @pkg@.orders import Order, OrderLine
from @pkg@.storage import SCHEMA_VERSION, connect, load_orders, save_order


def sample(order_id="O-1", quantity=2):
    order = Order(order_id, "C-1")
    order.add(OrderLine("B-1", "toys", quantity, Decimal("3.50")))
    order.add(OrderLine("A-1", "books", 1, Decimal("9.99")))
    return order


class StorageTests(unittest.TestCase):
    def setUp(self):
        self.connection = connect(":memory:")

    def test_round_trip_keeps_line_order(self):
        save_order(self.connection, sample())
        loaded = load_orders(self.connection)
        self.assertEqual([line.sku for line in loaded[0].lines], ["B-1", "A-1"])
        self.assertEqual(loaded[0].lines[0].unit_price, Decimal("3.50"))

    def test_saving_again_replaces(self):
        save_order(self.connection, sample(quantity=2))
        save_order(self.connection, sample(quantity=7))
        loaded = load_orders(self.connection)
        self.assertEqual(len(loaded), 1)
        self.assertEqual(loaded[0].lines[0].quantity, 7)

    def test_orders_sorted_by_identifier(self):
        save_order(self.connection, sample("O-2"))
        save_order(self.connection, sample("O-1"))
        self.assertEqual([o.order_id for o in load_orders(self.connection)], ["O-1", "O-2"])

    def test_schema_version_recorded(self):
        row = self.connection.execute("SELECT value FROM meta WHERE key = 'schema_version'").fetchone()
        self.assertEqual(row[0], str(SCHEMA_VERSION))


if __name__ == "__main__":
    unittest.main()
'''

TEST_CLI = '''import io
import unittest
from pathlib import Path

from @pkg@.catalog import Catalog, load_products
from @pkg@.cli import run

ROOT = Path(__file__).resolve().parent.parent


class CliTests(unittest.TestCase):
    def run_cli(self, *argv):
        out = io.StringIO()
        code = run(["--root", str(ROOT), *argv], out=out)
        return code, out.getvalue().splitlines()

    def test_catalog_lists_active_products(self):
        code, lines = self.run_cli("catalog")
        expected = Catalog(load_products(ROOT / "data" / "products.csv")).active()
        self.assertEqual(code, 0)
        self.assertEqual(len(lines), len(expected))
        self.assertTrue(lines[0].startswith(expected[0].sku + " "))

    def test_catalog_category_filter(self):
        catalog = Catalog(load_products(ROOT / "data" / "products.csv"))
        category = catalog.categories()[0]
        _, lines = self.run_cli("catalog", "--category", category)
        self.assertEqual(len(lines), len(catalog.in_category(category)))

    def test_search_matches_names(self):
        catalog = Catalog(load_products(ROOT / "data" / "products.csv"))
        word = catalog.active()[0].name.split()[0]
        _, lines = self.run_cli("search", word.upper())
        self.assertEqual(len(lines), len(catalog.search(word)))
        self.assertGreaterEqual(len(lines), 1)


if __name__ == "__main__":
    unittest.main()
'''

TEST_FILES = {
    "test_money.py": TEST_MONEY,
    "test_util.py": TEST_UTIL,
    "test_catalog.py": TEST_CATALOG,
    "test_pricing.py": TEST_PRICING,
    "test_orders.py": TEST_ORDERS,
    "test_invoices.py": TEST_INVOICES,
    "test_inventory.py": TEST_INVENTORY,
    "test_reports.py": TEST_REPORTS,
    "test_config.py": TEST_CONFIG,
    "test_storage.py": TEST_STORAGE,
    "test_cli.py": TEST_CLI,
}

# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
