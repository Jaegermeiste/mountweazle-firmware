# M1 command coverage and remaining qualification

2026-12-22 · #24 / #29 · MW-SCSI-01 through MW-SCSI-04, MW-USB-02,
MW-SEC-01 · T-SCSI-01 and T-USB-02 · ADR-002, ADR-004.
Local work based on `6435b24`. No change to the requirements or ADRs.

## Reading the matrix

The [command matrix](command-compliance.csv) records the two synthetic
profiles. Every row has a successful host vector plus rejection checks.
A section number identifies a required UFI 1.0 command with a 12-byte
packet. A dash indicates a SCSI-only extension. The width column applies
to the transparent profile, including its USB floppy format descriptor
variant. The [vectors](../../../mountweazle/crates/core/tests/commands/floppy.rs)
read the CSV directly. They check unique opcodes, counts and declared
widths. They reject truncated packets and test reserved fields. Extend both
together. All rows still require live transport and host qualification.

* [UFI 1.0](https://www.usb.org/sites/default/files/usbmass-ufi10.pdf)
  §§3–5, table 1, command packets, parameter lists and sense. The
  [pinned manifest](reference-manifest.json) digests matched for UFI,
  BOT 1.0, T10 operation codes and additional sense codes.
* [BOT 1.0](https://www.usb.org/sites/default/files/usbmassbulk_10.pdf)
  §§5–6 governs framing, phases and status. The transport must preserve
  its own failure and reset handling.
* [SCSI access limits](../REFERENCES.md#scsi-and-host-evidence) apply.
  The T10 registries identify codes. The shared simulator uses the
  restricted USB floppy forms and existing host observations. In
  particular, 04h on transparent storage uses the Windows floppy
  descriptor experiment. General SBC FORMAT UNIT semantics, legacy
  positioning commands on current hosts, optional modes and fields
  need separate review. No SPC/SBC or UFI compliance claim.

## Backend and boundaries

[Attachment](../../../mountweazle/crates/core/src/split_usb.rs) creates
one [RAM command engine](../../../mountweazle/crates/core/src/floppy_commands.rs)
per floppy LUN. Its frozen subclass and format reporting policy come
from the validated candidate. Each instance owns its sense, motor and
position model, track state and exclusive mutable slot slice. Only
inserted synthetic 720 KB and 1.44 MB disks are modeled. The caller
chooses RAM write protection. No physical backend is reachable.

The original read-only split planner remains the control. The RAM engine
is a synchronous host harness for complete transfers. Never connect it
directly to an interrupt or allocate an entire disk transfer on target.
For integration, plan before side effects, bound packet and sector staging,
check generation and ownership through completion, drop incomplete OUT
on abort, and defer CSW until actual device completion. A two-profile
BOT test exercises a decoded LUN 1 write-and-verify and read with a
simulated media-engine reset between commands. It checks the status tag,
residue, data and ordering. Live USB reset and suspend remain separate.

* MW-SEC-01 and T-SEC-01 review covers the USB packet capacity,
  USB lifetime and media authority boundaries in the
  [lessons register](security-lessons.csv). Reject wrong LUN, direction,
  length, ranges and malformed descriptors before modifying the medium.
  A short write or insufficient slots leaves existing data untouched.
  Slots are never silently evicted. Format validates geometry before
  resetting a track or disk to F6h. Track format preserves the other side.
* Ordinary writes and WRITE AND VERIFY read the RAM slot back and compare.
  VERIFY recomputes CRC on stored sectors and regenerates untouched
  sectors. SEND DIAGNOSTIC checks occupied slots. Tests inject RAM
  corruption and comparison failure. Physical readback, read-channel CRC,
  multi-block partial progress accounting, deadlines and fault recovery
  require later hardware work. SYNCHRONIZE CACHE only accepts the
  whole-device form since this fixture has no outstanding writes.
* MODE SELECT accepts a zero-length list or one unchanged fixed page with
  a zero header. Unsupported options fail. ALLOW succeeds, PREVENT and
  eject fail on a mechanism without a lock or ejector. SEND DIAGNOSTIC
  supports the default self-test only. No CBI reset is implied.
* UFI §3.5 failure state preserves the per-LUN error across INQUIRY and
  blocks ordinary commands until sense retrieval, successful self-test
  or reset. Exercise suspend recovery, failed sense transfer, other-LUN
  traffic and media change in the adapter. The capability page still
  describes a single USB-FDU per UFI §4.5.6. Validate multi-LUN host
  behavior before changing that field or relying on it.

## Evidence

The stable check (debug/release tests, formatting, Clippy and Thumb
build), LLVM line and nightly branch gates, ASan and Valgrind passed.
Eight new tests passed. The command module covered 326/326 lines and
102/102 branch outcomes. Formatting covered every track side on both
profiles and both capacities (640 trials, checking the first and last
sector of each track side). The full crate covered 4623/4645 lines and
1209/1300 outcomes. Existing thresholds stayed unchanged.

Reproduce with the repository [quality procedures](QUALITY_RELEASE.md).
For the matrix alone run `cargo test --frozen --lib scsi::floppy` from
`mountweazle/crates/core`. Re-run the retained-service emulator separately.

Thumb release type sizes on thumbv7em-none-eabi with Rust 1.100.1, via
size_of arrays measured with arm-none-eabi-nm, were 184 B per RamFloppy
and 524 B per Sector. Two 48-slot drives would use 50,672 B before
transport, staging, stack or other services. This is an illustration,
not an approved allocation. The existing retained-service emulator passed
with 168 B minimum headroom in the 48 KiB debug comparison. It does not
link a live writable adapter.

An isolated local Unicorn smoke test linked a freestanding Thumb harness
with a release rlib and size-optimized entry point (29,219 B text for
the entire harness). It parsed UFI settings, created a two-slot 1.44 MB
fixture, formatted cylinder 0 side 0, wrote and verified LBA 1 with 512
bytes of 5Ah, verified the block again, then read and compared all bytes.
This was an independent local measurement, outside CI. Integrated size,
stack peaks and scheduling are unmeasured.

## Default selection and Windows evidence

The owner prefers UFI **after validation**. Keep SCSI as the default
until the split adapter passes resource, transport and Windows tests.
Compare 08/04/50 against 08/06/50 on clean and cached binding, with
no driver override. Retain the SCSI control if the inbox stack does
not bind. Check two drives, letterless diagnostics, capacity, format,
write protection, verified data, errors, reset, sleep and restart.
Before switching defaults, handle old INIs that omit the subclass yet
request Generic or Auto. Keep those configurations on SCSI unless
explicitly migrated. The [earlier results](M1_DIRECT_IDENTITY.md)
include an unresolved 1.2 MB Windows formatting failure.

UFI §5 reserves sense key 09h for vendor-specific conditions. Prefer
standard key/ASC/ASCQ when available. Keep any extension experimental.
In a separately approved disposable trial compare the same failure's
controller record, REQUEST SENSE bytes and Windows System log XML.
Capture provider, event ID, driver, OS build, device, timestamp and
raw fields if present. Compare standard and vendor-specific test cases
under both drivers. Record absent or translated detail. No guarantee
that Windows logs every condition or renders vendor text. Never force
a failed command during normal use for logging. Keep detailed diagnostics
on the controller and CDC.

The [shared sense catalog](M1_RETAINED_LOGGING.md#centralized-scsi-and-ufi-sense)
reserves 09/80/00 for local experiments. No command emits this condition.

## Maintenance review after fb0bbc4

2026-12-22 · #24, #26, #29 · Recommendations in priority order.
Keep the [active sense catalog](M1_RETAINED_LOGGING.md#active-sense-catalog-and-footprint)
and literal independent test vectors as the pattern for future reviews.

1. **Command names and widths.** In `floppy_commands.rs`, READ_LONG
   and WRITE_LONG are READ(12) and WRITE(12). Use the explicit width.
   Share opcode constants with `scsi.rs`, which mixes numeric patterns
   and local constants. Keep UFI packet padding and profile-specific
   eligibility separate. Run the command CSV, invalid-field and BOT
   direction tests before moving any dispatch logic.
2. **Geometry before adding writable formats.** The RAM backend accepts
   only 720 KB and 1.44 MB. Its 80 × 2 track map is valid for both.
   Derive track count and sectors per track from the validated layout
   before extending the allowlist, especially for 40-cylinder media.
   Keep a separate static maximum and test the last valid and first
   invalid cylinder, both heads, format and untouched neighbors.
3. **Diagnostic sector units.** Derive the sector size in
   `diagnostic_fat.rs` and `diagnostic_store.rs` from one definition.
   Name the eight-sector bank boundary and assert it against flash page
   geometry. Preserve fixed on-disk offsets and verify historical
   checkpoint imports and exact FAT/GPT image bytes.
4. **USB setup fields.** Share request direction and class/interface
   masks across `composite.rs`, `control.rs` and `native_usb.rs`.
   Separate request type 21h from CDC request code 21h even though they
   share a number. Preserve recipient validation and reset routing.
   Replay malformed setup packets and interrupted control transfers.

No change to the planners, geometry allowlist or USB routing in this
review. Preserve the existing event table in `events.rs`, which already
derives severity, label and subsystem from the same declaration.

## Shared command and storage definitions

2026-12-22 · #24, #26, #29 · MW-SCSI-01, MW-USB-02, MW-DIAG-02 through
MW-DIAG-04, MW-SEC-01 · T-SCSI-01, T-USB-02 · ADR-002, ADR-004.
Local comparison with 20325d0 on mountweazle-dev. ARM probe stock base
e6396e9ca5fa8b58b8bfbb76805443cc215c339c.

1. [Opcode definitions](../../../mountweazle/crates/core/src/opcode.rs)
   cover the 19 UFI and two additional transparent commands in the CSV.
   The full simulator checks meaningful width, then the profile's packet
   length and padding before slicing. Restricted planners retain their
   own allowlists. READ(12) and WRITE(12) now have explicit names.
2. Flexible disk mode pages and format tracking use the same layouts as
   the BPB. The static limit is 160 tracks. Only 720 KB and 1.44 MB can
   enter the RAM writer. Both profiles reject cylinder 80, preserve a
   written sector on the neighboring side and erase the first and last
   sector of the final side at cylinder 79. Other geometries stay excluded.
3. SCSI, FAT, GPT and diagnostic checkpoints share the sector byte count.
   The checkpoint pins the original eight-sector boundary across two
   pages. The final page holds CRCs and the remaining sectors in a
   sealed record. The firmware never imports a host-selected geometry.
4. EP0 routing shares the class/interface mask and both directions.
   CDC requests, notifications and BOT requests keep separate names.
   Tests vary all 256 request types for GET MAX LUN and GET LINE CODING,
   including wrong-direction stalls and unhandled recipients. Existing
   malformed-request, cancellation and reset tests also passed.

Checked cached digests for UFI 1.0 §§3–5, T10 operation codes (2015-05-26),
USB 2.0 §9.3, MSC BOT 1.0 §3 and CDC/PSTN 1.2 §§6.3, 6.5. No change
to defaults, host authorization, physical ownership or media policy.

### Local verification

* Ran `bash mountweazle/quality/rust.sh` in check, coverage, branches,
  asan and valgrind modes with the existing stable and nightly tools.
  Across 31 modules LLVM measured 4,688/4,709 lines and 1,209/1,300
  branch outcomes. Shared profile rejection now exercises the invalid
  medium path. Removed the SCSI exception and updated two line positions.
* Compared the full 4 MiB output of `cargo run --frozen --example diagnostic_partition --`
  with disk ID `00112233445566778899aabbccddeeff`, partition ID
  `112233445566778899aabbccddeeff00`, each of auto and letterless and
  each of valid, rejected, broken-chain and lost-seal. All eight SHA-256
  hashes matched the corresponding 20325d0 image.
* An isolated 20325d0 host build wrote sectors 8–15 with each byte equal
  to the LBA, prepared generation one and simulated the committed marker.
  The new build reproduced all 6,144 bytes, then restored the prior bank
  and checked every staged sector. SHA-256 of that synthetic bank was
  `3b986a39e68f299bc651630f8046d013da4641269918c7ace550cd8e254464da`.
* `probe_window.py --emulate` passed. Retained production flash changed
  from 64,676 to 64,660 bytes and debug from 66,284 to 66,268 bytes.
  Static SRAM stayed at 21,856 and 21,984 bytes respectively. The
  separate tight 48 KiB debug comparison had 224 bytes free.

These checks cover synthetic host fixtures and emulated links. Windows
1.2 MB formatting, live USB behavior and physical operation remain open.

### Windows floppy sense compatibility

[UFI 1.0 table 50](https://usb.org/sites/default/files/usbmass-ufi10.pdf#page=49)
and the [T10 registry](https://www.t10.org/lists/2sensekey.htm) agree on all
six active keys (00h, 03h, 05h, 07h, 0Bh, 0Eh) and vendor-specific 09h.
UFI reserves 0Ah and 0Fh where SCSI defines COPY ABORTED and COMPLETED.
Both remain unused. Check command-specific ASC/ASCQ and error lifetime
separately from the four-bit key. The split probe keeps errors per LUN.
A failed command records the error. Successful transparent commands
retire it on acknowledgement of the matching command status wrapper
(CSW), except INQUIRY and zero-allocation REQUEST SENSE. Reading data
alone does not acknowledge status. The attached UFI path holds a
failed LUN until REQUEST SENSE succeeds, while allowing INQUIRY.
The stateless planner cannot enforce that attachment rule. See the
[interruption tests](M1_SPLIT_USB.md#status-acknowledgement-and-disposable-writes).

[BOT §5.1](https://www.usb.org/sites/default/files/usbmassbulk_10.pdf#page=14)
provides a 16-byte CBWCB field with 1–16 declared bytes. Ignore the unused
tail outside the declared length. Inside that length, the read-only split
transparent paths accept a larger fixed envelope (10, 12 or 16) only with
zero extension of an allowed six- or ten-byte command. This covers TEST
UNIT READY, REQUEST SENSE, INQUIRY, MODE SENSE(6/10), READ FORMAT
CAPACITIES, READ CAPACITY(10) and READ(10). Existing command, profile,
role and BOT phase checks still apply. UFI keeps its twelve-byte packet.
This is host compatibility, not a new normative CDB size. Do not extend
this rule to writes, format or unrecognized opcodes.

Windows sent 03 00 00 00 12 00 followed by six zeros on the floppy
interface. The allocation byte requests 18 bytes independently of CDB
width. [Windows SRBs](https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/srb/ns-srb-_scsi_request_block)
carry a separate CdbLength. [Apple REQUEST_SENSE](https://developer.apple.com/documentation/scsiperipheralsdriverkit/request_sense)
describes filling a 16-byte CDB. Verify declared lengths on each host.
No macOS capture yet. READ(16) and variable opcode 7Fh remain unsupported.
A valid wrapper with either opcode returns command failure with invalid
opcode sense. BOT cannot carry a CDB longer than 16 bytes. Never assemble
one from later packets. See the [reset investigation](M1_SPLIT_USB.md#instrumented-windows-reset-investigation).
