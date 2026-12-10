#!/danaco-nexus/danaco-programs/web/searchconsole/srodowisko/bin/python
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
#                 Google has collected them. Writes one Markdown file per day to
#                 data/production/website/search-console/ of the project
#                 directory (or to --output) and resubmits the sitemap.
# Dependencies:   google-api-python-client, google-auth (environment
#                 web/searchconsole), the service account key of Search Console
# Author:         Danaco Official
# Version:        0.1.0, 2026-12-04
# License:        see the LICENSE file or https://www.danaco-group.pl
#
# Usage: tools/website/search-console-report.py [--key PATH] [--output DIRECTORY] [--no-submit]
# Exit codes: 0 report written, 1 the API refused or could not be reached.

import argparse
import datetime
import json
import pathlib
import sys
import urllib.parse
import urllib.request

from google.oauth2 import service_account
from googleapiclient.discovery import build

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
OUTPUT = pathlib.Path('/danaco-nexus/danaco-projects/danaco-nurt/data/production/website/search-console')


def table(rows, header):
    """Formats the rows as a Markdown table with the given header."""
    lines = ['| ' + ' | '.join(header) + ' |', '|' + '---|' * len(header)]
    lines += ['| ' + ' | '.join(str(cell) for cell in row) + ' |' for row in rows]
    return lines if rows else ['No data.']


def main():
    """Builds the weekly report of Google Search Console and writes it to the output file."""
    parser = argparse.ArgumentParser()
    parser.add_argument('--key', default='/etc/danaco/secrets/api/google-search-console.json')
    parser.add_argument('--output', default=str(OUTPUT))
    parser.add_argument('--no-submit', action='store_true')
    args = parser.parse_args()
    output = pathlib.Path(args.output)
    credentials = service_account.Credentials.from_service_account_file(args.key, scopes=['https://www.googleapis.com/auth/webmasters'])
    api = build('searchconsole', 'v1', credentials=credentials, cache_discovery=False)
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
        query = urllib.parse.urlencode({'url': SITE + path, 'strategy': 'mobile', 'category': 'performance'})
        try:
            with urllib.request.urlopen(f'https://www.googleapis.com/pagespeedonline/v5/runPagespeed?{query}', timeout=120) as response:
                data = json.load(response)
        except Exception as error:
            rows.append([path, f'not measured: {error}', '-', '-', '-', '-'])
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
