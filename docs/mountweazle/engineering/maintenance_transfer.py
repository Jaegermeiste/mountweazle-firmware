# SPDX-License-Identifier: MIT
"""Private V4.1 placement rehearsal. No device discovery, SRAM execution or flash writes.

The caller supplies an exclusive, bounded 65-byte HID exchange for the verified
Treedix probe. Each session needs separate authorization and a fresh connection.
"""
from dataclasses import asdict, dataclass
from hashlib import sha256
import json
import os
from struct import Struct
from time import monotonic, sleep

from store_plan import STORE_PAGES, Step
from swd_recovery import Reconnect, RecoveryError, RESET, HALT, LOCKUP, WORD

FLASH = 0x08000000
FLASH_BYTES = 256 * 1024
STOCK = FLASH + 0x4000
RAM = 0x20000000
RAM_BYTES = 224 * 1024
PAGE = 2048
IMAGE = RAM + 512
IMAGE_BYTES = 24268
IMAGE_DIGEST = "8db2465131bf52cc17f24b48eea34d57f212000e7e9d12942dfadad99d895b5c"
PERMIT = RAM + 0x4A04
TASK = RAM + 0x9000
STORE = TASK + 3 * PAGE
GUARD = STORE + 55 * PAGE
TOP = RAM + 0x28000
VECTORS = Struct("<128I")
BOOT = Struct("<II")
BOOT_SP = RAM + 0x630
BOOT_PC = FLASH + 0x9D0
UID = 0x1FFFF7E8
DHCSR, DCRSR, DCRDR, DEMCR = 0xE000EDF0, 0xE000EDF4, 0xE000EDF8, 0xE000EDFC
DEBUG_KEY = 0xA05F0000
ENABLE, STOP, READY = 1, 2, 1 << 16
RESET_HISTORY = 0x40021024
CAUSES = 0xfc000000
PIN_RESET = 1 << 26
STATE = RESET | HALT | LOCKUP | 15
CATCH = 1
NRST = 128
CLOCK = 100000
SESSION_SECONDS = 600
REPORT = 65
WINDOW = 1024
# Four-byte TransferBlock payload header, after report ID and command ID.
WRITE_WORDS = (REPORT - 2 - 4) // WORD.size
READ_WORDS = (REPORT - 2 - 3) // WORD.size
CSW, TAR, DRW = 1, 5, 13
READ = 2
WIDTH = 2
INCREMENT = 16
CSW_IDLE = 0x23000040
DEBUG_WRITES = {DHCSR: (DEBUG_KEY, DEBUG_KEY | ENABLE, DEBUG_KEY | ENABLE | STOP),
                DEMCR: (0, CATCH), DCRSR: (15, 17)}
IDENTITY = {0xE0042000: 0x70050242, 0xE000ED00: 0x410FC241,
            0x4002200C: 0, 0x40022010: 0x80, 0x4002201C: 0x03FFFFFC,
            0x40022020: 0xFFFFFFFF, 0xE0042004: 0}


def require(ok, stage):
    if not ok:
        raise RecoveryError(stage)


def preserve(folder, name, data):
    """Never replace earlier observations, including on a failed launch."""
    path = folder / name
    with path.open("xb") as stream:
        require(stream.write(data) == len(data), "short evidence write")
        stream.flush()
        os.fsync(stream.fileno())
    require(path.read_bytes() == data, "evidence readback")


def placement(image):
    """Independent of emulator metadata. No arbitrary base, grant or page data."""
    require(type(image) is bytes and len(image) == IMAGE_BYTES, "image length")
    stack, reset, *traps = VECTORS.unpack_from(image)
    require((stack, reset) == (TOP, RAM + 0xE61)
            and all(pc == RAM + 0xB29 for pc in traps), "vectors")
    offset = PERMIT - IMAGE
    require(image[offset:offset + PAGE + 48] == bytes(PAGE + 48), "nonempty permit")
    require(sha256(image).hexdigest() == IMAGE_DIGEST, "unreviewed image")
    return ((IMAGE, image), (TASK, bytes(STORE - TASK)), (STORE, b"\xff" * (GUARD - STORE)))


