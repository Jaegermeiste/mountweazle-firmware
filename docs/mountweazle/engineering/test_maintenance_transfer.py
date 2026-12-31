# SPDX-License-Identifier: MIT
"""Offline packet-level Treedix model. Never discover USB devices."""
from hashlib import sha256
from pathlib import Path
import struct
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

import maintenance_transfer as transfer

WORD = struct.Struct("<I")
RAM = 0x20000000
FLASH = 0x08000000
UID = bytes.fromhex("010203040506070809200007")
STOCK = struct.pack("<II", 0x20000630, 0x080009D1).ljust(262144, b"\xff")
IMAGE = struct.pack("<128I", 0x20028000, 0x20000E61, *([0x20000B29] * 126)).ljust(24268, b"\0")
BASELINE = transfer.Baseline(UID, STOCK)
STEPS = (transfer.Step(15, "install", 0, 1, b"first"),
         transfer.Step(17, "critical", 8, 1, b""),
         transfer.Step(18, "replace", 1, 2, b"second"),
         transfer.Step(19, "routine", 12, 1, b""),
         transfer.Step(20, "replace", 0, 3, b"first"))


class Probe:
    def __init__(self, fault=""):
        self.fault = fault
        self.ram = bytearray(b"\xA5" * 229376)
        self.ram[:4] = bytes(4)
        self.flash = bytearray(STOCK)
        self.regs = {
            0xE0042000: 0x70050242, 0xE000ED00: 0x410FC241, 0xE0042004: 0,
            0x4002200C: 0, 0x40022010: 128, 0x4002201C: 0x03FFFFFC, 0x40022020: 0xFFFFFFFF,
            0x1FFFF7E0: 256, 0x1FFFF810: 510, 0xE000EDF0: 0x10000, 0xE000EDFC: 0,
            0xE000ED08: 0x08004000, 0x40021004: 0xA869E40A, 0xE000E018: 100,
            0x40021024: 0x18000003, 0x40021014: 1, 0x40021018: 0, 0x4002101C: 0, 0xE000E010: 0,
        }
        for offset in (0, 4, 8):
            self.regs[0xE000E100 + offset] = self.regs[0xE000E200 + offset] = 0
        self.csw, self.tar, self.select = 0x23000040, 0, 0
        self.power = False
        self.pulses = self.resumes = self.written = self.reports = 0
        self.last_write_reset = 0
        self.pin = 128

    def _pin(self, data):
        level, mask, wait = struct.unpack_from("<BBI", data)
        assert mask == 128 and wait == 10000
        if level and not self.pin:
            self.pulses += 1
            self.regs[0x40021024] |= 1 << 26
            if self.fault == "lost-history":
                self.regs[0x40021024] &= ~(1 << 28)
            if self.fault == "watchdog" and self.pulses == 2:
                self.regs[0x40021024] |= 1 << 29
            assert self.regs[0xE000EDFC] == 1
            self.regs[0xE000EDF0] = 0x02030003
            if self.fault == "miss" or (self.fault == "late" and self.pulses == 2):
                self.regs[0xE000EDF0] = 0x02010001
            if self.fault == "dma":
                self.regs[0x40021014] = 1
            else:
                self.regs[0x40021014] = 0x14
            if self.fault == "changed" and self.pulses == 2:
                self.flash[-1] ^= 1
        self.pin = level
        return bytes([128 if self.fault == "pin" else level])

    def _debug(self, address, value):
        if address == 0xE000EDF0:
            assert value in (0xA05F0003, 0xA05F0001, 0xA05F0000)
            if value == 0xA05F0001:
                assert self.pulses > self.last_write_reset and self.regs[0xE000EDFC] == 0
                self.resumes += 1
            self.regs[address] = 0x10000 | (value & 3) | ((value & 2) << 16)
        elif address == 0xE000EDFC:
            assert value in (0, 1)
            self.regs[address] = value
        elif address == 0xE000EDF4:
            self.regs[0xE000EDF8] = {15: 0x080009D0, 17: 0x20000630}[value]
            if self.fault == "vector":
                self.regs[0xE000EDF8] ^= 8
        else:
            raise AssertionError(f"unexpected single write {address:#x}")

    def _single(self, data):
        assert data[:2] == b"\x00\x01"
        request = data[2]
        word = WORD.unpack_from(data, 3)[0]
        result = 0
        if request == 2:
            result = 0x2BA01477
        elif request == 6:
            result = 0xF0000040 if self.power else 0x40
        elif request == 4:
            self.power = bool(word)
        elif request == 8:
            self.select = word
        elif request == 1:
            self.csw = word
        elif request == 3:
            result = self.csw
        elif request == 5:
            self.tar = word
        elif request == 7:
            result = self.tar
            if self.fault == "tar" and self.tar == RAM + 512:
                result ^= 4
        elif request == 13:
            self._debug(self.tar, word)
        elif request == 15:
            if self.select == 240:
                result = 0x24770011
            elif self.tar == RAM:
                result = WORD.unpack_from(self.ram)[0]
            else:
                result = self.regs[self.tar]
                if self.tar == 0xE000EDF0:
                    self.regs[self.tar] &= ~0x02000000
                if self.tar == 0xE000E018:
                    self.regs[self.tar] += 1
        else:
            raise AssertionError(request)
        return b"\x01\x01" + WORD.pack(result)

    def _block(self, data):
        index, count, request = struct.unpack_from("<BHB", data)
        size = count * 4
        start = self.tar
        assert index == 0 and self.csw == 0x23000052 and 0 < count <= 15
        assert start % 1024 + size <= 1024
        self.tar += size
        result = b""
        if request == 13:
            assert count <= 14 and self.regs[0xE000EDF0] == 0x30003
            assert self.pin and self.pulses and self.regs[0xE000EDFC] == 1
            offset = start - RAM
            assert 512 <= offset < offset + size <= 24780 or 36864 <= offset < offset + size <= 155648
            self.last_write_reset = self.pulses
            self.ram[offset:offset + size] = data[4:4 + size]
            self.written += size
            if self.written == 56:
                if self.fault == "timeout":
                    raise TimeoutError("partial transfer")
                if self.fault == "short":
                    return bytes([count - 1, 0, 1])
                if self.fault == "halt":
                    self.regs[0xE000EDF0] |= 1 << 25
                if self.fault == "adjacent":
                    self.ram[511] ^= 1
                if self.fault == "corrupt":
                    self.ram[512] ^= 1
        elif request == 15:
            if start == 0x1FFFF7E8:
                result = UID
            elif FLASH <= start < FLASH + len(self.flash):
                result = self.flash[start - FLASH:start - FLASH + size]
            else:
                assert RAM <= start < RAM + len(self.ram)
                result = self.ram[start - RAM:start - RAM + size]
            assert len(result) == size
        else:
            raise AssertionError(request)
        return bytes([count, 0, 1]) + result

    def exchange(self, report):
        self.reports += 1
        assert len(report) == 65 and not report[0]
        code, data = report[1], report[2:]
        if code == 0:
            item = {2: b"DAPLink CMSIS-DAP", 9: b"0259", 255: b"@"}[data[0]]
            answer = bytes([len(item)]) + item
        elif code == 2:
            answer = b"\1"
        elif code == 5:
            answer = self._single(data)
        elif code == 6:
            answer = self._block(data)
        elif code == 16:
            answer = self._pin(data)
        else:
            assert code in (3, 4, 17, 18, 19)
            answer = b"\0"
        return (report[:2] + answer).ljust(65, b"\0")


