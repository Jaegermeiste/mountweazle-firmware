# M1 asynchronous storage, USB reset and logical identity

2026-12-15 · Local work on development base `582c48afe1016d1b16d6ae743fa7bb85ef4b3eb8`.
[Previous measurements](M1_OFFLINE_RECOVERY.md) · [M1 exit gate](https://github.com/Jaegermeiste/mountweazle-firmware/issues/11).
No device was opened. All observations below are host tests or disposable links.

## Ownership and reset contract

Issues #24–28. MW-ENG-03, MW-ENG-06, MW-USB-01/03, MW-DIAG-01/03/04,
MW-LOG-02, MW-CFG-01/02, MW-SEC-01. ADR-003/004/011/012/015/018.

1. Initialize the upper window once. Claim it from serialized foreground code
   before handing out any references. Keep the [C owner](../../../mountweazle/probes/journal-sram/upper.c)
   alive across USB resets. Retain the nonzero ticket from submission.
   The guarded stock floppy dispatcher cannot start new work while held.
2. An interrupt may queue a copied ticket. Only the foreground owner processes
   it. Notification cannot release SRAM or authorize persistence. Cancel on
   reset or deadline. Even a prior notification cannot override cancellation.
3. Stop submissions, quiesce every user, drain pending interrupt sources and
   check the controller again. The probe checks DMA clocks, all seven DMA1
   channel enables, flash busy and floppy inactivity inside the interrupt mask.
   Release requires that check plus the caller's drain confirmation. Cancellation
   discards the result. Missing proof leaves the region unavailable.
4. Use a persistent [slot](../../../mountweazle/crates/core/src/completion.rs)
   per source. Endpoint tickets are typed by address. Reject old, busy,
   duplicate and cancelled completions. Exhaustion fails closed without wrap.
   Only the serialized owner may supply a fresh drain observation. Never feed
   an asynchronously cached idle flag or rebuild a counter on USB reset.
5. For the [storage commit](../../../mountweazle/crates/core/src/persistence.rs),
   retain the prepared image and controller through body and marker. Compare
   the complete independent readback of the correct destination at each step.
   A late marker can be durable after cancellation. Rescan before planning
   another operation. Do not acknowledge or replay the abandoned request.

The C owner is an outer exclusion mechanism. The Rust slots distinguish
individual submissions within the platform's lifetime. The harness exercises
these boundaries separately. The live IRQ queue, physical controller drain,
timeouts for the final adapter, and cold-start peripheral cleanup still need
integration and on-board evidence. Never retain an unowned Rust pointer in
an interrupt. The flash backend must own its asynchronous data. No automatic
reenable follows a timeout.

## Evidence

- The C gate ran 65,536 length-eight event sequences up to first release
  and checked reacquisition against stale tickets. The exact C adapter also
  ran with register doubles, including interrupt context, repeated setup,
  each active channel, unexpected clocks, busy flash, blocked release and
  cancellation. Both passed AddressSanitizer and UndefinedBehaviorSanitizer.
- The journal's independent epoch model agreed with the shared slot across
  interrupted erase, body and marker cuts, writer restart and delayed delivery.
  A cancelled diagnostic marker on index zero could not authorize a settings
  body or marker on the same controller. Readback errors and wrong slots
  produced no verified completion.
- Identically reissued BOT commands rejected prior OUT, data IN and CSW
  callbacks. A class reset cancelled BOT while an independent CDC response
  remained valid. A CDC reset rejected old input and acknowledgements.
  A recovery request requires its response to finish before handoff.
- UFI tests covered 12-byte INQUIRY, TEST UNIT READY, REQUEST SENSE, capacities
  and synthetic reads. Repeated REQUEST SENSE retained ordinary command sense
  until replacement. Unit attention and the full mode/format command set are
  outstanding. Verified cached USB-IF UFI 1.0 §§4.2, 4.9–11, 4.16, BOT 1.0
  §§3, 5.3, 6 and Artery RM 2.06 memory map against the [manifest](../REFERENCES.md).
  Register definitions came from the pinned AT32 application at `e6396e9`.

## Owner decision on synthetic logical identity

Issues #25 and #29, MW-USB-02/05, MW-SCSI-01, EXP-05/06.
The owner approved role-specific digests for synthetic tests. Compute the
first 12 bytes of SHA-256 over ASCII `MountWeazle/lun-role/`, one role byte
(`A`, `B` or `D` for diagnostics), ASCII `/v1`, a zero byte and three
little-endian factory UID words in address order. Reject all-zero and
all-ones input. Keep the existing MWBK domain unchanged. The role follows
the logical drive across media, attachment order, configuration and erase.
A board replacement changes it. The identifier is linkable and provides
neither secrecy nor authentication. Keep real identifiers out of shared logs.

The transparent-SCSI fixture experiments with supported pages 00 and 80
and 24 lowercase hexadecimal characters on page 80. Compare the
[Linux v6.12 target implementation](https://github.com/torvalds/linux/blob/v6.12/drivers/target/target_core_spc.c#L140-L157).
The cached SPC draft was unavailable. Treat this as an interoperability
candidate. UFI rejects EVPD. No device serial or native VID/PID was assigned.

Three independent Python hashlib vectors using UID bytes 00 through 0b
matched, as did the earlier backup vectors. All 3,072 role IDs across 1,024
synthetic boards were distinct in this sample. Three RAM LUNs returned the
same per-role values on two cold constructions. This cannot prove universal
uniqueness, Windows identity selection, drive letters or driver binding.

## Measured resource budget

| Retained services, bytes | Production | Debug |
|---|---:|---:|
| Optimized flash / 49,152 | 41,784 | 43,392 |
| Flash change since 582c48a | +1,912 | +1,912 |
| Remaining flash | 7,368 | 5,760 |
| Lower static SRAM / 32,768 | 19,016 | 19,144 |
| Lower change | +248 | +248 |
| Remaining lower SRAM | 13,752 | 13,624 |
| Ordinary release flash rejected by guard | 59,920 | 61,528 |

The named-constant refactor alone preserved both pre-identity results
exactly (41,236/42,844 flash and 18,984/19,112 lower SRAM). The later
identity code and retained serial data account for the subsequent growth.
The 128 KiB streaming ring, 8 KiB storage within 64 KiB upper reserve and
1,904-byte execution window are unchanged. Lower reservations include a
pair of 64-byte BOT slots. No additional PMA, timer or DMA channel is
assigned. Runtime stack high-water, IRQ latency, actual throughput, wear
and complete native firmware fit remain unmeasured.

## Reproduction and remaining gates

Repeat the [offline and target commands](M1_OFFLINE_RECOVERY.md) with
Rust 1.100.1 and ARM GCC 14.2.1. Both core profiles passed 76 tests each.
Formatting, strict Clippy, ARM libraries, mixed EP0 harness, negative link
controls, four reconnect checks and 38 simulated restore scenarios passed.
The link script also runs both C tests. For sanitizer coverage run in
`mountweazle/probes/journal-sram` on Linux

```sh
cc -std=c99 -Wall -Wextra -Werror -no-pie -fsanitize=address,undefined upper_test.c -o /tmp/mw-gate
/tmp/mw-gate
cc -std=c99 -Wall -Wextra -Werror -no-pie -fsanitize=address,undefined \
  -Wl,--defsym=mw_upper_start=0x20028000,--defsym=mw_upper_end=0x20038000 \
  upper_adapter_test.c -o /tmp/mw-adapter
/tmp/mw-adapter
```

The [Windows inspector](../../../mountweazle/probes/windows/inspect_identity.ps1)
parsed in PowerShell 7. Windows blocked script execution from the local
WSL network path. No policy changed. The Windows CI step runs only
`./mountweazle/probes/windows/inspect_identity.ps1 -SelfTest` after publication
and workflow dispatch or PR. Its fabricated cases remain unverified.

For a separately authorized observation, use Windows 11 and a positively
identified FD-05PU without media. Supply the exact storage and physical
USB instance paths from Device Manager to `-StorageInstance` and
`-UsbInstance`. Keep the raw output private. Review the parent chain,
compatible IDs, services and driver versions, then repeat for an authorized
synthetic image. Capture descriptors, host traces, OS build, LUN order and
actual assignments independently. A class token alone cannot close #29.
The owner is locating the FD-05PU. The [PID request](https://github.com/pidcodes/pidcodes.github.com/pull/1457)
is open. Before an image trial require explicit board authorization and
a confirmed forced-entry recovery route. Keep physical media offline.