def windows(start, length):
    """Readdress before the MEM-AP auto-increment boundary, including partial ends."""
    require(start % 4 == length % 4 == 0 and length > 0, "unaligned range")
    offset = 0
    while offset < length:
        address = start + offset
        count = min(length - offset, WINDOW - address % WINDOW)
        yield address, offset, count
        offset += count


@dataclass(frozen=True)
class Baseline:
    uid: bytes
    stock: bytes

    @classmethod
    def verified(cls, uid, recovery, first, second):
        from check_flash_envelope import RECOVERY, inspect
        from check_stock_backups import check_pair, read_dump
        digest = check_pair(first, second, inspect(recovery, RECOVERY), pristine=True)
        stock = read_dump(first)
        require(sha256(stock).hexdigest() == digest, "backup changed")
        return cls(uid, stock)

    def __post_init__(self):
        require(type(self.uid) is bytes and len(self.uid) == 12 and self.uid[11] == 7
                and (self.uid[9] >> 4) & 7 == 2, "expected V4.1 UID and revision")
        require(type(self.stock) is bytes and len(self.stock) == FLASH_BYTES
                and BOOT.unpack_from(self.stock) == (BOOT_SP, BOOT_PC | 1)
                and self.stock[-56 * PAGE:] == b"\xff" * (56 * PAGE), "stock geometry")


def committed_image(baseline, steps):
    """Reconstruct all bytes from pristine backups and prior approved decisions."""
    require(type(baseline) is Baseline and type(steps) is tuple and steps, "missing history")
    offset = FLASH_BYTES - STORE_PAGES * PAGE
    store = baseline.stock[offset:]
    previous = 0
    for step in steps:
        require(type(step) is Step and type(step.number) is int and step.number > previous,
                "invalid operation order")
        store = step.apply(store)
        previous = step.number
    return baseline.stock[:offset] + store


@dataclass(frozen=True)
class ResetObservation:
    """Raw evidence only. Multiple resets may coalesce into one observation."""

    stage: str
    before: int
    caught: int
    after: int

    def consistent(self):
        return (self.caught & STATE == RESET | HALT | ENABLE | STOP
                and self.after & CAUSES == (self.before & CAUSES) | PIN_RESET)


