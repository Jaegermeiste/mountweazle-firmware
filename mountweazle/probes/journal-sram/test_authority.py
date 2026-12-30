# SPDX-License-Identifier: MIT
"""Offline checks of the trusted side of the ARM reset boundary."""
from dataclasses import replace
import struct
import unittest

from emulate_authority import Approval, Boot, HaltedSession, PIN_POWER, Owner, Recovery, SOFTWARE
from emulate_store import PAGE, SCSI, UFI, committed

PRIOR = Boot(41, SOFTWARE, struct.pack("<III", 1, 2, 0x07002000), 7, bytes([255]) * (55 * PAGE))
CURRENT = replace(PRIOR, sequence=42)
INSTALL = Approval("install", 0, 1, SCSI)
REQUEST = struct.pack("<5I", 47, 5, 42, 0, len(SCSI)) + SCSI


def approved():
    owner = Owner(PRIOR)
    owner.approve(INSTALL)
    return owner


class HaltedAdmission(unittest.TestCase):
    stop = replace(CURRENT, history=PIN_POWER | SOFTWARE)

    def test_single_use(self):
        for history in (PIN_POWER, PIN_POWER | SOFTWARE):
            handle = object()
            stop = replace(self.stop, history=history)
            session = HaltedSession(handle, stop, uid=PRIOR.uid, expected_store=PRIOR.store)
            self.assertEqual(session.approve(INSTALL), committed(SCSI, 1))
            self.assertTrue(session.consume(handle, stop, REQUEST))
            self.assertFalse(session.consume(handle, stop, REQUEST))

    def test_loss_or_change_burns_decision(self):
        handle = object()
        for actual, observation, request in (
                (object(), self.stop, REQUEST),
                (handle, None, REQUEST),
                (handle, replace(self.stop, history=PIN_POWER), REQUEST),
                (handle, replace(self.stop, sequence=43), REQUEST),
                (handle, replace(self.stop, owners=3), REQUEST),
                (handle, replace(self.stop, uid=b"X" + self.stop.uid[1:]), REQUEST),
                (handle, replace(self.stop, store=b"X" + self.stop.store[1:]), REQUEST),
                (handle, self.stop, REQUEST[:-1]),
                (handle, self.stop, bytearray(REQUEST))):
            session = HaltedSession(handle, self.stop, uid=PRIOR.uid, expected_store=PRIOR.store)
            session.approve(INSTALL)
            self.assertFalse(session.consume(actual, observation, request))
            self.assertFalse(session.consume(handle, self.stop, REQUEST))

    def test_prior_independently_bound(self):
        for uid, store in ((b"X" + PRIOR.uid[1:], PRIOR.store),
                           (PRIOR.uid, PRIOR.store[:-1] + b"X")):
            with self.assertRaises(ValueError):
                HaltedSession(object(), self.stop, uid=uid, expected_store=store)

    def test_ambiguous_approval(self):
        for flags in range(64):
            if flags << 26 not in (PIN_POWER, PIN_POWER | SOFTWARE):
                with self.assertRaises(ValueError):
                    HaltedSession(object(), replace(self.stop, history=flags << 26),
                                  uid=PRIOR.uid, expected_store=PRIOR.store)
        handle = object()
        for cancel in (True, False):
            session = HaltedSession(handle, self.stop, uid=PRIOR.uid, expected_store=PRIOR.store)
            session.approve(INSTALL)
            if cancel:
                session.cancel()
            with self.assertRaises(ValueError):
                session.approve(INSTALL)
            self.assertFalse(session.consume(handle, self.stop, REQUEST))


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


MIXED = replace(PRIOR, sequence=40, history=0x1c000000)
WRITTEN = committed(SCSI, 1) + PRIOR.store[PAGE:]


def recovering():
    supervisor = Recovery(MIXED)
    supervisor.review(replace(MIXED))
    supervisor.observe_clean_boot(PRIOR)
    supervisor.approve(INSTALL)
    return supervisor


