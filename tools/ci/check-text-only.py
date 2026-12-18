#!/usr/bin/env python3
# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tools/ci/check-text-only.py
# Responsibility:   Checks that a hotfix into main changes only comments, file headers and the prose of Markdown files, which no build, test or release reads.
# Dependencies:     git
# Author:           Danaco Official
# Version:          0.1.13, 2026-12-18
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Check that a hotfix changes only text that no build, test or release reads.

A hotfix is a pull request from a branch hotfix/<topic> into main. It does not wait
for a release and skips the full check, so it may change only what cannot break the
compilation, the tests or the release that comes later. The script reads the change
`git diff BASE...HEAD` (from the merge base) and accepts it when every changed file:

  - is modified: no file is added, deleted or renamed, the mode stays, and the file
    is a regular UTF-8 text file, neither a link nor a submodule;
  - lies outside the protected paths (PROTECTED: what runs the check, the inputs of
    the generated documentation and of the website, the changelog, the test data,
    the lock files) and, for a Markdown file, is not named by its path in a source
    file of the repository (`include_str!`, a path in a script or a test);
  - is a code file of a known kind whose code stays as it was: the lines without the
    comments, together with every line that starts inside a string, a heredoc or a
    YAML block scalar, are equal before and after. Only comments, file headers,
    trailing comments and blank lines change. A comment that a tool reads counts as
    code: a shebang, a coding line, a type or lint directive, `#requires`, a Go
    directive, a Rust doc comment (`///`, `//!`, `/** */`, `/*! */`);
  - or is a Markdown file whose changed lines are prose: no line of a heading, a
    code fence or code block, the front matter, an HTML or component line, an image
    or a link definition changes, and the targets of the links of the file stay.

A hotfix changes no more than MAXIMUM_FILES files and MAXIMUM_LINES lines. The check
reads only the changed files and runs in milliseconds.

Usage: tools/ci/check-text-only.py <base> <head>
Example: tools/ci/check-text-only.py origin/main origin/hotfix/readme-version

