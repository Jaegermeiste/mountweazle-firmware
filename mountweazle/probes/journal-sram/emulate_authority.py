# SPDX-License-Identifier: MIT
"""Offline supervisor for the two private ARM replays. No probe or USB access.

Only the trusted test driver can witness a reset or approve a plan. The
sequence lives outside the CPU and is never recovered from a request.
"""
from dataclasses import dataclass
import struct

from emulate_store import PAGE, prepare

SOFTWARE = 1 << 28
CAUSES = 0xfc000000
STORE = 0x08024800
QUIET = 7  # detached, DMA drained and Flux stopped
# Command, retained token and (for the fixed journal fixtures) event kind.
COMMANDS = {"replace": (2, 15, None), "critical": (3, 23, 3), "routine": (4, 23, 2),
            "install": (5, 47, None), "recover-first": (6, 79, None)}


@dataclass(frozen=True)
class Boot:
    sequence: int
    history: int
    uid: bytes
    owners: int
    store: bytes

    def eligible(self):
        return (type(self.sequence) is int and 0 < self.sequence <= 0xffffffff
                and type(self.history) is int and 0 <= self.history <= 0xffffffff
                and self.history & CAUSES == SOFTWARE
                and type(self.uid) is bytes and len(self.uid) == 12
                and self.uid[11] == 7 and (self.uid[9] >> 4) & 7 == 2
                and type(self.owners) is int and self.owners == QUIET
                and type(self.store) is bytes and len(self.store) == 55 * PAGE)


@dataclass(frozen=True)
class Approval:
    operation: str
    page: int
    generation: int
    candidate: bytes


def _planned(boot, approval, sequence):
    """Recompute the exact page from observed history, never from the mailbox."""
    if (type(approval) is not Approval or type(approval.operation) is not str
            or approval.operation not in COMMANDS
            or type(approval.page) is not int or type(approval.candidate) is not bytes):
        raise ValueError("invalid approval")
    command, token, kind = COMMANDS[approval.operation]
    payload = approval.candidate
    if kind is not None:
        if payload:
            raise ValueError("journal payload is internal")
        payload = struct.pack("<HIIQ", kind, sequence, 1, 0)
    page, expected = prepare(boot.store, approval.operation, approval.generation, payload,
                             boot_id=sequence if kind is not None else None)
    if page != approval.page:
        raise ValueError("wrong destination")
    predecessor = 0 if kind is not None else approval.generation - 1
    body = struct.pack("<3I", sequence, predecessor, len(approval.candidate)) + approval.candidate
    request = struct.pack("<2I", token, command) + body
    permit = boot.uid + struct.pack("<6I", command, sequence, QUIET, STORE + page * PAGE,
                                    page, approval.generation) + body
    return request, permit, expected


class Owner:
    """One supervised boot chain. Losing this owner discards all approvals."""

    def __init__(self, observed):
        self._observed = observed
        self._pending = None

    def approve(self, approval):
        prior = self._observed
        # A failed or competing approval cannot leave a previous offer live.
        self._observed = None
        if type(prior) is not Boot or not prior.eligible() or prior.sequence == 0xffffffff:
            self._pending = None
            raise ValueError("no eligible prior boot")
        request, permit, expected = _planned(prior, approval, prior.sequence + 1)
        self._pending = prior, request, permit
        return expected

    def consume(self, current, mailbox):
        """Publish only to this fresh CPU. Refusal, interruption and retry are terminal."""
        self._observed = None  # An unapproved boot also closes the approval window.
        pending, self._pending = self._pending, None
        if pending is None:
            return b""
        prior, request, permit = pending
        if (type(current) is not Boot or not current.eligible() or current.sequence != prior.sequence + 1
                or current.uid != prior.uid or current.store != prior.store
                or type(mailbox) is not bytes or mailbox != request):
            return b""
        return permit
