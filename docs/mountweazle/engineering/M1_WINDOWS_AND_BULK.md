# Windows identity checks and M1 USB packet handling

2026-12-15 · Development branch `mountweazle-dev`. M1 remains open.
Issues #11, #24–26, #29. MW-USB-01/02/03/05, MW-SCSI-01, MW-DIAG-02,
MW-ENG-03/06, MW-SEC-01. ADR-003/004/011/018. EXP-04/05/06/17.

## Published Windows checks

The [first hosted run](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/49613189145)
on `30c514a` reproduced the local rejection-test failure. PowerShell's dynamic
scope substituted the requested USB parent for the fixture parent. Two mock
lookups could also recurse, and any exception counted as rejection.
[966aa8f](https://github.com/Jaegermeiste/mountweazle-firmware/commit/966aa8f21335646a129a73c0acb853f69f2366be)
separates fixture names, handles null records and checks each failure reason.

The [corrected Windows Server 2025 job](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/49613605409)
passed three fabricated identity cases and five invalid paths. The separate
read-only VHD checks identified FAT, no letter with the default flag and E:
with automatic assignment. All four runs at this commit passed. Neither
fixture establishes Windows 11 USB driver binding or real floppy behavior.

## WSL reproduction

From the checkout root run

```sh
bash mountweazle/probes/wsl/test_windows_identity.sh
```

The [launcher](../../../mountweazle/probes/wsl/test_windows_identity.sh) accepts
no arguments. It verifies the reviewed file digest in WSL and again in a new
Windows temporary folder. Windows PowerShell invokes only `-SelfTest`, then
removes the copy and directory. A changed script requires review before
updating the digest. ShellCheck passed. Unexpected arguments and an altered
fixture were rejected before PowerShell startup.

On this machine Windows PowerShell 5.1 used CurrentUser RemoteSigned.
PowerShell 7 also denied the direct WSL network path. The same reviewed
script passed from local temporary storage in both engines under existing
policy. No execution policy, zone metadata or application control setting
was changed. [Microsoft documents UNC path handling](https://learn.microsoft.com/en-us/powershell/module/microsoft.powershell.core/about/about_execution_policies#remotesigned).
If local policy requires signing, use a trusted signed build or the hosted
test. This launcher cannot run a live device query.

## Local follow-up on 966aa8f

The [no_std adapter](../../../mountweazle/crates/core/src/bulk_io.rs) owns one
64-byte software packet for serialized BOT, separate from physical PMA banks.
It keeps address-specific tickets and retains data until confirmed ACK.
CSWs come from the transport. A class reset waits for both bulk pipes and
command storage to drain before proceeding to ordered clear-HALT. Bus reset
supersedes class reset and requires fresh configuration. The platform must
stop submissions, cancel the command, drain hardware and arrange CDC reset
separately on bus reset. The adapter has no physical endpoint access.

The [reset tests](../../../mountweazle/crates/core/tests/bulk_io.rs) exercise
all eight drain combinations, stale acknowledgements, invalid packet sizes
and resets before each packet and the CSW of a sector read. All 16 existing
RAM endpoint tests now exercise this shared implementation.

### Owner-approved native serial

The native controller has a separate domain from the three logical roles
and backup origin. Serialize ASCII `MountWeazle/native-usb-serial/v1`, one
zero byte and three little-endian UID words in address order. Render the
first 96 SHA-256 bits as 24 uppercase hexadecimal characters. Reject all-zero
and all-ones UIDs. The serial is stable and linkable. It changes with the
board and grants no authentication. Preserve the stock application and
loader identities. The [PID application](https://github.com/pidcodes/pidcodes.github.com/pull/1457)
remains open. No native VID/PID or live device descriptor was assigned.

Independent hashlib vectors for synthetic UID bytes 00–0b and 0c–17 matched.
The [EP0 probe](../../../mountweazle/probes/journal-sram/ep0.rs) uses a
preloaded ASCII cache, language 0409 and experimental string index 3.
The 50-byte UTF-16LE descriptor was checked for request lengths 1–255,
reset, replacement SETUP, invalid cache and unsupported language. A mixed
C/Rust register test checked PMA boundaries while simulating flash busy.
The target still needs startup wiring to capture a valid UID outside flash
operations and populate the cache before attach. No UID was read.
Verified USB 2.0 §9.1 and §9.6.7 and BOT 1.0 §§3, 5.3 and 6 via the
[pinned library](../REFERENCES.md). See [Microsoft string descriptor guidance](https://learn.microsoft.com/en-us/windows-hardware/drivers/usbcon/usb-string-descriptors).

### Verification and budgets

Repeat the [core and ARM commands](M1_OFFLINE_RECOVERY.md#reproduction-and-measurements).
Rust 1.100.1 and ARM GCC 14.2.1. Both host profiles passed 80 tests each.
Formatting, strict Clippy, both ARM library profiles, three EP0 tests, mixed
register checks, retained links and negative flash dependency controls passed.

| Optimized retained services, bytes | Production | Debug |
|---|---:|---:|
| Flash used / 49,152 | 43,248 | 44,856 |
| Remaining flash | 5,904 | 4,296 |
| Lower static SRAM / 32,768 | 19,168 | 19,296 |
| Remaining lower static allowance | 13,600 | 13,472 |
| Ordinary release rejected at | 62,160 | 63,768 |

Against [the preceding link](M1_ASYNC_OWNERSHIP.md) both optimized variants
grew 1,464 bytes in flash and 152 bytes in lower static SRAM. The packet
adapter alone added 1,044 bytes flash and saved 48 bytes lower SRAM.
The execution window grew from 1,904 to 2,076 bytes. The 128 KiB stream
ring and 8 KiB upper storage within 64 KiB remain unchanged. No additional
PMA bank, IRQ or DMA channel was assigned. These are sizing links, with no
claim of complete runtime fit, stack margin, latency or on-board operation.

Next gates are authorized native identity, FD-05PU comparison or existing
capture, physical recovery readiness and separately authorized board tests.
Keep physical media out of M1 synthetic qualification.
