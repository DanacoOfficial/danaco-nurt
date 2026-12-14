#!/usr/bin/env python3
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tools/release/work_status.py
# Responsibility:   Rewrite the state columns of a release work list from git commits, worktrees and agent transcripts.
# Dependencies:     git
# Author:           Danaco Official
# Version:          0.1.10, 2026-12-09
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Keep the state of a release work list current without manual marking.

The work list is a Markdown file with a region between the markers
``<!-- work-status:start -->`` and ``<!-- work-status:end -->``. The region
holds one table with six columns: ID, state and title for the first agent,
then ID, state and title for the second agent. A row whose ID cell is empty
and whose title cell is bold (``**11. Topic**``) is a topic heading. Rows
whose ID cell is bold are status rows and are regenerated on every run.

The state of an item is derived only from facts:

* done (✅): a commit in ``BASE..REF`` for any scanned reference carries the
  trailer ``Item: <ID>`` (several IDs may be separated by commas);
* in progress (🔄): the open item that the newest JSONL transcript of the
  agent names last, or else the first open item in list order, while the
  agent was active within ``--idle`` minutes; an ID followed by ``(part)``
  in a trailer does not make the item done;
* paused (⏸): the same item when the agent was not active within ``--idle``;
* rejected (❌) and waiting for a decision (⏳): kept as written in the file
  until a commit names the item;
* to do (⬜): every other item.

The status rows show the last tool call of the agent with its time (read from
the newest JSONL transcript), the number of done items and the files changed
in the agent worktree and not yet committed.

Usage::

    work_status.py --list LIST.md --repo REPO --base COMMIT
        --agent 'Agent 1=WORKTREE=TRANSCRIPT' --agent 'Agent 2=WORKTREE=TRANSCRIPT'
        [--ref origin/release-0.1.10] [--idle 10] [--check]

