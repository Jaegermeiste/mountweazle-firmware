# SPDX-License-Identifier: MIT
"""Replay the December 24 stock control and inject faults without a USB backend."""
import unittest

from swd_recovery import Reconnect, RecoveryError, verify_reset

# Independent wire literals so an incorrect register or mask cannot self-validate.
REQUESTS = [bytes.fromhex(value) for value in (
    "000102", "00010800000000", "000106", "00010004000000",
    "000106", "00010800000000", "000106")]
RECOVERY = [bytes.fromhex(value) for value in (
    "01017714a02b", "0004", "010160000000", "0101",
    "010140000000", "0101", "010140000000")]
CLEAN = [RECOVERY[0], RECOVERY[5], RECOVERY[6]]
NORMAL = (0x01010000, 0x01010000)
PULSE = (0x03010000, 0x01010000)


class ReconnectTests(unittest.TestCase):
    def replay(self, replies, *, post=True, error=None):
        session = Reconnect()
        sent = []

        def transfer(request):
            sent.append(request)
            reply = replies[len(sent) - 1]
            if isinstance(reply, Exception):
                raise reply
            return reply

        if error:
            with self.assertRaises(error):
                session.select(transfer, after_reset=post)
        else:
            self.assertEqual(session.select(transfer, after_reset=post), len(replies) == 7)
        with self.assertRaises(RecoveryError):
            session.select(transfer, after_reset=True)
        self.assertEqual(sent, REQUESTS[:len(replies)])
        self.assertEqual(len(session.trace), len(sent))
        return session.trace

    def test_inherited_power_requires_two_matching_reads(self):
        powered = bytes.fromhex("0101400000f0")
        for post, second in ((False, CLEAN[2]), (True, powered), (False, RECOVERY[2])):
            replies = iter([*CLEAN[:2], powered, second])
            sent = []
            def transfer(payload):
                sent.append(payload)
                return next(replies)
            with self.assertRaises(RecoveryError):
                Reconnect().select(transfer, recovering=True, after_reset=post)
            self.assertEqual(sent, REQUESTS[:3] if post else REQUESTS[:3] + [REQUESTS[2]])

    def test_clean_select_never_clears(self):
        for post in (False, True):
            self.replay(CLEAN, post=post)
            self.replay(CLEAN[:2] + [RECOVERY[2]], post=post, error=RecoveryError)

    def test_known_fault_and_padded_hid(self):
        for replies in (RECOVERY, [reply.ljust(63, b"\xff") for reply in RECOVERY]):
            trace = self.replay(replies)
            self.assertEqual([record[1] for record in trace], RECOVERY)

    def test_windows_reports_fail_closed_at_each_step(self):
        reports = [(b"\x00\x05" + value).ljust(65, b"\xff") for value in RECOVERY]
        requests = [(b"\x00\x05" + value).ljust(65, b"\x00") for value in REQUESTS]

        def exchange(request):
            sent.append(request)
            return replies[len(sent) - 1]

        sent, replies = [], reports
        self.assertTrue(Reconnect().select_hid(exchange, after_reset=True))
        self.assertEqual(sent, requests)
        for index, report in enumerate(reports):
            for wrong in (None, report[:-1], report + b"x", b"\x01" + report[1:],
                          b"\x00\x06" + report[2:]):
                sent, replies = [], reports[:index] + [wrong]
                attempt = Reconnect()
                with self.assertRaises(RecoveryError):
                    attempt.select_hid(exchange, after_reset=True)
                with self.assertRaises(RecoveryError):
                    attempt.select(exchange)
                self.assertEqual(sent, requests[:index + 1])

    def test_initial_identity_and_authority(self):
        self.replay([bytes.fromhex("01017714a12b")], error=RecoveryError)
        for post in (False, None, 1, "yes"):
            self.replay(RECOVERY[:2], post=post, error=RecoveryError)

    def test_only_exact_fault_permits_clear(self):
        for index in (2, 4, 6):
            for bit in range(32):
                corrupted = bytearray(RECOVERY[index])
                corrupted[2 + bit // 8] ^= 1 << (bit % 8)
                self.replay(RECOVERY[:index] + [bytes(corrupted)], error=RecoveryError)

    def test_every_transfer_is_terminal_on_error(self):
        for index, valid in enumerate(RECOVERY):
            for bad in (None, b"", valid[:-1], valid + b"x", bytes(64),
                        b"\x00\x02", b"\x00\x08", b"\x01\x09", b"\x02\x01",
                        b"\x00\x04", TimeoutError(), OSError()):
                if bad == valid:
                    continue
                with self.subTest(index=index, bad=bad):
                    error = type(bad) if isinstance(bad, Exception) else RecoveryError
                    self.replay(RECOVERY[:index] + [bad], error=error)

    def test_only_one_reset_and_no_halt(self):
        verify_reset(NORMAL, PULSE, NORMAL)
        for index in range(3):
            for malformed in ((), (0,), (-1, 0), (0, 1 << 32), (True, 0)):
                pairs = [NORMAL, PULSE, NORMAL]
                pairs[index] = malformed
                with self.assertRaises(RecoveryError):
                    verify_reset(*pairs)
            for bit in (17, 19, 25):
                for sample in range(2):
                    pairs = [list(pair) for pair in (NORMAL, PULSE, NORMAL)]
                    pairs[index][sample] ^= 1 << bit
                    with self.assertRaises(RecoveryError):
                        verify_reset(*pairs)


if __name__ == "__main__":
    unittest.main()
