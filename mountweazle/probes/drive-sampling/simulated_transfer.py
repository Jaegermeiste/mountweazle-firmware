# SPDX-License-Identifier: MIT
"""Sampler packet rehearsal. Only the in-memory test probe is constructed."""
import struct

import acquisition as ac
import maintenance_transfer as t
from maintenance_authority import StoppedSession
from test_acquisition import VTOR
from test_binding import RecoveryProbe


class SamplerProbe(RecoveryProbe):
    """Reject packets outside the prepared regions, including window crossings."""

    def __init__(self, history):
        super().__init__(history)
        self.transfer_count = 0
        self.core = {}
        self.placing = False

    def _pin(self, data):
        answer = super()._pin(data)
        if self.pin:
            self.core.clear()
        return answer

    def _held(self):
        t.require(self.pulses == 1 and self.pin and self.regs[t.DEMCR] == t.CATCH
                  and self.regs[t.DHCSR] & t.STATE == t.HALT | t.ENABLE | t.STOP,
                  "outside reset catch")

    def _block(self, data):
        index, count, request = struct.unpack_from("<BHB", data)
        if request != t.DRW:
            return super()._block(data)
        self._held()
        size = count * 4
        start = self.tar
        t.require(self.placing and not index and 0 < count <= 14 and start % 4 == 0
                  and self.csw == 0x23000052 and start % 1024 + size <= 1024,
                  "invalid packet")
        t.require(any(base <= start and start + size <= base + len(region)
                      for base, region in self.regions.items()), "outside sampler")
        self.transfer_count += 1
        offset = start - t.RAM
        self.ram[offset:offset + size] = data[4:4 + size]
        self.tar += size
        self.last_write_reset = self.pulses
        if self.transfer_count == 17:
            if self.fault == "interrupted":
                raise TimeoutError("partial transfer")
            if self.fault == "short":
                return bytes((count - 1, 0, 1))
            if self.fault == "adjacent":
                self.ram[ac.BASE - t.RAM - 1] ^= 1
        self.written += size
        return bytes((count, 0, 1))

    def _debug(self, address, value):
        if address not in (VTOR, t.DCRDR, t.DCRSR) or not self.placing:
            return super()._debug(address, value)
        self._held()
        if address == VTOR:
            t.require(value == ac.BASE, "wrong vector table")
            self.regs[address] = value
        elif address == t.DCRDR:
            self.regs[address] = value
        elif value & 0x10000:
            selector = value & 0xFFFF
            t.require(selector in (20, 17, 15), "wrong register")
            self.core[selector] = self.regs[t.DCRDR]
            if self.fault == "wrong-pc" and selector == 15:
                self.core[selector] ^= 2
        else:
            self.regs[t.DCRDR] = self.core[value]

    def place(self, capture):
        s = self.session
        t.require(type(s) is StoppedSession and s._exchange == self.exchange, "model only")
        self.regions = ac.prepare(capture.image, capture.nonce, capture.digest)
        self.placing = True
        try:
            for base, data in self.regions.items():
                for address, offset, size in t.windows(base, len(data)):
                    for pos in range(offset, offset + size, 4 * t.WRITE_WORDS):
                        s._halted()
                        s._address(address + pos - offset, t.WIDTH | t.INCREMENT)
                        chunk = data[pos:min(offset + size, pos + 4 * t.WRITE_WORDS)]
                        count = len(chunk) // 4
                        reply = s._cmd(6, bytes((0, count, 0, t.DRW)) + chunk)
                        t.require(reply[:3] == bytes((count, 0, 1)), "short write")
        finally:
            self.placing = False

    def install_entry(self, image):
        s = self.session
        t.require(type(s) is StoppedSession and s._exchange == self.exchange, "model only")
        self._held()
        self.placing = True
        try:
            self.core[16] = 1 << 24  # Thumb state inherited from reset
            stack, entry, _ = ac.vectors(image)
            values = ((20, 1), (17, stack), (15, entry))
            s._address(VTOR)
            s._reg(t.DRW, ac.BASE)
            t.require(s._read(VTOR) == ac.BASE, "wrong VTOR")
            for selector, value in values:
                s._halted()
                s._address(t.DCRDR)
                s._reg(t.DRW, value)
                s._selector(0x10000 | selector)
            for selector, value in (*values, (16, 1 << 24)):
                s._selector(selector)
                t.require(s._read(t.DCRDR) == value, "entry readback")
        finally:
            self.placing = False
