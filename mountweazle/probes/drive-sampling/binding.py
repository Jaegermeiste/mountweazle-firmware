# SPDX-License-Identifier: MIT
"""Offline evidence gates for the controller-only sampler. No hardware adapter."""
from dataclasses import dataclass

import acquisition as ac
from maintenance_transfer import ENABLE, HALT, STATE, STOP, committed_image, require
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


def check_context(sample, history):
    require(history in (0x0C000000, 0x1C000000) and sample.history == history,
            "reset history")
    require(sample.dhcsr & STATE == HALTED and sample.demcr == 0, "debug state")
    # Strict simulation profile. Never gate a live peripheral to force a match.
    require((sample.clock, sample.ahb, sample.apb1, sample.apb2) == (CLOCK, 0x14, 0, 12),
            "clock or peripheral state")
    require(not sample.systick & 3 and sample.enabled == sample.pending == (0, 0, 0),
            "interrupt state")
    require(sample.port_a & ac.A_IDLE == ac.A_IDLE and sample.port_b & ac.B_IDLE == ac.B_IDLE,
            "active drive output")
    # Faults share the final BKPT. Reject handler mode even with a good report.
    require(sample.vtor == ac.BASE and sample.primask == 1 and sample.control == 0
            and sample.xpsr & 0x010001FF == 0x01000000, "core context")


def check_entry(baseline, bank, history, sample, image, nonce, read):
    require(bank == committed_image(baseline, HISTORY), "halted bank")
    check_context(sample, history)
    stack, entry, _ = ac.vectors(image)
    require((sample.msp, sample.pc) == (stack, entry), "entry registers")
    ac.check_upload(ac.prepare(image, nonce, REVIEWED), read)


def records(history, sample, image, nonce, read, elapsed_ms):
    """Host bound includes stop detection. Require the breakpoint itself."""
    check_context(sample, history)
    _, _, stop = ac.vectors(image)
    require(0 < elapsed_ms <= 250 and sample.pc == stop and read(stop, 2) == b"\x00\xbe"
            and ac.GUARD + 4 <= sample.msp <= ac.TOP and sample.msp % 4 == 0, "stop")
    return ac.verify(image, nonce, REVIEWED, read)
