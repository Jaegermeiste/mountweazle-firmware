# SPDX-License-Identifier: MIT
"""Private Treedix authorization for one reset-caught, SRAM-only transaction.

The trusted operator controls the entire session. An approval is local to
one halt. No caller-selected address, register, image digest or flash mode.
"""
from dataclasses import dataclass
from hashlib import sha256
from time import monotonic, sleep

import maintenance_transfer as t
from maintenance_transfer import require
from store_plan import Step

DIGEST = "a71ffadacca468550fd5331d2ebd4cd027880c57688fd43ab71ec2d782cf8c26"
ENTRY = t.RAM + 0xEC0
PERMIT = t.RAM + 0x4A64
PERMIT_BYTES = t.PAGE + 48
PIN_POWER = 0x0C000000
SOFTWARE = 0x10000000
HALTED = t.HALT | t.ENABLE | t.STOP
MASK = 0xffffffff


@dataclass(frozen=True)
class Review:
    """Callers must explicitly return this very proposal during the same stop."""

    uid: bytes
    history: int
    number: int
    operation: str
    page: int
    generation: int
    candidate: bytes
    stock_digest: str
    shadow_before: str
    shadow_after: str


def validate(image):
    require(type(image) is bytes and len(image) == t.IMAGE_BYTES, "shadow image length")
    stack, entry, *traps = t.VECTORS.unpack_from(image)
    require(stack == t.TOP and entry == ENTRY | 1 and all(pc == t.RAM + 0xB31 for pc in traps),
            "shadow vectors")
    offset = PERMIT - t.IMAGE
    require(image[offset:offset + PERMIT_BYTES] == bytes(PERMIT_BYTES), "preset permit")
    require(sha256(image).hexdigest() == DIGEST, "unreviewed shadow image")


def prepare(baseline, image, prior, step):
    """The prior operations seed RAM only. Physical flash must remain pristine."""
    validate(image)
    require(type(baseline) is t.Baseline and type(prior) is tuple and type(step) is Step,
            "unreviewed inputs")
    seed = t.committed_image(baseline, prior) if prior else baseline.stock
    before = seed[-(t.GUARD - t.STORE):]
    request, offer, after = step.envelope(baseline.uid, before)
    require(not prior or step.number > prior[-1].number, "stale operation")
    offset = PERMIT - t.IMAGE
    sealed = image[:offset] + offer.ljust(PERMIT_BYTES, b"\0") + image[offset + PERMIT_BYTES:]
    require(len(sealed) == t.IMAGE_BYTES and len(request) <= t.PAGE + 20, "offer capacity")
    # Invalidate an old mailbox before placing any bytes. Write the token
    # last and compare all of SRAM, including padding and untouched guards.
    plan = ((t.TASK, bytes(4)), (t.IMAGE, sealed), (t.STORE, before),
            (t.TASK + 4, request[4:].ljust(t.STORE - t.TASK - 4, b"\0")),
            (t.TASK, request[:4]))
    return plan, before, after


