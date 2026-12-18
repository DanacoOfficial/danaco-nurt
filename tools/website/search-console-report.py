#!/usr/bin/env python3
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:         tools/website/search-console-report.py
# Responsibility: Weekly report of Google Search Console for nurt.danaco-group.pl:
#                 the state of the sitemap, the index state of the key pages, and
#                 the queries and pages of the last 28 days with the chances for a
#                 better title or description (queries on positions 8 to 20, pages
#                 with impressions and a low click rate), and the Core Web Vitals
#                 of real Chrome users (CrUX, through PageSpeed Insights) once
#                 Google has collected them. With --coverage it inspects every
#                 address of the sitemap (URL Inspection API, at most
#                 --coverage-limit addresses of the daily quota of 2000) and adds
#                 the index coverage by state and by section, the addresses with a
#                 problem, and the file coverage-<date>.tsv with the state of every
#                 address. Writes one Markdown file per day to the directory
#                 --output (data/production/website/search-console/ of the project
#                 directory) and resubmits the sitemap. Run it with the Python
#                 interpreter of the environment web/searchconsole.
# Dependencies:   google-api-python-client, google-auth (environment
#                 web/searchconsole), the service account key of Search Console
# Author:         Danaco Official
# Version:        0.1.13, 2026-12-18
# License:        see the LICENSE file or https://www.danaco-group.pl
#
# Usage: tools/website/search-console-report.py [--key PATH] --output DIRECTORY [--no-submit]
#        [--coverage] [--coverage-limit N] [--workers N] [--pagespeed-key PATH]
#   --pagespeed-key  file with an API key of PageSpeed Insights; without it the call goes
#                    with the service account of --key (OAuth, scope openid), whose
#                    project needs the PageSpeed Insights API enabled.
# Exit codes: 0 report written, 1 the API refused or could not be reached.

import argparse
import collections
import concurrent.futures
import datetime
import json
import pathlib
import sys
import threading
import urllib.parse
import urllib.request
from xml.etree import ElementTree

from google.auth.transport.requests import Request
from google.oauth2 import service_account
from googleapiclient.discovery import build
from googleapiclient.errors import HttpError

PROPERTY = 'sc-domain:danaco-group.pl'
SITE = 'https://nurt.danaco-group.pl'
SITEMAP = f'{SITE}/sitemap-index.xml'
FIELD_PAGES = ['/', '/docs/']
FIELD_METRICS = {
    'LARGEST_CONTENTFUL_PAINT_MS': ('LCP', 'ms', 2500),
    'INTERACTION_TO_NEXT_PAINT': ('INP', 'ms', 200),
    'CUMULATIVE_LAYOUT_SHIFT_SCORE': ('CLS', '', 10),
    'EXPERIMENTAL_TIME_TO_FIRST_BYTE': ('TTFB', 'ms', 800),
}
KEY_PAGES = ['/', '/pl/', '/product/', '/product/migration/', '/product/trash-and-undo/', '/docs/', '/docs/commands/find/', '/pl/docs/']
SITEMAP_NAMESPACE = {'sitemap': 'http://www.sitemaps.org/schemas/sitemap/0.9'}
# The daily quota of the URL Inspection API is 2000 addresses per property; the key pages
# of the report take a part of it.
COVERAGE_LIMIT = 1900
WORKERS = 4
INDEXED = 'Submitted and indexed'
# The states that the next crawl settles by itself: the address waits for Google.
WAITING = ('URL is unknown to Google', 'Discovered - currently not indexed')
PROBLEM_LIMIT = 50
COVERAGE_FIELDS = ['url', 'verdict', 'coverage', 'indexing', 'robots', 'fetch', 'last_crawl', 'google_canonical', 'user_canonical']


def table(rows, header):
    """Formats the rows as a Markdown table with the given header."""
    lines = ['| ' + ' | '.join(header) + ' |', '|' + '---|' * len(header)]
    lines += ['| ' + ' | '.join(str(cell) for cell in row) + ' |' for row in rows]
    return lines if rows else ['No data.']


