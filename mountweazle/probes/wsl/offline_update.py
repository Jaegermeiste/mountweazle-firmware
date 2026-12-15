# SPDX-License-Identifier: MIT
"""Offline-only integration of the installed host updater and WSL reconnect.
All serial, USB forwarding, downloads, mode changes and flash are simulated.
"""
import argparse
import contextlib
import hashlib
import io
from pathlib import Path
import tempfile
from types import SimpleNamespace
from unittest.mock import Mock, patch
from zipfile import ZipFile

import crcmod.predefined
from greaseweazle.tools import update
import reconnect as link

APP = 16 * 1024
GUARD = APP + 48 * 1024
PAGE = 2048
OLD = (1, 6)
NEW = (1, 8)
CRC = crcmod.predefined.mkPredefinedCrcFun("crc-ccitt-false")
DIGEST = {
    OLD: "8bdf582d9320eb03b86e851de8915ead5f74f46b4e0aa2cd55c7c0a70afd039c",
    NEW: "4f2b4c4a0bf66118c988e6fb0d952916952db11f0e26525914bb72aba08495c0",
}


def check(ok, reason):
    if not ok:
        raise AssertionError(reason)


def forbidden(*args, **kwargs):
    raise AssertionError("external I/O forbidden")


def extract(catalogue, version):
    args = SimpleNamespace(file="fixture.upd", bootloader=False)
    actual, payload = update.extract_update(SimpleNamespace(hw_model=4), catalogue, args)
    check(actual == version and hashlib.sha256(payload).hexdigest() == DIGEST[version],
          "unexpected application")
    return payload


class Interrupted(Exception):
    """Stop without retry or normal boot after an uncertain transfer."""


class Simulation:
    def __init__(self, initial, fault=None):
        self.memory = bytearray([0x5a]) * (256 * 1024)
        self.memory[APP:APP + len(initial)] = initial
        self.version = tuple(initial[-6:-4])
        self.loader = False
        self.fault = fault
        self.transfers = 0
        self.switches = []
        self.board = link.Board("1-1", "USB\\VID_1209&PID_4D69\\GW0001", "mock")

    def unit(self, connection):
        version = OLD if self.loader else self.version
        return SimpleNamespace(ser=connection, hw_model=4, hw_submodel=2,
                               mcu_id=link.AT32F403A_ID, mcu_sram_kb=link.EXTENDED_SRAM_KIB,
                               usb_buf_kb=link.STREAM_KIB,
                               mcu_mhz=link.LOADER_MHZ if self.loader else link.APPLICATION_MHZ,
                               update_mode=self.loader, update_jumpered=False,
                               can_mode_switch=True, jumperless_update=True,
                               version=version, switch_fw_mode=self.switch,
                               update_main_firmware=self.program, update_bootloader=forbidden)

    def switch(self, mode):
        self.switches.append(mode)
        self.loader = mode == 0

    def program(self, payload):
        check(self.loader and self.transfers == 0 and payload == self.target, "bad transfer")
        self.transfers += 1
        end = APP + len(payload)
        check(end <= GUARD, "application outside envelope")
        for offset in range(APP, end, PAGE):
            self.memory[offset:offset + PAGE] = b"\xff" * PAGE
            if self.fault == ("erase", offset):
                raise Interrupted
        for i in range(0, len(payload), 2):
            self.memory[APP+i:APP+i+2] = payload[i:i+2]
            if self.fault == ("program", i):
                raise Interrupted
        if self.fault == "crc":
            self.memory[APP+20] ^= 1
        if CRC(self.memory[APP:end]):
            for offset in range(APP, end, PAGE):
                self.memory[offset:offset + PAGE] = b"\xff" * PAGE
            return 1
        if self.fault != "wrong-version":
            self.version = tuple(payload[-6:-4])
        if self.fault == "lost-ack":
            raise Interrupted
        return 0

    def run(self, catalogue, target_version, force=False):
        self.target = extract(catalogue, target_version)
        attached = dict(BusId=self.board.bus, InstanceId=self.board.identity,
                        PersistedGuid=self.board.sharing, ClientIPAddress="mock")
        shared = dict(attached, ClientIPAddress=None)
        states = [shared, attached, shared, attached]
        if self.fault == "identity":
            states[2] = dict(shared, InstanceId="other")
        output = io.StringIO()

        def reopen(unit, is_update):
            if not is_update and "Done." not in output.getvalue():
                raise Interrupted("missing positive acknowledgement")
            expected = OLD if is_update else target_version
            return link.transition(self.board, unit, is_update, expected)

        port = SimpleNamespace(vid=0x1209, pid=0x4d69, product="Greaseweazle",
                               serial_number="GW0001", device="fixture")
        with (tempfile.TemporaryDirectory() as directory,
              patch.object(link, "Unit", side_effect=self.unit),
              patch.object(link.serial, "Serial", return_value=Mock()),
              patch.object(link, "comports", return_value=[port]),
              patch.object(link, "host_devices", side_effect=[[s] for s in states]),
              patch.object(link.subprocess, "run") as attach,
              patch.object(link.time, "sleep"),
              patch.object(update.requests, "get", forbidden),
              patch.object(update.util, "usb_open", return_value=self.unit(Mock())),
              patch.object(update.util, "usb_reopen", reopen),
              contextlib.redirect_stdout(output)):
            path = Path(directory) / "fixture.upd"
            path.write_bytes(catalogue)
            args = ["gw", "update", "--file", str(path)]
            update.main(args + (["--force"] if force else []))
            check(attach.call_count == len(self.switches), "unexpected attachment count")
        return output.getvalue()


