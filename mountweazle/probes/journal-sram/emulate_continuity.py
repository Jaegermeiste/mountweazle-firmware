# SPDX-License-Identifier: MIT
"""Continue the synthetic 911–915 history on fresh ARM foreground boots."""
import struct
from zlib import crc32

from emulate_store import (BODY_STEPS, MAILBOX, NOR, PAGE, SCSI, UFI, Step,
                           committed, crash_record, prepare)

STORE_SIZE = 55 * PAGE
EVENT = struct.Struct("<HIIQ")
MINUTE_US = 60_000_000
ARRIVAL_MINUTES = 33
PENDING, COMMITTED, BUSY, REJECTED = range(2, 6)


def baseline():
    """Rebuild all 55 pages from the reviewed decisions, without a board dump."""
    pages = b"\xff" * STORE_SIZE
    for step in (Step(911, "install", 0, 1, SCSI), Step(912, "critical", 8, 1, b""),
                 Step(913, "replace", 1, 2, UFI), Step(914, "routine", 12, 1, b""),
                 Step(915, "replace", 0, 3, SCSI)):
        pages = step.apply(pages)
    return pages


def update(cpu, invoke, usb, advance):
    """Overflow both queues while settings owns the only writer."""
    def poll(command=1):
        return invoke(command, MAILBOX, False)

    def snapshot():
        return bytes(cpu.mem_read(NOR, STORE_SIZE))

    original = baseline()
    assert snapshot() == original
    for generation, data in ((2, UFI), (3, b"invalid"), (3, UFI[:16])):
        cpu.mem_write(MAILBOX, struct.pack("<II", generation, len(data)) + data)
        assert poll(2) == REJECTED
        assert snapshot() == original
    cpu.mem_write(MAILBOX, struct.pack("<II", 3, len(UFI)) + UFI)
    assert poll(2) == PENDING
    assert poll(2) == BUSY
    cuts = []
    # Routine arrives first. Reserve its last slot, fill all critical slots
    # and repeat both events inside the admission window.
    for minute in range(ARRIVAL_MINUTES):
        if minute:
            advance(60 * minute)
        assert poll(4) == PENDING
        if not minute:
            cuts.append(snapshot())
        assert poll(3) == PENDING
        if not minute:
            assert poll(3) == PENDING  # critical repeats bypass suppression
            assert poll(4) == PENDING  # routine repeats are suppressed
    counters = poll(8), poll(9), poll(10)
    assert counters == (2, 2, 1), counters
    candidate = committed(UFI, 4)
    expected = original[:PAGE] + candidate + original[2 * PAGE:]
    # The first two arrival turns completed erase and launched the body.
    # Every subsequent arrival advanced one halfword, including both repeats.
    completed = ARRIVAL_MINUTES * 2
    for step in range(completed + 1, BODY_STEPS + 1):
        assert poll() == PENDING
        if step in (PAGE // 4, BODY_STEPS):
            cuts.append(snapshot())
    for cut, length in zip(cuts, (0, PAGE // 2, PAGE - 2), strict=True):
        prefix = candidate[:length].ljust(PAGE, b"\xff")
        assert cut == original[:PAGE] + prefix + original[2 * PAGE:]
    assert poll() == PENDING  # marker durable, completion still outstanding
    marked = snapshot()
    assert marked == expected
    assert poll() == COMMITTED
    assert snapshot() == expected
    assert (poll(5), poll(6)) == (3, crc32(SCSI))
    usb()
    # The first changed journal must be critical, despite arriving second.
    critical = NOR + 9 * PAGE
    routine = NOR + 13 * PAGE
    for turn in range(2 * BODY_STEPS + 100):
        status = invoke(1, MAILBOX, True)
        if not turn:
            assert poll(2) == BUSY
        if cpu.mem_read(routine, 2) != b"\xff\xff":
            assert cpu.mem_read(critical + PAGE - 2, 2) == bytes(2)
        if status == 1:
            break
        assert status == PENDING
    else:
        raise AssertionError("queues did not drain")
    counters = poll(8), poll(9), poll(10)
    assert counters == (2, 2, 1), counters
    final = snapshot()
    sequences = set()
    for index, pool, kind, count in ((9, "critical", 3, 32), (13, "routine", 2, 31)):
        offset = index * PAGE
        rows = final[offset + 12:offset + 12 + count * EVENT.size]
        for position, (event, boot, sequence, uptime) in enumerate(EVENT.iter_unpack(rows)):
            minute = max(0, position - 1) if pool == "critical" else position
            assert (event, boot, uptime) == (kind, 1, minute * MINUTE_US)
            assert sequence not in sequences
            sequences.add(sequence)
        assert prepare(expected, pool + "-batch", 2, rows, boot_id=1) == (index, final[offset:offset + PAGE])
        expected = expected[:offset] + final[offset:offset + PAGE] + expected[offset + PAGE:]
    assert final == expected
    return cuts, marked, final


def verify_continuity(boot, watchdog):
    scsi = (3, crc32(SCSI))
    ufi = (4, crc32(UFI))
    cuts, marked, final = boot(baseline(), 0, restart=scsi, continuation=update)
    for cut in cuts:
        for flags in (0, watchdog):
            boot(cut, 0, restart=scsi, reset_flags=flags)
    for flags in (0, watchdog):
        boot(marked, 1, restart=ufi, reset_flags=flags)
    mailbox, page = crash_record(3)
    expected = final[:10 * PAGE] + page + final[11 * PAGE:]
    archived = boot(final, 1, restart=ufi, archive=(mailbox, expected, False))
    boot(archived, 1, restart=ufi, archive=(mailbox, expected, True))

    def recover(cpu, invoke, _usb, _advance):
        text = mailbox[4:-4].rstrip(b"\0")
        for candidate, status in ((text[:-1], REJECTED), (text, COMMITTED)):
            cpu.mem_write(MAILBOX, struct.pack("<II", 0, len(candidate)) + candidate)
            assert invoke(11, MAILBOX, False) == status
        assert cpu.mem_read(NOR, STORE_SIZE) == expected

    boot(archived, 1, restart=ufi, cold_archive=True, continuation=recover)
    print("Thumb 915 continuity: settings cuts, queue pressure, priority and crash retirement passed")