class Session:
    """Single-use CMSIS-DAP v1 transaction. Exceptions forbid retry or resume."""

    def __init__(self, exchange):
        self._exchange = exchange
        self.stage = "new"
        self.observations = ()
        self.reconnect = Reconnect()
        self._deadline = monotonic() + SESSION_SECONDS
        self._release_pending = False

    def _cmd(self, code, payload=b""):
        # A standalone HIGH can reset the target on Treedix 0259.
        # Only release an attempted LOW, even if its reply was lost.
        release = code == 16 and payload[:2] == bytes((NRST, NRST))
        require(release == self._release_pending, "unexpected reset sequence")
        if not release:
            require(monotonic() < self._deadline, "session deadline")
        require(len(payload) + 2 <= REPORT, "report overflow")
        prefix = bytes((0, code))
        report = (prefix + payload).ljust(REPORT, b"\0")
        self._release_pending = code == 16 and payload[:2] == bytes((0, NRST))
        reply = self._exchange(report)
        require(type(reply) is bytes and len(reply) == REPORT and reply[:2] == prefix, "HID response")
        return reply[2:]

    def _reg(self, request, value=None):
        require(request in ((2, 6, 3, 7, 15) if value is None else (4, 8, CSW, TAR, DRW)),
                "unexpected debug register")
        data = b"" if value is None else WORD.pack(value)
        result = self._cmd(5, bytes((0, 1, request)) + data)
        require(result[:2] == b"\x01\x01", "SWD transfer")
        return WORD.unpack_from(result, 2)[0]

    def _connect(self, recovering, after_reset):
        for code, expected in ((2, b"DAPLink CMSIS-DAP"), (9, b"0259"), (255, bytes([64]))):
            reply = self._cmd(0, bytes([code]))
            require(reply[0] < len(reply) and reply[1:1 + reply[0]].rstrip(b"\0") == expected, "probe identity")
        require(self._cmd(2, b"\x01")[0] == 1, "SWD connect")
        for command, payload in ((17, WORD.pack(CLOCK)), (4, bytes([2, 8, 0, 0, 0])),
                                 (19, b"\0"), (18, b"\x90" + b"\xff" * 7 + b"\x9e\xe7" + b"\xff" * 7 + bytes(2))):
            require(self._cmd(command, payload)[0] == 0, "SWD setup")
        self.reconnect.select_hid(self._exchange, after_reset=after_reset, recovering=recovering)
        self._reg(4, 0x50000000)
        for _ in range(8):
            if self._reg(6) & 0xF0000000 == 0xF0000000:
                break
            sleep(0.01)
        else:
            raise RecoveryError("debug power")
        self._reg(8, 0xF0)
        require(self._reg(DRW | READ) == 0x24770011, "unexpected MEM-AP")
        self._reg(8, 0)
        # An interrupted placement can leave the last checked width selected.
        modes = (0, 1, WIDTH, WIDTH | INCREMENT) if recovering else (0,)
        require(self._reg(CSW | READ) in {CSW_IDLE | mode for mode in modes}, "MEM-AP configuration")
        self._tar = self._reg(TAR | READ)

    def _address(self, address, mode=WIDTH):
        config = CSW_IDLE | mode
        self._reg(CSW, config)
        require(self._reg(CSW | READ) == config, "CSW readback")
        self._reg(TAR, address)
        require(self._reg(TAR | READ) == address, "TAR readback")

    def _read(self, address, half=False):
        self._address(address, 1 if half else WIDTH)
        value = self._reg(DRW | READ)
        return value & 0xFFFF if half else value

    def _debug(self, address, value):
        require(value in DEBUG_WRITES.get(address, ()), "debug write refused")
        self._address(address)
        self._reg(DRW, value)

    def _read_bytes(self, start, length):
        data = bytearray()
        for address, _, size in windows(start, length):
            self._address(address, WIDTH | INCREMENT)
            while size:
                count = min(size // WORD.size, READ_WORDS)
                response = self._cmd(6, bytes((0, count, 0, DRW | READ)))
                require(response[:3] == bytes((count, 0, 1)), "short block read")
                data.extend(response[3:3 + count * WORD.size])
                size -= count * WORD.size
        return bytes(data)

    def _identity(self, baseline):
        require(all(self._read(addr) == value for addr, value in IDENTITY.items()), "target or bank state")
        require(self._read(0x1FFFF7E0, True) == 256 and self._read(0x1FFFF810, True) == 0x1FE
                and self._read_bytes(UID, 12) == baseline.uid, "density, option or UID")
        require(self._read(RAM) == 0, "stock boot flag")

    def _stock(self, baseline, expected):
        self._identity(baseline)
        require(self._read(DHCSR) & STATE == 0 and self._read(DEMCR) == 0
                and self._read(0xE000ED08) == STOCK and self._read(0x40021004) == 0xA869E40A,
                "stock execution")
        tick = self._read(0xE000E018)
        sleep(0.03)
        require(self._read(0xE000E018) != tick, "stock tick")
        require(self._read_bytes(FLASH, FLASH_BYTES) == expected, "full stock comparison")
        self._identity(baseline)
        require(self._read(DHCSR) & STATE == 0, "unstable stock")

    def _core(self, selector):
        self._debug(DCRSR, selector)
        for _ in range(10):
            state = self._read(DHCSR)
            require(state & STATE == HALT | ENABLE | STOP, "unexpected core state")
            if state & READY:
                return self._read(DCRDR)
        raise RecoveryError("core read timeout")

    def _caught(self):
        require(self._read(DHCSR) & STATE == HALT | ENABLE | STOP
                and self._read(DEMCR) == CATCH and self._core(15) == BOOT_PC
                and self._core(17) == BOOT_SP, "not at stock reset vector")
        require(not self._read(0x40021014) & 3 and not self._read(0x40021018)
                and not self._read(0x4002101C) and not self._read(0xE000E010) & 3,
                "active DMA or peripheral")
        for offset in (0, 4, 8):
            require(not self._read(0xE000E100 + offset) and not self._read(0xE000E200 + offset),
                    "interrupt not quiet")

    def _recovery_pair(self, baseline, expected, evidence):
        """Validate two independent reads while halted, before touching reset."""
        history = self.recovery_history
        catch = self._read(DEMCR)

        def check_state():
            self._identity(baseline)
            require(self._read(RESET_HISTORY) == history and self._read(DEMCR) == catch
                    and catch in (0, CATCH) and self._read(DHCSR) & STATE == HALT | ENABLE | STOP,
                    "unstable recovery state")

        check_state()
        if evidence is not None:
            record = dict(uid=baseline.uid.hex(), history=history, catch=catch,
                          controller=IDENTITY, expected=sha256(expected).hexdigest())
            preserve(evidence, "halted.json", json.dumps(record).encode())
        for copy in "AB":
            data = self._read_bytes(FLASH, FLASH_BYTES)
            if evidence is not None:
                preserve(evidence, f"halted-{copy}.bin", data)
            check_state()
            require(data == expected, "halted recovery baseline")
        return history

    def _pulse(self, baseline, *, history=None, evidence=None, checkpoint=None):
        def level(high):
            want = NRST if high else 0
            result = self._cmd(16, bytes((want, NRST)) + WORD.pack(10000))
            require(result[0] & NRST == want, "NRST mismatch")

        require(self._read(DEMCR) in (0, CATCH) and self._read(DHCSR) & STATE == HALT | ENABLE | STOP,
                "unsafe reset intervention")
        before = self._read(RESET_HISTORY)
        require(history is None or history == before, "changed pre-reset history")
        self._debug(DEMCR, CATCH)
        require(self._read(DEMCR) == CATCH, "catch unavailable")
        if checkpoint is not None:
            checkpoint("catch-armed")
        # Check the halted core without driving the pin before assertion.
        sleep(0.1)
        require(self._read(DHCSR) & STATE == HALT | ENABLE | STOP
                and self._read(DEMCR) == CATCH, "unstable reset catch")
        if checkpoint is not None:
            checkpoint("pre-assert")
        require(self._read(RESET_HISTORY) == before, "changed pre-assert history")
        try:
            level(False)
            sleep(0.05)
        finally:
            if self._release_pending:
                level(True)
        sleep(0.1)
        # Preserve the existing first DHCSR read. A second read loses
        # S_RESET_ST. Neither sampled register is a protected boot count.
        caught = self._read(DHCSR)
        self.observations += (ResetObservation(self.stage, before, caught, self._read(RESET_HISTORY)),)
        if evidence is not None:
            preserve(evidence, "reset.json", json.dumps(asdict(self.observations[-1])).encode())
        require(caught & STATE == RESET | HALT | ENABLE | STOP, "missed reset catch")
        self._caught()
        self._identity(baseline)

    def _copy(self, plan, baseline):
        # Do not resume the interrupted stack. Keep reset catch armed for
        # the entire transfer and stop at the first uncertain observation.
        before = self._read_bytes(RAM, RAM_BYTES)
        self._caught()
        self._identity(baseline)
        expected = bytearray(before)
        for start, data in plan:
            require(IMAGE <= start < start + len(data) <= GUARD, "outside transfer window")
            expected[start - RAM:start - RAM + len(data)] = data
            for address, offset, size in windows(start, len(data)):
                for pos in range(offset, offset + size, WRITE_WORDS * WORD.size):
                    require(self._read(DHCSR) & STATE == HALT | ENABLE | STOP, "lost halt")
                    self._address(address + pos - offset, WIDTH | INCREMENT)
                    chunk = data[pos:min(offset + size, pos + WRITE_WORDS * WORD.size)]
                    count = len(chunk) // WORD.size
                    response = self._cmd(6, bytes((0, count, 0, DRW)) + chunk)
                    require(response[:3] == bytes((count, 0, 1)), "short block write")
        self._caught()
        observed = self._read_bytes(RAM, RAM_BYTES)
        self._caught()
        return observed == expected

    def _restore(self, baseline, expected, *, recovering, evidence):
        # A second caught reset is mandatory even on a matching readback.
        self.stage = "stock reset"
        self._identity(baseline)
        history = self._recovery_pair(baseline, expected, evidence) if recovering else None
        self._pulse(baseline, history=history, evidence=evidence)
        if recovering:
            require(self.observations[-1].consistent(), "unexpected recovery reset history")
        self._resume_stock(baseline, expected)

    def _resume_stock(self, baseline, expected):
        require(self._read_bytes(FLASH, FLASH_BYTES) == expected, "stock changed before resume")
        self._caught()
        self._identity(baseline)
        self._debug(DEMCR, 0)
        require(self._read(DEMCR) == 0 and self._read(DHCSR) & STATE == HALT | ENABLE | STOP,
                "cannot clear catch")
        self._debug(DHCSR, DEBUG_KEY | ENABLE)
        sleep(0.8)
        require(self._read(DHCSR) & STATE == ENABLE, "stock did not resume")
        self._debug(DHCSR, DEBUG_KEY)
        self._stock(baseline, expected)

    def _begin(self, baseline, expected, recovering, after_reset, evidence=None):
        self._preflight(baseline, expected, recovering, after_reset, evidence)
        self._halt()

    def _preflight(self, baseline, expected, recovering, after_reset, evidence=None):
        require(self.stage == "new", "session consumed")
        self.stage = "connect"
        self._connect(recovering, after_reset)
        self.stage = "preflight"
        self.initial_status = self._read(DHCSR)  # retain the first, read-to-clear reset sample
        if evidence is not None:
            preserve(evidence, "initial.bin", WORD.pack(self.initial_status))
        self._identity(baseline)
        if not recovering:
            self._stock(baseline, expected)
        else:
            # Separate recovery call after an interrupted session. Never
            # continue an earlier transfer, even if its bytes appear intact.
            self.recovery_history = self._read(RESET_HISTORY)
            if evidence is not None:
                preserve(evidence, "preflight.bin", WORD.pack(self.recovery_history))
            require(self._read(DEMCR) in (0, CATCH)
                    and self._read(DHCSR) & STATE in (0, ENABLE, HALT | ENABLE | STOP),
                    "unrecognized recovery state")
            require(self._read_bytes(FLASH, FLASH_BYTES) == expected, "recovery baseline")
        self._identity(baseline)

    def _halt(self):
        require(self.stage == "preflight", "missing preflight")
        self.stage = "halt"
        self._debug(DHCSR, DEBUG_KEY | ENABLE | STOP)
        for _ in range(60):
            state = self._read(DHCSR)
            require(not state & (LOCKUP | RESET), "unstable halt")
            if state & STATE == HALT | ENABLE | STOP:
                break
        else:
            raise RecoveryError("halt timeout")

    def _finish(self):
        self.stage = "disconnect"
        self._reg(TAR, self._tar)
        self._reg(CSW, CSW_IDLE)
        require(self._reg(TAR | READ) == self._tar and self._reg(CSW | READ) == CSW_IDLE,
                "debug register cleanup")
        require(not self._reg(6) & 0x0C0000B2, "debug port error")
        self._reg(4, 0)
        require(self._cmd(3)[0] == 0, "disconnect")
        self.stage = "stock verified"

    def _run(self, baseline, plan, after_reset, steps=None, evidence=None):
        require(self.stage == "new", "session consumed")
        require(type(baseline) is Baseline and (steps is None or not plan), "recovery only")
        expected = baseline.stock if steps is None else committed_image(baseline, steps)
        if evidence is not None:
            evidence.mkdir(mode=0o700)
        self._begin(baseline, expected, not plan, after_reset, evidence)
        matched = True
        if plan:
            self.stage = "placement reset"
            self._pulse(baseline)
            require(self.observations[-1].consistent(), "unexpected placement reset history")
            self.stage = "placement"
            matched = self._copy(plan, baseline)
        self._restore(baseline, expected, recovering=not plan, evidence=evidence)
        self._finish()
        require(matched, "SRAM readback mismatch, recovered stock")
        # Only inert placement defers a final history anomaly until stock runs.
        if plan:
            require(self.observations[-1].consistent(), "unexpected recovery reset history")

    def transfer(self, baseline, image):
        self._run(baseline, placement(image), False)

    def recover(self, baseline, *, after_reset=False, evidence=None):
        """Separately authorized, fresh probe session. No SRAM payload."""
        self._run(baseline, (), after_reset, evidence=evidence)

    def recover_committed(self, baseline, steps, *, after_reset=False, evidence=None):
        """Reset to stock only with an independently reconstructed committed store."""
        require(steps is not None, "missing committed steps")
        self._run(baseline, (), after_reset, steps, evidence)
