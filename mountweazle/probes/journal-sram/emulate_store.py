# SPDX-License-Identifier: MIT
"""Independent NOR contents for the split ARM emulator. No hardware paths."""
from pathlib import Path
import runpy
import struct
import zlib

# Load the same pure prior-image model as the offline full-readback tool.
# Keep the emulator isolated from the packaging and USB environments.
MODEL = Path(__file__).resolve().parents[3] / "docs/mountweazle/engineering/store_plan.py"
model = runpy.run_path(str(MODEL))
prepare, Step = model["prepare"], model["Step"]

# Thumb instructions for a single journal turn, independent of ring length.
JOURNAL_LIMIT = 40_000
# Separate mailbox validation from completion, including final readback.
SUBMIT_LIMIT = 350_000
SETTINGS_LIMIT = 220_000
PAGE = 2048
BODY_STEPS = (PAGE - 2) // 2
NOR = 0x60000000
MAILBOX = NOR + 55 * PAGE
SCSI = (b"[system]\nschema_version=1\n[profile.test]\nhead_settle_ms=12\n"
        b"[drive_a]\nphysical_unit=0\ninstance_id=a\nprofile=test\n"
        b"[drive_b]\nphysical_unit=1\ninstance_id=b\nprofile=test\n")
UFI = (SCSI.replace(b"schema_version=1", b"schema_version=2")
       + b"[diagnostics]\nvisibility=Letterless\n[usb]\nfloppy_subclass=UFI\n")


# Exercise both maximum-length copies, including the equal-generation tie.
MAX_PAYLOAD = PAGE - 18
DENSE = SCSI.ljust(MAX_PAYLOAD, b"\n")


def committed(data, generation):
    header = struct.pack("<4sHHI", b"MWCF", 1, len(data), generation)
    body = (header + data).ljust(PAGE - 6, b"\xff")
    return body + struct.pack("<IH", zlib.crc32(body), 0)


def full_ring(cpu, first, count, kind):
    for index in range(count):
        generation = index + 1
        event = struct.pack("<HIIQ", kind, 1, generation, 0)
        body = b"MWEV" + committed(event, generation)[4:-6]
        page = body + struct.pack("<IH", zlib.crc32(body), 0)
        cpu.mem_write(NOR + (first + index) * PAGE, page)


def start(cpu, selector, saved):
    cpu.mem_map(NOR, 58 * PAGE)
    cpu.mem_write(NOR, b"\xff" * (55 * PAGE))
    if selector == 0:
        cpu.mem_write(NOR, committed(SCSI, 1))
    elif selector == 1:
        assert len(saved) == 55 * PAGE
        cpu.mem_write(NOR, bytes(saved))
    if selector == 3:
        cpu.mem_write(NOR, committed(DENSE, 1) * 2)
        full_ring(cpu, 8, 4, 3)
        full_ring(cpu, 12, 41, 2)
    return NOR


def sibling_replay(cpu, invoke, blocked, saved):
    """Reject one pool, then drain the other without rebuilding the owner."""
    rejected, pending = 5, 2
    healthy, slot, generation, kind = (4, 12, 42, 2) if blocked == 3 else (3, 8, 5, 3)

    def until_refusal(command):
        # The retained event will fail again after the healthy batch drains.
        for _ in range(BODY_STEPS + 2 * 45 + 10):
            result = invoke(command, MAILBOX, True)
            if result == rejected:
                return
            assert result == pending, (blocked, command, result)
            command = 1
        raise AssertionError("blocked journal did not report refusal")

    until_refusal(blocked)
    assert cpu.mem_read(NOR, len(saved)) == saved
    assert invoke(0, MAILBOX, True) == pending
    # The rejected queue is still nonempty. A valid request must wait.
    cpu.mem_write(MAILBOX, struct.pack("<II", 1, len(UFI)) + UFI)
    assert invoke(2, MAILBOX, False) == 4
    assert cpu.mem_read(NOR, len(saved)) == saved
    until_refusal(healthy)
    after = cpu.mem_read(NOR, len(saved))
    start = slot * PAGE
    page = after[start:start + PAGE]
    assert after[:start] == saved[:start] and after[start + PAGE:] == saved[start + PAGE:]
    assert page[:12] == struct.pack("<4sHHI", b"MWEV", 1, 18, generation), page[:30]
    assert page[12:18] == struct.pack("<HI", kind, 1)
    assert page[-6:] == struct.pack("<IH", zlib.crc32(page[:-6]), 0)
    assert invoke(5, MAILBOX, False) == 1
    assert invoke(6, MAILBOX, False) == zlib.crc32(SCSI)


