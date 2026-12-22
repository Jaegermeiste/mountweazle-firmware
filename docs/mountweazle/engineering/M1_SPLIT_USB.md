# Independent floppy and diagnostics interfaces

M1 experiment for #24, #26, #28 and #29. MW-USB-01/02/03, MW-DIAG-01,
MW-CFG-01/02, MW-SEC-01, T-USB-02, ADR-002/004/011. Owner requested
the split and excluded SFF-8070i. No baseline or ADR changes.

## Attachment and ownership

The [Rust core](../../../mountweazle/crates/core/src/split_usb.rs) freezes
the descriptor, subclass and initial presentation policy at safe attachment.
Use one owner through resets. Preserve the single-interface control for
comparison. The [prior Windows evidence](M1_DIRECT_IDENTITY.md) covers
that control only. Flux, bootloader and public identifiers are unchanged.

| Interface | Function | Addresses | Logical PMA offsets in bytes |
|---|---|---|---|
| Shared | EP0 control | 00 / 80 | 64 and 128 |
| 0 | CDC interrupt | 81 | 192 (16 bytes) |
| 1 | CDC bulk | 02 / 83 | 208 and 272 |
| 2 | Floppy BOT | 84 / 05 | 336 and 400 |
| 3 | Diagnostic BOT | 86 / 07 | 464 and 528 |

Reserve the first 64 bytes for eight BTABLE entries. All other banks
except notifications use 64 bytes each, single buffered, even offsets,
RX count 0x8400. Full layout requires 592 bytes, exceeding 512 by 80.
768/1024/1280 leave 176/432/688 bytes. All eight registers are occupied.
Without diagnostic storage the layout uses 464 bytes. Reject insufficient
capacity before activation. The C layout test checks the exact boundary.
The caller must establish the actual usable PMA and hardware configuration.

A and B share interface 2. A single configured drive takes LUN 0 even
when it is B. Interface 3 has its own LUN 0, always transparent SCSI,
with fixed diagnostic storage and its own letter policy. CDC remains
available with storage disabled. Use the existing diagnostic-only plan
for zero drives. Route commands, sense, completions and clear-halt by
interface and role. Serialize EP0. Class resets drain the affected BOT
channel. Bus reset waits for all enabled channels before reuse.
Keep independent packet tickets and command status. Separate pipes
confer no additional authority to access physical drives.

## Command sets and transports

