# M1 Windows identity without a reference drive

2026-12-20 · [#29](https://github.com/Jaegermeiste/mountweazle-firmware/issues/29)
and [#11](https://github.com/Jaegermeiste/mountweazle-firmware/issues/11).
MW-USB-02, T-USB-02, MW-USB-01/03, MW-SCSI-01, MW-SEC-01,
EXP-04–06, ADR-004/018/019. Local tests based on `d213412e835957640d3f1173a0c39d09814645db`.

## Decision and scope

The owner has retired the FD-05PU from the current work plan. Do not wait
for it or buy a replacement. The FD-505 combo mechanism remains in scope.
On 2026-12-20 the owner approved [T-USB-02 amendment 1](../REQUIREMENTS.md#mw-usb-02--identity).
Require direct Windows 11 evidence from MountWeazle. Comparing a known-good
USB floppy drive is optional. Its behavior may explain differences, but only
the actual target can establish inbox binding, stable identity, drive letters
and format behavior. The unavailable FD-05PU no longer blocks acceptance.
No hardware result follows from this change.

## Direct measurement plan

1. Complete the diagnostic and CDC prerequisites. Obtain USB identifier
   authorization and separate bench approval. Use an isolated controller
   and generated sectors only. Pin the Windows 11 build, firmware hash,
   descriptor variant, controller, host port and device topology privately.
2. Start with diagnostics, then a single synthetic floppy, then two synthetic
   drives with diagnostics. Hold firmware and layout constant within each
   before/after pair. Run separate pairs for reconnect, reset, restart and
   resume. Compare different descriptor variants in separate runs.
3. Use the [collector](../../../mountweazle/probes/windows/inspect_identity.ps1)
   with exact storage and USB instance paths. Correlate each role independently
   using the protocol trace, role-specific serial where available, capacity
   and observed parent. Never infer a role from its letter or LUN position.
   Keep raw JSON, traces and hardware IDs private. Verify inbox provider,
   actual loaded stack and driver version in Windows. Record unavailable
   attributes explicitly. Keep hardware identity and inbox driver evidence
   even if a matching token appears.
4. Record actual letter assignments with A/B free and occupied, diagnostic
   visibility and ability to assign and recover it. Check format support
   separately using the [Windows experiment](../USB_HOST.md) and an approved
   synthetic target. Never redirect tests to an available real disk.
   Record generic-disk fallback or ambiguous binding as unresolved.
5. For each layout compare the same roles across the two sessions. Preserve
   the private observations, timestamps and any unexplained differences.
   A preliminary match does not demonstrate unique identities, mounting,
   repeatability on other hosts, formatting or physical drive safety.

## Offline checks

Run on existing files only, from the checkout root. Each pair is ordered
before then after. Omit roles absent from the selected layout.

```sh
engineering=docs/mountweazle/engineering
python3 -B "$engineering/repeat_identity.py" \
    --drive-a "$FIRST_A" "$SECOND_A" --drive-b "$FIRST_B" "$SECOND_B" \
    --diagnostics "$FIRST_DIAG" "$SECOND_DIAG"
.venv/bin/python -B -m unittest discover -s "$engineering"
(cd mountweazle/crates/core && cargo test --frozen --test synthetic_scsi)
```

The checker requires distinct schema-1 files, one reported build and
non-overlapping capture times. It compares ordered hardware and compatible
IDs, class, service, driver version, status and exact leaf tokens, without
printing private values. Exit 0 means the supplied pairs matched these
screens. Exit 1 requests review and 2 indicates unusable input. Copied files,
incorrectly labelled roles and the Windows edition cannot be authenticated
by this schema. Inspect the original evidence. The pinned [Microsoft USBSTOR
identifier table](https://learn.microsoft.com/en-us/windows-hardware/drivers/install/identifiers-generated-by-usbstor-sys)
allows GenDisk and GenSFloppy for direct access. Checked cached
`win-usbstor.md` at c779498a against the [manifest](reference-manifest.json).
The expected tokens are experimental filters.

## Results and limits

The transparent SCSI RAM fixture enumerated all 3 single, 6 paired and
6 triple ordered layouts twice from cold state. GET MAX LUN, role-specific
VPD serials and capacities matched. Each synthetic floppy rejected writes
before data. Reading sense in reverse request order kept protection errors
separate from diagnostics. No actual USB controller, UFI binding or Windows
mount was exercised. The fixture assumes a known role map and does not
select a production LUN order.

Local validation passed 123 Rust tests each in debug and release, 25 in the
synthetic suite, 41 engineering Python tests including four new repeat tests,
Clippy, formatting, actionlint, Valgrind and ASan. The dated nightly download
failed. Local ASan used installed nightly 4d56d8a17. Line coverage 97.38%,
regions 95.21%. No target code, flash, PMA, SRAM or dependency changes.
Codex reviewed usb-lifetime, usb-packet-capacity and media-authority. The
reordered slot map is confined to a fresh host fixture with bounded roles.
Evidence in ignored `.session/m1-direct/`. Hosted results for the preceding
commit do not cover these changes. No supported user-facing behavior changed.

## Cross-experiment review · 2026-12-21

For #29, MW-USB-02 and T-USB-02 amendment 1, compare the same logical
roles across experiments as well as within each pair. A driver can change
between experiments even if each before/after comparison passes.

Use a private folder per Windows build, controller, firmware, descriptor
variant, host port, topology, layout and letter-availability case. Within it
use four folders named `reconnect`, `reset`, `restart` and `resume`.
For each selected role put the two original schema-1 reports in each folder,
for example `reset/drive_a-before.json` and `reset/drive_a-after.json`.
Select roles from the intended experiment, never from which files survived.
For a diagnostics-only run select just `diagnostics`.

```sh
python3 -B docs/mountweazle/engineering/repeat_identity.py \
    --series "$PRIVATE_SERIES" --roles drive_a drive_b diagnostics
```

This offline command reads only the requested files. It expects 8 captures
per role, up to 24. The four experiments can occur in any order. Each must
have a separate time window, with all before captures preceding every after
capture. Use the original pair command for partial evidence or overlapping
experiments. Keep timestamps as recorded.

- Exit 0 means the selected pairs passed the existing screens and every
  before capture matched that role's pre-reconnect identifiers and binding.
- Exit 1 identifies event/role combinations to inspect. A changed binding
  or identifier chain can affect several rows if the reference changed.
  Use individual pair review to investigate. Never infer which observation
  is correct from the number of matching rows.
- Exit 2 indicates invalid inputs, including missing files or a mixed build.
  The output omits paths, identifiers and driver values for capture errors.

The checker cannot establish that the reported event occurred, verify
physical ancestry, detect relabelled or edited evidence, or certify letter
assignment. Confirm those independently. Safe removal, cold attach and
actual Windows formatting remain distinct [host checks](../USB_HOST.md).
Six new synthetic cases cover single and composite series, role isolation,
pair and inter-experiment changes, UTF-16, incomplete or reused evidence,
mixed arguments and build changes. No live Windows evidence was collected.

## Capture timing and independent roles

Local #29 follow-up on 63b451e for T-USB-02 and MW-SEC-01. The collector
writes round-trip UTC timestamps with seven decimal places. The offline
reader now orders all seven digits. It accepts calendar dates with a T,
hours, minutes and seconds, optional one to seven fractional digits and
Z or +00:00. It rejects invalid calendar values and excess precision.
Two reported times one tick apart can be ordered. This does not establish
the accuracy of the host clock.

For each phase, the checker compares each role with its peers. Identical
observations at the same UTC instant set `coincident_observation` on both
roles and return review status 1. This includes re-encoded copies. Two
legitimate observations can also coincide. Keep the originals and check
the trace. Matching descriptors alone do not trigger the flag. A hard link
to a reused input remains invalid (exit 2). The report contains no raw
observations, times, identifiers or paths.

The pair and four-event tests reproduced the lost tick and ambiguous copies
with synthetic files. Run `python3 -B test_repeat_identity.py` here. Direct
Windows binding, independent ancestry and drive letters remain unverified.

## Shared USB parent consistency

2026-12-21 · Local #29 regression on a9986e4 for T-USB-02 and MW-SEC-01.
In synthetic schema-1 reports the old checker accepted stable pairs from
conflicting USB parents. It also accepted pairs with missing parent fields.
The collector ends every chain at the exact USB parent supplied by the
operator. For each event, compare that final node across roles separately
before and after the event. Allow distinct storage leaves and intermediate
function nodes. Keep the existing within-role and reconnect comparisons.

The pair and series commands above now report `controller_review_phases`.
A nonempty list requests inspection (exit 1) for every supplied role in
that event. No role is presumed correct. Check the indicated phase for
missing parent hardware IDs, class, service or driver version, or disagreement
in ordered hardware and compatible IDs or binding fields. Even one role needs
parent evidence. A common driver change between two internally consistent
experiments can still fail the reconnect comparison with an empty phase list.

Five new synthetic tests cover stable conflicts, absent evidence, differing
intermediate functions, a one-phase conflict and a shared change between
experiments. The output adds only phase names. No capture identifiers are
printed. Equal properties can occur on different boards. Retain the private
trace and verify the controller, port and role mapping independently. This
screen cannot prove authorization, device identity or Windows qualification.

## First live transparent SCSI control

2026-12-22 · #29, MW-USB-02, T-USB-02, EXP-04–06. Private, isolated
V4.1 SRAM experiment on 47d5d2a, synthetic sectors only. Windows build
10.0.26300.0 reported both A and B free before connection. The CDC plus
MSC control used class/subclass/protocol 08/06/50 and the private shared
test ID. A single read-only 1.44 MB synthetic LUN reported removable media.
No manual letter assignment or host driver change was performed.

Windows bound the USBSTOR child as FloppyDisk using Microsoft's sfloppy
10.0.26100.10068. The direct collector found GenSFloppy and no GenDisk.
The operator saw A only. The exact leaf's floppy device interface returned
a mount-manager name matching QueryDosDevice for A. B remained free.
Comparing the PnP object name directly with the drive link did not work.
Use the mount-manager name for that association. The board reported 16
completed reads, 120 requested blocks and zero OUT rejects at observation.
Normal safe eject succeeded at the first request.

The 5,792-byte control SHA-256 was
`b51af7adaa8d3725af5c439aaa7f1283bd0f9af771f3f88f7d060934a49b3eff`.
Private abc830/floppy evidence includes chain.log, storage.log, fdo.log
and obs.log. This proves one binding on one host. It does not identify the
decisive classification field or qualify formatting, public identity,
physical disks, multiple hosts or UFI. No release descriptor decision.

After safe eject the same narrowly targeted Windows hub cycle returned
A to the 1.44 MB device. The redacted identity chain matched, as did the
private controller, hub and probe identities. Controller counts advanced
from 2 to 4 resets and 1 to 2 configurations. All 32 reads completed
across both enumerations with zero OUT rejects. Eject again succeeded on
the first request. See recheck.log and recheck-obs.log. The evidence
does not establish that Windows queried or used VPD page 80.

### Two removable LUNs

The 5,936-byte transparent control added a read-only 720 KB fixture to
the 1.44 MB fixture. SHA-256
`d7395f70366083873d11e7ebb88b5c14fd20e015d7bb4d30e2faa35677ae4764`.
On first attach both exact floppy interfaces mapped to the operator's
Explorer observations. A was 1.44 MB and B was 720 KB. Both had GenSFloppy,
no GenDisk and the same Microsoft floppy driver version as before.
The prior 1.44 MB observation still matched. The firmware completed all
29 read commands (199 blocks) with no rejected OUT phase at observation.
Normal eject succeeded on the first attempt and the isolated reset and
independent stock check passed. See abc830/multi1 first.log, first-obs.log,
stock.log and stockpre.log. This two-LUN layout was observed once.

### Two removable LUNs plus read-only opt-in diagnostics

The 5,940-byte image added the diagnostic disk as the third logical
unit on the same BOT endpoint pair. SHA-256
`a80f45a719d4915556fe1998fd850e299a9d640ac240329b2e694576919a1e22`.
All three layouts passed Cortex-M4 emulation (1,256-byte stack watermark)
and 16 loader scenarios each before SWD loading. The identity harness
uses CDC echo. FOLLOW TRACE was tested separately on the writable
diagnostic-only image, not on this three-LUN control.

| Observed role | Windows mapping before and after single-port cycle | Microsoft service | Identity |
|---|---|---|---|
| Synthetic 1.44 MB | A | sfloppy 10.0.26100.10068 | GenSFloppy |
| Synthetic 720 KB | B | sfloppy 10.0.26100.10068 | GenSFloppy |
| Read-only GPT diagnostic disk | H, MOUNTWEAZLE | disk 10.0.26100.9974 | GenDisk |
| Diagnostic CDC | COM5 | usbser | Same composite parent |

All three storage children used USBSTOR through the same composite parent.
The operator's observations agreed with both per-interface mappings.
Both floppy chains matched the previous layout. On reconnect, matching
by hardware identifiers rather than enumeration order, the full three
redacted driver chains and private parent, probe and hub identifiers
matched. The diagnostic disk and partition GUIDs, 14 file hashes, icon
and AUTORUN.INF checks matched on both mounts. Windows disk geometry
and supported-media queries on the exact floppy interfaces each returned
80 cylinders, 2 heads, 512 bytes per sector and respectively 18 or 9
sectors per track. These are reported geometries, not format operations.

At the comparison points, resets rose from 2 to 4, configurations from
1 to 2 and completed reads from 166 to 332, with zero OUT rejects.
Both safe ejects succeeded on first request. The operator disconnected
the GW data cable after final eject. SWD verified the running image and
reset to stock with debug disabled. Independent preflight passed.

Private evidence under abc830/multi2 includes first.log, recheck.log,
their corresponding -obs and -verify logs, geo.log, cycle.log, stock.log
and stockpre.log. Reproduce only with separately authorized private bench
access. Use the same port, synthetic layouts, verified per-role device
chains and the single-port procedure in [the bench record](STOCK_BENCH.md#single-port-reconnect-and-low-space-staging).
Stop on ambiguity or veto. Never assume an assigned letter identifies
a safe write target.

Prioritize 08/06/50 for the next controlled experiment. No ADR or
T-USB-02 gate changes. Still needed are independent per-role serial
observations, occupied-letter behavior, restart and resume, the default
letterless combined layout, comparison subclasses and actual synthetic
format behavior. A writable format fixture must bound storage, fail
closed on unsupported operations and verify the result independently.
No real drive, physical format, general Windows compatibility or release
VID/PID was qualified.

## Writable synthetic floppy and host restart

2026-12-22 UTC · #29, MW-USB-02, T-USB-02, EXP-05. Private Windows
build 26300 trial on 0da9838 plus a disposable SRAM fixture. Physical
drives disconnected. The 6,460-byte image SHA-256 was
`98a890263d3b830bc0e2bd0a233777adfb0d75eceb923be6d76369cff603b940`.
The [overlay](../../../mountweazle/probes/windows/floppy_overlay.rs)
uses 30,384 bytes plus a 512-byte assembly buffer. It holds uniform
fills across 2,880 sectors and up to 48 arbitrary sectors. A partial
sector is discarded on reset. Exhaustion must fail with residue.
Host and emulator checks covered capacity, reuse and interrupted writes.

The private harness matched the parent, port, single Microsoft floppy,
device interface, volume GUID, geometry and synthetic boot sector.
The operator approved dismount only for this disposable volume after
two lock failures. Both format attempts targeted the rechecked GUID.

- Quick FAT format exited 0 with 43 additional stored sectors and no
  FORMAT UNIT. Raw readback confirmed both FAT12 copies and MWQUICK.
  A flushed 8,193-byte MWCHECK.BIN matched via file API and independent
  traversal of 17 clusters (SHAKE256 of ASCII "MW synthetic file verification"
  with 8,193 output bytes).
- Full format exited 4 at 0% with an IOCTL error. Five FORMAT UNIT
  attempts hit the unsupported OUT path which stalls both endpoints.
  USB resets rose from 2 to 12. Stored sectors stayed at 118 with no
  pool exhaustion. All 1,474,560 bytes matched before and after failure,
  SHA-256 `7b7d66f792335719369d9b74058b8584f87f24a84e03da9ab7ca86b0d1fae745`.
  Next isolate parameter handling and BOT failure recovery in simulation.
  Full formatting and physical media remain unqualified.

**Bench hold.** Safe eject succeeded on retry (problem 47). The operator
reported immediate PC restart on PC/hub-end removal. GW USB remains
unplugged. Probe and external power continuity unknown. Windows booted
at 21:53 local on Dec 21 with events 41 and 6008, bugcheck code zero,
no new dump observed. Cause unknown. No stock reset or post-restart SWD
verification. Reassess host stability and isolation before resuming.
Private logs and images remain under ignored .session/format858.

## Synthetic FORMAT UNIT follow-up

2026-12-22 UTC · #24, #29, T-USB-02. The isolated board still ran the
original SRAM probe after the PC boot. SWD counters agreed with the last
readback. After verifying the image and guards, reset returned to the
stock vector table with debug disabled. Independent stock preflight
passed. No programming, physical drives or GW USB reconnect.

The operator reports other USB-associated restarts and a similar incident
predating the debugger. The other incidents' debugger states are unknown.
Check host USB filters, cabling and independent supply paths separately.
An earlier Plug and Play crash identified a USB monitor driver, while the
four later unexpected boots provided no bugcheck code. No causal finding.
Avoid repeated hot-plug on this host. Keep the live gate open pending an
isolated setup. The detailed host inventory stays private.

The [RAM overlay](../../../mountweazle/probes/windows/floppy_overlay.rs)
implements a restricted UFI 1.0 §4.1 tables 5–8 operation. Verified
ufi.pdf against the [reference manifest](reference-manifest.json),
SHA-256 `f7348c60fa398fd6d733dcd0422d0bbe07219c4ef615decced6ffa697656ad18`.
Only the 12-byte command plus explicit 12-byte list, matching 2,880 ×
512 descriptor, default or 1:1 interleave, no certification and synchronous
completion are supported. Require cylinder zero for whole disk. Fill
with F6h as a fixture choice. This subset excludes implicit/no-list forms,
other geometries, physical operations and general UFI compliance.

Run from repository root (also in the host quality workflow):

```sh
rustc --edition 2024 -Dwarnings --test mountweazle/probes/windows/floppy_overlay.rs -o /tmp/mw-overlay-tests
/tmp/mw-overlay-tests
```

Four host tests passed including 160 track/side combinations. The local
private adapter advertises the descriptor, receives the parameter packet
before sending status, and maps invalid command/parameter fields to
05/24 and 05/26. Cortex-M4 emulation passed these cases, an interrupted
OUT, invalid packet sizes with stall/reset, adjacent track preservation,
whole-format read sampling and post-format rewrite. Image 6,952 bytes
(+492, 1,240 remaining in the isolated code window), observed stack
watermark 1,256 bytes, unchanged overlay. Private image SHA-256
`9f59f549c3d237a741fbc346b003f57687e53f9724a21afc7d61a425819550d7`.
The adapter, emulator log and non-distributable artifacts stay in ignored
.session/unit867. The original host trace recorded the opcode only.
Capture actual CDB and list shape before inferring Windows support.
The new image has not run on hardware. No qualification or ADR change.

The follow-up private trace build preserves the first FORMAT wrapper
and its 12-byte list when accepted for OUT, across bus resets. It uses
48 spare mailbox bytes. It does not log ordinary sector data. Repeated
emulation also checked short/oversized parameter transfers, stalls, reset
recovery and first-record retention. All 16 loader simulations passed.
Image 7,028 bytes (1,164 spare), observed stack writes 1,264 bytes,
SHA-256 `6bc28fa536e88d86e909761618f037979378d403a011e416d5b56736da58b853`.
No probe execution of either new build. A USB isolator on one branch
alone leaves a ground path via the other branch (debugger SWD ground or
GW USB). Account for board mounting and supply returns before attributing
any difference to isolation. Keep SWD ground intact during use.

## Live Windows full format

2026-12-22 UTC · #24, #29, MW-USB-02, T-USB-02. On 609526d and the private
7,028-byte trace build above (6bc28fa5…), the isolated V4.1 passed a full
Windows 11 FAT format on a single disposable SRAM floppy. No flash or
physical drives. This supersedes the previous live failure for this case.

1. Verified no active forwarding. Temporarily stopped and disabled
   usbipd and VBoxUSBMon. Confirmed absence of the forwarding process and
   checked both states before the trial. Stock preflight, 16 loader
   simulations, Cortex-M4 replay and SRAM image readback passed.
2. Verified the USB parent, hub port, Microsoft sfloppy child, volume GUID
   mapping, writable 80 × 2 × 18 × 512 geometry and fresh synthetic boot
   signature. Used the verified GUID for a full FAT format with dismount
   and label MWFULL. Never select the target by drive letter alone.
3. Windows exited 0. The first 12-byte CDB was
   `04170000000000000c000000` and the OUT list was
   `00b0000800000b4000000200` (single track, cylinder 0, side 0).
   Counted 160 FORMAT UNIT commands, zero OUT rejections, zero pool
   exhaustion and no USB resets beyond the two at enumeration.
   Only the first command was retained. The count alone cannot prove
   unique coverage of every cylinder and side.
4. Read all 2,880 sectors through the matched floppy interface. Geometry,
   boot signature, MWFULL root label and both FAT12 copies passed.
   SHA-256 `ad3057b6be7347bf84078fa09c69fa34e7ea6da67956d78e90fa5715c3226e39`.
   Of 2,845 free sectors, 2,844 contained F6h. LBA 2879 was zero and
   SWD showed explicit fill tag 1, distinct from pristine tag 0. The
   trace cannot determine which host operation wrote the zeros.
5. Wrote and flushed the same 8,193-byte MWCHECK.BIN pattern as above.
   File API and independent raw traversal of 17 FAT clusters agreed,
   SHA-256 `5149116a521d21d5a8d4f4b5a58cc246d4817eebf54da8cad93010d3ef5b2daa`.
   Safe eject succeeded on retry. After unplug, verified the test image,
   reset to stock and passed independent preflight. Restored and compared
   both original service configurations and confirmed both running.

The PC stayed responsive across this single cycle. The fixture and host
service state both changed, so no causal conclusion about earlier resets
is warranted. No live multi-LUN format, physical format, post-format
remount or general qualification claimed. Private evidence in ignored
.session/unit867 includes full872, verify872, tags872, filecheck872,
stock872, stockpre872 and restored872 logs.

## Dual synthetic full formats and port cycle

2026-12-22 UTC · #29, #24, #11 · MW-USB-02 / T-USB-02 amendment 1,
MW-USB-01 and MW-SCSI-01. Private Windows 11 build 26300 trial on
785bede. AT32F403A V4.1, SWD and external power, no physical drives or
flash operation. Both host USB forwarding services remained running
with no device forwarded. The PC stayed responsive through this cycle.
This does not isolate a cause for earlier host restarts.

The isolated dual SRAM variant of the probe shares one transparent-SCSI
BOT pair and exposes CDC. No diagnostic LUN in this layout. Two separate
overlays each reserve 2,880 tags and 18 nonuniform sectors. A 512-byte
assembly buffer is shared serially. B limits addressing and format to
1,440 sectors and nine sectors per track. Code 7,400 of 8,192 bytes,
SHA-256 `bc36ddf99c47fafa35a8846b5e9aa2e0f9bc9caaf365aea7a3f97ba95fe6ced8`.
The 16 loader simulations and Cortex-M4 replay passed. Replay covered
sense separation, wrong geometry, interrupted data phases, last cylinder,
neighboring sectors, pool exhaustion and writes after formatting.
Observed stack watermark 1,264 bytes. The private adapter is experimental.

| Observation | LUN 0 | LUN 1 |
|---|---|---|
| Windows letter, before and after cycle | A: | B: |
| Product | MW TEST SYNTHETIC 1.44M | MW TEST SYNTHETIC 720K |
| Sectors × bytes | 2,880 × 512 | 1,440 × 512 |
| FAT12 label | MWDUALA | MWDUALB |
| Full format exit / FORMAT UNIT count | 0 / 160 | 0 / 160 |
| First 12-byte list (hex) | 00b0000800000b4000000200 | 00b00008000005a000000200 |
| File / 2,049-byte chain | MWA.BIN / 5 clusters | MWB.BIN / 3 clusters |

Both first CDBs were `04170000000000000c000000`. Only the first was
retained per role. Counts alone do not establish unique track coverage.

Verified the private USB parent, hub port, distinct child device objects,
Microsoft sfloppy 10.0.26100.10068, letter-to-volume GUID mappings,
geometry, boot signatures and initial serials before full FAT formats
with dismount on the matched volume GUIDs. After formatting and flushing
a different file on each disk, compared the entire other disk against
its pre-operation bytes. B stayed identical across the A operations and
A stayed identical across the B operations. File API and raw FAT chain
reads matched the first 2,049 SHAKE256 bytes of ASCII "MountWeazle dual test "
followed by the uppercase role. Both FAT copies matched on both disks.

After successful eject on retry, cycled only the verified GW hub port.
Controller path, child instance and hardware IDs, containers, parents
and driver versions matched the original capture. Child IDs were
distinct. Both files and all 4,320 sectors matched after re-enumeration.
Final SHA-256 values for A and B respectively:

- `da2e1ec1eae5c9eb49aa393f89526608f29b71b251ff20556c24eea5089d0c44`
- `d46eef067ba5a445f33809861c865b68d49bf061c2098c65715606b1e8cb4750`

**Open transport observation.** Between the pre-B snapshot and the end
of the B format run the last failed opcode changed from 0 to 37 decimal
(READ CAPACITY(10), 25h). This counter does not retain the failing LUN,
CDB, count or sense. Do not infer a B failure or dismiss it. Capture those
fields plus transfer length and status in the next fixture. No OUT rejects
or slot exhaustion observed. All 919 READ(10) requests completed by the
post-cycle snapshot. Safe eject succeeded on retry. After USB removal
the image check, guarded reset and independent stock preflight passed.

Private evidence in ignored .session/multi881 includes dual.py, sim.log,
mock.log, host.py, verify.py, initial.id, repeat.id, before/first/both/remount
images, per-step SWD logs and stockpre.log. Retain raw identifiers privately.
This covers one same-port re-enumeration. Still separate are restart,
resume, occupied letters, device serial correlation and the combined
letterless diagnostic case. No persistent or physical-media qualification.

## Dual capacity trace and corrected replay

2026-12-22 · #24 and #29 · T-USB-02 · same isolated Windows bench as above.
Private SRAM images only, physical drives disconnected, usbipd and
VBoxUSBMon running. Both images returned to stock by reset with independent
preflight. No flash operations.

The 7,604-byte instrumented control recorded three failed B capacity
requests during format. The first had an eight-byte IN wrapper for LUN 1
and CDB `25 20 00 00 00 00 00 00 00 00`. The old fixture required byte
one to be zero. It returned failed CSW, residue eight and sense 05/20.
Only the first failure has a full trace. Eleven later B capacity calls
succeeded by format completion. The successful format alone hid this error.

[BOT §5.1](https://www.usb.org/sites/default/files/usbmassbulk_10.pdf)
supplies the wrapper LUN. [UFI §4.9, table 27](https://www.usb.org/sites/default/files/usbmass-ufi10.pdf)
shows the historical three-bit field. On this 08/06/50 fixture, select by
wrapper first. Accept an exact ten-byte floppy READ CAPACITY with zero
or a matching echo and all remaining fields clear. Never select a disk
from that echo. Keep the diagnostic path and read/write validation strict.
This is a Windows compatibility observation, without a UFI compliance claim.

The 7,772-byte corrected image (+168 bytes) accepted one matching echo
during B format. Across the complete trial A returned 42 successful
capacity responses and B returned 41, with zero failures. Both full
formats exited zero (160 FORMAT UNIT commands each). Each 2,049-byte
test file matched independently across five and three clusters respectively.
Both FAT copies agreed on each disk and each sibling remained byte-identical
during the other's file write. No OUT rejects or pool exhaustion.
Emulation checked the B response (last LBA 1439, block length 512),
conflicting echoes and reset handling. Observed emulator stack use was
1,264 bytes on the exercised dual path.

After normal eject on retry and one single-port cycle, both three-node
Windows identity and binding chains matched, including GenSFloppy.
A: and B: retained all 2,880 and 1,440 sectors respectively. Final normal
eject succeeded on retry. The operator reported no PC reset on unplug.
The earlier reset cause and the other identity scenarios above remain open.

Private evidence under .session/cap891 and .session/fix891 includes
fb-obs.log, sim.log, mock.log and stockpre.log. The corrected run also
retains compare.json, both/remount images and remount-obs.log. SHA-256
of the control and corrected images respectively

- `11f92baf33c14cec52ac94111eb1ce722a4a7806c76671e332473dcc515ba131`
- `8639e32f70ecada217ae0dc15b82776dfee0bfa707fffa2ad37a85d1802bcba7`

The Rust host adapter uses the same compatibility rule. Its regression
tests cover all 4,096 wrapper LUN and second-byte combinations. The
private SRAM fixture and this host adapter have separate integration paths.

## Three LUNs with letterless diagnostics

2026-12-22 UTC · #29, #26 · MW-USB-02, T-USB-02, T-DIAG-02 · ADR-002,
ADR-004. Windows 11, same V4.1 bench, drives disconnected. Private
1209:0001 read-only SRAM fixture built against 2317d91. Both letters
were free before attachment. A fresh GPT disk and partition identity
avoided reusing the opt-in fixture's identifiers. Both Windows services
remained running. No host letter assignments were made manually.

| Observation | First connection | After safe eject and single-port cycle |
|---|---|---|
| A: | 1.44 MB, 80 × 2 × 18 × 512 | Same |
| B: | 720 KB, 80 × 2 × 9 × 512 | Same |
| Fixed USB diagnostic disk | 4 MiB GPT, FAT MOUNTWEAZLE, no letter | Same |
| File hashes via volume GUID | 14 matched | 14 matched |
| CDC / storage | usbser COM5 / USBSTOR | Same |

Both floppy device and binding chains matched across captures. The
diagnostic partition returned GPT attributes `0x8000000000000000` and
Windows reported NoDefaultDriveLetter. MWCTRL05.ICO and AUTORUN.INF
both matched expected hashes and had read-only, hidden and system flags.
Across both observations the controller counted 254 READ(10) commands,
2,998 blocks, 254 read completions, 60 capacity commands and zero OUT
rejects. Both normal eject requests succeeded on the first attempt.
After cable removal SWD reset returned to stock and preflight passed.
No host reset was reported. No flash writes or physical media operations.

Private evidence in .session/tri905 includes assemble.py, sim.log,
mock.log, load.log, first/repeat geometry, verify and observer logs,
compare.json, cycle.log and stockpre.log. The 6,200-byte image and
5,440-byte padded sparse data passed readback. Emulator stack use was
1,256 bytes on the tested path. All 16 loader mock cases passed.
SHA-256 values for private.sram and spans.bin respectively

- `a789cb368ba4642ee52a300256f8a04f5986b48a99ff20c6e25d50ab78507ec7`
- `1b1921c290b09ee656a05b4aa231d752390caac9f2dff9dea3540e7d89bc34b6`

This covers the combined letterless scenario from the dual-format record.
Occupied letters, restart, resume, persistent configuration and the cause
of earlier host resets remain separate. A port cycle leaves SRAM powered.

## Occupied A and B on Windows

2026-12-22 UTC · #29 · MW-USB-02, T-USB-02 · ADR-002, ADR-004.
Repeated the preceding three-LUN experiment on the same Windows 11 host
and port with the identical read-only SRAM image. Two newly generated
4 MiB GPT VHDs occupied A: and B: before connection. Each was mounted
read-only and checked by image path, disk and partition GUID, and FAT
label. No letters were assigned manually to the GW.

| Device | Free-letter control | Occupied | Occupied after port cycle |
|---|---|---|---|
| Synthetic 1.44 MB | A: | H: | H: |
| Synthetic 720 KB | B: | I: | I: |
| MOUNTWEAZLE | No letter | No letter | No letter |

Both reservations retained their labels and volume paths. DOS device
targets matched the respective floppy interfaces. Both Microsoft sfloppy
geometries, identifier chains and driver bindings matched the free-letter
control and the repeat. COM5 remained available. All 14 diagnostic hashes
matched twice via the volume GUID. The controller reported 254 read
completions, 2,998 blocks, 60 capacity commands and zero OUT rejects.
Both normal ejections succeeded on the first attempt.

Windows preserved the existing assignments on this host. H: and I: are
observations, not reserved fallback letters. Identify drives by device
and geometry before use. This run does not cover a single occupied
letter, restart, resume or another host.

After disconnect, SWD verified the return to stock. Both VHDs detached,
both letters were released and both image hashes were unchanged. No
reported PC reset, firmware flash or physical media operation. Private
evidence in .session/occupied916 includes base-occupied.log, first and
repeat geometry and verification logs, baseline.json, compare.json,
stockpre.log and released.log.

## Additional PC geometry probes

2026-12-22 UTC · M1 #29 · MW-USB-02, T-USB-02, MW-SEC-01 · ADR-002,
ADR-004. Offline only on 2d2c52d plus the local changes. These synthetic
probes inform the later MW-MED-06 matrix. They authorize no physical
drive profile, new codec, ED product commitment or write operation.

| Target | Cylinders × heads × sectors | Blocks of 512 B | Windows MEDIA_TYPE to check |
|---|---|---:|---|
| 5.25 DD | 40 × 2 × 9 | 720 | 6 F5_360_512 |
| 5.25 HD | 80 × 2 × 15 | 2400 | 1 F5_1Pt2_512 |
| 3.5 DD control | 80 × 2 × 9 | 1440 | 5 F3_720_512 |
| 3.5 HD control | 80 × 2 × 18 | 2880 | 2 F3_1Pt44_512 |
| 3.5 ED experiment | 80 × 2 × 36 | 5760 | 3 F3_2Pt88_512 |

### Windows discrimination test

[Microsoft MEDIA_TYPE](https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ne-winioctl-media_type)
defines distinct media codes even for identical capacities. The
[historical SFloppy sample](https://github.com/Systemofwindows/Windows-Driver-Samples/blob/master/storage/sfloppy/src/floppy.c)
maps 2,400 × 512 in its USB table to 17 (F3_1Pt2_512, Toshiba 3.5-inch).
That table also lacks the 360K and 2.88M tuples. This is a hypothesis
source only. Confirm the installed Windows 11 driver independently.

1. Use the isolated, externally powered bench and existing private SRAM
   safeguards. Require separate live authorization and stock preflight.
   Keep the physical drives disconnected. Start with the 1.2M and 360K
   pair, then 2.88M and the 1.44M control, with diagnostics letterless.
   Reset through stock between images after safe removal and confirmed
   USB disconnect. Leave all devices read-only and decline format prompts.
2. Capture each USB child, product, role VPD, driver/service, interface
   path and actual letter. Match by interface before querying. Record
   missing children, generic disk binding, errors and timeouts independently.
3. Capture IOCTL_DISK_GET_DRIVE_GEOMETRY and every result from
   IOCTL_DISK_GET_MEDIA_TYPES separately. Preserve numeric MediaType
   and all geometry fields. Compare against READ CAPACITY, READ FORMAT
   CAPACITIES, the boot sector and the table. A 1.2M result of 17 has
   the correct block geometry but does not demonstrate 5.25-inch identity.
   A single advertised size cannot demonstrate a multi-format mechanism.
   No format or write inference follows from either query.
4. Repeat after safe eject and a port cycle. Compare the two identity
   chains and check letterless diagnostic file hashes and CDC binding.
   An unsupported capacity must remain visible in the results. Never
   substitute a different geometry to obtain a letter.

### Offline results

The Rust tests exercise 13,200 sectors across all five FAT12 layouts,
including both FATs, capacity, bounds, write protection and rejection of
the added formats by the existing UFI-only planner. The private 08/06/50
fixture derives capacity from the selected medium. ARM emulation exercised
the above pairs and the original 1.44M/720K control, including the matching
LUN echo, format-capacity descriptor, out-of-range reads, OUT rejection,
reset, CDC and the diagnostic partition. No live Windows results for the
three new sizes. No production firmware, PMA or persistence change.

| Private pair | Image bytes | SHA-256 |
|---|---:|---|
| Control | 6204 | 283556a2e5acc9fe1a70addf7e3f8385a7c25daa8420801062028661b05dc439 |
| 1.2M / 360K | 6296 | 682cca7c490eeeda05d0503b36ff786931a244cef1b0977487c225ae65fffd8e |
| 2.88M / 1.44M | 6304 | 002ff9776937699bd5c1779ac4082c63dd1615afd3a0ae5e480a6182c14b3b9d |

Prior control 6,200 bytes. Maximum delta +104 bytes, 1,888 bytes left
in the 8,192-byte loader envelope. Diagnostic spans unchanged. Exercised
stack 1,256 bytes in each simulation. Private .session/geometry930 holds
pairs.py, pin_pairs.py, pairs.log and 16 passing loader mocks per image.
Run mountweazle/quality/rust.sh check and coverage for the durable host
regressions. On Rust 1.100.1 both debug and release passed 31 synthetic
tests, with 4,011/4,033 executable core lines covered. Only the line
number of the existing defensive UFI rejection moved in the gate.

### Flippy disks

[Upstream flippy notes](https://github.com/keirf/greaseweazle/wiki/Flippy-Disks)
describe independently recorded surfaces, index-hole alignment, head
offset and reverse capture. A V4.1 alone cannot ensure the mechanism can
read the reverse side. Preserve the upstream Flux path. A proposed later
Mount simulation would change the media generation on one drive, discard
stale reads, signal medium change and check distinct sector patterns on
the same LUN across front/back/front. Do not infer the orientation, expose
two simultaneous drives, or assume a PC filesystem from the capacity.
A modified drive reading both surfaces in one pass needs separate reversal
and alignment handling. This proposal adds no physical support.

## Windows 5.25-inch pair observations

2026-12-22 UTC · M1 #29 · MW-USB-02, T-USB-02, MW-SEC-01 · ADR-002,
ADR-004. Same Windows 11 bench and private 08/06/50 three-LUN firmware
as the 1.2M / 360K pair above. Both letters initially free. Physical
drives disconnected. Only synthetic read-only media. Operator saw a
floppy at A: and a USB drive at H:. The following results repeated after
normal eject and one software cycle of the GW port.

| Intended geometry | Windows binding | Current geometry (cylinders × heads × sectors) | Media type | Supported formats query |
|---|---|---|---|---|
| 1.2M on LUN 0 | A: · GenSFloppy · sfloppy | 80 × 2 × 15 | 17 F3_1Pt2_512 | Only the same type and geometry |
| 360K on LUN 1 | H: · GenDisk · disk | 720 × 1 × 1 | 11 RemovableMedia | Error 50 |

Both returned 512 bytes per sector. A: had the correct 2,400-block
capacity in its boot sector and a readable zero-filled final block.
Type 17 means 3.5-inch in the Windows API. Type 1 was never observed.
Windows reported a read-only 368,640-byte disk for H: by matching the
exact storage child to the disk and partition. Its generic geometry
does not describe the intended 40 × 2 × 9 floppy. Opening that disk
interface for a raw read returned access denied (5). No elevation for
raw reads, no filesystem acceptance claim and no format or write trial.

The initial capture searched for a floppy interface for both children.
After identifying the second as DiskDrive, we repeated the query using
the disk interface for that child and selected diagnostics by its own
product and GPT IDs. Both three-node identity and binding chains were
stable. The comparison tool correctly flagged the generic disk for
review. MOUNTWEAZLE stayed letterless, all 14 file hashes matched twice
and the CDC interface remained on COM5. Both ejections succeeded on the
first attempt. After disconnect, a reset returned to stock. Independent
SWD preflight passed and the operator reported no PC reset.

The observations agree with the historical capacity-table hypothesis
above. They do not establish how the installed Windows driver made its
decision. The same LUN positions previously bound as floppies for
1.44M and 720K. Next isolate 360K as the sole storage LUN, then reverse
the pair to distinguish capacity from ordering. Keep these tests
read-only. Neither result establishes 5.25-inch format/write support.
The 360K native floppy gate stays open.

Private evidence in .session/geometry930/five includes bind.log,
first/repeat geometry and verification logs, compare.json, cycle.log,
stock.log and stockpre.log. The additional profiles in 37bf80e overflowed
the stock 48 KiB debug comparison with PMA copies and no compact helpers.
3a4bb7e keeps the profiles enabled on hosts and opt-in on bare metal
(Cargo feature `geometry-probes`, direct rustc `--cfg 'feature="geometry-probes"'`).
The same local debug link now uses 49,120 of 49,152 bytes with unchanged
limits. The opt-in SRAM build matched the tested 6,296-byte image byte
for byte. No flash was programmed.

## Installed Windows capacity lookup and multi-format trials

2026-12-22 UTC · M1 #29 · MW-USB-02, T-USB-02, MW-SEC-01 · ADR-002,
ADR-004. Read-only inspection of the installed x64 binaries, using the
PE data and disassembly of the capacity comparisons. No driver changes
or redistribution. File versions and SHA-256

- USBSTOR.SYS 10.0.26100.9818 · `f300797adc3316684af813ebf01dbae35b7b0326f4d5d14f361e26c2e5e22737`
- sfloppy.sys 10.0.26100.10068 · `25cdda14f1c7c7724d57b702ef4e4fb6017ac79f71746d56cd682d80c5e170c5`

**Static observation.** On the inspected direct-access path USBSTOR
requests READ FORMAT CAPACITIES (23h). It iterates the returned complete
descriptors and compares block count and block size with seven pairs.
A matching pair sets a flag used in choosing GenSFloppy or GenDisk.
SFloppy separately maps capacities to Windows geometries. The current
descriptor has special significance for the current-geometry query.
A supported-list match alone does not prove usable current media.

| Blocks × bytes | USBSTOR match | SFloppy geometry table |
|---|---|---|
| 1280 × 512 | Yes | Yes |
| 1440 × 512 | Yes | Yes |
| 2400 × 512 | Yes | Yes, type 17 |
| 1232 × 1024 | Yes | Yes |
| 2880 × 512 | Yes | Yes |
| 3360 × 512 | No | Yes |
| 65536 × 512 | No | Yes |
| 246528 × 512 | Yes | Yes |
| 393380 × 512 | Yes | Yes |
| 469504 × 512 | No | Yes |

Neither table has 720 × 512 or 5760 × 512. The comparison uses no
physical diameter. Windows MEDIA_TYPE still distinguishes physical
formats. These observations apply to these builds and this path only.

**Experiment boundary.** The previous 360K and 1.2M trials supplied a
single descriptor. Preserve their true current block counts, add a
synthetic list and independently check driver binding, reported geometry,
read bounds and identity. Compare an empty drive, in-place changes, and
ED with HD/DD alternatives. Keep the diagnostic LUN letterless. The
[UFI 1.0 reference](https://www.usb.org/sites/default/files/usbmass-ufi10.pdf)
§4.10 describes current and formattable capacities for the inserted
medium, or just maximum capacity if absent. Pinned PDF SHA-256
`f7348c60fa398fd6d733dcd0422d0bbe07219c4ef615decced6ffa697656ad18`.
The private transparent SCSI test lists are experimental inputs only.
All writes and formats remain disabled. Never infer a real medium's
write or format eligibility from a mechanism or a Windows binding.

### Read-only multi-format results

Same Windows bench and private controller as above. Two isolated
AT32 SRAM images built from the opt-in geometry probes at `6c26fcf`
plus local instrumentation. No release identity or physical devices
behind the LUNs. Image sizes and SHA-256

- Pair, 6,956 bytes · `eed7a7daa5038a6f3fd4697bf4b37109f8a15da6feec755234216d1bc29989a7`
- Empty and ED, 6,964 bytes · `579c914feffc1c3762b86762f38dbce69fb82f061291c40070bc7977bc3f018a`

Reproduce the responses with 512-byte blocks. Return the current
count first (type 2), followed by the listed formattable descriptors
(type 0). For empty return only the maximum (type 3). Keep LUN 2
fixed as the GPT diagnostic disk. The emulator checked allocation
lengths 4, 12, 64 and 256, per-role responses, busy swap rejection,
media change sense, sector data, bounds, reset and transport recovery.
Both images passed 16 loader simulations each.

| Initial LUN | First count | Additional counts | Windows binding | Current geometry | Supported query |
|---|---:|---|---|---|---|
| Pair 0 | 2400 | 2400, 720 | A: sfloppy | 80 × 2 × 15, type 17 | type 17 only |
| Pair 1 | 720 | 2400, 720 | B: sfloppy | error 1785 | type 17 only |
| Empty 0 | 2400 max | none | A: sfloppy | error 21, no boot read | type 17 only |
| ED 1 | 5760 | 5760, 2880, 1440 | B: sfloppy | error 1785 | 720K and 1.44M only |

Both pair LUNs returned up to 28 bytes to READ FORMAT CAPACITIES.
Adding alternatives changed the 360K binding from generic disk to
floppy on this host. Windows still returned
[1785, ERROR_UNRECOGNIZED_MEDIA](https://learn.microsoft.com/en-us/windows/win32/debug/system-error-codes--1700-3999-)
for current geometry. At each step both BPBs and last sectors were
readable. Raw reads do not establish filesystem or format support.

With no USB reconfiguration, change A from 1.2M to 360K and back
between commands. Keep INQUIRY and serial unchanged. Signal UNIT
ATTENTION 06/28/00 per change. A retained its letter, went from type
17 to error 1785 and recovered type 17. Its BPB changed from 2400/15
to 720/9 and back (blocks/sectors per track). B stayed 720/9 with
error 1785. Two swaps and two attentions recorded. Both Windows
identity chains matched before and after. All 143 reads completed.

On the second image the host received up to 12 bytes for empty A and
36 for ED B. Inserting 1.2M on A in place (same list as pair 0) gave
one change attention, type 17, correct BPB and final sector. B stayed
at error 1785 despite readable first and last sectors and a BPB with
5760 blocks and 36 sectors per track. Both Windows identity chains
matched across insertion. All 123 reads completed.

Each fixture maintained COM5, one USB configuration and a letterless
MOUNTWEAZLE with 14 matching hashes before and after the changes.
Both safely ejected and returned to running stock via reset with debug
disabled and fresh SWD preflight. No flashing or physical media.
Local private traces under `.session/multiformat949/{pair,empty}`
include first/back geometry, identity, verification and observer logs.
Only pair has an intermediate changed capture.

**Disposition.** Require separate evidence of binding, current geometry
and usable media. A floppy letter alone cannot qualify T-USB-02.
Keep the capacity honest. Do not advertise an incompatible format to
obtain a letter. Investigate truthful fallback presentation separately
for Windows 360K and ED. The ED trial included alternatives throughout,
so it does not measure ED-only binding.

## Generic disk fallback and temporary Windows letters

2026-12-22 UTC · M1 #29 · MW-USB-02, T-USB-02, MW-SEC-01 · ADR-002,
ADR-004. Same isolated Windows and AT32 bench. Private read-only SRAM
fixture based on `b40cb1f` with local instrumentation, 6,920 bytes,
SHA-256 `4a2934603a18a3a0d9fbc96d94413d464f02d7f5b2757dce3f8882b3fecfcad5`.
ARM emulation passed (1,264 stack bytes) including both FAT copies,
root entries, payloads, end reads, bounds and reset. All 16 loader
checks and live upload readback passed. No production footprint change.

Expose a single formatted descriptor per removable LUN, no alternatives.
Return the real logical count in both capacity commands. Use the prior
FAT12 layouts with one read-only PROBE.TXT in cluster 2 on each.
The files contain the ASCII prefix `MountWeazle `, then `360K` or
`2880` respectively and CRLF. Keep the fixed diagnostic LUN separate.

| Role | Blocks × bytes | Automatic | Temporary | Restored |
|---|---:|---|---|---|
| A, 360 KB | 720 × 512 | H: | A: | H: |
| B, 2.88 MB | 5760 × 512 | I: | B: | I: |

A: and B: were free before connection. Both devices bound to Microsoft's
generic disk driver, with removable type 11 and synthetic 1 head and
1 sector per track. The supported media query returned error 50.
Unprivileged raw handles returned error 5. Windows nevertheless mounted
both as FAT and read each distinct 18-byte file through its automatic
letter. COM5 and letterless MOUNTWEAZLE passed all 14 diagnostic hashes.

With operator approval, an elevated Windows mountvol helper rechecked
the pinned parent, storage nodes, read-only state, exact capacities,
unique volumes, free destinations and file contents. It changed both
letters, checked each file under A: and B: and restored H: and I:.
A separate unprivileged check confirmed both restored file reads and
free A: and B:. No other volumes were reassigned. The last pre-eject
sample showed 775 completed reads (8,782 blocks), zero OUT rejects,
and one 12-byte format-capacity response per removable LUN. Safe eject
succeeded. After cable removal, reset returned to stock, debug disabled,
and SWD preflight passed. No flash writes or physical media. Local
logs under `.session/generic961/fallback`.

**Decision pending.** Generic disk fallback supports file reads here.
Windows chose the letters. The temporary host changes did not confer
floppy classification. No automatic A/B, persistence, hot switching,
formatting or write qualification follows. Keep T-USB-02 open. Test
a mixed floppy and generic pair before deciding presentation policy.

## Mixed device order, changes and writable fallback

2026-12-22 UTC · M1 #29 · MW-USB-02, T-USB-02, MW-SEC-01 · ADR-002,
ADR-004. Private SRAM images based on `48da055` with local instrumentation.
Same isolated Windows bench, true capacity only, no extra formats,
letterless diagnostic LUN and COM5. Sizes in bytes and SHA-256

| LUN 0 then LUN 1 | Image | Emulated stack | Digest |
|---|---:|---:|---|
| 1.2M then 360K | 6988 | 1264 | `c92a63536155784efd97d10bafb03ab5dbe8d2dd756ac87e319de712ed74352d` |
| 360K then 1.2M | 6984 | 1264 | `a6910d3e9aaebd48aa388cdd2ee15128c78f2b5569d25ac557dd1f5d36986266` |
| Writable 360K and 2.88M | 7384 | 1272 | `0ee9c27840c613cbacc89fdfc739f3b730e2d3d78d957105aae677acc30484a8` |

Keep INQUIRY and the role identifiers fixed during each in-place change.
Return one change attention per transition. As above, read PROBE.TXT
from cluster 2 with a distinct capacity token (1200 for 1.2M).

**Floppy first.** Windows assigned A: to 1.2M and H: to generic 360K.
Both files matched. Changing LUN 0 to 360K without reconnecting left
A: on sfloppy. Both geometry queries failed with 1785. Raw BPB (720
blocks, 9 sectors per track) and final sector were readable, file open
failed. The initial collection command failed after the change ACK.
Confirmed one swap by SWD and reran only the query. Changing back
restored type 17 and the 1200 file. H: remained readable throughout.

After safe eject and physical USB data reconnect on the same port
without a power cycle, A: and H: returned with identical Windows
identity chains and correct files. 452 reads completed by last sample.

**Generic first.** Windows still gave A: to 1.2M, now LUN 1, and H:
to 360K on LUN 0. The floppy letter did not track the mechanism role.
Changing H: to 1.2M kept the generic driver and H: with 1,228,800
bytes and the 1200 file. A: remained readable. The two 1.2M images
are identical during this intermediate state, so use the capacity
transition and return to 360K to distinguish them.
H: returned to 368,640 bytes with the 360K file. The reverse run
recorded two swaps, two change attentions and 267 completed reads.
Both mixed fixtures kept one descriptor per drive and verified the
14 diagnostic hashes. Repeatability on this host does not guarantee
a Windows drive letter or a binding policy on another host.

**Writable fixture.** Keep the generic pair's capacity descriptors.
Allocate 26 independent 512-byte sector slots per role plus a 32-bit
key per slot and one shared 512-byte packet assembly buffer (27,344
bytes in the existing guarded window). Only complete sectors enter
the overlay. Reject invalid ranges and diagnostic writes. Report
failure on exhaustion. No physical backing. Emulator exercised
independent same-LBA data, reset during a partial sector, bounds,
full stores and overwrite, diagnostic protection and readback.

Windows mounted H: (360K) and I: (2.88M) as writable FAT. Before
creation, verify the exact pinned parent and both child models,
Microsoft drivers, unique non-system volumes, lengths, paths and
original file contents. Create MWCHECK.TXT exclusively on each,
flush and read back 27 distinct bytes per file. First sample recorded
27 write commands and 95 sector stores. Temporarily move H/I to A/B
with approval and validate the original files. The operator observed
scan-and-fix on H: and again on A: for the same 360K volume, dismissed
without repair. Windows reported only the 360K volume dirty and later
showed Full Repair Needed. The SRAM samples showed matching FAT copies
on each volume, boot flag byte 37 zero, 10 and 14 occupied slots,
stable write counter, no exhaustion. This is not a consistency proof.

Four normal eject attempts returned 23 with veto type 0. Four
matching Windows event 225 records identified SearchIndexer.exe.
With approval, stopped WSearch temporarily, safely ejected (status 47)
and verified Search running again with automatic startup unchanged.
After physical data reconnect on the same port with uninterrupted
controller power, A/B persisted, both original files and both new files
matched, and all 14 diagnostic hashes passed. Both volumes reported
Healthy/OK without a new prompt. The warning's cause is unresolved.

Restored and rechecked H/I and the original file contents. Both
reported Healthy and A/B were free. Final pre-eject sample showed
877 completed reads, 32 write commands, 102 sector stores, 12 and
14 occupied slots, matching FAT copies and no OUT rejects or full
stores. SearchIndexer blocked both final normal attempts even with
healthy volumes. Keep the eject issue separate from the scan warning.
A second authorized temporary Search stop allowed normal eject.
Verified WSearch running and Automatic after both interventions.
This is a bench observation, not a recommended user procedure.

Keep T-USB-02 open. Test cold-start repeatability with fresh volume
IDs, check Windows dirty-state and indexer behavior independently,
and investigate binding across reconnect with changed media. Do not
assume generic binding survives a new enumeration or that host letters
follow a mechanism. No driver or indexing policy change proposed.

All three images passed ARM simulation, 16 loader mock checks each
and SWD readback. Each run ended with safe eject, physical data cable
removal, reset to running stock with debug disabled and SWD preflight.
Local scripts and captures in `.session/mixed970`. No flashing or
physical drive operations. No production image changes.

## Fresh FAT identifiers, indexing and binding after reconnect

2026-12-22 UTC · M1 #29 · MW-USB-02, T-USB-02, MW-SEC-01 · ADR-002,
ADR-004. Private SRAM-only probes on the same Windows host and USB
port, based on `7702070` plus local instrumentation. No physical drives.

### Fresh serials on writable generic storage

Image 7,420 bytes, emulated stack 1,272 bytes, SHA-256
`3e21093249052e14f911f959c27754ace6420cf08d3ece1d59468ffa2449b4fc`.
Repeat the writable pair above with only FAT boot bytes 39–42 changed
to new little-endian volume serials 0x4D5736A1 and 0x4D57EDA2. Same
BPB layouts, labels, initial FATs, PROBE.TXT, USB and role identities,
26 sector slots per role. No drive-letter override in this trial.

Windows confirmed the new serials on H: (360K) and I: (ED), both
Healthy/OK with dirty flags clear before controlled file creation.
No operator warning. Even before test file creation the controller
observed 18 write commands and 37 sector stores, 12/13 occupied
slots. The same two exclusive 27-byte writes, flush and readback
passed. Before eject, both volumes remained healthy, 32 cumulative
write commands, 103 stores and 13/14 slots used. Both FAT copies
agreed per volume and boot byte 37 was zero at both samples.
A normal eject failed (23, veto type 0), with a corresponding
SearchIndexer.exe event 225. A bounded normal retry succeeded (47
after eject) with Windows Search still running.

After physical same-port USB reconnect with power maintained both
volumes remained healthy, clean and warning-free. H/I, both initial
files, both new files and all 14 letterless diagnostic hashes matched.
Two samples separated by a 30-second wait showed the same 456 reads
(6,090 blocks), 32 writes and 103 stores. No OUT reject or full store.
SearchIndexer again blocked the first eject. A normal retry succeeded
without service changes. No data traffic in that interval did not
guarantee release. The helper revalidated identity on each attempt.

The scan warning did not reproduce. A single fresh pair cannot
separate prior host state, serial reuse and timing. Retain the original
failure and test repeated clean builds with reused versus fresh serials
before adopting an identity change. Prefer a bounded normal retry with
identity validation. Keep a persistent veto visible, wait for release
and never infer safe removal from inactivity alone.

### Driver choice across enumeration with changed media

Image 7,000 bytes, emulated stack 1,264 bytes, SHA-256
`468d496e83af68cea42403a77a0221011e7663c75d57edc754bc22e04d6d2a19`.
Read-only, same USB and role identities, one current descriptor.
LUN 0 keeps the synthetic 360K inquiry name as capacity changes.
LUN 1 is a fixed 1.2M control with its own FAT serial and CTRL marker.
Use the model string to track the logical device and the contents of
PROBE.TXT to track its medium. Neither the name nor geometry alone
identifies both. Power remains on through each data disconnect.

| Observation | LUN 0 | LUN 1 |
|---|---|---|
| Initial enumeration | H: disk, 360K | A: sfloppy, CTRL |
| Change to 1.2M in place | H: disk, 1200 | A: sfloppy, CTRL |
| Reconnect at 1.2M | A: sfloppy, 1200 | B: sfloppy, CTRL |
| Change to 360K in place | A: sfloppy, file unavailable | B: sfloppy, CTRL |
| Reconnect at 360K | H: disk, 360K | B: sfloppy, CTRL |

Both roles' recorded PnP classification chains returned to their
initial values. LUN 0 went GenDisk → GenSFloppy → GenDisk at USB
enumerations. LUN 1 retained its classification throughout, yet its
letter changed and stayed B: even with A: free. The final logical
drive list and file reads confirmed B/H. No letter override. In-place
360K under sfloppy still returned error 1785 for both geometry queries
despite correct BPB and final sector. Two swaps, two change attentions,
three USB configurations, 581 completed reads at last sample. All
14 letterless diagnostic hashes passed on the last connection.
All three normal safe ejections succeeded on the first attempt.

**Implications for T-USB-02.** Track mechanism roles independently of
host letters. A USB reconnect with different media can reclassify the
device and change a sibling's letter. A role identifier alone cannot
guarantee A/B on this host. Do not automate reconnects around live
volumes. Retain the separate evaluation of generic presentation as a
policy decision. No evidence here of cross-host or reboot persistence.

Both probes passed ARM emulation, 16 loader mock checks each, SWD
readback and stock preflight after safe eject, physical disconnect
and reset. Local scripts and private captures in `.session/rebind990`.
No service changes, repair, flash writes or physical drive operations.
No production build impact.

## Per-drive presentation on Windows 11

M1 #29, MW-USB-02 / T-USB-02, MW-SEC-01, ADR-002/004. Compare
64daf50 with the initial [changed-media control](#fresh-fat-identifiers-indexing-and-binding-after-reconnect).
Keep LUN 0 at 360 KB and LUN 1 at 1.2 MB with identical synthetic sectors,
controller, product strings, role IDs and letterless diagnostic sibling.
Windows 11 build 26300, same port. No drive-letter overrides.

The host parser validated schema 1 settings, then embedded the resulting
drive values into private read-only SRAM images. Use the target
DriveAttachment path for the two drives' transparent SCSI READ FORMAT
CAPACITIES (23h). Fix the initial medium per role for the attachment.
The query changes neither READ CAPACITY nor write protection. Diagnostic
storage uses its existing responder. This measures a command policy.
It does not exercise on-device INI activation, persistence or a shipping image.

| Presentation, LUN 0 / 1 | 360 KB | 1.2 MB | 23h queries (max reply bytes), LUN 0 / 1 |
|---|---|---|---|
| Prior capacity control | H: disk | A: sfloppy | Both reported actual capacity |
| Floppy / Generic | H: disk | I: disk | 1 (12) / 3 (0) |
| Auto / Auto | H: disk | B: sfloppy | 3 (0) / 9 (12) |

**Host evidence.** The 360 KB device retained
`USBSTOR\DiskMW_TEST_SYNTHETIC_360K__0001` and GenDisk throughout.
The 1.2 MB control changed to `USBSTOR\DiskMW_TEST_SYNTHETIC_1.2M__0001`
and GenDisk with Generic. Auto restored
`USBSTOR\SFloppyMW_TEST_SYNTHETIC_1.2M__0001` and GenSFloppy.
The recorded class, driver and ID chains matched the earlier control
under Auto, including the USBSTOR and usbccgp parents. A: was absent
from the Auto drive list. Driver selection and letter selection remain
separate. These captures do not independently verify Windows VPD serial use.

Generic returned removable geometry (type 11, one head and one sector
per cylinder, 512 bytes per block). Supported geometry returned error 50
and direct read handles returned error 5. Both FAT file reads succeeded.
Under Auto the floppy reported 80 cylinders, type 17, two heads and
15 sectors per track for both current and supported geometry. Its boot
sector reported 2,400 blocks and signature 55AA. The last sector read as
512 zero bytes. Each trial read the two distinct PROBE.TXT markers,
COM5 enumerated, and the read-only 4 MiB GPT diagnostic disk stayed
letterless with all 14 hashes and both hidden system assets verified.

**Reproduction and limits.** Private inputs and captures under
`.session/policy1005`. Run build.py from the repository root in the
isolated bench environment and compare.py from the capture directory.
The pair and Auto images occupied 7,952 and 7,988 of 8,192 image bytes
respectively, with a simulated stack peak of 1,264 bytes each. Thumb
emulation checked failed 23h residue and sense plus unchanged capacity.
Both passed 16 loader simulations, upload readback, normal Windows eject,
physical disconnect, reset and stock SWD preflight. At the last samples
260/260 and 230/230 reads had completed with zero OUT rejects. No service
change, flash write or physical drive access. No production footprint claim.

These observations support Generic on a normally recognized geometry
and Auto for this pair on one host. Keep Floppy as the default. No
guarantee for other hosts, empty drives, 2.88 MB Auto, or persistent letters.
Keep T-USB-02 open for the remaining identity and qualification review.

## Auto on an empty drive and ED media

M1 #29 · MW-USB-02 / T-USB-02 amendment 1 · MW-SEC-01. Private
read-only fixture on 28c17d4. Repeat the per-drive experiment with
Auto on both roles. LUN 0 starts empty with the 1.2 MB drive profile.
The private adapter supplies a no-medium descriptor (code 3) and
NOT READY / medium absent until insertion. LUN 1 starts with 2.88 MB
(5,760 sectors). Keep the same letterless diagnostic sibling. At attach,
Auto uses Floppy for the empty drive and Generic for ED. No forced
disconnect, letter override, flash write or physical drive access.

The bench controller accepts a bounded synthetic insertion or removal
only while its bulk path is idle. A transition changes LUN 0 alone and
queues medium change UNIT ATTENTION. ARM emulation checked absence,
insertion, removal, reset, write rejection, all three VPD page 80h
responses, the real ED capacity and the failed optional format query.
Private SRAM image 8,000 of 8,192 bytes, simulated stack peak 1,264 bytes.
All 16 loader checks passed. Fingerprint the three distinct role serials
together and count full serial replies independently of Windows PnP IDs.
Keep raw captures private in .session/policy1005/ed. Build with ed.py in
the parent directory from the repository root. No production size change.

### Initial enumeration and media change

On Windows 11 build 26300, the empty drive bound to Microsoft sfloppy
10.0.26100.10068 on A:. Current geometry returned error 21 while the
supported geometry was 80 cylinders, type 17, two heads, 15 sectors
per track and 512 bytes per sector. The ED sibling used disk
10.0.26100.9974 on H: with 2,949,120 bytes, type 11 and the correct
2880 marker. Its supported geometry query returned error 50. Treat
this as working generic FAT read access, not native ED floppy support.

Insertion produced the expected 1.2 MB current geometry, 2,400-block
boot sector with 55AA signature, zero-filled final sector and 1200
marker. Removal restored error 21. The two changes produced two
UNIT ATTENTION responses, no additional bus reset and no configuration
change. H: still read correctly. All three role fingerprints together,
Windows instance and container IDs, driver versions and full identity
chains stayed stable. The letterless diagnostic volume matched all 14
hashes in each state. Snapshot after removal: 223/223 reads completed.

### Same-port comparisons

With the synthetic drive empty, safely eject the whole controller, cycle
only the verified GW port, then repeat safe eject and physically disconnect
and reconnect the data cable on that port. Leave SWD and external power
unchanged. Compare all three devices against the initial observation using
review.py and the schema-1 comparator. Keep raw identifiers local.

| Capture | Windows drive view | USB resets / configurations | Full VPD 80h replies per role | Completed reads |
|---|---|---|---|---|
| First | A: empty, H: ED | 2 / 1 | 1 | 212 |
| Inserted | A: 1.2 MB, H: ED | 2 / 1 | 1 | 223 |
| Removed | A: empty, H: ED | 2 / 1 | 1 | 223 |
| Software cycle | A: empty, H: ED | 4 / 2 | 2 | 435 |
| Physical reconnect | A: empty, H: ED | 6 / 3 | 3 | 645 |
| Reinserted | A: 1.2 MB, H: ED | 6 / 3 | 3 | 656 |

Counts are cumulative samples. The firmware counted complete 28-byte
responses prepared for the endpoint, without tracing Windows' internal
use of those values. Each enumeration added one per role. The aggregate
fingerprint of the three distinct serials matched. The device instances,
containers, driver versions and collected chain fields matched as well.

| Role | First Windows hardware ID | Compatible token |
|---|---|---|
| Empty-capable drive | `USBSTOR\SFloppyMW_TEST_SYNTHETIC_1.2M__0001` | GenSFloppy |
| ED drive | `USBSTOR\DiskMW_TEST_SYNTHETIC_2.88M_0001` | GenDisk |
| Diagnostics | `USBSTOR\DiskMW_TEST_DIAGNOSTIC_RAM__0001` | GenDisk |

All six snapshots retained the expected 2.88 MB file, 14 matching
diagnostic file hashes and both protected assets. Reinsertion read
the 1.2 MB marker and both boundary sectors again. The final observation
had three changes, three attention responses, 656/656 completed reads
and no rejected OUT transactions. Three normal safe ejections succeeded.
After final disconnect the image matched, reset returned to stock and
independent SWD preflight passed. No change to host services or power.

### T-USB-02 acceptance review

- **Observed on one host.** Stable controller and LUN evidence under
  same-port reconnect and software port cycle. The latter includes USB
  resets and re-enumeration. It is not an isolated reset or a power cycle.
  The comparisons share captures, so these are pair results only.
- **Letter and format evidence.** The [occupied-letter test](#occupied-a-and-b-on-windows)
  preserved existing assignments. [Dual synthetic full formats](#dual-synthetic-full-formats-and-port-cycle)
  cover 1.44 MB and 720 KB. [Capacity replay](#dual-capacity-trace-and-corrected-replay)
  addresses the earlier capacity error. No new format was attempted here.
- **Keep open.** 360 KB and ED have generic access only in the tested
  fallback cases. No native format or A:/B: guarantee for those media.
  The full comparison series still needs separate reset, Windows restart
  and suspend/resume observations with independently timed captures.
  Host restart and sleep interrupt the bench and require owner coordination.
  Keep the private test identity separate from any authorized public ID.
  Separate configuration activation (#28), actual media and production
  driver qualification from this experiment.

## Windows 1.2 MB full format and identity series

2026-12-22 · #29 · MW-USB-02 / T-USB-02 · ADR-002, ADR-004.
Local private artifacts in `.session/matrix1053`. Windows 11 build 26300,
externally powered V4.1, drives disconnected, shared 1209:0001 in SRAM
only. No public identifier or physical format qualification.

### Writable 1.2 MB control

Reproduce with the corrected two-overlay fixture. Use Synthetic1200
(2400 sectors, 15 per track) and Synthetic720 (1440, 9), independent
per-drive bounds and track widths, two heads and 80 cylinders. Image
`ace064c60bc519fd96d9d6d7f94276bd525371c8b50afb72121fc525068d9aaf`
used 8092 of 8192 loader bytes. ARM emulation and 16 loader mock checks
passed. Confirm both volume GUIDs against their exact private device
interfaces, sfloppy bindings, geometry and emulated boot bytes before
formatting only the disposable 1200 GUID. A type-1 guard initially
stopped before writing. Windows again reported type 17.

- Normal format could not lock A:. With specific dismount approval,
  full FAT format with label MWDUALA returned exit 4. The controller
  counted 160 FORMATs, zero OUT rejects and zero pool-full events.
  Windows failed to return volume information afterward.
- The raw 1,228,800-byte result had 512 root entries, seven sectors
  per FAT, 2353 data clusters, a root label and matching FATs. Offset
  21 of the boot sector and offsets 512 and 4096 all held 00 where the
  working image had F9. The 737,280-byte B: image matched byte for byte.
  An explicit 80-track, 15-sector retry returned unsupported parameters
  and exit 4 with the count still at 160.
- **Failed.** No mounted-file round trip. Distinguish the bytes read
  back from the bytes submitted by Windows. Capture the three incoming
  sectors before overlay storage on replay to localize the discrepancy.
  Never silently patch host writes. Preserve the original image for
  offline comparison. Normal ejection succeeded on retry.

### Power-state boundary

The private polling loop handles RESET and completed transactions. It
has no explicit SUSP/WKUP policy. The inherited AT32F4 driver logs WKUP
and processes RESET. A host can [selectively suspend](https://learn.microsoft.com/en-us/windows-hardware/drivers/usbcon/usb-selective-suspend)
one device. Bus silence alone cannot identify PC sleep or restart.
Keep the independent supply on so a host event does not also erase the
test image. Loss of GW power boots stock and invalidates the pair.
Check the host event log and USB reset counters independently.

Before physical-drive tests exercise suspend during a command, delayed
completion, wake with and without reset, and disconnect. Check motor
and write gating, ownership, bounded cancellation, stale callback
rejection and accurate partial-write status. Verify MW-DRV-03 POST
behavior across ordinary resume and bus reset. Read-only identity
continuity alone cannot demonstrate those properties.

### Alternative subclass review

[USB-IF MSC overview §§2–3 and tables 1–2](https://usb.org/sites/default/files/Mass_Storage_Specification_Overview_v1.4_2-19-2010.pdf)
defines the command set separately from the transport. The subclass
does not guarantee a Windows leaf driver or any letter. Compare the
[Microsoft USBSTOR identifiers](https://learn.microsoft.com/en-us/windows-hardware/drivers/install/identifiers-generated-by-usbstor-sys)
with the installed build's usbstor.inf generic entries.

| MSC / subclass / transport (hex) | Windows 11 build 26300 | Assessment |
|---|---|---|
| 08/06/50 | USBSTOR_BULK match and live evidence | Retain SCSI transparent BOT as control. Separate 1.2 MB read support from the format failure. |
| 08/04/50 | No generic match in usbstor.inf | UFI merits a separate read-only binding experiment. Check driver selection first. Avoid a forced INF or driver replacement. |
| 08/05/50 | USBSTOR_BULK match | USB-IF lists former SFF-8070i as obsolete. Historical comparison only. |

The latter two are desk assessments. For any live comparison hold the
host, port, LUN order, media and inquiry data constant. Capture selected
INF, command framing and lengths, sense, format capacities, geometry,
letters and diagnostic visibility. Check for cached binding. A descriptor
change alone cannot establish command-set compliance. Keep CBI separate
because it changes transport and USB-IF discourages new designs.

### Independent read-only captures

After confirmed stock recovery use the unchanged letterless three-LUN
fixture SHA-256 `a789cb368ba4642ee52a300256f8a04f5986b48a99ff20c6e25d50ab78507ec7`.
Emulation, 16 loader mock checks and SWD readback passed. Measure all
three roles independently on the same host port. Check A: 2880 blocks
(type 2), B: 1440 (type 5), both boot and last sectors, and letterless
MOUNTWEAZLE with 14 file hashes and two hidden protected assets.

| Event | USB resets before → after | Configurations | Three-role comparison |
|---|---|---|---|
| Safe eject and physical reconnect | 2 → 4 | 1 → 2 | Passed |
| Safe eject and verified single-port cycle | 4 → 6 | 2 → 3 | Passed |
| Windows S3 sleep and wake | 6 → 6 | 3 → 3 | Passed |
| Windows restart with GW power maintained | 6 → 11 | 3 → 6 | Passed |

The reset folder measures bus resets during a port cycle, including
re-enumeration. Keep isolated reset behavior open. Neither event reused
the other's baseline. Windows used GenSFloppy for both floppy interfaces
and GenDisk for diagnostics.

Windows logged Kernel-Power 42/107 and the same host boot time across
sleep. Kernel-General 13/12 and a new boot time confirmed the separate
restart. The debugger sessions were closed before each event. All
24 original reports passed the series check (12 role/event comparisons,
zero flagged). All eight samples matched the geometries, boot and final
sectors, A:/B: mapping, diagnostic hashes and attributes above. The host
retained the same hardware and compatible IDs and driver bindings.

The last read-only observation had 806 completed READ(10) commands out
of 806 and 9547 requested blocks. One OUT rejection appeared between
the restart samples. This counter includes 31-byte OUT-direction wrappers
that the fixture refuses, including write-protected data and invalid
wrappers. It records neither opcode nor LUN. Keep the cause unresolved.

Final safe eject and physical disconnect succeeded. SWD confirmed the
return to the stock vector table, running core and disabled debug.
Independent stock preflight passed after each fixture.

## Offline replay of the 1.2 MB format and rejected OUT controls

2026-12-23 UTC, development base `f0b32da`, #24 and #29, T-USB-01/02.
The earlier Windows results remain unresolved. No Windows commands,
physical drives, SWD or board changes were involved in this replay.

- The private ARM experiment above (SHA-256 starting `ace064c6`) used a
  separate volatile overlay. Checked the original binary hash, emulated
  all 160 track formats, then wrote and read LBAs 0, 1, 8 and 15 from
  each saved image through BOT. Each read matched. The three descriptor
  positions preserved F9 in the original and 00 in the failed format.
  For each input and descriptor sector, abort a replacement after 0,
  64, …, 448 bytes. All 48 interruptions retained the prior sector.
  The second synthetic drive's boot sector stayed unchanged.
- Separately, the original overlay source rebuilt on the host reproduced
  all 2,400 sectors of each snapshot from a fresh format and replay of
  non-fill sectors. Snapshot SHA-256 values were
  `beedbc1f89aeecf8e834707ac9565b04e710bae1ff07e3e81b62b391ac19bf3c`
  before and
  `1e9fb521f5766e56870426f17f618ecf7d7b01144b0cebd1a4290aef0592eca5`
  after. This reconstructs final contents only. The original Windows
  request stream and write order are unknown.
- The current [RAM command regression](../../../mountweazle/crates/core/tests/commands/floppy.rs)
  checks independent BPB and FAT markers on both writable profiles
  (720 KB and 1.44 MB), with SCSI and UFI. The existing refusal of
  1.2 MB in this writer remains intentional. The private overlay has
  different capabilities.

### Next live comparisons, private synthetic media only

Two offline builds fit the original 8,192-byte private loader. Each
passed its ARM simulation and 16 mock loader scenarios. The simulated
register access bounds match each new image's exact extent. No live
readback, timing or driver result follows from these checks.

| Fixture | Bytes | SHA-256 |
|---|---:|---|
| 1.2 MB marker probe | 7,960 | `43cc198050c218596b31d3305a3d8dd32e6a2ffcb8159b53f639b8a8492f4fd0` |
| Three read-only LUNs | 6,244 | `3f87a2072ba19c8f55539da7a16d6f796938feb616b595a3026b5987a5ca5a44` |

1. On approval, repeat the previously qualified isolated 1.2 MB trial.
   Replace the retired capacity trace with first byte, last byte and a
   saturating count immediately before overlay submission for the three
   marker positions only. Compare with the raw result, CSW, stored and
   full counters. Simulation reported F9 then 00 per position
   (two observations total). A failed submit is not a committed sector.
   Do not patch the media byte or permit host repair.
2. For the three-LUN control, retain reset count, LUN, CDB length,
   opcode and transfer length for the first 16 rejected OUT wrappers.
   The synthetic WRITE(10) refusals recorded the expected three distinct
   LUNs and lengths. No file payload was retained. Invalid wrappers can
   contain meaningless header fields. A future capture cannot establish
   the cause of the historical rejection without matching evidence.

Both controls use the previous shared interface and private test identity.
They cannot establish split-interface binding. Keep private images and
host-specific captures outside Git. Require fresh isolation, stock and
identity checks, normal eject and verified stock recovery for each trial.

## Windows marker replay on the private shared interface (#24, #29)

The 7,960-byte probe above ran from SRAM with the physical drives
disconnected. Windows bound both synthetic disks to sfloppy. Check the
exact composite parent, device interfaces, volume GUIDs, geometry and
initial FATs before targeting the disposable 1.2 MB volume. Both boot
sectors matched the prior controls. Windows had already written metadata
and submitted both A FAT markers twice before the format attempt.

Normal locking failed with zero FORMAT commands. With explicit approval
to dismount only that verified GUID, full FAT format returned exit 4 after
160 FORMATs on A and zero on B. The trace samples the assembled sector
immediately before overlay submission. Counts include initial host writes.

| A byte offset | First | Last | Samples | Raw after format |
|---|---|---|---:|---|
| 21 | 00 | 00 | 2 | 00 |
| 512 | F9 | 00 | 3 | 00 |
| 4096 | F9 | 00 | 3 | 00 |

Both FAT copies agreed. The boot signature remained 55 AA. All 737,280
bytes of B matched the same-session baseline. Stored sectors increased
from 34 to 83 across the attempt, with zero full events and zero OUT
rejects. Normal eject succeeded on retry.

**1.2 MB formatting remains failed.** The final zeros were present before
overlay storage. The trace cannot distinguish host generation from a
change earlier in USB reception or sector assembly. Compare with an
independent host-side transfer capture before attributing cause. No
repair or marker substitution was performed.

## Windows restart with rejected OUT tracing (#24, #29)

On 2026-12-23 UTC at development revision `5d7bb5f`, the pinned
6,244-byte read-only control ran after stock restoration and preflight.
The V4.1 remained externally powered with drives disconnected and probe
sessions closed across one normal Windows restart.

| Sample | USB resets | Configurations | READ(10) / read CSWs | OUT rejects |
|---|---:|---:|---:|---:|
| Before restart | 2 | 1 | 131 / 131 | 0 |
| First sample after restart | 7 | 4 | 573 / 573 | 1 |
| After file verification | 7 | 4 | 590 / 590 | 1 |

A (1.44 MB), B (720 KB) and letterless MOUNTWEAZLE retained identical
Windows identity observations. Boot geometry and last-sector reads passed
on both floppies. All 14 diagnostic file hashes and both hidden assets
matched. Normal eject passed on the first attempt. Both trials ended
with complete image comparison, reset to stock and a separate passing
SWD preflight. The first recovery helper initially expected the older
image and stopped before halt. Re-pinning the image and digest for each
helper preserved full readback checks.

The only rejection recorded reset count 5, LUN 2 (diagnostics), CDB
length 12, opcode A1h and a 512-byte OUT request. The event records a
31-byte wrapper with the direction bit clear and a rejection result.
The [T10 pass-through proposal, table 1](https://www.t10.org/ftp/t10/document.04/04-262r8.pdf#page=5)
lists A1h for ATA PASS-THROUGH (12). This is a possible interpretation.
The trace omits wrapper validity, the remaining CDB, payload and issuer.
It cannot establish an ATA operation, attribute the earlier rejection,
or distinguish shutdown from startup. Preserve refusal of unsupported
requests. Separate malformed wrappers from valid unsupported commands
in the next trace. No split-interface or physical media claim follows.

## T-USB-02 evidence disposition · 2026-12-23 UTC

**Recommend accepting the shared-interface experiment under amendment 1.**
The observed device and LUN identities, inbox driver selections, available
and occupied letters, reconnects, port cycle, S3 and Windows restart cover
the requested observations on this Windows 11 host. See the [independent
comparisons](#independent-read-only-captures), [dual formats](#dual-synthetic-full-formats-and-port-cycle)
and [1.2 MB replay](#windows-marker-replay-on-the-private-shared-interface-24-29).
Driver tables provide context. The direct observations support the finding.
A reference drive is optional.

The formatting result is qualified by geometry. Keep the 1.2 MB failure
visible, with generic access only for the tested 360 KB and ED fallback.
The experiment establishes neither universal drive letters nor universal
format support. Track isolated reset under transport recovery, retain the
diagnostic prerequisite on #29 and repeat binding on the split topology
before selecting a default. This assessment does not close an issue,
ratify a new criterion or authorize physical formatting.
