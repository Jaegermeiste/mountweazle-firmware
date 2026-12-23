# SPDX-License-Identifier: MIT
"""Exercise the 96 KiB transfer policy with synthetic bytes, without a probe."""
import unittest
from hashlib import sha256
from unittest.mock import patch

import sram_window as window


def sample(size=window.WINDOW, handler=window.BASE + window.VECTORS.size + 1):
    return window.VECTORS.pack(window.STACK, *([handler] * 127)).ljust(size, b"\x00")


class WindowTests(unittest.TestCase):
    def test_launch_tracks_relocated_reset_handler(self):
        memory = {}
        for vector in (0x2000EA99, 0x2000EA55):
            image = sample(handler=vector)
            with patch.object(window, "INTEGRATED", sha256(image).hexdigest()):
                entry = window.transfer(image, None, memory.__setitem__, memory.__getitem__)
                self.assertEqual(entry, vector - 1)
                self.assertEqual(window.launch_pc(vector, entry), entry)
        with self.assertRaises(ValueError):
            window.launch_pc(0x2000EA55, 0x2000EA98)
        with self.assertRaises(ValueError):
            window.launch_pc(0x2000EA54)

    def test_unapproved_payload_never_writes(self):
        for image in (b"", sample(), sample()[:-1], sample() + bytes(4)):
            memory = {}
            with self.assertRaises(ValueError):
                window.transfer(image, None, memory.__setitem__, memory.__getitem__)
            self.assertFalse(memory)

    def test_vectors_and_upper_storage(self):
        for handler in (window.BASE + 1, window.BASE + 512, window.INTEGRATED_END + 1):
            image = sample(handler=handler)
            with patch.object(window, "INTEGRATED", sha256(image).hexdigest()):
                with self.assertRaises(ValueError):
                    window.payload(image)
        image = sample()
        with patch.object(window, "INTEGRATED", sha256(image).hexdigest()):
            with self.assertRaises(ValueError):
                window.payload(image, b"")

    def test_boundary_and_readback(self):
        image = sample()
        with patch.object(window, "INTEGRATED", sha256(image).hexdigest()):
            memory = {}
            window.transfer(image, None, memory.__setitem__, memory.__getitem__)
            self.assertEqual(memory.pop(window.INTEGRATED_GUARD), window.GUARD_VALUE)
            self.assertEqual(set(memory), set(range(window.BASE, window.MAILBOX + window.COUNTERS_BYTES, 4)))
            for target in (window.BASE, window.MAILBOX - 4, window.INTEGRATED_GUARD):
                def corrupt(address):
                    return memory[address] ^ int(address == target)

                with self.assertRaisesRegex(ValueError, "readback"):
                    window.transfer(image, None, memory.__setitem__, corrupt)

    def test_control_spans_and_interruption(self):
        image = sample(handler=window.CONTROL_CODE + window.VECTORS.size + 1)
        spans = bytes(window.SPANS_END - window.SPANS)
        with patch.object(window, "CONTROL", sha256(image).hexdigest()), \
                patch.object(window, "SPAN_SHA256", sha256(spans).hexdigest()):
            for invalid in (None, spans[:-4], spans[:-1] + b"x"):
                with self.assertRaises(ValueError):
                    window.payload(image, invalid)
            self.assertIn(window.SPANS_END - 4, window.payload(image, spans))

            def interrupt(address, word):
                if address == window.MAILBOX - 4:
                    raise TimeoutError

            with self.assertRaises(TimeoutError):
                window.transfer(image, spans, interrupt, self.fail)


if __name__ == "__main__":
    unittest.main()