The exit code is 0 when the change is a hotfix, 1 when it is not (every problem is
printed as `path:line: reason`), and 2 on a usage error or a failed git command.
"""

import re
import subprocess
import sys
from collections import Counter
from fnmatch import fnmatch

MAXIMUM_FILES = 50
MAXIMUM_LINES = 500
# Paths that a hotfix never changes: what runs or checks the hotfix, the inputs of the
# generated documentation and of the website, the files of the release, the test data
# and the lock files.
PROTECTED = (
    ".github/*",
    ".githooks/*",
    ".cargo/*",
    ".config/*",
    "tools/ci/check-text-only.py",
    "CHANGELOG.md",
    "CONTRIBUTING.md",
    "website/*",
    "spec/*",
    "docs/cli/*",
    "docs/commands/*",
    "docs/site/*",
    "docs/cheatsheets/*",
    "tests/*",
    "*/corpus/*",
    "*/golden/*",
    "*/fixtures/*",
    "*/data/*",
    "*/testdata/*",
    "*/snapshots/*",
    "*.snap",
    "third_party/*",
    "*/third_party/*",
    "*/node_modules/*",
    "*.lock",
    "package-lock.json",
    "go.sum",
)
HASH_LANGUAGES = {
    ".py": "python",
    ".sh": "shell",
    ".bash": "shell",
    ".ps1": "powershell",
    ".psm1": "powershell",
    ".toml": "toml",
    ".yml": "yaml",
    ".yaml": "yaml",
}
SLASH_LANGUAGES = {
    ".rs": "rust",
    ".js": "js",
    ".mjs": "js",
    ".cjs": "js",
    ".ts": "js",
    ".tsx": "js",
    ".jsx": "js",
    ".go": "go",
    ".c": "c",
    ".h": "c",
    ".cc": "c",
    ".cpp": "c",
    ".hpp": "c",
    ".cs": "c",
    ".java": "c",
    ".kt": "c",
    ".swift": "c",
}
MARKDOWN = (".md",)
# Source files searched for the path of a changed Markdown file.
SOURCE_PATTERNS = ("*.rs", "*.py", "*.sh", "*.ps1", "*.mjs", "*.js", "*.ts", "*.toml", "*.json", "*.yml", "*.yaml")
# Files that name Markdown files only to rule the numbering of the versions.
NAMING_EXCEPTIONS = ("tools/release/bump_version.py", "packaging/tests/test_bump_version.py")
# Comments that a tool reads; they count as code.
DIRECTIVE = re.compile(
    r"""^(?:
        \#!
      | \#\s*-\*-
      | \#\s*(?:type|noqa|pylint|mypy|pyright|ruff|fmt|pragma|isort|nosec|shellcheck|yamllint|requires)\b
      | \#:schema
      | //\s*(?:go:|\+build|nolint|export\b|line\s|@ts-|eslint|prettier-ignore|biome-ignore|deno-|istanbul|c8\b|jshint|global\b|\#)
      | ///\s*<reference
      | /\*\s*(?:eslint|istanbul|c8\b|global\b|@ts-|prettier|webpack)
    )""",
    re.VERBOSE | re.IGNORECASE,
)
RUST_DOC = re.compile(r"^(?:///(?!/)|//!|/\*\*(?![*/])|/\*!)")
HEREDOC = re.compile(r"(?<!<)<<(-?)\s*(['\"]?)([A-Za-z_][A-Za-z0-9_]*)\2")
RUST_CHAR = re.compile(r"'(?:\\u\{[0-9A-Fa-f]+\}|\\.|[^\\'])'")
RUST_RAW = re.compile(r"b?r(#*)\"")
YAML_BLOCK = re.compile(r"(?::|^\s*-)\s*[|>][-+0-9]*$")
LINK_TARGET = re.compile(r"\]\(([^)\s]*)")
MARKDOWN_LINK_DEFINITION = re.compile(r"^\s{0,3}\[[^\]]+\]:")
MARKDOWN_HEADING = re.compile(r"^\s{0,3}#{1,6}(?:\s|$)")
MARKDOWN_FENCE = re.compile(r"^\s*(```|~~~)")
MARKDOWN_COMMENT_LINE = re.compile(r"^\s*<!--.*-->\s*$")
HUNK = re.compile(r"^@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@")
# The mark of a line that starts inside a string: the whole line counts as code.
STRING_LINE = "\0string\0"


class GitError(Exception):
    """A git command that failed."""


def git(*arguments):
    """Return the standard output of a git command as bytes."""
    done = subprocess.run(["git", *arguments], capture_output=True, check=False)
    if done.returncode != 0:
        raise GitError(f"git {' '.join(arguments)}: {done.stderr.decode('utf-8', 'replace').strip()}")
    return done.stdout


def changed_files(base, head):
    """Return (old mode, new mode, status, path) of every file of the change."""
    output = git("diff", "--raw", "-z", "--no-renames", "--no-ext-diff", f"{base}...{head}")
    parts = output.decode("utf-8", "surrogateescape").split("\0")
    files = []
    index = 0
    while index + 1 < len(parts) and parts[index]:
        fields = parts[index].lstrip(":").split()
        files.append((fields[0], fields[1], fields[4], parts[index + 1]))
        index += 2
    return files


def file_text(revision, path):
    """Return the text of a file at a revision, or None for a binary or non-UTF-8 file."""
    data = git("show", f"{revision}:{path}")
    if b"\0" in data:
        return None
    try:
        return data.decode("utf-8")
    except UnicodeDecodeError:
        return None


def changed_lines(base, head, path):
    """Return the numbers of the removed lines (old file) and of the added lines (new file)."""
    output = git("diff", "-U0", "--no-color", "--no-ext-diff", f"{base}...{head}", "--", path)
    removed, added = [], []
    for line in output.decode("utf-8", "replace").splitlines():
        match = HUNK.match(line)
        if not match:
            continue
        old_start, old_count = int(match.group(1)), int(match.group(2) or "1")
        new_start, new_count = int(match.group(3)), int(match.group(4) or "1")
        removed.extend(range(old_start, old_start + old_count))
        added.extend(range(new_start, new_start + new_count))
    return removed, added


def comment_is_code(language, comment):
    """Return True for a comment that a tool reads: a shebang, a directive, a Rust doc comment."""
    return bool(DIRECTIVE.match(comment) or (language == "rust" and RUST_DOC.match(comment)))


def starts_comment(language, line, index):
    """Return True when the character # at INDEX starts a comment of the language."""
    if language in ("python", "toml"):
        return True
    if language == "yaml":
        return index == 0 or line[index - 1] in " \t"
    return index == 0 or line[index - 1] in " \t;&|()"


