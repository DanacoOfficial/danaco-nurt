<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           deploy/README.md -->
<!-- Responsibility:   Documents the release recipe of the Danaco Nurt website. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.13, 2026-12-18 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Deployment

This directory holds the recipe by which `danaco-release` builds and releases
the website `https://nurt.danaco-group.pl/` on the deployment server.

| Path | Content |
|---|---|
| `release.conf` | the recipe: the element `website`, the build script, the reader `caddy`, the health address of production |
| `steps/build-website` | builds `website/` of a commit (`npm ci`, `npm run build`, `npm run check`) and writes `dist/` and the file `RELEASE` to the release directory |

## Commands

Run in the project directory of the deployment server:

```sh
sudo danaco-release build website            # release of origin/main in releases/website/
sudo danaco-release preview website          # staging := the newest release
sudo danaco-release promote website          # production := the release of staging
sudo danaco-release rollback website         # swaps current and previous of production
danaco-release status website
```

A release is built from a commit pushed to GitHub, never from a working tree.
The identifier is `<YYYYMMDD-HHMMSS>-<commit>`. Production serves
`environments/production/website/current`; the pointer changes in one atomic
rename, so a promotion and a rollback need no reload of the web server.

The retention keeps the 3 newest releases, the releases that `current` and
`previous` point to, and, when none of the 3 is older than 7 days, the newest
release older than 7 days.

The reports of the search index are written by
`tools/website/search-console-report.py` to
`data/production/website/search-console/` of the project directory. With
`--coverage` the report inspects every address of the sitemap (no more than
1900 a day, the URL Inspection API allows 2000) and adds the coverage by state
and by section, the addresses with a problem and the file
`coverage-<date>.tsv` with the state of every address. The Core Web Vitals
come from PageSpeed Insights through the same service account (OAuth, scope
`openid`; the PageSpeed Insights API is enabled in its project);
`--pagespeed-key FILE` gives an API key instead.

`tools/website/request-indexing.py --coverage coverage-<date>.tsv --state
indexing-requests.tsv` (or `--coverage` with the directory of the reports,
which reads its newest `coverage-*.tsv`) asks Google, through the Indexing API, to crawl the
addresses that are not indexed: the unknown ones first, then the discovered
and the crawled ones, no more than 200 a day (the quota of the API, whose day
begins at midnight in the zone America/Los_Angeles; the requests already sent
on that day count, so a second run sends only the rest), an address again
after 14 days at the earliest. The state file records every request, so a
daily run goes on where the last one stopped. Google documents
the Indexing API for pages of job postings and live streams; for other pages
a request speeds up the crawl and does not guarantee the indexing.

The host of the release runs both programs after every publication, in the
order `search-console-report.py --coverage`, then `request-indexing.py`, and
once a day after that, until every address of the sitemap is indexed; nobody
runs them by hand.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