[USB-IF class codes](https://usb.org/sites/default/files/Mass_Storage_Specification_Overview_v1.4_2-19-2010.pdf)
distinguish subclass from transport. Transparent SCSI (06) remains the
default. Experimental UFI (04) accepts 12-byte CDBs on synthetic 720 KB
and 1.44 MB media. The read-only planner recognizes ten of the 19
[UFI 1.0 §3](https://www.usb.org/sites/default/files/usbmass-ufi10.pdf#page=11)
commands including TEST UNIT READY, REQUEST SENSE, INQUIRY, READ FORMAT
CAPACITIES, READ CAPACITY, READ and WRITE (10/12), MODE SENSE (10).
Nonempty writes fail protected. Shared operations still need command-set
specific framing, fields and replies. No full UFI claim. SFF-8070i (05)
is obsolete and explicitly rejected.

* BOT (50) uses a command wrapper, optional data and status wrapper.
  Each interface serializes commands. Two interfaces allow independent
  progress if the foreground scheduler services both. Keep BOT fixed.
* CB and CBI require ADSC control requests and different completion,
  recovery and LUN handling. CBI also needs an interrupt pipe.
* UAS (62) uses command, status and two data pipes, tags, queues and
  task management. Replacing only floppy BOT adds two pipes. The present
  one-register-per-direction allocation cannot fit them. Pairing
  directions would require a new allocator and driver. Windows documents
  High Speed and SuperSpeed paths. Full Speed binding remains unproven.
  No demonstrated floppy benefit warrants that work.
  See [Microsoft USB FAQ](https://learn.microsoft.com/en-us/windows-hardware/drivers/usbcon/usb-faq--introductory-level)
  and [T10 UAS proposal](https://www.t10.org/ftp/t10/document.08/08-281r1.pdf).

## Local evidence and limits

Rust check, coverage and branch gates passed. Seven split tests exercised
188/188 lines and 40/40 branches. GCC and Clang passed the allocator test.
Thumb release type sizes from arm-none-eabi-nm on size_of arrays were
428 bytes for Split versus 296 for Composite plus Transport (+132).
Reserve another 280 bytes for a retained Attachment. These figures exclude
buffers owned by callers, media, queues and stack. The retained-service
ARM link and emulator suite passed with 168 bytes free in the tightest
48 KiB debug comparison. That suite exercises the settings change but
does not retain the entire split device. Integrated flash and stack remain open.

## Split packet banks, 2026-12-22

Local probe for #24, #25 and #29 against development base `32ba68b`.
MW-USB-01/02/03, MW-SCSI-01, MW-SEC-01, T-USB-01/02 and the ADRs above.
Reviewed the cached AT32F403A RM 2.06 ch. 24, USB 2.0 §9.4.1 and
Bulk-Only Transport 1.0 §§3, 5.3.4 and 6. Keep the shared path as a control.

The [C planner](../../../mountweazle/probes/usb-pma/bulk_copy.c) checks
all nine active buffer addresses before each split storage operation.
The last bank occupies logical bytes 528–591. Reject the 512-byte layout,
short extents, aliases and invalid counts on arm. The
[Rust bridge](../../../mountweazle/probes/usb-pma/split_banks.rs) uses
296 spaced words to model 592 logical bytes. This is a host representation,
not an extra SRAM allocation on the target. Live integration must verify
expanded capacity, table base, configuration and stopped bank ownership,
serialize reset against each turn and drain if any plan fails. CDC still
uses the original bank checks. A successful copy cannot retire a ticket.

- `mountweazle/quality/host.sh check` and `sanitize` passed. GCC and
  Clang exercised lengths 0–64, both bank pairs, descriptor corruption
  and all 65,536 register values × four endpoints × three actions.
- `python3 mountweazle/probes/journal-sram/probe_window.py --emulate`
  passed. Its **host** recovery suite passed 12 tests. The
  [split tests](../../../mountweazle/probes/usb-pma/split_recovery.rs)
  interleave both INQUIRY responses, distinct status tags and CDC STATUS
  for 32 rounds each with SCSI and UFI floppy commands. A diagnostic
  reset allows the floppy completion during drain and rejects the late
  ticket. A notification bank alias prevents staging without mutation.
  Fixed turns demonstrate progress only under this simulated schedule.
  They do not validate interrupt fairness or the full UFI command set.
- `mountweazle/quality/rust.sh` check, coverage and nightly branches passed.
  The existing retained ARM service builds still measure 64,660/66,268
  flash bytes and 21,856/21,984 static SRAM bytes (production/debug).
  Those emulations omit the split path.
- Cortex-M4 Thumb GCC `-Os -ffunction-sections -fdata-sections -fstack-usage`
  on `bulk_copy.c` measured 494 → 856 text bytes, zero data/BSS and
  16/24/16-byte individual stage/read/plan frames. A local no_std Thumb
  link check retaining both Rust channel specializations and the three C
  entries passed. Neither measurement gives total integrated flash or
  stack cost.

## Next qualification

Retain both channels in one Thumb fixture. Drive the register plans and
ACKs from a bounded foreground loop, inject interrupts and reset under
CDC load, measure flash and stack, then emulate before an SRAM trial.
Compare SCSI and UFI driver selection, reconnect,
sleep, restart, diagnostics access and recovery on the same host. Capture
the selected INF and CDB lengths. Stop on missing binding. No forced driver
installation. Keep the previous identity results separate and the 1.2 MB
format failure open.
