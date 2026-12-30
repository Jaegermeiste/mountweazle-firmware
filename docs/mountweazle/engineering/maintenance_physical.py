# SPDX-License-Identifier: MIT
"""One supervised physical bank operation. No discovery, retries or automatic recovery."""
from dataclasses import asdict, dataclass
from hashlib import sha256
import json
from struct import Struct
from time import monotonic

import maintenance_transfer as t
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


def validate(image):
    require(type(image) is bytes and len(image) == t.IMAGE_BYTES, "physical template length")
    stack, entry, *traps = t.VECTORS.unpack_from(image)
    require(stack == t.TOP and entry == ENTRY | 1 and all(pc == TRAP | 1 for pc in traps),
            "physical vectors")
    offset = PERMIT - t.IMAGE
    require(image[offset:offset + PERMIT_BYTES] == bytes(PERMIT_BYTES), "nonempty permit")
    require(sha256(image).hexdigest() == DIGEST, "unreviewed physical template")


def encode(record):
    return json.dumps(asdict(record), default=bytes.hex, sort_keys=True).encode()


def prepare(baseline, image, prior, step):
    validate(image)
    require(type(prior) is tuple and type(step) is Step, "invalid physical plan")
    prediction = Prediction.derive(baseline, prior, step)
    size = t.GUARD - t.STORE
    request, offer, result = step.envelope(baseline.uid, prediction.before[-size:])
    require(result == prediction.after[-size:] and len(offer) <= PERMIT_BYTES
            and len(request) <= t.PAGE + 20, "invalid envelope")
    offset = PERMIT - t.IMAGE
    sealed = image[:offset] + offer.ljust(PERMIT_BYTES, bytes(1)) + image[offset + PERMIT_BYTES:]
    # Leave the scratch store alone. Only the CPU may populate it from flash.
    plan = ((t.TASK, bytes(4)), (t.IMAGE, sealed),
            (t.TASK + 4, request[4:].ljust(t.STORE - t.TASK - 4, bytes(1))),
            (t.TASK, request[:4]))
    return plan, prediction


def verify_report(raw, prediction, step):
    address, erase, programs, longest, completed = TIMING.unpack(raw)
    page = prediction.after[prediction.start:prediction.start + t.PAGE]
    expected = sum(page[pos:pos + 2] != b"\xff\xff" for pos in range(0, t.PAGE, 2))
    require(address == t.FLASH + prediction.start and completed == step.number and programs == expected
            and 0 < erase < ERASE_LIMIT and 0 < longest < PROGRAM_LIMIT, "bank timing or completion")


class PhysicalSession(StoppedSession):
    entry = ENTRY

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
        folder.mkdir(mode=0o700)
        self._begin(baseline, prediction.before, False, False)
        require(self.initial_status & (t.STATE & ~t.RESET) == 0, "not running at initial contact")
        preserve(folder, "initial.bin", t.WORD.pack(self.initial_status))
        self.stage = "physical reset"
        history = self._read(t.RESET_HISTORY)
        preserve(folder, "pre-reset.bin", t.WORD.pack(history))
        require((history | t.PIN_RESET) & t.CAUSES in (PIN_POWER, PIN_POWER | SOFTWARE),
                "unsafe prior reset history")
        self._pulse(baseline, history=history, evidence=folder)
        observation = self.observations[-1]
        history = observation.after
        require(observation.consistent() and history & t.CAUSES in (PIN_POWER, PIN_POWER | SOFTWARE),
                "unsafe reset history")
        first = self._capture(baseline, history)
        preserve(folder, "before-A.bin", first)
        require(first == prediction.before and self._read(0x40021004) == 0, "unexpected prior or clock")
        proposal = Review(baseline.uid, history, step, t.FLASH + prediction.start, DIGEST,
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
        require(prediction.classify(after, repeat) is Outcome.COMMITTED, "unexpected physical image")
        verify_report(report, prediction, step)
        size = t.GUARD - t.STORE
        require(self._read(t.TASK) == 0 and self._read_bytes(t.STORE, size) == after[-size:],
                "unspent grant or changed scratch")
        require(all(self._read_bytes(start, len(data)) == data for start, data in saved), "changed guard")
        require(verify_evidence(folder, baseline, prior, step) == proposal, "evidence mismatch")
        self._resume_stock(baseline, prediction.after)
        self._finish()
        return proposal


def verify_evidence(folder, baseline, prior, step):
    """Check preserved pairs against independent inputs, without a probe.

    A valid record establishes the observed transition, not stock resumption.
    """

    def load(name, limit):
        with (folder / name).open("rb") as stream:
            data = stream.read(limit + 1)
        require(len(data) <= limit, "oversized evidence")
        return data

    prediction = Prediction.derive(baseline, prior, step)
    initial = load("initial.bin", t.WORD.size)
    require(len(initial) == t.WORD.size and t.WORD.unpack(initial)[0] & (t.STATE & ~t.RESET) == 0,
            "invalid initial observation")
    reset = t.ResetObservation(**json.loads(load("reset.json", 512)))
    require(load("pre-reset.bin", t.WORD.size) == t.WORD.pack(reset.before)
            and reset.stage == "physical reset" and reset.consistent()
            and reset.after & t.CAUSES in (PIN_POWER, PIN_POWER | SOFTWARE),
            "invalid reset observation")
    receipt = Review(baseline.uid, reset.after, step, t.FLASH + prediction.start, DIGEST,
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
