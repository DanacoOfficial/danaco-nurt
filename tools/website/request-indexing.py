#!/usr/bin/env python3
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:         tools/website/request-indexing.py
# Responsibility: Asks Google to crawl the addresses of nurt.danaco-group.pl that are not
#                 indexed, through the Indexing API (notification URL_UPDATED), from the
#                 file coverage-<date>.tsv of tools/website/search-console-report.py
#                 --coverage (the file, or the directory whose newest coverage-*.tsv is
#                 read): the addresses unknown to Google first, then the discovered,
#                 then the crawled ones, the shallow paths before the deep ones. No more
#                 than --limit requests a day (the quota of the Indexing API is 200 and
#                 its day begins at midnight in the zone America/Los_Angeles; the requests
#                 of the state file of that day count, so a second run on the same day
#                 sends only the rest of the quota); an
#                 address asked for less than --repeat-days days ago waits. Every request
#                 is appended to the file --state, so the next run goes on where this one
#                 stopped. Google documents the Indexing API for pages of job postings and
#                 live streams; for other pages a request speeds up the crawl and does not
#                 guarantee the indexing. Run it with the Python interpreter of the
#                 environment web/searchconsole.
# Dependencies:   google-api-python-client, google-auth (environment web/searchconsole),
#                 the service account key of Search Console with the Indexing API enabled
# Author:         Danaco Official
# Version:        0.1.13, 2026-12-18
# License:        see the LICENSE file or https://www.danaco-group.pl
#
# Usage: tools/website/request-indexing.py --coverage FILE|DIRECTORY --state FILE [--key PATH]
#        [--limit N] [--repeat-days N] [--dry-run]
# Exit codes: 0 the requests were sent (or listed with --dry-run), 1 the API refused or
#             could not be reached before any request, 2 no coverage file was found.

import argparse
import datetime
import pathlib
import sys
import zoneinfo

from google.oauth2 import service_account
from googleapiclient.discovery import build
from googleapiclient.errors import HttpError

SITE = 'https://nurt.danaco-group.pl'
LIMIT = 200
REPEAT_DAYS = 14
# The day of the quota of the Indexing API.
QUOTA_ZONE = zoneinfo.ZoneInfo('America/Los_Angeles')
INDEXED = 'Submitted and indexed'
# The order of the requests: the address that Google does not know waits the longest.
PRIORITY = {
    'URL is unknown to Google': 0,
    'Discovered - currently not indexed': 1,
    'Crawled - currently not indexed': 2,
}
STATE_FIELDS = ['time', 'url', 'coverage', 'result']


def read_tsv(path):
    """Returns the rows of a file of tab-separated values with a header line as dictionaries."""
    if not path.exists():
        return []
    lines = path.read_text(encoding='utf-8').splitlines()
    if not lines:
        return []
    header = lines[0].split('\t')
    return [dict(zip(header, line.split('\t'))) for line in lines[1:] if line]


def coverage_file(path):
    """Returns the file itself, or the newest coverage-<date>.tsv of a directory (None when it has none)."""
    if not path.is_dir():
        return path
    files = sorted(path.glob('coverage-*.tsv'))
    return files[-1] if files else None


def sent_today(state, now):
    """Returns the number of the requests of the state file sent on the day of the quota of now."""
    day = now.astimezone(QUOTA_ZONE).date()
    return sum(1 for row in state
               if row.get('result') == 'sent' and datetime.datetime.fromisoformat(row['time']).astimezone(QUOTA_ZONE).date() == day)


def candidates(coverage, state, now, repeat_days):
    """Returns the not indexed addresses of the site in the order of the requests, without the recently asked ones."""
    recent = {row['url'] for row in state
              if row.get('result') == 'sent' and now - datetime.datetime.fromisoformat(row['time']) < datetime.timedelta(days=repeat_days)}
    rows = [row for row in coverage
            if row['url'].startswith(SITE) and row['coverage'] != INDEXED and not row['coverage'].startswith('not inspected') and row['url'] not in recent]
    return sorted(rows, key=lambda row: (PRIORITY.get(row['coverage'], 3), row['url'].count('/'), row['url']))


def append_state(path, rows):
    """Appends the requests to the state file, with the header line when the file is new."""
    new = not path.exists() or path.stat().st_size == 0
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open('a', encoding='utf-8') as handle:
        if new:
            handle.write('\t'.join(STATE_FIELDS) + '\n')
        for row in rows:
            handle.write('\t'.join(row[field] for field in STATE_FIELDS) + '\n')


def main():
    """Sends the requests of the day and returns the exit code."""
    parser = argparse.ArgumentParser()
    parser.add_argument('--key', default='/etc/danaco/secrets/api/google-search-console.json')
    parser.add_argument('--coverage', required=True)
    parser.add_argument('--state', required=True)
    parser.add_argument('--limit', type=int, default=LIMIT)
    parser.add_argument('--repeat-days', type=int, default=REPEAT_DAYS)
    parser.add_argument('--dry-run', action='store_true')
    args = parser.parse_args()
    now = datetime.datetime.now(datetime.timezone.utc)
    state_path = pathlib.Path(args.state)
    source = coverage_file(pathlib.Path(args.coverage))
    if source is None or not source.exists():
        print(f'request-indexing: no coverage file in {args.coverage}', file=sys.stderr)
        return 2
    state = read_tsv(state_path)
    queue = candidates(read_tsv(source), state, now, args.repeat_days)
    budget = max(args.limit - sent_today(state, now), 0)
    chosen = queue[:budget]
    if not chosen:
        print(f'request-indexing: {source.name}: nothing to send now ({len(queue)} addresses wait, {budget} requests left today)')
        return 0
    if args.dry_run:
        for row in chosen:
            print(f"{row['coverage']}\t{row['url']}")
        print(f'request-indexing: {len(chosen)} of {len(queue)} addresses would be asked for', file=sys.stderr)
        return 0
    credentials = service_account.Credentials.from_service_account_file(args.key, scopes=['https://www.googleapis.com/auth/indexing'])
    api = build('indexing', 'v3', credentials=credentials, cache_discovery=False)
    sent = []
    stop = None
    for row in chosen:
        try:
            api.urlNotifications().publish(body={'url': row['url'], 'type': 'URL_UPDATED'}).execute()
        except HttpError as error:
            stop = error
            break
        sent.append({'time': now.isoformat(timespec='seconds'), 'url': row['url'], 'coverage': row['coverage'], 'result': 'sent'})
    append_state(state_path, sent)
    print(f'request-indexing: {source.name}: {len(sent)} of {len(queue)} addresses asked for; {len(queue) - len(sent)} wait for the next run')
    if stop is not None:
        print(f'request-indexing: the API stopped the run: {str(stop)[:200]}', file=sys.stderr)
        return 1 if not sent else 0
    return 0


if __name__ == '__main__':
    sys.exit(main())

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
