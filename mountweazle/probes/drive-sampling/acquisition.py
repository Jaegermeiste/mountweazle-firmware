# SPDX-License-Identifier: MIT
"""Offline SRAM image layout and capture verification. No debugger I/O."""
import struct
import subprocess
from hashlib import sha256
from pathlib import Path

HERE = Path(__file__).resolve().parent
BASE, MAIL, GUARD, TOP = 0x20022000, 0x20026000, 0x20027000, 0x20028000
CANARY, DONE = 0x4D573031, 0x4D325631
SAMPLES, US, PERIOD = 256, 216, 20
A_IDLE, B_IDLE, B_INPUTS = 0x1A, 0x2C0, 0x418
WORD, HEADER, RECORD = struct.Struct("<I"), struct.Struct("<6I"), struct.Struct("<IHH")
SIZE = HEADER.size + SAMPLES * RECORD.size + WORD.size
VECTORS = struct.Struct("<128I")


def build(folder, optimization, *, reset_replay=False, select_replay=False,
          clock_loss=False, retention=False, nmi_pin=None):
    """Build only from the adjacent source. Keep all outputs temporary."""
    if optimization not in ("-Os", "-O2"):
        raise ValueError("unreviewed build options")
    elf, binary = folder / "capture.elf", folder / "capture.bin"
    extra = ["-DMW_RESET_REPLAY", HERE / "reset_clock.c"] if reset_replay else []
    if retention:
        if not reset_replay or select_replay or clock_loss:
            raise ValueError("retention requires passive reset replay")
        extra.append("-DMW_RETENTION_REPLAY")
    if select_replay:
        if not reset_replay:
            raise ValueError("selection requires reset replay")
        extra.append("-DMW_SELECT_REPLAY")
    if clock_loss:
        if not select_replay:
            raise ValueError("clock loss requires selection replay")
        extra.append("-DMW_CLOCK_LOSS_REPLAY")
    if nmi_pin is not None:
        if not clock_loss or type(nmi_pin) is not int or nmi_pin not in (14, 12):
            raise ValueError("NMI requires monitored select pin 14 or 12")
        extra.append(f"-DMW_NMI_PIN={nmi_pin}")
    subprocess.run(["arm-none-eabi-gcc", "-mcpu=cortex-m4", "-mthumb", optimization,
                    "-ffreestanding", "-nostdlib", "-Wall", "-Wextra", "-Wconversion",
                    "-Werror", "-fstack-usage", "-T", HERE / "capture.ld",
                    HERE / "capture.c", *extra, "-o", elf], check=True)
    subprocess.run(["arm-none-eabi-objcopy", "-O", "binary", elf, binary], check=True)
    image = binary.read_bytes()
    _, entry, stop = vectors(image)
    listing = subprocess.check_output(["arm-none-eabi-nm", elf], text=True)
    addresses = {name: int(addr, 16) for addr, _, name in
                 (line.split() for line in listing.splitlines())}
    handler = "shutdown_selects" if select_replay else "stop"
    if (addresses["vectors"], addresses["capture"], addresses[handler]) != (BASE, entry, stop):
        raise ValueError("vector targets")
    print(optimization, len(image), "bytes", sha256(image).hexdigest())
    return image


def vectors(image):
    if not VECTORS.size < len(image) <= MAIL - BASE or len(image) % WORD.size:
        raise ValueError("image extent")
    stack, entry, *faults = VECTORS.unpack_from(image)
    if stack != TOP or len(set(faults)) != 1 or entry == faults[0]:
        raise ValueError("vector table")
    for address in (entry, faults[0]):
        if not address & 1 or not BASE + VECTORS.size <= address - 1 < BASE + len(image):
            raise ValueError("handler")
    return stack, entry - 1, faults[0] - 1


def prepare(image, nonce, expected_digest):
    """The caller supplies the digest of the separately retained build."""
    image = bytes(image)
    vectors(image)
    if sha256(image).digest() != expected_digest:
        raise ValueError("image identity")
    if not 0 < nonce <= 0xFFFFFFFF:
        raise ValueError("capture nonce")
    request = HEADER.pack(0, nonce, 0, 0, 0, CANARY)
    return {BASE: image, MAIL: request + bytes(SAMPLES * RECORD.size) + WORD.pack(CANARY),
            GUARD: WORD.pack(CANARY)}


def transfer(image, nonce, expected_digest, write_word, read_word):
    """Stage only in the isolated model. No reset, register setup or release."""
    regions = prepare(image, nonce, expected_digest)
    words = [(base + offset, WORD.unpack_from(data, offset)[0])
             for base, data in regions.items() for offset in range(0, len(data), WORD.size)]
    for address, word in words:
        write_word(address, word)
    # A full second pass also detects aliasing and later clobbers.
    for address, word in words:
        if read_word(address) != word:
            raise ValueError(f"SRAM readback at {address:#x}")


