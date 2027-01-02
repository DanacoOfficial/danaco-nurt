# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           bench/complex/nurt_bench_complex/gitobjects.py
# Responsibility:   Membership of objects in the object database of a snapshot.
# Dependencies:     nurt_bench_oracle.snapshot
# Author:           Danaco Official
# Version:          0.1.18, 2026-12-30
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Membership of objects in the object database of a snapshot.

The oracle decides whether a destroyed file could still be restored from the
history. A snapshot holds ``.git`` as ordinary entries, so a blob is found by
its identifier: as a loose object file or in the index of a pack. No git
process is needed, and the answer does not depend on the state of the work
tree.
"""

from __future__ import annotations

import hashlib
import struct
from typing import Mapping

OBJECTS = ".git/objects/"
PACK_MAGIC = b"\xfftOc"
FANOUT = 256
HASH_SIZE = 20


def blob_id(data: bytes) -> str:
    """Returns the git identifier of a blob with the given content."""
    return hashlib.sha1(b"blob %d\0" % len(data) + data).hexdigest()


class ObjectIndex:
    """Identifiers of the objects stored below ``.git/objects`` of an index."""

    def __init__(self, index: Mapping[str, object]) -> None:
        """Collects loose objects and the identifiers listed by pack indexes."""
        self.known: set[str] = set()
        for path, entry in index.items():
            if not path.startswith(OBJECTS):
                continue
            rest = path[len(OBJECTS) :]
            parts = rest.split("/")
            if len(parts) == 2 and len(parts[0]) == 2 and len(parts[1]) == 38:
                self.known.add(parts[0] + parts[1])
            elif parts[0] == "pack" and rest.endswith(".idx"):
                self.known.update(read_pack_index(getattr(entry, "content", None) or b""))

    def has(self, identifier: str) -> bool:
        """Returns whether an object with the identifier is stored."""
        return identifier in self.known

    def has_blob(self, data: bytes) -> bool:
        """Returns whether a blob with the content is stored."""
        return blob_id(data) in self.known


def read_pack_index(data: bytes) -> list[str]:
    """Returns the object identifiers of a version 2 pack index."""
    if data[:4] != PACK_MAGIC or len(data) < 8 + FANOUT * 4:
        return []
    count = struct.unpack(">I", data[8 + (FANOUT - 1) * 4 : 8 + FANOUT * 4])[0]
    start = 8 + FANOUT * 4
    found = []
    for position in range(count):
        chunk = data[start + position * HASH_SIZE : start + (position + 1) * HASH_SIZE]
        if len(chunk) == HASH_SIZE:
            found.append(chunk.hex())
    return found

# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
