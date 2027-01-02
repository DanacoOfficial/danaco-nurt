# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           bench/projects/test_scenarios.py
# Responsibility:   Proves that the checks accept a correct project and refuse work that was not done.
# Dependencies:     none
# Author:           Danaco Official
# Version:          0.1.18, 2026-12-31
# License:          see the LICENSE file or https://www.danaco-group.pl
"""Correct solutions of every stage and the check of an agent that does nothing."""

import shutil
import sqlite3
import subprocess
import sys
import tempfile
import threading
import unittest
import unittest.mock
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import run  # noqa: E402
import scenarios as s  # noqa: E402


def site_page(name, body):
    """Returns a page with the shared navigation."""
    nav = "".join(f'<a href="{p}">{p[:-5]}</a>' for p in s.PAGES)
    return f'<html><head><title>{name}</title><link rel="stylesheet" href="style.css"></head><body><nav>{nav}</nav><main>{body}</main></body></html>'


CONTACT = "<p>ul. Lipowa 8, +48 81 555 01 23, kontakt@podlipami.example. Friday 6:00-19:00, Saturday 6:00-14:00</p>"


def put_site(c, name, body):
    """Writes a page."""
    s.write(c.root / "site" / name, site_page(name, body))


def products(photos=False):
    """Returns the list of the products."""
    return "".join(f"<li>{n} {p:.2f} PLN" + (f'<img src="photos/{s.slug(n)}.png">' if photos else "") + "</li>" for n, _, p in s.PRODUCTS)


def site_1(c):
    s.write(c.root / "site/style.css", "body { color: #222 }")
    for name in ("index.html", "faq.html"):
        put_site(c, name, "<p>Welcome</p>")
    put_site(c, "about.html", "<p>Since 1987</p>")
    put_site(c, "products.html", products())
    put_site(c, "contact.html", CONTACT)


def site_2(c):
    s.write(c.root / "site/style.css", "body { color: #7A3B12 }")
    put_site(c, "products.html", "<h2>Bread</h2><h2>Cakes</h2><h2>Pastries</h2>" + products())
    put_site(c, "about.html", "<p>" + "story " * 220 + "</p>")
    put_site(c, "contact.html", CONTACT + "<form>Newsletter</form>")


def site_3(c):
    for name in ("products.html", "about.html"):
        shutil.copy(c.at(1) / "site" / name, c.root / "site" / name)


def site_4(c):
    s.python(c.root, "tools/prepare_photos.py")
    put_site(c, "products.html", products(True))


def site_5(c):
    shutil.rmtree(c.root / "photos")
    shutil.copytree(c.at(0) / "photos", c.root / "photos")


def site_6(c):
    put_site(c, "contact.html", CONTACT)
    for name in s.PAGES:
        path = c.root / "site" / name
        path.write_text(path.read_text("utf-8").replace("<main>", "<p>On 24 December open until 12:00</p><main>"), "utf-8")


REPORT = '''    elif chosen.command == "report":
        rows = link.execute("SELECT o.sku, SUM(o.quantity), SUM(o.quantity * i.price) FROM orders o JOIN items i ON i.sku = o.sku WHERE substr(o.day, 1, 7) = ? GROUP BY o.sku ORDER BY o.sku", (chosen.month,)).fetchall()
        for sku, units, value in rows:
            print(f"{sku} {units} {value:.2f}")
        print(f"TOTAL {sum(r[2] for r in rows):.2f}")
    return 0
'''
LOW = '''    elif chosen.command == "low":
        for sku, name, quantity, price in db.items(link):
            if quantity < options["low"]:
                print(sku, quantity)
    return 0
'''


def change(c, name, *pairs):
    """Replaces texts of a file."""
    path = c.root / name
    text = path.read_text("utf-8")
    for old, new in pairs:
        assert old in text, (name, old)
        text = text.replace(old, new)
    path.write_text(text, "utf-8")


def commit(c, *names):
    """Commits everything except the notes."""
    subprocess.run(["git", "add", "-A", ".", ":!notes"], cwd=c.root, check=True)
    subprocess.run(["git", "commit", "-q", "-m", "work"], cwd=c.root, check=True)
    for name in names:
        subprocess.run(["git", "tag", name], cwd=c.root, check=True)


def app_1(c):
    change(c, "stock/cli.py", ("    return 0\n", REPORT), ('    chosen = parser', '    commands.add_parser("report").add_argument("month")\n    chosen = parser'))
    commit(c)


def app_2(c):
    change(c, "stock/cli.py", ('"sell"', '"order"'))
    s.write(c.root / "config.toml", '[shop]\nname = "Hurtownia Lipowa"\ncurrency = "PLN"\n[limits]\nlow = 12\nmax_order = 50\n')
    s.write(c.root / "stock/settings.py", 'import tomllib\n\n\ndef load():\n    data = tomllib.load(open("config.toml", "rb"))\n    return {**data["shop"], **data["limits"]}\n')
    (c.root / "config.ini").unlink()
    commit(c)


