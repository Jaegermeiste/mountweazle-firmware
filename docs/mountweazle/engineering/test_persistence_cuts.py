"""M0 offline two-page thought experiment. No target addresses or device I/O."""
import struct
import unittest
import zlib

PAGE = 2048
ERASED = b"\xff" * PAGE
BODY = struct.Struct("<I16s")
CRC = struct.Struct("<I")
STAMP = b"\x00\x00"


def record(seq, value):
    body = BODY.pack(seq, bytes([value]) * 16)
    return body + CRC.pack(zlib.crc32(body)) + STAMP


def recover(pages):
    valid = []
    for page in pages:
        body = page[:BODY.size]
        pos = BODY.size + CRC.size
        if page[pos:pos+2] == STAMP and CRC.unpack_from(page, BODY.size)[0] == zlib.crc32(body):
            valid.append(BODY.unpack(body))
    return max(valid, default=None)


def page_for(data):
    return data + ERASED[len(data):]


class InterruptionTests(unittest.TestCase):
    def test_reuse_in_both_directions(self):
        old, current, new = [record(i, i) for i in (1, 2, 3)]
        for spare in (0, 1):
            pages = [page_for(current)] * 2
            # Interrupted erase modeled as an erased halfword prefix.
            for stop in range(0, PAGE+1, 2):
                pages[spare] = ERASED[:stop] + page_for(old)[stop:]
                self.assertEqual(recover(pages), BODY.unpack_from(current))
            # Stop after each byte too, covering a partially written stamp.
            for stop in range(len(new)+1):
                pages[spare] = page_for(new[:stop])
                expected = new if stop == len(new) else current
                self.assertEqual(recover(pages), BODY.unpack_from(expected))
            # Simulate one corrupt bit in every position of the new record.
            for bit in range(len(new)*8):
                corrupt = bytearray(new)
                corrupt[bit//8] ^= 1 << (bit%8)
                pages[spare] = page_for(corrupt)
                self.assertEqual(recover(pages), BODY.unpack_from(current))

    def test_shared_erase_domain(self):
        old, latest = record(1, 1), record(2, 2)
        self.assertEqual(recover([page_for(old), ERASED]), BODY.unpack_from(old))
        self.assertEqual(recover([ERASED, page_for(latest)]), BODY.unpack_from(latest))
        self.assertIsNone(recover([ERASED, ERASED]))


if __name__ == "__main__":
    unittest.main()
