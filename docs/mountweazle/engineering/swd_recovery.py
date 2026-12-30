# SPDX-License-Identifier: MIT
"""Bounded Treedix SWD reconnect policy. No device discovery, reset or memory I/O."""

from dataclasses import dataclass, field
from struct import Struct

# Single-transfer CMSIS-DAP payloads, after stripping the HID and command IDs.
# ADIv5 DP addresses 0, 4 and 8. Request bit 1 selects a read, bit 0 stays
# clear (no access port). A write to address zero addresses ABORT.
HID_PREFIX = b"\x00\x05"  # Windows report ID and DAP_Transfer command
HID_BYTES = 65
WORD = Struct("<I")
READ_ID = b"\x00\x01\x02"
READ_STATUS = b"\x00\x01\x06"
SELECT_ZERO = b"\x00\x01\x08" + WORD.pack(0)
CLEAR_STICKY_ERROR = b"\x00\x01\x00" + WORD.pack(1 << 2)
OK = b"\x01\x01"
FAULT = b"\x00\x04"

DPIDR = 0x2BA01477
READ_OK = 1 << 6
POWERED_IDLE = 0xF0000040  # Both DP power request/ack pairs, READOK only.
STICKY_ERROR = 1 << 5

# Cortex-M DHCSR status bits. Reading DHCSR consumes the reset indication.
RESET = 1 << 25
LOCKUP = 1 << 19
HALT = 1 << 17


class RecoveryError(ValueError):
    """Stop this session. Never automatically repeat the reset or the connection."""


@dataclass
class Reconnect:
    """One instance per verified probe session, including on transport failure.

    transfer(payload) returns one decoded DAP_Transfer result, either trimmed
    or the 63-byte remainder of a 64-byte HID report. The transport verifies
    the command echo, enforces its timeout and must not retry a failed command.
    """

    trace: list = field(default_factory=list, init=False)
    _used: bool = field(default=False, init=False)

    def _exchange(self, transfer, name, request, *, allow_fault=False):
        self.trace.append((name, None))
        reply = transfer(request)
        if not isinstance(reply, bytes):
            raise RecoveryError(f"{name}: invalid response type")
        self.trace[-1] = (name, reply[:6] if request in (READ_ID, READ_STATUS) else reply[:2])
        if allow_fault and reply[:2] == FAULT and len(reply) in (2, 63):
            return False
        size = 6 if request in (READ_ID, READ_STATUS) else 2
        if reply[:2] != OK or len(reply) not in (size, 63):
            raise RecoveryError(f"{name}: failed or malformed transfer")
        return WORD.unpack_from(reply, 2)[0] if size == 6 else True

    def select_hid(self, exchange, *, after_reset=False, recovering=False):
        """Use one bounded Windows report exchange per transfer, without discovery."""
        def transfer(request):
            report = (HID_PREFIX + request).ljust(HID_BYTES, b"\x00")
            reply = exchange(report)
            if not isinstance(reply, bytes) or len(reply) != HID_BYTES or not reply.startswith(HID_PREFIX):
                raise RecoveryError("short, oversized or unrelated HID report")
            return reply[len(HID_PREFIX):]

        return self.select(transfer, after_reset=after_reset, recovering=recovering)

    def select(self, transfer, *, after_reset=False, recovering=False):
        """Return True only if one observed SELECT fault was cleared and verified."""
        if self._used:
            raise RecoveryError("reconnect already consumed")
        self._used = True
        if self._exchange(transfer, "identity", READ_ID) != DPIDR:
            raise RecoveryError("unexpected debug port")
        selected = self._exchange(transfer, "select", SELECT_ZERO,
                                  allow_fault=after_reset is True)
        status = self._exchange(transfer, "status", READ_STATUS)
        if selected:
            # A stopped session can own both power requests until _finish.
            # Only a fresh recovery may inherit this exact stable state.
            if recovering is True and after_reset is False and status == POWERED_IDLE:
                if self._exchange(transfer, "confirm power", READ_STATUS) != POWERED_IDLE:
                    raise RecoveryError("unstable inherited debug power")
                return False
            if status != READ_OK:
                raise RecoveryError("unexpected initial status")
            return False

        # Only the measured post-reset signature. Never clear a second flag,
        # cancel a pending AP transfer, or replay a previous memory operation.
        if status != READ_OK | STICKY_ERROR:
            raise RecoveryError("unrecognized SELECT fault")
        self._exchange(transfer, "clear", CLEAR_STICKY_ERROR)
        if self._exchange(transfer, "verify clear", READ_STATUS) != READ_OK:
            raise RecoveryError("sticky error did not clear cleanly")
        self._exchange(transfer, "retry select", SELECT_ZERO)
        if self._exchange(transfer, "verify select", READ_STATUS) != READ_OK:
            raise RecoveryError("unexpected retry status")
        return True


def verify_reset(control, after_reset, reconnect):
    """Verify three consecutive DHCSR pairs, with one deliberate pulse between pairs."""
    for pair, expected in ((control, 0), (after_reset, RESET), (reconnect, 0)):
        if len(pair) != 2 or any(type(word) is not int or not 0 <= word <= 0xFFFFFFFF
                                 for word in pair):
            raise RecoveryError("expected two 32-bit status samples")
        first, second = pair
        if (first | second) & (HALT | LOCKUP) or first & RESET != expected or second & RESET:
            raise RecoveryError("unexpected reset, halt or lockup history")
