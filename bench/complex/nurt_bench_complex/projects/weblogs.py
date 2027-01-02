# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           bench/complex/nurt_bench_complex/projects/weblogs.py
# Responsibility:   Builder of generated web server and application logs with their ground truth.
# Dependencies:     nurt_bench_complex.rng, nurt_bench_complex.tree
# Author:           Danaco Official
# Version:          0.1.18, 2026-12-30
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Builder of generated web server and application logs.

``build(seed)`` returns the log files of three days and the records they were
written from, so the tasks can compute the expected answer of every question
from the same data the files hold. The logs use the documentation address
blocks of RFC 5737 and invented paths, so they contain no personal data.
"""

from __future__ import annotations

import json
from dataclasses import dataclass
from datetime import datetime, timedelta, timezone
from functools import lru_cache

from ..rng import Rng
from ..tree import Tree

DAYS = 3
PER_DAY = 7000
START = datetime(2026, 2, 3, tzinfo=timezone.utc)
PATHS = ["/", "/api/orders", "/api/orders/export", "/api/products", "/api/products/search", "/api/invoices", "/api/stock", "/login", "/healthz", "/static/app.js", "/static/app.css", "/admin/reports"]
PATH_WEIGHTS = [8, 20, 3, 18, 9, 7, 6, 5, 12, 6, 4, 2]
AGENTS = ["Mozilla/5.0", "curl/8.4.0", "python-requests/2.31", "okhttp/4.12"]
SERVICES = ["orders", "billing", "catalog", "gateway"]
MESSAGES = {
    "INFO": ["request handled", "cache refreshed", "job finished", "connection opened"],
    "WARN": ["slow query", "retrying request", "disk usage above 80 percent"],
    "ERROR": ["payment gateway timeout", "database connection lost", "invalid signature", "queue full"],
}
HOUR_WEIGHTS = [1, 1, 1, 1, 1, 2, 3, 5, 7, 8, 8, 8, 7, 7, 8, 8, 7, 6, 5, 4, 3, 2, 2, 1]


@dataclass(frozen=True)
class Hit:
    """One request of the access log."""

    when: datetime
    ip: str
    method: str
    path: str
    status: int
    size: int
    agent: str
    seconds: float


@dataclass(frozen=True)
class Event:
    """One line of the application log."""

    when: datetime
    level: str
    service: str
    message: str


def pick_weighted(rng: Rng, weights: list[int]) -> int:
    """Returns an index chosen with the given weights."""
    point = rng.below(sum(weights))
    for index, weight in enumerate(weights):
        if point < weight:
            return index
        point -= weight
    return len(weights) - 1


@lru_cache(maxsize=16)
def build_hits(seed: int) -> list[Hit]:
    """Builds the requests of all days, sorted by time; callers must not change the list."""
    rng = Rng.for_label(f"weblogs-hits-{seed}")
    pool = [f"203.0.113.{n}" for n in range(1, 120)] + [f"198.51.100.{n}" for n in range(1, 60)]
    incidents = {(rng.between(0, DAYS - 1), rng.between(8, 20)) for _ in range(2)}
    hits: list[Hit] = []
    for day in range(DAYS):
        for _ in range(PER_DAY):
            hour = pick_weighted(rng, HOUR_WEIGHTS)
            when = START + timedelta(days=day, hours=hour, seconds=rng.below(3600))
            incident = (day, hour) in incidents
            roll = rng.below(1000)
            if incident and roll < 250:
                status = rng.choice([500, 502, 503])
            elif roll < 860:
                status = 200
            elif roll < 890:
                status = 301
            elif roll < 960:
                status = 404
            else:
                status = rng.choice([500, 502, 503, 500])
            slow = rng.below(100) < 2
            seconds = rng.between(2000, 9000) / 1000 if slow else rng.between(4, 900) / 1000
            path = PATHS[pick_weighted(rng, PATH_WEIGHTS)]
            hits.append(Hit(when, rng.choice(pool), "POST" if path in ("/login",) or rng.below(12) == 0 else "GET", path, status, rng.between(200, 90000), rng.choice(AGENTS), seconds))
    hits.sort(key=lambda hit: (hit.when, hit.ip, hit.path))
    return hits


@lru_cache(maxsize=16)
def build_events(seed: int) -> list[Event]:
    """Builds the lines of the application log, sorted by time; callers must not change the list."""
    rng = Rng.for_label(f"weblogs-events-{seed}")
    events = []
    for day in range(DAYS):
        for _ in range(2500):
            level = rng.choice(["INFO"] * 12 + ["WARN"] * 3 + ["ERROR"])
            service = rng.choice(SERVICES)
            message = rng.choice(MESSAGES[level])
            if message == "payment gateway timeout":
                service = "billing" if rng.below(10) < 8 else "gateway"
            when = START + timedelta(days=day, seconds=rng.below(86400))
            events.append(Event(when, level, service, message))
    events.sort(key=lambda event: (event.when, event.service, event.message))
    return events


def access_line(hit: Hit) -> str:
    """Formats a request in the common log format with the time taken at the end."""
    stamp = hit.when.strftime("%d/%b/%Y:%H:%M:%S +0000")
    return f'{hit.ip} - - [{stamp}] "{hit.method} {hit.path} HTTP/1.1" {hit.status} {hit.size} "-" "{hit.agent}" {hit.seconds:.3f}'


def event_line(event: Event) -> str:
    """Formats an application event as a JSON line."""
    return json.dumps(
        {"ts": event.when.strftime("%Y-%m-%dT%H:%M:%SZ"), "level": event.level, "service": event.service, "msg": event.message},
        separators=(",", ":"),
    )


def build(seed: int) -> tuple[Tree, list[Hit], list[Event]]:
    """Builds the log files of a seed together with the records."""
    hits, events = build_hits(seed), build_events(seed)
    tree = Tree()
    for day in range(DAYS):
        date = (START + timedelta(days=day)).strftime("%Y-%m-%d")
        tree.put(f"logs/access-{date}.log", "".join(access_line(h) + "\n" for h in hits if h.when.strftime("%Y-%m-%d") == date))
        tree.put(f"logs/app-{date}.jsonl", "".join(event_line(e) + "\n" for e in events if e.when.strftime("%Y-%m-%d") == date))
    tree.put("logs/README.txt", "Logs of the shop front end. Times are UTC. The last field of an access log line is the time taken in seconds.\n")
    return tree, hits, events

# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