def has_escapes(language, quote):
    """Return True when a backslash escapes the next character in a string of the language."""
    if language == "powershell":
        return False
    return not (language in ("shell", "toml", "yaml") and quote in ("'", "'''"))


def split_hash(language, lines):
    """Return the code of every line of a language with # comments.

    The code of a line is the line without its comment; a line that starts inside a
    string, a heredoc or a YAML block scalar is STRING_LINE followed by the whole line.
    """
    result = []
    quote = None
    heredocs = []
    in_block_comment = False
    block_indent = None
    for line in lines:
        if heredocs:
            result.append(STRING_LINE + line)
            strip_tabs, word = heredocs[0]
            if (line.lstrip("\t") if strip_tabs else line) == word:
                heredocs.pop(0)
            continue
        if block_indent is not None:
            if not line.strip() or len(line) - len(line.lstrip(" ")) > block_indent:
                result.append(STRING_LINE + line)
                continue
            block_indent = None
        starts_inside = quote is not None
        code = []
        index = 0
        while index < len(line):
            character = line[index]
            if in_block_comment:
                end = line.find("#>", index)
                if end < 0:
                    break
                in_block_comment = False
                index = end + 2
                continue
            if quote in ('@"', "@'"):
                if index == 0 and line.startswith(quote[::-1]):
                    quote = None
                    code.append(line[:2])
                    index = 2
                    continue
                code.append(line[index:])
                break
            if quote is not None:
                if character == "\\" and has_escapes(language, quote):
                    code.append(line[index:index + 2])
                    index += 2
                    continue
                if line.startswith(quote, index):
                    code.append(quote)
                    index += len(quote)
                    quote = None
                    continue
                code.append(character)
                index += 1
                continue
            if language == "powershell" and line.startswith("<#", index):
                in_block_comment = True
                index += 2
                continue
            if character == "#" and starts_comment(language, line, index):
                comment = line[index:]
                if comment_is_code(language, comment):
                    code.append(comment)
                break
            if language in ("python", "toml") and line.startswith(('"""', "'''"), index):
                quote = line[index:index + 3]
                code.append(quote)
                index += 3
                continue
            if language == "powershell" and line.startswith(('@"', "@'"), index) and not line[index + 2:].strip():
                quote = line[index:index + 2]
                code.append(line[index:])
                break
            if character in "\"'" and not (language == "shell" and index > 0 and line[index - 1] == "\\"):
                quote = character
                code.append(character)
                index += 1
                continue
            code.append(character)
            index += 1
        text = "".join(code).rstrip()
        result.append(STRING_LINE + line if starts_inside else text)
        if quote in ('"', "'") and language in ("python", "toml", "yaml"):
            quote = None
        if language == "shell" and quote is None and not starts_inside:
            for match in HEREDOC.finditer(text):
                heredocs.append((match.group(1) == "-", match.group(3)))
        if language == "yaml" and not starts_inside and YAML_BLOCK.search(text):
            block_indent = len(line) - len(line.lstrip(" "))
    return result