def sitemap_urls(address):
    """Returns the addresses of a sitemap, following the sitemaps of a sitemap index."""
    with urllib.request.urlopen(address, timeout=60) as response:
        root = ElementTree.fromstring(response.read())
    if root.tag.endswith('sitemapindex'):
        urls = []
        for location in root.findall('sitemap:sitemap/sitemap:loc', SITEMAP_NAMESPACE):
            urls += sitemap_urls(location.text.strip())
        return urls
    return [location.text.strip() for location in root.findall('sitemap:url/sitemap:loc', SITEMAP_NAMESPACE)]


def inspection_row(url, result):
    """Returns the fields of COVERAGE_FIELDS of the index state of one address."""
    state = result.get('inspectionResult', {}).get('indexStatusResult', {})
    return {
        'url': url,
        'verdict': state.get('verdict', '-'),
        'coverage': state.get('coverageState', '-'),
        'indexing': state.get('indexingState', '-'),
        'robots': state.get('robotsTxtState', '-'),
        'fetch': state.get('pageFetchState', '-'),
        'last_crawl': state.get('lastCrawlTime', '-'),
        'google_canonical': state.get('googleCanonical', '-'),
        'user_canonical': state.get('userCanonical', '-'),
    }


def inspect_all(credentials, urls, workers):
    """Inspects every address with WORKERS threads; an address that the API refused has the coverage 'not inspected: <reason>'."""
    local = threading.local()
    stopped = threading.Event()

    def inspect(url):
        """Inspects one address with the API client of the thread."""
        if stopped.is_set():
            return {**dict.fromkeys(COVERAGE_FIELDS, '-'), 'url': url, 'coverage': 'not inspected: quota'}
        if not hasattr(local, 'api'):
            local.api = build('searchconsole', 'v1', credentials=credentials, cache_discovery=False)
        try:
            result = local.api.urlInspection().index().inspect(body={'inspectionUrl': url, 'siteUrl': PROPERTY}).execute()
        except (HttpError, OSError) as error:
            if 'quota' in str(error).lower() or '429' in str(error):
                stopped.set()
            return {**dict.fromkeys(COVERAGE_FIELDS, '-'), 'url': url, 'coverage': f'not inspected: {str(error)[:80]}'}
        return inspection_row(url, result)

    with concurrent.futures.ThreadPoolExecutor(max_workers=workers) as pool:
        return list(pool.map(inspect, urls))


def section_of(url):
    """Returns the section of an address: the language and the first part of the path."""
    path = url.replace(SITE, '').strip('/').split('/')
    language = 'pl' if path and path[0] == 'pl' else 'en'
    parts = path[1:] if language == 'pl' else path
    return f"{language} /{parts[0] + '/' if parts and parts[0] else ''}"


def coverage_report(rows, total):
    """Returns the lines of the section of the index coverage of the sitemap."""
    lines = ['', f'## Index coverage of the sitemap ({len(rows)} of {total} addresses)', '']
    states = collections.Counter(row['coverage'] for row in rows)
    lines += table([[state, count, f'{count / len(rows):.0%}'] for state, count in states.most_common()], ['Coverage', 'Addresses', 'Share'])
    lines += ['', '### Coverage by section', '']
    sections = collections.defaultdict(collections.Counter)
    for row in rows:
        sections[section_of(row['url'])]['indexed' if row['coverage'] == INDEXED else 'waiting' if row['coverage'] in WAITING else 'other'] += 1
    lines += table([[name, sum(counts.values()), counts['indexed'], counts['waiting'], counts['other']] for name, counts in sorted(sections.items())],
                   ['Section', 'Addresses', 'Indexed', 'Waiting for Google', 'Other state'])
    problems = [row for row in rows if row['coverage'] not in (INDEXED, *WAITING)
                or row['robots'] not in ('ALLOWED', 'ROBOTS_TXT_STATE_UNSPECIFIED', '-')
                or row['fetch'] not in ('SUCCESSFUL', 'PAGE_FETCH_STATE_UNSPECIFIED', '-')
                or (row['google_canonical'] not in ('-', row['url']) and row['user_canonical'] == row['url'])]
    lines += ['', '### Addresses with a problem', '', 'A state other than indexed or waiting, a robots or fetch failure, or a canonical that Google chose against the page.', '']
    lines += table([[row['url'].replace(SITE, ''), row['coverage'], row['robots'], row['fetch'], row['google_canonical'].replace(SITE, '')] for row in problems[:PROBLEM_LIMIT]],
                   ['Page', 'Coverage', 'Robots', 'Fetch', 'Google canonical'])
    return lines


