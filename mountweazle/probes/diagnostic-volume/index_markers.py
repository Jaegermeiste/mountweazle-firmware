# SPDX-License-Identifier: MIT
"""Hidden, empty VFAT markers on the generated diagnostic fixture only."""
from metadata import ENTRY, entry
from shared_icons import ASSET_ATTRIBUTES

# No corresponding Windows or Baloo marker is defined. The Spotlight
# candidate needs host qualification. Never inject these into user media.
MARKERS = (
    (b"NOMEDI~1   ", ".nomedia"),
    (b"TRACKE~1   ", ".trackerignore"),
    (b"METADA~1   ", ".metadata_never_index"),
)


def add_markers(root):
    """Reserve contiguous slots without consuming a data cluster."""
    if len(root) not in (512, 1024) or root[3 * ENTRY:3 * ENTRY + 12] != b"MOUNTWEAZLE\x08":
        raise ValueError("expected generated diagnostic root")
    start = next((pos for pos in range(0, len(root), ENTRY) if not root[pos]), len(root))
    if start < 4 * ENTRY or any(root[start:]):
        raise ValueError("unexpected diagnostic directory tail")
    aliases = {bytes(root[pos:pos + 11]) for pos in range(0, start, ENTRY)}
    rows = bytearray()
    for alias, name in MARKERS:
        if alias in aliases:
            raise ValueError("marker alias already present")
        # Each long entry holds 13 UTF-16 code units, including padding.
        slots = (len(name.encode("utf-16le")) + 2 + 25) // 26
        group = bytearray((slots + 1) * ENTRY)
        entry(group, slots, alias, ASSET_ATTRIBUTES, 0, long_name=name)
        rows.extend(group)
    if start + len(rows) + ENTRY > len(root):
        raise ValueError("no room for markers and directory terminator")
    root[start:start + len(rows)] = rows
