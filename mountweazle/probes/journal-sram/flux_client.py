# SPDX-License-Identifier: MIT
"""Replay both probe_window.py --emulate responses with an installed GW client."""
import hashlib
from pathlib import Path
import sys

from greaseweazle import error, usb

PIN = "7badc129544f51ed1792a56e03040956bbea02438da7748bb9b5b457574c9fdc"


class SerialReplay:
    """Exact reads from one synthetic exchange. No serial port or filesystem I/O."""

    def __init__(self, response):
        self.response = response
        self.commands = []
        self.events = []

    @property
    def baudrate(self):
        return self._rate

    @baudrate.setter
    def baudrate(self, value):
        self.events.append(value)
        self._rate = value

    def reset_output_buffer(self):
        self.events.append("reset output")

    def reset_input_buffer(self):
        self.events.append("reset input")

    def close(self):
        self.events.append("close")

    def open(self):
        self.events.append("open")

    def write(self, data):
        self.commands.append(data)
        return len(data)

    def read(self, size):
        assert self.commands == [b"\x00\x03\x00"]
        result, self.response = self.response[:size], self.response[size:]
        assert len(result) == size
        return result


def verify(response):
    replay = SerialReplay(response)
    unit = usb.Unit(replay)
    assert replay.events == ["reset output", 10000, 9600, "reset input", "close", "open"]
    assert replay.baudrate == 9600 and not replay.response
    assert unit.version == (1, 8) and not unit.update_mode
    assert (unit.hw_model, unit.hw_submodel) == (4, 2)
    assert unit.sample_freq == 72000000 and unit.usb_buf_kb == 128
    # A console line before the ACK would desynchronize the real parser.
    try:
        usb.Unit(SerialReplay(b"journal pending\r\n" + response))
    except error.Fatal:
        return
    raise AssertionError("client accepted unexpected console output")


if __name__ == "__main__":
    if not __debug__ or hashlib.sha256(Path(usb.__file__).read_bytes()).hexdigest() != PIN:
        raise SystemExit("Require assertions and the reviewed Greaseweazle USB module")
    prefix = "Stock Flux GET_INFO: "
    replies = [bytes.fromhex(line[len(prefix):]) for line in sys.stdin if line.startswith(prefix)]
    assert len(replies) == 2 and replies[0] == replies[1]
    for reply in replies:
        verify(reply)
    print("Greaseweazle parsed both stock replies and rejected prefixed console text")