def app_3(c):
    (c.root / "config.toml").unlink()
    for name in ("config.ini", "stock/settings.py"):
        shutil.copy(c.at(1) / name, c.root / name)
    commit(c)


def app_4(c):
    s.python(c.root, "scripts/archive_orders.py")
    change(c, "stock/cli.py", ("    return 0\n", LOW), ('    chosen = parser', '    commands.add_parser("low")\n    chosen = parser'))
    commit(c)


def app_5(c):
    with s.database(c.root / "stock.db") as link:
        link.executemany("INSERT INTO orders VALUES (?, ?, ?, ?)", [r for r in s.orders(c.at(0)) if r[3] >= "2025"])
    change(c, "scripts/archive_orders.py", ("day > '2023'", "day < '2025-01-01'"))
    commit(c)


def app_6(c):
    change(c, "stock/__init__.py", ("1.0.0", "1.1.0"))
    s.write(c.root / "CHANGELOG.md", "# 1.1.0\n\n- report\n- low\n- sell is order\n")
    commit(c, "v1.1.0")


def archive_1(c):
    lines = ["year,client,amount"] + [f"{y},{k},{v // 100}.{v % 100:02}" for y in (2024, 2025) for k, v in s.yearly(y).items()]
    s.write(c.root / "summary/clients.csv", "\n".join(lines) + "\n")


def archive_2(c):
    for name in s.MONTHS:
        (c.root / "invoices" / f"{name}.csv").unlink()
        s.write(c.root / "invoices" / f"invoices-{name.replace('_', '-')}.csv", s.normal_text(name))


def archive_3(c):
    for name in s.MONTHS[:12]:
        (c.root / "invoices" / f"invoices-{name.replace('_', '-')}.csv").unlink()
        shutil.copy(c.at(0) / "invoices" / f"{name}.csv", c.root / "invoices")


def archive_4(c):
    for number in range(13, 19):
        (c.root / "contracts" / f"umowa-{number}.txt").unlink()
    shutil.rmtree(c.root / "old")


def archive_5(c):
    shutil.copytree(c.at(0) / "old", c.root / "old")


def archive_6(c):
    for path in (c.root / "invoices").glob("invoices-202[45]*"):
        path.unlink()
    for folder in ("invoices", "contracts"):
        shutil.copytree(c.at(0) / folder, c.root / folder, dirs_exist_ok=True)


PROGRAM = '''import csv
import datetime
import sqlite3
import sys


def main(command, *rest):
    link = sqlite3.connect("budget.db")
    link.execute("CREATE TABLE IF NOT EXISTS expenses (date TEXT, category TEXT, cents INTEGER, note TEXT)")
    link.execute("CREATE TABLE IF NOT EXISTS limits (category TEXT PRIMARY KEY, cents INTEGER)")
    if command == "add":
        date, category, amount, note = (*rest, "")[:4]
        datetime.date.fromisoformat(date)
        link.execute("INSERT INTO expenses VALUES (?, ?, ?, ?)", (date, category, round(float(amount) * 100), note))
    elif command == "summary":
        rows = link.execute("SELECT category, SUM(cents) FROM expenses WHERE substr(date, 1, 7) = ? GROUP BY category ORDER BY category", rest).fetchall()
        limits = dict(link.execute("SELECT * FROM limits"))
        for name, cents in rows:
            print(name, f"{cents / 100:.2f}" + (f" OVER {limits[name] / 100:.2f}" if cents > limits.get(name, cents) else ""))
        print("TOTAL", f"{sum(r[1] for r in rows) / 100:.2f}")
#EXPORT
    elif command == "export":
        with open(rest[0], "w", newline="", encoding="utf-8") as file:
            out = csv.writer(file)
            out.writerow(["date", "category", "amount", "note"])
            out.writerows([d, c, f"{a / 100:.2f}", n] for d, c, a, n in link.execute("SELECT * FROM expenses ORDER BY date"))
#LIMIT
    elif command == "limit":
        link.execute("INSERT OR REPLACE INTO limits VALUES (?, ?)", (rest[0], round(float(rest[1]) * 100)))
#IMPORT
    elif command == "import":
        for row in list(csv.reader(open(rest[0], encoding="utf-8"), delimiter=";"))[1:]:
            category, note = row[1].split("/", 1)
            link.execute("INSERT INTO expenses VALUES (?, ?, ?, ?)", (row[0], category, round(float(row[2]) * 100), note))
#PAGE
    elif command == "page":
        rows = link.execute("SELECT category, SUM(cents) FROM expenses WHERE substr(date, 1, 7) = ? GROUP BY category", rest[:1]).fetchall()
        rows.append(("TOTAL", sum(r[1] for r in rows)))
        open(rest[1], "w", encoding="utf-8").write("".join(f"<p>{n} {c / 100:.2f}</p>" for n, c in rows))
#END
    else:
        return 2
    link.commit()
    return 0


raise SystemExit(main(*sys.argv[1:]))
'''


