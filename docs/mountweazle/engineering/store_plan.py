# SPDX-License-Identifier: MIT
"""Independent offline model for the CCT7 private 55-page maintenance fixture."""
from dataclasses import dataclass
import struct
import zlib

PAGE = 2048
STORE_PAGES = 55
ERASED = b"\xff" * PAGE
HEADER = struct.Struct("<4sHHI")
TRAILER = struct.Struct("<IH")
BODY = PAGE - TRAILER.size
EVENT = struct.Struct("<HIIQ")
# Store-relative page numbers and fixed single-event fixtures in split_store.rs.
RINGS = {"critical": (8, 4, 3), "routine": (12, 41, 2)}
BATCHES = {"critical-batch": "critical", "routine-batch": "routine"}
OPERATIONS = ("install", "recover-first", "replace", *RINGS, *BATCHES, "crash")
# Independent V1 allowlist from events.rs and JournalPools::enqueue. Sequence
# gaps are legal because the runtime stream and both pools share a counter.
KINDS = {
    "critical": {0x003},
    "routine": {0x001, 0x002, 0x005, 0x006, 0x009, 0x201, 0x202, 0x203, 0x204, 0x205, 0x302, 0x303},
}


def record(page, magic):
    """A torn page cannot supply a generation. Never guess a newer format."""
    checksum, marker = TRAILER.unpack_from(page, BODY)
    if marker or page[:4] != magic or zlib.crc32(page[:BODY]) != checksum:
        return None
    _, version, length, generation = HEADER.unpack_from(page)
    if version != 1:
        raise ValueError("unknown record version")
    if not generation or length > BODY - HEADER.size:
        return None
    return generation, page[HEADER.size:HEADER.size + length]


def successor(generation):
    if generation == 0xffffffff:
        raise ValueError("generation exhausted")
    return generation + 1


def ring_target(pages, first, count):
    # Reconstruct history backwards from the maximum, independently of the
    # firmware's forward scan. Ignore torn pages, including an erased oldest.
    ring = pages[first:first + count]
    history = {}
    for slot, page in enumerate(ring):
        item = record(page, b"MWEV")
        if item:
            generation, _ = item
            if generation in history:
                raise ValueError("duplicate journal generation")
            history[generation] = slot
    if not history:
        if ERASED not in ring:
            raise ValueError("no readable record or erased page")
        return first + ring.index(ERASED), 1
    newest = max(history)
    for generation, slot in history.items():
        distance = newest - generation
        if distance >= count or slot != (history[newest] - distance) % count:
            raise ValueError("ambiguous journal history")
    return first + (history[newest] + 1) % count, successor(newest)


def settings_target(slots, operation, expected):
    if operation == "install":
        if slots != [ERASED, ERASED]:
            raise ValueError("installation requires two erased slots")
        return 0, 1
    if operation == "recover-first":
        # Compare complete halfwords through the last programmed pair.
        source, spare = slots
        end = (len(source.rstrip(b"\xff")) + 1) & ~1
        if not end or end > PAGE - 2 or spare != ERASED or source[:end] != expected[:end]:
            raise ValueError("incompatible interrupted installation")
        return 1, 1
    left, right = (record(page, b"MWCF") for page in slots)
    if left and right and left[0] == right[0] and left[1] != right[1]:
        raise ValueError("conflicting settings")
    if left and (not right or left[0] >= right[0]):
        return 1, successor(left[0])
    if right:
        return 0, successor(right[0])
    raise ValueError("no active settings")


