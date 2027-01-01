# SPDX-License-Identifier: MIT
"""Supervised bank rehearsal. Only the packet model can run this fixture."""
from contextlib import contextmanager
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch

import emulate_sram_loader as sram
from emulate_maintenance import PROVISION, RECOVER_FIRST, STORE, WORD
import maintenance_authority as authority
import maintenance_transfer as transfer
from maintenance_outcome import Outcome, Prediction
from test_maintenance_authority import ShadowProbe
import test_maintenance_transfer as packets


# The M2 settings parser changes linked bytes and permit locations. Pin
# these fixtures independently of the reviewed M1 hardware allowlists.
REPLAY_IMAGES = {
    "caught": ("90a9e33babefab62ae5fdf8bb82e3d0e7e1514570f817ebefa3b17b9b31f1437",
               0x20000ec0, 0x20000b30, 0x20004868),
    "physical": ("af81bdbe564189a6436915372d930e9a05b45960168b19f70a87d5b2a99aea6d",
                 0x20001028, 0x20000c78, 0x200049d0),
    "observe": ("027863d34e716ac98bc18bbbbc630aaeed0a3cefd409fd09e44eda453578779b",
                0x20000e9c, 0x20000aec, 0x20003638),
    "batch": ("c1db6ac8ea51227bf7bfc332b8cae5c8d40e6c75a0d7aff4b48555e2ce921f5f",
              0x20000ff8, 0x20000c48, 0x20003b24),
}


@contextmanager
def replay_binding(stem, loader, image):
    """Use pinned M2 inputs only inside the single-threaded packet model."""
    import maintenance_physical as physical
    import qualification_plan as plan

    expected = REPLAY_IMAGES[stem]
    loader.validate(image)
    transfer.require((loader.digest.hex(), loader.reset, loader.trap, loader.permit) == expected,
                     "unexpected M2 replay image")
    digest, _, _, permit = expected
    if stem == "caught":
        validator = authority.validate
        binding = patch.multiple(authority, DIGEST=digest, PERMIT=permit)
    elif stem == "physical":
        validator = physical.validate
        binding = patch.multiple(physical, DIGEST=digest, PERMIT=permit)
    else:
        operation = "observe" if stem == "observe" else "critical-batch"

        def validator(raw):
            physical.validate(raw, operation)

        binding = patch.dict(plan.IMAGES, {stem: expected})

    def require_hardware_refusal():
        try:
            validator(image)
        except transfer.RecoveryError:
            return
        raise AssertionError("M2 fixture accepted outside replay")

    require_hardware_refusal()
    with binding:
        validator(image)
        yield
    require_hardware_refusal()


class Snapshot:
    """Admit exactly one ordered copy from the model before page ownership."""

    def __init__(self, before):
        self.before = before
        self.remaining = len(before)

    def accept(self, address, width, value):
        offset = len(self.before) - self.remaining
        assert address == sram.SHADOW + offset and width == WORD.size
        assert self.before[offset:offset + width] == WORD.pack(value)
        self.remaining -= width


def reject_export(image):
    """Neither hardware transfer path may admit the emulator bank link."""
    for check in (authority.validate, transfer.placement):
        try:
            check(image)
        except transfer.RecoveryError:
            continue
        raise AssertionError("hardware loader accepted model image")


def reject_selectors(trial, blank, saved):
    for prior, command, generation, page, sibling in (
            (blank, PROVISION, 1, 0, 1), (saved, 3, 1, 8, 9), (saved, 2, 2, 1, 0),
            (saved, 4, 1, 12, 13), (saved[:2] + blank[2:], RECOVER_FIRST, 1, 1, 0)):
        other = STORE + sibling * sram.PAGE
        for selector in (sram.FLASH, transfer.STOCK, STORE - sram.PAGE, STORE + 2 * sram.PAGE,
                         STORE + 53 * sram.PAGE, sram.FLASH_END, 0xffffffff,
                         STORE + page * sram.PAGE + 2, other):
            trial(prior, command, generation, "selector", selector=selector)
        trial(prior, command, generation, "selector", selector=other, coherent=True)