def split_slash(language, lines):
    """Return the code of every line of a language with // and /* */ comments.

    The code of a line is the line without its comments; a line that starts inside a
    string is STRING_LINE followed by the whole line.
    """
    result = []
    state = None
    closing = None
    for line in lines:
        starts_inside = state in ("string", "raw", "template")
        code = []
        index = 0
        while index < len(line):
            character = line[index]
            if state in ("block", "doc"):
                end = line.find("*/", index)
                stop = len(line) if end < 0 else end + 2
                if state == "doc":
                    code.append(line[index:stop])
                index = stop
                if end >= 0:
                    state = None
                continue
            if state is not None:
                if character == "\\" and state != "raw":
                    code.append(line[index:index + 2])
                    index += 2
                    continue
                if line.startswith(closing, index):
                    code.append(closing)
                    index += len(closing)
                    state = None
                    continue
                code.append(character)
                index += 1
                continue
            if line.startswith("//", index):
                comment = line[index:]
                if comment_is_code(language, comment):
                    code.append(comment)
                break
            if line.startswith("/*", index):
                state = "doc" if comment_is_code(language, line[index:]) else "block"
                if state == "doc":
                    code.append("/*")
                index += 2
                continue
            if language == "rust":
                raw = RUST_RAW.match(line, index)
                if raw and (index == 0 or not (line[index - 1].isalnum() or line[index - 1] == "_")):
                    state, closing = "raw", '"' + raw.group(1)
                    code.append(raw.group(0))
                    index = raw.end()
                    continue
                if character == "'":
                    literal = RUST_CHAR.match(line, index)
                    stop = literal.end() if literal else index + 1
                    code.append(line[index:stop])
                    index = stop
                    continue
            if character == "`" and language in ("js", "go"):
                state, closing = ("template" if language == "js" else "raw"), "`"
                code.append(character)
                index += 1
                continue
            if character in "\"'":
                state, closing = "string", character
                code.append(character)
                index += 1
                continue
            code.append(character)
            index += 1
        text = "".join(code).rstrip()
        result.append(STRING_LINE + line if starts_inside else text)
        if state == "string" and language != "rust" and not line.endswith("\\"):
            state = None
    return result


def code_of(language, text):
    """Return the code of a file: one entry for every line that holds code or starts inside a string."""
    lines = text.split("\n")
    split = split_slash(language, lines) if language in SLASH_LANGUAGES.values() else split_hash(language, lines)
    return [entry for entry in split if entry.strip()]


def markdown_reasons(lines):
    """Return for every line of a Markdown file why it is not prose, or None for a line of prose."""
    reasons = []
    fence = None
    front_matter = bool(lines) and lines[0].strip() == "---"
    in_comment = False
    previous = ""
    for number, line in enumerate(lines, start=1):
        fence_match = MARKDOWN_FENCE.match(line)
        stripped = line.lstrip()
        if front_matter:
            reasons.append("front matter")
            front_matter = number == 1 or line.strip() != "---"
        elif fence is not None:
            reasons.append("code block")
            if fence_match and fence_match.group(1) == fence:
                fence = None
        elif fence_match:
            fence = fence_match.group(1)
            reasons.append("code fence")
        elif in_comment:
            reasons.append("HTML comment")
            in_comment = "-->" not in line
        elif MARKDOWN_HEADING.match(line):
            reasons.append("heading")
        elif MARKDOWN_COMMENT_LINE.match(line):
            reasons.append(None)
        elif stripped.startswith("<!--"):
            reasons.append("HTML comment")
            in_comment = True
        elif stripped.startswith("<") or re.search(r"<[A-Z]", line):
            reasons.append("HTML or component line")
        elif "![" in line:
            reasons.append("image")
        elif MARKDOWN_LINK_DEFINITION.match(line):
            reasons.append("link definition")
        elif line.startswith(("    ", "\t")) and not previous.strip():
            reasons.append("indented code block")
        else:
            reasons.append(None)
        previous = line
    return reasons


def path_is_named(path):
    """Return True when a string of a source file of the repository ends with the path of a Markdown file.

    The path counts from its directory (`integrators/README.md`), so a relative path
    of `include_str!` matches as well; a path in a comment does not count. The files of
    NAMING_EXCEPTIONS name files only to rule the numbering of the versions.
    """
    parts = path.split("/")
    if len(parts) < 2:
        return False
    if not re.fullmatch(r"[A-Za-z0-9_./-]+", path):
        return True
    pattern = "/".join(parts[-2:]).replace(".", r"\.") + "[\"'`]"
    exclusions = [f":(exclude){name}" for name in NAMING_EXCEPTIONS]
    done = subprocess.run(
        ["git", "grep", "-l", "-E", "-e", pattern, "HEAD", "--", *SOURCE_PATTERNS, *exclusions],
        capture_output=True,
        check=False,
    )
    return done.returncode == 0 and bool(done.stdout.strip())


