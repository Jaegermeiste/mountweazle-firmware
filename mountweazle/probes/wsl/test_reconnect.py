# SPDX-License-Identifier: MIT
"""Offline regression checks. No device opens or mode commands."""
import unittest
from unittest.mock import Mock, patch

import reconnect as r


class Reconnect(unittest.TestCase):
    def setUp(self):
        self.board = r.Board("1-2", "USB\\VID_1209&PID_4D69\\GW0123", "fixture")
        self.attached = dict(BusId="1-2", InstanceId=self.board.identity,
                             PersistedGuid="fixture", ClientIPAddress="client")
        self.shared = dict(self.attached, ClientIPAddress=None)

    def test_identity_or_binding_change(self):
        for change in [dict(InstanceId="other"), dict(PersistedGuid=None)]:
            with self.assertRaises(RuntimeError):
                self.board.state([{**self.shared, **change}])
        with self.assertRaises(RuntimeError):
            self.board.state([self.shared, self.attached])

    def test_wrong_or_duplicate_port(self):
        port = Mock(vid=0x1209, pid=0x4D69, serial_number="wrong", product="Greaseweazle")
        for ports in [[port], [port, port]]:
            with patch.object(r, "comports", return_value=ports), self.assertRaises(RuntimeError):
                self.board.port()

    def test_delayed_rediscovery_attaches_once(self):
        states = [[self.attached], [], [self.shared], [self.shared], [self.attached]]
        with (patch.object(r, "host_devices", side_effect=states),
              patch.object(r.Board, "port", side_effect=["old", "new"]),
              patch.object(r.subprocess, "run") as attach,
              patch.object(r.time, "sleep")):
            self.assertEqual(r.wait_port(self.board, r.time.monotonic()+30), "new")
            attach.assert_called_once()

    def test_stale_port_expires_without_replay(self):
        unit = Mock()
        unit.switch_fw_mode.side_effect = r.serial.SerialException()
        with (patch.object(r, "host_devices", return_value=[self.attached]),
              patch.object(r.Board, "port", return_value="old"),
              patch.object(r.time, "sleep"),
              patch.object(r.time, "monotonic", side_effect=[0, 1, 2, 31]),
              self.assertRaises(TimeoutError)):
            r.transition(self.board, unit, True)
        unit.switch_fw_mode.assert_called_once_with(0)
        unit.ser.close.assert_called_once()


if __name__ == "__main__":
    unittest.main()