def write_coverage(output, today, rows):
    """Writes the state of every inspected address to coverage-<date>.tsv and returns its path."""
    target = output / f'coverage-{today.isoformat()}.tsv'
    lines = ['\t'.join(COVERAGE_FIELDS)] + ['\t'.join(str(row[field]).replace('\t', ' ') for field in COVERAGE_FIELDS) for row in rows]
    target.write_text('\n'.join(lines) + '\n', encoding='utf-8')
    return target


def main():
    """Builds the weekly report of Google Search Console and writes it to the output file."""
    parser = argparse.ArgumentParser()
    parser.add_argument('--key', default='/etc/danaco/secrets/api/google-search-console.json')
    parser.add_argument('--output', required=True)
    parser.add_argument('--no-submit', action='store_true')
    parser.add_argument('--coverage', action='store_true')
    parser.add_argument('--coverage-limit', type=int, default=COVERAGE_LIMIT)
    parser.add_argument('--workers', type=int, default=WORKERS)
    parser.add_argument('--pagespeed-key')
    args = parser.parse_args()
    pagespeed_key = pathlib.Path(args.pagespeed_key).read_text(encoding='utf-8').strip() if args.pagespeed_key else None
    output = pathlib.Path(args.output)
    credentials = service_account.Credentials.from_service_account_file(args.key, scopes=['https://www.googleapis.com/auth/webmasters'])
    api = build('searchconsole', 'v1', credentials=credentials, cache_discovery=False)
    pagespeed_headers = {}
    if not pagespeed_key:
        pagespeed_credentials = service_account.Credentials.from_service_account_file(args.key, scopes=['openid'])
        pagespeed_credentials.refresh(Request())
        pagespeed_headers['Authorization'] = f'Bearer {pagespeed_credentials.token}'
    today = datetime.date.today()
    report = [f'# Search Console: {SITE}, {today.isoformat()}', '']

    if not args.no_submit:
        api.sitemaps().submit(siteUrl=PROPERTY, feedpath=SITEMAP).execute()
    sitemaps = [entry for entry in api.sitemaps().list(siteUrl=PROPERTY).execute().get('sitemap', []) if entry['path'].startswith(SITE)]
    report += ['## Sitemap', '']
    report += table([[entry['path'], entry.get('lastSubmitted', '-'), entry.get('lastDownloaded', '-'), entry.get('errors', '0'), entry.get('warnings', '0'),
                      ', '.join(f"{content['type']} {content.get('submitted', '?')}" for content in entry.get('contents', [])) or '-'] for entry in sitemaps],
                    ['Sitemap', 'Submitted', 'Downloaded', 'Errors', 'Warnings', 'Contents'])

    report += ['', '## Index state of the key pages', '']
    rows = []
    for path in KEY_PAGES:
        result = api.urlInspection().index().inspect(body={'inspectionUrl': SITE + path, 'siteUrl': PROPERTY}).execute()['inspectionResult']['indexStatusResult']
        rows.append([path, result.get('verdict', '-'), result.get('coverageState', '-'), result.get('lastCrawlTime', '-'), result.get('googleCanonical', '-')])
    report += table(rows, ['Page', 'Verdict', 'Coverage', 'Last crawl', 'Google canonical'])

    coverage = []
    if args.coverage:
        urls = sitemap_urls(SITEMAP)
        coverage = inspect_all(credentials, urls[:args.coverage_limit], args.workers)
        report += coverage_report(coverage, len(urls))

    end = today - datetime.timedelta(days=3)
    start = end - datetime.timedelta(days=27)
    page_filter = [{'filters': [{'dimension': 'page', 'operator': 'contains', 'expression': 'nurt.danaco-group.pl'}]}]

    def query(dimensions, limit):
        """Returns the rows of the search analytics for the given dimensions and row limit."""
        body = {'startDate': start.isoformat(), 'endDate': end.isoformat(), 'dimensions': dimensions, 'rowLimit': limit, 'dimensionFilterGroups': page_filter}
        return api.searchanalytics().query(siteUrl=PROPERTY, body=body).execute().get('rows', [])

    queries = query(['query'], 1000)
    pages = query(['page'], 1000)
    clicks = sum(row['clicks'] for row in pages)
    impressions = sum(row['impressions'] for row in pages)
    report += ['', f'## Traffic {start.isoformat()} to {end.isoformat()}', '', f'Clicks {int(clicks)}, impressions {int(impressions)}, pages with impressions {len(pages)}, queries {len(queries)}.', '']
    report += ['### Top queries', '']
    report += table([[row['keys'][0], int(row['impressions']), int(row['clicks']), f"{row['ctr']:.1%}", f"{row['position']:.1f}"] for row in sorted(queries, key=lambda row: -row['impressions'])[:25]],
                    ['Query', 'Impressions', 'Clicks', 'CTR', 'Position'])
    report += ['', '### Chances: queries on positions 8 to 20', '']
    report += table([[row['keys'][0], int(row['impressions']), f"{row['position']:.1f}"] for row in sorted(queries, key=lambda row: -row['impressions']) if 8 <= row['position'] <= 20][:25],
                    ['Query', 'Impressions', 'Position'])
    report += ['', '### Chances: pages with impressions and a click rate under 2 %', '']
    report += table([[row['keys'][0].replace(SITE, ''), int(row['impressions']), f"{row['ctr']:.1%}", f"{row['position']:.1f}"] for row in sorted(pages, key=lambda row: -row['impressions']) if row['impressions'] >= 50 and row['ctr'] < 0.02][:25],
                    ['Page', 'Impressions', 'CTR', 'Position'])

    report += ['', '## Core Web Vitals of real users (CrUX, 75th percentile, phones)', '']
    rows = []
    for path in FIELD_PAGES:
        parameters = {'url': SITE + path, 'strategy': 'mobile', 'category': 'performance'}
        if pagespeed_key:
            parameters['key'] = pagespeed_key
        query = urllib.parse.urlencode(parameters)
        try:
            pagespeed_request = urllib.request.Request(f'https://www.googleapis.com/pagespeedonline/v5/runPagespeed?{query}', headers=pagespeed_headers)
            with urllib.request.urlopen(pagespeed_request, timeout=150) as response:
                data = json.load(response)
        except Exception as error:
            via = 'API key' if pagespeed_key else 'service account'
            rows.append([path, f'not measured ({via}): {error}', '-', '-', '-', '-'])
            continue
        for scope, key in (('page', 'loadingExperience'), ('site', 'originLoadingExperience')):
            metrics = data.get(key, {}).get('metrics', {})
            if not metrics:
                rows.append([path, f'{scope}: no data yet', '-', '-', '-', '-'])
                continue
            cells = []
            for name, (label, unit, limit) in FIELD_METRICS.items():
                value = metrics.get(name, {}).get('percentile')
                shown = '-' if value is None else (f'{value / 100:.2f}' if label == 'CLS' else f'{value} {unit}')
                verdict = '' if value is None else (' good' if value <= limit else ' poor')
                cells.append(shown + verdict)
            rows.append([path, f"{scope}: {data[key].get('overall_category', '-')}", *cells])
    report += table(rows, ['Page', 'Scope and verdict', 'LCP', 'INP', 'CLS', 'TTFB'])

    output.mkdir(parents=True, exist_ok=True)
    target = output / f'{today.isoformat()}.md'
    header = [
        '<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->',
        '<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->',
        '<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->',
        '<!-- -->',
        f'<!-- Module:           data/production/website/search-console/{today.isoformat()}.md -->',
        f'<!-- Responsibility:   Report of Google Search Console for nurt.danaco-group.pl of {today.isoformat()}. -->',
        '<!-- Dependencies:     none -->',
        '<!-- Author:           Danaco Official -->',
        f'<!-- Version:          {today.isoformat()} -->',
        '<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->',
        '',
    ]
    footer = [
        '',
        '<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->',
        '<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->',
        '<!-- Support: support@danaco-group.pl -->',
    ]
    target.write_text('\n'.join(header + report + footer) + '\n', encoding='utf-8')
    print(target)
    if coverage:
        print(write_coverage(output, today, coverage))
    return 0


if __name__ == '__main__':
    try:
        sys.exit(main())
    except Exception as error:
        print(f'search-console-report: {error}', file=sys.stderr)
        sys.exit(1)

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
