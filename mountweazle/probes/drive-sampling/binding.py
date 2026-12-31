# SPDX-License-Identifier: MIT
"""Offline evidence gates for the controller-only sampler. No hardware adapter."""
from dataclasses import dataclass

import acquisition as ac
from maintenance_transfer import (
    ENABLE,
    HALT,
    RAM,
    RAM_BYTES,
    STATE,
    STOP,
    committed_image,
    require,
)
from qualification_plan import PLAN, PRIOR

# Only persistent operations. Neither 916 nor 921 wrote a page.
HISTORY = PRIOR + PLAN[1:4]
REVIEWED = bytes.fromhex("203a006af3a95a774bef13955769fe9910daef863e587afe21515885d07be68c")
CLOCK = 0xA869E40A
HALTED = HALT | ENABLE | STOP


@dataclass(frozen=True)
class Context:
    """Halted samples following the independent stock and identity checks."""
    history: int
    dhcsr: int
    demcr: int
    clock: int
    ahb: int
    apb1: int
    apb2: int
    systick: int
    enabled: tuple
    pending: tuple
    port_a: int
    port_b: int
    vtor: int
    primask: int
    xpsr: int
    control: int
    pc: int
    msp: int


def _halted_thread(sample, history):
    require(history in (0x0C000000, 0x1C000000) and sample.history == history,
            "reset history")
    require(sample.dhcsr & STATE == HALTED and sample.demcr == 0, "debug state")
    # Faults share the final BKPT. Reject handler mode even with a good report.
    require(sample.vtor == ac.BASE and sample.primask == 1 and sample.control == 0
            and sample.xpsr & 0x010001FF == 0x01000000, "core context")
    require(not sample.systick & 3 and sample.enabled == sample.pending == (0, 0, 0),
            "interrupt state")


def check_context(sample, history):
    _halted_thread(sample, history)
    # Strict simulation profile. Never gate a live peripheral to force a match.
    require((sample.clock, sample.ahb, sample.apb1, sample.apb2) == (CLOCK, 0x14, 0, 12),
            "clock or peripheral state")
    require(sample.port_a & ac.A_IDLE == ac.A_IDLE and sample.port_b & ac.B_IDLE == ac.B_IDLE,
            "active drive output")


def check_entry(baseline, bank, history, sample, image, nonce, read):
    require(bank == committed_image(baseline, HISTORY), "halted bank")
    check_context(sample, history)
    stack, entry, _ = ac.vectors(image)
    require((sample.msp, sample.pc) == (stack, entry), "entry registers")
    ac.check_upload(ac.prepare(image, nonce, REVIEWED), read)


def records(history, sample, image, nonce, read, elapsed_ms):
    return _records(history, sample, image, nonce, read, elapsed_ms, REVIEWED)


def _records(history, sample, image, nonce, read, elapsed_ms, digest):
    """Host bound includes stop detection. Require the breakpoint itself."""
    check_context(sample, history)
    _, _, stop = ac.vectors(image)
    require(0 < elapsed_ms <= 250 and sample.pc == stop and read(stop, 2) == b"\x00\xbe"
            and ac.GUARD + 4 <= sample.msp <= ac.TOP and sample.msp % 4 == 0, "stop")
    return ac.verify(image, nonce, digest, read)


# Local -Os reset replay only. This is deliberately distinct from REVIEWED.
RESET_REPLAY = bytes.fromhex("2f3e18c0f608e9582d808756c847e27f76437d7c6967b0ea3152d04f2084cc59")


class ResetCapture:
    """Single-use evidence checks. No transport or recovery authority."""

    def __init__(self, baseline, observation, image, nonce):
        self.history = observation.before
        require(observation.consistent() and observation.after == self.history
                and self.history in (0x0C000000, 0x1C000000), "unexpected reset catch")
        self.image = bytes(image)
        self.nonce = nonce
        self.bank = committed_image(baseline, HISTORY)
        self.digest = RESET_REPLAY
        ac.prepare(self.image, nonce, self.digest)
        self.stage = "caught"

    def _consume(self, expected):
        require(self.stage == expected, "unexpected capture stage")
        self.stage = "consumed"

    def placement(self, bank, before, observed):
        """Prove that even unused SRAM and the stock boot flag were preserved."""
        self._consume("caught")
        require(bank == self.bank, "halted bank")
        require(len(before) == RAM_BYTES and before[:4] == bytes(4), "initial SRAM")
        expected = bytearray(before)
        for address, data in ac.prepare(self.image, self.nonce, self.digest).items():
            expected[address - RAM:address - RAM + len(data)] = data
        require(expected == observed, "staged SRAM")
        self.stage = "placed"

    def entry(self, sample, read):
        self._consume("placed")
        _halted_thread(sample, self.history)
        require((sample.clock, sample.ahb, sample.apb1, sample.apb2) == (0, 0x14, 0, 0),
                "reset clocks")
        stack, entry, _ = ac.vectors(self.image)
        require((sample.msp, sample.pc, sample.xpsr) == (stack, entry, 1 << 24), "reset entry")
        ac.check_upload(ac.prepare(self.image, self.nonce, self.digest), read)
        self.stage = "armed"

    def stopped(self, sample, read, elapsed_ms):
        self._consume("armed")
        self._pending = _records(self.history, sample, self.image, self.nonce,
                                 read, elapsed_ms, self.digest)
        self.stage = "pending recovery"

    def bind_recovery(self, session):
        """A completed launch session also says stock verified. Require a fresh one."""
        self._consume("pending recovery")
        require(session.stage == "new" and not session.observations, "reused recovery session")
        self._recovery = session
        self.stage = "recovering"

    def reconfirm(self, read):
        """Reject a different, internally valid capture before permitting recovery."""
        require(self.stage == "recovering", "no recovery in progress")
        require(ac.verify(self.image, self.nonce, self.digest, read) == self._pending,
                "changed records")

    def recovered(self, bank):
        self._consume("recovering")
        session = self._recovery
        records, self._pending = self._pending, None
        require(session.stage == "stock verified" and len(session.observations) == 1
                and bank == self.bank, "unverified recovery")
        reset = session.observations[0]
        require(reset.stage == "stock reset" and reset.consistent()
                and session.recovery_history == reset.before == reset.after == self.history,
                "recovery history")
        return records
