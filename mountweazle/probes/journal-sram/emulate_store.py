# SPDX-License-Identifier: MIT
"""Independent NOR contents for the split ARM emulator. No hardware paths."""
import struct
import zlib

PAGE = 2048
NOR = 0x60000000
MAILBOX = NOR + 55 * PAGE
SCSI = (b"[system]\nschema_version=1\n[profile.test]\nhead_settle_ms=12\n"
        b"[drive_a]\nphysical_unit=0\ninstance_id=a\nprofile=test\n"
        b"[drive_b]\nphysical_unit=1\ninstance_id=b\nprofile=test\n")
UFI = SCSI + b"[usb]\nfloppy_subclass=UFI\n"


def committed(data, generation):
    header = struct.pack("<4sHHI", b"MWCF", 1, len(data), generation)
    body = (header + data).ljust(PAGE - 6, b"\xff")
    return body + struct.pack("<IH", zlib.crc32(body), 0)


def start(cpu, selector, saved):
    cpu.mem_map(NOR, 58 * PAGE)
    cpu.mem_write(NOR, b"\xff" * (55 * PAGE))
    if selector == 0:
        cpu.mem_write(NOR, committed(SCSI, 1))
    elif selector == 1:
        assert len(saved) == 55 * PAGE
        cpu.mem_write(NOR, bytes(saved))
    return NOR


def replay(cpu, invoke, selector, saved, usb):
    idle, pending, committed_status, busy, rejected = range(1, 6)

    def poll(command=1):
        return invoke(command, MAILBOX)

    def submit(expected, data):
        cpu.mem_write(MAILBOX, struct.pack("<II", expected, len(data)) + data)
        return poll(2)

    if selector == 1:
        assert poll(5) == 2 and poll(6) == zlib.crc32(UFI)
        return

    assert poll(5) == 1 and poll(6) == zlib.crc32(SCSI)
    assert submit(1, b"invalid") == rejected
    assert submit(2, UFI) == rejected
    assert submit(1, UFI) == pending
    assert poll(2) == busy
    assert poll(3) == pending  # critical arrival and erase completion
    assert poll(0) == pending  # no body launch outside the window
    assert poll(4) == pending  # routine arrival and body launch
    usb()
    assert poll(0) == pending
    assert poll() == pending
    assert cpu.mem_read(NOR + PAGE, PAGE) == committed(UFI, 2)[:-2] + b"\xff\xff"
    assert poll() == committed_status
    assert poll(5) == 1 and poll(6) == zlib.crc32(SCSI)
    assert poll() == pending
    assert poll(2) == busy  # no readback while journal owns the controller

    for _ in range(20):
        if poll() == idle:
            break
    else:
        raise AssertionError("journal never drained")
    saved[:] = cpu.mem_read(NOR, 55 * PAGE)
    assert saved[:2 * PAGE] == committed(SCSI, 1) + committed(UFI, 2)
    for index in range(2, 55):
        page = saved[index * PAGE:(index + 1) * PAGE]
        if index in (8, 12):
            assert page[:4] == b"MWEV" and page[-2:] == bytes(2)
            assert zlib.crc32(page[:-6]) == int.from_bytes(page[-6:-2], "little")
        else:
            assert page == b"\xff" * PAGE, index
    print("Thumb shared store: settings, both rings, deferred activation and USB passed")
