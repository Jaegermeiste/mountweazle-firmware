# SPDX-License-Identifier: MIT
"""Explicit, exclusive Windows binding for the private maintenance rehearsal.

No discovery, import-time I/O, command line or automatic fallback. The operator
must independently identify the exact HID path and board before each call.
"""
import ctypes as c
import os
import re
from contextlib import contextmanager
from time import monotonic

from maintenance_transfer import (
    IMAGE_BYTES,
    REPORT,
    Baseline,
    Session,
    committed_image,
    placement,
    require,
)

TREEDIX = re.compile(r"\\\\\?\\hid#vid_0d28&pid_0204&mi_03#[a-z0-9&_\-]+#"
                     r"\{4d1e55b2-f16f-11cf-88cb-001111000030\}", re.ASCII | re.IGNORECASE)
IO_PENDING = 997
TIMEOUT_MS = 2000
HANDLE = c.c_void_p
DWORD = c.c_uint32


class Overlapped(c.Structure):
    _fields_ = [("internal", HANDLE), ("high", HANDLE), ("offset", c.c_uint64), ("event", HANDLE)]


def _check(ok):
    if not ok:
        raise c.WinError(c.get_last_error())


def _remaining(deadline):
    if deadline is None:
        return TIMEOUT_MS
    seconds = deadline - monotonic()
    if seconds <= 0:
        raise TimeoutError("HID deadline expired")
    return min(TIMEOUT_MS, int(seconds * 1000))


def _io(kernel, handle, operation, buffer, deadline=None):
    event = HANDLE(kernel.CreateEventW(None, 1, 0, None))
    _check(event.value)
    request = Overlapped(event=event)
    count = DWORD()
    try:
        _remaining(deadline)
        if not operation(handle, buffer, REPORT, c.byref(count), c.byref(request)):
            _check(c.get_last_error() == IO_PENDING)
            try:
                ready = kernel.WaitForSingleObject(event, _remaining(deadline)) == 0
            except TimeoutError:
                ready = False
            if not ready:
                # Cancel only this operation. Keep the structure and its buffer
                # alive until the kernel has completed or canceled the request.
                kernel.CancelIoEx(handle, c.byref(request))
                kernel.GetOverlappedResult(handle, c.byref(request), c.byref(count), 1)
                raise TimeoutError("HID transfer stopped")
            _check(kernel.GetOverlappedResult(handle, c.byref(request), c.byref(count), 0))
        _remaining(deadline)
        require(count.value == REPORT, "short HID transfer")
    finally:
        kernel.CloseHandle(event)


@contextmanager
def _reports(path, deadline=lambda: None):
    require(isinstance(path, str) and TREEDIX.fullmatch(path), "wrong Treedix interface")
    require(os.name == "nt" and c.sizeof(HANDLE) == 8, "64-bit Windows required")
    kernel = c.WinDLL("kernel32", use_last_error=True)
    hid = c.WinDLL("hid", use_last_error=True)
    kernel.CreateFileW.restype = kernel.CreateEventW.restype = HANDLE
    handle = HANDLE(kernel.CreateFileW(c.c_wchar_p(path), DWORD(0xC0000000), 0, None, 3, 0x40000000, None))
    _check(handle.value != HANDLE(-1).value)
    try:
        preparsed = HANDLE()
        _check(hid.HidD_GetPreparsedData(handle, c.byref(preparsed)))
        caps = (c.c_ushort * 64)()
        try:
            require(hid.HidP_GetCaps(preparsed, c.byref(caps)) == 0x110000
                    and caps[2] == caps[3] == REPORT, "wrong HID report sizes")
        finally:
            hid.HidD_FreePreparsedData(preparsed)

        def exchange(report):
            require(len(report) == REPORT, "wrong output length")
            _io(kernel, handle, kernel.WriteFile, c.create_string_buffer(report, REPORT), deadline())
            response = c.create_string_buffer(REPORT)
            _io(kernel, handle, kernel.ReadFile, response, deadline())
            return response.raw

        yield exchange
    finally:
        kernel.CloseHandle(handle)


@contextmanager
def _session(path, *, shadow=False, physical=False):
    require(not (shadow and physical), "ambiguous session")
    with _reports(path) as exchange:
        if physical:
            from maintenance_physical import PhysicalSession
            yield PhysicalSession(exchange)
        elif shadow:
            from maintenance_authority import ShadowSession
            yield ShadowSession(exchange)
        else:
            yield Session(exchange)


def transfer(path, *, uid, recovery, first, second, template):
    """After authorization, place the exact template and return through stock reset."""
    with template.open("rb") as stream:
        image = stream.read(IMAGE_BYTES + 1)
    placement(image)
    baseline = Baseline.verified(uid, recovery, first, second)
    with _session(path) as session:
        session.transfer(baseline, image)
        return session.observations


def recover(path, *, uid, recovery, first, second, evidence, after_reset=False):
    """Separate approval and fresh session. No placement or previous command replay."""
    baseline = Baseline.verified(uid, recovery, first, second)
    require(evidence is not None and not evidence.exists(), "fresh recovery evidence required")
    with _session(path) as session:
        session.recover(baseline, after_reset=after_reset, evidence=evidence)
        return session.observations


def recover_committed(path, *, uid, recovery, first, second, steps, evidence, after_reset=False):
    """Verify prior decisions before opening the probe. Never accept a replacement baseline."""
    baseline = Baseline.verified(uid, recovery, first, second)
    committed_image(baseline, steps)
    require(evidence is not None and not evidence.exists(), "fresh recovery evidence required")
    with _session(path) as session:
        session.recover_committed(baseline, steps, after_reset=after_reset, evidence=evidence)
        return session.observations


def run_shadow(path, *, uid, recovery, first, second, template, prior, step, approve):
    """Separate operator approval is required both for the session and at the halt."""
    from maintenance_authority import prepare
    with template.open("rb") as stream:
        image = stream.read(IMAGE_BYTES + 1)
    baseline = Baseline.verified(uid, recovery, first, second)
    prepare(baseline, image, prior, step)
    require(callable(approve), "missing operator review")
    with _session(path, shadow=True) as session:
        return session.run_shadow(baseline, image, prior, step, approve)


def run_physical(path, *, uid, recovery, first, second, template, prior, step, previous, approve, evidence):
    """Explicit bank-1 session. The operator must separately approve this halt.

    Use the pristine pair for the initial operation, then supply the last
    accepted after pair. Evidence goes in a new private directory.
    """
    from check_stock_backups import read_dump
    from maintenance_physical import prepare

    require(callable(approve) and not evidence.exists(), "missing review or existing evidence")
    with template.open("rb") as stream:
        image = stream.read(IMAGE_BYTES + 1)
    baseline = Baseline.verified(uid, recovery, first, second)
    _, prediction = prepare(baseline, image, prior, step)
    require(type(previous) is tuple and len(previous) == 2
            and all(item.is_file() for item in previous) and not previous[0].samefile(previous[1]),
            "two distinct prior reads required")
    require(all(read_dump(item) == prediction.before for item in previous), "wrong previous evidence")
    with _session(path, physical=True) as session:
        return session.run(baseline, image, prior, step, approve, evidence)
