# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           packaging/tests/test_search_console_report.py
# Responsibility:   Tests of the index coverage of tools/website/search-console-report.py without the API of Google.
# Dependencies:     google-api-python-client, google-auth (environment web/searchconsole)
# Author:           Danaco Official
# Version:          0.1.13, 2026-12-18
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Tests of the index coverage of tools/website/search-console-report.py.

The module imports the client of the Google API; the tests are skipped where the
environment web/searchconsole is not installed.
"""

import datetime
import importlib.util
import tempfile
import unittest
from pathlib import Path

import packaging_support as support

SCRIPT = support.PACKAGING.parent / "tools" / "website" / "search-console-report.py"
REQUEST = support.PACKAGING.parent / "tools" / "website" / "request-indexing.py"
SITE = "https://nurt.danaco-group.pl"
INDEX = '<?xml version="1.0"?><sitemapindex xmlns="http://www.sitemaps.org/schemas/sitemap/0.9"><sitemap><loc>{child}</loc></sitemap></sitemapindex>'
URLSET = (
    '<?xml version="1.0"?><urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9" xmlns:xhtml="http://www.w3.org/1999/xhtml">'
    f'<url><loc>{SITE}/</loc><xhtml:link rel="alternate" hreflang="pl" href="{SITE}/pl/"/></url>'
    f"<url><loc>{SITE}/pl/docs/</loc></url></urlset>"
)


def load(name, path):
    """Returns the module of a tool, or None without the client of the Google API."""
    if importlib.util.find_spec("googleapiclient") is None or importlib.util.find_spec("google.oauth2") is None:
        return None
    specification = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(specification)
    specification.loader.exec_module(module)
    return module


report = load("search_console_report", SCRIPT)
request = load("request_indexing", REQUEST)


def row(path, coverage, **fields):
    """Returns a row of the coverage of one address."""
    url = SITE + path
    values = {"url": url, "verdict": "PASS", "coverage": coverage, "indexing": "INDEXING_ALLOWED", "robots": "ALLOWED",
              "fetch": "SUCCESSFUL", "last_crawl": "-", "google_canonical": url, "user_canonical": url}
    values.update(fields)
    return values


@unittest.skipIf(report is None, "the environment web/searchconsole is not installed")
class CoverageTest(unittest.TestCase):
    def test_the_sitemap_index_is_followed_to_the_addresses(self):
        with tempfile.TemporaryDirectory() as directory:
            child = Path(directory) / "sitemap-0.xml"
            child.write_text(URLSET, encoding="utf-8")
            index = Path(directory) / "sitemap-index.xml"
            index.write_text(INDEX.format(child=child.as_uri()), encoding="utf-8")
            self.assertEqual(report.sitemap_urls(index.as_uri()), [f"{SITE}/", f"{SITE}/pl/docs/"])

    def test_the_section_is_the_language_and_the_first_part_of_the_path(self):
        self.assertEqual(report.section_of(f"{SITE}/"), "en /")
        self.assertEqual(report.section_of(f"{SITE}/docs/commands/find/"), "en /docs/")
        self.assertEqual(report.section_of(f"{SITE}/pl/"), "pl /")
        self.assertEqual(report.section_of(f"{SITE}/pl/docs/commands/find/"), "pl /docs/")

    def test_the_coverage_counts_the_states_and_lists_only_the_problems(self):
        rows = [
            row("/", "Submitted and indexed"),
            row("/docs/", "URL is unknown to Google"),
            row("/pl/", "Discovered - currently not indexed"),
            row("/product/", "Crawled - currently not indexed"),
            row("/ai/", "Submitted and indexed", google_canonical=f"{SITE}/pl/ai/"),
        ]
        text = "\n".join(report.coverage_report(rows, 7))
        self.assertIn("## Index coverage of the sitemap (5 of 7 addresses)", text)
        self.assertIn("| Submitted and indexed | 2 | 40% |", text)
        self.assertIn("| en /docs/ | 1 | 0 | 1 | 0 |", text)
        problems = text.split("### Addresses with a problem", 1)[1]
        self.assertIn("| /product/ | Crawled - currently not indexed |", problems)
        self.assertIn("| /ai/ | Submitted and indexed | ALLOWED | SUCCESSFUL | /pl/ai/ |", problems)
        self.assertNotIn("| /docs/ |", problems)
        self.assertNotIn("| / |", problems)

    def test_the_coverage_file_has_one_line_per_address(self):
        with tempfile.TemporaryDirectory() as directory:
            target = report.write_coverage(Path(directory), datetime.date(2026, 1, 2), [row("/", "Submitted and indexed")])
            lines = target.read_text(encoding="utf-8").splitlines()
        self.assertEqual(target.name, "coverage-2026-01-02.tsv")
        self.assertEqual(lines[0].split("\t"), report.COVERAGE_FIELDS)
        self.assertEqual(lines[1].split("\t")[:3], [f"{SITE}/", "PASS", "Submitted and indexed"])


@unittest.skipIf(request is None, "the environment web/searchconsole is not installed")
class RequestIndexingTest(unittest.TestCase):
    def test_the_unknown_and_shallow_addresses_go_first_and_the_indexed_stay_out(self):
        rows = [
            row("/docs/commands/find/", "Crawled - currently not indexed"),
            row("/docs/commands/", "URL is unknown to Google"),
            row("/", "Submitted and indexed"),
            row("/docs/", "URL is unknown to Google"),
            row("/pl/", "Discovered - currently not indexed"),
        ]
        now = datetime.datetime(2026, 1, 2, tzinfo=datetime.timezone.utc)
        order = [entry["url"].replace(SITE, "") for entry in request.candidates(rows, [], now, 14)]
        self.assertEqual(order, ["/docs/", "/docs/commands/", "/pl/", "/docs/commands/find/"])

    def test_an_address_asked_for_recently_waits(self):
        rows = [row("/docs/", "URL is unknown to Google"), row("/legal/", "URL is unknown to Google")]
        state = [{"time": "2026-01-01T00:00:00+00:00", "url": f"{SITE}/docs/", "coverage": "-", "result": "sent"},
                 {"time": "2025-12-01T00:00:00+00:00", "url": f"{SITE}/legal/", "coverage": "-", "result": "sent"}]
        now = datetime.datetime(2026, 1, 2, tzinfo=datetime.timezone.utc)
        self.assertEqual([entry["url"] for entry in request.candidates(rows, state, now, 14)], [f"{SITE}/legal/"])

    def test_the_state_file_gets_a_header_once(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "requests.tsv"
            entry = {"time": "2026-01-02T00:00:00+00:00", "url": f"{SITE}/", "coverage": "-", "result": "sent"}
            request.append_state(path, [entry])
            request.append_state(path, [entry])
            lines = path.read_text(encoding="utf-8").splitlines()
        self.assertEqual(lines[0].split("\t"), request.STATE_FIELDS)
        self.assertEqual(len(lines), 3)

    def test_the_requests_of_the_quota_day_count_against_the_limit(self):
        state = [{"time": "2026-01-02T07:00:00+00:00", "url": f"{SITE}/a/", "coverage": "-", "result": "sent"},
                 {"time": "2026-01-02T09:00:00+00:00", "url": f"{SITE}/b/", "coverage": "-", "result": "sent"},
                 {"time": "2026-01-02T10:00:00+00:00", "url": f"{SITE}/c/", "coverage": "-", "result": "failed"}]
        # 08:00 UTC is midnight in Los Angeles in January: only the request of 09:00 is of the day.
        now = datetime.datetime(2026, 1, 2, 20, 0, tzinfo=datetime.timezone.utc)
        self.assertEqual(request.sent_today(state, now), 1)

    def test_a_directory_gives_its_newest_coverage_file(self):
        with tempfile.TemporaryDirectory() as directory:
            base = Path(directory)
            self.assertIsNone(request.coverage_file(base))
            for name in ("coverage-2026-01-01.tsv", "coverage-2026-01-03.tsv", "coverage-2026-01-02.tsv", "requests.tsv"):
                (base / name).write_text("url\n", encoding="utf-8")
            self.assertEqual(request.coverage_file(base).name, "coverage-2026-01-03.tsv")
            self.assertEqual(request.coverage_file(base / "requests.tsv").name, "requests.tsv")


if __name__ == "__main__":
    unittest.main()

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
