# SPDX-License-Identifier: MIT
"""Closed 915 continuation. No device I/O, arbitrary reports or address input."""
import struct
import zlib

from maintenance_outcome import Prediction, STORE_OFFSET
from maintenance_transfer import committed_image, require
from store_plan import EVENT, PAGE, Step

# Independently reconstruct the published test decisions, never seed from
# a new flash dump. Observer numbers do not advance persistent history.
SCSI = (b"[system]\nschema_version=1\n[profile.test]\nhead_settle_ms=12\n"
        b"[drive_a]\nphysical_unit=0\ninstance_id=a\nprofile=test\n"
        b"[drive_b]\nphysical_unit=1\ninstance_id=b\nprofile=test\n")
UFI = (SCSI.replace(b"schema_version=1", b"schema_version=2")
       + b"[diagnostics]\nvisibility=Letterless\n[usb]\nfloppy_subclass=UFI\n")
PRIOR = (Step(911, "install", 0, 1, SCSI), Step(912, "critical", 8, 1, b""),
         Step(913, "replace", 1, 2, UFI), Step(914, "routine", 12, 1, b""),
         Step(915, "replace", 0, 3, SCSI))
TEXT = b"CRITICAL Rust panic fixture\r\nsynthetic fault\r\n"
COMMANDS = {"critical-batch": 7, "routine-batch": 8, "crash": 9, "observe": 10}
# Independent image pins. The original 911–915 deployment stays separate.
IMAGES = {
    "observe": ("1fa5634f54c2716a12dfa78807362f818d9a405f746a7c1647c63dcc9cdb7c85",
                0x20000e9c, 0x20000aec, 0x2000381c),
    "batch": ("36664d0806873c48a14f18e772bbf166fc6c90987e506ef76fb1256466c18974",
              0x20000ff8, 0x20000c48, 0x20003b24),
}


def rows(kind, boot, count):
    return b"".join(EVENT.pack(kind, boot, i + 1, i * 60_000_000) for i in range(count))


def observer(number, text):
    return Step(number, "observe", 0, 3, struct.pack("<3I", zlib.crc32(SCSI), 6, zlib.crc32(text)))


PLAN = (observer(916, b""),
        Step(917, "critical-batch", 9, 2, rows(3, 917, 32)),
        Step(918, "routine-batch", 13, 2, rows(2, 918, 31)),
        Step(919, "crash", 10, 3, b"MWC1" + TEXT.ljust(192, b"\0")),
        # 920 stopped at reset catch. Its identifier is retired.
        observer(921, TEXT))


def predict(baseline, prior, step):
    require(type(prior) is tuple and all(
        type(item) is Step and type(item.candidate) is bytes and type(item.operation) is str
        and all(type(n) is int for n in (item.number, item.generation, item.page))
        for item in (*prior, step)), "invalid qualification history")
    require(step in PLAN,
            "unreviewed qualification fixture")
    index = PLAN.index(step)
    require(prior == PRIOR + PLAN[1:index], "wrong qualification history")
    if step.operation != "observe":
        return Prediction.derive(baseline, prior, step)
    before = committed_image(baseline, prior)
    return Prediction(before, before, STORE_OFFSET)


def envelope(uid, step, prediction):
    command = COMMANDS[step.operation]
    body = struct.pack("<3I", step.number, 0, len(step.candidate)) + step.candidate
    address = 0x08024800 + step.page * PAGE
    offer = uid + struct.pack("<6I", command, step.number, 7, address, step.page, step.generation)
    token = 7 if step.operation == "observe" else 23
    return struct.pack("<2I", token, command) + body, offer + body, prediction.after[STORE_OFFSET:]
