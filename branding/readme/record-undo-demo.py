#!/usr/bin/env python3
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           branding/readme/record-undo-demo.py
# Responsibility:   Records the undo animation of README.md from a real nurt executable.
# Dependencies:     Python 3 (standard library), rsvg-convert, gifski
# Author:           Danaco Official
# Version:          0.1.10, 2026-12-07
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Records branding/readme/undo.gif.

The script creates a scratch directory with the file app.conf, runs the
commands shown in the animation with the given nurt executable and captures
their standard output. Each frame of the animation is an SVG image of a
terminal window that contains the commands and the captured output; the frames
are converted to PNG with rsvg-convert and encoded as GIF with gifski.

The only change made to the captured output is the replacement of the scratch
directory by /home/user/demo, so that the animation does not depend on the
directory of the machine that recorded it.

Usage:
    record-undo-demo.py --nurt PATH --work DIR --out FILE [--transcript]

With --transcript the script prints the captured output and does not render.
"""

import argparse
import os
import shutil
import subprocess
import sys
from xml.sax.saxutils import escape

DISPLAY_DIR = "/home/user/demo"
CONFIG_TEXT = "mode = production\nretries = 3\nlog_level = info\n"

COLUMNS = 92
ROWS = 25
CHAR_WIDTH = 9.03
LINE_HEIGHT = 20
FONT_SIZE = 15
PAD_X = 18
TITLE_HEIGHT = 34
PAD_Y = 14
FPS = 10
CHARS_PER_FRAME = 5

COLOR_GROUND = "#0B0C0E"
COLOR_TITLE = "#15171A"
COLOR_TEXT = "#DDE1E6"
COLOR_CAPTION = "#7C8390"
COLOR_ACCENT = "#C9A15A"
COLOR_PIPE = "#4FD1F5"
COLOR_REMOVED = "#E5736B"
COLOR_ADDED = "#7FCB8B"

FONT_FAMILY = "DejaVu Sans Mono, Liberation Mono, monospace"


def run_nurt(nurt, work, words):
    """Runs nurt with the words of a program and returns the standard output."""
    env = dict(os.environ)
    env["XDG_STATE_HOME"] = os.path.join(work, "state")
    env["XDG_CONFIG_HOME"] = os.path.join(work, "config")
    env["NO_COLOR"] = "1"
    result = subprocess.run(
        [nurt] + words, cwd=work, env=env, capture_output=True, text=True, check=False
    )
    if result.returncode != 0:
        sys.stderr.write(result.stderr)
        raise SystemExit("nurt failed: " + " ".join(words))
    return result.stdout.replace(os.path.join(work, "files"), DISPLAY_DIR)


def operation_id(text):
    """Returns the operation identifier that follows the word undo in a report."""
    words = text.split()
    return words[words.index("undo") + 1]


def capture(nurt, work):
    """Runs the commands of the animation and returns [(command, output)]."""
    files = os.path.join(work, "files")
    os.makedirs(files, exist_ok=True)
    os.makedirs(os.path.join(work, "state"), exist_ok=True)
    path = os.path.join(files, "app.conf")
    with open(path, "w", encoding="utf-8", newline="\n") as handle:
        handle.write(CONFIG_TEXT)
    shown = DISPLAY_DIR + "/app.conf"
    quoted = '"' + path + '"'
    steps = []

    out = run_nurt(nurt, work, ["read", quoted])
    steps.append(('nurt read "%s"' % shown, out))

    out = run_nurt(
        nurt, work, ["replace", '"mode = production"', '"mode = staging"', "in:", quoted]
    )
    steps.append(
        ('nurt replace "mode = production" "mode = staging" in: "%s"' % shown, out)
    )
    ident = operation_id(out.splitlines()[0])

    out = run_nurt(nurt, work, ["history", "limit:", "3"])
    if ident not in out:
        raise SystemExit("the history does not list the operation " + ident)
    steps.append(("nurt history limit: 3", out))

    out = run_nurt(nurt, work, ["undo", ident])
    steps.append(("nurt undo " + ident, out))

    out = run_nurt(nurt, work, ["read", quoted])
    steps.append(('nurt read "%s"' % shown, out))
    return steps


def clip(line):
    """Clips the line to the width of the screen."""
    line = line.rstrip()
    if len(line) > COLUMNS:
        return line[: COLUMNS - 1] + "~"
    return line


def output_lines(output):
    """Returns the lines of the output."""
    lines = []
    for raw in output.splitlines():
        if raw.strip():
            lines.append(clip(raw))
    return lines


def style_of(line):
    """Returns the style of the line."""
    stripped = line.lstrip()
    if stripped.startswith("- "):
        return COLOR_REMOVED
    if stripped.startswith("+ "):
        return COLOR_ADDED
    if line.startswith("OK "):
        return COLOR_ACCENT
    return COLOR_TEXT


def frame_svg(lines):
    """Returns the SVG of one frame; lines is a list of (text, color, bold)."""
    width = int(COLUMNS * CHAR_WIDTH + 2 * PAD_X)
    height = TITLE_HEIGHT + PAD_Y * 2 + ROWS * LINE_HEIGHT
    parts = [
        '<svg xmlns="http://www.w3.org/2000/svg" width="%d" height="%d" '
        'viewBox="0 0 %d %d">' % (width, height, width, height),
        '<rect width="%d" height="%d" rx="8" fill="%s"/>' % (width, height, COLOR_GROUND),
        '<path d="M0 8a8 8 0 0 1 8-8h%da8 8 0 0 1 8 8v%dH0z" fill="%s"/>'
        % (width - 16, TITLE_HEIGHT - 8, COLOR_TITLE),
        '<circle cx="20" cy="17" r="5" fill="%s"/>' % COLOR_CAPTION,
        '<circle cx="38" cy="17" r="5" fill="%s"/>' % COLOR_CAPTION,
        '<circle cx="56" cy="17" r="5" fill="%s"/>' % COLOR_CAPTION,
        '<text x="%d" y="22" font-family="%s" font-size="13" fill="%s" '
        'text-anchor="middle">nurt 0.1.8</text>'
        % (width // 2, FONT_FAMILY, COLOR_CAPTION),
    ]
    visible = lines[-ROWS:]
    for index, (text, color, bold) in enumerate(visible):
        y = TITLE_HEIGHT + PAD_Y + (index + 1) * LINE_HEIGHT - 5
        weight = ' font-weight="bold"' if bold else ""
        parts.append(
            '<text x="%d" y="%d" font-family="%s" font-size="%d" fill="%s"%s '
            'xml:space="preserve">%s</text>'
            % (PAD_X, y, FONT_FAMILY, FONT_SIZE, color, weight, escape(text))
        )
    parts.append("</svg>")
    return "\n".join(parts)


def prompt_line(command, shown, cursor):
    """Returns the lines of a prompt with the first shown characters typed."""
    text = "$ " + command[:shown] + ("_" if cursor else "")
    return (text, COLOR_TEXT, False)


def build_timeline(steps):
    """Returns a list of (lines, hold) pairs; hold is the number of frames."""
    timeline = []
    screen = []
    for number, (command, output) in enumerate(steps):
        if number == 0:
            timeline.append((screen + [prompt_line("", 0, True)], 8))
        shown = 0
        while shown < len(command):
            shown = min(len(command), shown + CHARS_PER_FRAME)
            timeline.append((screen + [prompt_line(command, shown, True)], 1))
        timeline.append((screen + [prompt_line(command, len(command), True)], 5))
        screen = screen + [prompt_line(command, len(command), False)]
        for line in output_lines(output):
            screen = screen + [(line, style_of(line), line.startswith("OK "))]
        hold = 20 if number in (1, 3) else 12
        if number == len(steps) - 1:
            hold = 25
        timeline.append((screen + [prompt_line("", 0, True)], hold))
    return timeline


def render(timeline, directory, out_path):
    """Renders the frames of the timeline to the file."""
    frames = os.path.join(directory, "frames")
    os.makedirs(frames, exist_ok=True)
    sequence = []
    for index, (lines, hold) in enumerate(timeline):
        svg_path = os.path.join(frames, "f%04d.svg" % index)
        png_path = os.path.join(frames, "f%04d.png" % index)
        with open(svg_path, "w", encoding="utf-8") as handle:
            handle.write(frame_svg(lines))
        subprocess.run(["rsvg-convert", "-o", png_path, svg_path], check=True)
        sequence.extend([png_path] * hold)
    command = ["gifski", "--quiet", "--no-sort", "--fps", str(FPS), "-Q", "80", "-o", out_path]
    subprocess.run(command + sequence, check=True)
    return len(sequence)


def main():
    """Records the animation of the undo demonstration."""
    parser = argparse.ArgumentParser(description="Records branding/readme/undo.gif.")
    parser.add_argument("--nurt", required=True, help="path of the nurt executable")
    parser.add_argument("--work", required=True, help="scratch directory (recreated)")
    parser.add_argument("--out", required=True, help="path of the GIF file")
    parser.add_argument("--transcript", action="store_true", help="print the captured output only")
    args = parser.parse_args()

    work = os.path.abspath(args.work)
    if os.path.exists(work):
        shutil.rmtree(work)
    os.makedirs(work)
    steps = capture(args.nurt, work)
    if args.transcript:
        for command, output in steps:
            print("$ " + command)
            print(output, end="")
        return
    count = render(build_timeline(steps), work, os.path.abspath(args.out))
    print("frames: %d, duration: %.1f s" % (count, count / FPS))


if __name__ == "__main__":
    main()

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