def verify(source, destination, current, target):
    initial = extract(source, current)
    payload = extract(destination, target)
    force = target == OLD
    if force:
        skipped = Simulation(initial)
        check("SKIPPING UPDATE" in skipped.run(destination, target)
              and skipped.transfers == 0 and not skipped.switches, "downgrade gate")
    normal = Simulation(initial)
    check("Done." in normal.run(destination, target, force)
          and normal.switches == [0, 1] and normal.version == target
          and normal.memory[APP:APP+len(payload)] == payload, "normal transfer")
    faults = [("erase", offset) for offset in range(APP, APP + len(payload), PAGE)]
    faults += [("program", i) for i in (0, 2, 6, 2046, 2048, len(payload)-4, len(payload)-2)]
    faults += ["crc", "lost-ack", "identity", "wrong-version"]
    exposed = 0
    limit = APP + ((len(payload) + PAGE - 1) // PAGE) * PAGE
    for fault in faults:
        trial = Simulation(initial, fault)
        before = trial.memory.copy()
        try:
            trial.run(destination, target, force)
        except Interrupted:
            check(fault not in ("identity", "wrong-version"), "unexpected interruption")
        except RuntimeError as exc:
            check((fault == "identity" and "identity" in str(exc)) or
                  (fault == "wrong-version" and "unexpected board" in str(exc)), str(exc))
        else:
            raise AssertionError(f"accepted {fault}")
        check(trial.transfers == 1 and trial.memory[:APP] == before[:APP]
              and trial.memory[limit:] == before[limit:], "replay or collateral damage")
        # fw_update.c main() can jump on a non-erased initial SP alone.
        sp_present = trial.memory[APP:APP+4] != b"\xff" * 4
        partial = trial.memory[APP:APP+len(payload)] != payload
        if isinstance(fault, tuple):
            check(sp_present == (fault[0] == "program"), "unexpected reset vector state")
            exposed += int(sp_present and partial)
        if fault == "crc":
            check(trial.memory[APP:limit] == b"\xff" * (limit - APP), "CRC cleanup")
        if fault not in ("identity", "wrong-version"):
            check(trial.switches == [0] and trial.loader, "unsafe return")
        # A separately initiated recovery session starts in a confirmed loader.
        # Never use the apparent validity of the first vector word as a CRC.
        recovery = Simulation(initial)
        recovery.memory = trial.memory.copy()
        recovery.loader = True
        recovery.version = None  # no trusted application identification after a cut
        transcript = recovery.run(source, current, force=True)
        check("Done." in transcript and recovery.transfers == 1
              and recovery.switches == [1] and not recovery.loader and recovery.version == current
              and recovery.memory[APP:APP+len(initial)] == initial
              and recovery.memory[:APP] == before[:APP] and recovery.memory[GUARD:] == before[GUARD:],
              "recovery mismatch")
    check(exposed == 6, "unexpected partial-image count")
    print(exposed, "incomplete images pass the non-erased SP test")
    print(current, "to", target, "and", len(faults), "fault/recovery scenarios passed")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("stock", type=Path)
    parser.add_argument("recovery", type=Path)
    args = parser.parse_args()
    for path, expected in (
        (args.stock, "ca2222fc55d84a2d95855086273b48f825383d526f58eba5de2dce526648db2e"),
        (args.recovery, "14ec9cddb099f00bc9c906c38b5a535a294efcc62a692883eddeb3dc010110b8"),
    ):
        with path.open("rb") as stream:
            check(hashlib.file_digest(stream, "sha256").hexdigest() == expected, "archive mismatch")
    with ZipFile(args.stock) as stock, ZipFile(args.recovery) as recovery:
        new = stock.read("firmware/prod/greaseweazle/target.upd")
        old = recovery.read("greaseweazle-firmware-1.6/greaseweazle-firmware-1.6.upd")
    verify(old, new, OLD, NEW)
    verify(new, old, NEW, OLD)
