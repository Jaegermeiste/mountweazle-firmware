# SPDX-License-Identifier: MIT
"""Private ARM replay. No connected device, physical register or flash access."""
import os
import subprocess
import tempfile
import unittest
from hashlib import sha256
from pathlib import Path

import acquisition as ac
import unicorn as uc
from unicorn import arm_const as arm

CFG, APB, PORT_A, PORT_B = 0x40021004, 0x40021018, 0x40010808, 0x40010C08
DEBUG, CTRL, COUNT, VTOR = 0xE000EDFC, 0xE0001000, 0xE0001004, 0xE000ED08
TRACE, TAG = 1 << 24, 0x10325476
CLOCK = 0xA869E40A


class Replay:
    def __init__(self, image, *, active=False, start=0, fault=None, staged=None, nonce=TAG):
        self.image = image
        self.fault = fault
        self.reads = []
        self.stamps = 0
        self.counter_writes = []
        self.floor = ac.TOP
        self.cpu = cpu = uc.Uc(uc.UC_ARCH_ARM, uc.UC_MODE_THUMB | uc.UC_MODE_MCLASS)
        cpu.mem_map(ac.BASE, ac.TOP - ac.BASE)
        for page in (0x40010000, 0x40021000, 0xE0001000, 0xE000E000):
            cpu.mem_map(page, 4096, uc.UC_PROT_READ | uc.UC_PROT_WRITE)
        self.digest = sha256(image).digest()
        self.nonce = nonce
        self.request = ac.prepare(image, nonce, self.digest)
        if staged is None:
            ac.transfer(image, nonce, self.digest, self.put, self.get)
        else:
            # Import exactly what survived the halted transfer, including gaps.
            if len(staged) != ac.TOP - ac.BASE:
                raise ValueError("staged window")
            cpu.mem_write(ac.BASE, bytes(staged))
        ac.check_upload(self.request, cpu.mem_read)
        cpu.mem_protect(ac.BASE, ac.MAIL - ac.BASE, uc.UC_PROT_READ | uc.UC_PROT_EXEC)
        cpu.mem_protect(ac.MAIL, ac.TOP - ac.MAIL, uc.UC_PROT_READ | uc.UC_PROT_WRITE)
        self.initial = {DEBUG: 0x400 | (TRACE if active else 0), CTRL: int(active), COUNT: start,
                        VTOR: ac.BASE, CFG: CLOCK, APB: 12, PORT_A: 0xFFFF, PORT_B: 0xFFFF}
        for address, value in self.initial.items():
            self.put(address, value)
        cpu.reg_write(arm.UC_ARM_REG_SP, ac.TOP)
        cpu.reg_write(arm.UC_ARM_REG_PRIMASK, 1)
        cpu.hook_add(uc.UC_HOOK_MEM_READ, self.read)
        cpu.hook_add(uc.UC_HOOK_MEM_WRITE, self.write)

    def get(self, address):
        return ac.WORD.unpack(self.cpu.mem_read(address, 4))[0]

    def put(self, address, value):
        self.cpu.mem_write(address, ac.WORD.pack(value & 0xFFFFFFFF))

    def read(self, cpu, access, address, size, value, context):
        if ac.BASE <= address and address + size <= ac.TOP:
            return
        if size != 4 or address not in self.initial:
            raise AssertionError(f"unexpected read {address:#x}")
        if address == DEBUG and self.fault == "trace-denied":
            self.put(DEBUG, self.initial[DEBUG])
        if address == DEBUG and self.fault == "restore" and self.stamps:
            self.put(DEBUG, self.initial[DEBUG] | TRACE)
        if address == COUNT and self.get(CTRL) & 1:
            self.stamps += 1
            delta = ac.US
            if self.fault == "counter-off" and self.stamps == 10:
                self.put(CTRL, 0)
            if self.fault == "limit" and self.stamps == 21:
                delta = 3 * ac.US  # First start lands exactly two microseconds late.
            elif self.fault == "limit" and self.stamps == 22:
                delta = 2 * ac.US
            elif self.fault == "zero-width" and self.stamps == 22 or self.fault == "frozen":
                delta = 0
            elif self.fault == "late" and self.stamps == 10:
                delta = 20 * ac.US
            elif self.fault == "slow-pair" and len(self.reads) == 4:
                delta = 2 * ac.US + 1
            elif self.fault == "wrap-back" and self.stamps == 10:
                delta = -20 * ac.US
            self.put(COUNT, self.get(COUNT) + delta)
        if address in (PORT_A, PORT_B):
            self.reads.append(address)
            if len(self.reads) == 39:
                if self.fault == "corrupt-record":
                    self.put(ac.MAIL + ac.HEADER.size, 21)
                elif self.fault == "torn-b":
                    self.put(PORT_B, 0xFFFF ^ 8)
                elif self.fault == "torn-a":
                    self.put(PORT_A, 0xFFFF ^ 16)
                elif self.fault == "lost-clock":
                    self.put(CFG, 0)
                elif self.fault == "stack":
                    self.put(ac.GUARD, 0)
            if self.fault == "activity" and address == PORT_B:
                self.put(PORT_B, 0xFFFF ^ ((len(self.reads) // 4) & 1) * ac.B_INPUTS)

    def write(self, cpu, access, address, size, value, context):
        if address in (CTRL, COUNT, DEBUG) and size == 4:
            self.counter_writes.append(address)
            return
        if ac.GUARD + 4 <= address and address + size <= ac.TOP:
            self.floor = min(self.floor, address)
            return
        if size == 4 and address % 4 == 0 and (
            address in (ac.MAIL, ac.MAIL + 8, ac.MAIL + 12, ac.MAIL + 16)
            or ac.MAIL + ac.HEADER.size <= address < ac.MAIL + ac.SIZE - 4
        ):
            return
        raise AssertionError(f"unexpected write {address:#x}")

    def run(self, *, instruction_limit=500000):
        stack, entry, stop = ac.vectors(self.image)
        if self.cpu.reg_read(arm.UC_ARM_REG_SP) != stack:
            raise ValueError("initial stack")
        self.cpu.emu_start(entry | 1, stop, count=instruction_limit)
        if self.cpu.reg_read(arm.UC_ARM_REG_PC) != stop or self.cpu.mem_read(stop, 2) != b'\x00\xbe':
            raise ValueError("missed stop")
        return self.get(ac.MAIL)

    def verify(self):
        return ac.verify(self.image, self.nonce, self.digest, self.cpu.mem_read)


class Acquisition(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.temp = tempfile.TemporaryDirectory()
        cls.addClassCleanup(cls.temp.cleanup)
        cls.root = Path(cls.temp.name)
        cls.images = [ac.build(cls.root, level) for level in ("-Os", "-O2")]

    def test_rust_replay(self):
        crate = ac.HERE.parents[1] / "crates/drive-sim"
        for image in self.images:
            for active in (False, True):
                probe = Replay(image, active=active, start=0xFFFFE000, fault="activity")
                self.assertEqual(probe.run(), ac.DONE)
                self.assertEqual(probe.reads, [PORT_A, PORT_B, PORT_B, PORT_A] * ac.SAMPLES)
                self.assertEqual(probe.get(DEBUG), probe.initial[DEBUG])
                self.assertEqual(probe.get(CTRL), probe.initial[CTRL])
                if active:
                    self.assertFalse(set(probe.counter_writes) & {CTRL, COUNT})
                else:
                    self.assertEqual(probe.get(COUNT), probe.initial[COUNT])
                output = probe.verify()
                expected = b''.join(ac.RECORD.pack(index * 20, 0x1A, 0x2C0 if index % 2 == 0 else 0x6D8)
                                    for index in range(1, ac.SAMPLES + 1))
                self.assertEqual(output, expected)
                self.assertLessEqual(ac.TOP - probe.floor, 256)
                print("Emulated stack extent", ac.TOP - probe.floor)
                reader = subprocess.run(
                    ["cargo", "run", "--quiet", "--frozen", "--example", "controller_trace",
                     "--", "5", "10", "22"], cwd=crate, check=True, input=output,
                    stdout=subprocess.PIPE, env=dict(os.environ, CARGO_TARGET_DIR=str(self.root / "cargo")))
                self.assertEqual(reader.stdout, b"Complete: 256 records, settled samples by connector [0, 0]\n")

    def test_refusal(self):
        for image in self.images:
            for address, value, reason in (
                (VTOR, 0, 0), (ac.MAIL + 4, 0, 0), (ac.MAIL + 8, 1, 0),
                (ac.GUARD, 0, 2), (ac.MAIL + 20, 0, 2), (ac.MAIL + ac.SIZE - 4, 0, 2),
                (CFG, 0, 3), (APB, 4, 3), (APB, 8, 3), (CTRL, 1 << 25, 4),
                *((PORT_A, 0xFFFF ^ (1 << bit), 8) for bit in (1, 3, 4)),
                *((PORT_B, 0xFFFF ^ (1 << bit), 8) for bit in (6, 7, 9)),
            ):
                with self.subTest(address=hex(address), value=value):
                    probe = Replay(image)
                    probe.put(address, value)
                    self.assertEqual(probe.run(), reason)
                    self.assertEqual(probe.get(DEBUG), probe.initial[DEBUG])
                    with self.assertRaises(ValueError):
                        probe.verify()

    def test_image_and_entry(self):
        for image in self.images:
            digest = sha256(image).digest()
            for size in (0, 512, ac.MAIL - ac.BASE + 4, len(image) - 1):
                with self.assertRaisesRegex(ValueError, "extent"):
                    ac.prepare(bytes(size), TAG, digest)
            for nonce in (0, -1, 1 << 32):
                with self.assertRaisesRegex(ValueError, "nonce"):
                    ac.prepare(image, nonce, digest)
            for offset in (0, 4, 8, 508, 512, len(image)-1):
                changed = bytearray(image)
                changed[offset] ^= 1
                with self.assertRaises(ValueError):
                    ac.prepare(changed, TAG, digest)
            probe = Replay(image)
            for address in probe.request:
                probe.cpu.mem_write(address, b'\xaa')
                with self.assertRaisesRegex(ValueError, "SRAM readback"):
                    ac.check_upload(probe.request, probe.cpu.mem_read)
                probe.cpu.mem_write(address, probe.request[address])
            probe.cpu.reg_write(arm.UC_ARM_REG_PRIMASK, 0)
            self.assertEqual(probe.run(), 0)
            self.assertEqual(probe.counter_writes, [])
            probe.cpu.reg_write(arm.UC_ARM_REG_SP, ac.TOP - 4)
            with self.assertRaisesRegex(ValueError, "stack"):
                probe.run()

    def test_staging_is_bounded_and_never_retried(self):
        for image in self.images:
            memory = {}
            digest = sha256(image).digest()
            with self.assertRaisesRegex(ValueError, "identity"):
                ac.transfer(image, TAG, bytes(32), memory.__setitem__, memory.__getitem__)
            self.assertFalse(memory)
            expected = (set(range(ac.BASE, ac.BASE + len(image), 4))
                        | set(range(ac.MAIL, ac.MAIL + ac.SIZE, 4)) | {ac.GUARD})
            ac.transfer(image, TAG, digest, memory.__setitem__, memory.__getitem__)
            self.assertEqual(set(memory), expected)
            writes = []

            def interrupt(address, word, seen=writes):
                seen.append(address)
                if address == ac.MAIL:
                    raise OSError("interruption")

            with self.assertRaisesRegex(OSError, "interruption"):
                ac.transfer(image, TAG, digest, interrupt, memory.__getitem__)
            self.assertEqual(writes, [*range(ac.BASE, ac.BASE + len(image), 4), ac.MAIL])
            for damaged in (ac.BASE, ac.MAIL, ac.GUARD):
                read = []
                def mismatch(address, target=damaged, seen=read, bank=memory):
                    seen.append(address)
                    return bank[address] ^ int(address == target)
                with self.assertRaisesRegex(ValueError, "SRAM readback"):
                    ac.transfer(image, TAG, digest, memory.__setitem__, mismatch)
                self.assertEqual(read[-1], damaged)
                self.assertEqual(read.count(damaged), 1)

    def test_counter_limits_and_restore_failure(self):
        for image in self.images:
            delayed = Replay(image, fault="limit")
            self.assertEqual(delayed.run(), ac.DONE)
            self.assertEqual(delayed.get(ac.MAIL + 16), 432)
            self.assertEqual(ac.RECORD.unpack_from(delayed.verify())[0], 22)
            for fault, reason in (("zero-width", 6), ("trace-denied", 4), ("restore", 9)):
                probe = Replay(image, fault=fault)
                self.assertEqual(probe.run(), reason)
                with self.assertRaises(ValueError):
                    probe.verify()

    def test_evidence(self):
        probe = Replay(self.images[0])
        self.assertEqual(probe.run(), ac.DONE)
        read = probe.cpu.mem_read
        original = read(ac.MAIL, ac.SIZE)
        with self.assertRaisesRegex(ValueError, "completion"):
            ac.verify(probe.image, TAG + 1, probe.digest, read)
        for offset in range(0, ac.SIZE, 4):
            report = original.copy()
            report[offset] ^= 1
            probe.cpu.mem_write(ac.MAIL, bytes(report))
            with self.assertRaises(ValueError):
                probe.verify()
        for alternate in (original[:-1], bytes(ac.SIZE)):
            reports = iter((original, alternate))
            with self.assertRaisesRegex(ValueError, "unstable"):
                ac.verify(probe.image, TAG, probe.digest,
                          lambda addr, size, reports=reports: next(reports) if addr == ac.MAIL else read(addr, size))
        # An internally consistent digest is insufficient for admission.
        for index, value, error in ((0, 23, "cadence"), (1, 0, "non-idle"), (1, 0xFFFF001A, "non-idle")):
            report = original.copy()
            ac.WORD.pack_into(report, ac.HEADER.size + index * 4, value)
            digest = 2166136261
            for word in [TAG, *(value for value, in ac.WORD.iter_unpack(report[24:-4])),
                         ac.WORD.unpack_from(report, 16)[0]]:
                digest = ((digest ^ word) * 16777619) % (1 << 32)
            ac.WORD.pack_into(report, 12, digest)
            probe.cpu.mem_write(ac.MAIL, bytes(report))
            with self.assertRaisesRegex(ValueError, error):
                probe.verify()
        probe = Replay(self.images[0], fault="corrupt-record")
        self.assertEqual(probe.run(), ac.DONE)
        with self.assertRaisesRegex(ValueError, "integrity"):
            probe.verify()

    def test_interrupted(self):
        for image in self.images:
            for fault, reason in (("frozen", 5), ("counter-off", 5), ("late", 5), ("wrap-back", 5), ("slow-pair", 6),
                                  ("torn-a", 7), ("torn-b", 7), ("lost-clock", 3), ("stack", 2)):
                with self.subTest(fault=fault):
                    probe = Replay(image, fault=fault)
                    self.assertEqual(probe.run(), reason)
                    for address in (CTRL, DEBUG, COUNT):
                        self.assertEqual(probe.get(address), probe.initial[address])
                    with self.assertRaises(ValueError):
                        probe.verify()


if __name__ == "__main__":
    unittest.main()
