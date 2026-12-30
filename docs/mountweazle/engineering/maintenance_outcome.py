# SPDX-License-Identifier: MIT
"""Offline evidence for one supervised operation. No reset or write authority."""
from dataclasses import dataclass
from enum import Enum

from maintenance_transfer import FLASH_BYTES, PAGE, STORE_PAGES, committed_image, require

STORE_OFFSET = FLASH_BYTES - STORE_PAGES * PAGE
HALFWORD = 2
ERASED = b"\xff" * PAGE


class Outcome(Enum):
    UNCHANGED = "unchanged"
    COMMITTED = "committed"
    PARTIAL = "consistent with interrupted programming"
    UNKNOWN = "unexplained"


@dataclass(frozen=True)
class Prediction:
    before: bytes
    after: bytes
    start: int

    @classmethod
    def derive(cls, baseline, history, operation):
        """Reconstruct both images from approvals, never from a new dump."""
        after = committed_image(baseline, history + (operation,))
        before = committed_image(baseline, history) if history else baseline.stock
        start = STORE_OFFSET + operation.page * PAGE
        end = start + PAGE
        require(before != after and before[:start] == after[:start] and before[end:] == after[end:],
                "expected exactly one changed page")
        return cls(before, after, start)

    def classify(self, first, second):
        """Compare two independent idle, halted captures. A prefix proves no cause."""
        if (type(first) is not bytes or type(second) is not bytes
                or len(first) != FLASH_BYTES or first != second):
            return Outcome.UNKNOWN
        if first == self.before:
            return Outcome.UNCHANGED
        if self.before == self.after:
            return Outcome.UNKNOWN  # No programming prefix is valid for an observer.
        if first == self.after:
            return Outcome.COMMITTED

        end = self.start + PAGE
        if first[:self.start] != self.before[:self.start] or first[end:] != self.before[end:]:
            return Outcome.UNKNOWN

        # The issuer programs increasing halfwords and the commit marker last.
        # A completely erased spare can also match the unchanged preimage.
        page = first[self.start:end]
        used = len(page.rstrip(b"\xff"))
        cut = used + (-used % HALFWORD)
        if cut <= PAGE - HALFWORD and page == self.after[self.start:self.start + cut] + ERASED[cut:]:
            return Outcome.PARTIAL
        return Outcome.UNKNOWN
