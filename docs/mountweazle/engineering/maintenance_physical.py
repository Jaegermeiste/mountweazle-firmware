# SPDX-License-Identifier: MIT
"""One supervised physical bank operation. No discovery, retries or automatic recovery."""
from dataclasses import asdict, dataclass
from hashlib import sha256
import json
from struct import Struct
from time import monotonic

import maintenance_transfer as t
import qualification_plan as qualification
from maintenance_authority import HALTED, PIN_POWER, SOFTWARE, StoppedSession
from maintenance_outcome import Outcome, Prediction
from maintenance_transfer import preserve, require
from store_plan import Step

DIGEST = "9a9d366c5267ce8d24b8dfc98424f9ec209b574b78510a23d659ae20ffabb3b0"
ENTRY = t.RAM + 0x1028
TRAP = t.RAM + 0xC78
PERMIT = t.RAM + 0x4BCC
PERMIT_BYTES = t.PAGE + 48
REPORT = t.RAM + 0x7220
TIMING = Struct("<5I")
TICKS_PER_US = 144 // 8
ERASE_LIMIT = 550000 * TICKS_PER_US
PROGRAM_LIMIT = 250 * TICKS_PER_US
VERIFY_SECONDS = 240
GUARDS = ((t.GUARD, 4096), (t.TOP, 32768), (t.RAM + t.RAM_BYTES - 4096, 4096))


@dataclass(frozen=True)
class Review:
    uid: bytes
    history: int
    operation: Step
    address: int
    image_digest: str
    before_digest: str
    after_digest: str


def binding(operation):
    require(operation is None or type(operation) is str, "invalid operation")
    if operation in qualification.COMMANDS:
        return qualification.IMAGES["observe" if operation == "observe" else "batch"]
    return DIGEST, ENTRY, TRAP, PERMIT


def validate(image, operation=None):
    digest, expected_entry, trap, permit = binding(operation)
    require(type(image) is bytes and len(image) == t.IMAGE_BYTES, "physical template length")
    stack, entry, *traps = t.VECTORS.unpack_from(image)
    require(stack == t.TOP and entry == expected_entry | 1 and all(pc == trap | 1 for pc in traps),
            "physical vectors")
    offset = permit - t.IMAGE
    require(image[offset:offset + PERMIT_BYTES] == bytes(PERMIT_BYTES), "nonempty permit")
    require(sha256(image).hexdigest() == digest, "unreviewed physical template")


def encode(record):
    return json.dumps(asdict(record), default=bytes.hex, sort_keys=True).encode()


def predict(baseline, prior, step):
    if step.operation in qualification.COMMANDS:
        return qualification.predict(baseline, prior, step)
    return Prediction.derive(baseline, prior, step)


def prepare(baseline, image, prior, step):
    require(type(prior) is tuple and type(step) is Step, "invalid physical plan")
    validate(image, step.operation)
    prediction = predict(baseline, prior, step)
    size = t.GUARD - t.STORE
    if step.operation in qualification.COMMANDS:
        request, offer, result = qualification.envelope(baseline.uid, step, prediction)
    else:
        request, offer, result = step.envelope(baseline.uid, prediction.before[-size:])
    require(result == prediction.after[-size:] and len(offer) <= PERMIT_BYTES
            and len(request) <= t.PAGE + 20, "invalid envelope")
    offset = binding(step.operation)[3] - t.IMAGE
    sealed = image[:offset] + offer.ljust(PERMIT_BYTES, bytes(1)) + image[offset + PERMIT_BYTES:]
    # Leave the scratch store alone. Only the CPU may populate it from flash.
    plan = ((t.TASK, bytes(4)), (t.IMAGE, sealed),
            (t.TASK + 4, request[4:].ljust(t.STORE - t.TASK - 4, bytes(1))),
            (t.TASK, request[:4]))
    return plan, prediction


def verification_fits(elapsed):
    # Four complete bank reads (two evidence copies and both sides of
    # stock resume), the scratch store and the guards. Project the entire
    # connection + stock check as one bank read, leaving ten seconds for
    # reset catch, file checks and disconnect. Never extend either deadline.
    extra = t.GUARD - t.STORE + sum(length for _, length in GUARDS)
    return 0 <= elapsed and elapsed * (4 + extra / t.FLASH_BYTES) + 10 <= VERIFY_SECONDS


def check_history(step, flags):
    # The supervised write sequence stays powered. Its last verification
    # requires the operator's cold cycle as well as loss of the software bit.
    if step == qualification.PLAN[-1]:
        require(flags == PIN_POWER, "cold observation required")
    elif step in qualification.PLAN[1:-1]:
        require(flags == PIN_POWER | SOFTWARE, "lost warm sequence")


