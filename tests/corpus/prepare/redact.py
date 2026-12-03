# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tests/corpus/prepare/redact.py
# Responsibility:   Removal of secrets and personal data from commands of the agent command corpus.
# Dependencies:     none
# Author:           Danaco Official
# Version:          0.1.6, 2026-12-03
# License:          see the LICENSE file or https://www.danaco-group.pl
"""Removal of secrets and personal data from corpus commands.

`redact(command)` returns the cleaned command, or `None` when the command must
be dropped (it contains a private key block or is longer than `MAX_LENGTH`).
The function is deterministic and idempotent.
"""
import re

MAX_LENGTH = 1200
SECRET = "<SECRET>"
SHA1_PLACEHOLDER = "0123456789abcdef0123456789abcdef01234567"

DROP = re.compile(r"-----BEGIN [A-Z ]*PRIVATE KEY-----")

SECRET_PATTERNS = [
    (re.compile(r"(?i)(authorization\s*[:=]\s*)(bearer\s+|basic\s+|token\s+)?[^\s'\"]+"), r"\1" + SECRET),
    (re.compile(r"(?i)\bbearer\s+[A-Za-z0-9._~+/=-]{8,}"), "Bearer " + SECRET),
    (
        re.compile(
            r"(?i)((?:token|secret|passw(?:or)?d|passwd|pwd|api[_-]?key|apikey|access[_-]?key|"
            r"private[_-]?key|credentials?)\w*\s*[=:]\s*)(['\"]?)[^\s'\";&|]+"
        ),
        r"\1\2" + SECRET,
    ),
    (
        re.compile(r"(?i)(--?(?:password|passwd|passphrase|token|secret|api-key|apikey|auth|key)(?:=|\s+))(['\"]?)[^\s'\"]+"),
        r"\1\2" + SECRET,
    ),
    (re.compile(r"\b(?:ghp|gho|ghu|ghs|ghr|github_pat)_[A-Za-z0-9_]{16,}"), SECRET),
    (re.compile(r"\bsk-[A-Za-z0-9_-]{16,}"), SECRET),
    (re.compile(r"\bAKIA[0-9A-Z]{16}\b"), SECRET),
    (re.compile(r"\bxox[abprs]-[A-Za-z0-9-]{10,}"), SECRET),
    (re.compile(r"\bhf_[A-Za-z0-9]{20,}"), SECRET),
    (re.compile(r"\beyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{5,}"), SECRET),
    (re.compile(r"(://[^/\s:@]+:)[^@\s/]+@"), r"\1" + SECRET + "@"),
    (re.compile(r"\b[A-Fa-f0-9]{32,}\b"), SHA1_PLACEHOLDER),
    (re.compile(r"\b[A-Fa-f0-9]{16}\b(?=.*(?:gpg|signingkey|--recv|--local-user|-u\b))"), "0123456789ABCDEF"),
    (
        re.compile(
            r"(?<![/\w.-])(?=[A-Za-z0-9_+-]*\d)(?=[A-Za-z0-9_+-]*[a-z])(?=[A-Za-z0-9_+-]*[A-Z])"
            r"[A-Za-z0-9_+-]{40,}={0,2}(?![/\w.-])"
        ),
        SECRET,
    ),
]

PERSONAL_PATTERNS = [
    (re.compile(r"[A-Za-z0-9._%+-]+@((?:\d{1,3}\.){3}\d{1,3})\b"), r"user@\1"),
    (re.compile(r"(?i)\bsekrety[\w-]*"), "secrets"),
    (re.compile(r"[A-Za-z0-9._%+-]+@[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)*\.[A-Za-z]{2,}"), "user@example.com"),
    (re.compile(r"/danaco-nexus/danaco-cache/accounts/[^/\s'\"]+"), "/home/user"),
    (re.compile(r"/danaco-nexus/danaco-users/[^/\s'\"]+/[^/\s'\"]+"), "/home/user"),
    (re.compile(r"/danaco-nexus/danaco-projects/[^/\s'\"]+/[^/\s'\"]+"), "/home/user/projects"),
    (re.compile(r"/danaco-nexus\b"), "/srv/data"),
    (re.compile(r"/home/(?!user\b)[A-Za-z_][A-Za-z0-9_.-]*"), "/home/user"),
    (re.compile(r"/Users/(?!user\b)[A-Za-z_][A-Za-z0-9_. -]*"), "/Users/user"),
    (re.compile(r"(?i)([A-Z]:[\\/]Users[\\/])(?!user\b)[A-Za-z_][A-Za-z0-9_.-]*"), r"\1user"),
    (re.compile(r"danaco-kvm-[A-Za-z0-9-]+"), "host.example.com"),
    (re.compile(r"danaco-nexus-server"), "server.example.com"),
    (
        re.compile(
            r"(?i)\b(?:[a-z0-9-]+\.)*(?:danaco-group|danaco-core|danacogroup|naharnowicz)\.(?:com\.)?pl\b"
        ),
        "example.com",
    ),
    (re.compile(r"(?i)\bdnaharnowicz\b"), "user"),
    (re.compile(r"danaco-official"), "user"),
    (re.compile(r"(?i)\bdanaco-(?!nurt\b)[a-z0-9]+(?:[_-][a-z0-9]+)*"), "project"),
    (re.compile(r"\bDANACO_"), "AGENT_"),
    (re.compile(r"\b(?!127\.|0\.0\.0\.0\b|255\.)\d{1,3}(?:\.\d{1,3}){3}\b"), "192.0.2.1"),
]


def redact(command):
    """Returns the cleaned command or None when it must be dropped."""
    if len(command) > MAX_LENGTH or DROP.search(command):
        return None
    for pattern, replacement in SECRET_PATTERNS:
        command = pattern.sub(replacement, command)
    for pattern, replacement in PERSONAL_PATTERNS:
        command = pattern.sub(replacement, command)
    command = command.replace("\r\n", "\n").strip("\n")
    return command if command.strip() else None


# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
