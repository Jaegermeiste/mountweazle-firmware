# SPDX-License-Identifier: MIT
"""Model the Win64 binding down to its HID buffers without loading a driver."""
import ctypes as c
from pathlib import Path
import tempfile
import unittest
from unittest.mock import Mock, patch

import maintenance_transfer as transfer
import maintenance_windows as windows
from maintenance_transfer import Baseline, RecoveryError
from test_maintenance_transfer import IMAGE, Probe, STEPS, STOCK, UID

PATH = r"\\?\hid#vid_0d28&pid_0204&mi_03#7&abc&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}"


class WindowsTests(unittest.TestCase):
    def setUp(self):
        self.kernel = Mock()
        self.kernel.CreateFileW.return_value = 11
        self.kernel.CreateEventW.return_value = 12
        self.hid = Mock()
        self.hid.HidP_GetCaps.side_effect = self._caps
        self.probe = Probe()
        self.kernel.WriteFile.side_effect = self._write
        self.kernel.ReadFile.side_effect = self._read

    @staticmethod
    def _caps(preparsed, caps):
        caps._obj[2] = caps._obj[3] = 65
        return 0x110000

    def _write(self, handle, data, length, count, request):
        self.reply = self.probe.exchange(data.raw)
        count._obj.value = 65
        return True

    def _read(self, handle, data, length, count, request):
        data.raw = self.reply
        count._obj.value = 65
        return True

    def test_no_driver_access_for_other_paths(self):
        for name in ("", PATH + "x", PATH.replace("mi_03", "mi_01"), PATH.replace("0204", "0001")):
            with self.assertRaises(RecoveryError), windows._session(name):
                self.fail("opened unrelated device")

    def test_reports_and_exclusive_open(self):
        with patch.object(windows, "os", name="nt") as platform:
            platform.name = "nt"
            with patch.object(c, "WinDLL", create=True, side_effect=[self.kernel, self.hid]):
                with windows._session(PATH) as session:
                    session._connect(False, False)
        self.assertEqual(self.kernel.CreateFileW.call_args.args[2], 0)
        self.assertTrue(self.probe.power)
        self.assertEqual(self.kernel.CloseHandle.call_args.args[0].value, 11)

    def test_physical_windows_binding(self):
        import maintenance_physical as bank
        from hashlib import sha256
        from test_maintenance_physical import BankProbe, IMAGE as template_bytes, STEPS

        self.probe = BankProbe()
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            template = root / "device"
            template.write_bytes(template_bytes)
            reads = (root / "first", root / "second")
            for path in reads:
                path.write_bytes(STOCK)
            with patch.object(Baseline, "verified", return_value=Baseline(UID, STOCK)), \
                    patch.object(bank, "DIGEST", sha256(template_bytes).hexdigest()), \
                    patch.object(windows, "os", name="nt") as platform, \
                    patch.object(c, "WinDLL", create=True, side_effect=[self.kernel, self.hid]), \
                    patch("maintenance_transfer.sleep"):
                platform.name = "nt"
                receipt = windows.run_physical(PATH, uid=UID, recovery=None, first=reads[0], second=reads[1],
                                               template=template, prior=(), step=STEPS[0], previous=reads,
                                               approve=lambda review: review, evidence=root / "reads")
        self.assertEqual(receipt.address, 0x08024800)
        self.assertEqual((self.probe.starts, self.probe.resumes), (1, 1))
        self.assertEqual(self.kernel.CloseHandle.call_args.args[0].value, 11)

    def test_shadow_windows_binding(self):
        import maintenance_authority as authority
        from hashlib import sha256
        from test_maintenance_authority import INSTALL, SAMPLE, ShadowProbe

        self.probe = ShadowProbe()
        with tempfile.TemporaryDirectory() as folder:
            template = Path(folder) / "shadow"
            template.write_bytes(SAMPLE)
            options = dict(uid=UID, recovery=None, first=None, second=None,
                           template=template, prior=(), step=INSTALL, approve=lambda p: p)
            with patch.object(Baseline, "verified", return_value=Baseline(UID, STOCK)):
                with patch.object(windows, "_session") as usb:
                    with self.assertRaises(RecoveryError):
                        windows.run_shadow(PATH, **options)
                    usb.assert_not_called()
                with patch.object(authority, "DIGEST", sha256(SAMPLE).hexdigest()), \
                        patch.object(windows, "os", name="nt") as platform, \
                        patch.object(c, "WinDLL", create=True, side_effect=[self.kernel, self.hid]), \
                        patch("maintenance_transfer.sleep"):
                    platform.name = "nt"
                    receipt = windows.run_shadow(PATH, **options)
        self.assertEqual(receipt.number, INSTALL.number)
        self.assertEqual((self.probe.starts, self.probe.resumes), (1, 1))
        self.assertEqual(self.kernel.CloseHandle.call_args.args[0].value, 11)

    def test_io_failure_never_retries(self):
        operation = Mock(return_value=False)
        self.kernel.WaitForSingleObject.return_value = 258
        with patch.object(c, "get_last_error", create=True, return_value=997):
            with self.assertRaises(TimeoutError):
                windows._io(self.kernel, None, operation, bytes(65))
        operation.assert_called_once()
        self.kernel.CancelIoEx.assert_called_once()
        self.kernel.GetOverlappedResult.assert_called_once()
        self.kernel.CloseHandle.assert_called_once()

    def test_incomplete_io(self):
        with self.assertRaises(RecoveryError):
            windows._io(self.kernel, None, Mock(return_value=True), bytes(65))

    def test_bad_artifacts_before_open(self):
        with tempfile.TemporaryDirectory() as folder, patch.object(windows, "_session") as session:
            root = Path(folder)
            template = root / "template"
            template.write_bytes(IMAGE)
            with self.assertRaises(RecoveryError):
                windows.transfer(PATH, uid=UID, recovery=root, first=root, second=root, template=template)
            session.assert_not_called()

    def test_raw_dump_never_opens_probe(self):
        with patch.object(windows, "_session") as session, patch.object(
                Baseline, "verified", return_value=Baseline(UID, STOCK)):
            with self.assertRaises(RecoveryError):
                windows.recover_committed(PATH, uid=UID, recovery=None, first=None,
                                          second=None, steps=(STOCK,), evidence=None)
            session.assert_not_called()

    def test_fresh_recovery_evidence(self):
        baseline = Baseline(UID, STOCK)
        for committed in (False, True):
            self.probe = Probe()
            if committed:
                self.probe.flash[:] = transfer.committed_image(baseline, STEPS)
            with tempfile.TemporaryDirectory() as root, patch.object(
                    Baseline, "verified", return_value=baseline), patch.object(transfer, "sleep"):
                folder = Path(root) / "private"
                args = dict(uid=UID, recovery=None, first=None, second=None, evidence=folder)
                recover = windows.recover
                if committed:
                    args["steps"] = STEPS
                    recover = windows.recover_committed
                with patch.object(windows, "os") as platform, patch.object(
                        c, "WinDLL", create=True, side_effect=[self.kernel, self.hid]):
                    platform.name = "nt"
                    observations = recover(PATH, **args)
                self.assertEqual(len(observations), 1)
                self.assertTrue(observations[0].consistent())
                for copy in "AB":
                    self.assertEqual((folder / f"halted-{copy}.bin").read_bytes(), self.probe.flash)
                with patch.object(windows, "_session") as usb:
                    for path in (None, folder):
                        args["evidence"] = path
                        with self.assertRaises(RecoveryError):
                            recover(PATH, **args)
                    usb.assert_not_called()
                self.assertEqual((self.probe.pulses, self.probe.resumes, self.probe.written), (1, 1, 0))
                self.kernel.reset_mock()

    def test_backup_pair(self):
        with tempfile.TemporaryDirectory() as folder:
            first, second = Path(folder) / "one", Path(folder) / "two"
            baseline = STOCK[:8].ljust(262144, b"\xff")
            first.write_bytes(baseline)
            second.write_bytes(baseline)
            payloads = {("release", b"BL"): baseline[:8], ("release", b"GW"): baseline[16384:16388]}
            with patch("check_flash_envelope.inspect", return_value=payloads):
                self.assertEqual(Baseline.verified(UID, None, first, second).stock, baseline)
                with self.assertRaises(ValueError):
                    Baseline.verified(UID, None, first, first)
                second.write_bytes(baseline[:-1] + bytes(1))
                with self.assertRaises(ValueError):
                    Baseline.verified(UID, None, first, second)


if __name__ == "__main__":
    unittest.main()