def check_upload(regions, read):
    for address, expected in regions.items():
        if read(address, len(expected)) != expected:
            raise ValueError("SRAM readback")


def checked_records(image, nonce, expected_digest, read, *, selection=False):
    """Check integrity and cadence. The caller must still validate the pin sequence."""
    regions = prepare(image, nonce, expected_digest)
    del regions[MAIL]
    check_upload(regions, read)
    report = bytes(read(MAIL, SIZE))
    if len(report) != SIZE or report != read(MAIL, SIZE):
        raise ValueError("unstable report")
    state, tag, count, checksum, width, guard = HEADER.unpack_from(report)
    if (state, tag, count, guard) != (DONE, nonce, SAMPLES, CANARY):
        raise ValueError("completion")
    if not 0 < width <= 2 * US or report[-4:] != WORD.pack(CANARY):
        raise ValueError("bounds")
    records = report[HEADER.size:-WORD.size]
    digest = 2166136261
    for word in (tag, *struct.unpack(f"<{2 * SAMPLES}I", records), width):
        digest = (digest ^ word) * 16777619 & 0xFFFFFFFF
    if digest != checksum:
        raise ValueError("integrity")
    if selection:
        selection_trace(records)
        return records
    for index, (stamp, _, _) in enumerate(RECORD.iter_unpack(records), 1):
        if not 0 <= stamp - index * PERIOD <= 2:
            raise ValueError("cadence")
    return records


def selection_trace(records):
    """Decode the active-only format after integrity checks. Return plain Rust snapshots."""
    if len(records) != SAMPLES * RECORD.size:
        raise ValueError("selection length")
    return _selection_prefix(records)


def _selection_prefix(records):
    plain = bytearray()
    for index, (stamp, port_a, port_b) in enumerate(RECORD.iter_unpack(records)):
        sample, command = stamp & 0xFFFF, stamp >> 16
        due = (index + 1) * PERIOD
        if not due <= sample <= due + 2:
            raise ValueError("cadence")
        if index + 1 in (32, 96, 128, 192):
            if not sample <= command < due + PERIOD:
                raise ValueError("command time")
        elif command:
            raise ValueError("unexpected command")
        expected_a = 0x0E if 32 <= index < 96 else 0x1E
        expected_b = 0x4D8 if 128 <= index < 192 else 0x6D8
        if (port_a, port_b) != (expected_a, expected_b):
            raise ValueError("unexpected selection")
        plain.extend(RECORD.pack(sample, port_a, port_b))
    return bytes(plain)


def verify_selection(image, nonce, expected_digest, read):
    return checked_records(image, nonce, expected_digest, read, selection=True)


def verify(image, nonce, expected_digest, read):
    """The physical adapter always requires an idle, disconnected bus."""
    records = checked_records(image, nonce, expected_digest, read)
    for _, port_a, port_b in RECORD.iter_unpack(records):
        if port_a != A_IDLE or port_b & ~B_INPUTS != B_IDLE:
            raise ValueError("non-idle or unexpected signals")
    return records


def verify_interruption(image, nonce, expected_digest, read, *, pin):
    """Accept evidence of a specific interrupted run, never a complete trace."""
    if type(pin) is not int or pin not in (14, 12):
        raise ValueError("interrupt pin")
    regions = prepare(image, nonce, expected_digest)
    del regions[MAIL]
    check_upload(regions, read)
    report = bytes(read(MAIL, SIZE))
    if len(report) != SIZE or report != read(MAIL, SIZE):
        raise ValueError("unstable interruption report")
    state, tag, count, checksum, width, guard = HEADER.unpack_from(report)
    expected = 40 if pin == 14 else 136
    if (state, tag, count, guard) != (10, nonce, expected, CANARY) or not 0 < width <= 2 * US:
        raise ValueError("wrong interruption")
    end = HEADER.size + count * RECORD.size
    records = report[HEADER.size:end]
    digest = 2166136261
    for word in (tag, *struct.unpack(f"<{2 * count}I", records), width):
        digest = (digest ^ word) * 16777619 & 0xFFFFFFFF
    if digest != checksum or any(report[end:-20]):
        raise ValueError("interruption integrity")
    # Post-release GPIO samples are raw. Ignore unrelated pins only.
    a, b, flags, exception, tail = struct.unpack("<5I", report[-20:])
    if (a & 0x1E, b & 0x6D8, flags & 0x80, exception, tail) != (0x1E, 0x6D8, 0, 2, CANARY):
        raise ValueError("NMI release evidence")
    _selection_prefix(records)
    return report