def verify_report(raw, prediction, step):
    if step.operation == "observe":
        require(raw == t.WORD.pack(step.generation) + step.candidate + t.WORD.pack(step.number),
                "observed startup differs from approved history")
        return
    address, erase, programs, longest, completed = TIMING.unpack(raw)
    page = prediction.after[prediction.start:prediction.start + t.PAGE]
    expected = sum(page[pos:pos + 2] != b"\xff\xff" for pos in range(0, t.PAGE, 2))
    require(address == t.FLASH + prediction.start and completed == step.number and programs == expected
            and 0 < erase < ERASE_LIMIT and 0 < longest < PROGRAM_LIMIT, "bank timing or completion")


class PhysicalSession(StoppedSession):
    entry = ENTRY
    initial_poll_delay = 0.100

    def _capture(self, baseline, history):
        self._caught()
        self._identity(baseline)
        require(self._read(t.RESET_HISTORY) == history, "unexpected capture history")
        data = self._read_bytes(t.FLASH, t.FLASH_BYTES)
        self._identity(baseline)
        self._caught()
        require(self._read(t.RESET_HISTORY) == history, "unstable capture history")
        return data

    def run(self, baseline, image, prior, step, approve, folder):
        plan, prediction = prepare(baseline, image, prior, step)
        require(callable(approve) and self.stage == "new", "missing reviewer or consumed session")
        self.entry = binding(step.operation)[1]
        folder.mkdir(mode=0o700)
        started = monotonic()
        self._preflight(baseline, prediction.before, False, False)
        elapsed = monotonic() - started
        require(self.initial_status & (t.STATE & ~t.RESET) == 0, "not running at initial contact")
        preserve(folder, "initial.bin", t.WORD.pack(self.initial_status))
        history = self._read(t.RESET_HISTORY)
        preserve(folder, "running.bin", t.WORD.pack(history))
        try:
            flags = (history | t.PIN_RESET) & t.CAUSES
            require(flags in (PIN_POWER, PIN_POWER | SOFTWARE), "unsafe prior reset history")
            require(verification_fits(elapsed), "probe too slow for verification reserve")
            check_history(step, flags)
        except t.RecoveryError:
            # The verified stock target is still running. Release debug
            # power only on this local refusal, never after a wire fault.
            self._finish()
            self.stage = "stopped before reset"
            raise

        def checkpoint(name):
            # Save each sample before refusing a changed history. Never
            # issue a bus read while the reset line is asserted.
            sample = self._read(t.RESET_HISTORY)
            preserve(folder, name + ".bin", t.WORD.pack(sample))
            require(sample == history, "changed reset history at " + name)

        self._halt()
        self.stage = "physical reset"
        checkpoint("pre-reset")
        self._pulse(baseline, history=history, evidence=folder, checkpoint=checkpoint)
        observation = self.observations[-1]
        history = observation.after
        require(observation.consistent() and history & t.CAUSES in (PIN_POWER, PIN_POWER | SOFTWARE),
                "unsafe reset history")
        check_history(step, history & t.CAUSES)
        first = self._capture(baseline, history)
        preserve(folder, "before-A.bin", first)
        require(first == prediction.before and self._read(0x40021004) == 0, "unexpected prior or clock")
        proposal = Review(baseline.uid, history, step, t.FLASH + prediction.start, binding(step.operation)[0],
                          sha256(first).hexdigest(), sha256(prediction.after).hexdigest())
        record = encode(proposal)
        preserve(folder, "proposal.json", record)
        self.stage = "halted physical review"
        require(approve(proposal) is proposal, "physical approval refused")
        self.stage = "approved once"
        require(encode(proposal) == record
                and prepare(baseline, image, prior, step) == (plan, prediction), "changed approval")
        second = self._capture(baseline, history)
        preserve(folder, "before-B.bin", second)
        require(second == first, "prior changed during review")
        saved = [(start, self._read_bytes(start, length)) for start, length in GUARDS]
        require(self._copy(plan, baseline), "placement mismatch")
        require(self._capture(baseline, history) == first and self._read(0x40021004) == 0,
                "changed before release")
        require(self._deadline - monotonic() >= VERIFY_SECONDS, "insufficient verification time")
        self._entry(step.number, history)
        # A durable intent means execution is possible, even without a reply.
        preserve(folder, "release-intent.json", record)
        self._identity(baseline)
        require(self._read(t.RESET_HISTORY) == history, "late reset change")
        self._halted()
        require(self._deadline - monotonic() >= VERIFY_SECONDS, "release deadline")
        self.stage = "physical grant spent"
        try:
            self._debug(t.DHCSR, t.DEBUG_KEY | t.ENABLE)
            self._completion(history)
        finally:
            # Never attempt more wire transfers to fill a missing observation.
            terminal = dict(status=getattr(self, "completion_status", None),
                            history=getattr(self, "completion_history", None))
            preserve(folder, "stop.json", json.dumps(terminal).encode())

        self.stage = "verify physical commit"
        cause = self._read(t.RESET_HISTORY)
        require(cause == self.completion_history and cause & t.CAUSES == (history & t.CAUSES) | SOFTWARE,
                "unexpected reset")
        report = self._read_bytes(REPORT, TIMING.size)
        preserve(folder, "completion.bin", t.WORD.pack(cause) + report)
        after = self._capture(baseline, cause)
        preserve(folder, "after-A.bin", after)
        repeat = self._capture(baseline, cause)
        preserve(folder, "after-B.bin", repeat)
        expected = Outcome.UNCHANGED if step.operation == "observe" else Outcome.COMMITTED
        require(prediction.classify(after, repeat) is expected, "unexpected physical image")
        verify_report(report, prediction, step)
        size = t.GUARD - t.STORE
        require(self._read(t.TASK) == 0 and self._read_bytes(t.STORE, size) == after[-size:],
                "unspent grant or changed scratch")
        require(all(self._read_bytes(start, len(data)) == data for start, data in saved), "changed guard")
        require(verify_evidence(folder, baseline, prior, step, require_samples=True) == proposal,
                "evidence mismatch")
        self._resume_stock(baseline, prediction.after)
        self._finish()
        return proposal


