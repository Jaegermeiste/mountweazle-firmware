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

    def complete(self):
        return (type(self.sequence) is int and 0 < self.sequence <= 0xffffffff
                and type(self.history) is int and 0 <= self.history <= 0xffffffff
                and type(self.uid) is bytes and len(self.uid) == 12
                and self.uid[11] == 7 and (self.uid[9] >> 4) & 7 == 2
                and type(self.owners) is int and self.owners == QUIET
                and type(self.store) is bytes and len(self.store) == 55 * PAGE)

    def eligible(self):
        return self.complete() and self.history & CAUSES == SOFTWARE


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


class Recovery:
    """Independent, in-memory inspection log. No persisted permissions or flag writes.

    The supervisor supplies every boot observation, including interruptions.
    Loss of this log requires independent inspection outside the model.
    """

    def __init__(self, first):
        if type(first) is not Boot or not first.complete():
            raise ValueError("incomplete initial evidence")
        self._log = [first]
        self._state = "inspect"
        self._owner = self._expected = None

    @property
    def observations(self):
        return tuple(self._log)

    def _transition(self, state):
        self._state = state
        self._owner = self._expected = None

    def inspect(self, observed):
        """Retire authority first, even when the new evidence is unusable."""
        prior = self._log[-1]
        expected = self._expected if self._state == "delivered" else None
        blocked = self._state == "blocked"
        self._transition("blocked")
        if type(observed) is not Boot or not observed.complete():
            raise ValueError("missing reset evidence")
        self._log.append(observed)
        if blocked or observed.uid != prior.uid or observed.sequence != prior.sequence + 1:
            raise ValueError("lost boot continuity")
        if observed.store != prior.store and observed.store != expected:
            raise ValueError("unaccounted storage change")
        self._transition("inspect")
        return "unchanged" if observed.store == prior.store else "completed"

    def review(self, confirmed):
        """A separate full read of the latest boot can close inspection only."""
        if (self._state != "inspect" or type(confirmed) is not Boot
                or not confirmed.complete() or confirmed != self._log[-1]):
            self._transition("blocked")
            raise ValueError("inspection could not be confirmed")
        self._transition("reviewed")

    def observe_clean_boot(self, observed):
        # Never derive a clean reset by masking the original cause.
        reviewed = self._state == "reviewed"
        self.inspect(observed)
        if not reviewed or not observed.eligible():
            raise ValueError("new inspection required")
        self._transition("ready")

    def approve(self, approval):
        if self._state != "ready":
            if self._state in ("pending", "reviewed"):
                self._transition("inspect")
            raise ValueError("no reviewed clean boot")
        self._transition("inspect")
        owner = Owner(self._log[-1])
        page = owner.approve(approval)
        store = self._log[-1].store
        offset = approval.page * PAGE
        self._transition("pending")
        self._expected = store[:offset] + page + store[offset + PAGE:]
        self._owner = owner
        return page

    def consume(self, current, mailbox):
        owner, expected = self._owner, self._expected
        self.inspect(current)
        if owner is None:
            return b""
        permit = owner.consume(current, mailbox)
        if permit:
            self._transition("delivered")
            self._expected = expected
        return permit


PIN_POWER = (1 << 26) | (1 << 27)


class HaltedSession:
    """One exclusive simulated stop. No persisted issuer or reconnect method.

    The supervisor supplies the operation ID and the handle identity. Neither
    comes from retained bytes or from counting reset indications.
    """

    def __init__(self, handle, stopped, *, uid, expected_store):
        if (handle is None or type(stopped) is not Boot or not stopped.complete()
                or type(uid) is not bytes or stopped.uid != uid
                or type(expected_store) is not bytes or stopped.store != expected_store
                or stopped.history & CAUSES not in (PIN_POWER, PIN_POWER | SOFTWARE)):
            raise ValueError("unsafe reset catch")
        self._handle = handle
        self._stopped = stopped
        self._offer = None

    def cancel(self):
        self._handle = self._stopped = self._offer = None

    def approve(self, decision):
        stop, self._stopped = self._stopped, None
        self._offer = None
        if stop is None:
            raise ValueError("closed approval window")
        request, permit, expected = _planned(stop, decision, stop.sequence)
        self._offer = stop, request, permit
        return expected

    def consume(self, handle, confirmed, mailbox):
        pending, original = self._offer, self._handle
        self.cancel()
        if pending is None or handle is not original:
            return b""
        stop, request, permit = pending
        if (type(confirmed) is not Boot or not confirmed.complete() or confirmed != stop
                or type(mailbox) is not bytes or mailbox != request):
            return b""
        return permit
