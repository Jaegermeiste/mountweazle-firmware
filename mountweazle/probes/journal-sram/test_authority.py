# SPDX-License-Identifier: MIT
"""Offline checks of the trusted side of the ARM reset boundary."""
from dataclasses import replace
import struct
import unittest

from emulate_authority import Approval, Boot, Owner, SOFTWARE
from emulate_store import PAGE, SCSI, UFI, committed

PRIOR = Boot(41, SOFTWARE, struct.pack("<III", 1, 2, 0x07002000), 7, bytes([255]) * (55 * PAGE))
CURRENT = replace(PRIOR, sequence=42)
INSTALL = Approval("install", 0, 1, SCSI)
REQUEST = struct.pack("<5I", 47, 5, 42, 0, len(SCSI)) + SCSI


def approved():
    owner = Owner(PRIOR)
    owner.approve(INSTALL)
    return owner


class Admission(unittest.TestCase):
    def test_exactly_once(self):
        owner = Owner(PRIOR)
        self.assertEqual(owner.approve(INSTALL), committed(SCSI, 1))
        permit = owner.consume(CURRENT, REQUEST)
        self.assertEqual(permit, PRIOR.uid + struct.pack("<9I", 5, 42, 7, 0x08024800, 0, 1, 42, 0, len(SCSI)) + SCSI)
        self.assertFalse(owner.consume(CURRENT, REQUEST))
        self.assertFalse(Owner(CURRENT).consume(CURRENT, REQUEST))

    def test_reset_matrix(self):
        for mask in range(64):
            flags = mask << 26
            if flags != SOFTWARE:
                with self.subTest(flags=hex(flags)):
                    with self.assertRaises(ValueError):
                        Owner(replace(PRIOR, history=flags)).approve(INSTALL)
                    self.refused(replace(CURRENT, history=flags))

    def refused(self, current, request=REQUEST):
        owner = approved()
        self.assertFalse(owner.consume(current, request))
        self.assertFalse(owner.consume(CURRENT, REQUEST))

    def test_current_evidence(self):
        for sequence in (0, 40, 41, 43, 0x100000000):
            self.refused(replace(CURRENT, sequence=sequence))
        for owners in (*range(7), 8, 15):
            self.refused(replace(CURRENT, owners=owners))
        self.refused(replace(CURRENT, uid=bytes(4) + PRIOR.uid[4:]))
        self.refused(replace(CURRENT, store=PRIOR.store[:-1] + bytes(1)))
        self.refused(None)

    def test_every_request_byte_bound(self):
        for i, byte in enumerate(REQUEST):
            self.refused(CURRENT, REQUEST[:i] + bytes([byte ^ 1]) + REQUEST[i + 1:])
        for invalid in (REQUEST[:-1], REQUEST + bytes(1), bytearray(REQUEST)):
            self.refused(CURRENT, invalid)

    def test_ineligible_prior(self):
        for invalid in (None, replace(PRIOR, sequence=0), replace(PRIOR, sequence=0xffffffff),
                        replace(PRIOR, owners=6), replace(PRIOR, uid=bytes(12)),
                        replace(PRIOR, store=bytearray(PRIOR.store))):
            with self.assertRaises(ValueError):
                Owner(invalid).approve(INSTALL)

    def test_missed_handoff_cannot_be_authorized_late(self):
        owner = Owner(PRIOR)
        self.assertFalse(owner.consume(CURRENT, REQUEST))
        with self.assertRaises(ValueError):
            owner.approve(INSTALL)
        self.assertFalse(owner.consume(CURRENT, REQUEST))

    def test_competing_approval_cancels_both(self):
        owner = approved()
        with self.assertRaises(ValueError):
            owner.approve(replace(INSTALL, candidate=UFI))
        self.assertFalse(owner.consume(CURRENT, REQUEST))

    def test_wrong_target_or_generation(self):
        for invalid in (replace(INSTALL, page=1), replace(INSTALL, generation=2),
                        replace(INSTALL, candidate=bytearray(SCSI)), Approval("critical", 8, 1, SCSI),
                        Approval("unknown", 0, 1, SCSI), Approval("recover-first", 1, 1, SCSI)):
            owner = Owner(PRIOR)
            with self.assertRaises(ValueError):
                owner.approve(invalid)
            self.assertFalse(owner.consume(CURRENT, REQUEST))


if __name__ == "__main__":
    unittest.main()