def verify_evidence(folder, baseline, prior, step, *, require_samples=False):
    """Check preserved pairs against independent inputs, without a probe.

    A valid record establishes the observed transition, not stock resumption.
    """

    def load(name, limit):
        with (folder / name).open("rb") as stream:
            data = stream.read(limit + 1)
        require(len(data) <= limit, "oversized evidence")
        return data

    prediction = predict(baseline, prior, step)
    initial = load("initial.bin", t.WORD.size)
    require(len(initial) == t.WORD.size and t.WORD.unpack(initial)[0] & (t.STATE & ~t.RESET) == 0,
            "invalid initial observation")
    reset = t.ResetObservation(**json.loads(load("reset.json", 512)))
    require(load("pre-reset.bin", t.WORD.size) == t.WORD.pack(reset.before)
            and reset.stage == "physical reset" and reset.consistent()
            and reset.after & t.CAUSES in (PIN_POWER, PIN_POWER | SOFTWARE),
            "invalid reset observation")
    # Only offline review may accept the earlier high-first evidence.
    legacy = (folder / "pin-released.bin").exists()
    require(not legacy or (not require_samples and step != qualification.PLAN[-1]
                           and not (folder / "pre-assert.bin").exists()), "unexpected high-first evidence")
    samples = ("running.bin", "catch-armed.bin", "pin-released.bin" if legacy else "pre-assert.bin")
    if require_samples or step == qualification.PLAN[-1] or any((folder / name).exists() for name in samples):
        for name in samples:
            require(load(name, t.WORD.size) == t.WORD.pack(reset.before), "changed pre-pulse evidence")
    check_history(step, (reset.before | t.PIN_RESET) & t.CAUSES)
    check_history(step, reset.after & t.CAUSES)
    receipt = Review(baseline.uid, reset.after, step, t.FLASH + prediction.start, binding(step.operation)[0],
                     sha256(prediction.before).hexdigest(), sha256(prediction.after).hexdigest())
    require(load("proposal.json", 8192) == encode(receipt), "wrong proposal")
    require(load("release-intent.json", 8192) == encode(receipt), "wrong release intent")
    stop = json.loads(load("stop.json", 512))
    raw = load("completion.bin", t.WORD.size + TIMING.size)
    require(len(raw) == t.WORD.size + TIMING.size and type(stop.get("status")) is int
            and stop["status"] & t.STATE == t.RESET | HALTED
            and t.WORD.unpack_from(raw)[0] == stop.get("history")
            and stop["history"] & t.CAUSES == (reset.after & t.CAUSES) | SOFTWARE,
            "missing completion evidence")
    verify_report(raw[t.WORD.size:], prediction, step)
    files = [folder / f"{side}-{copy}.bin" for side in ("before", "after") for copy in "AB"]
    require(len({(item.stat().st_dev, item.stat().st_ino) for item in files}) == len(files),
            "aliased evidence")
    for path, expected in zip(files, (prediction.before, prediction.before, prediction.after, prediction.after)):
        require(load(path.name, t.FLASH_BYTES) == expected, "saved read differs from history")
    return receipt