def exercise_bank(loader, image, uid, history, prior, step, execute, cpu, cuts, *, physical=False):
    """Bind the linked vectors, grant and packet bytes to this Unicorn instance."""
    baseline = transfer.Baseline(uid, packets.STOCK)
    import qualification_plan as fixtures
    if step.operation in fixtures.COMMANDS:
        prediction = fixtures.predict(baseline, prior, step)
        request, offer, result = fixtures.envelope(uid, step, prediction)
    else:
        prediction = Prediction.derive(baseline, prior, step)
        request, offer, result = step.envelope(uid, prediction.before[-sram.STORE_BYTES:])
    assert result == prediction.after[-sram.STORE_BYTES:]
    loader.validate(image)
    offset = loader.permit - sram.BASE
    sealed = image[:offset] + offer.ljust(sram.PERMIT_BYTES, bytes(1)) + image[offset + sram.PERMIT_BYTES:]
    assert len(sealed) == transfer.IMAGE_BYTES
    plan = ((sram.TASK, bytes(4)), (sram.BASE, sealed),
            (sram.TASK + 4, request[4:].ljust(sram.SHADOW - sram.TASK - 4, bytes(1))),
            (sram.TASK, request[:4]))

    class Model(ShadowProbe):
        def _execute(self):
            self.starts += 1
            assert self.starts == self.pulses == 1
            assert self.flash == cpu.mem_read(sram.FLASH, transfer.FLASH_BYTES)
            execute(self.ram, self.core)
            self.flash[:] = cpu.mem_read(sram.FLASH, transfer.FLASH_BYTES)
            self.regs[transfer.RESET_HISTORY] |= authority.SOFTWARE
            self._completed()

    probe = Model()
    probe.flash[:] = cpu.mem_read(sram.FLASH, transfer.FLASH_BYTES)
    probe.regs[transfer.RESET_HISTORY] = history & ~transfer.PIN_RESET
    with patch.object(transfer, "sleep"), patch.object(packets, "UID", uid):
        if physical:
            from maintenance_physical import PhysicalSession
            with TemporaryDirectory() as folder:
                destination = Path(folder) / "reads"
                session = PhysicalSession(probe.exchange)
                receipt = session.run(baseline, image, prior, step, lambda approval: approval, destination)
                assert receipt.history == history and receipt.address == transfer.FLASH + prediction.start
                assert session.stage == "stock verified" and probe.resumes == 1
                for side, expected in (("before", prediction.before), ("after", prediction.after)):
                    for copy in ("A", "B"):
                        assert (destination / f"{side}-{copy}.bin").read_bytes() == expected
        else:
            exercise_model(probe, baseline, prediction, history, plan, loader, step, result)

        # Each cut is a frozen copy of the bank, independent of later execution.
        if step.operation == "observe":
            assert not cuts and prediction.before == prediction.after
            return
        assert len(cuts) == 3
        erased = prediction.before[prediction.start:prediction.start + sram.PAGE] == b"\xff" * sram.PAGE
        for index, pair in enumerate(cuts):
            expected = Outcome.UNCHANGED if index == 0 and erased else Outcome.PARTIAL
            assert prediction.classify(*pair) is expected

        recovered = packets.Probe()
        recovered.flash[:] = probe.flash
        transfer.Session(recovered.exchange).recover_committed(baseline, prior + (step,))
        assert (recovered.pulses, recovered.resumes, recovered.written) == (1, 1, 0)


def verify_interruption(uid, history, step, pair, prior=()):
    """Preserve the first observation. Never resume or reset a partial image."""
    baseline = transfer.Baseline(uid, packets.STOCK)
    prediction = Prediction.derive(baseline, prior, step)
    assert prediction.classify(*pair) is Outcome.PARTIAL
    with patch.object(transfer, "sleep"), patch.object(packets, "UID", uid):
        probe = packets.Probe()
        probe.flash[:] = pair[0]
        probe.regs[transfer.RESET_HISTORY] = history
        probe.regs[transfer.DHCSR] |= transfer.RESET | authority.HALTED
        reader = transfer.Session(probe.exchange)
        reader._connect(True, False)
        first = reader._read(transfer.DHCSR)
        cause = reader._read(transfer.RESET_HISTORY)
        assert first & transfer.STATE == transfer.RESET | authority.HALTED and cause == history
        reads = []
        for _ in range(2):
            reader._identity(baseline)
            assert reader._read(transfer.DHCSR) & transfer.STATE == authority.HALTED
            reads.append(reader._read_bytes(transfer.FLASH, transfer.FLASH_BYTES))
            reader._identity(baseline)
            assert reader._read(transfer.RESET_HISTORY) == cause
            assert reader._read(transfer.DHCSR) & transfer.STATE == authority.HALTED
        assert prediction.classify(*reads) is Outcome.PARTIAL
        assert not (probe.pulses or probe.resumes or probe.written)

        for committed in (False, True):
            fresh = packets.Probe()
            fresh.flash[:] = reads[0]
            recovery = transfer.Session(fresh.exchange)
            try:
                if committed:
                    recovery.recover_committed(baseline, prior + (step,))
                else:
                    recovery.recover(baseline)
            except transfer.RecoveryError as error:
                assert "recovery baseline" in str(error)
            else:
                raise AssertionError("accepted interrupted install")
            assert not (fresh.pulses or fresh.resumes or fresh.written)


def exercise_model(probe, baseline, prediction, history, plan, loader, step, result):
    session = authority.ShadowSession(probe.exchange)

    def capture():
        session._caught()
        session._identity(baseline)
        assert session._read(transfer.RESET_HISTORY) == history
        data = session._read_bytes(sram.FLASH, transfer.FLASH_BYTES)
        session._identity(baseline)
        assert session._read(transfer.RESET_HISTORY) == history
        session._caught()
        return data

    session._begin(baseline, prediction.before, False, False)
    session._pulse(baseline)
    assert session.observations[-1].consistent()
    assert capture() == prediction.before
    guards = [(start, session._read_bytes(start, end - start))
              for start, end in ((sram.GUARD, sram.BOTTOM), (sram.TOP, sram.BUFFERS),
                                 (sram.END - sram.MAP_PAGE, sram.END))]
    assert session._copy(plan, baseline)
    assert capture() == prediction.before
    # The real launcher retains its pinned shadow PC. Use the verified
    # model vector only on this local fake probe.
    for selector, value in ((20, 1), (17, sram.TOP), (0, step.number),
                            (1, step.number ^ authority.MASK), (2, history),
                            (3, 7), (15, loader.reset)):
        session._address(transfer.DCRDR)
        session._reg(transfer.DRW, value)
        session._selector(0x10000 | selector)
        session._selector(selector)
        assert session._read(transfer.DCRDR) == value

    session._debug(transfer.DHCSR, transfer.DEBUG_KEY | transfer.ENABLE)
    session._completion(history)
    history |= authority.SOFTWARE
    assert prediction.classify(capture(), capture()) is Outcome.COMMITTED
    assert session._read(sram.TASK) == 0
    assert session._read_bytes(sram.SHADOW, len(result)) == result
    assert all(session._read_bytes(start, len(data)) == data for start, data in guards)
    session._resume_stock(baseline, prediction.after)
    session._finish()
    assert probe.resumes == 1