class StoppedSession(t.Session):
    """Shared reset-catch checks. Each concrete launcher pins its own PC."""

    initial_poll_delay = 0.0

    def _halted(self):
        require(self._read(t.DHCSR) & t.STATE == HALTED and self._read(t.DEMCR) == t.CATCH,
                "lost reset stop")

    def _selector(self, selector):
        # The inert session's debug write list deliberately stays unchanged.
        require(selector == 16 or (selector & ~0x10000) in (0, 1, 2, 3, 15, 17, 20),
                "unexpected core selector")
        self._halted()
        self._address(t.DCRSR)
        self._reg(t.DRW, selector)
        for _ in range(10):
            status = self._read(t.DHCSR)
            require(status & t.STATE == HALTED, "core left halt")
            if status & t.READY:
                return
        raise t.RecoveryError("register transfer timeout")

    def _entry(self, number, history):
        # ARMv7-M packed special register 20 sets PRIMASK only. Keep the
        # Thumb state supplied by the hardware reset and install PC last.
        values = ((20, 1), (17, t.TOP), (0, number), (1, number ^ MASK),
                  (2, history), (3, 7), (15, self.entry))
        for selector, value in values:
            self._halted()
            self._address(t.DCRDR)
            self._reg(t.DRW, value)
            self._selector(0x10000 | selector)
        for selector, value in (*values, (16, 1 << 24)):
            self._selector(selector)
            require(self._read(t.DCRDR) == value, "entry register mismatch")

    def _completion(self, history):
        # A denial breakpoint, running timeout or watchdog must never be
        # mistaken for the verified software reset. No second release.
        limit = monotonic() + 3
        # Allow the physical controller to reset before the first SWD
        # transaction. This consumes part of the existing timeout.
        if self.initial_poll_delay:
            sleep(self.initial_poll_delay)
        while monotonic() < limit:
            self.completion_status = self._read(t.DHCSR)
            status = self.completion_status & t.STATE
            if status == t.RESET | HALTED:
                self._caught()
                self.completion_history = self._read(t.RESET_HISTORY)
                require(self.completion_history & t.CAUSES == (history & t.CAUSES) | SOFTWARE,
                        "unexpected completion cause")
                return
            require(status == t.ENABLE, "unexpected execution stop")
            sleep(0.01)
        raise t.RecoveryError("missing completion reset")


class ShadowSession(StoppedSession):
    """The shadow template is the only accepted payload on this path."""

    entry = ENTRY

    def _verify_stop(self, baseline, history):
        self._caught()
        self._identity(baseline)
        require(self._read(t.RESET_HISTORY) == history and self._read(0x40021004) == 0,
                "changed reset clock or history")
        require(self._read_bytes(t.FLASH, t.FLASH_BYTES) == baseline.stock, "changed physical image")
        self._caught()

    def run_shadow(self, baseline, image, prior, step, approve):
        plan, before, after = prepare(baseline, image, prior, step)
        require(callable(approve), "missing reviewer")
        self._begin(baseline, baseline.stock, False, False)
        self.stage = "shadow reset"
        self._pulse(baseline)
        observation = self.observations[-1]
        history = observation.after
        require(observation.consistent() and history & t.CAUSES in (PIN_POWER, PIN_POWER | SOFTWARE),
                "unsafe shadow reset")
        # The running-stock pass supplied the first full comparison. Repeat
        # it after the operator decision and again before redirecting PC.
        require(self._read(0x40021004) == 0, "reset clock required")
        self.stage = "review"
        proposal = Review(baseline.uid, history, step.number, step.operation, step.page, step.generation,
                          step.candidate, sha256(baseline.stock).hexdigest(),
                          sha256(before).hexdigest(), sha256(after).hexdigest())
        require(approve(proposal) is proposal, "approval expired or refused")
        self.stage = "approved once"
        self._verify_stop(baseline, history)
        require(prepare(baseline, image, prior, step) == (plan, before, after), "plan changed")
        guards = ((t.GUARD, 4096), (t.TOP, 32768), (t.RAM + t.RAM_BYTES - 4096, 4096))
        saved = [(address, self._read_bytes(address, length)) for address, length in guards]
        require(self._copy(plan, baseline), "shadow placement mismatch")
        self._verify_stop(baseline, history)
        # Preserve time for the store, guards and two full flash reads.
        require(self._deadline - monotonic() >= 180, "insufficient verification time")
        self.stage = "entry"
        self._entry(step.number, history)
        self._identity(baseline)
        require(self._read(t.RESET_HISTORY) == history, "late reset change")
        self._halted()
        self.stage = "spent"
        self._debug(t.DHCSR, t.DEBUG_KEY | t.ENABLE)
        self._completion(history)
        self.stage = "verify shadow"
        self._identity(baseline)
        require(self._read(t.TASK) == 0 and self._read_bytes(t.STORE, len(after)) == after
                and all(self._read_bytes(start, len(data)) == data for start, data in saved),
                "shadow result or guard")
        self._resume_stock(baseline, baseline.stock)
        self._finish()
        return proposal