TRANSCRIPT is a JSONL file or a directory; for a directory the most recently
modified ``*.jsonl`` file below it is used. ``--check`` prints the regenerated
region instead of writing the file. The exit code is 0 on success and 2 on an
invalid list or argument.
"""

from __future__ import annotations

import argparse
import datetime as dt
import json
import os
import re
import subprocess
import sys
from dataclasses import dataclass, field
from pathlib import Path

START = "<!-- work-status:start -->"
END = "<!-- work-status:end -->"
ITEM_ID = re.compile(r"^\d+\.\d+$")
TOPIC = re.compile(r"^\*\*(.+)\*\*$")
CALL_TIME = re.compile(r"^\d\d:\d\d UTC · ")
STATE_DONE, STATE_ACTIVE, STATE_PAUSED, STATE_TODO, STATE_REJECTED = "✅", "🔄", "⏸", "⬜", "❌"
STATE_WAITING = "⏳"
ITEM_MENTION = re.compile(r"(?<![\d.])(\d{1,2}\.\d{1,2})(?![\d.])")
KEPT_STATES = (STATE_REJECTED, STATE_WAITING)
TOOL_PREFIX = "mcp__Danaco__"
SUMMARY_CHARS = 90
TAIL_BYTES = 400_000


class ListError(Exception):
    """The work list does not have the expected structure."""


@dataclass
class Entry:
    """One cell group of the table: an item or a topic heading."""

    item_id: str
    state: str
    title: str


@dataclass
class Agent:
    """One agent column group and the sources of its activity."""

    label: str
    worktree: Path
    transcript: Path
    entries: list[Entry] = field(default_factory=list)


def git(repo: Path, *args: str) -> str:
    """Run git in REPO and return its standard output; an error yields an empty string."""
    result = subprocess.run(
        ["git", "-C", str(repo), *args],
        capture_output=True,
        text=True,
        check=False,
    )
    return result.stdout if result.returncode == 0 else ""


def split_row(line: str) -> list[str]:
    """Split a Markdown table row into trimmed cells."""
    body = line.strip()
    if body.startswith("|"):
        body = body[1:]
    if body.endswith("|"):
        body = body[:-1]
    return [cell.strip() for cell in re.split(r"(?<!\\)\|", body)]


def parse_region(lines: list[str], agents: list[Agent]) -> list[str]:
    """Fill the entries of AGENTS from the table rows and return the header rows."""
    header: list[str] = []
    for line in lines:
        if not line.lstrip().startswith("|"):
            continue
        cells = split_row(line)
        if len(cells) != 3 * len(agents):
            raise ListError(f"row with {len(cells)} cells, expected {3 * len(agents)}: {line.strip()}")
        if len(header) < 2:
            header.append(line.rstrip("\n"))
            continue
        for index, agent in enumerate(agents):
            item_id, state, title = cells[3 * index : 3 * index + 3]
            if item_id.startswith("**"):
                continue
            if ITEM_ID.match(item_id):
                agent.entries.append(Entry(item_id, state, title))
            elif not item_id and TOPIC.match(title):
                agent.entries.append(Entry("", "", title))
            elif item_id or state or title:
                raise ListError(f"unrecognised cell group: {item_id} | {state} | {title}")
    if len(header) < 2:
        raise ListError("table header missing")
    return header


def earlier(first: str, second: str) -> bool:
    """Return whether the ISO 8601 time FIRST is before SECOND, whatever their offsets."""
    return dt.datetime.fromisoformat(first) < dt.datetime.fromisoformat(second)


def done_items(repo: Path, base: str, refs: list[str]) -> dict[str, str]:
    """Return the item IDs that an Item trailer in BASE..REF names as done, with the commit time.

    An ID followed by "(part)" names a commit that does part of the item, so it
    does not make the item done.
    """
    found: dict[str, str] = {}
    for ref in refs:
        log = git(repo, "log", f"{base}..{ref}", "--format=%cI%x1f%(trailers:key=Item,valueonly,separator=%x2C)%x1e")
        for record in log.split("\x1e"):
            if "\x1f" not in record:
                continue
            when, _, ids = record.strip("\n").partition("\x1f")
            when = when.strip()
            for item_id in re.split(r"[,\s]+", re.sub(r"\S+\s*\(part\)", "", ids).strip()):
                if ITEM_ID.match(item_id) and (item_id not in found or earlier(when, found[item_id])):
                    found[item_id] = when
    return found


def newest_transcript(path: Path) -> Path | None:
    """Return PATH when it is a file, else the newest JSONL file below it."""
    if path.is_file():
        return path
    if not path.is_dir():
        return None
    candidates = [candidate for candidate in path.rglob("*.jsonl") if candidate.is_file()]
    return max(candidates, key=lambda candidate: candidate.stat().st_mtime, default=None)


def describe_call(name: str, arguments: dict) -> str:
    """Return a one-line description of a tool call."""
    name = name.removeprefix(TOOL_PREFIX)
    detail = ""
    for key in ("program", "command", "description", "file_path", "pattern", "task", "question"):
        value = arguments.get(key)
        if isinstance(value, str) and value.strip():
            detail = value.strip().splitlines()[0]
            break
    text = f"{name}: {detail}" if detail else name
    text = text.replace("|", "\\|").replace("`", "'")
    return text if len(text) <= SUMMARY_CHARS else text[: SUMMARY_CHARS - 1] + "…"


def load_record(raw: str) -> dict | None:
    """Return the JSON object of one transcript line, or None for a line that is not one."""
    try:
        record = json.loads(raw)
    except ValueError:
        record = None
    return record if isinstance(record, dict) else None


def record_time(record: dict) -> dt.datetime | None:
    """Return the timestamp of a transcript record."""
    stamp = record.get("timestamp")
    if not isinstance(stamp, str):
        return None
    return dt.datetime.fromisoformat(stamp.replace("Z", "+00:00"))


def record_call(record: dict) -> str | None:
    """Return the description of the last tool call of an assistant record."""
    message = record.get("message")
    content = message.get("content") if isinstance(message, dict) else None
    if record.get("type") != "assistant" or not isinstance(content, list):
        return None
    calls = [part for part in content if isinstance(part, dict) and part.get("type") == "tool_use"]
    if not calls:
        return None
    arguments = calls[-1].get("input")
    when = record_time(record)
    prefix = when.strftime("%H:%M UTC") + " · " if when else ""
    return prefix + describe_call(str(calls[-1].get("name", "")), arguments if isinstance(arguments, dict) else {})


def last_activity(transcript: Path | None) -> tuple[dt.datetime | None, str]:
    """Return the time of the last transcript record and the last tool call."""
    if transcript is None:
        return None, "brak zapisu sesji"
    with transcript.open("rb") as handle:
        size = handle.seek(0, os.SEEK_END)
        handle.seek(max(0, size - TAIL_BYTES))
        tail = handle.read().decode("utf-8", errors="replace").splitlines()
    records = [record for record in map(load_record, reversed(tail)) if record is not None]
    last_time = next((when for when in map(record_time, records) if when is not None), None)
    if last_time is None:
        last_time = dt.datetime.fromtimestamp(transcript.stat().st_mtime, dt.timezone.utc)
    last_call = next((call for call in map(record_call, records) if call is not None), "brak wywołań narzędzi")
    if not CALL_TIME.match(last_call):
        last_call = last_time.strftime("%H:%M UTC") + " · " + last_call
    return last_time, last_call


def record_texts(record: dict) -> list[str]:
    """Return the texts of an assistant record: its own text and the arguments of its tool calls."""
    message = record.get("message")
    content = message.get("content") if isinstance(message, dict) else None
    if record.get("type") != "assistant" or not isinstance(content, list):
        return []
    texts = []
    for part in content:
        if not isinstance(part, dict):
            continue
        if part.get("type") == "text":
            texts.append(str(part.get("text", "")))
        elif part.get("type") == "tool_use":
            texts.append(json.dumps(part.get("input"), ensure_ascii=False))
    return texts


def worked_item(transcript: Path | None, open_items: list[str]) -> str:
    """Return the open item that the newest assistant records of the transcript name, or an empty string.

    An item is named by its ID standing alone (not inside a version such as 0.1.10); the newest record
    that names an open item of the agent decides, so the item in work is shown even when the agent
    does not take the items in the order of the list.
    """
    if transcript is None or not open_items:
        return ""
    wanted = set(open_items)
    with transcript.open("rb") as handle:
        size = handle.seek(0, os.SEEK_END)
        handle.seek(max(0, size - TAIL_BYTES))
        tail = handle.read().decode("utf-8", errors="replace").splitlines()
    for record in filter(None, map(load_record, reversed(tail))):
        for text in reversed(record_texts(record)):
            for item_id in reversed(ITEM_MENTION.findall(text)):
                if item_id in wanted:
                    return item_id
    return ""


def changed_files(worktree: Path) -> list[str]:
    """Return the paths changed in WORKTREE and not committed."""
    status = git(worktree, "status", "--porcelain", "--untracked-files=normal")
    return [line[3:].strip() for line in status.splitlines() if len(line) > 3]


def changes_text(changed: list[str]) -> str:
    """Return the summary of the uncommitted files of an agent."""
    if not changed:
        return "niezatwierdzone pliki: 0"
    listed = ", ".join(f"'{path}'" for path in changed[:3])
    if len(changed) > 3:
        listed += f" i {len(changed) - 3} innych"
    return f"niezatwierdzone pliki: {len(changed)} ({listed})"


def activity_text(last_time: dt.datetime | None, now: dt.datetime, active: bool) -> str:
    """Return the activity label of an agent."""
    if last_time is None:
        return "brak aktywności"
    if active:
        return "pracuje"
    return f"⚠ bez aktywności od {int((now - last_time).total_seconds() // 60)} min"


def item_state(entry: Entry, done: dict[str, str], current: str, active: bool) -> str:
    """Return the state symbol of an item."""
    if entry.item_id in done:
        return STATE_DONE
    if entry.state in KEPT_STATES:
        return entry.state
    if entry.item_id == current:
        return STATE_ACTIVE if active else STATE_PAUSED
    return STATE_TODO


def agent_rows(agent: Agent, done: dict[str, str], now: dt.datetime, idle: int) -> list[tuple[str, str, str]]:
    """Return the status rows and the item rows of one agent."""
    transcript = newest_transcript(agent.transcript)
    last_time, last_call = last_activity(transcript)
    active = last_time is not None and (now - last_time).total_seconds() <= idle * 60
    items = [entry for entry in agent.entries if entry.item_id]
    open_items = [entry.item_id for entry in items if entry.item_id not in done and entry.state not in KEPT_STATES]
    current = worked_item(transcript, open_items) or (open_items[0] if open_items else "")
    changed = changed_files(agent.worktree)
    finished = sum(1 for entry in items if entry.item_id in done)
    rows = [
        ("**Teraz**", "", f"{activity_text(last_time, now, active)} · {last_call}"),
        ("**Postęp**", "", f"✅ {finished} / {len(items)} · bieżąca: {current or '—'}"),
        ("**Zmiany**", "", changes_text(changed)),
    ]
    for entry in agent.entries:
        if entry.item_id:
            rows.append((entry.item_id, item_state(entry, done, current, active), entry.title))
        else:
            rows.append(("", "", entry.title))
    return rows


def render(agents: list[Agent], header: list[str], done: dict[str, str], now: dt.datetime, idle: int) -> list[str]:
    """Return the regenerated table rows."""
    columns = [agent_rows(agent, done, now, idle) for agent in agents]
    height = max(len(rows) for rows in columns)
    output = list(header)
    for index in range(height):
        cells: list[str] = []
        for rows in columns:
            cells.extend(rows[index] if index < len(rows) else ("", "", ""))
        output.append("| " + " | ".join(cells) + " |")
    return output


def parse_agent(value: str) -> Agent:
    """Parse LABEL=WORKTREE=TRANSCRIPT."""
    parts = value.split("=", 2)
    if len(parts) != 3:
        raise argparse.ArgumentTypeError("expected LABEL=WORKTREE=TRANSCRIPT")
    return Agent(parts[0], Path(parts[1]), Path(parts[2]))


def main() -> int:
    """Regenerate the work list region; return the exit code."""
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--list", required=True, type=Path)
    parser.add_argument("--repo", required=True, type=Path)
    parser.add_argument("--base", required=True)
    parser.add_argument("--ref", action="append", default=[])
    parser.add_argument("--agent", action="append", required=True, type=parse_agent)
    parser.add_argument("--idle", type=int, default=10)
    parser.add_argument("--check", action="store_true")
    options = parser.parse_args()

    text = options.list.read_text(encoding="utf-8")
    if text.count(START) != 1 or text.count(END) != 1:
        print(f"{options.list}: markers {START} and {END} must occur once", file=sys.stderr)
        return 2
    head, rest = text.split(START, 1)
    region, tail = rest.split(END, 1)
    agents: list[Agent] = options.agent
    try:
        header = parse_region(region.splitlines(), agents)
    except ListError as error:
        print(f"{options.list}: {error}", file=sys.stderr)
        return 2

    refs = list(options.ref)
    for agent in agents:
        head_ref = git(agent.worktree, "rev-parse", "HEAD").strip()
        if head_ref:
            refs.append(head_ref)
    now = dt.datetime.now(dt.timezone.utc)
    moment = now.strftime('%Y-%m-%d %H:%M:%S UTC')
    code = 0
    try:
        rows = render(agents, header, done_items(options.repo, options.base, refs), now, options.idle)
        stamp = f"**Odświeżono: {moment}** (co 60 s). <sub>Stan z commitów (przyczepka Item), drzew roboczych i zapisów sesji agentów.</sub>"
        new_region = "\n" + stamp + "\n\n" + "\n".join(rows) + "\n"
    except Exception as error:  # every failure must be visible in the list itself
        print(f"{options.list}: {type(error).__name__}: {error}", file=sys.stderr)
        warning = f"**⚠ Odświeżenie wykazu nie powiodło się ({moment}): {type(error).__name__}: {error}. Tabela poniżej pochodzi z ostatniego udanego odświeżenia.**"
        kept = [line for line in region.splitlines() if line.lstrip().startswith("|")]
        new_region = "\n" + warning + "\n\n" + "\n".join(kept) + "\n"
        code = 1
    if options.check:
        print(new_region)
        return code
    updated = head + START + new_region + END + tail
    if updated != text:
        # Rewrite in place: a replaced file gets a new inode, and a viewer that
        # watches the open file stops seeing the refreshes after the first one.
        with options.list.open("r+", encoding="utf-8") as stream:
            stream.write(updated)
            stream.truncate()
    return code


if __name__ == "__main__":
    sys.exit(main())

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