class TransferTests(unittest.TestCase):
    def setUp(self):
        delay = patch.object(transfer, "sleep")
        delay.start()
        self.addCleanup(delay.stop)
        # CI uses a zero-filled, non-executable surrogate with the same vectors.
        digest = patch.object(transfer, "IMAGE_DIGEST", sha256(IMAGE).hexdigest())
        digest.start()
        self.addCleanup(digest.stop)

    def test_low_first_reset_and_release_failures(self):
        # This probe resets on a redundant HIGH. Check the wire order even
        # when an earlier software-reset flag could hide another reset.
        for fault in ("ok", "expired", "expire-low", "lost-low", "lost-high", "stuck-low", "pin"):
            with self.subTest(fault=fault):
                probe = Probe(fault)
                levels = []

                def exchange(report):
                    if not probe.pin:
                        self.assertEqual(report[1:4], bytes((16, 128, 128)))
                    if report[1] != 16:
                        if (fault == "expired" and report[1] == 5 and report[4] == 15
                                and probe.tar == transfer.RESET_HISTORY and probe.regs[transfer.DEMCR]):
                            session._deadline = 0
                        return probe.exchange(report)
                    level = report[2]
                    levels.append(level)
                    self.assertNotEqual(level, probe.pin)
                    reply = probe.exchange(report)
                    if not level and fault == "expire-low":
                        session._deadline = 0
                    if (level, fault) in ((0, "lost-low"), (128, "lost-high")):
                        raise TimeoutError(fault)
                    if level and fault == "stuck-low":
                        return reply[:2] + bytes(1) + reply[3:]
                    return reply

                session = transfer.Session(exchange)
                if fault == "ok":
                    session.transfer(BASELINE, IMAGE)
                    self.assertEqual(levels, [0, 128, 0, 128])
                    self.assertEqual(probe.resumes, 1)
                else:
                    with self.assertRaises((transfer.RecoveryError, TimeoutError)):
                        session.transfer(BASELINE, IMAGE)
                    self.assertEqual(levels, [] if fault == "expired" else [0, 128])
                    self.assertFalse(probe.written or probe.resumes)

    def test_standalone_release_never_reaches_the_probe(self):
        session = transfer.Session(lambda _: self.fail("unexpected command"))
        with self.assertRaisesRegex(transfer.RecoveryError, "reset sequence"):
            session._cmd(16, bytes((128, 128)) + WORD.pack(10000))

    def test_recovery_history_change(self):
        class ChangedAtHalt(Probe):
            def _debug(self, address, value):
                super()._debug(address, value)
                if address == transfer.DHCSR and value == transfer.DEBUG_KEY | transfer.ENABLE | transfer.STOP:
                    self.regs[transfer.RESET_HISTORY] |= 1 << 29

        for probe, count in ((ChangedAtHalt(), 0), (Probe("lost-history"), 1)):
            with TemporaryDirectory() as root:
                folder = Path(root) / "recovery"
                with self.assertRaises(transfer.RecoveryError):
                    transfer.Session(probe.exchange).recover(BASELINE, evidence=folder)
                self.assertTrue((folder / "preflight.bin").exists())
                self.assertEqual((folder / "reset.json").exists(), bool(count))
                self.assertEqual((probe.pulses, probe.resumes), (count, 0))

    def test_halted_recovery_pair(self):
        for committed in (False, True):
            expected = transfer.committed_image(BASELINE, STEPS) if committed else STOCK
            for fault in ("first", "second", "history", "controller", "disk", "none"):
                with self.subTest(committed=committed, fault=fault), TemporaryDirectory() as root:
                    folder = Path(root) / "attempt"
                    probe = Probe()
                    probe.flash[:] = expected
                    session = transfer.Session(probe.exchange)
                    save = transfer.preserve

                    def capture(directory, name, data):
                        if name == "halted.json" and fault == "first":
                            probe.flash[-1] ^= 1
                        if name == "halted-A.bin" and fault == "second":
                            probe.flash[-1] ^= 1
                        if name == "halted-B.bin":
                            if fault == "disk":
                                raise OSError("full")
                            if fault == "history":
                                probe.regs[transfer.RESET_HISTORY] |= 1 << 29
                            if fault == "controller":
                                probe.regs[0x40022010] = 0
                        save(directory, name, data)

                    def recover():
                        if committed:
                            session.recover_committed(BASELINE, STEPS, evidence=folder)
                        else:
                            session.recover(BASELINE, evidence=folder)

                    with patch.object(transfer, "preserve", side_effect=capture):
                        if fault == "none":
                            recover()
                            for copy in "AB":
                                self.assertEqual((folder / f"halted-{copy}.bin").read_bytes(), expected)
                            self.assertTrue((folder / "reset.json").exists())
                        else:
                            with self.assertRaises(OSError if fault == "disk" else transfer.RecoveryError):
                                recover()
                    count = int(fault == "none")
                    self.assertEqual((probe.pulses, probe.resumes, probe.written), (count, count, 0))

    def test_committed_recovery(self):
        for n in range(1, len(STEPS) + 1):
            probe = Probe()
            expected = transfer.committed_image(BASELINE, STEPS[:n])
            self.assertEqual(expected[:-55 * 2048], STOCK[:-55 * 2048])
            with self.assertRaises(transfer.RecoveryError):
                transfer.Baseline(UID, expected)
            probe.flash[:] = expected
            session = transfer.Session(probe.exchange)
            session.recover_committed(BASELINE, STEPS[:n])
            self.assertEqual((probe.pulses, probe.resumes, probe.written), (1, 1, 0))
            self.assertEqual(session.stage, "stock verified")
            self.assertEqual(probe.flash, expected)
            with self.assertRaises(transfer.RecoveryError):
                session.recover_committed(BASELINE, STEPS[:n])

    def test_archive_and_wrapped_history(self):
        from check_store_readback import verify

        steps = STEPS
        expected = transfer.committed_image(BASELINE, steps)
        for number, operation, page, generation, kind in (
                (21, "critical-batch", 9, 2, 3), (22, "routine-batch", 13, 2, 2),
                (23, "critical-batch", 10, 3, 3), (24, "critical-batch", 11, 4, 3),
                (25, "crash", 8, 5, None)):
            if kind is None:
                payload = b"MWC1" + b"CRITICAL Rust panic fixture\r\nsynthetic fault\r\n".ljust(192, b"\0")
            else:
                payload = b"".join(struct.pack("<HIIQ", kind, number, i, i) for i in (1, 2))
            steps += (transfer.Step(number, operation, page, generation, payload),)
            before, expected = expected, transfer.committed_image(BASELINE, steps)
            verify(before, expected, operation, page, generation, payload,
                   boot_id=number if kind else None)
        probe = Probe()
        probe.flash[:] = expected
        transfer.Session(probe.exchange).recover_committed(BASELINE, steps)
        self.assertEqual((probe.pulses, probe.resumes, probe.written), (1, 1, 0))

    def test_invalid_history_before_connect(self):
        probe = Probe()
        for steps in (None, (), list(STEPS), (STOCK,), STEPS[2:], STEPS + STEPS,
                      (transfer.Step(0, "install", 0, 1, b"a"),),
                      (transfer.Step(1, "install", 1, 1, b"a"),),
                      (transfer.Step(1, "recover-first", 1, 1, b"a"),),
                      (transfer.Step(1, "critical", 8, 1, b"fake"),),
                      (transfer.Step(1, "install", 0, 1, bytearray(b"x")),),
                      STEPS[:1] + (transfer.Step(15, "critical", 8, 1, b""),)):
            with self.assertRaises((transfer.RecoveryError, ValueError)):
                transfer.Session(probe.exchange).recover_committed(BASELINE, steps)
        self.assertEqual(probe.reports, 0)

    def test_committed_mismatch(self):
        expected = transfer.committed_image(BASELINE, STEPS)
        for offset in (0, 16384, -55 * 2048 - 1, -54 * 2048 - 1, -47 * 2048, -43 * 2048, -1):
            probe = Probe()
            probe.flash[:] = expected
            probe.flash[offset] ^= 1
            with self.assertRaises(transfer.RecoveryError):
                transfer.Session(probe.exchange).recover_committed(BASELINE, STEPS)
            self.assertEqual((probe.pulses, probe.resumes, probe.written), (0, 0, 0))
        probe = Probe()
        probe.flash[:] = expected
        with self.assertRaises(transfer.RecoveryError):
            transfer.Session(probe.exchange).recover(BASELINE)
        with self.assertRaises(transfer.RecoveryError):
            transfer.Session(probe.exchange).recover_committed(BASELINE, STEPS[:-1])
        self.assertEqual(probe.pulses, 0)

    def test_committed_rechecked_across_reset_and_resume(self):
        for late in (False, True):
            probe = Probe()
            probe.flash[:] = transfer.committed_image(BASELINE, STEPS)
            def exchange(report):
                response = probe.exchange(report)
                if (probe.resumes if late else probe.pulses) and probe.flash[-1] == 255:
                    probe.flash[-1] = 0
                return response
            with self.assertRaises(transfer.RecoveryError):
                transfer.Session(exchange).recover_committed(BASELINE, STEPS)
            self.assertEqual((probe.pulses, probe.resumes, probe.written), (1, int(late), 0))

    def test_complete(self):
        probe = Probe()
        session = transfer.Session(probe.exchange)
        session.transfer(BASELINE, IMAGE)
        self.assertEqual(session.stage, "stock verified")
        self.assertEqual((probe.pulses, probe.resumes), (2, 1))
        self.assertEqual(probe.written, 24268 + 6144 + 112640)
        self.assertEqual(probe.ram[512:24780], IMAGE)
        self.assertEqual(probe.ram[36864:43008], bytes(6144))
        self.assertEqual(probe.ram[43008:155648], b"\xff" * 112640)
        self.assertEqual(probe.ram[155648:], b"\xa5" * 73728)
        self.assertEqual(probe.flash, STOCK)
        self.assertFalse(probe.power)

        self.assertEqual(session.observations, (
            transfer.ResetObservation("placement reset", 0x18000003, 0x02030003, 0x1c000003),
            transfer.ResetObservation("stock reset", 0x1c000003, 0x02030003, 0x1c000003)))

    def test_coalesced_pin_resets_have_identical_evidence(self):
        # Both indications are sticky. Two pin releases before the next
        # DHCSR read cannot establish how many boots actually occurred.
        captures = []
        for pulses in (1, 2):
            probe = Probe()
            probe.regs[0xE000EDFC] = 1
            for _ in range(pulses):
                for level in (0, 128):
                    probe._pin(struct.pack("<BBI", level, 128, 10000))
            probe.tar = 0xE000EDF0
            reads = tuple(probe._single(bytes([0, 1, 15]) + bytes(4)) for _ in range(2))
            self.assertNotEqual(*reads)
            self.assertEqual(probe.pulses, pulses)
            captures.append((reads, probe.regs[0x40021024]))
        self.assertEqual(*captures)

    def test_unexpected_history(self):
        for fault, written, resumes in (("lost-history", 0, 0), ("watchdog", 143052, 1)):
            probe = Probe(fault)
            session = transfer.Session(probe.exchange)
            with self.assertRaisesRegex(transfer.RecoveryError, "reset history"):
                session.transfer(BASELINE, IMAGE)
            self.assertFalse(session.observations[-1].consistent())
            self.assertEqual((probe.written, probe.resumes), (written, resumes))
            self.assertEqual(probe.flash, STOCK)

    def test_invalid_image_never_contacts_probe(self):
        probe = Probe()
        for offset in (0, 4, 508, 1024, 0x4804, len(IMAGE) - 1):
            corrupt = bytearray(IMAGE)
            corrupt[offset] ^= 1
            with self.assertRaises(transfer.RecoveryError):
                transfer.Session(probe.exchange).transfer(BASELINE, bytes(corrupt))
        for invalid in (b"", IMAGE[:-4], IMAGE + bytes(4)):
            with self.assertRaises(transfer.RecoveryError):
                transfer.Session(probe.exchange).transfer(BASELINE, invalid)
        self.assertEqual(probe.reports, 0)

    def test_stock_required(self):
        for address in transfer.IDENTITY.keys() | {0x1FFFF7E0, 0x1FFFF810, 0xE000EDFC, 0xE000ED08}:
            with self.subTest(address=address):
                probe = Probe()
                probe.regs[address] ^= 1
                with self.assertRaises(transfer.RecoveryError):
                    transfer.Session(probe.exchange).transfer(BASELINE, IMAGE)
                self.assertEqual((probe.pulses, probe.written), (0, 0))
        probe = Probe()
        probe.flash[-1] ^= 1
        with self.assertRaises(transfer.RecoveryError):
            transfer.Session(probe.exchange).transfer(BASELINE, IMAGE)
        self.assertEqual(probe.pulses, 0)

    def test_broken_reports(self):
        for reply in (b"", bytes(64), bytes(66), bytes([0, 5]) + bytes(63)):
            with self.assertRaises(transfer.RecoveryError):
                transfer.Session(lambda report: reply).transfer(BASELINE, IMAGE)

    def test_faults_stop_without_unsafe_resume(self):
        for fault in ("pin", "miss", "dma", "vector", "tar", "halt", "short", "timeout", "late", "changed"):
            with self.subTest(fault=fault):
                probe = Probe(fault)
                session = transfer.Session(probe.exchange)
                with self.assertRaises((transfer.RecoveryError, TimeoutError)):
                    session.transfer(BASELINE, IMAGE)
                self.assertEqual(probe.resumes, 0)
                self.assertEqual(probe.pin, 128)
                if fault in ("pin", "miss", "dma", "vector", "tar"):
                    self.assertEqual(probe.written, 0)
                if fault in ("short", "timeout", "halt"):
                    self.assertEqual(probe.written, 56)
                count = probe.reports
                with self.assertRaises(transfer.RecoveryError):
                    session.recover(BASELINE)
                self.assertEqual(probe.reports, count)

    def test_completed_mismatch_recovers_but_fails(self):
        for fault in ("corrupt", "adjacent"):
            probe = Probe(fault)
            with self.assertRaisesRegex(transfer.RecoveryError, "readback mismatch"):
                transfer.Session(probe.exchange).transfer(BASELINE, IMAGE)
            self.assertEqual((probe.pulses, probe.resumes), (2, 1))

    def test_expired_session(self):
        probe = Probe()
        session = transfer.Session(probe.exchange)
        with patch.object(transfer, "monotonic", return_value=float("inf")):
            with self.assertRaisesRegex(transfer.RecoveryError, "deadline"):
                session.transfer(BASELINE, IMAGE)
        self.assertEqual(probe.reports, 0)

    def test_uid_mismatch(self):
        probe = Probe()
        other = transfer.Baseline(b"\xff" + UID[1:], STOCK)
        with self.assertRaises(transfer.RecoveryError):
            transfer.Session(probe.exchange).transfer(other, IMAGE)
        self.assertEqual((probe.pulses, probe.written), (0, 0))

    def test_inherited_power_only_on_independent_recovery(self):
        for committed in (False, True):
            probe = Probe()
            probe.power = True
            probe.regs[transfer.DHCSR] = 0x30003
            probe.regs[transfer.DEMCR] = 1
            probe.csw = transfer.CSW_IDLE | transfer.WIDTH | transfer.INCREMENT
            session = transfer.Session(probe.exchange)
            if committed:
                probe.flash[:] = transfer.committed_image(BASELINE, STEPS)
                session.recover_committed(BASELINE, STEPS)
            else:
                session.recover(BASELINE)
            self.assertFalse(probe.power)
            self.assertEqual((probe.pulses, probe.resumes, probe.written), (1, 1, 0))

        for bit in (None, *range(32)):
            probe = Probe()
            probe.power = True
            status = 0xF0000040 if bit is None else 0xF0000040 ^ (1 << bit)
            def exchange(report):
                answer = probe.exchange(report)
                if report[1:5] == bytes((5, 0, 1, 6)):
                    return answer[:4] + WORD.pack(status) + answer[8:]
                return answer
            session = transfer.Session(exchange)
            with self.assertRaises(transfer.RecoveryError):
                if bit is None:
                    session.transfer(BASELINE, IMAGE)
                else:
                    session.recover(BASELINE)
            self.assertEqual((probe.pulses, probe.resumes, probe.written), (0, 0, 0))

    def test_separate_recovery(self):
        probe = Probe("timeout")
        with self.assertRaises(TimeoutError):
            transfer.Session(probe.exchange).transfer(BASELINE, IMAGE)
        self.assertTrue(probe.power)
        session = transfer.Session(probe.exchange)
        session.recover(BASELINE)
        self.assertEqual(len(session.observations), 1)
        self.assertEqual(session.observations[0].stage, "stock reset")
        self.assertEqual((probe.pulses, probe.resumes, probe.written), (2, 1, 56))
        self.assertEqual(session.stage, "stock verified")


if __name__ == "__main__":
    unittest.main()
