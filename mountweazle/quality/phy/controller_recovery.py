# SPDX-License-Identifier: MIT
"""Independent USB controller placement and recovery. Synthetic packets only."""
from hashlib import sha256
import struct
from unittest.mock import patch

import unicorn as uc
from unicorn import arm_const as arm

import maintenance_transfer as swd
from binding import HISTORY
from irq_replay import GUARD
from sram_replay import Ram, packets
from test_binding import BANK, BASELINE, COLD
from test_reset_binding import Board, VTOR

UPPER = slice(Ram.base - swd.RAM, swd.RAM_BYTES)


def proposal(image, control):
    # Test-local binding, never a live image pin or operator authorization.
    return sha256(BANK + BASELINE.uid + struct.pack("<II", COLD, Ram.base) + control + image).digest()


class Target(Board):
    """One packet model, one upload attempt. No exchange argument or USB access."""

    def _debug(self, address, value):
        if address == VTOR and self.placing:
            self._held()
            assert value == Ram.base
            self.regs[address] = value
            return
        super()._debug(address, value)

    def _pin(self, data):
        result = super()._pin(data)
        if self.pin:
            # Model peripheral and exception state lost at a pin reset.
            self.regs[0x4002101c] = self.regs[0xe000e010] = 0
            self.regs[0xe000e100] = self.regs[0xe000e200] = 0
        return result

    def stage_usb(self, image, control, approved):
        swd.require(not self.placed, "placement consumed")
        self.placed = True
        session = self.session
        session._caught()
        session._identity(BASELINE)
        swd.require(self.observation.consistent() and session._read(swd.RESET_HISTORY) == COLD,
                    "unexpected history")
        swd.require(session._read_bytes(swd.FLASH, swd.FLASH_BYTES) == BANK, "halted bank")
        swd.require(approved == proposal(image, control), "proposal mismatch")
        before = session._read_bytes(swd.RAM, swd.RAM_BYTES)
        expected = bytearray(before)
        self.regions = {Ram.base: image, Ram.control: control, Ram.boot_base - len(GUARD): GUARD}
        self.placing = True
        try:
            for base, region in self.regions.items():
                expected[base - swd.RAM:base - swd.RAM + len(region)] = region
                for addr, offset, size in packets(base, len(region), swd.WRITE_WORDS):
                    session._halted()
                    session._address(addr, swd.WIDTH | swd.INCREMENT)
                    packet = bytes((0, size // 4, 0, swd.DRW)) + region[offset:offset + size]
                    reply = session._cmd(6, packet)
                    swd.require(reply[:3] == bytes((size // 4, 0, 1)), "short transfer")
            self.placing = False
            session._caught()
            if self.fault == "outside":
                self.ram[UPPER.start - 1] ^= 1
            observed = session._read_bytes(swd.RAM, swd.RAM_BYTES)
            swd.require(observed == expected, "altered SRAM")
            session._identity(BASELINE)
            session._caught()
            self.placing = True
            self.core[16] = 1 << 24
            session._address(VTOR)
            session._reg(swd.DRW, Ram.base)
            stack, vector = struct.unpack_from("<II", image)
            values = ((20, 1), (17, stack), (15, vector & ~1))
            for selector, value in values:
                session._address(swd.DCRDR)
                session._reg(swd.DRW, value)
                session._selector(selector | 0x10000)
            for selector, value in (*values, (16, 1 << 24)):
                session._selector(selector)
                swd.require(session._read(swd.DCRDR) == value, "entry mismatch")
            swd.require(session._read(VTOR) == Ram.base and session._read(swd.RESET_HISTORY) == COLD,
                        "changed entry state")
            session._halted()
            return observed[UPPER]
        finally:
            self.placing = False

    def independent_recovery(self):
        swd.require(not self.recovery_started, "recovery consumed")
        swd.require(self.regs[swd.RESET_HISTORY] == COLD, "unexpected recovery history")
        self.recovery_started = True
        previous = self.banks
        writes = self.written
        fresh = swd.Session(self.exchange)
        fresh.recover_committed(BASELINE, HISTORY)
        assert self.pins[-2:] == [(0, previous + 3), (128, previous + 3)]
        assert self.banks == previous + 5 and self.written == writes and self.flash == BANK
        assert self.pulses == 2 and self.resumes == 1 and fresh.stage == "stock verified"


def negative_controls(image, control, approved):
    target = Target(COLD)
    target.catch(COLD)
    for digest, expected in ((bytes(32), "proposal mismatch"), (approved, "placement consumed")):
        try:
            target.stage_usb(image, control, digest)
        except ValueError as error:
            assert expected in str(error)
        else:
            raise AssertionError(expected)
        assert not target.written and target.pulses == 1 and not target.resumes

    target.regs[swd.RESET_HISTORY] |= 1 << 29
    try:
        target.independent_recovery()
    except ValueError as error:
        assert "unexpected recovery history" in str(error)
    else:
        raise AssertionError("accepted unexpected watchdog reset")
    assert target.pulses == 1 and not target.resumes

    for copy in range(1, 6):
        target = Target(COLD)
        target.catch(COLD)
        target.damage = target.banks + copy
        try:
            target.independent_recovery()
        except ValueError:
            assert target.banks == target.damage and target.flash != BANK
            assert target.pulses == 1 + int(copy > 3) and target.resumes == int(copy > 4)
            assert not target.written
        else:
            raise AssertionError(f"accepted corrupted bank {copy}")


def run(model, image, symbols, listing):
    control = struct.pack("<8I", 0, 0, 0, 0, 0xffffffff, 0xffffffff, 0, 0x4d325553)
    approved = proposal(image, control)

    class Linked(model):
        def place(self, words):
            self.target = Target(COLD)
            self.target.ram[UPPER] = self.cpu.mem_read(self.base, swd.RAM_BYTES - UPPER.start)
            self.target.catch(COLD)
            observed = self.target.stage_usb(self.image, words, approved)
            self.cpu.mem_write(self.base, observed)
            self.vtor = self.target.regs[VTOR]
            self.cpu.reg_write(arm.UC_ARM_REG_PRIMASK, self.target.core[20])
            assert self.load(self.base) == self.target.core[17]
            assert self.load(self.base + 4) == self.target.core[15] | 1

        def detach(self, running):
            target = self.target
            expected = "board_loop" if running else "board_stop"
            assert self.cpu.reg_read(arm.UC_ARM_REG_PC) == symbols[expected]
            assert self.load(0x40021024) == COLD
            target.ram[UPPER] = self.cpu.mem_read(self.base, swd.RAM_BYTES - UPPER.start)
            target.regs.update({0x40021004: self.load(0x40021004), 0x40021018: self.load(0x40021018),
                                0x4002101c: self.load(0x4002101c), 0xe000e010: self.timer,
                                0xe000e100: self.enabled, 0xe000e200: self.pending, VTOR: self.vtor,
                                swd.DHCSR: swd.READY | swd.ENABLE | (0 if running else swd.HALT | swd.STOP)})
            target.independent_recovery()

    with patch.object(swd, "sleep"):
        negative_controls(image, control, approved)
        for fault, reason in (("interrupted", "partial transfer"), ("short", "short transfer"),
                              ("outside", "altered SRAM"), ("wrong-pc", "entry mismatch")):
            target = Target(COLD)
            target.catch(COLD)
            target.fault = fault
            try:
                target.stage_usb(image, control, approved)
            except (TimeoutError, ValueError) as error:
                assert reason in str(error), str(error)
            else:
                raise AssertionError(f"accepted {fault}")
            assert not target.resumes and target.pulses == 1
            target.independent_recovery()
        Linked(image, symbols, listing, False, "timer frozen").detach(False)
        running = Linked(image, symbols, listing, False)
        running.cpu.hook_add(uc.UC_HOOK_INTR, running.exception_return)
        running.reset_bus()
        for _ in range(500):
            running.turn()
        running.lease()
        assert running.output() >> 8 == 2
        running.detach(True)
    print("Recovery refusals: wrong proposal, replay, unexpected reset and five bank changes passed")
    print("Controller recovery: interrupted, short, adjacent, wrong PC, startup halt and lost session passed")