class InterruptedAuthorization(unittest.TestCase):
    def test_preserve_every_reset_mask_and_require_clean_evidence(self):
        for mask in range(64):
            flags = (mask << 26) | 0x1234
            observed = replace(PRIOR, history=flags)
            supervisor = Recovery(MIXED)
            supervisor.review(replace(MIXED))
            if mask << 26 == SOFTWARE:
                supervisor.observe_clean_boot(observed)
                self.assertFalse(supervisor.consume(CURRENT, REQUEST))
            else:
                with self.assertRaises(ValueError):
                    supervisor.observe_clean_boot(observed)
                self.assertFalse(supervisor.consume(CURRENT, REQUEST))
            self.assertEqual(supervisor.observations, (MIXED, observed, CURRENT))

    def test_interruption_closes_each_window(self):
        for cut in range(4):
            supervisor = Recovery(MIXED)
            if cut >= 1:
                supervisor.review(MIXED)
            next_boot = PRIOR
            if cut >= 2:
                supervisor.observe_clean_boot(PRIOR)
                next_boot = CURRENT
            if cut == 3:
                supervisor.approve(INSTALL)
            self.assertEqual(supervisor.inspect(next_boot), "unchanged")
            with self.assertRaises(ValueError):
                supervisor.approve(INSTALL)
            self.assertFalse(supervisor.consume(replace(next_boot, sequence=next_boot.sequence + 1), REQUEST))

    def test_lost_delivery_needs_a_new_decision_and_request(self):
        for stale in (True, False):
            supervisor = recovering()
            self.assertTrue(supervisor.consume(CURRENT, REQUEST))
            cut = replace(CURRENT, sequence=43, history=1 << 29)
            self.assertEqual(supervisor.inspect(cut), "unchanged")
            supervisor.review(replace(cut))
            supervisor.observe_clean_boot(replace(PRIOR, sequence=44))
            supervisor.approve(INSTALL)
            fresh = REQUEST[:8] + struct.pack("<I", 45) + REQUEST[12:]
            permit = supervisor.consume(replace(CURRENT, sequence=45), REQUEST if stale else fresh)
            self.assertEqual(bool(permit), not stale)
            with self.assertRaises(ValueError):
                supervisor.approve(INSTALL)

    def test_no_credit_before_delivery_or_for_torn_or_sibling_changes(self):
        for delivered, store in ((False, WRITTEN), (True, WRITTEN[:PAGE - 2] + PRIOR.store[PAGE - 2:]),
                                 (True, WRITTEN[:-1] + bytes(1))):
            supervisor = recovering()
            if delivered:
                self.assertTrue(supervisor.consume(CURRENT, REQUEST))
            observed = replace(CURRENT, sequence=42 + delivered, store=store)
            with self.assertRaises(ValueError):
                supervisor.inspect(observed)
            with self.assertRaises(ValueError):
                supervisor.review(observed)

    def test_partial_first_install_needs_independent_recovery_to_spare(self):
        recovery = Approval("recover-first", 1, 1, SCSI)
        request = struct.pack("<5I", 79, 6, 45, 0, len(SCSI)) + SCSI
        for cut in range(2, PAGE, 2):
            torn = WRITTEN[:cut] + PRIOR.store[cut:]
            observed = replace(CURRENT, sequence=43, store=torn, history=1 << 29)
            old = recovering()
            self.assertTrue(old.consume(CURRENT, REQUEST))
            with self.assertRaises(ValueError):
                old.inspect(observed)
            with self.assertRaises(ValueError):
                old.approve(recovery)

            # An independent inspection supplies a new baseline. The old
            # supervisor stays blocked, even for a matching prefix.
            supervisor = Recovery(observed)
            supervisor.review(replace(observed))
            supervisor.observe_clean_boot(replace(PRIOR, sequence=44, store=torn))
            self.assertEqual(supervisor.approve(recovery), WRITTEN[:PAGE])
            self.assertTrue(supervisor.consume(replace(CURRENT, sequence=45, store=torn), request))
            repaired = torn[:PAGE] + WRITTEN[:PAGE] + torn[2 * PAGE:]
            result = supervisor.inspect(replace(PRIOR, sequence=46, store=repaired))
            self.assertEqual(result, "completed")

    def test_recovery_requires_a_matching_prefix_and_blank_spare(self):
        for torn in (bytes(2) + PRIOR.store[2:], WRITTEN[:2] + PRIOR.store[2:PAGE] + bytes(1) + PRIOR.store[PAGE + 1:]):
            first = replace(MIXED, store=torn)
            supervisor = Recovery(first)
            supervisor.review(replace(first))
            supervisor.observe_clean_boot(replace(PRIOR, store=torn))
            with self.assertRaises(ValueError):
                supervisor.approve(Approval("recover-first", 1, 1, SCSI))
            self.assertFalse(supervisor.consume(replace(CURRENT, store=torn), REQUEST))

    def test_exact_completion_is_accounted_once(self):
        supervisor = recovering()
        self.assertTrue(supervisor.consume(CURRENT, REQUEST))
        observed = replace(CURRENT, sequence=43, history=0x1c000000, store=WRITTEN)
        self.assertEqual(supervisor.inspect(observed), "completed")
        self.assertEqual(supervisor.inspect(replace(observed, sequence=44)), "unchanged")
        self.assertFalse(supervisor.consume(replace(observed, sequence=45, history=SOFTWARE), REQUEST))

    def test_lost_continuity_is_terminal(self):
        for invalid in (None, PRIOR, replace(CURRENT, sequence=44), replace(CURRENT, owners=0),
                        replace(CURRENT, history=-1), replace(CURRENT, store=PRIOR.store[:-1]),
                        replace(CURRENT, uid=bytes(4) + CURRENT.uid[4:])):
            supervisor = recovering()
            with self.assertRaises(ValueError):
                supervisor.consume(invalid, REQUEST)
            with self.assertRaises(ValueError):
                supervisor.review(supervisor.observations[-1])
        supervisor = Recovery(replace(PRIOR, sequence=0xffffffff))
        with self.assertRaises(ValueError):
            supervisor.inspect(replace(PRIOR, sequence=1))

    def test_disagreement_or_repeated_approval_revokes_permission(self):
        for changed in (replace(MIXED, history=SOFTWARE), replace(MIXED, store=WRITTEN)):
            supervisor = Recovery(MIXED)
            with self.assertRaises(ValueError):
                supervisor.review(changed)
            with self.assertRaises(ValueError):
                supervisor.review(MIXED)
        supervisor = recovering()
        with self.assertRaises(ValueError):
            supervisor.approve(INSTALL)
        self.assertFalse(supervisor.consume(CURRENT, REQUEST))


if __name__ == "__main__":
    unittest.main()