def replay(cpu, invoke, selector, saved, usb, advance_clock):
    idle, pending, committed_status, busy, rejected = range(1, 6)

    def poll(command=1, *, journal=False):
        return invoke(command, MAILBOX, journal)

    def submit(expected, data):
        cpu.mem_write(MAILBOX, struct.pack("<II", expected, len(data)) + data)
        return poll(2)

    if selector == 1:
        assert poll(5) == 2 and poll(6) == zlib.crc32(UFI)
        return

    full = selector == 3
    original = DENSE if full else SCSI
    candidate = UFI.ljust(MAX_PAYLOAD, b"\n") if full else UFI
    if full:
        # Stale requests still parse both the request and active settings.
        for padding in (b" ", b"#\n", b"[usb]\n", b" \t\r\n"):
            count = (MAX_PAYLOAD - len(UFI)) // len(padding)
            data = (UFI + padding * count).ljust(MAX_PAYLOAD, b" ")
            assert submit(2, data) == rejected
        assert cpu.mem_read(NOR, 2 * PAGE) == committed(original, 1) * 2
    assert poll(5) == 1 and poll(6) == zlib.crc32(original)
    assert submit(1, b"invalid") == rejected
    assert submit(1, UFI.replace(b"visibility=Letterless", b"enabled=true")) == rejected
    assert submit(1, UFI.replace(b"schema_version=2", b"schema_version=1")) == rejected
    assert submit(2, candidate) == rejected
    assert submit(1, candidate) == pending
    assert poll(2) == busy
    assert poll(3) == pending  # critical arrival and erase completion
    assert poll(0) == pending  # no body launch outside the window
    assert poll(4) == pending  # routine arrival and body launch
    usb()
    body = committed(candidate, 2)
    for step in range(1, BODY_STEPS + 1):
        assert poll() == pending
        if step in (1, 512, BODY_STEPS):
            prefix = body[:2 * step].ljust(PAGE, b"\xff")
            assert cpu.mem_read(NOR + PAGE, PAGE) == prefix
            if step == 1:
                assert poll(0) == pending
                assert cpu.mem_read(NOR + PAGE, PAGE) == prefix
            usb()
    assert cpu.mem_read(NOR + PAGE, PAGE) == body[:-2] + b"\xff\xff"
    assert poll() == pending
    assert cpu.mem_read(NOR + PAGE, PAGE) == body
    assert poll() == committed_status
    assert poll(5) == 1 and poll(6) == zlib.crc32(original)
    before = cpu.mem_read(NOR, 55 * PAGE)
    # Preserve one scan per page, preparation and the original operation
    # boundaries. Each body now needs BODY_STEPS separate progress turns.
    turns = 45 + 2 + (12 if full else 8) + 2 * (BODY_STEPS - 1)
    for index in range(turns):
        # The last slot is reserved for critical faults. Space 30 additional
        # arrivals by synthetic minutes to respect the logger's admission cap.
        if full and index < 30:
            advance_clock(60 * (index + 1))
            status = poll(4, journal=True)
        else:
            status = poll(journal=True)
        if index == 0:
            assert poll(2) == busy
        if status == idle:
            assert index + 1 == turns
            break
        assert status == pending
        # Exercise both channels across discovery, erase and marker turns,
        # plus regularly during both long bodies. The critical ring goes first.
        if full and (index < 10 or BODY_STEPS <= index < BODY_STEPS + 58
                     or index >= turns - 4 or index % 128 == 0):
            usb()
    else:
        raise AssertionError("journal never drained")
    saved[:] = cpu.mem_read(NOR, 55 * PAGE)
    assert saved[:2 * PAGE] == committed(original, 1) + committed(candidate, 2)
    preceding = 0
    for index in range(2, 55):
        page = saved[index * PAGE:(index + 1) * PAGE]
        if index in (8, 12):
            expected = {8: 5, 12: 42}[index] if full else 1
            assert int.from_bytes(page[8:12], "little") == expected
            events = 31 if full and index == 12 else 1
            assert int.from_bytes(page[6:8], "little") == events * 18, (index, page[:12])
            assert page[:4] == b"MWEV" and page[-2:] == bytes(2)
            assert zlib.crc32(page[:-6]) == int.from_bytes(page[-6:-2], "little")
            # Reconcile the emitted foreground rows against the injected kind,
            # boot and minute schedule. USB traffic shares the sequence, so
            # permit gaps but no duplicates or reversal across these batches.
            rows = bytes(page[12:12 + events * 18])
            op, code = ("critical-batch", 3) if index == 8 else ("routine-batch", 2)
            for minute, (event, boot, sequence, when) in enumerate(struct.iter_unpack("<HIIQ", rows)):
                assert (event, boot, when) == (code, 1, minute * 60_000_000), (op, minute, when)
                assert sequence > preceding
                preceding = sequence
            assert prepare(before, op, expected, rows, boot_id=1) == (index, page)
        else:
            assert page == before[index * PAGE:(index + 1) * PAGE], index
    print(f"Journal turns {turns}, full={full}")
    print("Thumb shared store: settings, both rings, deferred activation and USB passed")


