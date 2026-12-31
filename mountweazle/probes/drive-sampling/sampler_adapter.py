# SPDX-License-Identifier: MIT
"""Private V4.1 sampler. No discovery, CLI, import-time I/O or automatic recovery."""
import json
import secrets
from dataclasses import asdict, dataclass
from hashlib import sha256
from time import monotonic, sleep

import acquisition as ac
import binding as gate
import maintenance_transfer as t
import maintenance_windows as win
from maintenance_authority import StoppedSession
from maintenance_transfer import require

VTOR = 0xE000ED08
CFG, AHB, APB2, APB1 = 0x40021004, 0x40021014, 0x40021018, 0x4002101C
COLD, WARM = 0x0C000000, 0x1C000000
IMAGE_BYTES = 1748
STOP_SECONDS = 0.250


@dataclass(frozen=True)
class Proposal:
    uid: str
    history: int
    nonce: int
    bank_sha256: str
    image_sha256: str
    regions: tuple


def _plan(image, nonce):
    regions = ac.prepare(image, nonce, gate.RESET_REPLAY)
    require(tuple((base, len(data)) for base, data in regions.items()) ==
            ((0x20022000, IMAGE_BYTES), (0x20026000, 2076), (0x20027000, 4)), "sampler layout")
    return regions


class _Sampler(StoppedSession):
    """Only the sampler may stage its fixed mailbox beyond the M1 limit."""

    def _stop_state(self, history, catch):
        require(self._read(t.DHCSR) & t.STATE == gate.HALTED and self._read(t.DEMCR) == catch
                and self._read(t.RESET_HISTORY) == history, "unstable halt")

    def _reset_state(self, baseline, history):
        self._caught()
        self._identity(baseline)
        self._stop_state(history, t.CATCH)
        require(self._read(CFG) == 0 and self._read(AHB) == 20
                and self._read(0x40021000) & ~0xFF00 == 0x83
                and self._read(0x40021030) == 0 and self._read(0x40021054) == 13,
                "not at reset clocks")

    def _place(self, image, nonce):
        for base, data in _plan(image, nonce).items():
            for address, offset, size in t.windows(base, len(data)):
                for pos in range(offset, offset + size, 4 * t.WRITE_WORDS):
                    self._halted()
                    self._address(address + pos - offset, t.WIDTH | t.INCREMENT)
                    chunk = data[pos:min(pos + 4 * t.WRITE_WORDS, offset + size)]
                    count = len(chunk) // 4
                    reply = self._cmd(6, bytes((0, count, 0, t.DRW)) + chunk)
                    require(reply[:3] == bytes((count, 0, 1)), "short sampler write")

    def _install(self, image):
        stack, entry, _ = ac.vectors(image)
        self._halted()
        self._address(VTOR)
        self._reg(t.DRW, ac.BASE)
        require(self._read(VTOR) == ac.BASE, "vector mismatch")
        for selector, value in ((20, 1), (17, stack), (15, entry)):
            self._halted()
            self._address(t.DCRDR)
            self._reg(t.DRW, value)
            self._selector(0x10000 | selector)

    def _register(self, selector):
        require(selector in (15, 16, 17, 20), "unsupported register")
        self._address(t.DCRSR)
        self._reg(t.DRW, selector)
        for _ in range(10):
            state = self._read(t.DHCSR)
            require(state & t.STATE == gate.HALTED, "lost halt")
            if state & t.READY:
                return self._read(t.DCRDR)
        raise t.RecoveryError("core read timeout")

    def _snapshot(self, history, *, stopped):
        self._stop_state(history, 0)
        apb = self._read(APB2)
        require(apb == (12 if stopped else 0), "unexpected GPIO clocks")
        levels = (self._read(0x40010808), self._read(0x40010C08)) if stopped else (0, 0)
        packed = self._register(20)
        require(packed == 1, "special registers")
        sample = gate.Context(
            history, self._read(t.DHCSR), self._read(t.DEMCR), self._read(CFG),
            self._read(AHB), self._read(APB1), apb, self._read(0xE000E010),
            tuple(self._read(0xE000E100 + i) for i in (0, 4, 8)),
            tuple(self._read(0xE000E200 + i) for i in (0, 4, 8)), *levels,
            self._read(VTOR), packed & 1, self._register(16), packed >> 24,
            self._register(15), self._register(17))
        self._stop_state(history, 0)
        return sample

    def _window(self, address, length):
        require(ac.BASE <= address < address + length <= ac.TOP, "outside sampler")
        if length == 2 and address % 2 == 0:
            return self._read_bytes(address & ~3, 4)[address % 4:address % 4 + 2]
        return self._read_bytes(address, length)

    def _release(self):
        # Arm the HID deadline before the first packet of the sole resume.
        self.stage = "released"
        start = monotonic()
        self.stop_limit = start + STOP_SECONDS
        self._debug(t.DHCSR, t.DEBUG_KEY | t.ENABLE)
        while monotonic() < self.stop_limit:
            state = self._read(t.DHCSR)
            now = monotonic()
            require(now <= self.stop_limit, "late stop")
            if state & t.STATE == gate.HALTED:
                self.stop_limit = None
                return (now - start) * 1000
            require(state & t.STATE == t.ENABLE, "unexpected target state")
            sleep(0.001)
        raise TimeoutError("sampler stop deadline")

    def sample(self, baseline, image, history, nonce, approve, evidence):
        bank = t.committed_image(baseline, gate.HISTORY)
        self._preflight(baseline, bank, False, False, evidence)
        require(self._read(t.RESET_HISTORY) == history, "unexpected stock history")
        self._halt()
        self._pulse(baseline, history=history, evidence=evidence)
        capture = gate.ResetCapture(baseline, self.observations[-1], image, nonce)
        self._reset_state(baseline, history)
        require(self._read_bytes(t.FLASH, t.FLASH_BYTES) == bank, "halted bank")
        self._reset_state(baseline, history)
        regions = _plan(image, nonce)
        offer = Proposal(baseline.uid.hex(), history, nonce, sha256(bank).hexdigest(),
                         gate.RESET_REPLAY.hex(), tuple((a, len(d)) for a, d in regions.items()))
        t.preserve(evidence, "proposal.json", json.dumps(asdict(offer)).encode())
        expires = monotonic() + 90
        require(approve(offer) is offer and monotonic() < expires, "approval refused or expired")
        self._reset_state(baseline, history)
        halted = self._read_bytes(t.FLASH, t.FLASH_BYTES)
        require(halted == bank, "changed bank")
        before = self._read_bytes(t.RAM, t.RAM_BYTES)
        require(before[:4] == bytes(4), "boot flag")
        self._reset_state(baseline, history)
        self._place(image, nonce)
        staged = self._read_bytes(t.RAM, t.RAM_BYTES)
        capture.placement(halted, before, staged)
        self._reset_state(baseline, history)
        self._install(image)
        self._debug(t.DEMCR, 0)
        capture.entry(self._snapshot(history, stopped=False), self._window)
        self._identity(baseline)
        self._stop_state(history, 0)
        require(self._deadline - monotonic() > 120, "insufficient verification time")
        elapsed = self._release()
        self._identity(baseline)
        stop = self._snapshot(history, stopped=True)
        capture.stopped(stop, self._window, elapsed)
        # Only the report and private descending stack may have changed.
        after = self._read_bytes(t.RAM, t.RAM_BYTES)
        for start, end in ((t.RAM, ac.MAIL), (ac.MAIL + ac.SIZE, ac.GUARD + 4),
                           (ac.TOP, t.RAM + t.RAM_BYTES)):
            span = slice(start - t.RAM, end - t.RAM)
            require(after[span] == staged[span], "unexpected SRAM change")
        report = after[ac.MAIL - t.RAM:ac.MAIL - t.RAM + ac.SIZE]
        self._stop_state(history, 0)
        t.preserve(evidence, "elapsed.json", json.dumps({"host_ms": elapsed}).encode())
        self._finish()
        self.stage = "sampler halted"
        return capture, stop, report


