# SPDX-License-Identifier: MIT
"""One explicitly selected stock V4.1 mode round trip. No firmware transfer."""
import argparse
import json
import re
import struct
import subprocess
import time
from contextlib import closing
from dataclasses import dataclass

import serial
from greaseweazle.usb import Unit
from serial.tools.list_ports import comports

USB_ID = (0x1209, 0x4D69)
TIMEOUT = 30
AT32F403A_ID = 7
EXTENDED_SRAM_KIB = 224
STREAM_KIB = 128
LOADER_MHZ = 144
APPLICATION_MHZ = 216


def require(condition, message):
    if not condition:
        raise RuntimeError(message)


def host_devices(timeout):
    data = subprocess.check_output(["usbipd.exe", "state"], timeout=timeout)
    return json.loads(data)["Devices"]


@dataclass(frozen=True, repr=False)
class Board:
    bus: str
    identity: str
    sharing: str

    @classmethod
    def select(cls, bus):
        require(re.fullmatch(r"[0-9]+-[0-9]+", bus), "invalid bus ID")
        devices = [d for d in host_devices(5) if d["BusId"] == bus]
        require(len(devices) == 1, "selected bus unavailable")
        device = devices[0]
        identity = device["InstanceId"]
        require(re.fullmatch(r"USB\\VID_1209&PID_4D69\\GW[0-9A-Fa-f]+", identity),
                "expected stock Greaseweazle identity")
        require(device["PersistedGuid"] and device["ClientIPAddress"], "attach in WSL first")
        return cls(bus, identity, device["PersistedGuid"])

    def state(self, devices):
        matches = [d for d in devices if d["BusId"] == self.bus]
        if not matches:
            return "absent"
        require(len(matches) == 1 and matches[0]["InstanceId"] == self.identity
                and matches[0]["PersistedGuid"] == self.sharing, "USB identity or sharing changed")
        return "attached" if matches[0]["ClientIPAddress"] else "shared"

    def port(self):
        ports = [p for p in comports() if (p.vid, p.pid) == USB_ID]
        if not ports:
            return None
        require(len(ports) == 1 and ports[0].product == "Greaseweazle"
                and ports[0].serial_number == self.identity.split("\\")[-1],
                "ambiguous or mismatched Linux device")
        return ports[0].device


def wait_port(board, deadline):
    # Require loss of the old attachment before accepting a new port.
    lost = requested = False
    while time.monotonic() < deadline:
        state = board.state(host_devices(min(5, deadline_left(deadline))))
        if state == "attached":
            port = board.port()
            if not port:
                lost = True
            elif lost:
                deadline_left(deadline)
                return port
        else:
            lost = True
            if state == "shared" and not requested:
                requested = True
                subprocess.run(["usbipd.exe", "attach", "--wsl", "--busid", board.bus],
                               check=True, capture_output=True, timeout=deadline_left(deadline))
        time.sleep(0.25)
    raise TimeoutError("no verified reattachment")


def deadline_left(deadline):
    remaining = deadline - time.monotonic()
    if remaining <= 0:
        raise TimeoutError("mode transition expired")
    return remaining


def identify(board, port, bootloader, expected_version=(1, 6)):
    require(port and port == board.port(), "port changed before open")
    connection = serial.Serial(port, timeout=2, write_timeout=2, exclusive=True)
    try:
        unit = Unit(connection)
        require(board.port() == port and (unit.hw_model, unit.hw_submodel) == (4, 2)
                and unit.mcu_id == AT32F403A_ID and unit.mcu_sram_kb == EXTENDED_SRAM_KIB and unit.version == expected_version,
                "unexpected board or firmware")
        require(unit.update_mode == bootloader, "unexpected operating mode")
        if bootloader:
            require(not unit.update_jumpered and unit.mcu_mhz == LOADER_MHZ, "unexpected bootloader")
        else:
            require(unit.mcu_mhz == APPLICATION_MHZ and unit.usb_buf_kb == STREAM_KIB, "unexpected application")
        return unit
    except BaseException:
        connection.close()
        raise


def transition(board, unit, bootloader, expected_version=(1, 6)):
    start = time.monotonic()
    with closing(unit.ser):
        try:
            unit.switch_fw_mode(0 if bootloader else 1)
        except (serial.SerialException, struct.error):
            # Reset may truncate the reply. Never replay the command.
            pass
    deadline = start + TIMEOUT
    port = wait_port(board, deadline)
    result = identify(board, port, bootloader, expected_version)
    if time.monotonic() >= deadline:
        result.ser.close()
        raise TimeoutError("identification exceeded deadline")
    mode = "bootloader" if bootloader else "application"
    print(f"{mode} {expected_version[0]}.{expected_version[1]} verified in {time.monotonic()-start:.3f} s", flush=True)
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--busid", required=True)
    parser.add_argument("--round-trip", required=True, action="store_true")
    args = parser.parse_args()
    board = Board.select(args.busid)
    app = identify(board, board.port(), False)
    print("Stock V4.1 application 1.6 verified", flush=True)
    loader = transition(board, app, True)
    returned = transition(board, loader, False)
    returned.ser.close()


if __name__ == "__main__":
    main()