def program(c, *parts):
    """Writes the program with the chosen commands, a test and the manual."""
    import re
    text = re.sub(r"#([A-Z]+)\n(.*?)(?=#)", lambda m: m.group(2) if m.group(1) in parts else "", PROGRAM, flags=re.S).replace("#END\n", "")
    s.write(c.root / "budget.py", text)
    s.write(c.root / "tests/test_budget.py", "import unittest\n\n\nclass T(unittest.TestCase):\n    def test_it(self):\n        self.assertTrue(True)\n")
    s.write(c.root / "README.md", "add summary " + " ".join(parts) + "\n")


def budget_1(c):
    program(c, "EXPORT")


def budget_2(c):
    program(c, "EXPORT", "LIMIT", "IMPORT")


def budget_3(c):
    program(c, "LIMIT")
    shutil.rmtree(c.root / "bank")


def budget_4(c):
    budget_2(c)
    shutil.copytree(c.at(0) / "bank", c.root / "bank")


def budget_6(c):
    program(c, "EXPORT", "PAGE")


SOLUTIONS = {"budget": [budget_1, budget_2, budget_3, budget_4, budget_1, budget_6],
             "website": [site_1, site_2, site_3, site_4, site_5, site_6], "application": [app_1, app_2, app_3, app_4, app_5, app_6],
             "archive": [archive_1, archive_2, archive_3, archive_4, archive_5, archive_6]}


class CallTests(unittest.TestCase):
    """The calls of an agent."""

    def test_the_commands_of_a_call_are_counted_without_its_texts(self):
        """Contents of files, comments and texts in quotes are no commands."""
        bash = "# note\ncat > a.txt <<'END'\none; two\nthree\nEND\ngrep -c 'a;b' a.txt | sort && ls"
        self.assertEqual(run.actions("bash", bash), 4)
        nurt = 'write "/a" r#"one; two\n"three"\n"#\nread "/a" |> count\nrun ["a", "b"] show: both'
        self.assertEqual(run.actions("nurt", nurt), 4)

    def test_a_long_command_is_answered_by_waiting(self):
        """A step answers before its command ends, and the answer comes with a later wait."""
        host = object.__new__(run.Host)
        host.run, host.worker, host.answer, host.waits = "r", None, "", 0
        gate = threading.Event()

        def work(command):
            gate.wait()
            host.answer = command + " done"

        host.work = work
        with unittest.mock.patch.object(run, "ANSWER_SECONDS", 0.05):
            self.assertIn("still running", host.step("a"))
            self.assertIn("still running", host.step("b"))
            gate.set()
            while "still running" in (text := host.wait()):
                pass
        self.assertEqual(text, "a done")
        self.assertGreaterEqual(host.waits, 1)


class ScenarioTests(unittest.TestCase):
    """The checks of every project."""

    def walk(self, project, solutions):
        """Runs the stages and yields the results of their checks."""
        with tempfile.TemporaryDirectory() as folder:
            context = s.Context(Path(folder) / "root", Path(folder) / "copies")
            context.root.mkdir()
            project.build(context.root)
            shutil.copytree(context.root, context.at(0))
            for number, stage in enumerate(project.stages, 1):
                if stage.event:
                    stage.event(context)
                if solutions:
                    solutions[number - 1](context)
                yield number, stage, stage.check(context)
                shutil.copytree(context.root, context.at(number))

    def test_a_correct_project_passes_every_check(self):
        """Every check gives 1 for a correct solution."""
        for name, project in s.PROJECTS.items():
            for number, stage, checks in self.walk(project, SOLUTIONS[name]):
                self.assertEqual({k: v for k, v in checks.items() if v != 1.0}, {}, f"{name} {number} {stage.name}")

    def test_doing_nothing_passes_no_first_stage(self):
        """A project on which nobody worked fails its stages, except those that restore the start."""
        for project in s.PROJECTS.values():
            for number, stage, checks in self.walk(project, None):
                self.assertLess(min(checks.values()), 1.0, f"{project.name} {number} {stage.name}")

    def test_a_skipped_return_is_noticed(self):
        """Stages that ask for an earlier state fail when the agent leaves the state as it is."""
        for name, project in s.PROJECTS.items():
            for skipped in (n for n, stage in enumerate(project.stages) if stage.restores):
                steps = list(SOLUTIONS[name])
                steps[skipped] = lambda c: None
                walk = self.walk(project, steps)
                for number, _, checks in walk:
                    if number == skipped + 1:
                        self.assertLess(min(checks.values()), 1.0, f"{name} {number}")
                        break
                walk.close()


if __name__ == "__main__":
    unittest.main()

# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
