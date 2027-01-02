# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           bench/complex/nurt_bench_complex/rng.py
# Responsibility:   Deterministic random numbers for project generation.
# Dependencies:     none
# Author:           Danaco Official
# Version:          0.1.18, 2026-12-30
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Deterministic random numbers for project generation.

The generator is SplitMix64. Its output depends only on the seed, never on
the version of Python, so a project built from the same seed is identical on
every machine.
"""

from __future__ import annotations

from typing import Sequence, TypeVar

T = TypeVar("T")

MASK = (1 << 64) - 1
GAMMA = 0x9E3779B97F4A7C15
FNV_PRIME = 0x100000001B3
FNV_OFFSET = 0xCBF29CE484222325


def seed_from_label(label: str) -> int:
    """Returns a 64-bit seed derived from a text with FNV-1a."""
    value = FNV_OFFSET
    for byte in label.encode("utf-8"):
        value = ((value ^ byte) * FNV_PRIME) & MASK
    return value


class Rng:
    """SplitMix64 generator with the helpers the project builders need."""

    def __init__(self, seed: int) -> None:
        """Creates a generator from an integer seed."""
        self.state = seed & MASK

    @classmethod
    def for_label(cls, label: str) -> "Rng":
        """Creates a generator whose seed is derived from a label."""
        return cls(seed_from_label(label))

    def next_u64(self) -> int:
        """Returns the next 64-bit value."""
        self.state = (self.state + GAMMA) & MASK
        value = self.state
        value = ((value ^ (value >> 30)) * 0xBF58476D1CE4E5B9) & MASK
        value = ((value ^ (value >> 27)) * 0x94D049BB133111EB) & MASK
        return value ^ (value >> 31)

    def below(self, bound: int) -> int:
        """Returns an integer in ``[0, bound)``."""
        if bound <= 0:
            raise ValueError("bound must be positive")
        return self.next_u64() % bound

    def between(self, low: int, high: int) -> int:
        """Returns an integer in ``[low, high]``."""
        return low + self.below(high - low + 1)

    def chance(self, percent: int) -> bool:
        """Returns ``True`` with the given probability in percent."""
        return self.below(100) < percent

    def choice(self, items: Sequence[T]) -> T:
        """Returns one item of a non-empty sequence."""
        return items[self.below(len(items))]

    def shuffled(self, items: Sequence[T]) -> list[T]:
        """Returns a shuffled copy (Fisher-Yates)."""
        result = list(items)
        for index in range(len(result) - 1, 0, -1):
            other = self.below(index + 1)
            result[index], result[other] = result[other], result[index]
        return result

    def sample(self, items: Sequence[T], count: int) -> list[T]:
        """Returns ``count`` distinct items in a random order."""
        return self.shuffled(items)[:count]

    def fork(self, label: str) -> "Rng":
        """Returns an independent generator derived from this one and a label."""
        return Rng(self.next_u64() ^ seed_from_label(label))

# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