def launch(path, *, uid, recovery, first, second, template, history, approve, evidence):
    """Only after separate preflight and authorization for one low-first reset."""
    require(history in (COLD, WARM) and callable(approve), "missing launch inputs")
    baseline = t.Baseline.verified(uid, recovery, first, second)
    with template.open("rb") as stream:
        image = stream.read(IMAGE_BYTES + 1)
    nonce = secrets.randbelow(0xFFFFFFFF) + 1
    _plan(image, nonce)
    evidence.mkdir(mode=0o700)
    with win._reports(path, deadline=lambda: session.stop_limit) as exchange:
        session = _Sampler(exchange)
        session.stop_limit = None
        result = session.sample(baseline, image, history, nonce, approve, evidence)
    return Pending(path, baseline, *result)


class Pending:
    """One known-good halt. No automatic recovery, retry or evidence release."""

    def __init__(self, path, baseline, capture, stop, report):
        self._stop = stop
        self._report = report
        self._path = path
        self._baseline = baseline
        self._capture = capture

    def recover(self, *, evidence):
        """Separate operator action. An uncertain launch needs independent diagnosis."""
        capture, self._capture = self._capture, None
        require(capture is not None, "recovery consumed")
        evidence.mkdir(mode=0o700)
        baseline = self._baseline
        bank = t.committed_image(baseline, gate.HISTORY)
        with win._reports(self._path) as exchange:
            fresh = _Sampler(exchange)
            capture.bind_recovery(fresh)
            fresh._preflight(baseline, bank, True, False, evidence)
            require(fresh.initial_status & t.STATE == gate.HALTED
                    and fresh.recovery_history == capture.history, "unexpected recovery state")
            state = fresh._snapshot(capture.history, stopped=True)
            gate.check_context(state, capture.history)
            require((state.pc, state.msp, state.xpsr) == (self._stop.pc, self._stop.msp, self._stop.xpsr),
                    "changed breakpoint")
            capture.reconfirm(fresh._window)
            require(fresh._window(ac.MAIL, ac.SIZE) == self._report, "changed mailbox")
            fresh._stop_state(capture.history, 0)
            fresh._restore(baseline, bank, recovering=True, evidence=evidence)
            require(fresh._read(t.RESET_HISTORY) == capture.history, "changed stock history")
            fresh._finish()
        records = capture.recovered(bank)
        t.preserve(evidence, "records.bin", records)
        return records