def journal_pool(operation, payload, boot_id):
    """Check the planned bytes independently of the observed page and CRC."""
    if operation == "crash":
        if boot_id is not None or len(payload) != 196 or payload[:4] != b"MWC1":
            raise ValueError("expected one retained report")
        text = payload[4:].rstrip(b"\0")
        if (not text.startswith((b"CRITICAL Rust panic ", b"CRITICAL Rust assert "))
                or not text.endswith(b"\r\n") or text.count(b"\r\n") != 2
                or any(byte < 32 or byte > 126 for byte in text.replace(b"\r\n", b""))):
            raise ValueError("invalid retained text")
        return "critical"

    # Only the original one-event fixtures have an implicit boot.
    if boot_id is None and operation in RINGS:
        boot_id = 2
    if type(boot_id) is not int or not 1 <= boot_id <= 0xffffffff:
        raise ValueError("invalid journal boot ID")
    if operation in RINGS:
        if payload != EVENT.pack(RINGS[operation][2], boot_id, 1, 0):
            raise ValueError("wrong journal event")
        return operation

    pool = BATCHES[operation]
    if not payload or len(payload) % EVENT.size:
        raise ValueError("incomplete event batch")
    last_sequence = last_time = 0
    for kind, boot, sequence, uptime in EVENT.iter_unpack(payload):
        if kind not in KINDS[pool] or boot != boot_id:
            raise ValueError("wrong event pool or boot")
        if sequence <= last_sequence or uptime < last_time:
            raise ValueError("invalid event order")
        last_sequence, last_time = sequence, uptime
    return pool


def prepare(store, operation, generation, payload, *, boot_id=None):
    """Derive destination and page from prior bytes and a separately expected result."""
    if len(store) != STORE_PAGES * PAGE:
        raise ValueError("incomplete store")
    if operation not in OPERATIONS or type(generation) is not int or not 1 <= generation <= 0xffffffff:
        raise ValueError("invalid operation or generation")
    if not 0 < len(payload) <= BODY - HEADER.size:
        raise ValueError("invalid payload size")
    pages = [store[pos:pos + PAGE] for pos in range(0, len(store), PAGE)]
    journal = operation in RINGS or operation in BATCHES or operation == "crash"
    magic = b"MWEV" if journal else b"MWCF"
    body = (HEADER.pack(magic, 1, len(payload), generation) + payload).ljust(BODY, b"\xff")
    expected = body + TRAILER.pack(zlib.crc32(body), 0)
    if journal:
        pool = journal_pool(operation, payload, boot_id)
        first, count, _ = RINGS[pool]
        destination = ring_target(pages, first, count)
    else:
        if boot_id is not None:
            raise ValueError("unexpected journal boot ID")
        destination = settings_target(pages[:2], operation, expected)
    if generation != destination[1]:
        raise ValueError("plan disagrees with prior history")
    return destination[0], expected


@dataclass(frozen=True)
class Step:
    """One reviewed operation. No raw page, controller address or target dump."""

    number: int
    operation: str
    page: int
    generation: int
    candidate: bytes

    def apply(self, store):
        if (type(self.number) is not int or not 0 < self.number <= 0xffffffff
                or type(self.page) is not int or type(self.operation) is not str
                or type(self.candidate) is not bytes or type(store) is not bytes):
            raise ValueError("invalid reviewed step")
        payload, boot = self.candidate, None
        if self.operation in RINGS:
            if payload:
                raise ValueError("journal event is derived")
            boot = self.number
            payload = EVENT.pack(RINGS[self.operation][2], boot, 1, 0)
        elif self.operation in BATCHES:
            boot = self.number
        page, image = prepare(store, self.operation, self.generation, payload, boot_id=boot)
        if page != self.page:
            raise ValueError("different planned page")
        return store[:page * PAGE] + image + store[(page + 1) * PAGE:]

    def envelope(self, uid, store):
        """Encode one target offer after independently deriving its exact result."""
        if type(uid) is not bytes or len(uid) != 12:
            raise ValueError("invalid board identity")
        result = self.apply(store)
        supported = {"install": (5, 47), "replace": (2, 15), "critical": (3, 23), "routine": (4, 23)}
        if self.operation not in supported:
            raise ValueError("unsupported launch")
        command, token = supported[self.operation]
        previous = 0 if self.operation in RINGS else self.generation - 1
        body = struct.pack("<3I", self.number, previous, len(self.candidate)) + self.candidate
        address = 0x08024800 + self.page * PAGE
        permit = uid + struct.pack("<6I", command, self.number, 7, address, self.page, self.generation)
        return struct.pack("<2I", token, command) + body, permit + body, result