def check_markdown(path, old, new, removed, added):
    """Return the problems of a changed Markdown file."""
    problems = []
    old_reasons, new_reasons = markdown_reasons(old.split("\n")), markdown_reasons(new.split("\n"))
    for verb, numbers, reasons in (("removes", removed, old_reasons), ("adds", added, new_reasons)):
        for number in numbers:
            reason = reasons[number - 1] if number <= len(reasons) else None
            if reason:
                problems.append(f"{path}:{number}: the hotfix {verb} a line of a {reason}; only prose changes")
    if Counter(LINK_TARGET.findall(old)) != Counter(LINK_TARGET.findall(new)):
        problems.append(f"{path}: the hotfix changes the target of a link")
    return problems


def check_code(path, language, old, new, added):
    """Return the problems of a changed code file."""
    old_code, new_code = code_of(language, old), code_of(language, new)
    if old_code == new_code:
        return []
    line = added[0] if added else 1
    for before, after in zip(old_code, new_code):
        if before != after:
            shown = after.replace(STRING_LINE, "").strip()
            return [f"{path}:{line}: the hotfix changes code, a string or a directive: {shown[:80]}"]
    return [f"{path}:{line}: the hotfix adds or removes code, a string or a directive"]


def extension_of(path):
    """Return the extension of the name of a file with the dot, or an empty text."""
    name = path.rsplit("/", 1)[-1]
    return "." + name.rsplit(".", 1)[-1].lower() if "." in name.lstrip(".") else ""


def check(base, head):
    """Return the problems of the change BASE...HEAD and the numbers of its files and lines."""
    files = changed_files(base, head)
    if not files:
        return ["the change is empty"], 0, 0
    problems = []
    if len(files) > MAXIMUM_FILES:
        problems.append(f"the hotfix changes {len(files)} files, more than {MAXIMUM_FILES}")
    total = 0
    for old_mode, new_mode, status, path in files:
        if status != "M":
            problems.append(f"{path}: a hotfix only modifies files; the status is {status}")
            continue
        if old_mode != new_mode or new_mode not in ("100644", "100755"):
            problems.append(f"{path}: a hotfix keeps the mode of a regular file; {old_mode} -> {new_mode}")
            continue
        if any(fnmatch(path, pattern) for pattern in PROTECTED):
            problems.append(f"{path}: the path is protected from a hotfix; the change waits for the release")
            continue
        old, new = file_text(base, path), file_text(head, path)
        if old is None or new is None:
            problems.append(f"{path}: a binary or non-UTF-8 file")
            continue
        removed, added = changed_lines(base, head, path)
        total += max(len(removed), len(added))
        extension = extension_of(path)
        if extension in MARKDOWN:
            if path_is_named(path):
                problems.append(f"{path}: a source file of the repository names this file; the change waits for the release")
                continue
            problems.extend(check_markdown(path, old, new, removed, added))
        elif extension in HASH_LANGUAGES:
            problems.extend(check_code(path, HASH_LANGUAGES[extension], old, new, added))
        elif extension in SLASH_LANGUAGES:
            problems.extend(check_code(path, SLASH_LANGUAGES[extension], old, new, added))
        else:
            problems.append(f"{path}: no hotfix rule for the kind of the file")
    if total > MAXIMUM_LINES:
        problems.append(f"the hotfix changes {total} lines, more than {MAXIMUM_LINES}")
    return problems, len(files), total


def main(argv):
    """Run the check and return the exit code."""
    if len(argv) != 3:
        print("usage: tools/ci/check-text-only.py <base> <head>", file=sys.stderr)
        return 2
    try:
        problems, files, lines = check(argv[1], argv[2])
    except GitError as error:
        print(f"check-text-only: {error}", file=sys.stderr)
        return 2
    if problems:
        for problem in problems:
            print(f"check-text-only: {problem}", file=sys.stderr)
        print(f"check-text-only: the change is not a hotfix ({len(problems)} problem(s)); it goes into the release branch", file=sys.stderr)
        return 1
    print(f"check-text-only: {files} file(s), {lines} line(s): only comments, headers and prose change")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