def restart_cases(saved):
    """Cold boots from the shared writer's output and an independent rollback image."""
    first = committed(SCSI, 1)
    second = committed(UFI, 2)
    assert saved[:2 * PAGE] == first + second
    erased = b"\xff" * PAGE
    # Model a fresh destination generation even when restoring older values.
    for index, body, prior, after in (
        (1, second, (1, SCSI), (2, UFI)),
        (0, committed(SCSI, 3), (2, UFI), (3, SCSI)),
    ):
        for cut in (0, PAGE // 2, PAGE - 2, PAGE - 1, PAGE):
            snapshot = saved.copy()
            start = index * PAGE
            snapshot[start:start + PAGE] = body[:cut] + erased[cut:]
            generation, payload = after if cut == PAGE else prior
            yield snapshot, generation, zlib.crc32(payload)


# Exclusive startup scans four critical pages for duplication and destination.
# The smaller foreground limit still applies to each actual write turn.
ARCHIVE_LIMIT = 320_000


def crash_record(generation):
    payload = b"MWC1" + b"CRITICAL Rust panic fixture\r\nsynthetic fault\r\n".ljust(192, b"\0")
    body = b"MWEV" + committed(payload, generation)[4:-6]
    return payload + struct.pack("<I", zlib.crc32(payload)), body + struct.pack("<IH", zlib.crc32(body), 0)


def archive_cases(saved):
    """Reconstruct warm resets in a full critical ring after generation five."""
    mailbox, target = crash_record(6)
    start = 9 * PAGE
    previous = saved[start:start + PAGE]
    assert int.from_bytes(previous[8:12], "little") == 2
    expected = saved.copy()
    expected[start:start + PAGE] = target
    for erased in (0, PAGE // 2, PAGE):
        torn = saved.copy()
        torn[start:start + erased] = b"\xff" * erased
        yield torn, (mailbox, expected, False)
    for written in (PAGE // 2, PAGE - 2, PAGE - 1, PAGE):
        torn = saved.copy()
        torn[start:start + PAGE] = target[:written].ljust(PAGE, b"\xff")
        yield torn, (mailbox, expected, written == PAGE)


def archive_replay(cpu, address, invoke, case):
    mailbox, expected, durable = case
    cpu.mem_write(address, mailbox)

    def archive():
        return invoke(7, MAILBOX, False)

    if not durable:
        # The expected report comes from the retained mailbox before the
        # first archive turn. A lost acknowledgement must not append again.
        prior = bytes(cpu.mem_read(NOR, len(expected)))
        changed, = (slot for slot in range(8, 12)
                    if prior[slot * PAGE:(slot + 1) * PAGE] != expected[slot * PAGE:(slot + 1) * PAGE])
        target = expected[changed * PAGE:(changed + 1) * PAGE]
        generation = int.from_bytes(target[8:12], "little")
        assert prepare(prior, "crash", generation, mailbox[:-4]) == (changed, target)
        status = archive()
        assert status == 2, status
        assert invoke(2, MAILBOX, False) == 4  # settings cannot seize the controller
        for _ in range(6 + BODY_STEPS - 1):
            if invoke(1, MAILBOX, True) == 1:
                break
        else:
            raise AssertionError("critical archive did not complete")
        assert cpu.mem_read(address, len(mailbox)) == mailbox
    assert archive() == 3  # verify before retiring, even after a lost callback
    assert cpu.mem_read(address, 4) == bytes(4)
    assert archive() == 1
    assert cpu.mem_read(NOR, len(expected)) == expected


def degraded_replay(cpu, address, invoke, blocked, saved, activated):
    """Exercise independent settings ownership and retained crash recovery."""
    mailbox, target = crash_record(5)
    expected = bytearray(saved)
    cpu.mem_write(address, mailbox)

    if blocked == 3:
        # There is no safe destination. Repeated discovery cannot retire RAM.
        for _ in range(2):
            assert invoke(7, MAILBOX, False) == 5
            assert cpu.mem_read(address, len(mailbox)) == mailbox
            assert cpu.mem_read(NOR, len(saved)) == saved
    else:
        # Critical slot zero is oldest. On reboot replay the same report
        # as if its retirement acknowledgement had been lost.
        if activated:
            assert expected[8 * PAGE:9 * PAGE] == target
        expected[8 * PAGE:9 * PAGE] = target
        archive_replay(cpu, address, invoke, (mailbox, expected, activated))

    retained = cpu.mem_read(address, len(mailbox))
    if not activated:
        cpu.mem_write(MAILBOX, struct.pack("<II", 1, len(UFI)) + UFI)
        assert invoke(2, MAILBOX, False) == 2
        assert invoke(7, MAILBOX, False) == 4
        for _ in range(BODY_STEPS + 6):
            status = invoke(1, MAILBOX, False)
            if status == 3:
                break
            assert status == 2
        else:
            raise AssertionError("settings writer did not finish")
        expected[PAGE:2 * PAGE] = committed(UFI, 2)

    assert cpu.mem_read(address, len(mailbox)) == retained
    assert cpu.mem_read(NOR, len(saved)) == expected
    assert invoke(5, MAILBOX, False) == (2 if activated else 1)
    assert invoke(6, MAILBOX, False) == zlib.crc32(UFI if activated else SCSI)
    return cpu.mem_read(NOR, len(saved))


def evidence_controls(saved):
    """Exercise refusal boundaries and two distinguishable unfinished pages."""
    blank = b"\xff" * PAGE
    first = committed(SCSI, 1)[:-2] + blank[-2:]
    second = committed(UFI, 1)[:73] + blank[73:]
    rest = bytes(saved[2 * PAGE:])
    for pair, reason in (
        (blank * 2, "blank"),
        (blank + second, "spare-only"),
        (first + second, "both"),
        (first + second[:-1] + b"\x00", "torn-marker"),
        (first + second, "watchdog"),
    ):
        yield pair + rest, reason, reason == "watchdog"


def verify_export(cpu, invoke, allowed):
    """Independent byte oracle. Preserve the boot mailbox and both canaries."""
    slots = bytes(cpu.mem_read(NOR, 2 * PAGE))
    body = struct.pack("<4sHH", b"MWTE", 1, PAGE) + slots
    expected = body + struct.pack("<I", zlib.crc32(body))
    size = len(expected)
    previous = bytes(cpu.mem_read(MAILBOX, 3 * PAGE))
    try:
        cpu.mem_write(MAILBOX, b"\xa5" * len(previous))
        count = invoke(MAILBOX + 4)
        assert count == (size if allowed else 0), (count, allowed)
        actual = bytes(cpu.mem_read(MAILBOX, len(previous)))
        assert actual[:4] == b"\xa5" * 4
        assert actual[4 + size:] == b"\xa5" * (len(previous) - 4 - size)
        assert actual[4:4 + size] == (expected if allowed else bytes(size))
        data = actual[4:4 + count]
        if allowed:
            from settings_evidence import decode
            assert decode(data) == (slots[:PAGE], slots[PAGE:])
        return data
    finally:
        cpu.mem_write(MAILBOX, previous)
